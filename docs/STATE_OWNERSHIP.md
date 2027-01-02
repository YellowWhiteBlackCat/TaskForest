# 状态所有权与时序总纲

本文是跨 crate 状态、生命周期和事件顺序的唯一第二层权威。`ARCH.md` 只定义分层，
`UI_COMPONENT_ARCHITECTURE.md` 只定义 renderer 组件合同；crate README 只能展开本表实现。

## 所有权台账

| 事实或生命周期 | 唯一 owner | 唯一写入口 | 消费边界 | 代码锚点 |
|---|---|---|---|---|
| Canonical domain fact | `taskforest-core` 私有 typed model | named constructor / transition / apply | current/last-known 只读 accessor | `taskforest-core/src/core.rs`（owner module 索引） |
| 已发布外部 payload ingress | 私有 read DTO / serializer | ingress canonicalization；canonical serializer | 不进入 provider/frontend state，不形成兼容 API | `taskforest-core/src/core/metrics/*/wire.rs` |
| 全局配置 | app-host 的单一 `ConfigCoordinator` | base→local typed submission | revisioned immutable snapshot | `taskmanager-application/src/config_runtime.rs` |
| 危险确认 | application `InteractionState` | arm/replace/confirm/dismiss reducer | NSH 两端宿主只投影或提交 intent | `taskmanager-application/src/interaction.rs` |
| 相关异步请求 | application typed request session；每条 shell track 一个实例 | begin/accept/reject/terminal/close | frontend 只读状态；terminal payload 仅接受一次 | `taskmanager-application/src/request_session.rs`；track 实例在 `taskmanager-shell/src/app/request_sessions.rs` |
| quit 与用户反馈 | shell `ShellLifecycleState` | typed lifecycle event | `should_quit` / immutable feedback | `taskmanager-shell/src/app/lifecycle.rs` |
| 控制结果文案与失败原因 | `taskforest-core::FailureKind::i18n_key`（键词汇）、`taskmanager-application::i18n`（唯一语言解析 + `control_outcome_text` 装配） | 一次按 `(action, target, accepted, result)` 投影；失败原因由 `control_error_detail` 给 | NSH 两端宿主与 shell 只调用：不得自写结果句、不得 `Debug` 转储 typed failure、不得再写 `FailureKind → key` 折表；session 接受/其他完成两类成功模板都属目录 | `taskforest-core/src/core/failure.rs`、`taskmanager-application/src/i18n.rs`、`taskmanager-shell/src/app/platform_feedback.rs` |
| 进程控制反馈文案 | 装配：`taskmanager-shell` 的 `process_control_notice_text`（按中性 `ProcessControlKind` 键控）；失败原因：`taskmanager-application::i18n::control_error_detail` | 一次按 `(kind, pid, result)` 投影出文本与成败 | NSH 两端宿主只调用：不自带动作词汇、不自带 `FailureKind → reason` 表、不重拼 `feedback.process_action_*` 模板；提交被拒与相关完成两条路径共用同一投影 | `taskmanager-shell/src/app/platform_feedback.rs`、`taskmanager-application/src/i18n.rs` |
| CPU 亲和性读结果 | application 的 `ProcessAffinityState`（`target()` / `last_good_for_target` / `failure_for_target`）；失败原因：`taskmanager-application::i18n::control_error_detail` | 一次按 frozen identity 判定「这条读关于谁、可用的最后好掩码、失败原因」 | NSH 两端宿主只投影：失败读不画掩码且不可编辑/提交，原因一律走 owner（不得自写句子、不得 `Debug` 转储）；`Ready` 与 `Failed` 都比对冻结身份，复用 PID 串不进来 | `taskmanager-application/src/request_session.rs`、`taskmanager-application/src/i18n.rs` |
| 当前系统投影 | 每条前端轨私有的 `SystemProjectionStore` | platform batch 与命名 reducer | immutable `projection()` | `taskmanager-shell/src/app.rs` |
| live graph 历史 | `taskmanager-telemetry-store` | composition-owned ingestor | revision-keyed immutable series；per-device 曲线是双侧纪律——写侧 ingest 事务换环、读时 generation 过滤（`requested != 0 && ring == requested`），任何 per-device 读边必须携带 generation，单侧防护不成立 | `taskmanager-telemetry-store/src/live_graph.rs`、`system_history/ingest.rs` |
| 容器 cgroup 配额 | `taskforest-core` 的 `ContainerQuota` | provider 读取并冻结声明值 | **缺省＝未声明**（不是零）；读不到＝类型化不可用；前端**不得**用宿主内存等无关测量自造上限 | `taskforest-core/src/core/process_telemetry/quota.rs` |
| 逐阶段启动耗时 | `taskforest-core` 的 `StartupTimelineSnapshot` | provider 解析启动摘要并发布阶段切分 | 每段**可缺省**（未测量≠零）；测得总时长只计已测阶段；该平台无此分析器＝类型化缺席 | `taskforest-core/src/core/startup/timeline.rs` |
| 进程树连带集合（冻结层级） | `taskforest-core` 的 `FrozenProcessCollateral` | arming 时随执行集合**同一次闭包遍历**冻结 | 确认面只读冻结行，**不读实时行**；两个视图永不相矛盾 | `taskforest-core/src/core/process/collateral.rs` |
| 采样时刻 | `taskmanager-telemetry-store` 的 live graph 读边 | 被采纳观测自带 `measured_at_ms` | 接受时刻**不得**改标为采样时刻；无测量时刻＝缺口（共享破折号，不是 `-N` 偏移） | `taskmanager-telemetry-store/src/live_graph.rs`、`taskforest-core/src/core/metrics/sample.rs` |
| NPU 功耗 / 能耗 | `taskforest-core` 的 `NpuPowerReport` | provider 按能力填充 | 无该计数器＝**没有观测**（序列缺省），**不得**用利用率顶替 | `taskforest-core/src/core/npu.rs` |
| SMART 修复提示 | `taskforest-core` 的 `SmartToolRemediation` | 平台在**真看见**包管理器时补安装命令 | 平台中立探针在合同里；前端**不拼命令**；未装工具时字段缺省而非编造 | `taskforest-core/src/core/metrics/disk.rs` |
| NVMe 耐久与备用块告警 | 判定：`taskforest-core` 的 `is_nvme_wear_critical` / `DiskMetrics::smart_spare_pool_needs_warning`；读数装配与标记字形：`taskmanager-shell::presentation::smart`（`endurance_used_readout` / `spare_pool_readout` / `smart_temperature_label`）与 `presentation::constants::ALERT_MARKER` | 阈值只在 `storage_health` 的默认常量与控制器上报值里；标记只在 owner 的常量里 | NSH 两端宿主只问规则、**也只调装配**：不写 `>= 100.0` / `spare <= 10.0`，不自带告警码点，不把英文词写进源码；控制器上报阈值优先，缺席才回落默认；不可用或非有限读数既不判告警也不带标记 （`is_nvme_wear_critical(inf)` 为真，故有限性先筛）；TUI 用标记字形，NSH 由宿主绘制等价 icon plate，是形式按 surface 分叉而非事实分叉 | `taskforest-core/src/core/storage_health.rs`、`taskforest-core/src/core/metrics/disk.rs`、`taskmanager-shell/src/presentation/smart.rs`、`taskmanager-shell/src/presentation/constants.rs` |
| 分区 ↔ 文件系统健康关联 | `taskforest-core` 的 `DiskPartition::filesystem_health` | 合同层做一次关联 | 前端**不按挂载点字符串匹配**；无观测＝没有事实（不是健康） | `taskforest-core/src/core/metrics/disk.rs` |
| System 趋势投影 | `taskmanager-application` | 权威 host 环 identity/revision + typed window | NSH 两端宿主同源时间格、缺口、最新值、峰值与覆盖；前端只持有原生绘图缓存 | `taskmanager-application/src/system_timeline.rs` |
| 可选系统设置 | application `FirstRunController` | quiet Observe / explicit typed action / matching terminal | NSH 两端宿主设置页显式入口；surface 独立拥有可见性，迟到结果不重开 | `application/src/first_run.rs`（ADR-040） |
| 诊断审阅与导出 | application `DiagnosticBundleUiState` + correlated session | cached projection preparation / explicit confirm / matching completion | 每个宿主面各一 surface 保存同一脱敏 plan；关闭丢弃迟到结果；app-host worker 唯一写入 | `application/src/diagnostics.rs`、`shell/src/app/diagnostics.rs` |
| 诊断工作台投影 | `taskforest-core::core::diagnostic_workbench`（证据状态与导出 schema）与 `taskmanager-application::diagnostic_workbench`（唯一 projection、时间线、图） | capability 注册、observed/unavailable 构造与 schema 描述符 | NSH 两端宿主只消费；NSH/TUI/外壳不保存本地诊断词表；缺观测/无权限/不支持/外部阻塞不得折叠为空图或 0；`ui-contract` 绑定 FeatureId/场景 Token/严重度/证据类型 | `taskforest-core/src/core/diagnostic_workbench.rs`、`taskmanager-application/src/diagnostic_workbench.rs`、`taskmanager-ui-contract/src/diagnostic_workbench.rs`、`taskmanager-shell/src/presentation/diagnostic_workbench.rs` |
| 0.9 竞品对标工作台词汇 | `taskmanager-application::parity_workbench`（capability/domain/evidence/platform posture）与 `taskmanager-ui-contract::parity_workbench`（FeatureId/场景/列/严重度/证据 kind） | 共享能力枚举、计划平台矩阵与注册行；运行态沿用 core `DiagnosticEvidenceState` | NSH 两端宿主只绑定共享词汇与投影，不保存本地能力/列/场景词表；计划 posture 不是运行时交付声明；缺失/权限/不支持/外部阻塞不得折叠为空或 0；新增 FeatureId 先过 `feature_coverage`/platform gate | `taskmanager-application/src/parity_workbench.rs`、`taskmanager-ui-contract/src/parity_workbench.rs` |
| 0.9 进程深检/按需诊断/文件占用/加速器归因 | `taskforest-core::{deep_inspection,on_demand_diagnostics,file_occupation,accelerator_attribution}`（typed 事实/边界/确认计划）；文件占用 provider SPI/runtime lane/application facet 在 `taskmanager-platform-provider`/`taskmanager-platform-runtime`/`taskmanager-application`，Linux `/proc` 只读 seam 在 `taskmanager-platform-linux`，展示在 `taskmanager-shell::presentation::file_occupation` 与共享 NSH 工作流面板 | 平台只读有界采集与解析；报告默认脱敏；转储仅生成确认计划不直接写；反向查询只读；无 producer 的能力保持 typed unavailable | 缺失/权限/不支持/外部阻塞及 partial 不得伪造零或空成功；幽灵文件与 PID 复用用身份区分；无 NPU/accel 描述符保持 typed `Unsupported`/`MissingObservation`；不关闭任意句柄、不伪造引擎类别 | `taskforest-core/src/core/process_telemetry/deep_inspection.rs`、`on_demand_diagnostics.rs`、`file_occupation.rs`、`accelerator_attribution.rs`、`taskmanager-platform-provider/src/storage.rs`、`taskmanager-application/src/platform/facets/file_occupation.rs`、`taskmanager-shell/src/presentation/file_occupation.rs`、`taskmanager-platform-linux/src/engine/process/telemetry/`、`taskmanager-nsh-surface/src/bridge/file_occupation.rs` |
| 0.9 端口/连接浏览器 | `taskforest-core::port_browser`（统一 socket 行/查询/监听拓扑/受控断开校验）；socket-inventory provider SPI/runtime lane/application facet 在 `taskmanager-platform-provider`/`taskmanager-platform-runtime`/`taskmanager-application`，Linux `/proc` 只读有界 seam 在 `taskmanager-platform-linux::engine::process::telemetry::socket_inventory`，Windows 有界 IP Helper provider 在 `taskmanager-platform-windows::provider::system::socket_inventory`，展示在 `taskmanager-shell::presentation::port_browser` 与共享 NSH 工作流面板 | 平台只读有界扫描与 host/进程归属装配；查询/拓扑为纯投影；受控断开仅校验计划不写 OS；无 producer 的能力保持 typed unavailable | 缺失/权限/不支持/外部阻塞、超时与上限截断不得折叠为完整空成功；无精确身份不冒充可断开目标；未归属监听保持 ownerless 不猜 owner；不关闭 socket/不发信号/不启动 shell | `taskforest-core/src/core/port_browser/`、`taskmanager-platform-provider/src/network.rs`、`taskmanager-application/src/platform/facets/network.rs`、`taskmanager-platform-linux/src/engine/process/telemetry/socket_inventory.rs`、`taskmanager-platform-windows/src/provider/system/socket_inventory.rs`、`taskmanager-shell/src/presentation/port_browser.rs`、`taskmanager-nsh-surface/src/bridge/port_browser.rs` |
| 0.9 结构化导出与长程历史回溯 | `taskforest-core::structured_export`（CSV/JSONL/SVG/PNG 编码）；`taskmanager-application::long_range_history`（保留历史查询投影） | 版本化 schema + typed missing；历史查询只用显式归档观测并保留 gap/身份 | 缺失不写零、历史不混实时、PID 复用按 start identity 区分；图表/表格有界；默认脱敏敏感字段 | `taskforest-core/src/core/structured_export/`、`taskmanager-application/src/long_range_history/` |
| 0.9 泄漏启发式/自动化规则/资源预算/批量与查询 | `taskforest-core::{leak_heuristic,process_automation,resource_budget,batch_operations}`；Linux 预算规划 seam 在 `taskmanager-platform-linux::engine::process::telemetry::resource_budget` | 纯规则/计划/审计/撤销模型；默认关闭并需显式同意；预算只生成计划不写 cgroup | 规则按精确可执行路径匹配；批量动作逐成员精确身份且组行不借子行身份；缺失观测不触发泄漏/数值判断；应用状态须有匹配回执；冲突优先级确定并解释 | `taskforest-core/src/core/leak_heuristic.rs`、`process_automation.rs`、`resource_budget.rs`、`batch_operations/`、`taskmanager-platform-linux/src/engine/process/telemetry/resource_budget.rs` |
| 0.9 历史保留/定时快照/告警路由 | `taskforest-core::{history_retention,snapshot_schedule,alert_routing}` | 分层保留与压缩计划、调度器与告警路由纯决策；审计与回执有界 | gap 与损坏段永不为 0；删除/压缩显式可审计；静默不吞历史事实；外部投递默认关闭；失败/权限/磁盘满为 typed | `taskforest-core/src/core/history_retention/`、`snapshot_schedule/`、`alert_routing/` |
| 0.9 常驻监看/自定义仪表盘/容器清单 | `taskforest-core::{resident_monitor,custom_dashboard,container_inventory}`；Linux 容器 fixture seam 在 `taskmanager-platform-linux` | 常驻配置与同意门、仪表盘 schema 与预设、容器清单/告警/导出行纯模型 | 默认关闭；缺失/不支持保持 typed；仪表盘导入拒绝脚本/未知字段；容器空列表与 daemon 不可达区分；工具提示零敏感泄漏 | `taskforest-core/src/core/resident_monitor/`、`custom_dashboard/`、`container_inventory/`、`taskmanager-platform-linux/src/engine/process/telemetry/container_inventory/` |
| 0.9 危险动作/MCP/本地 Web/导出契约 | `taskforest-core::{dangerous_actions,mcp_service,local_web_dashboard}`；`taskmanager-application::{prometheus_exporter,cli_json_contract}`（ADR-067/070/072） | 危险动作需二次确认与回滚审计；MCP/Web 默认关闭、仅 loopback/stdio、白名单只读、脱敏与审计；导出 schema 版本化 | 无 shell 命令字符串；无写/控制/远程工具；凭据与敏感字段零泄漏；删除不可逆须二次确认且回滚须观测证明；缺失不写零 | `taskforest-core/src/core/dangerous_actions/`、`mcp_service/`、`local_web_dashboard/`、`taskmanager-application/src/prometheus_exporter/`、`cli_json_contract/` |
| 0.9 韧性/只读远程/启动项扩展 | `taskforest-core::{resilience,remote_host,startup_extensions}`；Linux 启动扩展 fixture 在 `taskmanager-platform-linux::engine::startup::extensions`（ADR-072） | 单实例/崩溃恢复/配置迁移/升级降级安全；只读远程白名单、主机密钥校验与多主机清单；扩展启动项清单与可逆启停/删除计划 | 不静默重置历史/配置；远程无 shell/写操作/凭据泄漏且不同主机身份不合并；启动项启停/删除可逆、失效标记明确；缺失/权限/不支持保持 typed | `taskforest-core/src/core/resilience.rs`、`remote_host.rs`、`startup_extensions.rs`、`taskmanager-platform-linux/src/engine/startup/extensions.rs` |
| 0.9 Windows 系统入口集成 | `taskforest-core::system_entry`（默认关闭、显式同意、精确身份、回滚与审计）；Windows 注册表/热键 fixture seam 在 `taskmanager-platform-windows::provider::entry_integration`（ADR-069） | 可逆任务管理器替换计划与观测后态校验、类型化热键、运行新任务有界 argv、重启资源管理器计划 | 禁止静默写注册表与 shell 解释器/管道/重定向；恢复/替换须观测证明；过期身份 fail closed；非 Windows 平台 typed `Unsupported`；审计有界且参数脱敏 | `taskforest-core/src/core/system_entry/`、`taskmanager-platform-windows/src/provider/entry_integration/` |
| 0.9 macOS 能量与传感器事实 | `taskforest-core::energy_facts`（Energy Impact、wakeups、12hr Power、App Nap、Preventing Sleep、GPU History、Cache）；macOS fixture/probe seam 在 `taskmanager-platform-macos::provider::energy_facts`（ADR-019） | 精确进程身份绑定、gap-aware 聚合与有界序列；权限/工具缺失/外部阻塞/不支持均为 typed | 缺失观测不伪造 0；历史不足时 12hr Power typed 不足原因；非 macOS 平台逐项 typed `Unsupported`；不启动命令/不读文件于模型层；实机采集与回执单列 | `taskforest-core/src/core/energy_facts/`、`taskmanager-platform-macos/src/provider/energy_facts/` |
| 0.9 macOS 打开文件/socket/文件锁 | `taskforest-core::macos_process_facts`（FD/socket/锁、精确 PID+start token、partial 来源结果）；macOS fixture seam 在 `taskmanager-platform-macos::provider::process::file_socket_facts`（ADR-019） | 纯投影到 `file_occupation`/`port_browser`，不另造第二事实源；受限/系统进程为 typed partial | token 不匹配 fail closed；权限/受限不伪造空列表；有界行数/路径且确定性排序；实机采集与回执单列 | `taskforest-core/src/core/macos_process_facts/`、`taskmanager-platform-macos/src/provider/process/file_socket_facts/` |
| 前端历史采集 generation | active frontend typed lifecycle | config Enable/Disable + bounded start/stop | app-host read-only replay client | `taskmanager-app-host/src/history_frontend.rs` |
| 持久历史 writer/lock | daemon 进程（ADR-055）或 standalone 下活动 frontend | correlated system/process/sensor/power ingestion | history-store JSONL/query；守护进程模式独占单写，单机单写 | `taskforest-daemon/src/persistence.rs` 与 `taskmanager-app-host/src/history_persistence_runtime.rs` |
| runtime work | ECS `WorkState` | admission/renew/terminal/recovery system | scheduler snapshot 与 typed verdict | `taskmanager-platform-runtime/src/ecs.rs` |
| runtime delivery | `FairEventPort` | bounded primary/mailbox publication | typed partition turn + sequence merge | `taskmanager-platform-runtime/src/delivery/event_port.rs`、`delivery/event_queue.rs`；`EventSequence` 在 `taskforest-contract/src/envelope.rs` |
| 本地时区规则 | app-host `StartupLocalTimeCache` | 宿主启动时一次捕获 | cloned host 共享同一 `Arc` observation | `taskmanager-app-host/src/lib.rs` |
| 窗口事件时间 | frontend window-time component | tick/event 注入 | renderer filter/format，只读 | 对应 frontend crate 的 window-time 模块 |
| renderer projection cache | 对应 frontend component | revision/fingerprint miss | owned `Rc`/value，不返回可变 guard | `taskmanager-nsh-tui/src/root.rs`、`taskmanager-nsh/src/root.rs` |
| 外部 saved-view 输入 | config/preset 私有 read DTO | ingress canonicalization | canonical 只有一套 category/tree projection | `taskforest-core/src/core/config.rs` |

