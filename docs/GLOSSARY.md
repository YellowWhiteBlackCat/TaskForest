# 术语表

全仓行话在此集中定义；各文档只链接本页，不重复定义。定义只描述当前语义，
历史沿革查对应 ADR。

## 分层与边界

- **领域事实（domain fact）**：core 拥有的 typed 状态。一事实一 owner；跨 crate 只能从
  owner module 导入（[ARCH](ARCH.md)、ADR-047）。
- **owner module**：某事实/类型的唯一所属模块（如 `core.rs` 是 core 的 owner 索引）。
  禁止转发 facade、re-export 第二地址（ADR-047）。
- **硬切换（hard cutover）**：core 演进必须在新 typed contract 上线的同一变更内删除旧
  API、alias、wrapper、fixture、demo/capture 与 caller（[AGENTS](../AGENTS.md)、
  [WIRE_DOMAIN_BOUNDARIES](WIRE_DOMAIN_BOUNDARIES.md)）。
- **ingress canonicalization**：已发布外部旧格式只能在私有 read DTO 解析后一次性转为
  canonical truth；它不是兼容 API，不得被 provider/frontend 导入
  （[WIRE_DOMAIN_BOUNDARIES](WIRE_DOMAIN_BOUNDARIES.md)）。
- **audited boundary crate**：唯一允许 `unsafe` 的四个 crate（perf-ioctl、afpacket、
  fd-bridge、windows-api），只向外返回 typed 值（[PERMISSION_MODEL](PERMISSION_MODEL.md)）。
- **helper**：固定参数、单次、有界的特权可执行文件；不是 shell、daemon 或通用 root API
  （[PERMISSION_MODEL](PERMISSION_MODEL.md)）。
- **typed outcome / typed Unsupported**：拒绝、未完成、缺失、不支持是互斥的 typed 值；
  绝不折叠成同一个错误、零值或空集合。

## 数据与可用性

- **ScalarObservation / OptionalObservation**：值、可用性、最近成功时间的唯一契约；
  `0` 只表示实测零（[SCALAR_AVAILABILITY](SCALAR_AVAILABILITY.md)）。
- **稳定身份与 generation**：设备/进程身份重用后必须断开旧基线；per-device 历史读边必须
  携带 generation（[STATE_OWNERSHIP](STATE_OWNERSHIP.md)）。
- **capability facet / provider**：一个能力一个 facet，一个 facet 一个 provider；运行时
  注册发现，缺失不伪造（ADR-007、[TELEMETRY_MANIFEST](TELEMETRY_MANIFEST.md)）。产品
  期望面内的身份不因未注册而消失：catalog 以 typed 缺席作答（见下条）。
- **期望面（expected surface）**：`CapabilityId::EXPECTED_SURFACE` 声明的"每个平台都必须
  作答"的能力身份全集，是产品事实而非平台能力声明。runtime catalog 先为每个期望身份发布
  typed 缺席 descriptor，真实注册只替换自身条目；`registered` 与 `typed_absences` 是两个
  catalog 投影，期望身份缺 descriptor 即缺陷（身份成员资格不伪造可用性）；期望面外的
  vendor/诊断身份不受此承诺约束（产品平台轴为 Linux、Windows、macOS；
  [ADR-053](../adr/053-product-expected-capability-surface.md)）。
- **typed 缺席（typed absence）**：`CapabilityDescriptor::typed_absence` 的缺席形态——
  `Unsupported`、无 provider 归属、无观测时间、无 last success；既不是伪造的零，也不是
  对运行时瞬态的断言。已注册但当前不可用/失败的 lane 保留 provider 归属，可携带
  `TemporarilyUnavailable`、`Degraded` 等状态；`is_typed_absence` 区分两者
  （ADR-053；字段级缺席/可用性语义见 [SCALAR_AVAILABILITY](SCALAR_AVAILABILITY.md)）。

## 运行时与状态

- **channel / lane**：每能力一条有界通道；lane 是通道内的投递分区（platform-runtime）。
- **EventClass / EventSequence / FairEventPort**：runtime 公平投递词汇；成功交付后
  control/observation 交替（[STATE_OWNERSHIP](STATE_OWNERSHIP.md)）。
- **WorkState**：ECS work 的所有权状态机（admission、lease、stall、terminal；ADR-033）。
- **request session**：相关异步请求的 typed 会话；terminal payload 只接受一次；每条
  shell track 一个实例（[STATE_OWNERSHIP](STATE_OWNERSHIP.md)）。
- **shell track（轨）**：每个前端在 shell 中的独立状态轨，各持一个
  `SystemProjectionStore` 实例。
- **batch fold（批处理折叠）**：shell 事件归并的固定顺序：failure seed → domain
  systems → revision → alert watermark → feedback（[STATE_OWNERSHIP](STATE_OWNERSHIP.md)）。
- **投影（projection）/ projection cache**：shell 生成的不可变只读视图；渲染层缓存
  miss 时重建，只返回 owned snapshot，不返回可变 guard。

