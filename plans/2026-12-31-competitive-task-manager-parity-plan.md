# 2026-12-31 任务管理器竞品对标与 0.9.0 补强规划

> 公开调研记录与实施顺序，不是 task 状态台账；任务状态、范围与验收以
> [todo/future.md](../todo/future.md) 与
> [todo/now.md](../todo/now.md) 为唯一权威，版本主题见
> [2026-12-02-product-roadmap-0.7-1.0.md](2026-12-02-product-roadmap-0.7-1.0.md)。
> 本文件记录调研证据、能力差距、架构边界、实施顺序与实施进展/验证证据。

## 1. 目标与结论

- 目标：在保持单向数据流、单一事实源、typed 缺失语义和三平台/双前端语义一致的前提下，
  对开源与闭源主流任务管理器博采众长，形成“人有我优、人无我有”的能力簇。
- 下一簇发布是 **0.9.0（看得远 · 博采众长）**：在既有长期运行/集成主线之外，补齐
  进程深度检查、文件/端口排查、NPU/GPU 遥测、能量/传感器、常驻监看、历史回溯、
  自动化规则/限额、诊断报告、MCP/导出与终端体验。
- 结论分三层：
  1. **P0（先做）**：进程深度检查器、按需采样与诊断报告、文件占用反查、端口/连接归因、
     长时间历史与“过去此刻谁最忙”、常驻监看、逐进程 NPU/GPU 归因、NSH/TUI 对标面与
     共享契约；
  2. **P1（紧跟）**：资源泄漏启发式、进程自动化规则、每应用资源上限、macOS 能量/传感器、
     macOS 文件/socket 补齐、启动项扩展、Windows 系统集成、MCP 只读服务、结构化导出、
     自定义仪表盘、多选/批量/复合查询/核心拓扑选核、服务与启动项危险动作、TUI 工作流；
  3. **P2（探索/后置）**：Windows 可选硬件传感器驱动评估、容器/沙箱资源清单与告警、
     本地只读 Web 仪表盘、1.0 支持矩阵与差异裁决收口。

## 2. 调研方法与证据等级

- 开源友商：直接查阅公开仓库 README、Release notes、官方帮助文档与源码/模块说明；
  源码中体现的能力进入“已确认”列，文档宣称但未核对实现的能力只进入“参考”列。
- 闭源内置工具：Windows、macOS、HarmonyOS PC 没有公开源码，采用官方用户指南、官方
  支持页、官方博客与公开截图说明交叉核对；截图只作为 UI/能力线索，不作为行为契约。
- 所有能力进入 TaskForest 前都必须重新按本仓库的 typed 语义、权限边界、行为测试与
  平台支持矩阵落地；调研结论不等于交付承诺。
- 调研日期：2026-12-31。星标/版本号只作 2026 年末热度参考，不进入任何评分或承诺。

## 3. 开源友商样本（直接看过源码/仓库/官方文档）

