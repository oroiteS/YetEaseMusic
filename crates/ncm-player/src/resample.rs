//! 流式重采样与声道转换（零外部依赖）。
//!
//! 当输出设备不接受音源原生采样率或声道数（例如 macOS 蓝牙耳机 / 内置扬声器锁定在
//! 44.1 kHz 而播放 48 kHz / 96 kHz 无损曲目）时，将解码后的交错 f32 样本转换到设备协商格式。

pub struct AudioConverter {
    src_rate: u32,
    src_channels: usize,
    dst_rate: u32,
    dst_channels: usize,
    /// 跨分片保留的交错帧（目标声道数），前置 1 帧作为 Catmull-Rom 左边界
    buf: Vec<f32>,
    /// 下一输出帧在 `buf` 中的浮点帧位置（从 1.0 开始）
    pos: f64,
    seeded: bool,
    chan_scratch: Vec<f32>,
}

impl AudioConverter {
    pub fn new(src_rate: u32, src_channels: u16, dst_rate: u32, dst_channels: u16) -> Self {
        Self {
            src_rate: src_rate.max(1),
            src_channels: (src_channels as usize).max(1),
            dst_rate: dst_rate.max(1),
            dst_channels: (dst_channels as usize).max(1),
            buf: Vec::new(),
            pos: 1.0,
            seeded: false,
            chan_scratch: Vec::new(),
        }
    }

    pub fn is_passthrough(&self) -> bool {
        self.src_rate == self.dst_rate && self.src_channels == self.dst_channels
    }

    pub fn reset(&mut self) {
        self.buf.clear();
        self.pos = 1.0;
        self.seeded = false;
    }

    /// 转换一段交错样本，结果写入 `out`（先清空 `out`）。
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        out.clear();
        if input.is_empty() {
            return;
        }
        if self.is_passthrough() {
            out.extend_from_slice(input);
            return;
        }
        let dst_ch = self.dst_channels;
        if self.src_rate == self.dst_rate {
            convert_channels(input, self.src_channels, dst_ch, out);
            return;
        }

        // 先转到目标声道数，再做流式 Catmull-Rom 三次插值重采样
        let converted: &[f32] = if self.src_channels == dst_ch {
            input
        } else {
            self.chan_scratch.clear();
            convert_channels(input, self.src_channels, dst_ch, &mut self.chan_scratch);
            &self.chan_scratch
        };
        let frames_in = converted.len() / dst_ch;
        if frames_in == 0 {
            return;
        }
        if !self.seeded {
            // 复制首帧作为 y[-1] 边界
            self.buf.extend_from_slice(&converted[..dst_ch]);
            self.seeded = true;
        }
        self.buf.extend_from_slice(&converted[..frames_in * dst_ch]);
        self.drain_interpolated(out);
    }

    /// 曲目到达 EOF 时冲刷尾部剩余帧，追加写入 `out`。
    pub fn flush(&mut self, out: &mut Vec<f32>) {
        if self.is_passthrough() || self.src_rate == self.dst_rate || !self.seeded {
            return;
        }
        let ch = self.dst_channels;
        let total = self.buf.len() / ch;
        if total < 2 {
            return;
        }
        let last_start = (total - 1) * ch;
        let last: Vec<f32> = self.buf[last_start..last_start + ch].to_vec();
        // 补两帧右边界，使最后一个真实输入帧也能平滑插值输出
        self.buf.extend_from_slice(&last);
        self.buf.extend_from_slice(&last);
        self.drain_interpolated(out);
        self.reset();
    }

    fn drain_interpolated(&mut self, out: &mut Vec<f32>) {
        let ch = self.dst_channels;
        let total_frames = self.buf.len() / ch;
        if total_frames < 4 {
            return;
        }
        let step = self.src_rate as f64 / self.dst_rate as f64;
        let limit = (total_frames - 2) as f64;
        while self.pos < limit {
            let i = self.pos.floor() as usize;
            let t = (self.pos - i as f64) as f32;
            let b0 = (i - 1) * ch;
            let b1 = i * ch;
            let b2 = (i + 1) * ch;
            let b3 = (i + 2) * ch;
            for c in 0..ch {
                let y0 = self.buf[b0 + c];
                let y1 = self.buf[b1 + c];
                let y2 = self.buf[b2 + c];
                let y3 = self.buf[b3 + c];
                let a0 = -0.5 * y0 + 1.5 * y1 - 1.5 * y2 + 0.5 * y3;
                let a1 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
                let a2 = -0.5 * y0 + 0.5 * y2;
                let a3 = y1;
                let sample = ((a0 * t + a1) * t + a2) * t + a3;
                out.push(sample.clamp(-1.0, 1.0));
            }
            self.pos += step;
        }
        let drop_frames = (self.pos.floor() as usize).saturating_sub(1);
        if drop_frames > 0 && drop_frames < total_frames {
            self.buf.drain(..drop_frames * ch);
            self.pos -= drop_frames as f64;
        }
    }
}

