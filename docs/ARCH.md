# TaskForest 当前架构

本文定义公开、当前的系统边界；实现细节归各 crate README，窗口宿主与 standalone/
layer-shell 并存合同见 [HOST_ARCHITECTURE.md](HOST_ARCHITECTURE.md)。不记录历史
过程、比例或主机回执。

## 1. 系统目标

TaskForest 是 Linux、Windows、macOS 三平台系统监视器；数据存在、真实零、缺失、
暂时失败、权限不足和不支持必须可区分。

显示服务器体系：**Linux (Wayland) + Windows (Win32) + macOS (Cocoa/Metal)**。
Linux 上图形前端（GPUI、Iced、Bevy-UI、NSH）以 Wayland 为会话面；前三者不支持也不
链接 X11（NSH 的 gpui-fast 双显示偏差见 ADR-065）；纯文本终端产品 `taskforest-t`
（Ratatui）作为跨全终端环境（含无头控制台、SSH、容器）的通用基石。

五个前端是五个独立产品：GPUI、Iced、Ratatui、Bevy 和 NSH 各自是一个产品 crate 加一个二进制
（ADR-051、ADR-065），消费同一应用投影，不拥有独立业务事实。已发行四端全部纳入官方发布
流水线矩阵并享有同等地位；NSH 为 GPUI 宿主服务的 Tier-1 后继产品，在平权验收前不进入发行包矩阵。

## 2. 单向依赖与数据流

产品轴在分层之上：五个产品 crate（`taskforest-g`、`taskforest-i`、`taskmanager-tui`、
`taskforest-b`、`taskforest-n`）各自是"前端 crate + 共享 CLI 组合边（`taskmanager-cli`）"，没有第三种产品形态，也没有任何 feature 开关（ADR-051）：

```text
taskforest-g  taskforest-i  taskmanager-tui  taskforest-b  taskforest-n   ← 产品 bin
  └─────────────── 每个产品一个 [[bin]]，能力以值注入 ───────────────┘
                          │
        taskmanager-cli（共享 CLI：解析 / 中性模式 / help / tracing）
                          │
frontend (taskmanager-gpui / -iced / -tui / -bevy-ui / -nsh)
   │ commands / render intent
   ▼
application ───────► core / shell
   │ ports              │ typed facts / pure rules / projections
   ▼                    │
platform runtime ◄──────┘
   │ scheduling / bounded collection
   ▼
app-host + native composition
   │ selected adapters
   ▼
operating system
```

返回方向只携带类型化事件、快照和失败：

```text
OS → platform adapter → runtime → application reducer → cached projection → frontend
```

前端不能直接读取 `/proc`、注册表、系统 API 或命令输出；平台 crate 不能拥有 UI 状态；
`core` 不能执行 I/O。

跨 crate 不建立 forwarding facade：领域事实从 `taskforest-core` 导入，能力与端口类型从 `taskforest-contract` 导入，application 只暴露自家命令与投影。`taskmanager-app-host` 与 `taskmanager-platform-native` 仅承担组合与选择；宿主拓扑支持双模态自适应（ADR-055）：前端通过 `taskforest-ipc` 订阅 `taskforest-daemon` 后台流，守护进程缺席时透明降级为 Standalone 直采模式。

## 3. 层级职责

| 层 | 唯一职责 | 禁止事项 |
|---|---|---|
| `taskforest-core` | 领域事实、可用性、纯规则、稳定身份 | OS I/O、线程、UI toolkit 类型 |
| `taskmanager-application` | 命令、reducers、ports、任务状态 | 平台 API、渲染 |
| `taskmanager-shell` | 前端中立投影、缓存和交互词汇 | 直接采集、toolkit widget |
| `taskmanager-platform-*` | 平台数据源和控制适配器 | 重定义领域语义、制造默认成功 |
| `taskmanager-platform-runtime` | 调度、并发、背压和事件传递 | UI 生命周期所有权 |
| `taskforest-daemon` / `ipc` | 7×24 后台时序采集、持久化单写锁与安全定长二进制 IPC | 在守护进程持 UI 类型、绕过 16MiB 帧上限 |
| `taskmanager-app-host` | 选择适配器并组合应用运行时，发布工具包无关的 surface role 合同 | 新建第二套事实模型、持有 toolkit/native surface |
| `taskmanager-cli` | 共享 CLI 组合边：解析、中性模式、help、tracing；以能力值接收产品差异 | 拥有 UI 生命周期、按前端身份 `cfg`、第二个事实模型 |
| frontend crates | 渲染投影并提交命令；各自拥有 toolkit 适配（含 theme token → toolkit 类型的映射） | OS I/O、阻塞采集、业务规则分叉 |
| `taskmanager-gates`（根包） | 承载跨 crate 结构守门套件（tests/logic、tests/performance） | 发布二进制、公开 API、产品 feature |
| boundary/helper crates | 最小化原生或特权边界 | 把裸句柄、指针或未验证输入传入业务层 |

