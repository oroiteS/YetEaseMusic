//! 保留服务端相关性，在本地按收听历史调整候选顺序。

use std::collections::HashSet;

use ncm_api::Song;

use crate::history::{DAY, PlayHistory};
use crate::queue::{primary_artist, spread_artists};

/// 服务端排名平缓衰减；近期播放、反复跳过的影响大于歌手偏好。
fn score(song: &Song, rank: usize, history: &PlayHistory, now: u64) -> f64 {
    let mut score = 1.0 / (1.0 + rank as f64 * 0.025);
    if let Some(artist) = primary_artist(song) {
        score += 0.12 * history.artist_affinity(artist);
    }
    let Some(stats) = history.stats(song.id).filter(|s| s.play_count > 0) else {
        return score + 0.45;
    };
    let age = now.saturating_sub(stats.last_played_at);
    if age < DAY {
        score -= 1.2;
    } else if age < 3 * DAY {
        score -= 0.65;
    }
    score -= (f64::from(stats.play_count).ln() * 0.06).min(0.35);
    if stats.skip_count > stats.completed_count {
        score -= 1.0;
    }
    score
}

/// 按首次出现的位置计分并稳定排序。心动模式的首曲参与歌手去重，但不参与排名。
fn rerank(
    songs: Vec<Song>,
    exclude: Option<u64>,
    previous: Option<u64>,
    history: &PlayHistory,
    now: u64,
) -> Vec<Song> {
    let mut seen = HashSet::new();
    let mut ranked: Vec<_> = songs
        .into_iter()
        .enumerate()
        .filter(|(_, song)| Some(song.id) != exclude && seen.insert(song.id))
        .map(|(rank, song)| (score(&song, rank, history, now), song))
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut list: Vec<_> = ranked.into_iter().map(|(_, song)| song).collect();
    spread_artists(&mut list, previous, 1, primary_artist);
    list
}

/// 将每日推荐中的新歌和偏好歌手适当前移。
pub fn rerank_daily_songs(songs: Vec<Song>, history: &PlayHistory, now_secs: u64) -> Vec<Song> {
    rerank(songs, None, None, history, now_secs)
}

/// 从相似歌曲中移除种子，再按本地偏好排序。
pub fn rerank_similar_songs(
    songs: Vec<Song>,
    seed_id: u64,
    history: &PlayHistory,
    now_secs: u64,
) -> Vec<Song> {
    rerank(songs, Some(seed_id), None, history, now_secs)
}

/// 优先选当前红心曲目，再从未听、久未播放、近期播放三个池中依次取样。
pub fn pick_heartbeat_seeds(
    current_song_id: Option<u64>,
    liked_ids: &[u64],
    history: &PlayHistory,
    max_seeds: usize,
    now_secs: u64,
) -> Vec<u64> {
    if max_seeds == 0 {
        return Vec::new();
    }
    let mut liked: HashSet<u64> = liked_ids.iter().copied().collect();
    let mut seeds = Vec::new();
    if let Some(id) = current_song_id.filter(|id| liked.remove(id)) {
        seeds.push(id);
    }
    let mut candidates: Vec<_> = liked
        .into_iter()
        .map(|id| {
            let stats = history.stats(id).filter(|s| s.play_count > 0);
            let (tier, time) = match stats {
                None => (0, 0),
                Some(s) if now_secs.saturating_sub(s.last_played_at) >= 3 * DAY => {
                    (1, s.last_played_at)
                }
                Some(s) => (2, s.last_played_at),
            };
            (tier, time, id)
        })
        .collect();
    candidates.sort_unstable();
    let artist = |id| {
        history
            .stats(id)
            .and_then(|s| s.artist_ids.first())
            .copied()
    };
    while seeds.len() < max_seeds && !candidates.is_empty() {
        let tier = candidates[0].0;
        let count = candidates.partition_point(|c| c.0 == tier);
        // 未听过的机会相同；听过的从最久未听的前 20% 里选，最多 20 首。
        let pool = if tier == 0 {
            count
        } else {
            count.div_ceil(5).min(20)
        };
        let mut index = rand::random_range(0..pool);
        if tier != 0 {
            // 能知道歌手时优先换一个，未知的歌手不参与排重。
            index = (0..pool)
                .map(|offset| (index + offset) % pool)
                .find(|&i| {
                    artist(candidates[i].2)
                        .is_none_or(|a| !seeds.iter().any(|&s| artist(s) == Some(a)))
                })
                .unwrap_or(index);
        }
        seeds.push(candidates.remove(index).2);
    }
    seeds
}

