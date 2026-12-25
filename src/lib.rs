//! 绝区零一条龙自动战斗热路径的 Rust 原型内核。
//!
//! 模块：
//! - [`img`]   RGB 缓冲、裁剪、OpenCV 口径灰度/HSV
//! - [`tm`]    模板匹配（无掩码滑窗 / 掩码滑窗 / 涂黑固定落位）
//! - [`color`] 连携条红条计数、后援可切换判定
//! - [`audio`] 声音闪避（filtfilt + FFT 互相关）

pub mod audio;
pub mod color;
pub mod ffi;
pub mod img;
pub mod tm;
