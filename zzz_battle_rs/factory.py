"""Rust 战斗加速插件工厂。"""

from __future__ import annotations

from typing import TYPE_CHECKING

from one_dragon.base.config.auto_battle_accel_config import get_auto_battle_accel_config
from one_dragon.base.operation.application.application_factory import ApplicationFactory
from one_dragon.base.operation.application_base import Application

from . import const
from .app import ZzzBattleRsApp

if TYPE_CHECKING:
    from one_dragon.base.operation.application.application_run_record import (
        AppRunRecord,
    )

    from zzz_od.context.zzz_context import ZContext


class ZzzBattleRsAppFactory(ApplicationFactory):

    def __init__(self, ctx: ZContext) -> None:
        ApplicationFactory.__init__(self, const)
        self.ctx: ZContext = ctx

    def create_application(self, instance_idx: int, group_id: str) -> Application:
        return ZzzBattleRsApp(self.ctx)

    def create_run_record(self, instance_idx: int) -> AppRunRecord | None:
        """独立工具，不记每日运行记录。"""
        return None

    def get_accel_config(self):
        """设置界面与主程序共用同一份总开关配置。"""
        return get_auto_battle_accel_config()
