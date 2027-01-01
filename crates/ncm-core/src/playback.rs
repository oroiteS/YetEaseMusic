//! 队列、请求代次和计时由同一把锁保护，网络请求在锁外执行。

use crate::{
    Core, CoreEvent, PlayMode, Queue,
    history::{self, Action},
};
use ncm_api::Song;
use ncm_player::{PlaybackState, PlayerEvent, Source, TaggedEvent};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Playback {
    pub(super) queue: Queue,
    play_gen: u64,
    clock: ListenClock,
    last_position: Option<(u64, Instant)>,
}

#[derive(Default)]
struct ListenClock {
    started: bool,
    ended: bool,
    since: Option<Instant>,
    elapsed: Duration,
}

impl ListenClock {
    /// 仅第一次进入 Playing 产生播放记录，恢复播放时继续累计。
    fn state(&mut self, state: PlaybackState, now: Instant) -> bool {
        if let Some(start) = self.since.take() {
            self.elapsed += now.saturating_duration_since(start);
        }
        if state == PlaybackState::Playing {
            self.since = Some(now);
            return !std::mem::replace(&mut self.started, true);
        }
        false
    }

    /// 只累计播放区间，进度跳转不改变实际收听时长。
    fn quick_skip(&self, song: &Song, now: Instant) -> bool {
        let active = self
            .since
            .map_or(Duration::ZERO, |t| now.saturating_duration_since(t));
        !self.ended
            && history::is_quick_skip(song.duration_ms, (self.elapsed + active).as_millis() as u64)
    }
}

struct Request {
    generation: u64,
    song: Song,
}

impl Core {
    /// 返回队列快照。
    pub fn queue(&self) -> Queue {
        self.playback.lock().unwrap().queue.clone()
    }

    /// 返回当前选曲。
    pub fn current_song(&self) -> Option<Song> {
        self.playback.lock().unwrap().queue.current_song().cloned()
    }

    /// 长耗时的推荐请求可用此代次检查用户是否已另选曲目。
    pub fn play_gen(&self) -> u64 {
        self.playback.lock().unwrap().play_gen
    }

    /// 恢复暂停，或在重启、结束、报错后从队列重新加载当前曲目。
    pub async fn resume(&self) {
        let request = {
            let mut p = self.playback.lock().unwrap();
            if self.player.state() != PlaybackState::Stopped {
                self.player.play();
                return;
            }
            let index = p.queue.current.or_else(|| p.queue.next());
            self.select(&mut p, index)
        };
        self.start(request).await;
    }

    /// 统一界面和系统媒体键的播放、暂停行为。
    pub async fn toggle(&self) {
        if self.player.state() == PlaybackState::Playing {
            self.player.pause();
        } else {
            self.resume().await;
        }
    }

    /// 用一组歌替换队列并从指定曲目开始。
    pub async fn play_list(&self, songs: Vec<Song>, index: usize) {
        let request = self.replace_list(songs, Some(index));
        self.start(request).await;
    }

    /// 切换随机模式并选取首曲，整个过程与并发的设置更新互斥。
    ///
    /// # Arguments
    /// * `songs` - 要播放的完整列表。
    /// * `random` - 为真时完全随机，否则按播放次数均衡调度。
    pub async fn play_list_shuffled(&self, songs: Vec<Song>, random: bool) {
        let mode = if random {
            PlayMode::Random
        } else {
            PlayMode::Shuffle
        };
        let request = {
            let mut settings = self.settings.lock().unwrap();
            if settings.play_mode != mode {
                settings.play_mode = mode;
                self.save_settings(&settings);
                self.emit(CoreEvent::SettingsChanged);
            }
            let mut p = self.playback.lock().unwrap();
            p.queue.mode = mode;
            self.replace_locked(&mut p, songs, None)
        };
        self.start(request).await;
    }

    /// 替换和选择首曲共享一次加锁，避免旧队列的结束事件误推进新队列。
    fn replace_list(&self, songs: Vec<Song>, start: Option<usize>) -> Option<Request> {
        let mut p = self.playback.lock().unwrap();
        self.replace_locked(&mut p, songs, start)
    }

