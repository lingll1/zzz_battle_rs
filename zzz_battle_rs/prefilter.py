"""在标准版一条龙里为自动战斗检查加一层轻量的到期预筛。

只在提交任务前做只读判断：当前帧时间距上次实际执行还不到配置随机间隔的下界时，
这次检查必然会在工作线程里立刻返回。此时直接返回一个已完成的结果，不再提交线程池任务。
到期后的任务仍交给原工作线程、原方法，随机抽签、锁、阈值、状态写入和提交顺序都不变。

主程序若已合并预筛补丁（例如 PR #3241），这里检测到后不会再包装执行器。
"""

from __future__ import annotations

from concurrent.futures import Future
from typing import Any

from one_dragon.utils.log_utils import log

_EXECUTOR_MARK = "_zrs_prefilter_original_submit"
_TRACKED_SUBMIT_ATTRS = ("_battle_state_check_executor", "gpu_executor")

# (实例类型名, 方法名) -> (上次执行时间属性, 间隔属性, screenshot_time 在参数中的位置)
_CHECKS: dict[tuple[str, str], tuple[str, str, int]] = {
    ("AutoBattleDodgeContext", "check_dodge_audio"): ("_last_check_audio_time", "_check_audio_interval", 0),
    ("AutoBattleDodgeContext", "check_dodge_flash"): ("_last_check_dodge_time", "_check_dodge_interval", 1),
    ("AutoBattleAgentContext", "check_agent_related"): ("_last_check_agent_time", "_check_agent_interval", 1),
    ("AutoBattleContext", "check_quick_assist"): ("_last_check_quick_time", "_check_quick_interval", 1),
    ("AutoBattleContext", "check_switch_backup"): ("_last_check_switch_backup_time", "_check_switch_backup_interval", 1),
    ("AutoBattleContext", "_check_distance_with_lock"): ("_last_check_distance_time", "_check_distance_interval", 1),
    ("AutoBattleContext", "check_chain_attack"): ("_last_check_chain_time", "_check_chain_interval", 1),
    ("AutoBattleContext", "_check_battle_end"): ("_last_check_end_time", "_check_end_interval", 1),
}

_INSTALLED = False
STATS: dict[str, int] = {"submitted": 0, "skipped": 0}
SKIPPED_BY_METHOD: dict[str, int] = {}


def _min_interval(value: Any) -> float:
    """与 cal_utils.min_in_range 同口径：None/空序列视为 0，列表取最小下界。"""
    if value is None:
        return 0.0
    if isinstance(value, (list, tuple)):
        if not value:
            return 0.0
        return min(_min_interval(item) for item in value)
    return float(value)


def _is_due(owner: Any, name: str, args: tuple[Any, ...]) -> bool:
    """只读判断；属性缺失、形态变化或参数不足时保守返回 True（照常提交）。"""
    if name == "run_all_checks":
        try:
            if len(args) < 2:
                return True
            now = float(args[1])
            last_times = owner._last_check_times
            intervals = owner._current_intervals
            for task in owner.tasks:
                interval = float(intervals[task.task_id])
                if interval > 0 and now - last_times[task.task_id] >= interval:
                    return True
        except Exception:  # noqa: BLE001
            return True
        return False

    spec = _CHECKS.get((type(owner).__name__, name))
    if spec is None:
        return True
    last_attr, interval_attr, time_pos = spec
    try:
        if len(args) <= time_pos:
            return True
        now = float(args[time_pos])
        last = float(getattr(owner, last_attr))
        # 原方法执行条件：not (now - last < random_in_range(interval))。
        # 随机区间下界都还没到，就必然立刻返回；随机列表的下界同样取最小值。
        return not (now - last < _min_interval(getattr(owner, interval_attr)))
    except Exception:  # noqa: BLE001
        return True


def _completed(value: Any) -> Future:
    future: Future = Future()
    future.set_result(value)
    return future


