"""绝区零一条龙 Rust 战斗加速插件（开发版）。

导入时按开关尝试启用两类加速补丁（失败自动退回原实现，不影响主程序）：
- 模板涂黑固定落位匹配 → Rust 内核（战斗头像、快速支援、角色状态模板）
- 声音闪避三模板互相关 → Rust 内核

设置环境变量 ZZZ_BATTLE_RS_DISABLE=1 可临时关闭自动启用。
"""

import os

if os.environ.get("ZZZ_BATTLE_RS_DISABLE", "0").lower() not in ("1", "true", "yes"):
    try:
        from .accel import install as _install

        _install()
    except Exception:  # noqa: BLE001 - 插件导入绝不能拖垮主程序
        pass