    /// 在持有播放锁时应用队列替换，空列表同时停止输出。
    ///
    /// # Arguments
    /// * `p` - 受锁保护的播放状态。
    /// * `songs` - 新队列。
    /// * `start` - 指定的首曲，随机播放时由调度器选择。
    ///
    /// # Returns
    /// 新首曲的加载请求，空队列返回 None。
    fn replace_locked(
        &self,
        p: &mut Playback,
        songs: Vec<Song>,
        start: Option<usize>,
    ) -> Option<Request> {
        self.with_history(|h, now| p.queue.replace_with_history(songs, start, h, now));
        self.emit(CoreEvent::QueueChanged);
        let index = p.queue.current;
        if index.is_none() {
            self.save_queue(&p.queue);
            p.play_gen += 1;
            p.clock = ListenClock::default();
            self.player.stop();
            self.emit(CoreEvent::Player(PlayerEvent::State(
                PlaybackState::Stopped,
            )));
            self.emit(CoreEvent::TrackChanged(None));
        }
        self.select(p, index)
    }

    /// 播客和推荐队列按已有次序播放，不修改全局播放模式。
    pub async fn play_list_ordered(&self, songs: Vec<Song>) {
        self.play_list_ordered_if_current(songs, self.play_gen(), None)
            .await;
    }

    /// 在同一临界区检查请求代次并替换队列，防止网络返回抢走新选择。
    ///
    /// # Arguments
    /// * `songs` - 推荐或节目列表。
    /// * `generation` - 发起请求时的播放代次。
    /// * `sources` - 心动模式的推荐样本，普通节目列表传入 None。
    pub async fn play_list_ordered_if_current(
        &self,
        songs: Vec<Song>,
        generation: u64,
        sources: Option<crate::HeartbeatSources>,
    ) {
        let request = {
            let mut p = self.playback.lock().unwrap();
            if p.play_gen != generation || songs.is_empty() {
                return;
            }
            p.queue.replace_ordered(songs);
            p.queue.heartbeat = sources.is_some();
            p.queue.sources = sources;
            self.emit(CoreEvent::QueueChanged);
            self.select(&mut p, Some(0))
        };
        self.start(request).await;
    }

    /// 插播不影响当前曲目的代次。
    pub fn enqueue_next(&self, song: Song) {
        let mut p = self.playback.lock().unwrap();
        p.queue.play_next(song);
        self.save_queue(&p.queue);
        self.emit(CoreEvent::QueueChanged);
    }

    /// 只统计用户主动切歌，自动重试不走此路径。
    pub async fn next(&self) {
        let (request, refill) = {
            let mut p = self.playback.lock().unwrap();
            if let Some(song) = p.queue.current_song()
                && p.clock.quick_skip(song, Instant::now())
            {
                self.record_history(song, Action::Skip);
            }
            let next = p.queue.next();
            let refill = (next.is_none() && p.queue.heartbeat).then_some(p.play_gen);
            (self.select(&mut p, next), refill)
        };
        if let Some(generation) = refill {
            self.continue_heartbeat(generation).await;
        } else {
            self.start(request).await;
        }
    }

    /// 续播重新抽取常听和歌单种子，并结合末曲，切歌后丢弃过期请求。
    ///
    /// # Arguments
    /// * `generation` - 抵达队尾时的代次，后续切歌或清空会让请求失效。
    async fn continue_heartbeat(&self, generation: u64) {
        let sources = {
            let p = self.playback.lock().unwrap();
            if p.play_gen != generation || !p.queue.heartbeat {
                return;
            }
            p.queue.sources.clone().unwrap_or_default()
        };
        let songs = self
            .heartbeat_batch(&sources, true)
            .await
            .unwrap_or_default();
        let request = {
            let mut p = self.playback.lock().unwrap();
            if p.play_gen != generation || !p.queue.heartbeat {
                return;
            }
            p.queue.extend_heartbeat(songs);
            let Some(next) = p.queue.next() else {
                self.emit(CoreEvent::Notice(
                    "暂时没有新的心动推荐，可点击下一首重试".into(),
                ));
                return;
            };
            self.select(&mut p, Some(next))
        };
        self.start(request).await;
    }

    /// 普通模式播放超过三秒时回到开头，心动模式直接回上一首。
    pub async fn prev(&self) {
        let request = {
            let mut p = self.playback.lock().unwrap();
            if !p.queue.heartbeat && p.clock.started && self.player.position_ms() > 3000 {
                self.player.seek(0);
                return;
            }
            let prev = p.queue.prev();
            if prev.is_none() && p.queue.heartbeat {
                self.player.seek(0);
            }
            self.select(&mut p, prev)
        };
        self.start(request).await;
    }

