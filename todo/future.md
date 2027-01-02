# 未来佛：已确认范围、等待窗口的工程项

> 已有具体 task、范围、依赖与验收，暂缓排期；前置与当前窗口成立时迁入
> [now.md](now.md)。远景设想不冒充工程 task。流转协议见 [README.md](README.md)。
>
> **版本纪律（2026-12-28 起）**：每个 task header 必须带
> `[version: 0.9.0|1.0.0|external]`、`[kind: ...]`、`[target: ...]`。
> `kind: bug` 必须在当前窗口 `0.8.0` 关闭；`kind: arch-risk` 必须在三个版本内关闭。
> 一个 ID 只能住一个佛位；计划文档记步骤，台账记状态；未完成的旧窗口工作必须显式改期，不能伪造 `DONE`。
> 当前公开基线是 `v0.7.2`（`6093bf73`），开发窗口是 `0.8.0`（见 [now.md](now.md)），
> 因此本文件只承载 `0.9.0` 及以后窗口的可排期条目。
>
> **ADR-066 硬切换（当前事实）**：本文件只承载 NSH（`taskforest-n`，GPUI 仅作宿主）
> 与 TUI（`taskforest-nt`）的当前产品任务。Iced、Bevy 与独立 GPUI 产品不再是活动交付面；
> 它们的 v0.6.1 源码与完整历史仍由 [ADR-066](../adr/066-two-surface-product-nsh-tui.md)
> 指向的私有归档保留，公开台账历史入口见 [archive.md](archive.md)。下文若在 NSH census 或历史进展中出现 GPUI 名称，仅表示历史参考，
> 不表示独立产品仍在发布矩阵中。

## 0.9.0 长期运行与集成窗口

> 路线图见 [2026-12-02-product-roadmap-0.7-1.0.md](../plans/2026-12-02-product-roadmap-0.7-1.0.md)。
> 目标：从“打开才看的窗口”变成“可以长期运行、被自动化消费的观测服务”。

### OPS-0901 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：Prometheus/OpenMetrics exporter
- 波次：0.9.0 长期运行与集成
- **背景**：当前只有 UI/TUI/CLI 读投影，没有稳定的机器可读指标端点；外部监控系统无法消费 TaskForest 的长期事实。
- **范围**：提供只读、默认关闭、仅本机监听的 Prometheus/OpenMetrics exporter；指标名、标签、单位与缺失语义由 application 唯一拥有；默认不暴露进程参数、路径、用户名、SSID、IP/MAC 等敏感字段；开启需显式配置与权限提示。
- **验收依据**：指标 schema 版本化；缺失观测不出假 0；默认关闭且只绑定 loopback；敏感字段零泄漏；并发抓取不阻塞采集/UI；真实 scrape receipt 与文档。
- **依赖**：`DIAG-0809` 脱敏分类；`OPS-0908` 机器契约。
- **代码交付（2027-01-01）**：application `prometheus_exporter` 指标名/标签/单位/缺失语义与默认关闭 loopback 合同，行为测试通过；真实 scrape 见 RECV-0901。

### OPS-0902 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：定时快照与报告
- 波次：0.9.0 长期运行与集成
- **背景**：快照/报告目前依赖人工触发；长期运行需要可审计的计划任务。
- **范围**：守护进程按计划生成快照/报告；计划、时区、保留数、失败重试与跳过原因 typed；报告复用 `DIAG-0801/0802/0809` 的格式与脱敏；不做隐藏的自动清理。
- **验收依据**：计划触发、错过窗口、失败重试、时区/DST、权限不足、磁盘满均有行为测试；每次运行有 typed 回执；报告可被外部工具解析。
- **依赖**：`DIAG-0801/0802/0809`、`OPS-0904`。
- **代码交付（2027-01-01）**：core `snapshot_schedule` 定时触发/时区 DST/错过窗口/重试与 typed 回执模型，行为测试通过。

### OPS-0903 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：告警路由与静默时段
- 波次：0.9.0 长期运行与集成
- **背景**：告警目前以 UI 横幅/事件为主，缺少分级、静默、去重与升级策略，长期运行会退化成弹窗轰炸。
- **范围**：定义告警等级、路由目标、静默窗口、去重键与升级策略；本地通知/Webhook 等适配器通过 application port 注入；所有动作可审计；默认最小权限、默认关闭外部发送。
- **验收依据**：分级/静默/去重/升级/恢复有行为测试；静默不吞历史事实；外部发送失败有 typed 回执；敏感字段按 `DIAG-0809` 脱敏。
- **依赖**：`OPS-0901` 指标语义、`DIAG-0809`。
- **代码交付（2027-01-01）**：core `alert_routing` 分级/静默/去重/升级/恢复与默认关闭外部投递审计，行为测试通过。

### OPS-0904 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：历史保留与压缩
- 波次：0.9.0 长期运行与集成
- **背景**：当前历史环与持久化窗口面向短时观察；长期运行需要分层保留、压缩、查询与损坏恢复。
- **范围**：定义热/温/冷分层、采样降频、压缩格式、保留上限与查询语义；损坏段隔离并保留可读部分；删除/压缩动作可审计；不把缺失段补成 0。
- **验收依据**：长历史写入/查询/压缩/恢复/损坏夹具；磁盘上限与保留策略可验证；查询结果保留 gap；升级/降级不丢已承诺窗口。
- **依赖**：`OPS-0902`、`CORE-27` 浸泡测试。
- **代码交付（2027-01-01）**：core `history_retention` 热/温/冷保留、gap 保留压缩与损坏段隔离，行为测试通过。

### OPS-0905 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：崩溃、重启与升级韧性
- 波次：0.9.0 长期运行与集成
- **背景**：守护进程/前端异常退出、升级与配置迁移后的恢复路径尚未形成统一合同。
- **范围**：定义崩溃恢复、单实例、锁文件、配置迁移、版本降级拒绝与升级回滚；前端重连时保留 typed stale/gap；所有恢复动作有回执；不静默重置历史。
- **验收依据**：kill -9、重启、升级、配置损坏、旧版本回退夹具；恢复后身份/历史/告警不重复不丢失；日志与 UI 都能看到恢复结果。
- **依赖**：`OPS-0904`。
- **代码交付（2027-01-01）**：core `resilience` 单实例锁/崩溃恢复分类/配置 stepwise 迁移与降级拒绝/回滚/重连 stale 与 gap，14/14 行为测试通过。

### OPS-0906 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：只读远程主机
- 波次：0.9.0 长期运行与集成
- **背景**：用户需要观察多台主机，但不能把 TaskForest 变成远程 shell 或隐式提权通道。
- **范围**：通过 SSH 读取远端快照/历史；只读命令白名单、主机密钥校验、超时与并发上限；远端身份与本地身份分离；不做远程 shell、文件写入、进程控制或端口转发。
- **验收依据**：独立 ADR + 威胁模型；主机密钥变化、认证失败、超时、版本不匹配、只读越权均有 typed 失败；网络抓包/审计证明无写操作；真实双机 receipt。
- **依赖**：`OPS-0907`、`OPS-0908`、安全审计 `REL-1006` 的前置评审。
- **代码交付（2027-01-01）**：core `remote_host` ADR-072 只读白名单/主机密钥 fail-closed/超时并发/版本协商，13/13 行为测试通过；真实双机 receipt 见 RECV-0901。

### OPS-0907 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：多主机清单
- 波次：0.9.0 长期运行与集成
- **背景**：多主机观察需要清单、状态与最近快照，但不能把不同机器的同名进程/设备身份合并。
- **范围**：定义主机身份、连接状态、最近快照时间、版本与能力清单；本机与远端分列；离线/陈旧/版本不兼容可见；不合并不同机器的 PID、设备序列号或历史。
- **验收依据**：多主机 fixture + 真实双机 receipt；离线/陈旧/版本不匹配可见；主机身份稳定；清单不泄露凭据；与 `OPS-0906` 信任边界一致。
- **依赖**：`OPS-0906`。
- **代码交付（2027-01-01）**：core `remote_host` 多主机清单/本机与远端身份分离/离线陈旧版本不兼容可见/凭据不泄漏，行为测试通过；真实双机 receipt 见 RECV-0901。