/// 按各批次的原始名次交错合并，避免第一批占满前排，再去重、重排并固定首曲。
pub fn build_heartbeat_queue(
    seed_song: Option<Song>,
    batches: Vec<Vec<Song>>,
    history: &PlayHistory,
    now_secs: u64,
) -> Vec<Song> {
    let mut batches: Vec<_> = batches.into_iter().map(Vec::into_iter).collect();
    let mut merged = Vec::new();
    while !batches.is_empty() {
        merged.extend(batches.iter_mut().filter_map(Iterator::next));
        batches.retain(|batch| !batch.as_slice().is_empty());
    }
    let list = rerank(
        merged,
        seed_song.as_ref().map(|s| s.id),
        seed_song.as_ref().and_then(primary_artist),
        history,
        now_secs,
    );
    seed_song.into_iter().chain(list).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ncm_api::ArtistRef;

    const NOW: u64 = 30 * DAY;

    /// 构造带主歌手的候选曲目。
    fn song(id: u64, artist: u64) -> Song {
        Song {
            id,
            artists: vec![ArtistRef {
                id: artist,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    /// 按顺序取出歌曲 ID。
    fn ids(list: &[Song]) -> Vec<u64> {
        list.iter().map(|s| s.id).collect()
    }

    /// 1 刚听过，2 很久以前被跳过，3 和 4 属于同一歌手。
    fn candidates() -> (Vec<Song>, PlayHistory) {
        let list = vec![
            song(1, 10),
            song(2, 20),
            song(3, 30),
            song(4, 30),
            song(5, 40),
            song(3, 50),
        ];
        let mut h = PlayHistory::default();
        h.record_play(&list[0], NOW - 100);
        h.record_play(&list[1], DAY);
        h.record_skip(&list[1], DAY + 1);
        (list, h)
    }

    /// 近期播放和跳过的曲目靠后，保留重复 ID 的首份资料，分开同歌手新曲。
    #[test]
    fn daily_demotes_recent_and_skipped_and_spreads_artists() {
        let (list, h) = candidates();
        let ranked = rerank_daily_songs(list, &h, NOW);
        assert_eq!(ids(&ranked), [3, 5, 4, 2, 1]);
        assert_eq!(primary_artist(&ranked[0]), Some(30));
    }

    /// 冷却在 24 小时后逐渐减弱，过量播放有轻微惩罚，喜爱歌手有加分。
    #[test]
    fn score_balances_recency_frequency_and_artist_affinity() {
        let mut h = PlayHistory::default();
        let track = song(1, 10);
        h.record_play(&track, DAY);
        assert!(score(&track, 0, &h, 2 * DAY) > score(&track, 0, &h, DAY));
        assert!(score(&track, 0, &h, 4 * DAY) > score(&track, 0, &h, 2 * DAY));
        let once = score(&track, 0, &h, NOW);
        h.record_play(&track, DAY);
        assert!(score(&track, 0, &h, NOW) < once);
        h.record_complete(&track, DAY + 100);
        assert!(score(&song(2, 10), 0, &h, NOW) > score(&song(3, 20), 0, &h, NOW));
    }

    /// 排除所有种子副本，并让新发现优先于近期和跳过的曲目。
    #[test]
    fn similar_excludes_seed_and_demotes_recent_and_skipped() {
        let (list, h) = candidates();
        assert_eq!(ids(&rerank_similar_songs(list, 3, &h, NOW)), [4, 5, 2, 1]);
    }

    /// 当前红心曲目固定在首位，余下优先未听和最久未听的不同曲目。
    #[test]
    fn heartbeat_prefers_fresh_unique_seeds() {
        let mut h = PlayHistory::default();
        h.record_play(&song(1, 1), NOW);
        h.record_play(&song(2, 2), NOW - 5);
        h.record_play(&song(3, 3), DAY);
        h.record_play(&song(4, 4), 10 * DAY);
        let liked = [1, 2, 3, 4, 5, 5];
        assert_eq!(pick_heartbeat_seeds(Some(1), &liked, &h, 3, NOW), [1, 5, 3]);
        assert_eq!(pick_heartbeat_seeds(Some(9), &liked, &h, 3, NOW), [5, 3, 4]);
        assert!(pick_heartbeat_seeds(Some(1), &liked, &h, 0, NOW).is_empty());
        assert!(pick_heartbeat_seeds(None, &[], &h, 3, NOW).is_empty());
        let seeds = pick_heartbeat_seeds(None, &[1, 2, 5, 5, 6, 7], &h, 3, NOW);
        assert_eq!(
            seeds.into_iter().collect::<HashSet<_>>(),
            HashSet::from([5, 6, 7])
        );
    }

    /// 空补充批次不影响结果，主种子只出现一次，批次间同歌手错开。
    #[test]
    fn heartbeat_interleaves_deduplicates_and_pins_seed() {
        let (list, h) = candidates();
        let batches = vec![list, vec![], vec![song(6, 60), song(3, 30), song(7, 70)]];
        let ranked = build_heartbeat_queue(Some(song(7, 30)), batches, &h, NOW);
        assert_eq!(ids(&ranked)[..3], [7, 6, 3]);
        assert_eq!(ranked.len(), 7);
        assert_eq!(ids(&ranked).into_iter().collect::<HashSet<_>>().len(), 7);
        assert!(ranked[5..].iter().all(|s| s.id <= 2));
        let unpinned = build_heartbeat_queue(
            None,
            vec![vec![song(3, 30), song(4, 40)], vec![song(5, 50)]],
            &h,
            NOW,
        );
        assert_eq!(ids(&unpinned), [3, 5, 4]);
    }
}