## 前端与 UI

- **NSH 双宿主（NSH host backends）**：NSH 是统一产品；桌面（`taskforest-n`，GPUI 仅作为
  宿主）与终端（`taskforest-nt`，`nsh-platform-tui`）共享同一应用投影与
  `taskmanager-nsh-surface`，互不拥有业务事实（ADR-066、[ARCH](ARCH.md)）。GPUI 不是独立产品。
- **平权 / 对等（parity）**：包含宿主轴与平台轴两根独立维度。**平台轴**：Linux、Windows、macOS 对同一 feature 各自给出 typed 结果——真实可用，或 `Unsupported`、`PermissionRequired`、`RequiresEscalation`、`MissingDependency`、`TemporarilyUnavailable`（均为 `platform-contract::CapabilityStatus` 的真实变体名）；`PermissionDenied` 属失败原因轴 `FailureKind`，与能力级 `PermissionRequired` 分属两轴。平台按 typed 原因诚实降级是 parity 的达成形态。**宿主轴**：NSH 桌面与终端各自给出显式裁决，`feature_evidence.tsv` 只登记 `nsh | tui` 的真实 nextest 锚点。视觉证据按表面能力成立：TUI 走终端 capture 矩阵，NSH 桌面走 `scripts/capture-nsh.sh` 真实捕获，未取得回执只能报 `SKIP`。不得表述为两端「像素完全一致」或 Linux-only 能力「跨平台可用」，缺口不得用 `0`、空值或静态占位表示（[CROSSPLATFORM_STRATEGY](CROSSPLATFORM_STRATEGY.md)、[ARCH §8](ARCH.md)）。
- **Ready（静态来源承诺）**：对等/覆盖账本中"平台 × 前端"格子的就绪状态，表示该组合声明
  的来源与前端语义入口均已具备；这是**静态来源承诺**，不是运行时实测 `Available`——运行时
  可用性由 catalog 的 typed 状态（真实观测、typed 缺席或 typed 降级）承载，并在真机
  conformance 核验。不得把 Ready 读作两端"功能对等"或"跨平台可用"
  （[CROSSPLATFORM_STRATEGY](CROSSPLATFORM_STRATEGY.md)、ADR-053）。生命周期状态机中的
  同名 `Ready`（request session / ECS work）另见 [STATE_OWNERSHIP](STATE_OWNERSHIP.md)。
- **同异律**：五条跨前端定律——语义完备、映射穷尽、同一、语义平价、折叠
  （[ARCH §8](ARCH.md)）。
- **折叠律**：渲染入口只回放数据层折叠，不重算（"一次折叠，两端渲染"）。
- **触碰迁移律**：存量平台词汇或内联折叠在触碰时中性化、下沉到共享层
  （[ARCH §8.3](ARCH.md)）。
- **CORE-04 注册表**：`taskmanager-ui-contract::functional` 中产品意图 × 前端的显式
  surface decision 清单（shared/local/accepted-difference/typed-unsupported）。
- **surface role**：app-host 发布的窗口角色（Standalone / LayerShell）；per-surface 而
  非全局模式（[HOST_ARCHITECTURE](HOST_ARCHITECTURE.md)）。
- **FrameBudget / ContentBudget**：NSH 经 GPUI 宿主取得的每帧不可变布局预算（ADR-038）。
- **page family**：共享 PageScaffold 的数据页族（ADR-042）；图表页组合根在 ADR-039。

## 验证

- **quick / standard / extended 门禁**：本地分层门禁，入口
  `scripts/quality/local-gates.sh`（[QUALITY_GATES](QUALITY_GATES.md)）。
- **scope 门禁**：并行前端线用 `--scope <line>` 把 cargo 阶段限制在
  "core + 依赖闭包 + 本 crate"（[QUALITY_GATES](QUALITY_GATES.md)）。
- **capture receipt**：真实像素证据回执（PNG + source manifest + marker）；fixture、
  旧图与构造 Scene 不能替代（[QUALITY_GATES](QUALITY_GATES.md)）。
- **test-intent / source-inspection**：测试文件头声明；默认禁止读生产源码证明行为
  （[TEST_LAYOUT](TEST_LAYOUT.md)）。
- **环境感知验证（environment-aware verification）**：按当前环境最大化可证边界；证据分
  平台无关/当前宿主/交叉编译/目标实机四层，未验证项记 typed 未验证或人工台账，不写成完成，
  也不以缺目标环境阻塞非核心共享层推进（[CROSSPLATFORM_STRATEGY](CROSSPLATFORM_STRATEGY.md)、
  [QUALITY_GATES](QUALITY_GATES.md)）。
- **typed 未验证（typed unverified）**：某平台/硬件/权限场景尚未实机验证的静态声明；不是
  运行时 `Unsupported`/`Unavailable` 观测，不得冒充 PASS，须有 owner、原因与恢复条件并单列
  人工验证台账。