### OPS-0908 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：CLI 自动化 JSON 契约
- 波次：0.9.0 长期运行与集成
- **背景**：脚本消费目前依赖人类可读输出，缺少稳定 schema、退出码与版本协商。
- **范围**：定义机器可读输出、退出码、schema 版本、能力发现与错误对象；所有命令默认人类输出，显式 `--json` 才输出机器格式；未知字段向前兼容；敏感字段按 `DIAG-0809` 脱敏。
- **验收依据**：schema golden + 兼容性测试；成功/部分/失败/权限/不支持退出码稳定；旧客户端可解析新增字段；文档与 `--help` 一致。
- **依赖**：`OPS-0901/0902/0906/0907` 的 typed 结果。
- **代码交付（2027-01-01）**：application `cli_json_contract` 机器输出 schema/退出码/能力发现/错误对象/脱敏，行为测试通过。

### UIFRAME-159 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：0.9 运维设置、同意门与多主机身份 UI 合同
- 波次：0.9.0 NSH/TUI运维面
- **背景**：exporter、计划任务、告警路由、远程主机与多主机清单都需要“默认关闭、显式开启、可审计”的同意门；NSH/TUI不能各自发明开关和警告文案。
- **范围**：定义运维设置词汇、风险等级、同意门、状态/失败投影与多主机身份展示规则；在 `taskmanager-ui-contract` 登记 FeatureId 与场景；明确远程只读、无 shell、无隐式提权。
- **验收依据**：NSH/TUI共享同一设置/同意/状态投影；默认关闭；敏感字段脱敏；每个开关有审计回执；场景与 capture 行登记。
- **依赖**：`OPS-0901..0908`。
- **代码交付（2027-01-01）**：`taskmanager-ui-contract` `ops_settings` 运维设置词汇/风险等级/同意门/状态投影/多主机身份与本地远端分离，13/13 行为测试通过；`ops.*` 中英文 i18n 已补齐；NSH/TUI 绑定见 TUI-0901/0902 与 NSH-0901。

### TUI-0901 `OPEN` [line: tui] [version: 0.9.0] [kind: feature] [target: tui]：TUI 本机运维面（exporter、计划、路由、保留、恢复）
- 波次：0.9.0 NSH/TUI运维面
- **范围**：以终端表单/状态表承载本机运维设置与状态；同意门保留键盘确认与风险文案；失败/跳过在 footer 保留 typed 原因。
- **验收依据**：`OPS-0901..0905` 在 80x24/160x48 可见；默认关闭；TestBackend 行为测试 + 真实终端 capture。
- **依赖**：`OPS-0901..0905`、`UIFRAME-159`。
- **当前状态（2027-01-01）**：共享合同与后端事实已交付；本 TUI/NSH 消费面仍待交付（见 `plans/2026-12-31-competitive-task-manager-parity-plan.md` §10）。

### TUI-0902 `OPEN` [line: tui] [version: 0.9.0] [kind: feature] [target: tui]：TUI 只读远程与多主机清单
- 波次：0.9.0 NSH/TUI运维面
- **范围**：以主机列表 + 只读快照/历史详情承载远程观察；明确只读标识，不提供远程控制；主机密钥/认证/超时错误可见。
- **验收依据**：`OPS-0906/0907` 可见；无远程 shell/写操作；真实双机 terminal capture。
- **依赖**：`OPS-0906/0907`、`UIFRAME-159`。
- **当前状态（2027-01-01）**：共享合同与后端事实已交付；本 TUI/NSH 消费面仍待交付（见 `plans/2026-12-31-competitive-task-manager-parity-plan.md` §10）。

### DEP-0901 `OPEN` [line: mainline] [version: 0.9.0] [kind: infra] [target: infra]：0.9 远程、导出与历史依赖锁步升级
- 波次：0.9.0 依赖治理
- **范围**：审计 SSH/网络、指标导出、压缩/历史存储与 Webhook 依赖；优先使用成熟、许可证清晰、无高危 advisory 的库；对 TLS/加密/压缩链做版本锁定与供应链记录；不引入远程 shell 库的写能力。
- **验收依据**：`cargo deny`/advisories、许可证、重复版本、MSRV 全绿；远程只读测试证明无写 API 暴露；依赖升级有回滚点。
- **依赖**：`OPS-0906` ADR。
- **代码交付（2027-01-01）**：本轮 0.9 切片未新增任何 crate 或 Cargo.lock 包；远程只读/导出/历史/压缩均复用既有依赖；`cargo deny --locked --offline check` 的 advisories/bans/licenses/sources 全绿；真实双机/外部投递回执见 RECV-0901。

## 0.9.0 竞品对标补强（博采众长）

> 调研依据见
> [2026-12-31 任务管理器竞品对标与 0.9.0 补强规划](../plans/2026-12-31-competitive-task-manager-parity-plan.md)。
> 本节把开源友商（Linux 发行版内置与高星社区项目）和闭源内置工具
> （Windows Task Manager、macOS Activity Monitor、HarmonyOS PC 任务管理器）的可借鉴能力
> 映射到本仓架构与 typed 边界。所有新能力默认关闭/最小权限；HarmonyOS 只作概念参考，
> 不新增平台目标端。P0/P1/P2 为执行顺序，不是状态。

### UIFRAME-161 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：竞品对标共享词汇、FeatureId 与场景合同
- 波次：0.9.0 竞品对标 P0
- **背景**：友商在进程深度检查、常驻监看、历史回溯、规则/限额、文件/端口排查等方面各有局部最优。若 NSH/TUI 各自实现，会复制词表、列定义和缺失语义，违反单一 owner 与语义平价律。
- **范围**：在 core/application 定义统一诊断/检查/规则/历史/常驻投影与状态词汇；在 `taskmanager-ui-contract` 为新增能力登记 FeatureId（优先复用 225 项蓝图已有语义）、列定义、场景 Token、严重度/证据类型与三平台支持矩阵；i18n 仅由 `taskmanager-application::i18n` 解析；同步 `docs/STATE_OWNERSHIP.md` 与相关 README；不新增前端本地词表或第二套列/主题/图标 owner。
- **验收依据**：每个新增能力有唯一 FeatureId 与共享 projection；NSH/TUI 仅绑定不造词；缺失/权限不足/不支持/外部阻塞不折叠为空图、空表或 0；i18n owner、feature coverage、platform gate、public repo 守卫全绿。
- **依赖**：竞品调研计划；`DIAG-0901..0907`、`PLAT-0901..0906`、`OPS-0909..0917` 的消费均以本条合同为先。
- **代码交付（2027-01-01）**：已落地共享合同：application/ui-contract 的 parity workbench 词汇、22 能力注册、6 个新 FeatureId 与 42 条 i18n；parity_workbench 行为测试及 `parity_declaration_consistency`/`blueprint_scope`/`test_i18n_vocabulary_owner` 守卫通过；真实 capture 见 RECV-0901。

### DIAG-0901 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：进程深度检查器（线程、句柄/FD、模块、环境、VMA、等待链）
- 波次：0.9.0 竞品对标 P0
- **背景**：Argus、System Informer、RustWTM、Process Explorer 把线程、句柄、模块、环境、内存映射和等待链作为进程详情核心；GNOME System Monitor 提供内存映射与打开文件；macOS Activity Monitor 检查器提供统计、打开文件与端口。TaskForest 进程详情只有基础事实，看到占用后无法继续追因。
- **范围**：定义并接线深度检查投影：线程列表（状态/优先级/CPU/可得的栈摘要）、句柄/FD 列表（类型/路径/受限可读）、已加载模块/DLL（路径/大小/签名状态若可得）、环境变量（默认脱敏/按策略展开）、虚拟内存映射（区域/权限/大小/路径）、等待链（Linux wchan/D-state、Windows wait chain、macOS 采样或等待原因）。按需读取、有界分页/上限/超时、低频刷新不阻塞 UI；拿不到按 `PermissionDenied`/`MissingObservation`/`Unsupported` 呈现，不返回空冒充“没有”。
- **验收依据**：Linux/Windows provider 解析与 fixture 测试；macOS 缺口 typed；失败/权限/上限/空数据行为测试；敏感字段默认脱敏；NSH/TUI headless 可显示；无本地词表；文档登记数据源与边界。
- **依赖**：`UIFRAME-161`；`PLAT-0904`（macOS FD/socket 补充）；现有进程模型与权限中心。
- **代码交付（2027-01-01）**：core `deep_inspection` 与 Linux provider seam（线程/句柄/模块/环境/VMA/等待链只读有界投影，缺失/权限/不支持 typed），行为测试通过；真实逐线程 trace 见 RECV-0901。