    /// 选择队列中的指定歌曲。
    pub async fn play_index(&self, index: usize) {
        let request = self.select(&mut self.playback.lock().unwrap(), Some(index));
        self.start(request).await;
    }

    /// 在请求地址之前分配代次，切歌、自动推进和失败重试共用此入口。
    fn select(&self, p: &mut Playback, index: Option<usize>) -> Option<Request> {
        let song = p.queue.songs.get(index?)?.clone();
        p.queue.current = index;
        self.save_queue(&p.queue);
        p.play_gen += 1;
        p.clock = ListenClock::default();
        p.last_position = None;
        self.emit(CoreEvent::TrackChanged(Some(song.clone())));
        self.media_metadata(&song);
        Some(Request {
            generation: p.play_gen,
            song,
        })
    }

    /// 先在锁外取地址，再在锁内校验代次并提交加载或重试。
    async fn start(&self, mut request: Option<Request>) {
        let mut failures = 0;
        while let Some(Request { generation, song }) = request {
            if self.play_gen() != generation {
                return;
            }
            let result = self.source(&song).await;
            let mut p = self.playback.lock().unwrap();
            if p.play_gen != generation {
                return;
            }
            match result {
                Ok((source, trial)) => {
                    if trial {
                        self.emit(CoreEvent::Notice(format!("《{}》为试听片段", song.name)));
                    }
                    tracing::info!(id = song.id, name = %song.name, "play");
                    let streaming = matches!(source, Source::Url { .. });
                    self.player.load(source, true, generation);
                    drop(p);
                    if streaming {
                        self.prune_caches();
                    }
                    return;
                }
                Err(msg) => {
                    tracing::warn!(id = song.id, "play failed: {msg}");
                    self.emit(CoreEvent::Notice(format!(
                        "《{}》无法播放：{msg}",
                        song.name
                    )));
                    failures += 1;
                    if failures >= p.queue.songs.len().min(5) {
                        self.player.stop();
                        self.emit(CoreEvent::Player(PlayerEvent::State(
                            PlaybackState::Stopped,
                        )));
                        return;
                    }
                    let next = p.queue.next();
                    request = self.select(&mut p, next);
                }
            }
        }
    }

    /// 只解析来源，不在请求完成前改变播放器或发送提示。
    async fn source(&self, song: &Song) -> Result<(Source, bool), String> {
        if let Some(path) = self.local_path(song.id) {
            return Ok((Source::File(path), false));
        }
        if crate::library::is_local(song.id) {
            return Err("找不到本地文件".into());
        }
        let quality = self.settings.lock().unwrap().quality;
        let url = self
            .api
            .song_url(song.id, quality)
            .await
            .map_err(|e| e.to_string())?;
        let Some(link) = url.url.filter(|u| !u.is_empty()) else {
            return Err(if song.fee == 1 {
                "需要会员"
            } else {
                "暂无版权"
            }
            .into());
        };
        let trial = url.free_trial.as_ref().is_some_and(|v| !v.is_null());
        let ext = url.format.as_deref().unwrap_or("mp3").to_ascii_lowercase();
        let level = url.level.as_deref().unwrap_or(quality.level());
        let cache_path = self
            .paths
            .cache_dir
            .join("audio")
            .join(format!("{}-{level}.{ext}", song.id));
        Ok((
            Source::Url {
                url: link,
                cache_path,
            },
            trial,
        ))
    }

