//! 每天首次成功取歌后固定最终顺序，避免收听记录变化导致当天反复重排。

use crate::{Core, Result, read_json, recommend, write_json};
use ncm_api::Song;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;

#[derive(Serialize, Deserialize)]
struct Daily {
    day: i32,
    session: String,
    songs: Vec<Song>,
}

impl Daily {
    /// 按本地日历和登录会话匹配快照。
    ///
    /// # Arguments
    /// * `day` - 当前本地日期的日序数。
    /// * `session` - 当前登录凭据的摘要。
    ///
    /// # Returns
    /// 只有同一天、同一会话的非空结果可以复用。
    fn matches(&self, day: i32, session: &str) -> bool {
        self.day == day && self.session == session && !self.songs.is_empty()
    }
}

impl Core {
    /// 串行处理来自不同页面的请求，复用当天已经重排好的推荐。
    ///
    /// # Returns
    /// 今日曲目，保留首次成功加载时的顺序。
    ///
    /// # Errors
    /// 缓存未命中且服务请求失败时返回接口错误，允许下次重试。
    pub async fn daily_songs_reranked(&self) -> Result<Vec<Song>> {
        let day = OffsetDateTime::now_local()
            .unwrap_or_else(|_| OffsetDateTime::now_utc())
            .date()
            .to_julian_day();
        self.daily_for_day(day, self.api.daily_songs()).await
    }

    /// 在日期检查和写入之间串行化并发请求，命中缓存时不会轮询取歌任务。
    ///
    /// # Arguments
    /// * `day` - 进入页面时的本地日期。
    /// * `fetch` - 尚未执行的每日推荐请求。
    ///
    /// # Returns
    /// 已持久化的当日推荐或本次获取的最终排序。
    ///
    /// # Errors
    /// 首次取歌失败时传递接口错误，不会覆盖已有快照。
    async fn daily_for_day(
        &self,
        day: i32,
        fetch: impl Future<Output = ncm_api::Result<Vec<Song>>>,
    ) -> Result<Vec<Song>> {
        let _guard = self.daily_lock.lock().await;
        let session = self
            .api
            .session()
            .cookies
            .get("MUSIC_U")
            .map(|v| hex::encode(Sha256::digest(v.as_bytes())))
            .unwrap_or_default();
        let path = self.paths.data_dir.join("daily.json");
        if let Some(cache) = read_json::<Daily>(&path)
            && cache.matches(day, &session)
        {
            return Ok(cache.songs);
        }
        let songs = fetch.await?;
        let songs = self.with_history(|h, now| recommend::rerank_daily_songs(songs, h, now));
        let daily = Daily {
            day,
            session,
            songs,
        };
        if !daily.songs.is_empty()
            && let Err(e) = write_json(&path, &daily)
        {
            tracing::warn!("save daily: {e}");
        }
        Ok(daily.songs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 并发首次打开只执行一次请求，重启后命中同日结果，次日允许失败重试。
    #[tokio::test]
    async fn cache_survives_restart_and_refreshes_once() {
        let dir = std::env::temp_dir().join(format!("ncm-daily-{}", rand::random::<u64>()));
        let paths = crate::Paths {
            data_dir: dir.clone(),
            cache_dir: dir.join("cache"),
        };
        let core = Core::new(paths.clone()).unwrap();
        let calls = std::cell::Cell::new(0);
        let fetch = || async {
            calls.set(calls.get() + 1);
            tokio::task::yield_now().await;
            Ok(vec![Song {
                id: calls.get(),
                ..Default::default()
            }])
        };
        let (a, b) = tokio::join!(
            core.daily_for_day(1, fetch()),
            core.daily_for_day(1, fetch())
        );
        assert_eq!(a.unwrap(), b.unwrap());
        assert_eq!(calls.get(), 1);
        drop(core);
        let core = Core::new(paths).unwrap();
        assert_eq!(core.daily_for_day(1, fetch()).await.unwrap()[0].id, 1);
        assert_eq!(calls.get(), 1);
        let failed = async { Err(ncm_api::Error::Decode("test".into())) };
        assert!(core.daily_for_day(2, failed).await.is_err());
        assert_eq!(core.daily_for_day(2, fetch()).await.unwrap()[0].id, 2);
        assert_eq!(core.daily_for_day(2, fetch()).await.unwrap()[0].id, 2);
        assert_eq!(calls.get(), 2);
        drop(core);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// 持久化保留顺序，跨日、切换登录或空结果均不命中。
    #[test]
    fn daily_snapshot_expires() {
        let list = Daily {
            day: 42,
            session: "a".into(),
            songs: vec![
                Song {
                    id: 9,
                    ..Default::default()
                },
                Song {
                    id: 2,
                    ..Default::default()
                },
            ],
        };
        let mut loaded: Daily =
            serde_json::from_slice(&serde_json::to_vec(&list).unwrap()).unwrap();
        assert!(loaded.matches(42, "a"));
        assert_eq!(loaded.songs[0].id, 9);
        assert!(!loaded.matches(43, "a"));
        assert!(!loaded.matches(42, "b"));
        loaded.songs.clear();
        assert!(!loaded.matches(42, "a"));
    }
}
