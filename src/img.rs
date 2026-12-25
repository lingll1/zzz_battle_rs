//! 图像缓冲与颜色空间换算，通道口径与项目一致：输入/输出均为 RGB 八位。

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// 行优先、紧密排列的 RGB 图像。
#[derive(Clone, Debug)]
pub struct Rgb {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

impl Rgb {
    pub fn new(w: usize, h: usize, data: Vec<u8>) -> Self {
        assert_eq!(data.len(), w * h * 3);
        Rgb { w, h, data }
    }

    /// 读取 PNG（RGB/RGBA/灰度/灰度+alpha 统一展开为 RGB）。
    pub fn load_png<P: AsRef<Path>>(path: P) -> Rgb {
        let file = File::open(path.as_ref()).expect("open png");
        let mut decoder = png::Decoder::new(BufReader::new(file));
        decoder.set_transformations(png::Transformations::EXPAND);
        let mut reader = decoder.read_info().expect("png header");
        let mut buf = vec![0u8; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).expect("png frame");
        let bytes = &buf[..info.buffer_size()];
        let w = info.width as usize;
        let h = info.height as usize;
        let data = match info.color_type {
            png::ColorType::Rgb => bytes.to_vec(),
            png::ColorType::Rgba => bytes
                .chunks_exact(4)
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect(),
            png::ColorType::Grayscale => bytes.iter().flat_map(|&g| [g, g, g]).collect(),
            png::ColorType::GrayscaleAlpha => bytes
                .chunks_exact(2)
                .flat_map(|p| [p[0], p[0], p[0]])
                .collect(),
            other => panic!("不支持的 PNG 颜色类型: {other:?}"),
        };
        Rgb { w, h, data }
    }

    #[inline]
    pub fn px(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.w + x) * 3;
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }

    /// 裁剪 [x1,x2) × [y1,y2)；越界自动夹到图像范围。
    pub fn crop(&self, x1: usize, y1: usize, x2: usize, y2: usize) -> Rgb {
        let x2 = x2.min(self.w);
        let y2 = y2.min(self.h);
        let x1 = x1.min(x2);
        let y1 = y1.min(y2);
        let w = x2 - x1;
        let h = y2 - y1;
        let mut data = Vec::with_capacity(w * h * 3);
        for y in y1..y2 {
            let s = (y * self.w + x1) * 3;
            data.extend_from_slice(&self.data[s..s + w * 3]);
        }
        Rgb { w, h, data }
    }

    /// 等价于 `cv2.cvtColor(RGB2GRAY)`：OpenCV 的定点系数与四舍五入。
    pub fn gray_cv2(&self) -> Gray {
        let n = self.w * self.h;
        let mut out = vec![0u8; n];
        for (i, p) in self.data.chunks_exact(3).enumerate() {
            out[i] = gray_px(p[0], p[1], p[2]);
        }
        Gray { w: self.w, h: self.h, data: out }
    }
}

/// 单通道八位图。
#[derive(Clone, Debug)]
pub struct Gray {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

impl Gray {
    /// 裁剪 [x1,x2) × [y1,y2)。
    pub fn crop(&self, x1: usize, y1: usize, x2: usize, y2: usize) -> Gray {
        let x2 = x2.min(self.w);
        let y2 = y2.min(self.h);
        let (x1, y1) = (x1.min(x2), y1.min(y2));
        let (w, h) = (x2 - x1, y2 - y1);
        let mut data = Vec::with_capacity(w * h);
        for y in y1..y2 {
            let s = y * self.w + x1;
            data.extend_from_slice(&self.data[s..s + w]);
        }
        Gray { w, h, data }
    }
}

#[inline]
pub fn gray_px(r: u8, g: u8, b: u8) -> u8 {
    // OpenCV COLOR_RGB2GRAY for 8U: (R*4899 + G*9617 + B*1868 + 8192) >> 14
    let v = (r as u32) * 4899 + (g as u32) * 9617 + (b as u32) * 1868 + 8192;
    (v >> 14) as u8
}

/// OpenCV 八位 HSV：H∈[0,180)，S/V∈[0,255]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hsv {
    pub h: u8,
    pub s: u8,
    pub v: u8,
}

/// 标准数学定义的 HSV（H 半度域取整到 0..179，S/V 取整到 0..255）。
/// 与 `cv2.cvtColor(RGB2HSV)` 相比，实测 H 有约 3% 像素相差 ±1（cv2 的定点舍入），
/// S/V 几乎逐像素一致；对阈值判定（如连携红条 s>=150）不产生可见差异。
#[inline]
pub fn rgb_to_hsv_cv2(r: u8, g: u8, b: u8) -> Hsv {
    let (rf, gf, bf) = (r as f32, g as f32, b as f32);
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let v = max as u8;
    if delta == 0.0 {
        return Hsv { h: 0, s: 0, v };
    }
    let s = (255.0 * delta / max + 0.5) as u8;
    let h_deg = if max == rf {
        let mut h = 60.0 * (gf - bf) / delta;
        if h < 0.0 {
            h += 360.0;
        }
        h
    } else if max == gf {
        60.0 * (bf - rf) / delta + 120.0
    } else {
        60.0 * (rf - gf) / delta + 240.0
    };
    let h = (((h_deg * 0.5) + 0.5) as i32).rem_euclid(180) as u8;
    Hsv { h, s, v }
}
