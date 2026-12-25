"""Rust 战斗加速设置页：自动战斗加速版本的总开关。"""

from __future__ import annotations

from typing import TYPE_CHECKING

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QWidget
from qfluentwidgets import FluentIcon, InfoBar, InfoBarPosition

from one_dragon.base.config.auto_battle_accel_config import get_auto_battle_accel_config
from one_dragon.utils.i18_utils import gt
from one_dragon.utils.log_utils import log
from one_dragon_qt.widgets.column import Column
from one_dragon_qt.widgets.setting_card.switch_setting_card import SwitchSettingCard
from one_dragon_qt.widgets.vertical_scroll_interface import VerticalScrollInterface

from . import const

if TYPE_CHECKING:
    from zzz_od.context.zzz_context import ZContext


def _icon(name: str, fallback: str = 'INFO'):
    return getattr(FluentIcon, name, None) or getattr(FluentIcon, fallback, FluentIcon.INFO)


class ZzzBattleRsSettingInterface(VerticalScrollInterface):

    def __init__(self, ctx: ZContext, parent: QWidget | None = None) -> None:
        self.ctx: ZContext = ctx
        VerticalScrollInterface.__init__(
            self,
            object_name='zzz_battle_rs_setting_interface',
            content_widget=None,
            parent=parent,
            nav_text_cn=const.APP_NAME,
        )
        self.config = get_auto_battle_accel_config()

    def get_content_widget(self) -> QWidget:
        self.content_widget = Column()
        self.enable_card = SwitchSettingCard(
            icon=_icon('SPEED_HIGH'),
            title=gt('启用自动战斗加速'),
            content=gt(
                '总开关，默认开启。关闭后停用 Rust 原生加速并退回原版闪避、连携识别逻辑；'
                '开关改动即时生效，模型线程数需重启一条龙后完全恢复'
            ),
        )
        self.enable_card.value_changed.connect(self._on_enabled_changed)
        self.content_widget.add_widget(self.enable_card)
        return self.content_widget

    def on_interface_shown(self) -> None:
        super().on_interface_shown()
        self.config = get_auto_battle_accel_config()
        self.enable_card.setValue(self.config.enabled, emit_signal=False)

    def _on_enabled_changed(self, value: bool) -> None:
        self.config.enabled = value
        try:
            from . import accel

            active = accel.sync_with_switch()
        except Exception:  # noqa: BLE001
            log.error('切换自动战斗加速总开关失败', exc_info=True)
            active = False
            InfoBar.warning(
                title=gt('已保存开关，但同步补丁时出错'),
                content=gt('请重启一条龙后再试；Rust 补丁与连携识别会随开关即时切换'),
                orient=Qt.Orientation.Horizontal,
                position=InfoBarPosition.TOP,
                duration=5000,
                parent=self,
            )
            return

        if value and not active:
            message = '原生内核尚未就绪或安装失败：请先在应用列表运行「Rust 战斗加速」下载并校验内核'
            InfoBar.warning(
                title=gt('加速总开关已开启'),
                content=gt(message),
                orient=Qt.Orientation.Horizontal,
                position=InfoBarPosition.TOP,
                duration=5000,
                parent=self,
            )
            return

        title = '自动战斗加速已启用' if value else '自动战斗加速已停用'
        content = (
            'Rust 原生补丁已生效，降硬件改动已开启；重启一条龙后模型线程数也会更新'
            if value
            else 'Rust 原生补丁已卸下，降硬件改动已退回原版逻辑；重启一条龙后恢复原版模型线程数'
        )
        InfoBar.success(
            title=gt(title),
            content=gt(content),
            orient=Qt.Orientation.Horizontal,
            position=InfoBarPosition.TOP,
            duration=5000,
            parent=self,
        )
