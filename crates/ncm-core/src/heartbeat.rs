//! 心动模式以常听歌曲、自建歌单和红心为独立来源，续播时重新读取收听历史。

use crate::{Core, PlayHistory, Result, history::DAY, library::is_local, recommend};
use futures_util::future::join_all;
use ncm_api::Song;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::time::timeout;

/// 只随当前心动队列保存少量歌曲编号，供后续批次重新抽样。
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct HeartbeatSources {
    liked_playlist: u64,
    liked: Vec<u64>,
    created: Vec<u64>,
}

/// 从常听曲目中加权抽样，无放回地选取最多三首。
///
/// # Arguments
/// * `history` - 本机播放记录，至少两次非快跳播放才计入。
/// * `now` - 当前 Unix 秒，用于降低久未播放歌曲的权重。
///
/// # Returns
/// 仅含线上歌曲编号，完整播放加权，跳过占多数的歌不入选。
fn frequent(history: &PlayHistory, now: u64) -> Vec<u64> {
    let mut candidates = Vec::new();
    for (id, stats) in history.entries() {
        let plays = stats.play_count.saturating_sub(stats.skip_count);
        if id == 0 || is_local(id) || plays < 2 || stats.skip_count > plays {
            continue;
        }
        let age = now.saturating_sub(stats.last_played_at) as f64 / DAY as f64;
        let weight = (f64::from(plays) + f64::from(stats.completed_count)) / (1.0 + age / 90.0);
        candidates.push((weight, id));
    }
    // 先限制到最常听的 20 首，避免大量只听过两次的歌曲淹没常听曲目。
    candidates.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    candidates.truncate(20);
    candidates.sort_by_cached_key(|&(weight, _)| {
        std::cmp::Reverse(rand::random::<f64>().powf(1.0 / weight).to_bits())
    });
    candidates.into_iter().take(3).map(|(_, id)| id).collect()
}

impl HeartbeatSources {
    /// 各来源先取一首，缺少来源或重合时由其他来源补足三个位置。
    ///
    /// # Arguments
    /// * `history` - 当前本机历史。
    /// * `now` - 当前 Unix 秒。
    /// * `current` - 当前歌曲，若已点红心则在红心来源内优先考虑。
    ///
    /// # Returns
    /// 去重的种子编号及可选的红心歌单编号，仅红心来源使用心动接口。
    fn seeds(
        &self,
        history: &PlayHistory,
        now: u64,
        current: Option<u64>,
    ) -> Vec<(u64, Option<u64>)> {
        let mut created = self.created.clone();
        created.shuffle(&mut rand::rng());
        let liked = recommend::pick_heartbeat_seeds(current, &self.liked, history, 3, now);
        let mut pools = [
            frequent(history, now).into_iter(),
            created.into_iter(),
            liked.into_iter(),
        ];
        let mut result: Vec<(u64, Option<u64>)> = Vec::new();
        for _ in 0..3 {
            for (source, pool) in pools.iter_mut().enumerate() {
                if let Some(id) = pool.find(|&id| {
                    id != 0 && !is_local(id) && !result.iter().any(|&(used, _)| used == id)
                }) {
                    let playlist = (source == 2
                        && self.liked_playlist != 0
                        && !result.iter().any(|(_, p)| p.is_some()))
                    .then_some(self.liked_playlist);
                    result.push((id, playlist));
                    if result.len() == 3 {
                        return result;
                    }
                }
            }
        }
        result
    }
}

impl Core {
    /// 随机抽取至多两张自建歌单，并行读取曲目编号，每张最多留十二首。
    ///
    /// # Arguments
    /// * `liked_playlist` - 红心歌单编号，零表示不可用。
    /// * `liked` - 账号红心歌曲编号。
    /// * `created` - 仅包含用户自建的非空歌单编号。
    ///
    /// # Returns
    /// 本次会话可复用的来源样本，单个请求超时不影响其他来源。
    pub async fn heartbeat_sources(
        &self,
        liked_playlist: u64,
        liked: Vec<u64>,
        mut created: Vec<u64>,
    ) -> HeartbeatSources {
        created.shuffle(&mut rand::rng());
        let requests = created.into_iter().take(2).map(|id| async move {
            let mut ids = timeout(Duration::from_secs(3), self.api.playlist_track_ids(id))
                .await
                .ok()
                .and_then(std::result::Result::ok)
                .unwrap_or_default();
            ids.shuffle(&mut rand::rng());
            ids.truncate(12);
            ids
        });
        let created = join_all(requests).await.into_iter().flatten().collect();
        let current = self.current_song().map(|s| s.id);
        let liked = self
            .with_history(|h, now| recommend::pick_heartbeat_seeds(current, &liked, h, 24, now));
        HeartbeatSources {
            liked_playlist,
            liked,
            created,
        }
    }

