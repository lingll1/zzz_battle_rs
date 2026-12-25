"""「Rust 战斗加速」在应用设置里的入口。"""

from one_dragon_qt.services.app_setting.app_setting_provider import (
    AppSettingProvider,
    SettingType,
)

from .const import APP_ID


class ZzzBattleRsAppSetting(AppSettingProvider):
    app_id = APP_ID
    setting_type = SettingType.INTERFACE

    @staticmethod
    def get_setting_cls() -> type:
        from .setting_interface import ZzzBattleRsSettingInterface

        return ZzzBattleRsSettingInterface
