"""Rust 战斗加速自检应用：作为独立工具出现在应用列表，运行一次即输出内核状态。"""

from __future__ import annotations

from typing import TYPE_CHECKING

from one_dragon.base.operation.operation_node import operation_node
from one_dragon.base.operation.operation_round_result import OperationRoundResult
from one_dragon.utils.log_utils import log
from zzz_od.application.zzz_application import ZApplication

from . import const, native

if TYPE_CHECKING:
    from zzz_od.context.zzz_context import ZContext


class ZzzBattleRsApp(ZApplication):
    """自检节点：确认原生库加载、补丁已安装；不操作游戏画面。"""

    def __init__(self, ctx: ZContext) -> None:
        ZApplication.__init__(
            self,
            ctx=ctx,
            app_id=const.APP_ID,
            op_name=const.APP_NAME,
            need_check_game_win=False,
        )

    @operation_node(name="Rust 内核自检", is_start_node=True)
    def check_kernel(self) -> OperationRoundResult:
        from . import accel
        from .settings import is_auto_battle_accel_enabled

        if not is_auto_battle_accel_enabled():
            accel.sync_with_switch()
            msg = '总开关已关闭，自动战斗加速未启用'
            log.info(f'Rust 战斗加速自检: {msg}')
            return self.round_success(status=msg)

        # 纯 Python 插件包不含可执行文件：首次运行时从 GitHub Release 下载原生内核并校验 sha256
        ok_download, detail = native.ensure_native_download()
        log.info(f"Rust 战斗加速: {detail}")
        lib = native.get_library()
        if lib is None:
            msg = f"原生库不可用，继续使用原实现：{native.load_error()}"
            log.warning(f"Rust 战斗加速: {msg}")
            return self.round_success(status=msg)
        ok = accel.sync_with_switch()
        state = '已启用' if ok else '原生部分未启用（内核不可用、被环境变量停用或安装失败）'
        msg = f"内核 v{native.version()}，加速补丁{state}：{accel.summary()}；{detail}"
        log.info(f"Rust 战斗加速自检: {msg}")
        return self.round_success(status=msg)