    /// 只转发当前代次事件。自动推进先占用新代次，再异步请求地址。
    pub(super) fn player_event(self: &std::sync::Arc<Self>, tagged: TaggedEvent) {
        let mut p = self.playback.lock().unwrap();
        if p.play_gen != tagged.generation || p.clock.ended {
            return;
        }
        let now = Instant::now();
        let mut sync = false;
        let mut next = None;
        let mut refill = false;
        match &tagged.event {
            PlayerEvent::State(state) => {
                if p.clock.state(*state, now)
                    && let Some(song) = p.queue.current_song()
                {
                    self.record_history(song, Action::Play);
                }
                sync = true;
                p.last_position = None;
            }
            PlayerEvent::Position { position_ms, .. } => {
                sync = p.last_position.is_some_and(|(pos, time)| {
                    position_ms.abs_diff(pos + time.elapsed().as_millis() as u64) > 1500
                });
                p.last_position = Some((*position_ms, now));
            }
            PlayerEvent::Ended => {
                p.clock.ended = true;
                if p.clock.started
                    && let Some(song) = p.queue.current_song()
                {
                    self.record_history(song, Action::Complete);
                }
                next = p.queue.after_end();
                refill = next.is_none() && p.queue.heartbeat;
            }
            PlayerEvent::Error(_) => p.clock.ended = true,
            PlayerEvent::Loaded { .. } => {}
        }
        self.emit(CoreEvent::Player(tagged.event));
        let request = self.select(&mut p, next);
        drop(p);
        if sync {
            self.media_playback();
        }
        if refill {
            let core = self.clone();
            tokio::spawn(async move { core.continue_heartbeat(tagged.generation).await });
        } else if request.is_some() {
            let core = self.clone();
            tokio::spawn(async move { core.start(request).await });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Paths, library::LOCAL_BIT};
    use std::sync::Arc;

    /// 隔离每个测试的设置与历史，不启动网络播放。
    fn fixture() -> (Arc<Core>, Vec<Song>) {
        let dir = std::env::temp_dir().join(format!("ncm-playback-{}", rand::random::<u64>()));
        let c = Core::new(Paths {
            data_dir: dir.clone(),
            cache_dir: dir.join("cache"),
        })
        .unwrap();
        let songs = (1..=3)
            .map(|i| Song {
                id: LOCAL_BIT + i,
                duration_ms: 80_000,
                ..Default::default()
            })
            .collect::<Vec<_>>();
        for s in &songs {
            c.local
                .lock()
                .unwrap()
                .insert(s.id, dir.join("missing.wav"));
        }
        (c, songs)
    }

    /// 模拟连续重启和替换，确认只保留当前队列、随机顺序及关联的本地路径。
    #[tokio::test]
    async fn restart_restores_one_queue_without_autoplay() {
        let (c, songs) = fixture();
        let paths = c.paths.clone();
        c.replace_list(songs.clone(), Some(1));
        c.update_settings(|s| s.play_mode = PlayMode::Random);
        c.enqueue_next(songs[0].clone());
        let before = c.queue();
        drop(c);
        let restored = Core::new(paths.clone()).unwrap();
        assert_eq!(restored.player.state(), PlaybackState::Stopped);
        assert_eq!(restored.queue().current, before.current);
        assert_eq!(restored.queue().next(), before.next());
        assert_eq!(restored.queue().songs, before.songs);
        assert_eq!(
            restored.local_path(songs[0].id),
            Some(paths.data_dir.join("missing.wav"))
        );
        restored.replace_list(vec![songs[2].clone()], Some(0));
        drop(restored);
        let replaced = Core::new(paths.clone()).unwrap();
        assert_eq!(replaced.queue().songs, [songs[2].clone()]);
        assert_eq!(replaced.local_path(songs[0].id), None);
        replaced.play_list(Vec::new(), 0).await;
        assert!(!paths.data_dir.join("queue.json").exists());
        drop(replaced);
        let cleared = Core::new(paths.clone()).unwrap();
        assert!(cleared.current_song().is_none());
        assert!(cleared.queue().songs.is_empty());
        drop(cleared);
        std::fs::remove_dir_all(paths.data_dir).unwrap();
    }

    /// 心动模式保留已听路径和边界，普通点播替换后不再隐藏。
    #[tokio::test]
    async fn heartbeat_survives_restart_and_exits_on_replace() {
        let (c, songs) = fixture();
        let paths = c.paths.clone();
        c.play_list_ordered_if_current(songs.clone(), c.play_gen(), Some(Default::default()))
            .await;
        assert_eq!(c.queue().prev(), None);
        c.next().await;
        drop(c);
        let restored = Core::new(paths.clone()).unwrap();
        assert!(restored.queue().heartbeat);
        assert!(restored.queue().sources.is_some());
        assert_eq!(restored.queue().current, Some(1));
        restored.prev().await;
        assert_eq!(restored.current_song(), Some(songs[0].clone()));
        let mut queue = restored.queue();
        queue.current = Some(2);
        assert_eq!(queue.next(), None);
        queue.extend_heartbeat(vec![
            songs[0].clone(),
            Song {
                id: 100,
                ..Default::default()
            },
        ]);
        assert_eq!(queue.next(), Some(3));
        assert_eq!(queue.songs.len(), 4);
        assert!(queue.valid());
        restored.replace_list(songs, Some(1));
        assert!(!restored.queue().heartbeat);
        assert!(restored.queue().sources.is_none());
        drop(restored);
        std::fs::remove_dir_all(paths.data_dir).unwrap();
    }

    /// 丢弃旧进度和结束事件；加载、暂停后恢复不重复累计播放。
    #[tokio::test]
    async fn attributes_only_matching_playing_and_ended() {
        let (c, songs) = fixture();
        let a = c.replace_list(songs.clone(), Some(0)).unwrap();
        let b = c.replace_list(songs.clone(), Some(2)).unwrap();
        let mut rx = c.subscribe();
        let send = |generation, event| c.player_event(TaggedEvent { generation, event });
        send(a.generation, PlayerEvent::State(PlaybackState::Playing));
        send(
            a.generation,
            PlayerEvent::Position {
                position_ms: 5_000,
                duration_ms: 80_000,
                buffered: 1.0,
            },
        );
        send(a.generation, PlayerEvent::Ended);
        assert!(rx.try_recv().is_err());
        assert_eq!(c.play_gen(), b.generation);
        assert_eq!(c.queue().current, Some(2));
        send(b.generation, PlayerEvent::State(PlaybackState::Loading));
        c.with_history(|h, _| assert!(songs.iter().all(|s| h.stats(s.id).is_none())));
        for state in [
            PlaybackState::Playing,
            PlaybackState::Paused,
            PlaybackState::Playing,
            PlaybackState::Stopped,
        ] {
            send(b.generation, PlayerEvent::State(state));
        }
        send(b.generation, PlayerEvent::Ended);
        send(b.generation, PlayerEvent::Ended);
        c.with_history(|h, _| {
            let stats = h.stats(b.song.id).unwrap();
            assert_eq!((stats.play_count, stats.completed_count), (1, 1));
            assert!(h.stats(a.song.id).is_none());
        });
        let dir = c.paths.data_dir.clone();
        drop(c);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// 暂停时长不计入收听，播放一分钟后回到 5 秒仍不算快跳。
    #[tokio::test]
    async fn skip_uses_listening_intervals_not_seek_position() {
        let (c, songs) = fixture();
        let request = c.replace_list(songs, Some(0)).unwrap();
        let now = Instant::now();
        {
            let mut p = c.playback.lock().unwrap();
            p.clock
                .state(PlaybackState::Playing, now - Duration::from_secs(130));
            p.clock
                .state(PlaybackState::Paused, now - Duration::from_secs(125));
            assert!(p.clock.quick_skip(&request.song, now));
            p.clock
                .state(PlaybackState::Playing, now - Duration::from_secs(55));
        }
        c.player_event(TaggedEvent {
            generation: request.generation,
            event: PlayerEvent::Position {
                position_ms: 5000,
                duration_ms: 80_000,
                buffered: 1.0,
            },
        });
        assert!(
            !c.playback
                .lock()
                .unwrap()
                .clock
                .quick_skip(&request.song, now)
        );
        c.next().await;
        c.with_history(|h, _| assert!(h.stats(request.song.id).is_none()));
        let dir = c.paths.data_dir.clone();
        drop(c);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// 排序队列不受随机、单曲循环或音量编辑影响，过期和空推荐均不覆盖队列。
    #[tokio::test]
    async fn ordered_queue_is_temporary_and_generation_guarded() {
        let (c, songs) = fixture();
        for mode in [PlayMode::Shuffle, PlayMode::RepeatOne] {
            c.update_settings(|s| s.play_mode = mode);
            let old = c.play_gen();
            c.play_list_ordered(songs.clone()).await;
            c.update_settings(|s| s.volume = 0.3);
            c.play_list_ordered_if_current(vec![songs[2].clone()], old, Some(Default::default()))
                .await;
            c.play_list_ordered(vec![]).await;
            let mut queue = c.queue();
            assert_eq!(queue.current, Some(0));
            assert_eq!(queue.after_end(), Some(1));
            queue.current = Some(2);
            assert_eq!(queue.after_end(), None);
            assert_eq!(c.settings().play_mode, mode);
            assert_eq!(
                crate::read_json::<crate::Settings>(&c.paths.settings_file())
                    .unwrap()
                    .play_mode,
                mode
            );
            queue.replace(songs.clone(), 1);
            if mode == PlayMode::RepeatOne {
                assert_eq!(queue.after_end(), Some(1));
            }
        }
        let dir = c.paths.data_dir.clone();
        drop(c);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
