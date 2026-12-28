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

### OPS-0902 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：定时快照与报告
- 波次：0.9.0 长期运行与集成
- **背景**：快照/报告目前依赖人工触发；长期运行需要可审计的计划任务。
- **范围**：守护进程按计划生成快照/报告；计划、时区、保留数、失败重试与跳过原因 typed；报告复用 `DIAG-0801/0802/0809` 的格式与脱敏；不做隐藏的自动清理。
- **验收依据**：计划触发、错过窗口、失败重试、时区/DST、权限不足、磁盘满均有行为测试；每次运行有 typed 回执；报告可被外部工具解析。
- **依赖**：`DIAG-0801/0802/0809`、`OPS-0904`。

### OPS-0903 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：告警路由与静默时段
- 波次：0.9.0 长期运行与集成
- **背景**：告警目前以 UI 横幅/事件为主，缺少分级、静默、去重与升级策略，长期运行会退化成弹窗轰炸。
- **范围**：定义告警等级、路由目标、静默窗口、去重键与升级策略；本地通知/Webhook 等适配器通过 application port 注入；所有动作可审计；默认最小权限、默认关闭外部发送。
- **验收依据**：分级/静默/去重/升级/恢复有行为测试；静默不吞历史事实；外部发送失败有 typed 回执；敏感字段按 `DIAG-0809` 脱敏。
- **依赖**：`OPS-0901` 指标语义、`DIAG-0809`。

### OPS-0904 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：历史保留与压缩
- 波次：0.9.0 长期运行与集成
- **背景**：当前历史环与持久化窗口面向短时观察；长期运行需要分层保留、压缩、查询与损坏恢复。
- **范围**：定义热/温/冷分层、采样降频、压缩格式、保留上限与查询语义；损坏段隔离并保留可读部分；删除/压缩动作可审计；不把缺失段补成 0。
- **验收依据**：长历史写入/查询/压缩/恢复/损坏夹具；磁盘上限与保留策略可验证；查询结果保留 gap；升级/降级不丢已承诺窗口。
- **依赖**：`OPS-0902`、`CORE-27` 浸泡测试。

### OPS-0905 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：崩溃、重启与升级韧性
- 波次：0.9.0 长期运行与集成
- **背景**：守护进程/前端异常退出、升级与配置迁移后的恢复路径尚未形成统一合同。
- **范围**：定义崩溃恢复、单实例、锁文件、配置迁移、版本降级拒绝与升级回滚；前端重连时保留 typed stale/gap；所有恢复动作有回执；不静默重置历史。
- **验收依据**：kill -9、重启、升级、配置损坏、旧版本回退夹具；恢复后身份/历史/告警不重复不丢失；日志与 UI 都能看到恢复结果。
- **依赖**：`OPS-0904`。

### OPS-0906 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：只读远程主机
- 波次：0.9.0 长期运行与集成
- **背景**：用户需要观察多台主机，但不能把 TaskForest 变成远程 shell 或隐式提权通道。
- **范围**：通过 SSH 读取远端快照/历史；只读命令白名单、主机密钥校验、超时与并发上限；远端身份与本地身份分离；不做远程 shell、文件写入、进程控制或端口转发。
- **验收依据**：独立 ADR + 威胁模型；主机密钥变化、认证失败、超时、版本不匹配、只读越权均有 typed 失败；网络抓包/审计证明无写操作；真实双机 receipt。
- **依赖**：`OPS-0907`、`OPS-0908`、安全审计 `REL-1006` 的前置评审。

### OPS-0907 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：多主机清单
- 波次：0.9.0 长期运行与集成
- **背景**：多主机观察需要清单、状态与最近快照，但不能把不同机器的同名进程/设备身份合并。
- **范围**：定义主机身份、连接状态、最近快照时间、版本与能力清单；本机与远端分列；离线/陈旧/版本不兼容可见；不合并不同机器的 PID、设备序列号或历史。
- **验收依据**：多主机 fixture + 真实双机 receipt；离线/陈旧/版本不匹配可见；主机身份稳定；清单不泄露凭据；与 `OPS-0906` 信任边界一致。
- **依赖**：`OPS-0906`。

### OPS-0908 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：CLI 自动化 JSON 契约
- 波次：0.9.0 长期运行与集成
- **背景**：脚本消费目前依赖人类可读输出，缺少稳定 schema、退出码与版本协商。
- **范围**：定义机器可读输出、退出码、schema 版本、能力发现与错误对象；所有命令默认人类输出，显式 `--json` 才输出机器格式；未知字段向前兼容；敏感字段按 `DIAG-0809` 脱敏。
- **验收依据**：schema golden + 兼容性测试；成功/部分/失败/权限/不支持退出码稳定；旧客户端可解析新增字段；文档与 `--help` 一致。
- **依赖**：`OPS-0901/0902/0906/0907` 的 typed 结果。

### UIFRAME-159 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: core]：0.9 运维设置、同意门与多主机身份 UI 合同
- 波次：0.9.0 NSH/TUI运维面
- **背景**：exporter、计划任务、告警路由、远程主机与多主机清单都需要“默认关闭、显式开启、可审计”的同意门；NSH/TUI不能各自发明开关和警告文案。
- **范围**：定义运维设置词汇、风险等级、同意门、状态/失败投影与多主机身份展示规则；在 `taskmanager-ui-contract` 登记 FeatureId 与场景；明确远程只读、无 shell、无隐式提权。
- **验收依据**：NSH/TUI共享同一设置/同意/状态投影；默认关闭；敏感字段脱敏；每个开关有审计回执；场景与 capture 行登记。
- **依赖**：`OPS-0901..0908`。

### TUI-0901 `OPEN` [line: tui] [version: 0.9.0] [kind: feature] [target: tui]：TUI 本机运维面（exporter、计划、路由、保留、恢复）
- 波次：0.9.0 NSH/TUI运维面
- **范围**：以终端表单/状态表承载本机运维设置与状态；同意门保留键盘确认与风险文案；失败/跳过在 footer 保留 typed 原因。
- **验收依据**：`OPS-0901..0905` 在 80x24/160x48 可见；默认关闭；TestBackend 行为测试 + 真实终端 capture。
- **依赖**：`OPS-0901..0905`、`UIFRAME-159`。

### TUI-0902 `OPEN` [line: tui] [version: 0.9.0] [kind: feature] [target: tui]：TUI 只读远程与多主机清单
- 波次：0.9.0 NSH/TUI运维面
- **范围**：以主机列表 + 只读快照/历史详情承载远程观察；明确只读标识，不提供远程控制；主机密钥/认证/超时错误可见。
- **验收依据**：`OPS-0906/0907` 可见；无远程 shell/写操作；真实双机 terminal capture。
- **依赖**：`OPS-0906/0907`、`UIFRAME-159`。

### DEP-0901 `OPEN` [line: mainline] [version: 0.9.0] [kind: infra] [target: infra]：0.9 远程、导出与历史依赖锁步升级
- 波次：0.9.0 依赖治理
- **范围**：审计 SSH/网络、指标导出、压缩/历史存储与 Webhook 依赖；优先使用成熟、许可证清晰、无高危 advisory 的库；对 TLS/加密/压缩链做版本锁定与供应链记录；不引入远程 shell 库的写能力。
- **验收依据**：`cargo deny`/advisories、许可证、重复版本、MSRV 全绿；远程只读测试证明无写 API 暴露；依赖升级有回滚点。
- **依赖**：`OPS-0906` ADR。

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