GPU engine、网络提权及 command/reveal/open-url correlation 同样走该 request session owner；前端
不得另存 request map、pending bool、error 或 accepted payload。一个事实不得同时出现在 domain
public field、shell writable mirror 和 renderer local copy。
展示偏好可以有 renderer-ready immutable projection，但必须与其 canonical config snapshot 一次
提交，不能提供分别替换 draft、语言、主题或偏好字段的写入口。

## 批处理与投递顺序

| 边界 | 顺序合同 | 禁止推论 |
|---|---|---|
| runtime class 间 | `EventClass` typed turn；成功交付后 control/observation 交替 | bool 优先门或全局因果序列 |
| 同一 class | primary 与 terminal mailbox 按 `EventSequence` 合并 | queue 字段排列即先后 |
| application domain | 同域稳定升序归一化；跨域默认可交换 | 跨域最大 sequence 胜出 |
| shell batch fold | failure seed → 独立 domain systems → revision → alert watermark → feedback | frontend `if` 顺序充当事务 |
| renderer frame | update/drain 先生成 immutable projection，render 只消费 | render 中轮询 provider 或推进 session |

真实跨域因果必须先在 application 归约为一个 typed projection；不能让 runtime 公平投递、
struct 字段顺序或 toolkit 消息排列隐式决定业务结果。