| 项目 | 定位与代表能力 | 可借鉴点 | 主要边界 |
|---|---|---|---|
| GNOME System Monitor | 发行版内置：进程树、优先级、内存映射、打开文件、查找占用文件的进程、文件系统、资源图 | 进程内存映射/打开文件与“谁占用此文件”是任务管理器应有能力；Solaris 模式等 CPU 口径要写清 | GPU/逐线程/服务控制弱；部分能力依赖 Linux `/proc` |
| KDE Plasma System Monitor 6.8/6.9 | 可定制页面/传感器卡片/表格/图表、按 cgroup 分组的 Applications、History、进程优先级控制、PID 搜索、页面导入导出与社区页、KAuth 提权 | 自定义仪表盘用数据化预设而非任意脚本；cgroup 应用分组；进程优先级图形化 | 传感器/页面依赖 KDE 生态，非 KDE 桌面集成弱；仍是本地监控 |
| Xfce Task Manager 1.6.x | 轻量进程列表/树、窗口图标、过滤、优先级、结束/停止；系统概览 | 轻量、键盘/低资源可用的基线体验 | 缺 GPU/服务/启动项等深度能力 |
| COSMIC System Monitor（2026 新） | 统一 Dashboard：Applications/Processes/CPU/Memory/GPU/Disk/Network，进程表带 GPU、VRAM、Disk、Priority，详情页给图表与 top 进程，支持多窗口 | 资源详情页必须把图表与最忙进程并排；GPU/VRAM 进入进程列 | 新项目，深度诊断/历史能力尚在演进 |
| Mission Center 1.2.0 | Rust+GTK4；逐线程 CPU、内存/swap/zram/zswap、每分区磁盘、SMART、网络接口、GPU（NVTOP）、风扇、电池、按应用/进程拆解、systemd/OpenRC 服务、pkexec 信号 | 按应用/进程拆解与迷你曲线；battery/zram/每一分区 SMART；服务分组；首启权限引导 | Intel GPU 限制；Flatpak 权限；无深度 forensics |
| Resources（GNOME Incubator） | Rust+GTK4；CPU/内存/GPU/NPU/网络/块设备、应用与进程终止 | NPU 作为一等设备出现在总览；简洁资源详情；polkit 动作边界 | 不是深度/历史诊断工具；本地桌面 |
| btop++ 1.4.x | 终端资源监视：鼠标、预设布局、进程树、任意信号、暂停/跟随、每进程 CPU 迷你图、GPU、电池、磁盘 IO、ZFS/swap | TUI 不是简化版：鼠标、预设、进程详情、信号菜单、低色彩/TTY 模式 | 无服务/启动项/历史保留；进程控制偏终端 |
| htop | 终端进程查看：搜索/过滤、树、renice/kill、亲和性、回溯屏幕、环境屏幕、延迟核算、传感器、动态列 | 亲和性/回溯/环境/延迟等深度信息可在 TUI 呈现；键盘路径优先 | 无历史/服务/启动项/导出体系；Linux 原生能力依托 `/proc` |
| Glances 5.0 | asyncio 调度、REST `/api/5`、Vue WebUI、MCP server、阈值告警、服务端历史 1200 点、client/server、CSV/JSON/InfluxDB/Prometheus 导出 | 只读本机/远程 API、MCP、阈值、历史与导出；默认 loopback/认证与新安全基线；CSV 公式注入防护 | 不做进程控制治理；Python 运行时；历史长度有限 |
| Argus（Windows OSS，2026 高活跃） | 应用/进程树/列表/分布视图；多字段搜索；结束树/多选批量/优先级/核心图；句柄/模块/线程检查；32 位/未签名/无响应/疑似泄漏标记；CPU 温度/功耗/磁盘 SMART/NPU；30 天历史与“当时最忙”；文件占用、端口/连接断开、效率模式、规则；服务启停/启动类型/删除；启动项含非系统计划任务；托盘数字/悬停卡/桌面/任务栏监控；替换任务管理器/全局热键/运行新任务；MCP 只读；15 种语言 | 几乎覆盖“深度任务管理器”全清单；规则/多选/核心图/历史回溯/常驻监控/文件与端口排查是最佳对标组合 | Windows 单平台，部分硬件依赖 PawnIO 签名驱动；AGPL；默认权限与驱动选择需按本仓安全模型取舍 |
| RustWTM（Windows OSS，2026） | Live map；进程列表/树/按应用；线程/句柄/模块/等待链；7 天全机与 30 天 per-app 历史；拖入文件查占用；端口/连接；CPU/内存预算与规则、核心放置、应用电源计划；温度/风扇/风扇曲线；Docker 告警；启动项/服务/已装应用/磁盘；托盘数字/桌面监控；CLI/MCP/Telegram；替换任务管理器 | “回到卡顿那一刻”、每应用上限/规则、文件/端口排障、CLI/MCP、可解释告警 | Windows 单平台；本地提权服务；部分能力依赖驱动；Telegram 等外部发送默认关闭 |
| System Informer 4.0（原 Process Hacker） | 进程树/高亮、句柄/DLL 全系统搜索、内核/WOW64/.NET 栈回溯、服务深度管理、网络、实时磁盘、Process Monitor 事件环、GPU/分节点扩展、内核驱动 | 运维级进程/句柄/DLL/栈/服务深度与事件流；危险动作的强确认 | Windows 单平台；内核驱动与管理员权限模型需单独安全评审 |
| TrafficMonitor | Windows 桌面悬浮窗/任务栏嵌入、网络/CPU/内存/温度/GPU/磁盘、皮肤、插件、历史流量 | 常驻低打扰读数、任务栏/悬浮窗布局与自定义皮肤；默认轻量 | 非完整任务管理器；硬件监控曾有稳定性问题 |