def _wrap_submit(original):
    def submit(fn, *args, **kwargs):
        owner = getattr(fn, "__self__", None)
        name = getattr(fn, "__name__", "")
        if owner is None or name in ("run_task", "checker.run_task"):
            return original(fn, *args, **kwargs)
        STATS["submitted"] += 1
        if _is_due(owner, name, args):
            return original(fn, *args, **kwargs)
        STATS["skipped"] += 1
        STATS["submitted"] -= 1
        key = f"{type(owner).__name__}.{name}"
        SKIPPED_BY_METHOD[key] = SKIPPED_BY_METHOD.get(key, 0) + 1
        # 音频被跳过的原返回值是 False，闪光检查会读取 audio_future.result()；
        # 其他检查被跳过时原方法返回 None。已完成 Future 兼容 result/add_done_callback。
        return _completed(False if name == "check_dodge_audio" else None)

    submit._zrs_prefilter_wrapper = True  # type: ignore[attr-defined]
    return submit


def _executors() -> list[Any]:
    import zzz_od.auto_battle.auto_battle_context as battle_mod

    result = []
    for attr in _TRACKED_SUBMIT_ATTRS:
        executor = getattr(battle_mod, attr, None)
        if executor is not None and hasattr(executor, "submit"):
            if all(executor is not item for item in result):
                result.append(executor)
    return result


def _has_native_prefilter() -> bool:
    """主程序已有到期预筛方法时由主程序负责，插件不重复包装。"""
    try:
        from zzz_od.auto_battle.auto_battle_agent_context import AutoBattleAgentContext
        from zzz_od.auto_battle.auto_battle_context import AutoBattleContext
        from zzz_od.auto_battle.auto_battle_dodge_context import AutoBattleDodgeContext
        from zzz_od.auto_battle.auto_battle_target_context import (
            AutoBattleTargetContext,
        )

        return all((
            hasattr(AutoBattleDodgeContext, "has_due_dodge_audio"),
            hasattr(AutoBattleDodgeContext, "has_due_dodge_flash"),
            hasattr(AutoBattleAgentContext, "has_due_agent_check"),
            hasattr(AutoBattleTargetContext, "has_due_checks"),
            hasattr(AutoBattleContext, "has_due_chain_attack"),
            hasattr(AutoBattleContext, "has_due_quick_assist"),
            hasattr(AutoBattleContext, "has_due_switch_backup"),
            hasattr(AutoBattleContext, "has_due_battle_end"),
            hasattr(AutoBattleContext, "has_due_battle_distance"),
        ))
    except Exception:  # noqa: BLE001
        return False


def install() -> str:
    """按当前主程序安装：返回 native / patched / off。幂等，可跨插件模块重载。"""
    global _INSTALLED
    if _has_native_prefilter():
        uninstall()
        return "native"
    for executor in _executors():
        # 模块重载后实例上可能仍是上一轮的包装函数；始终从真正的原 submit 重新包装一层。
        original = executor.__dict__.get(_EXECUTOR_MARK, executor.submit)
        executor.__dict__[_EXECUTOR_MARK] = original
        executor.submit = _wrap_submit(original)
    _INSTALLED = True
    return "patched"


def uninstall() -> None:
    """卸下插件包装并恢复原 submit；主程序原生预筛不受影响。"""
    global _INSTALLED
    for executor in _executors():
        original = executor.__dict__.get(_EXECUTOR_MARK)
        if original is not None:
            executor.submit = original
            del executor.__dict__[_EXECUTOR_MARK]
    _INSTALLED = False


def sync_with_switch(enabled: bool) -> str:
    """总开关关闭时卸下；开启时按主程序选择原生或插件包装。"""
    if not enabled:
        uninstall()
        return "off"
    mode = install()
    if mode == "native":
        log.info("Rust 战斗加速: 主程序已含到期预筛，插件不重复包装执行器")
    elif mode == "patched":
        log.info("Rust 战斗加速: 已启用执行器到期预筛（未到期任务不再提交线程池）")
    return mode


def mode() -> str:
    if _INSTALLED:
        return "patched"
    return "native" if _has_native_prefilter() else "off"


def summary() -> str:
    current = mode()
    return f"mode={current} skipped={STATS['skipped']} delegated={STATS['submitted']} by_method={SKIPPED_BY_METHOD}"
