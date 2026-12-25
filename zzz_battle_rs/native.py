"""ctypes 绑定与原生内核获取。

插件包按一条龙插件市场规定只含 Python 源码，不携带可执行文件。Rust 内核（zzz_battle_rs.dll）
的获取顺序：
1. 环境变量 ZZZ_BATTLE_RS_DLL 指定的路径；
2. 一条龙数据目录 plugin_data/zzz_battle_rs/zzz_battle_rs.dll（推荐，插件更新不会覆盖）；
3. 插件目录旁的 zzz_battle_rs.dll（本地开发时可直接放这里）。

运行应用列表里的「Rust 战斗加速」会从本仓库 GitHub Release（v0.1.1 附件）按需下载到第 2 个位置，
并用固定 sha256 校验；校验不通过不会启用。网络不可用时可手动从 Release 下载同名文件放到数据目录。
"""

from __future__ import annotations

import ctypes
import hashlib
import os
import tempfile
import threading
import urllib.request
from pathlib import Path

import numpy as np

from one_dragon.utils import os_utils

DLL_NAME = "zzz_battle_rs.dll"
PLUGIN_DIR = Path(__file__).with_name(DLL_NAME)
DLL_URL = "https://github.com/lingll1/zzz_battle_rs/releases/download/v0.1.1/zzz_battle_rs.dll"
DLL_SHA256 = "3f4f649dd0f0bca81313774894c7453d6b94b5fd492844b4566ef107d6121a20"
PROTOCOL_VERSION = 1

_lock = threading.Lock()
_lib: ctypes.CDLL | None = None
_load_error: str | None = None
_tried = False


def data_dir() -> Path:
    """一条龙的数据目录，插件更新时不会被覆盖。"""
    return Path(os_utils.get_path_under_work_dir("plugin_data", "zzz_battle_rs"))


def find_dll() -> Path | None:
    """按优先级查找可用的原生库文件。"""
    env_path = os.environ.get("ZZZ_BATTLE_RS_DLL", "").strip()
    candidates = []
    if env_path:
        candidates.append(Path(env_path))
    candidates.append(data_dir() / DLL_NAME)
    candidates.append(PLUGIN_DIR)
    for candidate in candidates:
        if candidate.is_file():
            return candidate
    return None


def _reset_library() -> None:
    global _lib, _load_error, _tried
    with _lock:
        _lib = None
        _load_error = None
        _tried = False


def ensure_native_download(timeout: float = 60.0) -> tuple[bool, str]:
    """确保原生库就位：已存在直接返回；否则从 GitHub Release 下载并校验 sha256。"""
    existing = find_dll()
    if existing is not None:
        return True, f"已找到原生库：{existing}"
    target = data_dir() / DLL_NAME
    tmp_path: Path | None = None
    try:
        target.parent.mkdir(parents=True, exist_ok=True)
        request = urllib.request.Request(DLL_URL, headers={"User-Agent": "zzz_battle_rs-plugin"})
        digest = hashlib.sha256()
        with urllib.request.urlopen(request, timeout=timeout) as response:
            with tempfile.NamedTemporaryFile(dir=str(target.parent), prefix="dl_", suffix=".tmp", delete=False) as tmp:
                tmp_path = Path(tmp.name)
                while True:
                    chunk = response.read(65536)
                    if not chunk:
                        break
                    digest.update(chunk)
                    tmp.write(chunk)
        if digest.hexdigest() != DLL_SHA256:
            tmp_path.unlink(missing_ok=True)
            return False, f"原生库 sha256 校验失败：{digest.hexdigest()[:16]}…，已丢弃"
        os.replace(tmp_path, target)
        tmp_path = None
    except Exception as exc:  # noqa: BLE001 - 网络/磁盘异常只报告，不向上抛
        if tmp_path is not None:
            try:
                tmp_path.unlink(missing_ok=True)
            except OSError:
                pass
        return False, f"下载原生库失败：{type(exc).__name__}: {exc}"
    _reset_library()
    return True, f"原生库已下载并通过 sha256 校验：{target}"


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
            path = find_dll()
            if path is None:
                raise FileNotFoundError(
                    f"未找到 {DLL_NAME}；请在应用列表运行一次「Rust 战斗加速」以下载内核，或手动放到 {data_dir()}"
                )
            lib = ctypes.CDLL(str(path))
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
