//! 队列、请求代次和计时由同一把锁保护；网络请求和磁盘写入不占用播放锁。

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

    /// 用一组歌替换队列并从指定曲目开始。
    pub async fn play_list(&self, songs: Vec<Song>, index: usize) {
        let request = self.replace_list(songs, Some(index));
        self.start(request).await;
    }

    /// 切换随机模式并选取首曲，整个过程与并发的设置更新互斥。
    pub async fn play_list_shuffled(&self, songs: Vec<Song>) {
        let request = {
            let mut settings = self.settings.lock().unwrap();
            if settings.play_mode != PlayMode::Shuffle {
                settings.play_mode = PlayMode::Shuffle;
                self.save_settings(&settings);
                self.emit(CoreEvent::SettingsChanged);
            }
            self.replace_list(songs, None)
        };
        self.start(request).await;
    }

    /// 替换和选择首曲共享一次加锁，避免旧队列的结束事件误推进新队列。
    fn replace_list(&self, songs: Vec<Song>, start: Option<usize>) -> Option<Request> {
        let mut p = self.playback.lock().unwrap();
        if start.is_none() {
            p.queue.mode = PlayMode::Shuffle;
        }
        self.with_history(|h, now| p.queue.replace_with_history(songs, start, h, now));
        self.emit(CoreEvent::QueueChanged);
        let index = p.queue.current;
        if index.is_none() {
            p.play_gen += 1;
            p.clock = ListenClock::default();
            self.player.stop();
            self.emit(CoreEvent::Player(PlayerEvent::State(
                PlaybackState::Stopped,
            )));
            self.emit(CoreEvent::TrackChanged(None));
        }
        self.select(&mut p, index)
    }

    /// 播客和推荐队列按已有次序播放，不修改全局播放模式。
    pub async fn play_list_ordered(&self, songs: Vec<Song>) {
        self.play_list_ordered_if_current(songs, self.play_gen())
            .await;
    }

    /// 在同一临界区检查请求代次并替换队列，防止网络返回抢走新选择。
    pub async fn play_list_ordered_if_current(&self, songs: Vec<Song>, generation: u64) {
        let request = {
            let mut p = self.playback.lock().unwrap();
            if p.play_gen != generation || songs.is_empty() {
                return;
            }
            p.queue.replace_ordered(songs);
            self.emit(CoreEvent::QueueChanged);
            self.select(&mut p, Some(0))
        };
        self.start(request).await;
    }

    /// 插播不影响当前曲目的代次。
    pub fn enqueue_next(&self, song: Song) {
        self.playback.lock().unwrap().queue.play_next(song);
        self.emit(CoreEvent::QueueChanged);
    }

    /// 只统计用户主动切歌，自动重试不走此路径。
    pub async fn next(&self) {
        let request = {
            let mut p = self.playback.lock().unwrap();
            if let Some(song) = p.queue.current_song()
                && p.clock.quick_skip(song, Instant::now())
            {
                self.record_history(song, Action::Skip);
            }
            let next = p.queue.next();
            self.select(&mut p, next)
        };
        self.start(request).await;
    }

    /// 已播放超过三秒时回到开头。
    pub async fn prev(&self) {
        let request = {
            let mut p = self.playback.lock().unwrap();
            if p.clock.started && self.player.position_ms() > 3000 {
                self.player.seek(0);
                return;
            }
            let prev = p.queue.prev();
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
        if request.is_some() {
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
            c.play_list_ordered_if_current(vec![songs[2].clone()], old)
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
