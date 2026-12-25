"""把两条热路径替换为 Rust 内核，出错时无条件退回原实现。

1. ``TemplateMatcher.match_template_blackout``：涂黑固定落位匹配（战斗头像、快速支援、角色状态模板）
   —— 对 raw 模板用 Rust 侧预编译的涂黑核心块做单点池化相关，结果坐标、阈值、only_best 语义与原方法一致；
   模板不满足涂黑门槛（原方法会退回带掩码滑窗）或模板不是 raw 时直接调用原方法。
2. ``AutoBattleDodgeContext.get_max_corr``：声音闪避三模板互相关。
   —— Rust 内核吃 0.5s 单声道 f64 录音窗，返回三个模板各自的最大相关系数。
"""

from __future__ import annotations

import os
from pathlib import Path
from typing import Any

import numpy as np

from one_dragon.base.config.auto_battle_accel_config import is_auto_battle_accel_enabled
from one_dragon.base.matcher.match_result import MatchResult, MatchResultList
from one_dragon.base.matcher.template_matcher import TemplateMatcher
from one_dragon.utils import os_utils
from one_dragon.utils.log_utils import log
from zzz_od.auto_battle.auto_battle_dodge_context import AutoBattleDodgeContext

from . import native

_INSTALLED = False
_WARNED: set[str] = set()

# 运行时计数，供自检应用/诊断读取
STATS: dict[str, int] = {
    "blackout_calls": 0,
    "blackout_fallbacks": 0,
    "audio_calls": 0,
    "errors": 0,
}

_ORIG_MATCH_BLACKOUT = None
_ORIG_GET_MAX_CORR = None


# ─── 通用：出错降级 ───────────────────────────────────────────────


def _warn_once(key: str, exc: BaseException) -> None:
    if key not in _WARNED:
        _WARNED.add(key)
        log.warning(f"Rust 战斗加速: {key} 出错，已退回原实现: {type(exc).__name__}: {exc}")


# ─── 模板涂黑固定落位 ─────────────────────────────────────────────


def _get_rust_blackout(
    matcher: TemplateMatcher, template_sub_dir: str, template_id: str, template_type: str
) -> tuple[int, tuple[int, int, int, int]] | None:
    """按 (分类, 模板 ID) 缓存 Rust 侧涂黑模板；None 表示该模板不走 Rust（调用方用原方法）。"""
    if template_type != "raw":
        return None
    cache: dict = matcher.__dict__.setdefault("_zrs_blackout_cache", {})
    key = (template_sub_dir, template_id)
    if key in cache:
        return cache[key]
    entry = None
    try:
        template = matcher.template_loader.get_template(template_sub_dir, template_id)
        if template is not None and template.raw is not None:
            raw = template.raw
            if isinstance(raw, np.ndarray) and raw.dtype == np.uint8 and raw.ndim == 3 and raw.shape[2] == 3:
                mask = template.mask
                if mask is not None:
                    if mask.ndim == 3:
                        mask = mask[:, :, 0]
                    if mask.shape[:2] != raw.shape[:2]:
                        mask = None  # 与原实现 usable 判定一致：形状不符按无掩码处理
                entry = native.create_blackout(raw, mask)
    except Exception as exc:  # noqa: BLE001
        _warn_once("blackout_create", exc)
        entry = None
    cache[key] = entry
    return entry


def _orig_blackout(
    matcher: TemplateMatcher,
    source: Any,
    template_sub_dir: str,
    template_id: str,
    position: tuple[int, int],
    threshold: float,
    template_type: str,
    only_best: bool,
    ignore_inf: bool,
) -> MatchResultList:
    return _ORIG_MATCH_BLACKOUT(
        matcher, source, template_sub_dir, template_id, position,
        threshold=threshold, template_type=template_type, only_best=only_best, ignore_inf=ignore_inf,
    )