## 4. 闭源内置工具样本（官方指南与官方页面）

| 工具 | 能力要点 | 对 TaskForest 的启示 |
|---|---|---|
| Windows 11 Task Manager | 进程（应用/后台/Windows 进程，CPU/内存/磁盘/网络/GPU/电源）、性能、应用历史记录、启动应用（影响评估 None/Not measured/Low/Medium/High）、用户、详细信息、服务、设置（置顶/实时更新/默认页）；效率模式（EcoQoS）；Create dump file、Analyze wait chain、资源值；启动项开关；NPU、NPU 引擎列、NPU 专用/共享内存列与 GPU neural engine（2025–2026 新增） | 启动影响与效率模式是“可行动”的基准；NPU/AI 负载可见性是 2026 新标配；服务/启动项/运行新任务/等待链要补齐；但内置实现缺历史/深度传感器/文件占用 |
| macOS Activity Monitor（macOS 27 / Tahoe 用户指南） | CPU/GPU/内存/能量/磁盘/网络/缓存（Content Caching 开启时）页；多列可配（公开资料为 31 列）；内存压力/压缩内存；Energy Impact、12 hr Power、App Nap、Preventing Sleep、Graphics Card；Dock 图标实时图；CPU History/GPU History；进程过滤（用户/系统/活跃/GPU/窗口/最近使用/父子树）；检查器打开文件与端口、统计；Sample Process（3 秒）、Spindump、System Diagnostics、Spotlight Diagnostics；更新频率可调 | 能量/节能与“谁在阻止睡眠”是 Windows 缺、TaskForest 应补的差异化维度；诊断报告（采样/spindump/系统诊断）是“诊断工作台”的天然延续；Dock/菜单栏常驻低打扰 |
| HarmonyOS PC 任务管理器 | Ctrl+Shift+Esc/应用中心进入；查看运行应用 CPU、内存、磁盘读取；右键强制关闭应用；显示后台自启动/预加载应用并允许强制关闭；预加载应用重启后仍显示、7 天未使用自动关闭；启动管理在设置>应用和元服务>应用启动管理；应用加速服务/快速启动；后台任务配额与多种终止原因（内存/CPU/IO/句柄/线程/后台任务违规） | 把“后台/自启动/预加载/加速”语义做成可见状态与原因解释；把系统管控原因（内存/CPU/IO/配额）纳入告警解释；**HarmonyOS 不是 TaskForest 目标平台**，不新增平台轴，只吸收概念到三平台对照 |

## 5. TaskForest 现状与差距矩阵

