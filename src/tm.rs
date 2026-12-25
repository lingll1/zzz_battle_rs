//! 模板匹配内核：复刻项目里三种用法
//! 1. 无掩码滑窗（灰度按钮 / 普攻可用性探测）
//! 2. 带掩码滑窗（普攻按钮、按键禁用图标、连携头像候选枚举）
//! 3. `match_template_blackout` 固定落位（战斗头像 / 角色状态模板）：无效区双方都涂黑后整块做相关
//!
//! 多通道口径：OpenCV `matchTemplate` 对三通道图返回的是「各通道分别做归一化互相关后取平均」，
//! 不是把三通道摊平做一次相关。本文件按前者实现（实测非命中模板摊平口径会偏 0.02~0.04）。

use crate::img::{Gray, Rgb};

#[derive(Clone, Copy, Debug)]
pub struct Match {
    pub score: f64,
    pub x: usize,
    pub y: usize,
}

/// 无掩码滑窗 TM_CCOEFF_NORMED（灰度图）。返回最高分位置；模板大于原图时返回 None。
pub fn match_ccoeff_normed_gray(src: &Gray, tmpl: &Gray) -> Option<Match> {
    let (sw, sh, tw, th) = (src.w, src.h, tmpl.w, tmpl.h);
    if sw < tw || sh < th || tw == 0 || th == 0 {
        return None;
    }
    let (ow, oh) = (sw - tw + 1, sh - th + 1);
    let n = (tw * th) as f64;
    let t: Vec<f64> = tmpl.data.iter().map(|&v| v as f64).collect();
    let t_sum: f64 = t.iter().sum();
    let t_sq: f64 = t.iter().map(|v| v * v).sum();
    let t_var = t_sq - t_sum * t_sum / n;

    // 原图积分图：求每个窗口的 ΣI 与 ΣI²
    let iw = sw + 1;
    let mut sat = vec![0f64; iw * (sh + 1)];
    let mut sat2 = vec![0f64; iw * (sh + 1)];
    for y in 0..sh {
        let mut rs = 0f64;
        let mut rs2 = 0f64;
        for x in 0..sw {
            let v = src.data[y * sw + x] as f64;
            rs += v;
            rs2 += v * v;
            sat[(y + 1) * iw + x + 1] = sat[y * iw + x + 1] + rs;
            sat2[(y + 1) * iw + x + 1] = sat2[y * iw + x + 1] + rs2;
        }
    }
    // 滑窗互相关：按模板元素外积累加，内层对 x 连续访存便于自动向量化
    let mut dot = vec![0f64; ow * oh];
    for ty in 0..th {
        for tx in 0..tw {
            let tv = t[ty * tw + tx];
            if tv == 0.0 {
                continue;
            }
            for oy in 0..oh {
                let srow = &src.data[(oy + ty) * sw + tx..(oy + ty) * sw + tx + ow];
                let drow = &mut dot[oy * ow..oy * ow + ow];
                for (d, &s) in drow.iter_mut().zip(srow) {
                    *d += tv * s as f64;
                }
            }
        }
    }
    let mut best = Match { score: f64::NEG_INFINITY, x: 0, y: 0 };
    for oy in 0..oh {
        for ox in 0..ow {
            let (a, b, c, d) = (
                sat[(oy + th) * iw + ox + tw],
                sat[oy * iw + ox + tw],
                sat[(oy + th) * iw + ox],
                sat[oy * iw + ox],
            );
            let s_sum = a - b - c + d;
            let (a2, b2, c2, d2) = (
                sat2[(oy + th) * iw + ox + tw],
                sat2[oy * iw + ox + tw],
                sat2[(oy + th) * iw + ox],
                sat2[oy * iw + ox],
            );
            let s_sq = a2 - b2 - c2 + d2;
            let s_var = s_sq - s_sum * s_sum / n;
            let st = dot[oy * ow + ox];
            let num = st - s_sum * t_sum / n;
            let den = (s_var.max(0.0) * t_var.max(0.0)).sqrt();
            let score = if den > 1e-12 { num / den } else { 1.0 };
            if score > best.score {
                best = Match { score, x: ox, y: oy };
            }
        }
    }
    Some(best)
}

