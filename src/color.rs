//! 战斗画面里的颜色判定：连携条红像素计数、后援可切换标记。逐条对应 Python 侧实现。

use crate::img::{rgb_to_hsv_cv2, Rgb};

/// `AutoBattleContext._check_chain_bar`：一行像素里统计 HSV 红（h<=10 或 h>=170）且 s>=150、v>=150 的个数。
pub fn chain_red_count(line: &Rgb) -> u32 {
    let mut cnt = 0u32;
    for i in (0..line.data.len()).step_by(3) {
        let (r, g, b) = (line.data[i], line.data[i + 1], line.data[i + 2]);
        if r.max(g).max(b) < 150 {
            continue;
        }
        let hsv = rgb_to_hsv_cv2(r, g, b);
        if (hsv.h <= 10 || hsv.h >= 170) && hsv.s >= 150 && hsv.v >= 150 {
            cnt += 1;
        }
    }
    cnt
}

/// `_is_switch_backup_mark_black`：S<=10 且 V<=20 的像素占比 >= 90%。
pub fn backup_mark_black(part: &Rgb) -> bool {
    if part.data.is_empty() {
        return false;
    }
    let n = (part.data.len() / 3) as f64;
    let mut black = 0u32;
    for i in (0..part.data.len()).step_by(3) {
        let hsv = rgb_to_hsv_cv2(part.data[i], part.data[i + 1], part.data[i + 2]);
        if hsv.s <= 10 && hsv.v <= 20 {
            black += 1;
        }
    }
    black as f64 / n >= 0.9
}

/// `_is_switch_backup_gray_area_colorful`：彩色占比 >=0.5 且灰色（S<=10 且 |V-150|<=20）占比 <=0.2。
pub fn backup_gray_area_colorful(part: &Rgb) -> bool {
    if part.data.is_empty() {
        return false;
    }
    let n = (part.data.len() / 3) as f64;
    let (mut colorful, mut gray) = (0u32, 0u32);
    for i in (0..part.data.len()).step_by(3) {
        let hsv = rgb_to_hsv_cv2(part.data[i], part.data[i + 1], part.data[i + 2]);
        if hsv.s >= 40 && hsv.v >= 90 {
            colorful += 1;
        }
        if hsv.s <= 10 && ((hsv.v as i32 - 150).abs() <= 20) {
            gray += 1;
        }
    }
    let cr = colorful as f64 / n;
    let gr = gray as f64 / n;
    cr >= 0.5 && gr <= 0.2
}

/// `_is_switch_backup_ready`：后援标记内部全黑且灰度区域已变彩色。
pub fn switch_backup_ready(mark: &Rgb, gray_area: &Rgb) -> bool {
    backup_mark_black(mark) && backup_gray_area_colorful(gray_area)
}