### DIAG-0902 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：无响应诊断、按需采样与诊断报告（Sample/Spindump/System Diagnostics/核心转储）
- 波次：0.9.0 竞品对标 P0
- **背景**：Activity Monitor 提供 Sample Process（约 3 秒）、Spindump、System Diagnostics、Spotlight Diagnostics；Windows Task Manager 提供 Create dump file 与 Analyze wait chain；System Informer 提供内核/WOW64/.NET 栈回溯；Argus/RustWTM 提供等待链与转储。TaskForest 只有诊断包脱敏导出，缺按需采样/转储/无响应诊断。
- **范围**：新增采样/转储命令端口与有界 worker：进程采样（有界时间窗、线程栈/调用栈如平台可得）、Spindump 等效、系统诊断摘要、核心转储/minidump（仅显式确认 + 权限门，写入用户选定路径或受控临时目录并清理）；统一复用 `DIAG-0809` 字段级脱敏与诊断包 schema；报告可外部解析；失败/权限/工具缺失 typed；不阻塞 UI、不自动上传。
- **验收依据**：平台适配 fixture/失败路径；大小/时限上限与取消；敏感字段脱敏；精确进程身份与确认门；导出文档与行为测试；缺失平台 typed `Unsupported`/`PermissionDenied`。
- **依赖**：`DIAG-0809`、`UIFRAME-161`；`PLAT-0904`（macOS 采样补充）。
- **代码交付（2027-01-01）**：core `on_demand_diagnostics` 采样/转储确认计划与脱敏报告边界及 Linux seam，行为测试通过；真实原生采样/转储见 RECV-0901。

### DIAG-0903 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：文件占用反向查询与文件锁/幽灵文件审计
- 波次：0.9.0 竞品对标 P0
- **背景**：GNOME System Monitor、Argus、RustWTM 支持拖入文件/目录或按路径查占用进程；System Informer 支持按路径反查句柄；Windows Task Manager 本身需借助资源监视器。TaskForest 有 Linux/Windows 打开文件清单，但缺反查、锁状态与“删除但仍被占用”识别。
- **范围**：按路径/目录反查占用进程与句柄/FD；Linux `/proc/*/fd` + mount namespace 双视角，Windows `SystemHandleInformation` 路径匹配，macOS 由 `PLAT-0904` 提供；识别已删除但仍被持有的 ghost 文件；有界扫描、并发上限、取消、部分结果明确 `partial` 与失败进程原因；首版只读，关闭句柄列为安全评审后的独立动作，不混入本轮。
- **验收依据**：反向查询 fixture、ghost 文件、权限不足、部分失败、长路径/大量句柄上限测试；结果区分“确认无占用”与“未扫到/无权限”；NSH/TUI 可见；文档写明平台边界。
- **依赖**：`UIFRAME-161`、`DIAG-0901`、`PLAT-0904`。
- **代码交付（2027-01-01）**：core `file_occupation` 反向查询/幽灵文件/锁与 Linux `/proc` 有界扫描 seam（partial/权限/取消/上限 typed）；已打通 provider SPI → runtime lane → application facet/client/event batch → shell store/fold/presentation → NSH workbench 启动的文件占用工作流面板（路径/范围/幽灵开关、显式 Scan/Ghost audit、typed 状态/匹配/失败/扫描摘要）；Linux provider/runtime/application/shell/NSH bridge 与 mounted layout 行为测试通过；Windows/macOS 生产 provider 与 TUI 消费面仍待后续切片。

### DIAG-0904 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：端口/连接浏览器与 socket 归因（含受控断开）
- 波次：0.9.0 竞品对标 P0
- **背景**：Activity Monitor 检查器列出打开端口；System Informer 有 Network 页；Argus/RustWTM 支持按端口反查连接与所属进程并断开 IPv4 TCP；Glances 暴露 connections/ports。TaskForest 有 Linux/Windows 连接清单但 macOS 缺口，缺统一端口搜索和受控断开。
- **范围**：统一 socket 清单（TCP/UDP/Unix、平台可得的命名管道等）与所属进程/服务/容器归因；按端口/地址/状态/进程搜索；监听冲突；连接状态与收发队列（可得则显示）；受控断开 TCP 连接（精确进程身份 + 连接四元组 + 确认门 + 审计，失败 typed）；macOS 走 `PLAT-0904`；每进程流量沿用 `PLAT-0801`，不伪造。
- **验收依据**：三平台 fixture/权限/缺失；断开确认与身份复核；仅执行允许平台；不启动 shell/解释器；结果含 typed partial；NSH/TUI 测试。
- **依赖**：`UIFRAME-161`、`PLAT-0801`、`PLAT-0904`。
- **代码交付（2027-01-01）**：`port_browser` 统一 socket 清单/查询/监听冲突与受控断开确认计划（精确身份+确认门+审计），fixture/查询/断开行为测试通过；已补齐 `SocketInventoryScanBounds`、provider SPI → runtime 可选 lane → application `SocketInventoryRequest/Event` + event batch/client → Linux `/proc` 有界 socket-inventory 扫描器（host 表 + 进程 fd 归属 + 每进程 netns 回退，超时/上限/不可读均降级 typed partial）→ shell store/fold/presentation → NSH workbench 启动的端口/连接浏览器面板（端口/进程/地址/状态过滤、连接/监听模式、收发队列/服务/容器归因展示、typed 状态/行/失败/无匹配）；Linux `/proc` 表解析修正为真实 `tx_queue:rx_queue` 列，unix 表不可读也降级 typed partial；Linux provider/runtime/application/shell/NSH bridge 与 mounted layout 行为测试通过；Windows 侧新增 `WinSocketInventoryProvider`（复用有界 IP Helper TCP/UDP owner 表 + 进程创建时间 token，缺失元数据保持 PidOnly/typed partial，纯映射行为测试通过，能力面登记 `network.socket-inventory` Present），Windows 目标交叉编译与定向测试通过，真实 Windows IP Helper 采集为 typed 未验证（待 RECV-0901，不阻塞共享层与 Linux 交付）。NSH 终端消费面已落地：`F8` 打开共享对标工作台，选择能力后可进入文件占用与端口/连接浏览器，cell 面板与 typed 状态走同一 session/snapshot，行为测试通过；受控 TCP 断开 Linux 切片已落地（2027-01-02）：core 校验权威（精确进程身份 + TCP 四元组 + 观测状态 + 确认门 + 审计）→ 新共享安全 Rust 权威 `taskmanager-socket-control`（procfs 身份/inode 解析、kernel `sock_diag` 精确查找、cookie 固定 `SOCK_DESTROY`）→ provider SPI `SocketControlProvider` → runtime 控制 lane → application `SocketControlRequest/Event` → shell 确认门/回执 → NSH 端口浏览器行选择/断开按钮/确认浮层（桌面与 TUI 共用同一 surface），Linux provider 在动作前重新做有界 socket 清单复核，直接尝试失败为 `PermissionDenied` 时经 per-feature polkit `taskmanager-socket-control-helper` + `io.github.YellowWhiteBlackCat.TaskForest.socket-control.policy` 提权重试并映射 typed 结果；已接入 `manage-polkit-install.sh socket-control`、system install manifest、Arch/deb/rpm 打包与 release smoke。Windows/macOS 不注册 provider，保持 typed absent（能力面无 `Present`）；macOS 生产 provider 仍依赖 PLAT-0904。

### DIAG-0905 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：资源泄漏启发式（内存/句柄/FD/线程持续增长）
- 波次：0.9.0 竞品对标 P1
- **背景**：Argus 在进程名旁标出疑似资源泄漏；RustWTM 报告内存、句柄或线程持续增长的应用；System Informer 展示句柄/线程统计。TaskForest 有趋势环与 SMART 趋势，但缺少通用资源泄漏启发式。
- **范围**：基于稳定进程身份的时间窗口检测内存（RSS/USS/工作集）、句柄/FD、线程数持续增长并输出“疑似”证据（窗口、斜率、起点、样本数、GC/缓存免责声明）；阈值与最小窗口可配置；只用观测值，不把缺失当 0；只提示、不自动结束进程。
- **验收依据**：持续增长/正常波动/GC 回落/身份复用/缺失样本 fixture；证据可解释且可关闭；重启或 PID 复用不误判；行为测试。
- **依赖**：`DIAG-0901`、`OPS-0909`、`UIFRAME-161`。
- **代码交付（2027-01-01）**：core `leak_heuristic` 持续增长启发式（稳定身份、窗口/斜率/样本/免责声明、缺失不当 0），行为测试通过。

