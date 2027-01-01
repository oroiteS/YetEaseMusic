//! 单一队列快照。只保存元数据和本地路径，播放时重新解析音源。

use crate::{Core, Paths, Queue, library::LocalIndex, read_json};
use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Snapshot<Q = Queue> {
    pub queue: Q,
    pub local: LocalIndex,
}

impl Paths {
    /// 启动时读取唯一快照，损坏或缺失时以空队列启动。
    ///
    /// # Returns
    /// 校验过下标的队列以及队列内本地歌曲的文件路径。
    pub(super) fn restore_queue(&self) -> Snapshot {
        read_json::<Snapshot>(&self.data_dir.join("queue.json"))
            .filter(|s| s.queue.valid())
            .unwrap_or_default()
    }
}

impl Core {
    /// 在播放锁内按变更顺序原子替换快照，清空时移除旧文件。
    ///
    /// # Arguments
    /// * `queue` - 已完成选曲或重排的当前队列。
    pub(super) fn save_queue(&self, queue: &Queue) {
        let path = self.paths.data_dir.join("queue.json");
        let result = if queue.songs.is_empty() {
            match fs::remove_file(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                r => r,
            }
        } else {
            let local = self.local.lock().unwrap();
            let paths: LocalIndex = queue
                .songs
                .iter()
                .filter_map(|s| local.get(&s.id).map(|p| (s.id, p.clone())))
                .collect();
            drop(local);
            let tmp = path.with_extension("tmp");
            serde_json::to_vec(&Snapshot {
                queue,
                local: paths,
            })
            .map_err(std::io::Error::from)
            .and_then(|bytes| fs::write(&tmp, bytes))
            .and_then(|()| fs::rename(tmp, &path))
        };
        if let Err(e) = result {
            tracing::warn!("save queue: {e}");
            self.emit(crate::CoreEvent::Notice("播放队列保存失败".into()));
        }
    }
}