    /// 并行获取多来源推荐，排除当前曲目和种子，再按历史重排。
    ///
    /// # Arguments
    /// * `sources` - 本次心动的歌单和红心样本。
    /// * `continuing` - 续播时额外使用上一批的末曲，维持相邻批次的关联。
    ///
    /// # Returns
    /// 可直接开始播放的新曲目列表。
    ///
    /// # Errors
    /// 所有来源均无结果且每日推荐请求失败时返回接口错误。
    pub async fn heartbeat_batch(
        &self,
        sources: &HeartbeatSources,
        continuing: bool,
    ) -> Result<Vec<Song>> {
        let current = self.current_song().map(|s| s.id);
        let mut seeds = self.with_history(|h, now| sources.seeds(h, now, current));
        if continuing
            && let Some(id) = current
            && !is_local(id)
            && !seeds.iter().any(|s| s.0 == id)
        {
            seeds.push((id, None));
        }
        let requests = seeds.iter().map(|&(id, playlist)| async move {
            let request = async {
                match playlist {
                    Some(pid) => self.api.intelligence_list(id, pid).await,
                    None => self.api.similar_songs(id).await,
                }
            };
            timeout(Duration::from_secs(4), request)
                .await
                .ok()
                .and_then(std::result::Result::ok)
                .unwrap_or_default()
        });
        let mut batches = join_all(requests).await;
        for batch in &mut batches {
            batch.retain(|s| Some(s.id) != current && !seeds.iter().any(|seed| seed.0 == s.id));
        }
        if batches.iter().all(Vec::is_empty) {
            batches.push(self.daily_songs_reranked().await?);
        }
        Ok(self.with_history(|h, now| recommend::build_heartbeat_queue(None, batches, h, now)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LOCAL_BIT;

    /// 设置指定播放次数、完播次数和快跳次数，构造常听候选。
    fn record(h: &mut PlayHistory, id: u64, plays: usize, completed: usize, skipped: usize) {
        let song = Song {
            id,
            ..Default::default()
        };
        for _ in 0..plays {
            h.record_play(&song, DAY);
        }
        for _ in 0..completed {
            h.record_complete(&song, DAY);
        }
        for _ in 0..skipped {
            h.record_skip(&song, DAY);
        }
    }

    /// 没有点红心时仍能同时利用常听和自建歌单，排除本地文件、快跳和仅播放一次的歌。
    #[test]
    fn without_likes_uses_history_and_created_lists() {
        let mut history = PlayHistory::default();
        record(&mut history, 1, 4, 3, 1);
        record(&mut history, 2, 1, 1, 0);
        record(&mut history, 3, 6, 2, 4);
        record(&mut history, LOCAL_BIT | 4, 12, 12, 0);
        let sources = HeartbeatSources {
            created: vec![5],
            ..Default::default()
        };
        assert_eq!(sources.seeds(&history, DAY, None), [(1, None), (5, None)]);
        assert_eq!(
            sources.seeds(&PlayHistory::default(), DAY, None),
            [(5, None)]
        );
        assert_eq!(
            HeartbeatSources::default().seeds(&history, DAY, None),
            [(1, None)]
        );
    }

    /// 三类来源同时存在时各取一首，只有红心种子使用对应的心动接口。
    #[test]
    fn all_sources_survive_serialization_and_contribute() {
        let mut h = PlayHistory::default();
        record(&mut h, 1, 7, 5, 0);
        let sources = HeartbeatSources {
            liked_playlist: 17,
            liked: vec![3, 4],
            created: vec![2, 1],
        };
        let restored: HeartbeatSources =
            serde_json::from_slice(&serde_json::to_vec(&sources).unwrap()).unwrap();
        assert_eq!(
            restored.seeds(&h, DAY, Some(3)),
            [(1, None), (2, None), (3, Some(17))]
        );
    }

    /// 来源重复时只请求一次，空历史、空歌单可以回退至每日推荐。
    #[test]
    fn duplicate_seeds_do_not_consume_extra_slots() {
        let h = PlayHistory::default();
        let sources = HeartbeatSources {
            created: vec![7, 7, 7],
            liked: vec![7, 8],
            liked_playlist: 4,
        };
        assert_eq!(sources.seeds(&h, DAY, Some(7)), [(7, None), (8, Some(4))]);
        assert!(HeartbeatSources::default().seeds(&h, DAY, None).is_empty());
    }
}