### DIAG-0906 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：进程自动化规则（按程序匹配优先级、亲和性、效率模式与资源上限）
- 波次：0.9.0 竞品对标 P1
- **背景**：Argus 的进程规则可在每次启动时自动套用优先级、CPU 核心与效率模式；RustWTM 提供规则与预算策略；Windows Task Manager 只能手动操作。TaskForest 有单一确认门和精确身份，但没有按程序自动规则。
- **范围**：规则模型按可执行路径/应用身份（不按模糊名称猜测）匹配，可选用户/会话等条件；动作覆盖优先级、CPU 亲和性、效率模式/电源偏好、平台支持的 I/O 优先级与资源上限（`DIAG-0907`）；规则默认关闭，启用需显式同意；支持干跑、冲突优先级、启动时执行、审计回执与撤销；失败 typed 且不重试风暴；不静默提权。
- **验收依据**：匹配/冲突/干跑/撤销/失败/权限/重启恢复 fixture；只在明确授权后执行；不匹配进程零动作；审计可查；三平台支持矩阵登记 typed `Unsupported`。
- **依赖**：`OPS-0905`、`UIFRAME-161`、`DIAG-0907`。
- **代码交付（2027-01-01）**：core `process_automation` 规则匹配/干跑/冲突优先级/审计/撤销与平台支持矩阵，行为测试通过。

### DIAG-0907 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：每应用资源上限（CPU/内存/IO 预算与执行状态）
- 波次：0.9.0 竞品对标 P1
- **背景**：RustWTM 提供每应用 CPU/内存预算与规则；Windows Efficiency mode 类似节流；Linux cgroup v2 与 Windows Job Objects 可执行硬/软限额。TaskForest 有 cgroup 识别与资源限额蓝图项，但缺可观测的预算执行器。
- **范围**：类型化预算（CPU 配额/权重、内存上限、可选 I/O 权重）及执行器：Linux cgroup v2（user delegation/权限失败 typed）、Windows Job Object（精确进程树/身份）、macOS typed `Unsupported` 或 advisory（需 ADR）；默认关闭；显示实际执行状态、命中上限、失败原因与退出自动释放；不自动清理、不自动杀进程。
- **验收依据**：执行/超限/权限/退出释放/进程树/创建失败 fixture；不允许空成功；回滚与审计；文档与平台边界。
- **依赖**：`OPS-0905`、`UIFRAME-161`、`DEP-0902`。
- **代码交付（2027-01-01）**：core `resource_budget` 预算模型 + Linux cgroup-v2 规划/授权 seam（权限/不支持/退出释放 typed），行为测试通过；实机 cgroup/Job Object 见 RECV-0901。

### PLAT-0901 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: platform]：逐进程 NPU/GPU 引擎与显存归因（NPU Engine / 专用与共享内存）
- 波次：0.9.0 竞品对标 P0
- **背景**：Windows 11 Task Manager 2026 新增 NPU、NPU Engine、NPU 专用/共享内存列与 GPU neural engine；Argus 支持 NPU 利用率与托盘显示；Resources 支持 NPU 设备页。TaskForest `NpuTelemetry` 目前多为设备库存级，逐进程归因缺失，`docs/TELEMETRY_MANIFEST.md` 已登记 `accelerator.npu` typed 缺口。
- **范围**：Windows 通过 PDH GPU Engine/NPU 计数器与安全边界查询建立逐进程 NPU/GPU 引擎及专用/共享内存归因；Linux 从 DRM accel/driver 可得部分（缺则 `Unsupported`）；macOS ANE 走可选 helper/powermetrics（缺则 `Unsupported`/`PermissionDenied`）；提供 Processes/Details 可选列与 typed availability；不猜测引擎类别、不从驱动名推断。
- **验收依据**：平台 API 边界与 fixture 测试；无 NPU/权限不足不伪造 0；列注册与共享投影测试；性能预算；`docs/TELEMETRY_MANIFEST.md` 同步。
- **依赖**：`UIFRAME-161`、现有 GPU provider、`CORE-63` 清单同步。
- **代码交付（2027-01-01）**：core `accelerator_attribution` 逐进程 GPU/NPU 引擎与显存归因模型及 typed 缺失语义，行为测试通过；真实 NPU/GPU 实机见 RECV-0901。

### PLAT-0902 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: platform-windows]：Windows 可选硬件传感器后端（CPU 温度/功耗/风扇）ADR 评估
- 波次：0.9.0 竞品对标 P2
- **背景**：Argus、RustWTM、TrafficMonitor 通过 PawnIO 等签名驱动/helper 读取 Windows CPU 温度/功耗/风扇，Windows Task Manager 不显示温度；TaskForest 当前 Windows 温度/功耗为 typed `Unsupported`。需要在不破坏安全边界的前提下评估是否可提供可选能力。
- **范围**：先写 ADR 与威胁模型，评估 PawnIO/签名 helper 的可行性、许可、安装/卸载、攻击面与回滚；若采用，必须可选安装、默认关闭、显式同意、可卸载，缺驱动/权限失败 typed `Unsupported`/`PermissionDenied`；只读传感器，不写 MSR、不超频、不自动提权、不静默安装驱动；禁止 PowerShell/WMI 后台服务；解析器有界。
- **验收依据**：ADR 结论（可实施或有证据的拒绝）；安全评审；fixture/解析测试；缺失驱动/权限拒绝/卸载回滚测试；实机回执单列 `manual.md`。
- **依赖**：独立 ADR/威胁模型（纳入 `REL-1006` 复审）、`UIFRAME-161`、`DEP-0902`。
- **代码交付（2027-01-01）**：ADR-068 已给出有证据的延期结论（无已批准签名 helper/驱动、许可证与实机回执，Windows 温度/功耗/风扇保持 typed Unsupported）并登记复审硬条件；实机回执见 RECV-0901。

### PLAT-0903 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: platform-macos]：macOS 能量与传感器事实（Energy Impact、12hr Power、App Nap、Preventing Sleep、GPU History、Cache）
- 波次：0.9.0 竞品对标 P0
- **背景**：Activity Monitor 的 Energy 页包含 Energy Impact、12 hr Power、App Nap、Preventing Sleep、Graphics Card；提供 GPU History 浮动窗、Dock 图标实时图和 Content Caching 开启时的 Cache 页。TaskForest macOS 能量/传感器大多 typed `Unsupported`，`PLAT-0707` 正在解锁控制面。
- **范围**：采集每进程能量影响/唤醒、App Nap 与 Preventing Sleep 状态、12 小时功率聚合（需历史采样）、GPU History、系统缓存活动（仅 Content Caching 开启时）；powermetrics/IOKit 仅经已有提权 helper 或安全只读缝；权限缺失 typed；不伪造能量值。
- **验收依据**：fixture/解析器/权限失败测试；与 `OPS-0909` 历史对齐；NSH/TUI 投影；文档；实机回执单列 `manual.md`。
- **依赖**：`PLAT-0707`、`OPS-0909`、`UIFRAME-161`。
- **代码交付（2027-01-01）**：core `energy_facts` 模型 + macOS fixture/probe seam（Energy Impact、wakeups、12hr Power、App Nap、Preventing Sleep、GPU History、Cache；gap-aware、精确身份、权限/工具缺失/外部阻塞 typed），18/18 定向测试通过；实机采集见 RECV-0901。

