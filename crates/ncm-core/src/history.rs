//! 按歌曲 ID 记录本机的收听情况，换队列或重启后仍可用于排序。

use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, mpsc};
use std::time::{SystemTime, UNIX_EPOCH};

use ncm_api::Song;
use serde::{Deserialize, Serialize};

pub(crate) const DAY: u64 = 86_400;
const MAX_SONGS: usize = 20_000;

#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SongPlayStats {
    pub play_count: u32,
    pub completed_count: u32,
    pub skip_count: u32,
    pub last_played_at: u64,
    pub artist_ids: Vec<u64>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct PlayHistory {
    songs: HashMap<u64, SongPlayStats>,
    // 推荐时只汇总一次，避免给每个候选歌手都扫描整份历史。
    #[serde(skip)]
    affinities: OnceLock<HashMap<u64, f64>>,
}

/// 排序和持久化统一使用 Unix 秒。
pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// 排除尚未开始的播放、短音频和已听满 20 秒的歌曲。
pub(crate) fn is_quick_skip(duration_ms: u64, listened_ms: u64) -> bool {
    duration_ms > 40_000 && listened_ms > 500 && listened_ms < 20_000
}

impl PlayHistory {
    /// 只读查询，未听过的歌曲不会创建条目。
    pub fn stats(&self, song_id: u64) -> Option<&SongPlayStats> {
        self.songs.get(&song_id)
    }

    /// 遍历本机记录，供心动模式发现未点红心的常听歌曲。
    ///
    /// # Returns
    /// 借用歌曲编号和统计，不复制历史表。
    pub(crate) fn entries(&self) -> impl Iterator<Item = (u64, &SongPlayStats)> {
        self.songs.iter().map(|(&id, stats)| (id, stats))
    }

    /// 刷新时间和已知歌手，同时淘汰最早播放的歌曲。
    fn touch(&mut self, song: &Song, now_secs: u64) -> &mut SongPlayStats {
        self.affinities.take();
        if self.songs.len() >= MAX_SONGS
            && !self.songs.contains_key(&song.id)
            && let Some((&oldest, _)) = self.songs.iter().min_by_key(|(_, s)| s.last_played_at)
        {
            self.songs.remove(&oldest);
        }
        let stats = self.songs.entry(song.id).or_default();
        stats.last_played_at = stats.last_played_at.max(now_secs);
        stats.merge_artists(song.artists.iter().map(|a| a.id));
        stats
    }

    /// 新曲目开始，暂停后恢复不重复计数。
    pub fn record_play(&mut self, song: &Song, now_secs: u64) {
        let stats = self.touch(song, now_secs);
        stats.play_count = stats.play_count.saturating_add(1);
    }

    /// 自然播完。
    pub fn record_complete(&mut self, song: &Song, now_secs: u64) {
        let stats = self.touch(song, now_secs);
        stats.completed_count = stats.completed_count.saturating_add(1);
    }

    /// 用户在开头主动切歌。
    pub fn record_skip(&mut self, song: &Song, now_secs: u64) {
        let stats = self.touch(song, now_secs);
        stats.skip_count = stats.skip_count.saturating_add(1);
    }

    /// 用完播与跳过之差估计喜好；分母增加两次中性播放，平滑样本很少的歌手。
    pub fn artist_affinity(&self, artist_id: u64) -> f64 {
        let affinities = self.affinities.get_or_init(|| {
            let mut totals = HashMap::new();
            for song in self.songs.values() {
                for &id in &song.artist_ids {
                    let (score, plays) = totals.entry(id).or_insert((0.0, 2.0));
                    *score += f64::from(song.completed_count) - f64::from(song.skip_count);
                    *plays += f64::from(song.play_count);
                }
            }
            totals
                .into_iter()
                .map(|(id, (score, plays))| (id, (score / plays).clamp(-1.0, 1.0)))
                .collect()
        });
        affinities.get(&artist_id).copied().unwrap_or_default()
    }
}

/// 单次收听行为只传递增量，不在多个进程间覆盖整份快照。
#[derive(Clone, Copy)]
pub(crate) enum Action {
    Play,
    Complete,
    Skip,
}

impl Action {
    /// 在内存视图和待写入增量中应用同样的变更。
    pub(crate) fn apply(self, history: &mut PlayHistory, song: &Song, now: u64) {
        match self {
            Self::Play => history.record_play(song, now),
            Self::Complete => history.record_complete(song, now),
            Self::Skip => history.record_skip(song, now),
        }
    }
}