def _patched_match_template_blackout(
    self: TemplateMatcher,
    source: Any,
    template_sub_dir: str,
    template_id: str,
    position: tuple[int, int],
    threshold: float = 0.5,
    template_type: str = "raw",
    only_best: bool = True,
    ignore_inf: bool = True,
) -> MatchResultList:
    """与 ``TemplateMatcher.match_template_blackout`` 同签名同返回；命中判定交给 Rust。"""
    if not is_auto_battle_accel_enabled():
        return _orig_blackout(self, source, template_sub_dir, template_id, position,
                              threshold, template_type, only_best, ignore_inf)
    try:
        entry = _get_rust_blackout(self, template_sub_dir, template_id, template_type)
        if entry is None:
            STATS["blackout_fallbacks"] += 1
            return _orig_blackout(self, source, template_sub_dir, template_id, position,
                                  threshold, template_type, only_best, ignore_inf)
        if not (isinstance(source, np.ndarray) and source.dtype == np.uint8 and source.ndim == 3 and source.shape[2] == 3):
            STATS["blackout_fallbacks"] += 1
            return _orig_blackout(self, source, template_sub_dir, template_id, position,
                                  threshold, template_type, only_best, ignore_inf)
        handle, (core_x, core_y, core_w, core_h) = entry
        x1 = position[0] + core_x
        y1 = position[1] + core_y
        x2 = x1 + core_w
        y2 = y1 + core_h
        result = MatchResultList(only_best=only_best)
        # 与 Python 原方法一致的越界判定（负坐标同样视为越界）
        if x1 < 0 or y1 < 0 or x2 > source.shape[1] or y2 > source.shape[0]:
            return result
        if not source.flags["C_CONTIGUOUS"]:
            source = np.ascontiguousarray(source)
        score = native.blackout_match(handle, source, (int(position[0]), int(position[1])))
        STATS["blackout_calls"] += 1
        if score is not None and score >= threshold:
            result.append(MatchResult(score, x1, y1, core_w, core_h))
        self._emit_debug_vision(template_sub_dir, template_id, result)
        return result
    except Exception as exc:  # noqa: BLE001
        STATS["errors"] += 1
        _warn_once("match_template_blackout", exc)
        return _orig_blackout(self, source, template_sub_dir, template_id, position,
                              threshold, template_type, only_best, ignore_inf)


# ─── 声音闪避 ─────────────────────────────────────────────────────


def _build_audio_handle(dodge: AutoBattleDodgeContext) -> int:
    """用与原 ``init_audio_template`` 完全相同的预处理重建三条模板，再交给 Rust 缓存频域数据。"""
    from scipy.fft import next_fast_len
    from scipy.signal import lfilter_zi

    if (
        dodge._audio_template_fft is None
        or dodge._audio_corr_mask is None
        or dodge._audio_corr_denominator is None
    ):
        raise RuntimeError("声音模板尚未加载")
    recorder = dodge._audio_recorder
    template_dir = Path(os_utils.get_path_under_work_dir("assets", "template", "dodge_audio"))
    templates = [
        dodge._standardize_wave(dodge._get_filter_wave(dodge._load_audio_template(template_dir / name)))
        for name in ("template_1.wav", "template_2.wav", "template_3.wav")
    ]
    window = recorder._sample_rate // 2
    lengths = np.asarray([t.size for t in templates], dtype=np.int64)
    fft_size = next_fast_len(int(np.max(lengths)) + window - 1)
    if dodge._audio_fft_size and int(dodge._audio_fft_size) != int(fft_size):
        # 与原对象状态不一致时说明上游初始化逻辑变了，宁可不用加速也不要算错
        raise RuntimeError(f"fft_size 不一致: 原对象 {dodge._audio_fft_size} vs 重建 {fft_size}")
    masks: list[tuple[int, int]] = []
    for length in lengths:
        length_i = int(length)
        full_length = length_i + window - 1
        if length_i > window:
            start = (window - 1) // 2
            stop = start + length_i
        else:
            swapped_start = (length_i - 1) // 2
            start = full_length - (swapped_start + window)
            stop = full_length - swapped_start
        masks.append((start, stop))
    denom = np.maximum(lengths, window).astype(np.float64)
    flat = np.concatenate(templates).astype(np.float64)
    b = np.asarray(recorder.filter_b, dtype=np.float64)
    a = np.asarray(recorder.filter_a, dtype=np.float64)
    zi = np.asarray(lfilter_zi(b, a), dtype=np.float64)
    handle = native.create_audio(window, int(fft_size), b, a, zi, lengths, flat, masks, denom)
    dodge.__dict__["_zrs_audio_window"] = window
    return handle