### PLAT-0904 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: platform-macos]：macOS 进程打开文件/socket/文件锁与网络连接补齐
- 波次：0.9.0 竞品对标 P0
- **背景**：Activity Monitor 检查器列出打开文件与端口；Argus/RustWTM 支持文件占用与端口反查。TaskForest `PLAT-0704` 仅覆盖 FD 清单，macOS 网络连接仍 typed `Unsupported`，无法支撑 `DIAG-0903/0904`。
- **范围**：在 safe 边界（`proc_pidinfo`/有界只读）补齐 macOS 打开文件路径、socket 端点与连接归属、文件锁（能取则取，缺则 typed）；与精确进程 token 绑定；为文件占用反查与端口浏览器提供数据；受限/系统进程 typed partial。
- **验收依据**：解析 fixture、权限/系统进程拒绝、token 失效 fail closed；无虚假空表；文档/测试。
- **依赖**：`PLAT-0704`、`PLAT-0705`、`UIFRAME-161`。
- **代码交付（2027-01-01）**：core `macos_process_facts` + macOS lsof/proc_pidinfo fixture seam（打开文件/socket/连接/锁、PID+start token fail-closed、partial/受限 typed），13/13 定向测试通过；实机采集见 RECV-0901。

### PLAT-0905 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: platform]：启动项扩展（计划任务、systemd timers/cron、launchd 登录项与失效项）
- 波次：0.9.0 竞品对标 P1
- **背景**：Argus 启动页包含非系统计划任务；RustWTM 管理启动项/服务/已装应用；Windows Task Manager 只覆盖注册表与启动文件夹；Linux systemd timers/cron 与 macOS launchd/BTM 分散在系统各处。TaskForest 已有自启动清单，但缺计划任务/定时器/失效项覆盖。
- **范围**：跨平台启动扩展清单：Windows Task Scheduler 非系统任务、Linux systemd timers/cron/XDG autostart、macOS LaunchAgents/LaunchDaemons/登录项（可读范围）；标记指向不存在路径的失效项；启用/禁用可逆（按需提权），删除仅走显式危险确认与回滚；只读优先；缺失源 typed `Unsupported`。
- **验收依据**：平台 fixture/权限/失效/启停测试；不启动 shell 解释器；与 `DIAG-0805` 启动关键链区分；NSH/TUI 投影。
- **依赖**：`UIFRAME-161`、`DIAG-0805`、现有启动项 provider。
- **代码交付（2027-01-01）**：core `startup_extensions` 清单/失效标记/可逆启停与删除确认计划 + Linux systemd timers/cron/XDG autostart fixture seam，core 13/13 与 Linux 9/9 测试通过；平台实机与真实启停回执见 RECV-0901。

### PLAT-0906 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: platform-windows]：Windows 任务管理器入口替换、全局热键、运行新任务与重启资源管理器
- 波次：0.9.0 竞品对标 P1
- **背景**：Argus/RustWTM 支持替换 Windows Task Manager 响应 Ctrl+Shift+Esc、全局显示/隐藏、运行新任务与重启资源管理器；Windows Task Manager 自身有“运行新任务”。TaskForest 尚无系统入口替换与运行新任务流。
- **范围**：可逆 opt-in：Ctrl+Shift+Esc 入口替换（提供恢复原任务管理器与临时打开原版方式）、全局显示/隐藏热键、运行新任务（有界 argv、身份/权限映射按平台能力）、重启资源管理器（确认门 + 精确身份）；共享命令/确认/审计模型放 application/core，Windows 实施在平台边界；禁止静默写注册表与 shell 解释，显式同意并记录回滚。
- **验收依据**：注册表/恢复 fixture；权限失败/取消/回滚测试；命令注入与参数边界测试；管理员路径审计；实机回执单列 `manual.md`。
- **依赖**：`UIFRAME-161`、`OPS-0905`、独立 ADR/威胁模型（纳入 `REL-1006` 复审）。
- **代码交付（2027-01-01）**：core `system_entry`（默认关闭/显式同意、可逆任务管理器替换与观测后态校验、热键、有界 argv 运行新任务、精确身份重启资源管理器）+ Windows 注册表/热键 fixture seam，18/18 定向测试通过；Windows 实机回执见 RECV-0901。

### OPS-0909 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：长时间资源历史与“过去此刻谁最忙”回溯
- 波次：0.9.0 竞品对标 P0
- **背景**：Argus 默认保留 30 天历史并可回看任意时刻最忙的进程；RustWTM 保留 7 天全机与 30 天 per-app 历史；Windows Task Manager 仅有 60 秒曲线；Glances 5 服务端保留 1200 点历史。TaskForest `OPS-0904` 只规划保留压缩，缺“回到当时”的查询投影。
- **范围**：在 `OPS-0904` 分层历史上增加 per-app/app-group/per-process 采样索引与回放查询：时间范围选择、任意时刻/区间 top-N 进程与应用、PID 复用/退出/重启身份区分、gap 保留、敏感字段脱敏、查询有界与性能预算；提供 CLI/UI 只读查询（MCP 由 `OPS-0910` 接线）。
- **验收依据**：7/30 天保留配置、PID 复用/退出/gap/损坏段查询 fixture；实时值与历史值不混淆；删除/保留可审计；查询延迟预算；NSH/TUI 测试。
- **依赖**：`OPS-0904`、`OPS-0902`、`UIFRAME-161`。
- **代码交付（2027-01-01）**：application `long_range_history` 7/30 天保留索引/任意时刻最忙/gap/PID 复用与身份区分，行为测试通过。

### OPS-0910 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：本地只读 MCP 服务（默认关闭，stdio/loopback，工具白名单与脱敏）
- 波次：0.9.0 竞品对标 P1
- **背景**：Glances 5 内置 MCP server；Argus、RustWTM 提供本机只读 MCP 工具供 AI 客户端查询。AI 访问本地观测数据是 2026 新趋势，但必须默认关闭、只读、可审计、脱敏。
- **范围**：本机 stdio 优先（可选 loopback + token）；只读工具白名单（快照、进程列表/详情、历史查询、服务/启动项、诊断/健康、规则状态）；不接受写/控制/远程主机/原始 shell；schema 版本化；默认关闭且需显式同意；工具调用审计（时间/参数摘要/结果大小，不记敏感值）；脱敏复用 `DIAG-0809`；有界并发/超时/输出大小。
- **验收依据**：协议与工具 schema 测试；默认关闭/未授权拒绝；无敏感字段泄漏；写操作不存在；并发/超时/取消测试；ADR/威胁模型；客户端回执单列 `manual.md`。
- **依赖**：`OPS-0908`、`OPS-0909`、`DIAG-0809`、`UIFRAME-161`。
- **代码交付（2027-01-01）**：core `mcp_service` ADR-067 默认关闭、stdio/loopback、只读工具白名单、脱敏/审计/有界并发，9/9 行为测试通过；客户端回执见 RECV-0901。

### OPS-0911 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：结构化导出补齐（CSV/JSONL/图表 SVG/PNG）与 CLI 批处理
- 波次：0.9.0 竞品对标 P1
- **背景**：Glances 支持 CSV/JSON/InfluxDB/Prometheus 等导出并修复 CSV 公式注入；TaskForest 已有 JSON 快照/诊断包/Chrome Trace，但缺 CSV/JSONL 与图表 SVG/PNG，不方便交给表格和报告。
- **范围**：统一结构化导出器：进程/服务/启动项/历史序列 CSV、JSONL；图表 SVG/PNG（纯函数或宿主无关渲染，不依赖 UI 线程）；CLI flag；schema 版本、单位/时间戳/缺失值编码一致；CSV 公式注入防护；默认脱敏；原子写与失败回执。
- **验收依据**：golden/fixture/外部解析；注入防护/大导出上限/原子写；CLI 与 TUI/NSH 共用；无外部工具依赖或仅限固定工具边界；行为测试。
- **依赖**：`OPS-0908`、`OPS-0909`、`DIAG-0809`。
- **代码交付（2027-01-01）**：core `structured_export` CSV/JSONL/图表 SVG/PNG 编码、CSV 注入防护、有界与原子写契约，行为测试通过；外部工具打开回执见 RECV-0901。