impl PlayHistory {
    /// 旧版本写入的超大快照在载入时也遵守容量限制。
    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let mut history: Self = serde_json::from_slice(&bytes)?;
        history.prune();
        Ok(history)
    }

    /// 按最后播放时间保留最新记录。
    fn prune(&mut self) {
        if self.songs.len() > MAX_SONGS {
            let mut ages: Vec<_> = self
                .songs
                .iter()
                .map(|(&id, s)| (s.last_played_at, id))
                .collect();
            let excess = ages.len() - MAX_SONGS;
            ages.select_nth_unstable(excess);
            for &(_, id) in &ages[..excess] {
                self.songs.remove(&id);
            }
        }
    }

    /// 持有独立锁文件直至原子替换结束，防止 GUI 和 CLI 同时读改写。
    fn persist_delta(&self, path: &Path) -> io::Result<()> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.lock()?;
        let mut disk = Self::load(path)?;
        for (&id, delta) in &self.songs {
            let stats = disk.songs.entry(id).or_default();
            stats.play_count = stats.play_count.saturating_add(delta.play_count);
            stats.completed_count = stats.completed_count.saturating_add(delta.completed_count);
            stats.skip_count = stats.skip_count.saturating_add(delta.skip_count);
            stats.last_played_at = stats.last_played_at.max(delta.last_played_at);
            stats.merge_artists(delta.artist_ids.iter().copied());
        }
        disk.prune();
        let tmp = path.with_extension(format!(
            "{}.{}.tmp",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let result = (|| {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(&serde_json::to_vec(&disk)?)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        // 文件关闭也会解锁。替换成功后不能因解锁错误重复累加。
        drop(lock);
        result
    }
}

impl SongPlayStats {
    /// 不完整的歌曲信息不应抹掉此前认识的歌手。
    fn merge_artists(&mut self, ids: impl Iterator<Item = u64>) {
        for id in ids {
            if id != 0 && !self.artist_ids.contains(&id) {
                self.artist_ids.push(id);
            }
        }
    }
}

/// 唯一的写线程批量处理到达的行为，播放线程不等文件锁或 fsync。
pub(crate) struct HistoryWriter {
    tx: Option<mpsc::Sender<(Action, Song, u64)>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl HistoryWriter {
    /// 写入失败时保留增量，在下一批事件到达时重试。
    pub(crate) fn new(path: PathBuf) -> io::Result<Self> {
        let (tx, rx) = mpsc::channel::<(Action, Song, u64)>();
        let thread = std::thread::Builder::new()
            .name("ncm-history".into())
            .spawn(move || {
                let mut pending = PlayHistory::default();
                while let Ok(first) = rx.recv() {
                    for (action, song, now) in std::iter::once(first).chain(rx.try_iter()) {
                        action.apply(&mut pending, &song, now);
                    }
                    match pending.persist_delta(&path) {
                        Ok(()) => pending = PlayHistory::default(),
                        Err(e) => tracing::warn!("save play history: {e}"),
                    }
                }
            })?;
        Ok(Self {
            tx: Some(tx),
            thread: Some(thread),
        })
    }

    /// 只排入单次行为，不复制历史表。
    pub(crate) fn send(&self, action: Action, song: &Song, now: u64) {
        if self
            .tx
            .as_ref()
            .unwrap()
            .send((action, song.clone(), now))
            .is_err()
        {
            tracing::warn!("history writer stopped");
        }
    }
}

impl Drop for HistoryWriter {
    /// CLI 正常退出前排空余下的事件。
    fn drop(&mut self) {
        self.tx.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ncm_api::ArtistRef;

    /// 快跳仅计入严格落在阈值内的播放位置。
    #[test]
    fn quick_skip_thresholds() {
        assert!(!is_quick_skip(40_000, 1_000));
        for position in [0, 500, 20_000, 30_000] {
            assert!(!is_quick_skip(40_001, position));
        }
        for position in [501, 19_999] {
            assert!(is_quick_skip(40_001, position));
        }
    }

    /// 跨曲目汇总偏好，结算事件不重复增加播放次数。
    #[test]
    fn tracks_plays_completions_skips_and_artist_affinity() {
        let mut h = PlayHistory::default();
        let mut song = Song {
            id: 1,
            artists: vec![ArtistRef {
                id: 42,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(h.stats(1).is_none());
        h.record_play(&song, 10);
        h.record_complete(&song, 20);
        assert!(h.artist_affinity(42) > 0.0);
        song.id = 2;
        for t in [30, 40] {
            h.record_play(&song, t);
            h.record_skip(&song, t + 1);
        }
        assert_eq!(h.stats(1).unwrap().completed_count, 1);
        assert_eq!(
            h.stats(2).unwrap(),
            &SongPlayStats {
                play_count: 2,
                skip_count: 2,
                last_played_at: 41,
                artist_ids: vec![42],
                ..Default::default()
            }
        );
        assert!(h.artist_affinity(42) < 0.0);
        assert_eq!(h.artist_affinity(99), 0.0);
    }

    /// 磁盘锁被其他写者占用时前台仍可排队，关闭写线程后能读回完整增量。
    #[test]
    fn history_round_trip() {
        let path =
            std::env::temp_dir().join(format!("ncm-roundtrip-{}.json", rand::random::<u64>()));
        let lock = fs::File::create(path.with_extension("lock")).unwrap();
        lock.lock().unwrap();
        let writer = HistoryWriter::new(path.clone()).unwrap();
        let song = Song {
            id: u64::MAX,
            ..Default::default()
        };
        writer.send(Action::Play, &song, 10);
        writer.send(Action::Complete, &song, 200);
        assert!(!path.exists());
        lock.unlock().unwrap();
        drop(lock);
        drop(writer);
        let loaded = PlayHistory::load(&path).unwrap();
        let stats = loaded.stats(song.id).unwrap();
        assert_eq!(
            (
                stats.play_count,
                stats.completed_count,
                stats.last_played_at
            ),
            (1, 1, 200)
        );
        fs::remove_file(&path).unwrap();
        fs::remove_file(path.with_extension("lock")).unwrap();
    }

    /// 两个独立进程同时提交增量，验证锁、时间单调性、去重和退出排空。
    #[test]
    fn cross_process_merge() {
        const FILE: &str = "YETEASE_TEST_HISTORY_PATH";
        if let Some(path) = std::env::var_os(FILE) {
            let id = std::env::var("YETEASE_TEST_ARTIST")
                .unwrap()
                .parse::<u64>()
                .unwrap();
            let writer = HistoryWriter::new(path.into()).unwrap();
            let song = Song {
                id: 23,
                artists: vec![ArtistRef {
                    id,
                    ..Default::default()
                }],
                ..Default::default()
            };
            for _ in 0..5 {
                writer.send(Action::Play, &song, id);
                writer.send(
                    if id == 11 {
                        Action::Complete
                    } else {
                        Action::Skip
                    },
                    &song,
                    id,
                );
            }
            return;
        }
        let dir = std::env::temp_dir().join(format!("ncm-merge-{}", rand::random::<u64>()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("play_history.json");
        let mut children = [11, 22].map(|artist| {
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "history::tests::cross_process_merge"])
                .env(FILE, &path)
                .env("YETEASE_TEST_ARTIST", artist.to_string())
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        });
        for child in &mut children {
            assert!(child.wait().unwrap().success());
        }
        let disk = PlayHistory::load(&path).unwrap();
        let stats = disk.stats(23).unwrap();
        assert_eq!(
            (
                stats.play_count,
                stats.completed_count,
                stats.skip_count,
                stats.last_played_at
            ),
            (10, 5, 5, 22)
        );
        let mut artists = stats.artist_ids.clone();
        artists.sort_unstable();
        assert_eq!(artists, [11, 22]);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        fs::remove_dir_all(dir).unwrap();
    }

    /// 历史超限只保留最近记录，内存计数和磁盘合并均不溢出。
    #[test]
    fn load_prunes_and_counters_saturate() {
        let path = std::env::temp_dir().join(format!("ncm-large-{}.json", rand::random::<u64>()));
        let mut h = PlayHistory::default();
        for id in 0..MAX_SONGS as u64 + 2 {
            h.songs.insert(
                id,
                SongPlayStats {
                    last_played_at: id,
                    ..Default::default()
                },
            );
        }
        h.songs.insert(
            42,
            SongPlayStats {
                last_played_at: 42,
                play_count: u32::MAX,
                completed_count: u32::MAX,
                skip_count: u32::MAX,
                artist_ids: vec![],
            },
        );
        fs::write(&path, serde_json::to_vec(&h).unwrap()).unwrap();
        let mut loaded = PlayHistory::load(&path).unwrap();
        assert_eq!(loaded.songs.len(), MAX_SONGS);
        assert!(
            loaded.stats(0).is_none() && loaded.stats(1).is_none() && loaded.stats(2).is_some()
        );
        let song = Song {
            id: 42,
            ..Default::default()
        };
        let mut delta = PlayHistory::default();
        for h in [&mut loaded, &mut delta] {
            h.record_play(&song, 43);
            h.record_complete(&song, 44);
            h.record_skip(&song, 45);
        }
        delta.persist_delta(&path).unwrap();
        let disk = PlayHistory::load(&path).unwrap();
        for history in [&disk, &loaded] {
            let stats = history.stats(42).unwrap();
            assert_eq!(
                (stats.play_count, stats.completed_count, stats.skip_count),
                (u32::MAX, u32::MAX, u32::MAX)
            );
        }
        fs::remove_file(&path).unwrap();
        fs::remove_file(path.with_extension("lock")).unwrap();
    }
}