| 领域 | 友商已证明的能力 | TaskForest 当前状态 | 差距/归口 |
|---|---|---|---|
| 进程基础列表/树/搜索/排序/列/亲和性/优先级/挂起/结束树/打开文件 | 全员具备；Argus/RustWTM 有分布视图/多选批量/核心图/复合搜索 | 已有进程树、搜索、列配置、保存视图、亲和性/优先级/挂起恢复/结束树、打开文件 | 缺多选批量、多字段复合查询、核心拓扑选核、环境变量/模块/句柄/线程/VMA/等待链深度检查 |
| 文件占用与锁 | GNOME/Argus/RustWTM 反查；System Informer 句柄搜索；Windows 资源监视器 | 已有 Linux/Windows 打开文件清单（`PLAT-0703`），macOS 待补 | 缺文件/目录反向查询、文件锁/幽灵文件、可解释 partial 与 macOS 数据源 |
| 端口/连接/网络归因 | Activity Monitor/System Informer/Argus/RustWTM/Glances | 已有 Linux/Windows 连接清单与 Linux 特权每进程流量，Windows 每进程流量 `PLAT-0801`；macOS 缺口 | 缺统一端口/连接浏览器、端口反查、受控断开、macOS socket/连接与文件锁 |
| 性能/硬件/加速器 | Win Task Manager NPU 列；Mission Center GPU/电池/分区 SMART；Resources NPU；Argus CPU 温度/功耗 | CPU/内存/磁盘/网络/GPU/电池/传感器/硬件库存与 SMART 已有；NPU 多为设备级 typed 缺口 | 缺逐进程 NPU/GPU 引擎/显存归因、Windows 可选温度/功耗/风扇、macOS 能量/传感器、GPU History |
| 历史与回溯 | Argus 30 天“当时最忙”；RustWTM 7/30 天；Glances 1200 点 | 已有历史环、持久历史与 `DIAG-0801` 快照差异；0.9 `OPS-0904` 规划分层保留 | 缺按应用/进程的长期索引、“过去此刻谁最忙”查询与 gap/身份复用语义 |
| 诊断报告 | Activity Monitor Sample/Spindump/System Diagnostics；Win 任务管理器 dump/等待链；System Informer 栈 | 已有 `DIAG-0801/0802/0809` 与 `DIAG-0803..0809` 蓝图；`DIAG-0802` 为 0.8 当前项 | 缺无响应/等待链诊断、按需采样/spindump/系统诊断/核心转储，需接脱敏与权限门 |
| 自动化规则/限额 | Argus 规则（优先级/亲和/效率）；RustWTM 规则与 CPU/内存预算；Win 效率模式 | 已有单一确认门/精确身份/服务启停/启动项启停；蓝图含效率模式与资源限额但未落地 | 缺规则模型（匹配/干跑/审计/撤销）与跨平台预算执行器（cgroup v2/Job Object/macOS typed） |
| 常驻监看/窗口集成 | TrafficMonitor 悬浮窗/任务栏；Argus 托盘/桌面/任务栏；Activity Monitor Dock 图标/历史浮窗；Win 置顶 | NSH/TUI 主窗口可看，缺常驻低打扰形态 | 缺托盘/菜单栏/任务栏/Dock/悬浮小窗、置顶、全局热键、系统强调色/Mica、任务管理器替换与运行新任务 |
| 导出/集成/AI | Glances REST/MCP/CSV/WebUI；Argus/RustWTM MCP/CLI；RustWTM Telegram | 已有 JSON 快照/诊断包/Chrome Trace；0.9 规划 JSON/CLI/Prometheus/远程只读 | 缺 CSV/JSONL/图表导出、MCP 只读服务、本地只读 Web 仪表盘、跨平台计划任务盘点 |
| 界面/终端体验 | btop/htop 鼠标/预设/详情/信号；KDE 自定义仪表盘；Activity Monitor 诊断；各家常驻 | 已有 NSH 页面、TUI 表/树/诊断与告警编辑；主题/多语言/无障碍已有基础 | 缺 TUI 鼠标/预设/详情侧栏/信号菜单/低色彩、NSH 自定义仪表盘/常驻/深度页、更多主题系统和常驻设置 |
| 服务/启动项/容器 | Argus 服务删除/启动类型/启动项删除/非系统计划任务；RustWTM Docker 告警 | 已有服务启停/启动类型/日志/启动项启停/容器运行时识别；`DIAG-0804/0805` 仍在 0.8 | 缺计划任务/定时器/登录项扩展、失效标记、服务删除/恢复策略/可撤销审计、容器资源清单与告警 |

## 6. 0.9.0 任务簇（详情见 todo/future.md）

> 所有 task 统一登记在 `todo/future.md` 的 `0.9.0 竞品对标补强` 小节；本表只做归口导航，
> 不复制 task 正文。P0/P1/P2 为执行顺序，不是状态。

| 架构层 / 目标端 | 任务 ID | 重点 |
|---|---|---|
| 共享合同（UIFRAME） | `UIFRAME-161` | 共享词汇、FeatureId、列与场景、i18n 解析；先于前端消费 |
| 诊断与进程深度（DIAG） | `DIAG-0901` `DIAG-0902` `DIAG-0903` `DIAG-0904` `DIAG-0905` `DIAG-0906` `DIAG-0907` | 深度检查器；采样/等待链/诊断报告/核心转储；文件反查与锁；端口连接浏览器；泄漏启发式；自动化规则；每应用预算 |
| 平台事实（PLAT） | `PLAT-0901` `PLAT-0903` `PLAT-0904` `PLAT-0905` `PLAT-0906` `PLAT-0902` | 逐进程 NPU/GPU 归因；macOS 能量与传感器；macOS 文件/socket；启动项扩展；Windows 系统集成；Windows 可选传感器 ADR 评估 |
| 工作流与集成（OPS） | `OPS-0909` `OPS-0910` `OPS-0911` `OPS-0912` `OPS-0913` `OPS-0914` `OPS-0915` `OPS-0916` `OPS-0917` | 长期历史/回溯；MCP 只读；CSV/JSONL/图表导出；常驻监看数据；自定义仪表盘；多选/复合查询/核心图；服务启动项危险动作；容器资源；本地只读 Web |
| NSH 桌面（NSH） | `NSH-0901` `NSH-0902` | 竞品对标工作台页；常驻宿主/托盘/菜单栏/任务栏/Dock/悬浮窗/置顶/热键/Mica |
| TUI 终端（TUI） | `TUI-0903` `TUI-0904` | btop/htop 交互对标；文件/端口/历史/规则/报告/导出工作流 |
| 依赖治理（DEP） | `DEP-0902` | MCP/CSV/图像导出/Web/平台驱动力评估与供应链审计 |
| 1.0 收口（REL） | `REL-1010` | 1.0 支持矩阵与三平台差异裁决，不新增能力 |