### OPS-0912 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：常驻监看投影与配置（托盘/菜单栏/任务栏/Dock/悬浮小窗）
- 波次：0.9.0 竞品对标 P0
- **背景**：TrafficMonitor 以桌面悬浮窗与任务栏嵌入见长；Argus 提供托盘数字、悬停卡、桌面与任务栏监控；RustWTM 有托盘数字；Activity Monitor 有 Dock 图标实时图。TaskForest 目前只有主窗口/TUI，缺低打扰常驻形态。
- **范围**：共享常驻监看投影与配置：指标项选择（CPU/内存/GPU/NPU/磁盘/网络/电池/温度，按平台可用）、刷新节律、数字/迷你曲线/两行曲线样式、托盘/菜单栏/任务栏/桌面/Dock 入口的宿主合同；低开销、不阻塞 UI、缺失指标显示 typed 不可用而非 0；默认关闭且首次运行征得同意；配置持久化与重启恢复；敏感信息不进入 tooltip。
- **验收依据**：投影/配置/缺失语义/性能预算测试；宿主 headless 与无显示环境 typed `Unsupported`；真实 capture 行；文档。
- **依赖**：`UIFRAME-161`、`PLAT-0901`、`PLAT-0903`；消费端 `NSH-0902`/`TUI-0903` 不作为前置。
- **代码交付（2027-01-01）**：core `resident_monitor` 默认关闭+同意、指标选择/刷新/样式/宿主合同、缺失 typed 与 tooltip 零敏感，行为测试通过；真实 capture 见 RECV-0901。

### OPS-0913 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：自定义仪表盘与预设页（类型化卡片、导入导出、社区预设包）
- 波次：0.9.0 竞品对标 P1
- **背景**：KDE Plasma System Monitor 以自定义页面、传感器卡片/表格/图表和社区页面导入导出见长；TaskForest 有性能页与进程保存视图，但缺自定义性能仪表盘与可分享预设。
- **范围**：类型化传感器/指标卡片与布局模型（网格/折线/仪表/条/表）、页面与分区、内置预设（概览/游戏/编译/服务器/电池）、导入导出 JSON schema 版本与校验、社区预设仅数据不执行代码；文案/单位/标签走 i18n owner；响应式布局预算；NSH/TUI 按能力消费。
- **验收依据**：schema 校验/非法拒绝/版本迁移/导入导出回环；布局 headless bounds；NSH/TUI 绑定；无任意脚本；文档。
- **依赖**：`UIFRAME-161`；消费端 `NSH-0901`/`TUI-0903` 不作为前置。
- **代码交付（2027-01-01）**：core `custom_dashboard` 类型化卡片/布局/内置预设/版本化导入导出与拒绝脚本，9/9 行为测试通过；33 条 `dashboard.*` 中英文 i18n 已补。

### OPS-0914 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：进程多选/批量动作、结构化复合查询与核心拓扑选核
- 波次：0.9.0 竞品对标 P0
- **背景**：Argus 支持多选批量结束/调整优先级与 CPU 核心、按多字段组合搜索、分布视图与核心图选核；RustWTM 按名称/PID/路径/命令行搜索并检查等待链；TaskForest 已有搜索/排序/列配置/单进程亲和性，但缺多选批量、复合查询与核心拓扑交互。
- **范围**：进程列表多选与批量动作（优先级、亲和性、suspend/resume、end tree）逐成员展开精确身份并在确认门展示影响集合，任一过期身份 fail closed；结构化复合查询/保存过滤（名称/路径/命令行/用户/PID/状态/标签/端口/容器）及解析回环；核心拓扑选核视图（按平台支持矩阵，macOS typed `Unsupported`）；操作审计与部分失败 typed。
- **验收依据**：查询解析/回环/转义；批量精确身份/部分失败/过期拒绝测试；核心拓扑 headless；不借组行身份下发动作；NSH/TUI 测试。
- **依赖**：`UIFRAME-161`、`DIAG-0803`、现有 affinity/suspend 控制器。
- **代码交付（2027-01-01）**：core `batch_operations` 多选批量逐成员精确身份/结构化复合查询回环/核心拓扑选核与部分失败 typed，行为测试通过。

### OPS-0915 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：服务/启动项危险动作与可撤销审计（删除、启动类型、恢复策略、失效标记）
- 波次：0.9.0 竞品对标 P1
- **背景**：Argus/System Informer 支持服务启停、启动类型、恢复策略与删除；Argus 启动项支持启用/禁用/删除并标失效；Windows Task Manager 仅启停服务。TaskForest 已有服务启停/启动类型/日志/启动项启停，但缺删除、恢复策略、失效标记与回滚。
- **范围**：服务重启/恢复策略/启动类型/删除（高危险，显式确认、权限门、审计、备份与恢复建议，不默认删除）；启动项删除与失效标记；计划任务禁用/删除接 `PLAT-0905`；三平台支持矩阵与 typed `Unsupported`；错误不吞、不自动重装。
- **验收依据**：fixture/权限/审计/回滚/失效标记测试；危险动作二次确认；禁止 shell；实机回执单列 `manual.md`。
- **依赖**：`PLAT-0905`、`UIFRAME-161`、独立威胁模型 ADR（纳入 `REL-1006` 复审）。
- **代码交付（2027-01-01）**：core `dangerous_actions` ADR-070 服务/启动项删除/启动类型/恢复策略二次确认、备份回滚观测与有界审计，13/13 行为测试通过；实机回执见 RECV-0901。

### OPS-0916 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：容器/沙箱运行时资源清单与告警
- 波次：0.9.0 竞品对标 P2
- **背景**：RustWTM 提供 Docker 容器清单与告警；Glances 有 containers/vms 插件；TaskForest 已有容器运行时识别（Docker/Podman/Flatpak/Snap），但缺容器级资源清单与告警串联。
- **范围**：从 cgroup/运行时只读接口汇总容器/沙箱实例（CPU/内存/网络/磁盘/状态/重启策略/所属应用），区分 daemon 不可达/无权限/运行时不存在；接通告警规则、表格、历史与导出；不做清理/重启/删除容器控制。
- **验收依据**：fixture/缺失 daemon/权限/空列表真假区分；告警/历史测试；NSH/TUI 投影；性能预算。
- **依赖**：`CORE-62`、`UIFRAME-161`、`OPS-0909`。
- **代码交付（2027-01-01）**：core `container_inventory` + Linux container fixture seam 运行时分离清单/告警/导出行与 daemon/权限/空列表区分，22/22 行为测试通过；真实容器宿主见 RECV-0901。

### OPS-0917 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：本地只读 Web 仪表盘（默认关闭、仅 loopback、独立 ADR）
- 波次：0.9.0 竞品对标 P2
- **背景**：Glances 5 提供 WebUI + REST/API；TaskForest 已有 NSH/TUI，但用户在浏览器/本机脚本访问只读视图方面仍有空白。该能力安全敏感，必须后置并过独立 ADR。
- **范围**：可选的本地只读 Web 仪表盘，默认关闭、仅 loopback、显式开启；只读快照/历史/健康页面，不提供进程控制、服务写或远程 shell；复用 `OPS-0901/0908` 数据契约与 `DIAG-0809` 脱敏；Host header/CSRF/CORS/认证 token 安全基线；无重度前端依赖或按 `DEP-0902` 审计。
- **验收依据**：默认关闭、仅绑定 loopback、Host/CSRF/认证测试；无写接口；敏感字段零泄漏；并发不阻塞采集；浏览器回执单列 `manual.md`。
- **依赖**：`OPS-0901`、`OPS-0908`、`OPS-0910`、`DEP-0902`。
- **代码交付（2027-01-01）**：core `local_web_dashboard` ADR-067 默认关闭/仅 loopback/只读路由白名单/Host Origin CSRF 基线/token/脱敏/有界审计，8/8 行为测试通过；浏览器访问回执见 RECV-0901。