## 生命周期矩阵

| Authority | From | Event | To / verdict | 不匹配、迟到或重复 |
|---|---|---|---|---|
| `InteractionState` | None/Properties/Confirmation | arm/replace/dismiss | 唯一 surface 或 None | stale dismiss/confirm 不产生 effect |
| `InteractionState` | matching Confirmation | confirm | None + 恰好一个冻结 effect | 只有 matching kind 可提交 |
| config client | observed revision | submit base→local | queued/no-op/rejected | failure 保留 canonical snapshot |
| settings form | Clean/Dirty/Conflict | edit/publication/cancel | 穷尽 typed transition | 外部 revision 不覆盖 dirty draft |
| request session | Closed/Idle | begin attempt | Loading(Attempt) | 旧 terminal 丢弃 |
| request session | Loading(Attempt) | accepted/rejected | Loading(Request)/Failed | 仅同 attempt 生效 |
| request session | Loading(Request) | terminal/close/replace | Ready/Failed/Closed/new Loading | request + frozen target/generation 全匹配 |
| history frontend | Disabled/Unavailable | enable | Connecting(request) | writer/replay bootstrap 在有界 worker；renderer 不阻塞 |
| history frontend | Connecting(request) | matching completion | Active(replay + writer)/Unavailable | 非当前 request 或 disable 后的 completion 丢弃 |
| history frontend | any | disable | Disabled + drop replay/writer | 不提交 connector work；frontend 退出即停止写入 |
| history persistence | Disabled | config Enable | Starting | 只在此后创建当前 frontend 的 writer/ingestor generation |
| history persistence | Starting/Running/Degraded | Disable/Terminate | Stopping | 同一 generation 有界 drain、flush、release |
| history persistence | Stopping | writer Released/Detached | Disabled 或 clean exit / Degraded + failure exit | 未释放时绝不发布 Disabled；frontend 进程退出释放残余所有权 |
| ECS work | Waiting/Ready | admitted request | `InFlight { request, lease }` | 第二 owner 被拒绝 |
| ECS work | InFlight | lease expiry | `Stalled { request }` | 不释放 owner、permit 或配额 |
| ECS work | InFlight/Stalled | matching terminal | Waiting/Blocked | terminal verdict 携带原 `OwnedWorkPhase` |
| ECS work | Stalled | matching progress | InFlight | 只续同 request；恢复计数一次 |
| ECS work | any owned phase | wrong/late completion or renew | 原状态 | due、permit、预算、诊断均不变 |
| quit | Running | typed quit(reason) | Requested(first reason) | 重复请求无第二 effect |
| feedback | activity/notice | typed report/batch/replace | 单一 `FeedbackState` | inventory/control 不各存字符串 |