/// 带掩码的 RGB 滑窗匹配：逐通道做「只在掩码像素上」的皮尔逊相关，再对有效通道取平均。
/// 等价于 `cv2.matchTemplate(src_rgb, tmpl_rgb, TM_CCOEFF_NORMED, mask=mask)`。
pub fn match_ccoeff_normed_rgb_masked(src: &Rgb, tmpl: &Rgb, mask: &[u8]) -> Option<Match> {
    let (sw, sh, tw, th) = (src.w, src.h, tmpl.w, tmpl.h);
    if sw < tw || sh < th || tw == 0 || th == 0 {
        return None;
    }
    let mut coords: Vec<(usize, usize)> = Vec::new();
    // 模板逐通道：掩码像素的取值、和、中心化后的方差
    let mut tv = [vec![0f64; 0], vec![0f64; 0], vec![0f64; 0]];
    let mut t_sum = [0f64; 3];
    for y in 0..th {
        for x in 0..tw {
            if mask[y * tw + x] > 127 {
                coords.push((x, y));
                let p = tmpl.px(x, y);
                for c in 0..3 {
                    tv[c].push(p[c] as f64);
                    t_sum[c] += p[c] as f64;
                }
            }
        }
    }
    let n = coords.len() as f64;
    if n == 0.0 {
        return None;
    }
    let t_mean: [f64; 3] = std::array::from_fn(|c| t_sum[c] / n);
    let t_var: [f64; 3] = std::array::from_fn(|c| {
        tv[c].iter().map(|v| (v - t_mean[c]).powi(2)).sum::<f64>()
    });

    let ow = sw - tw + 1;
    let oh = sh - th + 1;
    let np = ow * oh;
    // 源图按通道拆成三个连续平面：内层对 ox 单位步长访存，便于自动向量化
    let npix = sw * sh;
    let mut plane = [vec![0f64; npix], vec![0f64; npix], vec![0f64; npix]];
    for i in 0..npix {
        for c in 0..3 {
            plane[c][i] = src.data[i * 3 + c] as f64;
        }
    }
    let mut dot = [vec![0f64; np], vec![0f64; np], vec![0f64; np]];
    let mut s1 = [vec![0f64; np], vec![0f64; np], vec![0f64; np]];
    let mut s2 = [vec![0f64; np], vec![0f64; np], vec![0f64; np]];
    // 按掩码像素外积累加：每个掩码像素对全部 ow×oh 个候选位置的贡献一次算完
    for (k, &(tx, ty)) in coords.iter().enumerate() {
        for c in 0..3 {
            let tvk = tv[c][k];
            let p = &plane[c];
            for oy in 0..oh {
                let base = (oy + ty) * sw + tx;
                let row = &p[base..base + ow];
                let o = oy * ow;
                let (d, a1, a2) = (
                    &mut dot[c][o..o + ow],
                    &mut s1[c][o..o + ow],
                    &mut s2[c][o..o + ow],
                );
                for ox in 0..ow {
                    let v = row[ox];
                    d[ox] += v * tvk;
                    a1[ox] += v;
                    a2[ox] += v * v;
                }
            }
        }
    }
    let mut best = Match { score: f64::NEG_INFINITY, x: 0, y: 0 };
    for oy in 0..oh {
        for ox in 0..ow {
            let k = oy * ow + ox;
            // 池化口径：各通道先各自去均值，分子（协方差）跨通道求和，分母为 Σ通道方差 的乘积开方
            let (mut num, mut wa, mut tb) = (0f64, 0f64, 0f64);
            for c in 0..3 {
                wa += (s2[c][k] - s1[c][k] * s1[c][k] / n).max(0.0);
                tb += t_var[c];
                num += dot[c][k] - s1[c][k] * t_sum[c] / n;
            }
            let den = (wa * tb).sqrt();
            let score = if den > 1e-12 { num / den } else { f64::NAN };
            if score.is_finite() && score > best.score {
                best = Match { score, x: ox, y: oy };
            }
        }
    }
    if best.score.is_finite() { Some(best) } else { None }
}

/// 找出覆盖率 >= 0.5 的最长连续区间 [start, end)；对应 `_longest_valid_span`。
fn longest_valid_span(ratio: &[f32]) -> (usize, usize) {
    let (mut best_s, mut best_e, mut cur_s) = (0usize, 0usize, 0usize);
    let mut in_run = false;
    for (i, &r) in ratio.iter().enumerate() {
        if r >= 0.5 {
            if !in_run {
                cur_s = i;
                in_run = true;
            }
            if i + 1 - cur_s > best_e - best_s {
                best_s = cur_s;
                best_e = i + 1;
            }
        } else {
            in_run = false;
        }
    }
    (best_s, best_e)
}

