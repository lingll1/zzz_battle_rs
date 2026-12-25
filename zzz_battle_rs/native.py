"""ctypes 绑定：加载同目录 zzz_battle_rs.dll（Rust cdylib），暴露最小内核接口。"""

from __future__ import annotations

import ctypes
import threading
from pathlib import Path

import numpy as np

DLL_PATH = Path(__file__).with_name("zzz_battle_rs.dll")
PROTOCOL_VERSION = 1

_lock = threading.Lock()
_lib: ctypes.CDLL | None = None
_load_error: str | None = None
_tried = False


def get_library() -> ctypes.CDLL | None:
    """懒加载原生库；加载失败返回 None，错误原因见 load_error()。"""
    global _lib, _load_error, _tried
    if _tried:
        return _lib
    with _lock:
        if _tried:
            return _lib
        _tried = True
        try:
            lib = ctypes.CDLL(str(DLL_PATH))
            lib.zrs_version.argtypes = []
            lib.zrs_version.restype = ctypes.c_uint32
            lib.zrs_audio_create.argtypes = [
                ctypes.c_size_t, ctypes.c_size_t, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p,
                ctypes.c_size_t, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p,
                ctypes.c_void_p,
            ]
            lib.zrs_audio_create.restype = ctypes.c_void_p
            lib.zrs_audio_max_corr.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p]
            lib.zrs_audio_max_corr.restype = ctypes.c_int
            lib.zrs_audio_destroy.argtypes = [ctypes.c_void_p]
            lib.zrs_audio_destroy.restype = None
            lib.zrs_blackout_create.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_size_t, ctypes.c_void_p]
            lib.zrs_blackout_create.restype = ctypes.c_void_p
            lib.zrs_blackout_rect.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
            lib.zrs_blackout_rect.restype = ctypes.c_int
            lib.zrs_blackout_match.argtypes = [
                ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t, ctypes.c_size_t,
                ctypes.c_size_t, ctypes.c_size_t, ctypes.c_void_p,
            ]
            lib.zrs_blackout_match.restype = ctypes.c_int
            lib.zrs_blackout_destroy.argtypes = [ctypes.c_void_p]
            lib.zrs_blackout_destroy.restype = None
            version = int(lib.zrs_version())
            if version != PROTOCOL_VERSION:
                raise RuntimeError(f"DLL 协议版本 {version} 与插件要求 {PROTOCOL_VERSION} 不一致")
            _lib = lib
        except Exception as exc:  # noqa: BLE001
            _load_error = f"{type(exc).__name__}: {exc}"
            _lib = None
    return _lib


def load_error() -> str | None:
    get_library()
    return _load_error


def version() -> int:
    lib = get_library()
    return int(lib.zrs_version()) if lib is not None else 0


def create_blackout(raw: np.ndarray, mask: np.ndarray | None) -> tuple[int, tuple[int, int, int, int]] | None:
    """由 RGB 模板与可选掩码构建 Rust 侧涂黑核心块，返回 (句柄, (core_x, core_y, core_w, core_h))。"""
    lib = get_library()
    if lib is None:
        return None
    raw_c = np.ascontiguousarray(raw, dtype=np.uint8)
    h, w = raw_c.shape[:2]
    mask_ptr = None
    mask_c = None
    if mask is not None:
        mask_c = np.ascontiguousarray(mask, dtype=np.uint8)
        mask_ptr = mask_c.ctypes.data
    handle = lib.zrs_blackout_create(raw_c.ctypes.data, w, h, mask_ptr)
    if not handle:
        return None
    rect = np.zeros(4, dtype=np.uintp)
    rc = lib.zrs_blackout_rect(handle, rect.ctypes.data)
    if rc != 0:
        lib.zrs_blackout_destroy(handle)
        return None
    return int(handle), (int(rect[0]), int(rect[1]), int(rect[2]), int(rect[3]))


def blackout_match(handle: int, rgb: np.ndarray, position: tuple[int, int]) -> float | None:
    """rgb 必须是 C 连续 uint8、HxWx3；返回分数，退化情况返回 None。"""
    lib = get_library()
    if lib is None:
        return None
    h, w = rgb.shape[:2]
    score = ctypes.c_double(0.0)
    rc = lib.zrs_blackout_match(handle, rgb.ctypes.data, w, h, int(position[0]), int(position[1]), ctypes.byref(score))
    if rc != 0:
        return None
    return float(score.value)


def destroy_blackout(handle: int) -> None:
    lib = get_library()
    if lib is not None and handle:
        lib.zrs_blackout_destroy(handle)


def create_audio(
    window: int,
    fft_size: int,
    b: np.ndarray,
    a: np.ndarray,
    zi: np.ndarray,
    lengths: np.ndarray,
    templates_flat: np.ndarray,
    masks: list[tuple[int, int]],
    denom: np.ndarray,
) -> int:
    lib = get_library()
    if lib is None:
        raise RuntimeError(load_error() or "原生库未加载")
    b = np.ascontiguousarray(b, dtype=np.float64)
    a = np.ascontiguousarray(a, dtype=np.float64)
    zi = np.ascontiguousarray(zi, dtype=np.float64)
    lengths = np.ascontiguousarray(lengths, dtype=np.uint64)
    templates_flat = np.ascontiguousarray(templates_flat, dtype=np.float64)
    denom = np.ascontiguousarray(denom, dtype=np.float64)
    mask_start = np.ascontiguousarray([m[0] for m in masks], dtype=np.uint64)
    mask_stop = np.ascontiguousarray([m[1] for m in masks], dtype=np.uint64)
    handle = lib.zrs_audio_create(
        int(window), int(fft_size), b.ctypes.data, a.ctypes.data, zi.ctypes.data,
        len(lengths), lengths.ctypes.data, templates_flat.ctypes.data,
        mask_start.ctypes.data, mask_stop.ctypes.data, denom.ctypes.data,
    )
    if not handle:
        raise RuntimeError("zrs_audio_create 返回空句柄")
    return int(handle)


def audio_max_corr(handle: int, y: np.ndarray) -> np.ndarray:
    lib = get_library()
    if lib is None:
        raise RuntimeError(load_error() or "原生库未加载")
    out = np.empty(3, dtype=np.float64)
    rc = lib.zrs_audio_max_corr(handle, y.ctypes.data, out.ctypes.data)
    if rc != 0:
        raise RuntimeError(f"zrs_audio_max_corr 失败 rc={rc}")
    return out


def destroy_audio(handle: int) -> None:
    lib = get_library()
    if lib is not None and handle:
        lib.zrs_audio_destroy(handle)
