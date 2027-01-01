//! cpal 输出：解码线程写环形缓冲，音频回调读出并施加音量。
//!
//! 优先按音源原生采样率与声道开流；当设备不支持（如 macOS CoreAudio 锁定 44.1 kHz
//! 而播放 48 / 96 kHz 曲目）时自动回退到设备支持的格式，由引擎侧流式重采样。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rtrb::{Producer, RingBuffer};

use crate::Error;

/// 解码线程与音频回调共享的状态。
#[derive(Default)]
pub struct Shared {
    /// f32 位模式
    pub volume: AtomicU32,
    pub paused: AtomicBool,
    /// 回调实际播放出去的帧数（用于计算进度）
    pub played_frames: AtomicU64,
    /// 解码线程递增以请求清空缓冲；回调处理后写回 `flush_ack`
    pub flush_req: AtomicU64,
    pub flush_ack: AtomicU64,
}

impl Shared {
    pub fn new(volume: f32) -> Arc<Self> {
        let s = Self::default();
        s.volume.store(volume.to_bits(), Ordering::Relaxed);
        Arc::new(s)
    }
}

pub struct Output {
    /// 音源请求的原生格式，用于判断切歌时能否复用现有流
    pub requested_rate: u32,
    pub requested_channels: u16,
    /// 设备实际打开的格式
    pub sample_rate: u32,
    pub channels: u16,
    producer: Producer<f32>,
    /// 仅属于本次开流，旧设备的延迟报错不会污染新流。
    failed: Arc<AtomicBool>,
    _stream: cpal::Stream,
}

impl Output {
    pub fn open(
        requested_rate: u32,
        requested_channels: u16,
        shared: Arc<Shared>,
    ) -> Result<Self, Error> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| Error::Output("no output device".into()))?;
        let candidates = candidate_configs(&device, requested_rate, requested_channels);
        let mut last_err = None;
        for (sample_rate, channels) in candidates {
            match Self::try_open(
                &device,
                requested_rate,
                requested_channels,
                sample_rate,
                channels,
                shared.clone(),
            ) {
                Ok(out) => {
                    if sample_rate != requested_rate || channels != requested_channels {
                        tracing::info!(
                            requested_rate,
                            requested_channels,
                            sample_rate,
                            channels,
                            "audio output negotiated fallback config"
                        );
                    }
                    return Ok(out);
                }
                Err(e) => {
                    tracing::debug!(
                        sample_rate,
                        channels,
                        "audio output config rejected: {e}"
                    );
                    last_err = Some(e);
                }
            }
        }
        Err(last_err.unwrap_or_else(|| Error::Output("no supported output config".into())))
    }

    fn try_open(
        device: &cpal::Device,
        requested_rate: u32,
        requested_channels: u16,
        sample_rate: u32,
        channels: u16,
        shared: Arc<Shared>,
    ) -> Result<Self, Error> {
        let config = cpal::StreamConfig {
            channels,
            sample_rate,
            buffer_size: cpal::BufferSize::Default,
        };
        // 约 0.5 秒缓冲：足够抗抖动，暂停/跳转的延迟也可接受
        let cap = (sample_rate as usize / 2).max(1024) * channels as usize;
        let (producer, mut consumer) = RingBuffer::<f32>::new(cap);
        let ch = channels as u64;
        let s = shared.clone();
        let failed = Arc::new(AtomicBool::new(false));
        let error_flag = failed.clone();
        let stream = device
            .build_output_stream::<f32, _, _>(
                config,
                move |data: &mut [f32], _| {
                    let req = s.flush_req.load(Ordering::Acquire);
                    if req != s.flush_ack.load(Ordering::Relaxed) {
                        let n = consumer.slots();
                        if let Ok(chunk) = consumer.read_chunk(n) {
                            chunk.commit_all();
                        }
                        s.flush_ack.store(req, Ordering::Release);
                    }
                    if s.paused.load(Ordering::Relaxed) {
                        data.fill(0.0);
                        return;
                    }
                    let vol = f32::from_bits(s.volume.load(Ordering::Relaxed));
                    let n = data.len().min(consumer.slots());
                    // 只消费整帧，避免左右声道错位
                    let n = n - n % ch as usize;
                    if let Ok(chunk) = consumer.read_chunk(n) {
                        let (a, b) = chunk.as_slices();
                        for (d, x) in data.iter_mut().zip(a.iter().chain(b)) {
                            *d = x * vol;
                        }
                        chunk.commit_all();
                    }
                    data[n..].fill(0.0);
                    s.played_frames.fetch_add(n as u64 / ch, Ordering::Relaxed);
                },
                move |e| {
                    error_flag.store(true, Ordering::Release);
                    tracing::warn!("audio output error: {e}");
                },
                None,
            )
            .map_err(|e| Error::Output(e.to_string()))?;
        stream.play().map_err(|e| Error::Output(e.to_string()))?;
        Ok(Self {
            requested_rate,
            requested_channels,
            sample_rate,
            channels,
            producer,
            failed,
            _stream: stream,
        })
    }

    /// 查询底层设备是否已报告错误。
    ///
    /// # Returns
    /// 为真时必须丢弃这个输出流。
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    /// 尽可能多地写入，返回写入的样本数（总是整帧）。
    pub fn write(&mut self, samples: &[f32]) -> usize {
        let ch = self.channels as usize;
        let n = samples.len().min(self.producer.slots());
        let n = n - n % ch;
        if n == 0 {
            return 0;
        }
        if let Ok(mut chunk) = self.producer.write_chunk(n) {
            let (a, b) = chunk.as_mut_slices();
            let (sa, sb) = samples[..n].split_at(a.len());
            a.copy_from_slice(sa);
            b.copy_from_slice(sb);
            chunk.commit_all();
        }
        n
    }

    /// 缓冲里还没播出去的样本数
    pub fn queued(&self) -> usize {
        self.producer.buffer().capacity() - self.producer.slots()
    }
}

/// 生成按优先级排序的候选 (sample_rate, channels)：
/// 1. 音源原生配置（支持时零重采样）
/// 2. 设备支持范围中同声道且采样率最接近的配置
/// 3. 设备当前默认输出配置（macOS CoreAudio 始终接受）
fn candidate_configs(
    device: &cpal::Device,
    requested_rate: u32,
    requested_channels: u16,
) -> Vec<(u32, u16)> {
    let mut out = vec![(requested_rate, requested_channels)];
    let mut push_unique = |pair: (u32, u16)| {
        if pair.0 > 0 && pair.1 > 0 && !out.contains(&pair) {
            out.push(pair);
        }
    };
    if let Ok(ranges) = device.supported_output_configs() {
        let mut best: Option<(u32, u32)> = None; // (distance, rate)
        for r in ranges {
            if r.channels() != requested_channels {
                continue;
            }
            let min = r.min_sample_rate();
            let max = r.max_sample_rate();
            let clamped = requested_rate.clamp(min, max);
            let dist = clamped.abs_diff(requested_rate);
            if best.is_none_or(|(d, _)| dist < d) {
                best = Some((dist, clamped));
            }
        }
        if let Some((_, rate)) = best {
            push_unique((rate, requested_channels));
        }
    }
    if let Ok(def) = device.default_output_config() {
        let cfg = def.config();
        push_unique((cfg.sample_rate, cfg.channels));
    }
    out
}