fn convert_channels(input: &[f32], src_ch: usize, dst_ch: usize, out: &mut Vec<f32>) {
    let frames = input.len() / src_ch;
    out.reserve(frames * dst_ch);
    for frame in input.chunks_exact(src_ch) {
        if src_ch == 1 {
            let s = frame[0];
            if dst_ch == 2 {
                out.push(s);
                out.push(s);
            } else {
                for c in 0..dst_ch {
                    out.push(if c < 2 { s } else { 0.0 });
                }
            }
        } else if dst_ch == 1 {
            let sum: f32 = frame.iter().copied().sum();
            out.push((sum / src_ch as f32).clamp(-1.0, 1.0));
        } else if src_ch >= dst_ch {
            out.extend_from_slice(&frame[..dst_ch]);
        } else {
            out.extend_from_slice(frame);
            for _ in src_ch..dst_ch {
                out.push(0.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passthrough_preserves_samples() {
        let mut c = AudioConverter::new(44100, 2, 44100, 2);
        assert!(c.is_passthrough());
        let src = vec![0.1, -0.2, 0.3, -0.4];
        let mut out = Vec::new();
        c.process(&src, &mut out);
        assert_eq!(out, src);
    }

    #[test]
    fn resamples_48k_to_44100_across_chunks_accurately() {
        let src_rate = 48_000u32;
        let dst_rate = 44_100u32;
        let freq = 440.0f64;
        let mut src = Vec::with_capacity(src_rate as usize * 2);
        for i in 0..src_rate as usize {
            let v = (2.0 * std::f64::consts::PI * freq * i as f64 / src_rate as f64).sin() as f32;
            src.push(v);
            src.push(-v);
        }

        let mut conv = AudioConverter::new(src_rate, 2, dst_rate, 2);
        let mut out = Vec::new();
        let mut tmp = Vec::new();
        for chunk in src.chunks(1024 * 2) {
            conv.process(chunk, &mut tmp);
            out.extend_from_slice(&tmp);
        }
        conv.flush(&mut out);

        let out_frames = out.len() / 2;
        assert!(
            out_frames.abs_diff(dst_rate as usize) <= 4,
            "expected ~{dst_rate} frames, got {out_frames}"
        );

        // 跳过首尾 10 帧边界，检查正弦波重建误差（Catmull-Rom 对 440Hz 误差极小）
        let mut max_err = 0.0f32;
        for i in 10..(out_frames - 10) {
            let expected =
                (2.0 * std::f64::consts::PI * freq * i as f64 / dst_rate as f64).sin() as f32;
            let err_l = (out[i * 2] - expected).abs();
            let err_r = (out[i * 2 + 1] + expected).abs();
            max_err = max_err.max(err_l).max(err_r);
        }
        assert!(max_err < 0.005, "max reconstruction error too high: {max_err}");
    }

    #[test]
    fn resamples_hires_96k_to_44100_and_upsamples_44100_to_48k() {
        for (sr, dr) in [(96_000u32, 44_100u32), (44_100u32, 48_000u32)] {
            let src = vec![0.25f32; sr as usize]; // 0.5 秒双声道
            let mut conv = AudioConverter::new(sr, 2, dr, 2);
            let mut out = Vec::new();
            let mut tmp = Vec::new();
            for chunk in src.chunks(512) {
                conv.process(chunk, &mut tmp);
                out.extend_from_slice(&tmp);
            }
            conv.flush(&mut out);
            let frames = out.len() / 2;
            let expected = dr as usize / 2;
            assert!(
                frames.abs_diff(expected) <= 4,
                "{sr}->{dr}: expected ~{expected}, got {frames}"
            );
            assert!(out.iter().all(|&x| (x - 0.25).abs() < 1e-4));
        }
    }

    #[test]
    fn converts_mono_and_multichannel() {
        let mut mono_to_stereo = AudioConverter::new(44100, 1, 44100, 2);
        let mut out = Vec::new();
        mono_to_stereo.process(&[0.5, -0.25], &mut out);
        assert_eq!(out, vec![0.5, 0.5, -0.25, -0.25]);

        let mut stereo_to_mono = AudioConverter::new(44100, 2, 44100, 1);
        stereo_to_mono.process(&[0.6, 0.2, -0.4, 0.4], &mut out);
        assert!((out[0] - 0.4).abs() < 1e-6);
        assert!(out[1].abs() < 1e-6);
    }

    #[test]
    fn reset_clears_buffered_state() {
        let mut conv = AudioConverter::new(48_000, 2, 44_100, 2);
        let mut out = Vec::new();
        conv.process(&vec![0.8; 200], &mut out);
        conv.reset();
        conv.process(&vec![0.0; 200], &mut out);
        assert!(out.iter().all(|&x| x == 0.0));
    }
}