/// 涂黑后的核心块（`_build_blackout` 的等价物）。初始化阶段一次性算好：
/// 每个整块像素数 n、逐通道「涂黑后去均值」模板值 tc、以及池化分母里模板侧的 Σ通道方差 t_var。
#[derive(Clone, Debug)]
pub struct Blackout {
    pub core_x: usize,
    pub core_y: usize,
    pub w: usize,
    pub h: usize,
    /// 核心框内有效像素的偏移（y*w+x）；无效像素两侧都为 0，不参与累加
    valid: Vec<usize>,
    tc: [Vec<f64>; 3],
    t_var: f64,
}

/// 从模板原图 + 掩码构建固定落位用的涂黑核心块；不满足项目的涂黑门槛时返回 None（调用方应回退滑窗）。
pub fn build_blackout(image: &Rgb, mask: Option<&[u8]>) -> Option<Blackout> {
    let (width, height) = (image.w, image.h);
    let (core_x, core_y, core_w, core_h, core_mask) = match mask {
        Some(m) if m.len() == width * height => {
            let valid: Vec<bool> = m.iter().map(|&v| v > 127).collect();
            if !valid.iter().any(|&v| v) {
                return None;
            }
            let mut col = vec![0f32; width];
            let mut row = vec![0f32; height];
            for y in 0..height {
                for x in 0..width {
                    if valid[y * width + x] {
                        col[x] += 1.0 / height as f32;
                        row[y] += 1.0 / width as f32;
                    }
                }
            }
            let (left, right) = longest_valid_span(&col);
            let (top, bottom) = longest_valid_span(&row);
            if right <= left || bottom <= top {
                return None;
            }
            let (cw, ch) = (right - left, bottom - top);
            let mut cm = Vec::with_capacity(cw * ch);
            for y in top..bottom {
                for x in left..right {
                    cm.push(valid[y * width + x]);
                }
            }
            let all_valid = cm.iter().all(|&v| v);
            (left, top, cw, ch, if all_valid { None } else { Some(cm) })
        }
        _ => (0, 0, width, height, None),
    };
    let npix = core_w * core_h;
    let mut block = [vec![0f64; npix], vec![0f64; npix], vec![0f64; npix]];
    let mut valid_idx = Vec::with_capacity(npix);
    for y in 0..core_h {
        for x in 0..core_w {
            let k = y * core_w + x;
            let valid = core_mask.as_ref().map_or(true, |m| m[k]);
            if !valid {
                continue;
            }
            valid_idx.push(k);
            let i = ((core_y + y) * width + core_x + x) * 3;
            for c in 0..3 {
                block[c][k] = image.data[i + c] as f64;
            }
        }
    }
    // 纯色模板（未上线皮肤的占位图）无掩码匹配会给出 1.0 满分，必须排除
    let mut flat = Vec::with_capacity(npix * 3);
    for c in 0..3 {
        flat.extend_from_slice(&block[c]);
    }
    if std_dev(&flat) < 1e-6 {
        return None;
    }
    let fill = valid_idx.len() as f64 / npix as f64 * (core_w * core_h) as f64
        / (width * height) as f64;
    if fill < 0.6 || core_w * core_h < 400 {
        return None;
    }
    // 逐通道去均值（涂黑像素 0 也计入均值，与 cv2 对整块同尺寸图做匹配的口径一致）
    let n = npix as f64;
    let mut tc: [Vec<f64>; 3] = [vec![0f64; npix], vec![0f64; npix], vec![0f64; npix]];
    let mut t_var = 0f64;
    for c in 0..3 {
        let sum: f64 = block[c].iter().sum();
        let mean = sum / n;
        let mut v = 0f64;
        for k in 0..npix {
            tc[c][k] = block[c][k] - mean;
            v += tc[c][k] * tc[c][k];
        }
        t_var += v;
    }
    Some(Blackout { core_x, core_y, w: core_w, h: core_h, valid: valid_idx, tc, t_var })
}

fn std_dev(v: &[f64]) -> f64 {
    let n = v.len() as f64;
    if n == 0.0 {
        return 0.0;
    }
    let mean = v.iter().sum::<f64>() / n;
    (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n).sqrt()
}

/// 固定落位匹配：source 上 position 处放置模板，只算核心块那一个位置的相关系数。
/// 等价于 `match_template_blackout` 内部的 `matchTemplate(part, block)`：
/// part 与 block 同尺寸 → 单点结果；三通道各自去均值后池化。
pub fn match_blackout_at(source: &Rgb, bo: &Blackout, position: (usize, usize)) -> Option<f64> {
    match_blackout_slice(bo, &source.data, source.w, source.h, position)
}