## 7. 架构不变量与取舍（求同存异）

1. **单一 owner**：typed 事实在 core；投影/命令/同意门在 application；渲染在 shell；
   FeatureId/列/场景/支持矩阵在 ui-contract；平台采集与动作在 platform，前端只绑定。
   新增能力不得在 NSH/TUI 各自造词、造列或读 OS。
2. **四态/五态诚实**：可用值、缺观测（`MissingObservation`）、无权限（`PermissionDenied`）、
   不支持（`Unsupported`）、外部阻塞（`ExternalBlocked`）必须可区分；不把失败折叠成
   空列表或 0；`partial` 结果必须带失败成员与原因。
3. **行动必须可解释、可撤销**：结束树/多选批量/信号/断开连接/服务删除/启动项删除/
   核心转储/运行新任务/替换任务管理器全部走精确进程身份或明确对象身份 + typed 确认 +
   权限门 + 审计/回滚记录；组行不借子行身份下发动作。
4. **默认关闭、最小权限**：驱动/传感器 helper、MCP、Web 仪表盘、规则/限额、常驻监控、
   任务管理器替换默认关闭或首次运行显式同意；不静默安装驱动、不自动提权、不后台外发。
5. **跨平台求同存异**：同一语义在三平台用同一词汇；做不到的能力登记 typed
   `Unsupported`/`PermissionDenied`/`ExternalBlocked` 与 owner，不以近似值冒充：
   - Linux：cgroup v2、/proc、systemd timers/openrc、coredump、D-state/wchan；
   - Windows：Job Objects、EcoQoS/Efficiency mode、wait chain、minidump、Task Scheduler、
     SCM、Task Manager 替换、Mica；温度/功耗需独立 ADR 评估可选签名驱动；
   - macOS：App Nap/Preventing Sleep/Energy Impact、powermetrics/IOKit、Sample/Spindump/
     System Diagnostics、Dock/菜单栏；硬亲和性、cgroup、部分全局热键天然不可用或需
     辅助功能授权，保持 typed 声明。
   - HarmonyOS PC：仅作产品概念参考（应用预加载/后台配额/终止原因可见），**不新增平台
     目标端**；若未来要支持，必须另立 ADR 与平台轴评审。
6. **证据纪律**：实现交付以行为测试、fixture、headless 布局和可复现导出解析证据为准；
   真实硬件/视觉 capture、原生实机、逐线程 trace 切片与外部工具打开回执单列
   [todo/manual.md](../todo/manual.md) 的 `RECV-0901`（`BLOCKED`，`version: external`），
   不能用无头截图或旧 receipt 冒充；该回执批次不阻塞 0.9.0 窗口。
7. **明确不做（本簇不立项）**：自动清理/自动优化器、无证据健康分、远程 shell、恶意软件
   查杀/清除、超频/风扇曲线/电压控制、随意写内核内存/关闭任意句柄、未经评审的自动
   卸载。它们与路线图北极星或安全边界冲突，或需要独立 ADR 与更高权限模型。
8. **不改写已有蓝图边界**：225 项蓝图已有 FeatureId 优先复用；新增功能先查是否已有
   blueprint 语义，确属新交互/集成能力再按 `UIFRAME-161` 登记，不复制第二套词汇。

## 8. 实施顺序

1. `UIFRAME-161` 先定义共享词汇/FeatureId/列/场景/支持矩阵，并让 `DEP-0902` 审计
   新增依赖与平台边界。
