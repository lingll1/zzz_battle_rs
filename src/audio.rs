//! 声音闪避识别内核：4 阶 Butterworth 高通 filtfilt → 标准差归一 → FFT 互相关 → 三模板取最大。
//! 与 `src/zzz_od/auto_battle/auto_battle_dodge_context.py` 的 `get_max_corr` 同一算法，
//! 实时路径每 20ms 对 0.5s（16000 点 @32kHz）录音窗做一次。

use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::sync::Arc;

/// 二阶节串联形式不必单独拆：scipy 的 ba 直接型在 f64 下稳定（与原实现一致）。
pub struct AudioDodge {
    pub b: [f64; 5],
    pub a: [f64; 5],
    pub zi: [f64; 4],
    pub fft_size: usize,
    pub window: usize,
    templates_fft: Vec<Vec<realfft::num_complex::Complex<f64>>>,
    masks: Vec<(usize, usize)>,
    denom: Vec<f64>,
    fwd: Arc<dyn RealToComplex<f64>>,
    inv: Arc<dyn ComplexToReal<f64>>,
    scratch_a: Vec<realfft::num_complex::Complex<f64>>,
    scratch_b: Vec<realfft::num_complex::Complex<f64>>,
}

impl AudioDodge {
    /// templates 是已完成「重采样→滤波→标准化」的三条模板波形（与 Python 初始化产物逐值一致，由夹具提供）。
    pub fn new(
        b: [f64; 5],
        a: [f64; 5],
        zi: [f64; 4],
        window: usize,
        fft_size: usize,
        masks: Vec<(usize, usize)>,
        denom: Vec<f64>,
        templates: &[Vec<f64>],
    ) -> AudioDodge {
        let mut planner = RealFftPlanner::<f64>::new();
        let fwd = planner.plan_fft_forward(fft_size);
        let inv = planner.plan_fft_inverse(fft_size);
        let mut templates_fft = Vec::new();
        for t in templates {
            let mut buf = fwd.make_input_vec();
            buf[..t.len()].copy_from_slice(t);
            let mut spec = fwd.make_output_vec();
            fwd.process(&mut buf, &mut spec).expect("template rfft");
            templates_fft.push(spec);
        }
        let scratch_a = fwd.make_scratch_vec();
        let scratch_b = inv.make_scratch_vec();
        AudioDodge {
            b,
            a,
            zi,
            fft_size,
            window,
            templates_fft,
            masks,
            denom,
            fwd,
            inv,
            scratch_a,
            scratch_b,
        }
    }

    fn lfilter(&self, x: &[f64], zi_scaled: &[f64; 4]) -> Vec<f64> {
        let mut z = *zi_scaled;
        let mut y = Vec::with_capacity(x.len());
        let (b, a) = (&self.b, &self.a);
        for &xn in x {
            let yn = b[0] * xn + z[0];
            y.push(yn);
            for i in 0..3 {
                z[i] = b[i + 1] * xn - a[i + 1] * yn + z[i + 1];
            }
            z[3] = b[4] * xn - a[4] * yn;
        }
        y
    }

    /// scipy.signal.filtfilt(b, a, x)：奇反射延拓 15 点，前向 + 反向各滤一遍。
    pub fn filtfilt(&self, x: &[f64]) -> Vec<f64> {
        let pad = 15usize;
        let n = x.len();
        let mut ext = Vec::with_capacity(n + 2 * pad);
        for i in 0..pad {
            ext.push(2.0 * x[0] - x[pad - i]);
        }
        ext.extend_from_slice(x);
        for i in 0..pad {
            ext.push(2.0 * x[n - 1] - x[n - 2 - i]);
        }
        let zi0: [f64; 4] = std::array::from_fn(|i| self.zi[i] * ext[0]);
        let y = self.lfilter(&ext, &zi0);
        let mut rev: Vec<f64> = y.iter().rev().copied().collect();
        let last = *rev.last().unwrap();
        let zi1: [f64; 4] = std::array::from_fn(|i| self.zi[i] * last);
        let mut out = self.lfilter(&rev, &zi1);
        rev.clear();
        out.reverse();
        out
    }

    pub fn standardize(x: &[f64]) -> Vec<f64> {
        let n = x.len() as f64;
        let mean = x.iter().sum::<f64>() / n;
        let var = x.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n;
        let std = var.sqrt();
        if std < f64::EPSILON * 10.0 {
            return vec![0.0; x.len()];
        }
        x.iter().map(|v| v / std).collect()
    }

    /// 三个模板各自的最大相关系数（对应 Python `get_max_corr`）。
    pub fn get_max_corr(&mut self, y: &[f64]) -> [f64; 3] {
        assert_eq!(y.len(), self.window, "录音窗长度必须为 {}", self.window);
        let filtered = self.filtfilt(y);
        let wy = Self::standardize(&filtered);
        // rfft(wy[::-1], n=fft_size)
        let mut input = self.fwd.make_input_vec();
        for i in 0..wy.len() {
            input[i] = wy[wy.len() - 1 - i];
        }
        let mut audio_fft = self.fwd.make_output_vec();
        self.fwd
            .process_with_scratch(&mut input, &mut audio_fft, &mut self.scratch_a)
            .expect("audio rfft");
        let mut result = [0f64; 3];
        let mut product = self.inv.make_input_vec();
        let mut corr = self.inv.make_output_vec();
        for (ti, tf) in self.templates_fft.iter().enumerate() {
            for ((p, &t), &au) in product.iter_mut().zip(tf.iter()).zip(audio_fft.iter()) {
                *p = t * au;
            }
            self.inv
                .process_with_scratch(&mut product, &mut corr, &mut self.scratch_b)
                .expect("corr irfft");
            let (s, e) = self.masks[ti];
            let mut mx = f64::NEG_INFINITY;
            for &v in &corr[s..e.min(corr.len())] {
                if v > mx {
                    mx = v;
                }
            }
            result[ti] = mx / self.fft_size as f64 / self.denom[ti];
        }
        result
    }

    /// 业务判定：过阈值取最大者，返回模板编号 1..=3。
    pub fn detect(&mut self, y: &[f64], threshold: f64) -> Option<usize> {
        let corr = self.get_max_corr(y);
        let (idx, &v) = corr
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
            .unwrap();
        if v > threshold {
            Some(idx + 1)
        } else {
            None
        }
    }
}
