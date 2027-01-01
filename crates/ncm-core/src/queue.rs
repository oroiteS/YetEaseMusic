//! 播放队列与播放模式。

use crate::history::{DAY, PlayHistory, SongPlayStats};
use ncm_api::Song;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PlayMode {
    #[default]
    Sequential,
    RepeatAll,
    RepeatOne,
    /// 按历史播放次数均衡调度。
    Shuffle,
    /// 每次建队列时均匀随机排列。
    Random,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Queue {
    pub songs: Vec<Song>,
    /// 当前曲目在 `songs` 里的下标
    pub current: Option<usize>,
    pub mode: PlayMode,
    /// 随机模式下的播放顺序（`songs` 的下标）
    order: Vec<usize>,
    #[serde(default)]
    force_sequential: bool,
    /// 心动模式只向界面暴露当前曲目。
    #[serde(default)]
    pub heartbeat: bool,
    /// 续播所需的样本与当前队列同时替换、清空。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) sources: Option<crate::HeartbeatSources>,
}

/// 主歌手未知时不视为同一位歌手。
pub(crate) fn primary_artist(song: &Song) -> Option<u64> {
    song.artists.first().map(|a| a.id).filter(|&id| id != 0)
}

/// 随机播放错开最近两位歌手，推荐列表只避免相邻重复以保留相关性。
/// 只交换传入区间内的元素，跨层仅传递上一位歌手。
pub(crate) fn spread_artists<T>(
    items: &mut [T],
    mut last: Option<u64>,
    window: usize,
    artist: impl Fn(&T) -> Option<u64>,
) {
    let mut prior = None;
    for i in 0..items.len() {
        let id = artist(&items[i]);
        if id.is_some() && (id == last || id == prior) {
            let fresh = (i + 1..items.len().min(i + 9)).find(|&j| {
                let next = artist(&items[j]);
                next.is_none() || (next != last && next != prior)
            });
            if let Some(j) = fresh {
                items.swap(i, j);
            } else if id == last {
                let Some(j) = (i + 1..items.len()).find(|&j| artist(&items[j]) != last) else {
                    break;
                };
                items.swap(i, j);
            }
        }
        if window > 1 {
            prior = last;
        }
        last = artist(&items[i]);
    }
}

/// 播放间隔越长越优先，反复播放和高跳过比例降低权重。
fn shuffle_weight(stats: &SongPlayStats, now: u64) -> f64 {
    let days = now.saturating_sub(stats.last_played_at) as f64 / DAY as f64;
    let plays = f64::from(stats.play_count.max(1));
    let skip_ratio = f64::from(stats.skip_count) / plays;
    (1.0 + days.ln_1p()) / (plays.sqrt() * (1.0 + 2.0 * skip_ratio))
}

/// 未听曲目先均匀洗牌，其余按加权无放回抽样和冷却区分层。
fn build_smart_shuffle_order(
    songs: &[Song],
    start: Option<usize>,
    history: &PlayHistory,
    now: u64,
) -> Vec<usize> {
    let mut order = Vec::with_capacity(songs.len());
    order.extend(start);
    let mut heard = Vec::new();
    for (i, song) in songs.iter().enumerate() {
        if Some(i) == start {
            continue;
        }
        match history.stats(song.id) {
            Some(s) if s.play_count > 0 => heard.push((i, s)),
            _ => order.push(i),
        }
    }
    let pinned = usize::from(start.is_some());
    order[pinned..].shuffle(&mut rand::rng());
    let unheard_end = order.len();

    heard.sort_unstable_by_key(|(_, s)| s.last_played_at);
    // 最近 72 小时全部冷却；即使很久没听，也至少留出最近的 20%（最多 50 首）。
    let tail = heard.len().div_ceil(5).min(50).min(heard.len() / 2);
    let old = heard.partition_point(|(_, s)| now.saturating_sub(s.last_played_at) >= 3 * DAY);
    let split = old.min(heard.len() - tail);
    let (older, recent) = heard.split_at_mut(split);
    // Efraimidis–Spirakis：每首只抽一次随机数，按键降序排列。
    older.sort_by_cached_key(|(_, s)| {
        let key = rand::random::<f64>().powf(1.0 / shuffle_weight(s, now));
        std::cmp::Reverse(key.to_bits())
    });
    order.extend(older.iter().map(|&(i, _)| i));
    let recent_start = order.len();
    // 同一分钟内轻微打散，最后播放的歌曲留在末尾。
    let newest = recent.last().map(|(_, s)| s.last_played_at);
    recent.sort_by_cached_key(|(_, s)| {
        (
            Some(s.last_played_at) == newest,
            s.last_played_at / 60,
            rand::random::<u32>(),
        )
    });
    let newest_start =
        recent_start + recent.partition_point(|(_, s)| Some(s.last_played_at) != newest);
    order.extend(recent.iter().map(|&(i, _)| i));

    for (from, to) in [
        (pinned, unheard_end),
        (unheard_end, recent_start),
        (recent_start, newest_start),
        (newest_start, order.len()),
    ] {
        let previous = order[..from]
            .last()
            .and_then(|&i| primary_artist(&songs[i]));
        spread_artists(&mut order[from..to], previous, 2, |&i| {
            primary_artist(&songs[i])
        });
    }
    // 同次数保留上面的冷却、权重和歌手分散顺序。即使每次只听一首，
    // 重新进歌单也会先覆盖播放次数更少的曲目。
    order[unheard_end..].sort_by_key(|&i| history.stats(songs[i].id).unwrap().play_count);
    order
}

impl Queue {
    /// 兼容不提供历史的调用者。
    pub fn replace(&mut self, songs: Vec<Song>, start: usize) {
        self.replace_with_history(songs, Some(start), &PlayHistory::default(), 0);
    }

    /// 显式选曲时保留首曲；整单随机播放时从所有候选中选出首曲。
    pub fn replace_with_history(
        &mut self,
        songs: Vec<Song>,
        start: Option<usize>,
        history: &PlayHistory,
        now_secs: u64,
    ) {
        self.force_sequential = false;
        self.heartbeat = false;
        self.sources = None;
        self.songs = songs;
        self.current = start
            .filter(|_| !self.songs.is_empty())
            .map(|i| i.min(self.songs.len() - 1));
        self.rebuild_order(history, now_secs);
        if self.current.is_none() {
            self.current = self.order.first().copied();
        }
    }

    /// 心动推荐和播客使用自己的顺序，不修改用户设置。
    pub(crate) fn replace_ordered(&mut self, songs: Vec<Song>) {
        self.songs = songs;
        self.order = (0..self.songs.len()).collect();
        self.current = self.order.first().copied();
        self.force_sequential = true;
        self.heartbeat = false;
        self.sources = None;
    }

    /// 追加新的推荐并丢弃本次心动会话已出现的歌曲。
    ///
    /// # Arguments
    /// * `songs` - 按推荐顺序排列的候选。
    pub(crate) fn extend_heartbeat(&mut self, songs: Vec<Song>) {
        let mut seen: std::collections::HashSet<_> = self.songs.iter().map(|s| s.id).collect();
        self.songs
            .extend(songs.into_iter().filter(|s| seen.insert(s.id)));
        self.order.extend(self.order.len()..self.songs.len());
    }

    /// 读取持久化快照后检查下标及播放顺序是否构成完整排列。
    ///
    /// # Returns
    /// 可以安全地选曲、插播和推进时返回 true。
    pub(crate) fn valid(&self) -> bool {
        let n = self.songs.len();
        let mut seen = vec![false; n];
        self.current.is_none_or(|i| i < n)
            && self.order.len() == n
            && self
                .order
                .iter()
                .all(|&i| i < n && !std::mem::replace(&mut seen[i], true))
            && (!self.heartbeat || (self.force_sequential && self.current.is_some()))
    }

    pub fn current_song(&self) -> Option<&Song> {
        self.current.and_then(|i| self.songs.get(i))
    }

    /// 兼容不提供历史的调用者。
    pub fn set_mode(&mut self, mode: PlayMode) {
        self.set_mode_with_history(mode, &PlayHistory::default(), 0);
    }

    /// 仅在模式真正变化时重排，调节音量等设置不干扰随机顺序。
    pub fn set_mode_with_history(&mut self, mode: PlayMode, history: &PlayHistory, now_secs: u64) {
        if self.heartbeat {
            self.mode = mode;
        } else if self.mode != mode || self.force_sequential {
            self.force_sequential = false;
            self.mode = mode;
            self.rebuild_order(history, now_secs);
        }
    }

    /// 只在替换列表或切换模式时生成播放顺序。
    fn rebuild_order(&mut self, history: &PlayHistory, now_secs: u64) {
        self.order = if self.mode == PlayMode::Shuffle {
            build_smart_shuffle_order(&self.songs, self.current, history, now_secs)
        } else if self.mode == PlayMode::Random {
            let mut indices: Vec<_> = (0..self.songs.len()).collect();
            if let Some(i) = self.current {
                indices.swap(0, i);
            }
            indices[usize::from(self.current.is_some())..].shuffle(&mut rand::rng());
            indices
        } else {
            (0..self.songs.len()).collect()
        };
    }

    /// 从队列移除待插入曲目的旧副本，保留当前播放项和其他歌曲的相对次序。
    pub fn play_next(&mut self, song: Song) {
        let mut remap = Vec::with_capacity(self.songs.len());
        let mut kept = 0;
        self.songs.retain(|s| {
            let keep = Some(remap.len()) == self.current || s.id != song.id;
            remap.push(keep.then_some(kept));
            kept += usize::from(keep);
            keep
        });
        self.current = self.current.and_then(|i| remap[i]);
        let at = self.current.map_or(0, |i| i + 1);
        self.songs.insert(at, song);
        self.order.retain_mut(|i| {
            let Some(new) = remap[*i] else { return false };
            *i = new + usize::from(new >= at);
            true
        });
        let next = self
            .order
            .iter()
            .position(|&i| Some(i) == self.current)
            .map_or(0, |p| p + 1);
        self.order.insert(next, at);
    }

    fn step(&self, forward: bool, wrap: bool) -> Option<usize> {
        let n = self.songs.len();
        let cur = self.current?;
        let pos = self.order.iter().position(|&x| x == cur)?;
        let next = if forward {
            if pos + 1 < n {
                Some(pos + 1)
            } else if wrap {
                Some(0)
            } else {
                None
            }
        } else if pos > 0 {
            Some(pos - 1)
        } else if wrap {
            Some(n - 1)
        } else {
            None
        };
        next.map(|p| self.order[p])
    }

    /// 曲目自然结束后的下一首
    pub fn after_end(&self) -> Option<usize> {
        if self.current.is_none() {
            return self.order.first().copied();
        }
        if self.force_sequential {
            return self.step(true, false);
        }
        match self.mode {
            PlayMode::RepeatOne => self.current,
            PlayMode::Sequential => self.step(true, false),
            PlayMode::RepeatAll | PlayMode::Shuffle | PlayMode::Random => self.step(true, true),
        }
    }

    /// 用户点"下一首"（单曲循环时也切到下一首）
    pub fn next(&self) -> Option<usize> {
        if self.current.is_none() {
            return self.order.first().copied();
        }
        self.step(true, !self.heartbeat)
    }

    pub fn prev(&self) -> Option<usize> {
        self.step(false, !self.heartbeat)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn songs(n: u64) -> Vec<Song> {
        (1..=n)
            .map(|id| Song {
                id,
                ..Default::default()
            })
            .collect()
    }

    #[test]
    fn sequential_stops_at_end() {
        let mut q = Queue::default();
        q.replace(songs(3), 2);
        assert_eq!(q.after_end(), None);
        assert_eq!(q.next(), Some(0));
    }

    #[test]
    fn shuffle_visits_all() {
        let mut q = Queue::default();
        q.replace(songs(10), 3);
        q.set_mode(PlayMode::Shuffle);
        let mut seen = vec![3];
        for _ in 0..9 {
            q.current = q.after_end();
            seen.push(q.current.unwrap());
        }
        seen.sort();
        assert_eq!(seen, (0..10).collect::<Vec<_>>());
    }

    /// 每听 25 首就被搜索打断，40 次重建后应恰好覆盖完整歌单。
    #[test]
    fn reentry_exhausts_a_thousand_unheard_tracks_before_repeating() {
        let playlist = songs(1000);
        let mut history = PlayHistory::default();
        let mut q = Queue::default();
        q.set_mode(PlayMode::Shuffle);
        for batch in 0..40 {
            let now = 100_000 + batch * 5000;
            q.replace_with_history(playlist.clone(), None, &history, now);
            for offset in 0..25 {
                let song = q.current_song().unwrap();
                assert!(history.stats(song.id).is_none(), "重复曲目 {}", song.id);
                history.record_play(song, now + offset * 200);
                q.current = q.after_end();
            }
            q.replace(
                vec![Song {
                    id: 1001,
                    ..Default::default()
                }],
                0,
            );
            history.record_play(q.current_song().unwrap(), now + 4900);
            // 每十轮模拟重启，丢弃队列并从序列化数据恢复历史。
            if batch % 10 == 9 {
                history = serde_json::from_slice(&serde_json::to_vec(&history).unwrap()).unwrap();
                q = Queue::default();
                q.set_mode(PlayMode::Shuffle);
            }
        }
        assert!(
            playlist
                .iter()
                .all(|s| history.stats(s.id).unwrap().play_count == 1)
        );
    }

    /// 每次只听一首便切走，多轮后每首曲目的播放次数仍相同。
    #[test]
    fn repeated_short_sessions_balance_counts() {
        let mut h = PlayHistory::default();
        let list = songs(4);
        for now in 1..=20 {
            let order = build_smart_shuffle_order(&list, None, &h, now);
            h.record_play(&list[order[0]], now);
            if now % 4 == 0 {
                assert!(
                    list.iter()
                        .all(|s| u64::from(h.stats(s.id).unwrap().play_count) == now / 4)
                );
            }
        }
    }

    /// 完全随机也固定明确点选的首曲，剩余曲目恰好出现一次。
    #[test]
    fn random_is_a_permutation() {
        let mut q = Queue::default();
        q.set_mode(PlayMode::Random);
        q.replace(songs(12), 6);
        assert_eq!(q.order[0], 6);
        assert!(q.valid());
        q.replace_with_history(songs(12), None, &PlayHistory::default(), 0);
        assert_eq!(q.current, Some(q.order[0]));
        assert!(q.valid());
    }

    /// 直接验证权重的单调性与冷却边界，避免概率性测试失败。
    #[test]
    fn full_cycle_respects_recency_frequency_and_skips() {
        let mut history = PlayHistory::default();
        let list = songs(10);
        let now = 40 * DAY;
        for (i, song) in list.iter().enumerate() {
            history.record_play(song, (i as u64 + 1) * DAY);
        }
        let weight = |h: &PlayHistory, id| shuffle_weight(h.stats(id).unwrap(), now);
        assert!(weight(&history, 1) > weight(&history, 2));
        let once = weight(&history, 1);
        history.record_play(&list[0], DAY);
        let twice = weight(&history, 1);
        assert!(once > twice);
        history.record_skip(&list[0], DAY);
        assert!(twice > weight(&history, 1));
        let order = build_smart_shuffle_order(&list, None, &history, now);
        assert_eq!(order[7..], [8, 9, 0]);
        for (i, song) in list[6..].iter().enumerate() {
            history.record_play(song, now - 600 + 100 * i as u64);
        }
        let order = build_smart_shuffle_order(&list, None, &history, now);
        assert_eq!(order[5..], [0, 6, 7, 8, 9]);
    }

    /// 在分层内部错开歌手，保留明确点选的首曲及冷却区。
    #[test]
    fn spreads_artists_without_crossing_tiers() {
        let mut artists = [1, 1, 1, 2, 2, 2, 3, 3, 3];
        spread_artists(&mut artists, None, 2, |&id| Some(id));
        assert_eq!(artists, [1, 2, 3, 1, 2, 3, 1, 2, 3]);
        let mut list = songs(6);
        for (s, artist) in list.iter_mut().zip([1, 1, 1, 1, 2, 3]) {
            s.artists.push(ncm_api::ArtistRef {
                id: artist,
                ..Default::default()
            });
        }
        let mut history = PlayHistory::default();
        history.record_play(&list[0], 10);
        history.record_play(&list[5], 20);
        let mut q = Queue::default();
        q.replace(list.clone(), 0);
        q.set_mode_with_history(PlayMode::Shuffle, &history, 30);
        assert_eq!(q.order[0], 0);
        assert_eq!(q.order[1], 4);
        assert_eq!(q.order[5], 5);
        q.replace_with_history(list, None, &history, 30);
        assert_ne!(q.current, Some(0));
        assert!(q.order[..4].iter().all(|i| (1..=4).contains(i)));
    }

    /// 把当前曲目之前的重复项移到下一首，再插入新歌；其他歌曲相对顺序不变。
    #[test]
    fn play_next_preserves_shuffle_and_current_track() {
        let mut q = Queue::default();
        q.replace(songs(6), 3);
        q.set_mode(PlayMode::Shuffle);
        q.order = vec![4, 1, 3, 0, 5, 2];
        q.play_next(q.songs[1].clone());
        let ids = |q: &Queue| q.order.iter().map(|&i| q.songs[i].id).collect::<Vec<_>>();
        assert_eq!(q.current_song().unwrap().id, 4);
        assert_eq!(q.songs[q.next().unwrap()].id, 2);
        assert_eq!(ids(&q), [5, 4, 2, 1, 6, 3]);
        q.play_next(Song {
            id: 7,
            ..Default::default()
        });
        q.set_mode(PlayMode::Shuffle);
        assert_eq!(q.songs[q.after_end().unwrap()].id, 7);
        assert_eq!(ids(&q), [5, 4, 7, 2, 1, 6, 3]);
    }

    /// 首次插播也可用下一首启动，尚未播放时没有虚假的当前曲目。
    #[test]
    fn play_next_into_empty_queue() {
        for mode in [PlayMode::Sequential, PlayMode::Shuffle, PlayMode::RepeatOne] {
            let mut q = Queue::default();
            q.set_mode(mode);
            q.play_next(songs(1).remove(0));
            assert_eq!(q.current, None);
            assert_eq!(q.order, [0]);
            assert_eq!(q.next(), Some(0));
            assert_eq!(q.after_end(), Some(0));
        }
    }

    /// 唯一不同歌手恰好是最近播放时，不得把它提前到冷却区开头。
    #[test]
    fn newest_group_stays_at_the_tail() {
        let mut list = songs(5);
        let mut h = PlayHistory::default();
        for (i, song) in list.iter_mut().enumerate() {
            song.artists.push(ncm_api::ArtistRef {
                id: if i < 3 { 1 } else { 2 },
                ..Default::default()
            });
            h.record_play(song, i.min(3) as u64 * 100);
        }
        let order = build_smart_shuffle_order(&list, None, &h, 400);
        assert_eq!(order[..3], [0, 1, 2]);
        assert!(order[3..].iter().all(|&i| i >= 3));
    }
}