def _patched_get_max_corr(self: AutoBattleDodgeContext, y: np.ndarray) -> np.ndarray:
    """与 ``AutoBattleDodgeContext.get_max_corr`` 同签名同返回。"""
    if not is_auto_battle_accel_enabled():
        return _ORIG_GET_MAX_CORR(self, y)
    try:
        handle = self.__dict__.get("_zrs_audio_handle")
        if handle is None:
            handle = _build_audio_handle(self)
            self.__dict__["_zrs_audio_handle"] = handle
        window = self.__dict__.get("_zrs_audio_window", self._audio_recorder._sample_rate // 2)
        arr = np.asarray(y)
        if arr.ndim != 1 or arr.size != window:
            raise ValueError(f"录音长度必须为 {window}")
        arr = np.ascontiguousarray(arr, dtype=np.float64)
        corr = native.audio_max_corr(handle, arr)
        STATS["audio_calls"] += 1
        return corr
    except Exception as exc:  # noqa: BLE001
        STATS["errors"] += 1
        _warn_once("get_max_corr", exc)
        return _ORIG_GET_MAX_CORR(self, y)


# ─── 安装 / 卸载 ──────────────────────────────────────────────────


def install() -> bool:
    """幂等安装补丁；原生库不可用时返回 False 且不改任何方法。"""
    global _INSTALLED, _ORIG_MATCH_BLACKOUT, _ORIG_GET_MAX_CORR
    if _INSTALLED:
        return True
    if native.get_library() is None:
        log.warning(f"Rust 战斗加速: 原生库不可用，未启用: {native.load_error()}")
        return False
    # 插件刷新（reload_modules）会重新导入本模块：此时类上挂的可能已经是上一轮的补丁。
    # 用 _zrs_original 标记一路取到真正的原方法，保证无论重载多少次都只包一层。
    cur_m = TemplateMatcher.match_template_blackout
    cur_a = AutoBattleDodgeContext.get_max_corr
    _ORIG_MATCH_BLACKOUT = getattr(cur_m, "_zrs_original", cur_m)
    _ORIG_GET_MAX_CORR = getattr(cur_a, "_zrs_original", cur_a)
    _patched_match_template_blackout._zrs_original = _ORIG_MATCH_BLACKOUT  # type: ignore[attr-defined]
    _patched_get_max_corr._zrs_original = _ORIG_GET_MAX_CORR  # type: ignore[attr-defined]
    TemplateMatcher.match_template_blackout = _patched_match_template_blackout  # type: ignore[method-assign]
    AutoBattleDodgeContext.get_max_corr = _patched_get_max_corr  # type: ignore[method-assign]
    _INSTALLED = True
    log.info(f"Rust 战斗加速已启用（内核 v{native.version()}）: 头像涂黑固定落位 + 声音闪避互相关")
    return True


def uninstall() -> None:
    """恢复原方法。按类上的 _zrs_original 标记还原，因此插件模块重载后也能卸掉上一轮的补丁。"""
    global _INSTALLED, _ORIG_MATCH_BLACKOUT, _ORIG_GET_MAX_CORR
    orig_m = getattr(TemplateMatcher.match_template_blackout, "_zrs_original", None)
    orig_a = getattr(AutoBattleDodgeContext.get_max_corr, "_zrs_original", None)
    if orig_m is not None:
        TemplateMatcher.match_template_blackout = orig_m  # type: ignore[method-assign]
    if orig_a is not None:
        AutoBattleDodgeContext.get_max_corr = orig_a  # type: ignore[method-assign]
    _INSTALLED = False
    _ORIG_MATCH_BLACKOUT = None
    _ORIG_GET_MAX_CORR = None
    if orig_m is not None or orig_a is not None:
        log.info("Rust 战斗加速已停用，已恢复原方法")


def _env_disabled() -> bool:
    """保留旧版环境变量作为只停用原生补丁的强制覆盖。"""
    return os.environ.get("ZZZ_BATTLE_RS_DISABLE", "0").strip().lower() in ("1", "true", "yes", "on")


def switch_enabled() -> bool:
    """总开关与环境变量都允许时才算启用。"""
    return (not _env_disabled()) and is_auto_battle_accel_enabled()


def sync_with_switch() -> bool:
    """按总开关同步补丁状态：开启则安装，关闭则恢复原方法。返回补丁当前是否生效。"""
    if not switch_enabled():
        uninstall()
        return False
    return install()


def is_installed() -> bool:
    return _INSTALLED


def summary() -> str:
    return (
        f"installed={_INSTALLED} blackout={STATS['blackout_calls']} fallback={STATS['blackout_fallbacks']} "
        f"audio={STATS['audio_calls']} errors={STATS['errors']}"
    )