2. P0 核心事实：`DIAG-0901..0904`、`PLAT-0901/0903/0904`、`OPS-0909/0912`；
   同步补 `NSH-0901/0902`、`TUI-0903` 的消费面。
3. P1 行动与工作流：`DIAG-0905..0907`、`PLAT-0905/0906`、`OPS-0910/0911/0913/0914/0915`、
   `TUI-0904`；危险动作与驱动/规则必须先过 ADR/威胁模型与回滚测试。
4. P2 后置：`PLAT-0902`（Windows 传感器评估）、`OPS-0916`（容器）、`OPS-0917`（本地 Web）。
5. 1.0 由 `REL-1010` 与 `UIFRAME-160` 共同冻结支持矩阵与差异裁决，不夹带新平台能力。

## 9. 公开来源

- GNOME System Monitor 帮助：<https://help.gnome.org/gnome-system-monitor>
- KDE Plasma System Monitor：<https://github.com/Kde/plasma-systemmonitor>、
  <https://blogs.kde.org/2026/12/12/this-week-in-plasma-tiling-animations-and-a-better-time-zone-chooser-map>、
  <https://linuxiac.com/plasma-6-6-desktop-improves-system-monitor-and-hdr-calibration>
- Xfce Task Manager 文档：<https://docs.xfce.org/apps/xfce4-taskmanager/start>
- COSMIC System Monitor：<https://system76.com/blog/post/cosmic-new-system-monitor>
- Mission Center：<https://gitlab.com/mission-center-devs/mission-center/-/raw/main/README.md>、
  <https://flathub.org/en/apps/io.missioncenter.MissionCenter>
- Resources：<https://github.com/nokyan/resources>
- btop++：<https://github.com/aristocratos/btop>
- htop：<https://github.com/htop-dev/htop>
- Glances 5：<https://glances.readthedocs.io/en/latest/api.html>、
  <https://pypi.org/project/Glances/>、
  <https://github.com/nicolargo/glances/blob/develop/glances-v4-vs-v5.md>
- Argus：<https://github.com/Ray-lea/Argus/blob/main/README.md>、<https://argustask.com/en>
- RustWTM：<https://github.com/RustWTM/RustWTM>
- System Informer：<https://github.com/winsiderss/systeminformer>
- TrafficMonitor：<https://github.com/zhongyang219/TrafficMonitor>
- Windows Task Manager（Microsoft 支持与 NPU 功能说明）：
  <https://support.microsoft.com/en-us/accessibility/windows/use-a-screen-reader-to-navigate-windows-support-tools>、
  <https://support.microsoft.com/en-us/windows/experience/startup-boot/configure-startup-applications-in-windows>、
  <https://techcommunity.microsoft.com/blog/windows-itpro-blog/task-manager-features-for-visibility-into-ai-workloads/4545150>
- macOS Activity Monitor 用户指南：
  <https://support.apple.com/guide/activity-monitor/welcome/mac>、
  <https://support.apple.com/guide/activity-monitor/view-energy-consumption-actmntr43697/mac>、
  <https://support.apple.com/guide/activity-monitor/view-gpu-activity-actm9329b315/mac>
- HarmonyOS PC 官方支持文档（任务管理器快捷键、卡顿排查、后台应用内存、应用终止检测）：
  <https://consumer.huawei.com/cn/support/content/zh-cn16050634>、
  <https://consumer.huawei.com/cn/support/content/zh-cn16058815>、
  <https://consumer.huawei.com/cn/support/content/zh-cn16079820>、
  <https://developer.huawei.com/consumer/en/doc/harmonyos-guides/appkilled-guidelines>

## 10. 实施进展与验证证据（代码交付）

> 任务状态仍以 [todo/future.md](../todo/future.md) 为唯一权威；本节只记录已完成切片与
> 验证证据，不替代台账状态。外部实机/真实 capture 回执统一登记在
> [todo/manual.md](../todo/manual.md) 的 `RECV-0901`（`BLOCKED`，`version: external`）。

### 10.1 已交付代码切片

- **共享合同**：`UIFRAME-161` parity workbench（application + ui-contract，22 能力、6 个
  新 FeatureId、42 条 i18n）；`UIFRAME-159` ops settings（默认关闭、同意门、多主机身份，
  13/13 测试，106 条 `ops.*` i18n）；`ADR-067..072` 与 `adr/README.md`。