## 4. 事实与可用性

一个事实只有一个权威来源。平台层可以为上层事实增加来源证据，但不能用平台默认值覆盖
领域含义。

标量和集合必须表达至少以下状态：

- 当前有效；
- 上次有效但已陈旧；
- 暂时不可用；
- 权限不足或需要显式授权；
- 当前平台不支持；
- 已确认的真实零或空集合。

设备和进程使用稳定身份与 generation 隔离。PID、设备索引或接口名重用后，不得继承旧
对象的历史、速率基线或控制结果。

## 5. 调度与 UI 线程

阻塞采集和控制操作由 runtime 执行。application reducer 串行提交状态，shell 生成不可变
投影，前端每帧只做有界的非阻塞排水。

- 同一数据源只有一个采集所有者；
- 慢消费者不能无限扩大队列；
- 刷新请求可以合并，但控制命令和失败不能静默丢失；
- 渲染与键盘路径读取同一缓存代次；
- 窗口重建不重建平台 runtime。

详细所有权见 [STATE_OWNERSHIP.md](STATE_OWNERSHIP.md)。

## 6. 平台与组合

组合有且只有两根轴，规则各一条（ADR-051）：

- **UI 轴用 crate 组合，零 `cfg`**：一个前端是一个产品 crate 加一个 `[[bin]]`，
  永远不是一个 feature。工作区不存在 `ui-*` feature；共享层（core/application/
  shell/theme/icons/ui-contract）不出现任何按前端身份编译的代码。产品差异由
  `taskmanager-cli` 以普通值注入（能力 handler），不是编译期分叉。
- **平台轴用 `cfg(target_os)`，且只发生在组合边界**：per-OS 平台 crate +
  `taskmanager-platform-native` 作为唯一选择点。业务 crate 不以 `cfg(target_os)`
  建立第二套产品模型。

- Linux adapter 负责 procfs、sysfs、桌面服务和可选 helper；
- Windows adapter 通过经审计的原生边界 crate 使用 Windows API；
- macOS adapter 使用安全系统 API 和类型化降级；
- portable adapter 只提供真正跨平台且语义一致的数据。

硬件供应商是运行时能力，不是编译期产品 SKU。默认发布物包含完整的运行时 provider
注册表，不按硬件供应商拆包。

## 7. 权限与原生边界

主程序默认无特权。需要权限的操作采用固定能力、固定协议、固定可执行文件的 helper，
并把授权拒绝、helper 缺失和协议错误返回为类型化结果。

业务 crate 使用 safe Rust。`unsafe` 仅存在于四个审计边界 crate，且只能向外返回拥有
所有权、经过验证的 Rust 值。详见 [PERMISSION_MODEL.md](PERMISSION_MODEL.md)。

## 8. 前端契约：同异律

### 8.1 同律

前端共享页面和命令词汇、可用性与失败语义、主题与布局 token、无障碍语义、稳定行身份、
危险操作确认，以及同一刷新代次的缓存投影。跨前端的交互语义同样属于"同"，由以下定律
约束：

1. **语义完备律**：每个用户可理解概念（优先级、挂起/恢复、结束树、服务控制、启动项、
   会话…）必须在 core 拥有中性 typed 枚举/结构体；平台原生概念（nice 值、Windows
   priority class、POSIX 信号编号、SCM/systemd 动词）是 adapter 的映射输入，不允许直达
   UI。守门：`tests/logic` 结构扫描 UI 壳层。
2. **映射穷尽律**：每个平台 adapter 对每个中性语义恰好二选一——实现映射，或 typed
   `Unsupported`。降维映射允许，但必须落在 adapter 内且覆盖枚举全域，不允许部分覆盖
   静默丢弃。
3. **同一律**：同一事实→显示的折叠全代码库只存在一份，归宿在 shell 折叠层；同一控制
   语义的 label 折叠同理一份。守门：`shared_fold_write_boundary`（dBm 折叠、
   saved-view 传输协议、shell 选择字段的写入口）、`control_semantic_parity`
   （tier label 折叠）。