/// 与 [`match_blackout_at`] 同一算法，直接吃紧密排列的 RGB 字节切片（FFI 零拷贝入口）。
pub fn match_blackout_slice(
    bo: &Blackout,
    data: &[u8],
    sw: usize,
    sh: usize,
    position: (usize, usize),
) -> Option<f64> {
    let x1 = position.0 + bo.core_x;
    let y1 = position.1 + bo.core_y;
    if x1 + bo.w > sw || y1 + bo.h > sh || data.len() < sw * sh * 3 {
        return None;
    }
    let n = (bo.w * bo.h) as f64;
    let (mut s1, mut s2, mut num) = ([0f64; 3], [0f64; 3], 0f64);
    for &k in &bo.valid {
        let y = k / bo.w;
        let x = k % bo.w;
        let i = ((y1 + y) * sw + x1 + x) * 3;
        for c in 0..3 {
            let a = data[i + c] as f64;
            s1[c] += a;
            s2[c] += a * a;
            num += a * bo.tc[c][k];
        }
    }
    let mut va = 0f64;
    for c in 0..3 {
        va += (s2[c] - s1[c] * s1[c] / n).max(0.0);
    }
    let den = (va * bo.t_var).sqrt();
    if den > 1e-12 { Some(num / den) } else { None }
}

/// 整块皮尔逊相关（单通道）。
pub fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let (mut sa, mut sb, mut sab, mut saa, mut sbb) = (0f64, 0f64, 0f64, 0f64, 0f64);
    for i in 0..a.len() {
        sa += a[i];
        sb += b[i];
        sab += a[i] * b[i];
        saa += a[i] * a[i];
        sbb += b[i] * b[i];
    }
    let num = sab - sa * sb / n;
    let den = ((saa - sa * sa / n) * (sbb - sb * sb / n)).sqrt();
    if den > 1e-12 {
        num / den
    } else {
        f64::NAN
    }
}

/// 带掩码的灰度滑窗皮尔逊相关（对应 `check_btn_ban` 的 `match_template(part_gray, template_type='gray')`）。
pub fn match_ccoeff_normed_gray_masked(src: &Gray, tmpl: &Gray, mask: &[u8]) -> Option<Match> {
    let (sw, sh, tw, th) = (src.w, src.h, tmpl.w, tmpl.h);
    if sw < tw || sh < th || tw == 0 || th == 0 {
        return None;
    }
    let mut coords: Vec<(usize, usize, f64)> = Vec::new();
    let mut t_sum = 0f64;
    for y in 0..th {
        for x in 0..tw {
            if mask[y * tw + x] > 127 {
                let v = tmpl.data[y * tw + x] as f64;
                coords.push((x, y, v));
                t_sum += v;
            }
        }
    }
    let n = coords.len() as f64;
    if n == 0.0 {
        return None;
    }
    let t_mean = t_sum / n;
    let t_var: f64 = coords.iter().map(|&(_, _, v)| (v - t_mean).powi(2)).sum();
    if t_var <= 1e-12 {
        return None;
    }
    let (ow, oh) = (sw - tw + 1, sh - th + 1);
    let np = ow * oh;
    let mut dot = vec![0f64; np];
    let mut s1 = vec![0f64; np];
    let mut s2 = vec![0f64; np];
    for &(tx, ty, tv) in &coords {
        for oy in 0..oh {
            let base = (oy + ty) * sw + tx;
            let row = &src.data[base..base + ow];
            let o = oy * ow;
            let (d, a1, a2) = (&mut dot[o..o + ow], &mut s1[o..o + ow], &mut s2[o..o + ow]);
            for ox in 0..ow {
                let v = row[ox] as f64;
                d[ox] += v * tv;
                a1[ox] += v;
                a2[ox] += v * v;
            }
        }
    }
    let mut best = Match { score: f64::NEG_INFINITY, x: 0, y: 0 };
    for oy in 0..oh {
        for ox in 0..ow {
            let k = oy * ow + ox;
            let w_var = s2[k] - s1[k] * s1[k] / n;
            let num = dot[k] - s1[k] * t_mean;
            let den = (w_var.max(0.0) * t_var).sqrt();
            let score = if den > 1e-12 { num / den } else { f64::NAN };
            if score.is_finite() && score > best.score {
                best = Match { score, x: ox, y: oy };
            }
        }
    }
    if best.score.is_finite() { Some(best) } else { None }
}
