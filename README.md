# Rust 战斗加速（zzz_battle_rs）

[![License: MITNC-1.1](https://img.shields.io/badge/License-MITNC--1.1-red.svg)](./LICENSE)

[绝区零一条龙 / ZenlessZoneZero-OneDragon](https://github.com/OneDragon-Anything/ZenlessZoneZero-OneDragon) 的第三方插件：把自动战斗里两处最耗 CPU 的识别内核换成 Rust 原生实现，降低低配机器的负担；任何异常自动退回原实现，不影响脚本继续运行。

- 一条龙主仓库：<https://github.com/OneDragon-Anything/ZenlessZoneZero-OneDragon>
- 插件开发规范：[`docs/develop/guides/application_plugin_guide.md`](https://github.com/OneDragon-Anything/ZenlessZoneZero-OneDragon/blob/main/docs/develop/guides/application_plugin_guide.md)
- 插件模板仓：<https://github.com/OneDragon-Anything/plugin-template>

## v0.1.4 精简版与启用开关

v0.1.4 是一次**回归修复版**：实机对局表明，之前加入的“降硬件占用”主程序改动会改变闪避或连携识别时序并引发误判。本版把自动战斗主程序恢复为上游原版逻辑，**只保留 Rust 对两条热路径的原生替换**。

插件在应用设置里保留**总开关**，读取 `one_dragon.base.config.auto_battle_accel_config`，配置保存在数据目录 `config/auto_battle_accel.yml`（`enabled: true` 或 `false`，默认开启）。开关只控制 Rust 补丁：开启时挂载模板涂黑匹配与声音互相关两处原生实现；关闭时即时卸下补丁、恢复 Python 原方法。它不改变连携切人、模型线程数、识别顺序或任何战斗决策。

**已撤回的主程序改动（当前源码均不含）**：

- 闪光 YOLO 限 2 线程、闪避“先音频后视觉跳过画面”：实机出现声音误命中抢占红光/黄光、视觉被阻塞而不闪避，已恢复原版并行识别与默认线程数。
- 连携红条 3 秒识别窗、候选角色优先重排：实机出现琉音长 A 连携切人错误。改动时间窗会保留旧状态、重排候选会改变首命中结果，收益只有几十毫秒；已恢复原版每帧识别与原候选顺序。离线日志没有按键与候选画面，无法宣称锁定了唯一故障帧，撤回是为了让该链路回到上游已验证实现。
- OCR 的 ONNX Runtime 会话线程上限 2：可能拖慢 OCR 与其它状态处理，已随连携改动一并撤回，恢复运行时默认线程数。

主程序配套代码在个人分叉 [`lingll1:accel-auto-battle`](https://github.com/lingll1/ZenlessZoneZero-OneDragon/tree/accel-auto-battle) 与 [PR #3237](https://github.com/OneDragon-Anything/ZenlessZoneZero-OneDragon/pull/3237) 中，现在只新增总开关读取类 `src/one_dragon/base/config/auto_battle_accel_config.py`，供插件读取开关；不再包含任何识别、连携或线程优化。**上游未合并前，v0.1.4 需要主程序包含这个配置类（分叉分支已提供）；上游原版用户可继续用无需配置类的 v0.1.2。**

## 它加速了什么

| 热路径 | 说明 | 原实现（单次中位） | 本插件（单次中位，同机对照） |
|---|---|---:|---:|
| 战斗头像涂黑固定落位匹配 | 前台头像 98 个候选模板全量枚举 | 80.3 ms | 4.2 ms（约 19×） |
| 战斗头像涂黑固定落位匹配 | 后台槽位 96 个候选模板全量枚举 | 46.4 ms | 6.4 ms（约 7×） |
| 声音闪避三模板互相关 | 0.5 s 录音窗的 `filtfilt` + FFT 互相关（每 20 ms 一次） | 3.08 ms | 1.34 ms（约 2.3×） |

同一套 Rust 内核也加速「快速支援」头像与角色状态模板用到的涂黑固定落位匹配。

**没有加速的部分**（仍走原实现）：普攻按钮匹配、连携头像滑窗、闪光 YOLO 推理、截屏、按键输入。插件只替换两处函数实现，不改变这些步骤的频率、线程数或识别顺序。

> 数据来自开发机对真实 1080p 战斗截图与真实音频模板的微基准，未覆盖所有角色/皮肤与实机全部场景；数值仅供参考，以实机表现为准。

## 工作原理

插件包按一条龙插件市场规定只含 Python 源码与资源，不携带可执行文件。Rust 内核 `zzz_battle_rs.dll` 由本仓库 GitHub Release 单独提供，插件首次运行自检时下载并校验 sha256（详见下文「获取原生内核」）。

内核就位后，插件把两个方法替换为 Rust 实现（`accel.py`）：

1. `TemplateMatcher.match_template_blackout`：用 Rust 侧预编译的「涂黑核心块」做单通道池化相关，坐标、阈值、`only_best` 语义与原方法一致；模板不满足涂黑门槛或不是 `raw` 模板时直接调用原方法。
2. `AutoBattleDodgeContext.get_max_corr`：Rust 实现 `filtfilt` + `realfit` FFT 互相关，返回三个模板各自的最大相关系数。

原生库由本仓库 `src/` 下的 Rust 源码编译，Python 侧经 `ctypes` 调用；只依赖 Rust 标准库与 `png`、`rustfft`、`realfft`、`serde_json` 四个 crate，不引入 OpenCV/Python 运行时。

### 自动回退

以下任一情况发生时会退回一条龙原实现，不弹出错误、不中断自动战斗：

- 原生库缺失、加载失败或协议版本不一致；
- 模板不满足涂黑门槛（原方法本身也会退回带掩码滑窗）；
- 模板类型不是 `raw`、输入不是 8 位 RGB 图像、或任何运行时异常（每个调用点单独回退）。

### 已知限制与缺陷

- Rust 内核只替换头像涂黑固定落位与声音互相关两处，不改变识别模型、阈值或闪避决策顺序；音频模型本身在噪声下误触发、红光/黄光窗口太短等原版问题仍然存在。
- **降硬件收益有限**：只优化 Rust 覆盖的两条热路径，闪光 YOLO、OCR、连携 98 模板头像枚举等其它 CPU 开销与上游原版相同。之前尝试的四项主程序优化已全部撤回。
- 启动时开关初始读取失败会按默认开启处理；关闭状态保存在 `config/auto_battle_accel.yml`。`ZZZ_BATTLE_RS_DISABLE=1` 只强制禁用 Rust 补丁，不影响其它逻辑。
- v0.1.4 的工厂、设置页与补丁安装会读取 `one_dragon.base.config.auto_battle_accel_config`；若主程序没有该模块，插件加载会失败。配套分叉分支只提供这个配置类，不含识别逻辑改动。
- 最新验证为离线重载回归与本地重启加载：两条补丁重载后各只包一层、命中与声音结果一致；v0.1.3 的实机回归已通过完整撤回相关主程序改动处理，v0.1.4 仍需实机对局确认闪避与连携表现。

## 安装

要求：Windows x64 的一条龙（核心 API ≥ 1，Python ≥ 3.11）。**v0.1.4 需要主程序包含总开关读取类，可使用分叉 `accel-auto-battle` 分支或包含 PR #3237 的版本；该分支相对上游只新增配置类，不含识别与线程改动。上游原版未合并前可继续用 v0.1.2。**

### 方式一：插件商店（上架后）

在一条龙「插件管理」中搜索 **Rust 战斗加速** 订阅即可。安装后先做一次「获取原生内核」（见下）。

### 方式二：手动安装 Release 包

1. 到 [Releases](https://github.com/lingll1/zzz_battle_rs/releases) 下载最新的 `zzz_battle_rs.zip`。
2. 在一条龙「插件管理」里导入该 zip；或解压后把整个 `zzz_battle_rs` 文件夹放到一条龙的 `plugins/zzz_battle_rs/`。
3. 完全关闭并重启一条龙。

### 方式三：本仓库直接参与开发

把仓库克隆到 `plugins/.dev/` 下的仓库布局（`plugins/.dev/<仓库>/<插件ID>/`），一条龙会自动识别 `zzz_battle_rs/` 子目录为开发版插件。本地开发可把自行编译的 `zzz_battle_rs.dll` 放到插件目录旁，启动时直接加载。

## 获取原生内核（首次必做一次）

插件包本身不含 `.dll`。安装并重启一条龙后：

1. 在应用列表里运行独立工具 **Rust 战斗加速**。
2. 它会把 `zzz_battle_rs.dll`（约 2.3 MB）从本仓库 Release `v0.1.1` 下载到一条龙数据目录 `plugin_data/zzz_battle_rs/`，然后做 sha256 校验并立即启用补丁；日志会打印 `原生库已下载并通过 sha256 校验` 与 `Rust 战斗加速已启用（内核 v1）`。
3. 下载失败（离线或网络受限）时，可手动从同一 Release 页面下载 `zzz_battle_rs.dll`，放到 `plugin_data/zzz_battle_rs/` 后再运行一次该工具。

之后每次启动一条龙都会自动检测到数据目录里的内核并启用加速，无需重复操作。内核位置优先级：环境变量 `ZZZ_BATTLE_RS_DLL` → `plugin_data/zzz_battle_rs/zzz_battle_rs.dll` → 插件目录旁的 `zzz_battle_rs.dll`。

风险声明：本插件声明 `filesystem`（写入一条龙数据目录保存内核）与 `network`（仅访问本仓库 GitHub Release 下载内核与更新时检查）。

## 使用与确认

- 内核就位后正常使用「自动战斗」「战斗助手」或一条龙日常即可。
- 日志（一条龙目录 `.log/log.txt`）出现 `Rust 战斗加速已启用（内核 v1）: 头像涂黑固定落位 + 声音闪避互相关` 表示启用成功。
- 应用列表中的独立工具 **Rust 战斗加速** 同时承担下载内核与自检，日志会打印内核版本、补丁状态与调用计数。
- 图形界面开关（v0.1.4）：打开「应用设置 → Rust 战斗加速」，切换「启用自动战斗加速」；也可直接编辑数据目录 `config/auto_battle_accel.yml` 的 `enabled`。关闭后即时卸下 Rust 两处补丁，回到原版实现。
- 无界面时的临时关闭：启动一条龙前设置环境变量 `ZZZ_BATTLE_RS_DISABLE=1`，只让插件不加载 Rust 补丁。
- 卸载：在插件管理里移除插件即可；数据目录 `plugin_data/zzz_battle_rs/` 可手动删除。

## 仓库结构

```text
zzz_battle_rs/
├── README.md                    # 本文件，插件市场详情页展示
├── LICENSE                      # MITNC-1.1 许可证正文
├── Cargo.toml / Cargo.lock      # Rust 内核工程
├── src/                         # Rust 源码（img / tm / color / audio / ffi / bin/bench）
├── .github/workflows/           # 官方可复用校验与发版工作流
└── zzz_battle_rs/               # 插件包（整体打进 Release zip）
    ├── plugin.json              # 插件元数据
    ├── const.py / factory.py / app.py
    ├── setting_interface.py / zzz_battle_rs_app_setting.py  # v0.1.4 总开关设置页（只控制 Rust 补丁）
    ├── __init__.py / accel.py / native.py   # 补丁安装、ctypes 绑定、内核下载与校验
    └── LICENSE
```

仓库根目录的 `src/` 编译产物不进入插件包：官方发布工作流只生成 `zzz_battle_rs.zip`；原生内核 `zzz_battle_rs.dll` 由 **v0.1.1 Release** 附件提供，`native.py` 固定该地址与 sha256，首次使用时下载到数据目录。后续发布不重复附带内核。

## 从源码构建

需要 Rust 稳定版工具链（Windows GNU 或 MSVC 均可）。

```bash
cargo build --release
# 把 target/release/zzz_battle_rs.dll 复制到插件包目录 zzz_battle_rs/ 覆盖预编译版本
```

默认使用 `opt-level = 3`、`lto = true`、`codegen-units = 1`、`panic = "abort"`。仓库内发布用 DLL 采用通用 x86-64 目标编译，不依赖 AVX 等新指令集；本机自用可加 `RUSTFLAGS="-C target-cpu=native"` 自行编译。

导出接口（`src/ffi.rs`）：`zrs_version`、`zrs_blackout_create`、`zrs_blackout_rect`、`zrs_blackout_match`、`zrs_blackout_destroy`、`zrs_audio_create`、`zrs_audio_max_corr`、`zrs_audio_destroy`。`bench` 二进制与 Python/OpenCV/scipy 基线属于开发期基准，不在插件包内。

## 版本记录

- **v0.1.4**（versionCode 5）：回归修复精简版。实机出现琉音长 A 连携切人错误后，撤回 v0.1.3 的全部主程序优化（OCR 线程上限、连携 3 秒窗与候选重排；此前已撤回闪光 YOLO 限线程与音频优先跳视觉）。现在只保留 Rust 两处热路径加速，总开关只控制补丁挂载；主程序识别、线程与决策保持上游原版。配套分叉分支只保留总开关配置类。离线重载与重启加载已验证，仍待实机复测。
- **v0.1.3**（versionCode 4，已被 v0.1.4 取代）：曾新增总开关并配套 OCR 会话 2 线程、连携红条 3 秒窗与候选优先匹配，随后实机出现连携切人错误，相关主程序改动已全部撤回，请勿继续使用该版本的主程序优化。
- **v0.1.2**（versionCode 3）：接入官方校验/发版工作流后的首个自动发布版本，功能与内核同 v0.1.1（插件包仍为纯 Python，首次运行按需下载原生内核并校验 sha256）。
- **v0.1.1**（versionCode 2）：按一条龙插件市场审核要求改为纯 Python 插件包（移除包内 DLL）；原生内核改由独立工具按需从 GitHub Release 下载并做 sha256 校验，放到数据目录 `plugin_data/zzz_battle_rs/`。新增 `network` 风险声明。
- **v0.1.0**（versionCode 1）：首个版本（已因包内携带 DLL 未通过市场扫描）。头像涂黑固定落位匹配 + 声音闪避互相关 Rust 化；独立自检应用；原生库缺失/异常自动回退；模块重载时保持单层补丁。

## 许可

本仓库（含 Rust 源码、Python 插件与文档）采用 **MITNC-1.1（MIT + No Capture License，SPDX：`LicenseRef-MITNC-1.1`）**，正文见 [LICENSE](./LICENSE)。该许可对所有非排除方授予宽松的复制、修改、分发与商用权利，同时排除实施不对称研究限制的通用 AI 模型提供方及其关联方；它是源码可用许可，不属于 OSI 认证的开源许可。

`zzz_battle_rs.dll` 使用到的第三方 Rust crate（`png`、`rustfft`、`realfft`、`serde_json` 等）保留其各自原有许可；插件运行时依赖的「绝区零一条龙」项目及其模板、模型、音频素材仍归原项目与原作者所有，本仓库不包含这些素材。