4. **语义平价律**：同一投影、同一控制命令在四端三平台渲染与执行的语义必须相同——
   标签、缺失性、行序、行为后果；像素与交互手势允许不同，语义不同即缺陷。这里「语义相同」
   指 typed **结果语义**（真实值或 typed 原因）相同，不指事实可用性相同；某平台没有合格来源
   或原生实现时，该 feature 必须以 typed 原因呈现缺席（能力级真实词为 `CapabilityStatus` 的
   `Unsupported`/`PermissionRequired`/`RequiresEscalation`/`MissingDependency`/`TemporarilyUnavailable`；`PermissionDenied` 属失败原因轴），而非伪装成可用或静默消失。
   缺席身份由产品期望面（`CapabilityId::EXPECTED_SURFACE`）声明，并由 catalog 兜底 typed 缺席 descriptor 机械保证（ADR-053）；守门：`dual_track_policy_parity`、`renderer_fold_boundary`、`control_semantic_parity`。
5. **折叠律**：渲染入口只回放数据层折叠（"一次折叠，四端渲染"），渲染模块不得重算
   数据折叠。

### 8.2 存异边界

模型与投影不携带 toolkit 类型、颜色、布局或平台原生词汇。求同不止于数据语义，
也覆盖**呈现意图**：布局词汇与分类折、控件角色与 hit-target 下限、动效角色/曲线/
策略及禁止动画集合统一归 `taskmanager-ui-contract::presentation`；数字仍由
`taskmanager-theme` 单源持有，跨 crate parity gate 焊接两张数值表（ADR-064）。
各端只写一次 resolver binding（window rem / scaled px / scene rem / terminal cells）
与一次动效引擎绑定，并按阈值 registry 登记差异。精度、密度、皮肤、真实 shell chrome、
执行/游标模型与前端局部按键仍属渲染权；每个"异"必须进入 registry/debt census，
无共享语义的新行为是分叉，不得落地。

### 8.3 防串扰律

- 新交互语义先进共享层（application 命令表或 shell 交互词汇/投影），再写前端执行；
  存量平台词汇或内联折叠在触碰时中性化、下沉（触碰迁移律）。
- 声称跨前端 parity 的行为必须由行为测试钉住同一矩阵定义；无测试支撑的 parity 注释或
  文档视为缺陷。
- 修改共享语义必须四端同批落地，或显式登记未落端与原因。
- `taskmanager-ui-contract` 拥有语义快照和行输入；前端只投影 CORE-02 现有 Applications 行，
  不扩展到 Services、Startup、Users。TUI 发布终端语义但不注册 AT-SPI 树（Linux 屏幕阅读器
  读取终端模拟器原生树）。GPUI/Iced/Bevy 回执须有目标平台的真实 AT consumer；headless、
  bridge `Ready` 或 `Detached` 都不算回执（[ADR-054](../adr/054-terminal-semantics-and-gui-accessibility-receipts.md)）。
- toolkit 窗口/widget/scene/事件和原生无障碍类型留在 frontend/platform adapter；共享层无 toolkit
  类型。唯一例外是 `taskmanager-platform-runtime` 的内部 Bevy 调度内核（[ADR-033](../adr/033-bevy-ecs-runtime-scheduling-kernel.md)）。
- `taskmanager-ui-contract` 的 CORE-04 注册表统一声明产品意图 owner、生命周期、身份及四端表面裁决；
  每个目标前端显式选择 shared/local/accepted-difference/typed-unsupported，新增意图不能只增表面路径。

## 9. 安装与发布边界

Linux DEB/RPM/系统包从同一 staged 安装树构造，Windows MSI 清单由 WiX 定义；所有系统路径
先进入 [SYSTEM_INSTALL_MANIFEST.md](SYSTEM_INSTALL_MANIFEST.md)。正式 tag 须同时生成
amd64/arm64 DEB、x86_64/aarch64 RPM、x64/arm64 MSI；任一失败即发布失败，见
[RELEASE.md](RELEASE.md)。

## 10. 验证原则

最低成本的长期回归靠近事实所有者。CI 检查格式、lint、依赖、行为、文档、安装树、
公开内容边界和发布构造；目标平台或硬件结论只能由对应环境验证。真实主机截图、
系统快照、日期回执、内部评分和 TODO 不属于公开证据，不得进入公开 Git 历史；
质量规则见 [QUALITY_GATES.md](QUALITY_GATES.md)。
