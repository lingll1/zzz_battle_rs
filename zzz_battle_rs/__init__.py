"""绝区零一条龙 Rust 战斗加速插件（开发版）。

导入时按总开关尝试启用两类加速补丁（失败自动退回原实现，不影响主程序）：
- 模板涂黑固定落位匹配 → Rust 内核（战斗头像、快速支援、角色状态模板）
- 声音闪避三模板互相关 → Rust 内核

总开关在「Rust 战斗加速」应用设置里（持久化到 config/auto_battle_accel.yml，默认开启）。
环境变量 ZZZ_BATTLE_RS_DISABLE=1 仍可作为只停用原生补丁的强制覆盖。
"""

try:
    from .accel import sync_with_switch as _sync_with_switch

    _sync_with_switch()
except Exception:  # noqa: BLE001 - 插件导入绝不能拖垮主程序
    pass