`Stalled` 表示原 worker 仍有权返回，不表示可以并发重试。永不返回的 provider 在当前 runtime
内保持隔离；只有 runtime owner 替换才能清除 ECS ownership，detached worker 仍占进程级 permit。

## Renderer 状态边界

- NSH 的 `RootView`/`Session` 与 TUI 的 runtime/UI state 只组合有命名职责的 component
  state；共享语义 payload 不进入 local surface。配置 draft、语言、presentation
  preferences 与 Theme 按整份快照原子替换。
- `RefCell` 只允许封装 toolkit `draw(&self)` 或一次性交接所需的短借用；projection cache 在执行
  builder 前释放借用，并只返回 owned snapshot。跨 callback、render subtree 或外部 API 暴露 guard
  均禁止。
- 窗口时间缓存按窗口隔离，由 tick/event 注入。app-host 时区缓存策略固定为
  `HostRestartOnly`；当前版本不伪装支持运行期时区 watcher。

## Core 硬切换与外部输入

硬切换与外部 payload 的 ingress 规则权威出处是
[`WIRE_DOMAIN_BOUNDARIES.md`](WIRE_DOMAIN_BOUNDARIES.md)。状态侧只补充一条：被替换的
renderer state、fixture 与 demo/capture 路径属于"旧 API"，必须与 typed contract 在同一
变更内删除。

## 验证

状态机以穷尽类型和行为测试证明合法迁移、拒绝、取消、迟到、重复与恢复；批处理测试同时断言
数据、owner、permit、预算、revision 和 feedback 副作用。可见状态还需按
[`QUALITY_GATES.md`](QUALITY_GATES.md) 与 [`screenshots/README.md`](screenshots/README.md)
取得当前宿主证据；测试数量或源码名字零命中不能单独证明完成。
