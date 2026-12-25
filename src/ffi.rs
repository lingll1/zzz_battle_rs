//! 供 Python 插件经 ctypes 调用的 C ABI 层（cdylib）。所有指针在解引用前做空指针/长度校验。

use crate::audio::AudioDodge;
use crate::tm::{build_blackout, match_blackout_slice, Blackout};
use std::slice;
use std::sync::Mutex;

/// 句柄布局版本号，插件用它确认 DLL 与 Python 侧协议一致。
#[no_mangle]
pub extern "C" fn zrs_version() -> u32 {
    1
}

pub struct AudioHandle(Mutex<AudioDodge>);
pub struct BlackoutHandle(Blackout);

/// 创建声音闪避内核。templates_flat 是 n 条模板首尾相接的 f64（每条长度为 lengths[i]）。
/// 返回空指针表示参数非法。
#[no_mangle]
pub unsafe extern "C" fn zrs_audio_create(
    window: usize,
    fft_size: usize,
    b: *const f64,
    a: *const f64,
    zi: *const f64,
    n_templates: usize,
    lengths: *const usize,
    templates_flat: *const f64,
    mask_start: *const usize,
    mask_stop: *const usize,
    denom: *const f64,
) -> *mut AudioHandle {
    if b.is_null() || a.is_null() || zi.is_null() || lengths.is_null() || templates_flat.is_null()
        || mask_start.is_null() || mask_stop.is_null() || denom.is_null() || n_templates == 0 || fft_size == 0
    {
        return std::ptr::null_mut();
    }
    let b5: [f64; 5] = slice::from_raw_parts(b, 5).try_into().unwrap();
    let a5: [f64; 5] = slice::from_raw_parts(a, 5).try_into().unwrap();
    let zi4: [f64; 4] = slice::from_raw_parts(zi, 4).try_into().unwrap();
    let lens = slice::from_raw_parts(lengths, n_templates);
    let ms = slice::from_raw_parts(mask_start, n_templates);
    let me = slice::from_raw_parts(mask_stop, n_templates);
    let dn = slice::from_raw_parts(denom, n_templates);
    let total: usize = lens.iter().sum();
    let flat = slice::from_raw_parts(templates_flat, total);
    let mut templates: Vec<Vec<f64>> = Vec::with_capacity(n_templates);
    let mut off = 0usize;
    for &l in lens {
        templates.push(flat[off..off + l].to_vec());
        off += l;
    }
    let mut masks = Vec::with_capacity(n_templates);
    for i in 0..n_templates {
        if ms[i] < me[i] && me[i] <= fft_size {
            masks.push((ms[i], me[i]));
        } else {
            return std::ptr::null_mut();
        }
    }
    for &d in dn {
        if !(d > 0.0) {
            return std::ptr::null_mut();
        }
    }
    let dodge = AudioDodge::new(b5, a5, zi4, window, fft_size, masks, dn.to_vec(), &templates);
    Box::into_raw(Box::new(AudioHandle(Mutex::new(dodge))))
}

/// 对一条 0.5s 单声道 f64 录音窗求三模板最大相关系数，写入 out[0..3]。
/// 返回 0 成功；-1 空指针；-2 内核内锁失效。
#[no_mangle]
pub unsafe extern "C" fn zrs_audio_max_corr(handle: *mut AudioHandle, y: *const f64, out: *mut f64) -> i32 {
    if handle.is_null() || y.is_null() || out.is_null() {
        return -1;
    }
    let h = &(*handle).0;
    let window = h.lock().map(|g| g.window).unwrap_or(0);
    if window == 0 {
        return -2;
    }
    let yv = slice::from_raw_parts(y, window);
    let mut guard = match h.lock() {
        Ok(g) => g,
        Err(_) => return -2,
    };
    let corr = guard.get_max_corr(yv);
    let outv = slice::from_raw_parts_mut(out, 3);
    outv.copy_from_slice(&corr);
    0
}

#[no_mangle]
pub unsafe extern "C" fn zrs_audio_destroy(handle: *mut AudioHandle) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

/// 从 RGB 模板字节与可选掩码（w*h）构建涂黑固定落位模板；不满足涂黑门槛返回空指针。
#[no_mangle]
pub unsafe extern "C" fn zrs_blackout_create(
    rgb: *const u8,
    w: usize,
    h: usize,
    mask: *const u8,
) -> *mut BlackoutHandle {
    if rgb.is_null() || w == 0 || h == 0 {
        return std::ptr::null_mut();
    }
    let data = slice::from_raw_parts(rgb, w * h * 3).to_vec();
    let img = crate::img::Rgb::new(w, h, data);
    let m: Option<Vec<u8>> = if mask.is_null() {
        None
    } else {
        Some(slice::from_raw_parts(mask, w * h).to_vec())
    };
    match build_blackout(&img, m.as_deref()) {
        Some(bo) => Box::into_raw(Box::new(BlackoutHandle(bo))),
        None => std::ptr::null_mut(),
    }
}

/// 固定落位相关。src 是紧密排列的 sw×sh RGB 图，position 为模板外框左上角。
/// out_score 写入池化后的相关系数；返回 0 成功，-1 参数非法，-2 落位越界或退化。
#[no_mangle]
pub unsafe extern "C" fn zrs_blackout_match(
    handle: *const BlackoutHandle,
    src: *const u8,
    sw: usize,
    sh: usize,
    pos_x: usize,
    pos_y: usize,
    out_score: *mut f64,
) -> i32 {
    if handle.is_null() || src.is_null() || out_score.is_null() || sw == 0 || sh == 0 {
        return -1;
    }
    let data = slice::from_raw_parts(src, sw * sh * 3);
    match match_blackout_slice(&(*handle).0, data, sw, sh, (pos_x, pos_y)) {
        Some(s) => {
            *out_score = s;
            0
        }
        None => -2,
    }
}

/// 读取涂黑核心框 (x, y, w, h)，用于 Python 侧对齐原方法的返回坐标。
#[no_mangle]
pub unsafe extern "C" fn zrs_blackout_rect(handle: *const BlackoutHandle, out4: *mut usize) -> i32 {
    if handle.is_null() || out4.is_null() {
        return -1;
    }
    let bo = &(*handle).0;
    let out = slice::from_raw_parts_mut(out4, 4);
    out[0] = bo.core_x;
    out[1] = bo.core_y;
    out[2] = bo.w;
    out[3] = bo.h;
    0
}

#[no_mangle]
pub unsafe extern "C" fn zrs_blackout_destroy(handle: *mut BlackoutHandle) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}