- **诊断/深度/行动**：`DIAG-0901..0907`（deep_inspection、on_demand_diagnostics、
  file_occupation、port_browser、leak_heuristic、process_automation、resource_budget）
  及 Linux provider seam。
- **平台事实**：`PLAT-0901` accelerator_attribution；`PLAT-0902` ADR-068 有证据延期；
  `PLAT-0903` energy_facts（18/18）；`PLAT-0904` macos_process_facts/file_socket_facts
  （13/13）；`PLAT-0905` startup_extensions + Linux seam（core 13/13、Linux 9/9）；
  `PLAT-0906` system_entry + Windows fixture seam（18/18）。
- **长期运行与集成**：`OPS-0901..0917` 全部后端/契约切片（prometheus_exporter、
  snapshot_schedule、alert_routing、history_retention、resilience 14/14、remote_host
  13/13、cli_json_contract、long_range_history、mcp_service 9/9、structured_export、
  resident_monitor、custom_dashboard 9/9、batch_operations、dangerous_actions 13/13、
  container_inventory 22/22、local_web_dashboard 8/8）。
- **终端对标**：`TUI-0903` 详情侧栏、可选鼠标、预设布局、信号菜单确认、暂停/跟随、
  低色彩/TTY 与共享键位帮助（9/9 parity 测试，TUI clippy `-D warnings` 通过）。
- **依赖审计**：`DEP-0901`/`DEP-0902` 本轮未新增 crate 或 Cargo.lock 包；新模块无新增
  `unsafe`/`Command`/文件 I/O；`cargo deny --locked --offline check` 全绿；MSRV 1.101.0
  一致；`cargo tree -d` 重复项为既有依赖且无新增。

### 10.2 验证记录（2027-01-01，Linux 共享 target）

- 合验定向 nextest（core/platform-linux/macOS/windows/application/ui-contract/shell 的
  0.9 新切片与平台 seam）：**605 passed, 0 failed**（`-j 2 --build-jobs 2`）。
- 第六/七波合验：**119 passed, 0 failed**；TUI parity：**9 passed, 0 failed**。
- Clippy `--lib -- -D warnings`：`taskforest-core`、`taskmanager-platform-linux`、
  `taskmanager-platform-macos`、`taskmanager-platform-windows`、
  `taskmanager-ui-contract`、`taskmanager-application`、`taskmanager-shell` 通过；
  `taskmanager-nsh-tui`、`taskmanager-nsh-surface`、`taskmanager-nsh` 通过。
- 静态守卫：`rust_line_guard`（2227 scanned, 0 fail）、`module_doc_guard`（0 missing）、
  `module_map_guard`、`test_wired_tests`、`allow_ceiling_guard`、`headless_side_effect_guard`
  （0 violation）、`doc_governance_guard`、`telemetry_manifest_guard`、`todo_ledger_guard`、
  `parity_declaration_consistency`、`blueprint_scope_guard`、`test_i18n_vocabulary_owner`、
  `production_config_wiring_guard`、`inline_path_guard` 全部 PASS；`cargo fmt --all -- --check`
  通过。
- **宿主 NTFS3 说明**：共享 target 的 proc-macro `.so` 多次出现 `EINVAL`/SIGBUS，已仅将
  损坏的 hash 目录重命名隔离并重建（`.corrupt`），未据此得出代码结论；仓库 `.tmp` 位于
  NTFS3 时 symlink 目标在 `:` 处被截断，涉及 `/proc` fixture 的测试在本次验证中使用
  `/tmp/opencode` 上的 POSIX scratch 运行（测试代码仍保持仓库 `repo_temp_dir()` 纪律，
  未修改测试夹具语义）；`capture-isolation` 因宿主 NTFS3 环境保持 `SKIP`。

### 10.3 未交付与外部阻塞

- **前端消费面仍待交付**：`TUI-0901`、`TUI-0902`、`TUI-0904`、`NSH-0901`、`NSH-0902`
  尚无对应的 TUI/NSH 页面或宿主绑定；`feature_coverage` 将 6 个新 FeatureId 明确标为
  `Unsupported`（“0.9.0 competitive-parity surface not yet delivered”），未冒充交付。
- **外部回执**：真实 capture/实机/硬件/双机/客户端/浏览器/容器宿主回执全部登记为
  `RECV-0901` `BLOCKED`；本次只报告代码/契约/fixture/headless 证据，未伪造任何实机回执。
