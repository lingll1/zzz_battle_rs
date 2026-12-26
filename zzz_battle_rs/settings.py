"""Rust 战斗加速插件的本地总开关配置。

开关按机器保存在一条龙数据目录的 ``config/auto_battle_accel.yml``，与主程序其他配置同目录。
把配置类随插件分发，标准版上游无需合并主程序补丁也能使用同一个总开关。
"""

from __future__ import annotations

import threading

from one_dragon.base.config.yaml_config import YamlConfig

DEFAULT_AUTO_BATTLE_ACCEL_ENABLED = True


class AutoBattleAccelConfig(YamlConfig):

    def __init__(self) -> None:
        YamlConfig.__init__(self, module_name='auto_battle_accel')

    @property
    def enabled(self) -> bool:
        value = self.get('enabled', DEFAULT_AUTO_BATTLE_ACCEL_ENABLED)
        if isinstance(value, bool):
            return value
        if isinstance(value, str):
            return value.strip().lower() in ('1', 'true', 'yes', 'on')
        return DEFAULT_AUTO_BATTLE_ACCEL_ENABLED

    @enabled.setter
    def enabled(self, new_value: bool) -> None:
        self.update('enabled', bool(new_value))


_instance: AutoBattleAccelConfig | None = None
_instance_lock = threading.Lock()


def get_auto_battle_accel_config() -> AutoBattleAccelConfig:
    global _instance
    if _instance is None:
        with _instance_lock:
            if _instance is None:
                _instance = AutoBattleAccelConfig()
    return _instance


def is_auto_battle_accel_enabled() -> bool:
    """读取总开关；配置异常时按默认开启处理，避免影响自动战斗主流程。"""
    try:
        return get_auto_battle_accel_config().enabled
    except Exception:  # noqa: BLE001
        return DEFAULT_AUTO_BATTLE_ACCEL_ENABLED
