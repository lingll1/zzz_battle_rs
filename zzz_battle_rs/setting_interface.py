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
                '总开关，默认开启。控制 Rust 原生加速与主程序连携头像优先：'
                '关闭后卸下模板匹配与声音互相关补丁，连携识别恢复原版全量顺序；'
                '改动即时生效，不改变识别时机、阈值、线程数或切人逻辑'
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
                content=gt('请重启一条龙后再试；Rust 补丁会随开关即时切换'),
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
            '已启用：Rust 两条热路径走原生内核，连携识别优先尝试本场已识别的头像'
            if value
            else '已停用：Rust 原生补丁已卸下，连携识别恢复原版全量候选顺序'
        )
        InfoBar.success(
            title=gt(title),
            content=gt(content),
            orient=Qt.Orientation.Horizontal,
            position=InfoBarPosition.TOP,
            duration=5000,
            parent=self,
        )
