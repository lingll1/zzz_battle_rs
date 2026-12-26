# Rust 战斗加速（zzz_battle_rs）

[![License: MITNC-1.1](https://img.shields.io/badge/License-MITNC--1.1-red.svg)](./LICENSE)

[绝区零一条龙 / ZenlessZoneZero-OneDragon](https://github.com/OneDragon-Anything/ZenlessZoneZero-OneDragon) 的第三方自动战斗加速插件。

**当前版本 v0.1.6（versionCode 7）：标准版一条龙上游直接可用，不依赖任何未合并的主程序 PR。** 插件自带总开关配置、Rust 两条热路径加速，以及 v0.1.6 新增的 Python 层「执行器到期预筛」；它只跳过注定立即早退的无用任务提交，不改变识别顺序、阈值、区间随机、线程数或切人逻辑。

- 一条龙主仓库：<https://github.com/OneDragon-Anything/ZenlessZoneZero-OneDragon>
- 插件开发规范：[`docs/develop/guides/application_plugin_guide.md`](https://github.com/OneDragon-Anything/ZenlessZoneZero-OneDragon/blob/main/docs/develop/guides/application_plugin_guide.md)
- 插件模板仓：<https://github.com/OneDragon-Anything/plugin-template>

## v0.1.6：到期预筛与独立开关

### 解决了什么

自动战斗调度按帧驱动，很多检查（闪避、头像/状态、连携、快速支援、切人、距离、战斗结束等）有自己的最小检查间隔。原版每一帧都会把任务提交到线程池，再由工作线程抽签判断这次是否到期；未到期的任务提交后马上返回，白白消耗一次队列交接和线程唤醒。

v0.1.6 在提交前先只读判断「这一帧是否必然未到期」：必然早退的直接返回一个已完成结果，不再提交；可能到期的照原方式提交。

- **覆盖的检查**：`check_dodge_audio`、`check_dodge_flash`、`check_agent_related`、`run_all_checks`（目标状态）、`check_chain_attack`、`check_quick_assist`、`check_switch_backup`、`_check_battle_end`、`_check_distance_with_lock`。
- **保守下界判断**：原规则是 `now - last < random_in_range(interval)` 即早退。预筛只看随机区间下界：差值小于下界时必然早退才跳过；达到下界就交给原线程池、原方法、原随机抽签。因此调度时机与原版等价，不会砍掉原本可能执行的检查。
- **返回语义不变**：被跳过的音频检查返回已完成的 `False`（等同原方法未到期早退），其他检查返回已完成的 `None`；后续 `result()`、`add_done_callback()`、闪光检查读取音频 Future 都照常工作。
- **不调整提交优先级**：音频、视觉、连携的提交顺序保持原样；不改变线程池 worker 数、锁、状态写入、时间窗、候选顺序或决策。
- **自动让位与幂等**：若主程序已带有原生到期预筛方法（如后续合并了原生预筛 PR），插件不重复包装执行器；插件模块重载或重复导入仍最多只有一层包装。属性缺失、类型异常或不认识的任务保守放行。

### 主要改动文件

- 新增 `zzz_battle_rs/prefilter.py`：只包装自动战斗上下文的 `_battle_state_check_executor` 与 `gpu_executor`（若存在）的 `submit`；只识别绑定方法，其他提交原样放行；提供跳过/委托计数。
- 新增 `zzz_battle_rs/settings.py`：把总开关配置类放进插件自身，读写数据目录 `config/auto_battle_accel.yml`，标准版上游无需任何主程序补丁。
- 修改 `accel.py`、`app.py`、`factory.py`、`setting_interface.py`、`__init__.py`、`plugin.json`：总开关同时控制 Rust 两处补丁与到期预筛；关闭时即时还原执行器原 `submit` 并卸下 Rust；Rust 原生实现与内核下载逻辑保持不变。
- README 更新为 v0.1.6 的适用范围、规则、限制与回滚说明。

### 如何判断与调节

一条龙「应用设置 → Rust 战斗加速 → 启用自动战斗加速」总开关默认开启，配置持久化在数据目录 `config/auto_battle_accel.yml`（`enabled: true/false`）。

- 关闭总开关：同时停用 Rust 两处补丁与 Python 预筛，立即恢复原方法。
- 环境变量 `ZZZ_BATTLE_RS_DISABLE=1`：只强制停用 Rust 原生补丁，Python 预筛仍工作（便于单独排查原生库）。
- 启用日志：`Rust 战斗加速: 已启用执行器到期预筛（未到期任务不再提交线程池）` 与 `Rust 战斗加速已启用（内核 v1）: 头像涂黑固定落位 + 声音闪避互相关`。
- 若主程序已有原生预筛：日志为 `主程序已含到期预筛，插件不重复包装执行器`。

### 限制与风险

- **只省无用提交，不省到期计算**：到期后的头像涂黑匹配、音频互相关、闪光 YOLO、OCR 等照常执行；预筛主要减少线程池交接/唤醒和 Python 提交开销，实际收益取决于战斗节奏，仍需实机日志统计。
- **依赖上游当前属性/方法名**：上游若重命名检查或计时属性，预筛会保守地不跳过或只覆盖部分检查，可能没有收益，但不会错误跳过本来该执行的任务；以后新增的检查类型不会自动纳入。
- **已排队的并发帧不去重**：上一帧已提交但 worker 尚未更新 `last_time` 时，下一帧仍可能被提交，这与原版竞争一致；为保证时机不变，不做额外去重。
- **每个被跟踪提交有少量 Python 包装开销**；跳过未到期任务时构造已完成 Future 也有成本，但远小于线程池提交与唤醒。
- **尚未完整实机验证**：v0.1.6 已完成离线逻辑/生命周期验证 29/29，并在标准版上游的本地一条龙上重启加载成功；预筛在真实长时间对局中的稳定性、提交减少量与 CPU 收益仍待观察。若连携/闪避异常，请先关闭总开关并记录日志时间点。

### v0.1.5 与历史激进改动

- v0.1.5 曾在插件里依赖一段自定义主程序（新增 `one_dragon.base.config.auto_battle_accel_config` 并修改连携候选匹配为「本场已识别模板优先缓存」）。**标准版上游没有该模块，v0.1.5 在标准版会加载失败；v0.1.6 已把开关移入插件自身，建议标准版用户升级到 v0.1.6。**
- **v0.1.6 的插件包不包含「连携头像已识别优先缓存」**：这项优化只在旧的自定义主程序分支上存在，标准版上游以及本版本插件都使用原版连携识别顺序。若仍在使用包含该实验的主程序，其识别行为由那份主程序决定，与 v0.1.6 插件包无关。
- 以下激进改动已在历史实机中暴露回归并撤回，v0.1.6 不包含、也不要与旧版混淆：OCR ONNX Runtime 限 2 线程；闪光 YOLO 限 2 线程；闪避「先音频后视觉跳过画面」；连携红条 3 秒识别窗；按队伍已知角色/主皮肤重排连携候选后首命中即返回。它们的缺陷分别是可能拖慢 OCR/阻塞视觉漏闪避、或保留旧状态/改变首命中导致连携识别与切人错误。
- 之前的自定义主程序分叉与 [PR #3237](https://github.com/OneDragon-Anything/ZenlessZoneZero-OneDragon/pull/3237) 已由维护者关闭；另一个原生预筛主程序 PR 尚未合并也不影响本插件的独立使用。

## Rust 内核加速了什么

| 热路径 | 说明 | 原实现（单次中位） | Rust 实现（单次中位，同机对照） |
|---|---|---:|---:|
| 战斗头像涂黑固定落位匹配 | 前台头像 98 个候选模板全量枚举 | 80.3 ms | 4.2 ms（约 19×） |
| 战斗头像涂黑固定落位匹配 | 后台槽位 96 个候选模板全量枚举 | 46.4 ms | 6.4 ms（约 7×） |
| 声音闪避三模板互相关 | 0.5 s 录音窗的 `filtfilt` + FFT 互相关（每 20 ms 一次） | 3.08 ms | 1.34 ms（约 2.3×） |

同一套 Rust 内核也加速「快速支援」头像与角色状态模板用到的涂黑固定落位匹配。

**没有加速的部分**（仍走原实现）：普攻按钮匹配、闪光 YOLO 推理、截屏、按键输入；连携识别保持原版模板与顺序。Rust 补丁只替换两处函数实现，不改变这些步骤的频率、线程数或识别顺序。

> 数据来自开发机对真实 1080p 战斗截图与真实音频模板的微基准，未覆盖所有角色/皮肤与实机全部场景；数值仅供参考，以实机表现为准。

## 工作原理

插件包按一条龙插件市场规定只含 Python 源码与资源，不携带可执行文件。Rust 内核 `zzz_battle_rs.dll` 由本仓库 GitHub Release 单独提供，插件首次运行自检时下载并校验 sha256（详见「获取原生内核」）。

内核就位后，插件把两个方法替换为 Rust 实现（`accel.py`），并安装独立的 Python 到期预筛（`prefilter.py`）：

1. `TemplateMatcher.match_template_blackout`：用 Rust 侧预编译的「涂黑核心块」做单通道池化相关，坐标、阈值、`only_best` 语义与原方法一致；模板不满足涂黑门槛或不是 `raw` 模板时直接调用原方法。
2. `AutoBattleDodgeContext.get_max_corr`：Rust 实现 `filtfilt` + `realfft` FFT 互相关，返回三个模板各自的最大相关系数。
3. 到期预筛：在 Python 调度侧只读判断最小间隔下界，跳过必然未到期的线程池提交；Rust 内核、间隔与随机抽签不变。

原生库由本仓库 `src/` 下的 Rust 源码编译，Python 侧经 `ctypes` 调用；只依赖 Rust 标准库与 `png`、`rustfft`、`realfft`、`serde_json` 等 crate，不引入 OpenCV/Python 运行时。

### 自动回退

以下任一情况发生时 Rust 调用会退回一条龙原实现，不弹出错误、不中断自动战斗：

- 原生库缺失、加载失败或协议版本不一致；
- 模板不满足涂黑门槛（原方法本身也会退回带掩码滑窗）；
- 模板类型不是 `raw`、输入不是 8 位 RGB 图像、或任何运行时异常（每个调用点单独回退）。

Python 预筛的保守回退：属性缺失/形态异常/参数不足或任务不属于已映射检查时，直接调用原 `submit`，不改变行为。

### 已知限制与缺陷

- Rust 只替换头像涂黑固定落位与声音互相关两处，不改变识别模型、阈值或闪避决策顺序；音频模型在噪声下误触发、红光/黄光窗口太短等原版问题仍然存在。
- **降硬件收益有限**：到期任务仍执行原价计算，闪光 YOLO、OCR 等 CPU 开销与上游相同；v0.1.6 只减少未到期检查的提交与线程唤醒，不保证一定比例的 CPU 降幅。
- 启动时开关初始读取失败会按默认开启处理；关闭状态保存在数据目录 `config/auto_battle_accel.yml`。`ZZZ_BATTLE_RS_DISABLE=1` 只强制禁用 Rust 补丁。
- 当前发布为开发机离线验证与本地重启加载结果，未做完整实机对局；旧版本曾因激进时序/候选改动出现误判，v0.1.6 已不包含那些改动，但仍建议实机观察后再长期启用。

## 安装

要求：Windows x64 的一条龙（核心 API ≥ 1，Python ≥ 3.11）。**v0.1.6 可直接安装在标准版上游主程序上，无需自定义分支。**

### 方式一：插件商店（上架后）

在一条龙「插件管理」中搜索 **Rust 战斗加速** 订阅即可。安装后先做一次「获取原生内核」（见下）。

### 方式二：手动安装 Release 包

1. 到 [Releases](https://github.com/lingll1/zzz_battle_rs/releases) 下载最新的 `zzz_battle_rs.zip`（v0.1.6 对应 Release `v0.1.6`）。
2. 在一条龙「插件管理」里导入该 zip；或解压后把整个 `zzz_battle_rs` 文件夹放到一条龙的 `plugins/zzz_battle_rs/`。
3. 完全关闭并重启一条龙。标准版上游日志应出现预筛启用与 Rust 启用两行（前提是原生内核已在数据目录或插件旁）。

若此前装过会加载失败的 v0.1.5，请先移除旧插件目录/包，再安装 v0.1.6 并重启。

### 方式三：本仓库直接参与开发

把仓库克隆到 `plugins/.dev/` 下的仓库布局（`plugins/.dev/<仓库>/<插件ID>/`），一条龙会自动识别 `zzz_battle_rs/` 子目录为开发版插件。本地开发可把自行编译的 `zzz_battle_rs.dll` 放到插件目录旁，启动时直接加载。

## 获取原生内核（首次必做一次）

插件包本身不含 `.dll`。安装并重启一条龙后：

1. 在应用列表里运行独立工具 **Rust 战斗加速**。
2. 它会把 `zzz_battle_rs.dll`（约 2.3 MB）从本仓库 Release `v0.1.1` 下载到一条龙数据目录 `plugin_data/zzz_battle_rs/`，然后做 sha256 校验并立即启用补丁；日志会打印 `原生库已下载并通过 sha256 校验` 与 `Rust 战斗加速已启用（内核 v1）`。
3. 下载失败（离线或网络受限）时，可手动从同一 Release 页面下载 `zzz_battle_rs.dll`，放到 `plugin_data/zzz_battle_rs/` 后再运行一次该工具。

之后每次启动一条龙都会自动检测到数据目录里的内核并启用 Rust 加速，无需重复操作。内核位置优先级：环境变量 `ZZZ_BATTLE_RS_DLL` → `plugin_data/zzz_battle_rs/zzz_battle_rs.dll` → 插件目录旁的 `zzz_battle_rs.dll`。

风险声明：本插件声明 `filesystem`（写入一条龙数据目录保存内核）与 `network`（仅访问本仓库 GitHub Release 下载内核与更新时检查）。

## 使用与确认

- 内核就位后正常使用「自动战斗」「战斗助手」或一条龙日常即可。
- 日志（一条龙目录 `.log/log.txt`）出现 `Rust 战斗加速已启用（内核 v1）: 头像涂黑固定落位 + 声音闪避互相关` 表示 Rust 启用成功；出现 `已启用执行器到期预筛` 表示 Python 预筛也启用。
- 应用列表中的独立工具 **Rust 战斗加速** 同时承担下载内核与自检，日志会打印内核版本、补丁状态、预筛状态与调用计数。
- 图形界面开关（v0.1.6 插件自带）：打开「应用设置 → Rust 战斗加速」，切换「启用自动战斗加速」；也可直接编辑数据目录 `config/auto_battle_accel.yml` 的 `enabled`。关闭后即时卸下 Rust 两处补丁并停用预筛，回到原版实现。
- 无界面时的单独关闭：启动一条龙前设置环境变量 `ZZZ_BATTLE_RS_DISABLE=1`，只让插件不加载 Rust 补丁，Python 预筛继续生效。
- 卸载：在插件管理里移除插件即可；数据目录 `plugin_data/zzz_battle_rs/` 可手动删除。插件不修改主程序源码文件，卸载后标准版恢复全部原实现。

## 仓库结构

```text
zzz_battle_rs/（仓库根）
├── README.md                    # 本文件，插件市场详情页展示
├── LICENSE                      # MITNC-1.1 许可证正文
├── Cargo.toml / Cargo.lock      # Rust 内核工程
├── src/                         # Rust 源码（img / tm / color / audio / ffi / bin/bench）
├── .github/workflows/           # 官方可复用校验与发版工作流
└── zzz_battle_rs/               # 插件包（整体打进 Release zip）
    ├── plugin.json              # 插件元数据（0.1.6 / versionCode 7）
    ├── const.py / factory.py / app.py
    ├── settings.py              # 插件自带总开关配置（YAML）
    ├── setting_interface.py / zzz_battle_rs_app_setting.py  # 设置页入口
    ├── __init__.py / accel.py / native.py   # 补丁安装/卸载、ctypes 绑定、内核下载与校验
    ├── prefilter.py             # v0.1.6 Python 执行器到期预筛
    └── LICENSE
```

仓库根目录的 `src/` 编译产物不进入插件包：官方发布工作流只生成 `zzz_battle_rs.zip`；原生内核 `zzz_battle_rs.dll` 由 **v0.1.1 Release** 附件提供，`native.py` 固定该地址与 sha256，首次使用时下载到数据目录。后续发布不重复附带内核。

## 从源码构建

需要 Rust 稳定版工具链（Windows GNU 或 MSVC 均可）。

```bash
cargo build --release
# 本地开发可把 target/release/zzz_battle_rs.dll 放到插件包目录 zzz_battle_rs/ 旁；发布包仍不携带 DLL
```

默认使用 `opt-level = 3`、`lto = true`、`codegen-units = 1`、`panic = "abort"`。仓库内发布用 DLL 采用通用 x86-64 目标编译，不依赖 AVX 等新指令集；本机自用可加 `RUSTFLAGS="-C target-cpu=native"` 自行编译。

导出接口（`src/ffi.rs`）：`zrs_version`、`zrs_blackout_create`、`zrs_blackout_rect`、`zrs_blackout_match`、`zrs_blackout_destroy`、`zrs_audio_create`、`zrs_audio_max_corr`、`zrs_audio_destroy`。`bench` 二进制与 Python/OpenCV/scipy 基线属于开发期基准，不在插件包内。

## 版本记录

- **v0.1.6**（versionCode 7）：标准版一条龙直接可用的独立插件。将总开关移入插件自带 `settings.py`；新增 Python 层执行器到期预筛，在提交前跳过必然未到期的 9 类调度检查，到期任务仍原线程池原逻辑抽签；不调整提交顺序、阈值、线程数或候选。相对 v0.1.5，不再要求主程序具备 `one_dragon.base.config.auto_battle_accel_config`，也不再以本插件包提供「连携头像优先缓存」（该实验仅在旧自定义主程序分叉）。离线逻辑与生命周期验证 29/29、标准版本地重启加载通过；真实对局收益与稳定性待实测。
- **v0.1.5**（versionCode 6，标准版不可直接加载，已被 v0.1.6 取代）：要求自定义主程序配置类与连携头像优先缓存；仅把本场连携实际命中过的具体模板（最多 6 项、最高分达到 0.8 才采用）优先尝试，否则回退原版全量，每场清空。因标准版上游缺模块会导入失败，建议标准版统一使用 v0.1.6。
- **v0.1.4**（versionCode 5）：回归修复精简版。实机出现琉音长 A 连携切人错误后，撤回 v0.1.3 的全部主程序优化（OCR 线程上限、连携 3 秒窗与候选重排；此前已撤回闪光 YOLO 限线程与音频优先跳视觉）。只保留 Rust 两处热路径加速，总开关只控制补丁挂载；主程序识别、线程与决策保持上游原版。
- **v0.1.3**（versionCode 4，已被取代）：曾新增总开关并配套 OCR 会话 2 线程、连携红条 3 秒窗与候选优先匹配，随后实机出现连携切人错误，相关主程序改动已全部撤回，请勿继续使用该版本的主程序优化。
- **v0.1.2**（versionCode 3）：接入官方校验/发版工作流后的首个自动发布版本，功能与内核同 v0.1.1（插件包纯 Python，首次运行按需下载原生内核并校验 sha256）。
- **v0.1.1**（versionCode 2）：按一条龙插件市场审核要求改为纯 Python 插件包（移除包内 DLL）；原生内核改由独立工具按需从 GitHub Release 下载并做 sha256 校验，放到数据目录 `plugin_data/zzz_battle_rs/`。新增 `network` 风险声明。
- **v0.1.0**（versionCode 1）：首个版本（已因包内携带 DLL 未通过市场扫描）。头像涂黑固定落位匹配 + 声音闪避互相关 Rust 化；独立自检应用；原生库缺失/异常自动回退；模块重载时保持单层补丁。

## 许可

本仓库（含 Rust 源码、Python 插件与文档）采用 **MITNC-1.1（MIT + No Capture License，SPDX：`LicenseRef-MITNC-1.1`）**，正文见 [LICENSE](./LICENSE)。该许可对所有非排除方授予宽松的复制、修改、分发与商用权利，同时排除实施不对称研究限制的通用 AI 模型提供方及其关联方；它是源码可用许可，不属于 OSI 认证的开源许可。

`zzz_battle_rs.dll` 使用到的第三方 Rust crate（`png`、`rustfft`、`realfft`、`serde_json` 等）保留其各自原有许可；插件运行时依赖的「绝区零一条龙」项目及其模板、模型、音频素材仍归原项目与原作者所有，本仓库不包含这些素材。