### NSH-0901 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: nsh]：NSH 竞品对标工作台（深度检查、文件/端口、历史回溯、规则/限额、诊断报告、自定义仪表盘）
- 波次：0.9.0 竞品对标 P0
- **背景**：NSH 是桌面前端（GPUI 仅作宿主）；友商的深度检查、拖入文件反查、端口断开、历史回溯、规则/限额、诊断报告与自定义仪表盘必须通过 NSH 页面可行动呈现，不能只有后端事实。
- **范围**：NSH 页面/面板承载：进程深度检查页签（线程/句柄/模块/环境/VMA/等待链）、文件占用反向查询（拖拽/路径）、端口连接浏览器与断开确认、历史回溯时间轴/“当时最忙”列表、规则/限额编辑器（干跑/审计/撤销）、诊断报告按钮与进度、自定义仪表盘/预设页；只绑定共享 shell projection，不本地读 OS、不造词；键盘/焦点/无障碍与弹性布局。
- **验收依据**：headless 行为/布局/bounds 测试；无本地诊断词表；按弹性布局 playbook 完成预算；真实 capture 行（缺则 `SKIP/BLOCKED`）；不伪造数据。
- **依赖**：`UIFRAME-161`、`DIAG-0901..0907`、`OPS-0909..0915`。
- **当前状态（2027-01-01）**：共享合同与后端事实已交付；本 TUI/NSH 消费面仍待交付（见 `plans/2026-12-31-competitive-task-manager-parity-plan.md` §10）。
- **NSH 消费面进展（2027-01-01）**：NSH 桌面新增共享 `workbench` 检查器（22 能力选择器、typed projection 行、计划平台范围矩阵、诊断报告入口）、文件占用反向查询工作流面板（从工作台 File occupation 能力或 Tools 菜单进入，路径/范围/幽灵开关、Scan/Ghost audit、typed 状态/匹配/失败/扫描摘要）与端口/连接浏览器工作流面板（从工作台 Ports and connections 能力或 Tools 菜单进入，端口/进程/地址/状态过滤、连接/监听模式、收发队列/服务/容器归因展示、显式 Scan、typed 状态/行/失败/无匹配），只绑定 `PARITY_WORKBENCH`、共享 shell presentation 与 DIAG-0903/0904 快照，缺观测保持 typed unavailable 不伪造数据；bridge 行为测试、Linux provider/runtime/application/shell 测试与 NSH root mounted layout 测试通过。其余工作台工作流（模块/等待链页签、受控端口断开确认与执行、历史回溯、规则限额干跑/审计/撤销、自定义仪表盘、终端宿主绑定）与真实 capture 行仍未交付，本条保持 OPEN。

### NSH-0902 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: nsh]：NSH 常驻监看与宿主集成（托盘/菜单栏/任务栏/Dock/悬浮窗/置顶/热键/Mica）
- 波次：0.9.0 竞品对标 P0
- **背景**：TrafficMonitor、Argus、RustWTM、Activity Monitor 都把低打扰常驻读数（托盘/菜单栏/任务栏/Dock/悬浮小窗/置顶/全局热键）作为长期注视入口；NSH 目前缺少这些宿主集成。
- **范围**：托盘/菜单栏/任务栏/Dock 入口、悬停卡、常驻悬浮小窗（置顶/透明度/尺寸/拖动）、全局快捷键、Windows Ctrl+Shift+Esc 替换入口状态、Mica/Acrylic/系统强调色接入（仅宿主绑定，不 fork 主题 owner）；首次运行同意与默认关闭；Wayland/无托盘环境 typed `Unsupported`；配置持久化。
- **验收依据**：宿主 headless 可测部分与交互测试；无阻塞轮询；无假数据；真实 capture/实机回执单列 `manual.md`；主题/图标/字体 owner 不 fork；不替代 TUI。
- **依赖**：`OPS-0912`、`PLAT-0906`、`UIFRAME-161`、`NSH-0901`。
- **当前状态（2027-01-01）**：共享合同与后端事实已交付；本 TUI/NSH 消费面仍待交付（见 `plans/2026-12-31-competitive-task-manager-parity-plan.md` §10）。

### TUI-0903 `OPEN` [line: tui] [version: 0.9.0] [kind: feature] [target: tui]：TUI 对标 btop/htop：进程详情侧栏、鼠标、预设布局、信号菜单、暂停/跟随、低色彩与 TTY
- 波次：0.9.0 竞品对标 P0
- **背景**：btop 以鼠标、预设布局、进程详情、任意信号、暂停/跟随、每进程迷你图见长；htop 以亲和性/环境/回溯/延迟核算和键盘路径见长。TaskForest TUI 已有表格/树/诊断/告警编辑，但交互细节仍可显著补齐。
- **范围**：TUI 交互增强：可选鼠标支持、进程详情侧栏（线程/句柄/模块/环境脱敏/VMA 摘要）、预设布局切换、信号菜单（含确认）、暂停刷新/跟随选中进程、低色彩/TTY/无 Unicode 降级、进程树聚合与自动折叠、GPU/电池/温度/IO 面板可开关；所有数据来自共享 shell projection，不直接读 OS。
- **验收依据**：TestBackend 80x24/160x48 行为/键盘/鼠标路径/低色彩/无 Unicode 测试；真实终端 capture 行；无直接 OS 访问；性能预算。
- **依赖**：`UIFRAME-161`、`DIAG-0901`、`PLAT-0901`、`OPS-0912`。
- **代码交付（2027-01-01）**：TUI 详情侧栏、可选鼠标、预设布局、信号菜单确认、暂停/跟随、低色彩/TTY 与共享键位帮助；9/9 parity 行为测试通过，clippy 干净；真实终端 capture 见 RECV-0901。

### TUI-0904 `OPEN` [line: tui] [version: 0.9.0] [kind: feature] [target: tui]：TUI 竞品工作流（文件/端口、历史回溯、规则/限额、报告导出、仪表盘预设）
- 波次：0.9.0 竞品对标 P1
- **背景**：TUI 是 SSH/无头/容器的主产品面，不应只做“少一个按钮”的桌面版；文件占用、端口连接、历史回溯、规则/限额、报告与导出都需要终端路径。
- **范围**：TUI 承载文件占用反查、端口/连接列表与断开确认、历史回溯/最忙时刻、规则/限额编辑（干跑/审计/撤销）、诊断报告生成入口、导出（CSV/JSONL/报告）、仪表盘预设切换；确认门保留键盘与 typed 失败。
- **验收依据**：80x24/160x48 全路径；无本地状态/词表；安全确认；真实终端 capture 行；行为测试。
- **依赖**：`DIAG-0902..0907`、`OPS-0909..0915`、`UIFRAME-161`。
- **当前状态（2027-01-01）**：共享合同与后端事实已交付；本 TUI/NSH 消费面仍待交付（见 `plans/2026-12-31-competitive-task-manager-parity-plan.md` §10）。

### DEP-0902 `OPEN` [line: mainline] [version: 0.9.0] [kind: infra] [target: infra]：0.9 竞品能力依赖与平台边界审计
- 波次：0.9.0 依赖治理
- **范围**：审计 0.9 竞品能力新增/复用的依赖：MCP/JSON-RPC、CSV、SVG/PNG 生成、本地 Web 服务、平台 Job Object/cgroup/PawnIO/IOKit 边界；坚持已有安全等级、许可证、MSRV、advisory、重复版本门槛，不引入第二套序列化/图形库，不在未审计 crate 引入 `unsafe`；驱动/helper 必须先有 ADR 与回滚点。
- **验收依据**：`cargo deny`/advisories、许可证、`cargo tree -d`、MSRV 全绿；无新 `unsafe` 越界；依赖升级/回滚记录；与 `DEP-0801`/`DEP-0901` 不冲突。
- **依赖**：`DEP-0801`、`DEP-0901`；审计范围覆盖 `PLAT-0902`、`OPS-0910`、`OPS-0917` 提出的新增依赖。
- **代码交付（2027-01-01）**：`cargo deny --locked --offline check` 全绿、工作区 MSRV 1.101.0 一致、新模块无新增 unsafe/Command/fs；MCP/CSV/SVG/PNG/Web/平台边界复用既有依赖或纯 Rust；`cargo tree -d` 重复项为既有依赖且无新增；ADRs 067..072 登记回滚点；PLAT-0902 延期。

## 1.0.0 稳定与生态窗口

> 路线图见 [2026-12-02-product-roadmap-0.7-1.0.md](../plans/2026-12-02-product-roadmap-0.7-1.0.md)。
> 目标不是“功能更多”，而是“可以承诺”：API、安装包、性能、无障碍与安全都有可复核证据。

### REL-1001 `OPEN` [line: mainline] [version: 1.0.0] [kind: release] [target: core]：1.0 API 稳定承诺
- 波次：1.0.0 稳定与生态
- **范围**：为 publishable crate 建立 1.0 semver 基线、弃用策略、MSRV 与兼容声明；明确 `taskforest-*` 与共享 UI 包的稳定边界；1.0 后新增破坏性变更必须走新 major。
- **验收依据**：semver 门以 1.0 基线运行；公开 API 清单与文档一致；弃用策略有测试；下游按 registry 版本构建通过。

