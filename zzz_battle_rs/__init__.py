"""绝区零一条龙 Rust 战斗加速插件（开发版）。

导入时按总开关尝试启用两类加速补丁（失败自动退回原实现，不影响主程序）：
- 模板涂黑固定落位匹配 → Rust 内核（战斗头像、快速支援、角色状态模板）
- 声音闪避三模板互相关 → Rust 内核

总开关在「Rust 战斗加速」应用设置里（持久化到 config/auto_battle_accel.yml，默认开启）。
同一开关还控制主程序的连携头像优先缓存（本场已识别过的头像模板先用，未达标回退原版全量扫描）；
该逻辑位于主程序 auto_battle_context.py，由开关即时控制。
环境变量 ZZZ_BATTLE_RS_DISABLE=1 仍可作为只停用 Rust 原生补丁的强制覆盖，不影响主程序连携缓存。
"""

try:
    from .accel import sync_with_switch as _sync_with_switch

    _sync_with_switch()
except Exception:  # noqa: BLE001 - 插件导入绝不能拖垮主程序
    pass