### REL-1002 `OPEN` [line: mainline] [version: 1.0.0] [kind: release] [target: infra]：macOS 签名与公证
- 波次：1.0.0 稳定与生态
- **范围**：NSH/TUI `.app` 打包、Developer ID 签名、notarization、安装/卸载与 Gatekeeper 验证；无证书时只产出明确标注的未签名预发布包。
- **验收依据**：macOS 原生 runner + Apple Developer 证书；NSH/TUI安装/启动/卸载 receipt；`spctl`/notarization 回执；release 矩阵更新。
- **blocker**：需要 macOS 原生环境与证书；Linux 不能替代。

### REL-1003 `OPEN` [line: mainline] [version: 1.0.0] [kind: release] [target: infra]：Windows 签名与 SmartScreen
- 波次：1.0.0 稳定与生态
- **范围**：NSH/TUI MSI 的 Authenticode 签名、升级/卸载、SmartScreen 适配与签名轮换；无证书时明确标注未签名预发布包。
- **验收依据**：Windows 原生 runner + 代码签名证书；NSH/TUI安装/升级/卸载 receipt；签名校验与 SmartScreen 结果；release 矩阵更新。

### REL-1004 `OPEN` [line: mainline] [version: 1.0.0] [kind: test] [target: core]：无障碍审计
- 波次：1.0.0 稳定与生态
- **范围**：NSH 的键盘、焦点、屏幕阅读器与 TUI 终端可达性逐场景复核；覆盖 59 个场景、模态/浮层/表格/图表/设置；修复项回写各端。
- **验收依据**：每端逐场景审计表；键盘全路径无陷阱；屏幕阅读器可读名称/角色/状态；TUI 低色彩/无 Unicode 可用；真实 capture + 行为测试。

### REL-1005 `OPEN` [line: mainline] [version: 1.0.0] [kind: test] [target: core]：性能与规模预算
- 波次：1.0.0 稳定与生态
- **范围**：10,000 进程、144Hz、长历史、多主机与NSH/TUI同时运行场景的 CPU/内存/帧时间/句柄预算；建立回归门与设备/方法/基线记录。
- **验收依据**：NSH/TUI真实设备 receipt；预算超限即红；浸泡测试 ≥72h；无 UI 线程阻塞 I/O；历史/告警/导出不拖垮采集。

### REL-1006 `OPEN` [line: mainline] [version: 1.0.0] [kind: test] [target: core]：安全审计
- 波次：1.0.0 稳定与生态
- **范围**：特权 helper、IPC、远程只读、导出脱敏、供应链与更新链的威胁模型；审计四个 unsafe 边界；检查权限最小化、重放/篡改/注入与凭据处理。
- **验收依据**：独立审计报告；高危/中危清零或有 owner 接受记录；fuzz/静态扫描/依赖审计全绿；远程与特权路径有负面测试。

### REL-1007 `OPEN` [line: mainline] [version: 1.0.0] [kind: feature] [target: core]：首次运行与演示数据
- 波次：1.0.0 稳定与生态
- **范围**：确定性 demo 数据、首次运行引导、空状态、隐私说明与支持矩阵；demo 不暴露真实主机，不冒充 live 采集；NSH/TUI一致。
- **验收依据**：首次运行全流程行为测试；demo provenance 明确；空状态无假 0；隐私说明覆盖本地/远程/导出；真实 capture。

### REL-1008 `OPEN` [line: mainline] [version: 1.0.0] [kind: release] [target: infra]：1.0 发布就绪
- 波次：1.0.0 稳定与生态
- **范围**：发布清单、回滚方案、支持矩阵、CHANGELOG、升级/降级路径与所有者签收；NSH/TUI三平台逐格证据；不夹带新平台能力。
- **验收依据**：支持矩阵逐格 PASS/明确不支持；发布/回滚演练；附件计数与校验和；所有者签收。

### REL-1009 `OPEN` [line: mainline] [version: 1.0.0] [kind: release] [target: infra]：1.x 维护与安全补丁承诺
- 波次：1.0.0 稳定与生态
- **范围**：定义 1.x 支持窗口、安全补丁 SLA、CVE 响应、依赖升级节奏与 LTS 策略；明确 1.0 后不破坏公开契约的边界。
- **验收依据**：书面政策 + 发布流程；安全补丁演练；依赖升级/回滚记录；支持窗口在 README/RELEASE 中可查。

### REL-1010 `OPEN` [line: mainline] [version: 1.0.0] [kind: release] [target: core]：1.0 竞品能力支持矩阵与三平台差异裁决收口
- 波次：1.0.0 稳定与生态
- **范围**：对 0.9 竞品对标全部能力做 1.0 支持矩阵与差异裁决：逐平台列可用/缺观测/权限不足/不支持/外部阻塞与原因；确认 P0/P1 无未声明缺口；`AcceptedDifference` 必须有 owner、理由与复审日期；更新 README、支持矩阵与 CHANGELOG；不新增平台能力，不用无头截图或旧 receipt 冒充真实证据。
- **验收依据**：矩阵逐格有证据链接；无未解释 `Pending`；实机/截图缺口单列 `manual.md`；parity/文档门全绿；所有者签收；与 `UIFRAME-160` 的 1.0 UI 合同冻结一致。
- **依赖**：`UIFRAME-160`、`REL-1001..1009`、全部 0.9 竞品 task。

### UIFRAME-160 `OPEN` [line: mainline] [version: 1.0.0] [kind: docs] [target: core]：1.0 NSH/TUI UI 合同冻结与支持矩阵
- 波次：1.0.0 NSH/TUI稳定化
- **范围**：冻结 59 场景 Token、FeatureId、组件能力、主题/图标/字体合同与NSH/TUI支持矩阵；明确 `AcceptedDifference`/`Unsupported` 的 owner 声明与复审日期；删除过期实验入口。
- **验收依据**：合同清单与NSH/TUI声明一致；无 `Pending` 场景；支持矩阵逐格有证据；过期实验入口清零；文档链接与 parity 门全绿。

### TUI-1001 `OPEN` [line: tui] [version: 1.0.0] [kind: test] [target: tui]：TUI 无障碍与终端可达性收口
- 波次：1.0.0 NSH/TUI稳定化
- **范围**：按 `REL-1004` 审计 TUI 全部场景；覆盖低色彩/无 Unicode、窄终端、焦点/光标、帮助/快捷键与屏幕阅读器文本；修复项进入同一批。
- **验收依据**：逐场景审计表；80x24/160x48 全路径；低色彩/无 Unicode 可用；真实终端 capture。

### TUI-1002 `OPEN` [line: tui] [version: 1.0.0] [kind: test] [target: tui]：TUI 性能、规模与长驻留预算
- 波次：1.0.0 NSH/TUI稳定化
- **范围**：10,000 进程、长历史、多主机与 72h 长驻留下的帧时间、内存、句柄与重绘预算；把预算接入回归门。
- **验收依据**：真实终端 receipt；超预算即红；大列表滚动/筛选不阻塞；长驻留无泄漏。

### TUI-1003 `OPEN` [line: tui] [version: 1.0.0] [kind: feature] [target: tui]：TUI 首次运行、演示数据与支持矩阵
- 波次：1.0.0 NSH/TUI稳定化
- **范围**：首次运行引导、确定性 demo、空状态、隐私说明与支持矩阵入口；demo 与 live 明确区分；不暴露真实主机。
- **验收依据**：首次运行全流程行为测试；demo provenance 可见；空状态无假 0；真实终端 capture。

### DEP-1001 `OPEN` [line: mainline] [version: 1.0.0] [kind: infra] [target: infra]：1.0 依赖冻结、MSRV 与可复现构建
- 波次：1.0.0 依赖治理
- **范围**：冻结 1.0 直接依赖与锁文件策略；记录 MSRV、许可证、advisory、供应链与可复现构建方法；建立安全补丁例外流程；1.x 升级不破坏公开契约。
- **验收依据**：`cargo deny`/advisories/许可证全绿；MSRV CI；可复现构建两次哈希一致；安全补丁演练；依赖升级有回滚点。



## 外部条件待满足条目 → 人工验证台账

> 等待上游发版、实机回执或人工签字的条目**已单列**到 [manual.md](manual.md)
> （人工验证台账），与实机回执批次放在同一处归口。
>
> 本文件只承载**可排期、可离线验证**的窗口工作：代码交付、契约与 fixture 证据、
> 跨端接线与文档同步。任何版本窗口的退出条件都**不得**以人工验证台账条目为前置——
> 缺设备的实机回执与待签字的目检一律不阻塞主线推进。
