# 未来佛：已确认范围、等待窗口的工程项

> 已有具体 task、范围、依赖与验收，暂缓排期；前置与当前窗口成立时迁入
> [now.md](now.md)。远景设想不冒充工程 task。流转协议见 [README.md](README.md)。
>
> **版本纪律（2026-12-02 起）**：每个 task header 必须带
> `[version: 0.6.2|0.7.0|0.8.0|0.9.0|1.0.0|external]`、`[kind: ...]`、`[target: ...]`。
> `kind: bug` 必须在下一补丁版本修完；`kind: arch-risk` 必须在三个版本内关闭。
> 一个 ID 只能住一个佛位；计划文档记步骤，台账记状态。
> 当前补丁窗口是 `0.6.2`（见 [now.md](now.md)），因此本文件的版本号一律大于 `0.6.2`。

## 0.7.0 功能窗口


### CORE-62 `OPEN` [line: mainline] [version: 0.7.0] [kind: feature] [target: core]：容器运行时专属图标语义补齐
- 波次：0.7.0 四端 UI 事实补齐
- **背景**：`ContainerRuntime` 目前只有 Docker / Podman 有专属品牌图标；Kubernetes、
  LXC、systemd-nspawn、Flatpak、Snap、WSL 与 Other 全部回落到 `IconId::System`，
  四端容器页无法用图标区分运行时族。
- **范围**：在 `taskmanager-ui-contract::IconId` 增加缺失的运行时语义变体，在
  `taskmanager-assets` 提供对应矢量资产，在 `taskmanager-icons::path` 建立唯一映射；
  GPUI / Iced / TUI / Bevy 只绑定，不各自造字形。没有品牌资产的运行时使用中性但可区分的
  语义图标，不伪造品牌。
- **验收依据**：`IconId::ALL` 与声明顺序测试同步；每个运行时映射到唯一 `IconId`；
  四端容器页 headless 渲染测试覆盖全部 `ContainerRuntime` 变体；真实 capture 至少覆盖
  Docker、Podman、Kubernetes、Flatpak 四种。
- **依赖**：无；与 `GLASS-08` 独立。

### NSH-0701 `OPEN` [line: mainline] [version: 0.7.0] [kind: feature] [target: nsh]：NSH 逐页对齐 GPUI 发布面（自底向上分阶段落实）
- 波次：0.7.0 NSH 落实（ADR-065 Tier-1 后继面）
- **双宿主统一基准**：以 `42e72a7` 中 `0.6.2` 的 GPUI／TUI 实际页面为基准。
  两端实际挂载 `taskmanager-nsh-surface::ui` 的导航、搜索、状态、确认、进程动作、
  性能图卡、系统页、设置、应用历史、可展开进程树和亲和性编辑。启动项／用户按同一列
  和动作目录绑定，服务的相关成功回执只触发一次刷新。进程组不借子行身份下发操作，
  缺 CPU 拓扑不补猜测的编号。两个宿主都挂载共用的 Help/About、属性的八个洞察页签
  和有界数据分页、性能持久历史回看、启动链瀑布及列表动作。回看保留请求范围、上次
  成功范围和断样；启动链只用实测时长作差，没有可信历史就不显示比较。首次进入
  Applications 恢复 0.6.2 两端的默认分类树，仍可主动平铺；结构行没有进程控制目标。
  C 调用共用列选择器；焦点左右移动可重排列，固定列不动，隐藏列保留顺序，重启恢复。
  双端用同一个已保存视图面板查看、恢复、保存、删除及交换旧 V1 文档；终端在 Apps 或
  Settings 按 F4 进入，F6 后才接收一次用户主动粘贴。预设保留原始排序/列偏好，实际
  渲染沿旧 GPUI 的可见列策略；重新显示其排序列后恢复首选，应用预设不替换搜索词。
  磁盘详情保留全部分区，System Health 按同一实际挂载及使用量显示；权限不足、未挂载
  与测得零值分别显示。双端也共用服务日志、事件及只读 SMART 控件。后端只适配点／字符
  度量、绘制、输入和获准的宿主能力；这些工作流不等于原生逐像素一致或全页签收。
  原生窗口／终端回执统一进 [RECV-0703](manual.md)，不阻塞
  代码迭代和快进提交，也不由无头截图或文字帧冒充。覆盖声明只因真实能力证据升级。
- **背景**：Stage 0 已完成 GPUI 发布面迁移（GPUI Kit 0.13 / `gpui-pre` 0.3.16，
  三处 `open_window` 改为 spawn 任务）并落地第五前端 `crates/taskmanager-nsh`
  （`nsh-platform-gpui` 宿主、纯 Rust 根、共享 shell/application 投影）；
  Stage 1 已按 GPUI census 复刻进程属性面（18 个 Overview 字段、七个 insight
  facet、owner formatter 拼写、Pending/Unavailable 语义）；Stage 2 已完成
  Performance 侧栏双行 caption 与选中设备详情投影（标题/副标题/vital line/
  有序统计行/状态 footer/逐核心 label）、磁盘读写与网络收发方向通道；
  Stage 2b 已把 Performance 改版为 GPUI 单设备页（选中设备主图 + swap/
  逐核心/GPU 引擎迷你图 + 电池功率/风扇温度 secondary 通道）；Stage 2c 已补
  分区面板与目录用量面板（纯投影，扫描/钻取交互 pill 未接）。
  分区面板与目录用量面板（纯投影，扫描/钻取交互 pill 未接）；Stage 2d 已补
  SMART 对话框（纯投影行 + 磁盘页入口按钮，门控与 GPUI 一致）。
  Stage 2e 已补 CPU 详情的包功率与 MSR 子区投影（只读，Ready 才有行）
  及 MSR 热状态 spec 行。
  Stage 2f 已完成 GPU 内存构成条：共享 `GpuVramComposition`/`GpuVramRow`
  保留专用、共享、Other 的实测 used/free 分段；桌面绘制按实测比例分配条带，
  终端与 snapshot 使用同一行投影的比例 cell bar，缺少任一内存 pair 时继续诚实
  隐藏卡片；离线回归覆盖完整 pair、零值、缺失 pair、Other 残差与 bar 宽度。
  实机视觉验收仍归 `RECV-0703`，不阻塞本条。目录扫描触发与钻取交互后来由
  Stage 7a 独立完成；
  Stage 3a 已完成 Services 页第一遍对齐（类型化状态行/周期成员标记、
  状态过滤器、详情行序与诊断行/依赖截断）。
  Stage 3b 已完成 Services 日志流（shell 所有的 composed-track 状态机：
  开流/快照填充/feed 过滤/1Hz follow 轮询，详情文本含日志区，控制条含
  Refresh/Follow/Pause/Level/Time；Copy/Export 未接）。
  Stage 4a 已完成 Startup 页第一遍对齐（GPUI 五列 census 文本行：状态/影响
  证据/来源/命令、shell 所有的状态过滤器与前端本地查询、降级来源说明、
  启动关键链时间线文本投影；图形瀑布与基线增量未接）。
  Stage 5a 已完成 Users 页第一遍对齐（GPUI 六列 census 文本行：会话/用户/
  席位/TTY/家族/登录时间、合并来源通知、Disconnect/Lock 唯一身份门控的
  确认链与操作反馈状态行；来源通知的重试按钮未接）。
  Stage 6a 已完成 System 页分区骨架（Dashboard/Hardware/Health 页签与
  前端本地分区状态、Hardware 分区 owner 系统信息分组文本、Health 分区
  复用系统健康投影；图形卡片/内存清单/复制 affordance 未接）。
  Stage 6b 已完成 System Dashboard 分区正文（进程/活跃告警计数行 + 四指标
  Latest/Peak owner 时间线读数文本，沿用 GPUI 历史卡标签与单位拼写；
  图形历史网格/窗口选择/指标分页未接）。
  Stage 7a 已完成目录用量扫描交互（挂载点扫描 pill、扫描中取消、
  条目钻取，全部经 shell 所有的目录用量效果车道；GPUI 扫描状态门控
  与钻取根拼接拼写一致）。
  Stage 7b 已完成来源通知重试按钮（Users 与 Startup 通知行，可重试类
  失败才出现 Refresh，经共享 shell 刷新车道定向刷新；不可重试类保留
  retry-after-change 策略行）。
  Stage 7c 已完成 Services 日志 Copy（可见行文本经平台剪贴板写出，
  Copied/NoData 类型化反馈行）。
  Stage 7d 已完成 Services 日志 Export（可见条目 pretty JSON 经诊断包
  文件运行时写出 `taskmanager-{name}-logs.json`，Nothing/Exporting/
  Exported/Failed 类型化通知行，drain 轮询完成态）。
  Stage 8 已完成 Startup 启动时间线图形条（GPUI 瀑布行：段名 + 按
  `fraction_of_total` 宽度条（最小 2px）+ 时长，untimed/collapsed 仍为
  文本行；基线增量无 baseline 源未接）。
  Stage 9a 已完成进程菜单动作组（结束进程树/Kill/Suspend/Resume 经
  shell 单一确认门，Copy 名称/PID/命令行经平台剪贴板 + 类型化反馈行）。
  Stage 9b 已完成进程菜单尾组（打开位置 RevealResource、在线搜索
  OpenUrl（空名类型化反馈）、Linux 信号组经能力门 + 冻结身份提交）。
  Stage 10 已完成 GPU 内存图（按设备键记录内存使用百分比历史，指标
  偏好聚合内存→专用→共享与 GPUI 同序，选中 GPU 紧凑图；无计数对不渲染）。
  Stage 11 已完成 System Dashboard 图形网格（1m/5m/15m/60m 窗口 pill +
  覆盖行 + 四指标历史画布，读数随窗口切换；统计选择/分页当时未接；
  事件中心/已保存视图面板随后在 Stage 16/18 完成，Dashboard 头部直达 action
  由 `b1b429f` 补齐）。
  Stage 12 已完成告警规则管理器（Alerts 面 Manage 入口、规则行：启停/
  严重度循环/删除、阈值±5、持续±5s、迟滞±1 步进、磁盘目标循环、
  默认规则新增，全部经 shell 托管规则编辑缝；规则导入/导出未接）。
  Stage 13 已完成覆盖声明诚实性审计（15 项特征由 Divergent 升级 Ported：
  服务日志流/库存状态/单元文件状态、RAPL 功率、GPU 枚举与内存读数、
  存储挂载审计、磁盘 IOPS/队列/延迟、电池与风扇清单、热区传感器、
  CPU 频率/缓存拓扑/异构核、换页吞吐速率——均有专用行/通道/面板面渲染）。
  Stage 14 已完成 Dashboard 指标窗口与统计选择（每页 2 指标的 owner
  分页规则、上一页/下一页 pill、每图 Latest/Peak 选择 pill；读数行
  随窗口收敛；事件中心/已保存视图面板随后在 Stage 16/18 完成，Dashboard
  头部直达 action 由 `b1b429f` 补齐）。
  Stage 15 已完成告警规则剪贴板导入/导出（导出经平台剪贴板、导入
  经 Merge/ReplaceExisting 合并，成功/失败反馈模板与 GPUI 逐字）。
  Stage 16 已完成告警事件中心（All/Active/Cleared 过滤、最新优先行、
  全部已读与清空，Alerts 面入口带未读计数；与 GPUI 面板同语义）。
  Stage 17 已完成 Applications 进程状态过滤 pill（All/Running/Sleeping/
  Stopped/Zombie/Other 六桶经 shell 所有的 `ProcessStatusFilter`，
  VM 暴露 key token；为已保存视图提供状态维度）。
  Stage 18 已完成已保存视图面板（内置三预设 + 自定义保存/应用/删除、
  状态过滤/排序/隐藏列恢复、剪贴板 JSON 导入导出、配置快照恢复
  与回写，Alerts 面入口）。Dashboard header follow-up（`b1b429f`）已将旧 GPUI
  `render_system_header` 的 Alert Rules / Event Center / Saved Views 三个直达入口
  接入共享 `DashboardDestination` / `SystemIntent`；GPUI/TUI 共用 action row 与
  owner panel route，并以 headless typed-route 回归锁定。Cargo/runtime/native
  仍待复验.
  Stage 19 已完成 Hardware 分区事实行（owner 分组之后追加 GPUI
  Device 额外事实/CPU 身份与时钟缓存/Memory 模块事实/Storage/
  Graphics 清单，GPUI 行序与拼写；图形 hero/tiles、SMBIOS 内存
  清单卡、NPU 清单行与复制 affordance 未接）。
  Stage 20 已完成 Startup 基线增量行（经 core `segment_deltas`
  的逐单元 ±ms 增量，基线缺席或单元无对照时不渲染；生产基线源
  与 GPUI 同为未接线的 opt-in 启动历史通道，共享
  boot-comparison client 待立项，不在此虚构数据）。
  Stage 21 已完成 Hardware 的 SMBIOS 内存清单行（shell 所有的
  请求会话 + owner 行投影，非 Ready 状态不渲染、授权走既有
  权限中心）、NPU 清单行（成功库存的身份/利用率/引擎/拆分内存
  行）与 Hardware 复制条（复制渲染正文）；`SmbiosMemorySlots` 与
  `NpuTelemetry` 升级 Ported，平台门 NSH 缺口基线 105→102。
  Stage 22 已完成系统页导出快照（当前快照 + 进程表经 app-host
  快照导出会话写出 `taskmanager-snapshot`，queued/busy/failed/
  success 类型化通知行与 drain 完成折叠；无会话或无快照时为
  类型化不可用）。头部动作审计：About/SystemAbout/Diagnostics
  已由全局菜单覆盖，图表 detach-to-window 为 GPUI 多窗能力，
  NSH 单根架构以模态图对话框覆盖查看面（分离窗口不移植）。
  Stage 23 已完成 Hardware 参数磁贴行（GPUI `build_tiles` 文本
  镜像：CPU 紧凑品牌 + 物理/逻辑核与基频、内存容量 + 模块类型
  或速度、存储总量、图形首卡 + 显存，四行常驻、缺失为诚实破折
  号；hero 卡为既有事实的图形排版，仍未接）。
  Stage 24 已完成 Hardware hero 身份行（GPUI hero 卡文本镜像：
  产品名/主机名标题、主机名·系统·内核副标题、虚拟化徽章行，
  置于正文之首；卡片图形几何仍未接，实机 capture 走单列
  `RECV-0703`）。
  Stage 25 已形式化 GPUI 0.3 离线回归矩阵（`NSH-0702`）：GPUI 侧
  scoped nextest（gpui/ui-contract/ui）1205/1205 全绿、NSH 115/115
  全绿，逐页 census 对照表写入 `crates/taskmanager-nsh/README.md`；
  本条保持 `OPEN`（standard 档环境项与实机 capture 仍单列）。
  Stage 26 已完成硬切换前审计（结论：不切换）：按 STANDARDS §8
  八问核查——平台中立代码 + GPUI host（本机仅 x86_64 实证，
  发布矩阵仍排除 NSH，packaging 已 stage-verified）、单一 owner
  与零伪造数据经守卫全绿、quick gate 全绿（standard 档未跑）；
  抽查修复一处真缺口（CpuInstructionFeatures 未渲染 → CPU 分区
  补指令集行），并与 FirmwareSecureBoot 一同升级 Ported（锁定
  断言齐备）；BatteryRemainingTimeEstimate/MemoryCompressionZswap
  已有专用行但无锁定测试，保持 Divergent 待补测。图形卡片几何、
  SUMMARY_ONLY 余项、standard 门禁与实机 capture 未闭环前 GPUI
  保持发布面（ADR-065）。
  Stage 27 已补齐审计遗留的锁定测试并升级声明：
  BatteryRemainingTimeEstimate（time_to_full/time_to_empty 行随
  类型化观测出现/消失）与 MemoryCompressionZswap（压缩比与
  zswap 开关行随观测出现/消失）由 Divergent 升级 Ported；
  `perf::{dynamic,memory}` 模块为测试可见性放宽至 pub(crate)。
  Stage 28 已完成设置面对照审计：GPUI settings 十四个分区
  （appearance/fonts/density/ui_size/rendering/history/
  notifications/privilege_center/refresh/shortcuts/devices/
  graphs/units/zero_values）的每一轴在 NSH 都有对应开关或循环
  并经同一 config 快照持久化；新增完整性 census 测试逐轴锁定
  （布尔翻转 + token 循环 + 安静时段），快捷键图例由 owner
  `command_help` 行覆盖。形态差异仅呈现形式（全页表单 vs
  文本条），事实与 token 一致。
  Stage 29 已完成对话框/菜单面审计：GPUI 十一类窗口面
  （Settings/Help/SystemAbout/About/FirstRun/RunTask/
  DiagnosticBundle/ServiceDetails/DiskSmart/DashboardPanel/
  ProcessAffinity）在 NSH LocalBar 均有对应面；审计发现真缺口
  并已补齐——Applications 列可见性下拉（Choose columns）：
  十六列逐列开关经 config 快照持久化（GPUI dropdown 文本镜像，
  身份列不可隐藏、Swap 策略隐藏时禁用，session 双重门控）。
  Stage 30 已完成 Hardware 图形卡片渲染：桥梁侧结构化
  `HardwareView`（hero 块 + 参数磁贴行 + 分区卡片组，GPUI 页序）
  驱动根视图卡片块渲染，文本正文由同一结构 flatten 以保持复制/
  导出与卡片一致；实机视觉对比仍单列 `RECV-0703`，不阻塞本条。
  Stage 31 已运行 standard 门禁并如实记录（`NSH-0702`）：115 档
  中 114 PASS、SKIP 为已退役探针与无 capture 收据的 presentation
  项，唯一 FAIL 为 `ui-route`——UI 边界自基线 `ff8ddf` 变更后
  要求 `--with-gui` 四前端交互验收（240m 驱动，属既定环境项，
  非 NSH 回归），fail-fast 位于末档故全档实际执行完毕。本条与
  `NSH-0702` 保持 `OPEN` 至该验收跑通（或所有者将其改判 manual）。
  Stage 32 已完成 SUMMARY_ONLY 余项抽查收口：抽查
  StorageTrimDiscardSupport/MemoryChannelSymmetry/
  CpuThermalBoostStatus/ProcessFreezeThawControl/
  DirtyWritebackFlow/UserServiceAggregation/PowerProfilesDaemon
  七项——NSH 均无专用渲染面，GPUI 同为 summary 级声明（无 core
  事实或同级未交付），声明诚实、无廉价升级项；余项属共享
  vocabulary 缺口而非 NSH 独有遗漏，逐项交付须各自专用面 +
  锁定测试独立立项，不在本追赶线内虚报 Ported。
  Stage 33 已完成第二批抽查升级：ThermalThrottleEvents（CPU
  详情热节流行随 package/core 计数观测）与 GpuThrottleReasons
  （GPU 详情节流原因行随类型化观测）补锁定测试；前者由
  Divergent 升级 Ported（GPUI 同级为 reference 渲染面），后者由
  Unsupported 修正为 Divergent summary 级（与 GPUI 声明层级
  一致，行已渲染）；平台门 NSH 缺口基线 102→99。
  Stage 34 已完成第三批抽查升级：CpuCStateAnalysis（CPU 详情
  空闲状态行随类型化 residency 观测，与 GPUI 同一 owner 摘要）、
  ServiceFailureDiagnosis（服务详情 result/exit 诊断行）、
  ServiceRestartChurn（restart_count 行）补锁定测试并由
  Divergent 升级 Ported（三项 GPUI 同为 reference 渲染面）。
  NetworkRollingBandwidth/MultiFormatExport/ProcessWakeupFrequency
  本批未达升级门槛（渲染深度或事实面不足），保持声明待后续。
  Stage 35 已完成第四批抽查升级：ServiceTimerSchedule（next
  trigger 行）、ServiceSocketActivation（triggered_by 套接字行）
  补锁定测试并升级 Ported；ProcessEfficiencyMode 补齐菜单项
  （经 shell batch 门，单选直提不 arm 确认，锁定测试断言该语义）
  并升级 Ported。
  Stage 36 已完成第五批抽查升级：PsiMultiWindowTelemetry（CPU
  详情 some/full 多窗口 PSI 行）、PressureLoadAverageNormalized
  （归一化负载行）、CpuInterruptAffinityBalance（中断行）补
  锁定测试并由 Divergent 升级 Ported（三项 GPUI 同为 reference
  渲染面，同一 owner 摘要）。
  Stage 37 已完成第六批抽查升级：PressureSaturationGrade 与
  MemoryThrashingHealthScore 由 Hardware 设备区既有健康分数行
  覆盖（同一 owner 摘要含饱和等级与 MemoryFullStall 扣分）；
  补锁定测试（种子化内存 full-stall 压力断言扣分种类与正文
  逐字摘要）并升级 Ported。PressureDStateRatio/
  VirtualMemoryFsCapacity/RaidPoolTopology/NetworkRollingBandwidth/
  MultiFormatExport 本批查无 NSH 专用行，保持声明待后续。
  Stage 38 已完成第七批抽查升级：ServiceCgroupResourceLimits
  （服务详情 cgroup 内存上限行，current/max owner 格式）与
  StorageTopAccessedFiles（目录用量面板 Top 条目行，owner 尺寸
  格式断言强化既有测试）补锁定测试并升级 Ported。
  StorageIoStallDiagnosis/StorageSpaceDepletionCountdown 本批
  查无专用行，保持声明待后续。
  Stage 39 已完成批量历史导出面：shell 组合轨在 batch 会话状态
  中保留已接受的终态结果（owner 权威），NSH drain 后按 request
  id 恰好一次折叠进有界 ProcessBatchHistory（core owner），呈现
  GPUI 同款本地化回执并刷新进程页；Applications 操作条新增
  批量历史复制按钮（JSON 序列化经剪贴板，typed 失败行回显），
  MultiFormatExport 补锁定测试（回执拼写、导出载荷与 owner
  序列化逐字一致）并升级 Ported。NetworkRollingBandwidth 本批
  查无 GPUI/NSH 滚动窗口渲染面，保持声明待后续。
  Stage 40 已完成第八批抽查升级：DiskReadOnlyFailureAlert（System
  健康面只读文件系统行，seed_shell_health 夹具锁定挂载点/类型/
  状态标签）与 PressureNativeAlertIntegration（新增桌面通知
  drain：shell typed 队列经平台原生通知端口以 GPUI 同款
  severity 前缀标题投递，demo 无平台仍排空队列；即时 CPU 规则
  触发后队列被 NSH 消费的锁定测试）补锁定测试并升级 Ported。
  ProcessOwnerCredentials/ProcessCoreDump/ProcessIoPriority/
  ProcessTrimWorkingSet/ProcessFreezeThawControl/ServiceStateMachine/
  ProcessCustomLabel/ProcessAutoRestartRule/CpuThermalBoostStatus/
  GlobalFdPoolCapacity（NSH 仅逐进程 open-files 饱和行，非系统
  级 FD 池）/HardwareTopologyTree（仅拓扑汇总行，非 socket→NUMA
  →core→thread 树）等本批查无专用渲染面，保持声明待后续。
  Stage 41 已完成第九批抽查升级：DiskDeviceTopology（存储面
  设备行与分区面板行同源投影，种子化磁盘锁定设备身份行 +
  分区设备/挂载点/类型行）补锁定测试并升级 Ported。本批另查
  OomImminentWarning（无系统级预警面，仅 health-score 扣分行）、
  ThreadSchedulingNiceAffinity（NSH 仅逐进程 Nice 列，非逐线程
  控制面）、ThreadZombieDetection（NSH 仅进程级 zombie 状态
  过滤，非逐线程诊断面），及 smaps/memfd/epoll/futex/TLS/
  allocator 等 token 均无渲染痕迹；SUMMARY_ONLY 余项（约 110
  项）经各批抽查均无 NSH 专用渲染面，保持诚实声明，待逐项
  交付而非批量升级。
  Stage 42 已完成第十批抽查升级：ProcessOwnerCredentials
  （Applications 表 User 列与属性 Overview User 字段均读 canonical
  owner 元数据，缺失为诚实破折号；种子化 opaque owner 锁定
  双面渲染）补锁定测试并升级 Ported。ProcessCgroupResourceLimiting
  （需 cgroup v2 限额配置面）、UserServiceAggregation（投影无
  scope 字段）、EnterprisePrivacyRedaction（无历史合规面）、
  MemoryDirtyPagePressure（无 owner 计算面）本批查无可绑定
  渲染，保持声明待后续。
  Stage 43 已完成内存通道填充判定面：Hardware 内存清单在
  owner 槽位行（locator 即 ChannelA/ChannelB 分配）之后，
  按已填充模块的 Channel* locator 前缀派生通道判定行
  （distinct 通道计数与列表；无通道标识符时诚实缺席、绝不
  编造），新增 system.memory_channels 双语词条；种子化清单
  锁定双通道判定与双 locator 行，MemoryChannelSymmetry
  升级 Ported。
  Stage 44 已刷新 NSH-0702 回归矩阵证据：GPUI scoped 批次
  于 0.3 线上重跑仍 1205/1205 全绿（无漂移），NSH census
  134/134；NSH README 快照计数与模块图同步到当前模块面
  （batch_history/notifications/hardware_view 等）。
  Stage 45 已完成 GPU 节流原因声明升级：Performance GPU 详情
  的 gpu.throttling 专用行（owner throttle-reason 文本、无原因
  时整行缺席、绝不编造）及 Stage 33 既有锁定测试（有原因/
  无原因双面）齐备，GpuThrottleReasons 由 Divergent 升级
  Ported（GPUI 参考面同为 Reference）。DirtyWritebackFlow/
  StorageIoStallDiagnosis/HeterogeneousInterconnectArchitecture/
  OffCpuBlockingAnalysis 本批查无 owner 数据面，保持声明。
  Stage 46 已补齐优先级变更动作面：复核发现 ProcessPriorityMapping
  既有 Ported 声明仅由渲染面支撑（Nice 列/调度策略），而规格
  含 typed priority-change action；Applications 操作条新增
  High/Normal/Low 三档按钮（core PriorityTier::ALL 顺序与词条，
  经同一 shell batch gate 单行立即提交不 arm 确认门），census
  测试扩展断言，声明自此两面齐备。
  Stage 47 已审计既有 Ported 声明的规格完整性并修正一处过宽
  声明：ProcessSchedulerPolicy 规格含 typed policy-change
  action，但 owner 无调度策略变更 API（shell process_requests
  与 GPUI 参考面均仅渲染 SchedPolicy 字段），NSH 既有 Ported
  仅由渲染半面支撑，现降级 Divergent 待 owner 动作面落地
  后重新升级（平台门基线 99 不变）。同批复核 ProcessAffinityMask
  （亲和性读写动作齐备）、ProcessTreeKill、ProcessLogicalPhysicalIo
  声明与规格相符，保持不变。
  Stage 48 已补齐服务生命周期动作面：复核发现 ServiceLifecycleControl
  既有 Ported 声明下 NSH 服务栏仅提供 Stop/Restart，而规格要求
  start/stop/restart 加 enable/disable 五动作；现按 GPUI 顺序补
  Start/Enable/Disable 按钮（经同一 shell 确认门，overlay 新增
  start/enable 专属双语确认词条，此前误用 stop 文案）、抽
  service_control_button helper 至 bars/service_details.rs，
  新增锁定测试断言三动作各自 arm 专属标题，声明自此五面齐备。
  Stage 49 已完成两阶段终止声明审计与通知状态面锁定：
  ProcessTwoPhaseTermination 规格含 bounded-timeout 后升级
  SIGKILL，但已核 Linux 平台 End 仅单次 SIGTERM（其
  finish_with_escalation 系权限升级而非终止升级），Windows/
  macOS 未见等待后升级实现，owner 两阶段语义不存在，声明
  由 Ported 降级 Divergent 待平台面落地（基线 99 不变，GPUI
  Reference 同为渲染侧声明）。同时锁定 PressureNativeAlertIntegration
  后半句：投递禁用时即时 CPU 规则仍触发告警、队列为空且
  Alerts 面行可见（136 测）。SandboxEnvironmentDetection
  渲染面（properties 沙箱指标+详情摘要）复核相符。
  Stage 50 已完成 Ported 声明规格审计收口：全部 Ported 特征
  规格经动作半句与第二分句双扫复核，Stage 46–49 三处修正
  （优先级动作补齐、调度策略与两阶段终止降级）之外余项均
  相符；BatteryPowerInventory 补双面锁定测试（capacity/power/
  voltage/cycles/health 五字段 typed 观察跟随 + 未观察缺席），
  ProcessCompoundFilter 限定符语法由 shell 共享解析器权威
  拥有、MemoryBreakdownRssPss 派生共享列在册，审计闭环。
  Stage 51 已完成 NUMA 内存分布面：CPU 详情新增逐包
  NUMA 行（主节点本地内存容量 + 命中率，owner quantity/
  percent 格式，未观察不渲染、主节点缺失回退包标识），
  新增 cpu.numa_* 双语词条；锁定测试断言夹具双行与清空后
  缺席，NumaMemoryDistribution 由 Unsupported 升级 Ported
  （GPUI 参考面该项仍 Unsupported，NSH 超出参考面交付），
  平台门 NSH 缺口基线 99→96 并同步 pinned Unsupported 集。
  Stage 52 已完成历史百分位聚合面：Dashboard 读数行在
  Latest/Peak 之外新增 P50/P90/P99（对共享 TimelineSeries
  samples 的 nearest-rank 纯折叠，空序列为 typed 不可用），
  新增 dashboard.p50/p90/p99 双语词条；锁定测试从同一
  samples 独立计算 P50 并断言渲染，TelemetryPercentileAggregation
  由 Unsupported 升级 Ported（GPUI 参考面仍 Unsupported），
  平台门基线 96→93 并同步 pinned 集。
  Stage 53 已完成逐进程 GPU 归因声明升级：复核发现 properties
  GPU facet 早已双面渲染（逐设备 utilization + VRAM 内存归因、
  逐引擎 usage + 累计时间）且 census 测试以夹具行锁定
  （VRAM:/render 38% 8.0s/video 0% 1.5s），渲染与证据齐备，
  ProcessGpuAttribution 由 Unsupported 升级 Ported（GPUI
  参考面仍 Unsupported），平台门基线 93→90 并同步 pinned 集。
  ListeningPortTopology/UnresponsiveAppDetection 本批查无
  可绑定渲染面（监听拓扑无专用行、响应性投影无进程标记），
  保持声明。
  Stage 54 已完成 Ported 字段级审计并修正 NUMA 键控：
  全部 Ported 规格反引号字段与 NSH 源码存在性双扫，仅
  NumaMemoryDistribution 的 numa_node_ids 与
  ThermalThrottleEvents 的 count 字段未在 NSH 出现——后者
  由 owner 汇总函数消费（Stage 33 锁定）属正常绑定；前者
  为真缺口：多节点包（SNC/NPS）的行现按全部节点标识键控
  （容量仍为包总计，绝不编造逐节点拆分），测试断言
  "0, 1" 键控行。
  Stage 55 已完成剩余池发掘扫描收口：对 Divergent/Unsupported
  余项做第三轮系统扫描（owner 数据 token、规格字段存在性、
  平台语义核查三法并用），MemoryLeakTrend（无 owner 趋势规则，
  前端自创阈值属错层）、ListeningPortTopology（无系统级套接字
  聚合投影）、ThreadContextSwitchRates（ProcessThreadInfo 无
  上下文切换计数）、NpuInferenceTelemetry（NpuDevice 无队列/
  延迟字段）、UseBottleneckAttribution（无 owner USE 计算）等
  均无可绑定数据面，声明维持；特征计数定格 80 Ported /115
  Divergent /30 Unsupported，README 已知差距段与矩阵快照
  同步刷新（NSH 139/139）。
  Stage 56 已完成内存泄漏趋势跨层交付（首个 owner 规则新建
  项）：shell presentation 新增 memory_leak_trend_summary
  纯规则（首末三分之一均值相对差 ≥5% 判增长/下降，否则平稳；
  <6 有限样本无趋势行、绝不编造），NSH 属性面绑定趋势行
  （proc_insights.memory_trend 双语词条组）；shell 与 NSH
  双层锁定测试（上升/下降/平稳/稀疏/NaN 过滤），
  MemoryLeakTrend 由 Unsupported 升级 Ported（GPUI 参考面
  仍 Unsupported），平台门基线 90→87 并同步 pinned 集。
  Stage 57 已完成逐线程上下文切换跨层交付：
  ProcessThreadInfo 新增 voluntary/involuntary 累计计数
  （serde 默认缺省=typed 缺席），Linux provider 从任务
  status 文件填充（解析器锁定测试），NSH threads facet
  行尾渲染 vol/invol 计数（单侧缺失为共享破折号，双语
  proc_insights.ctx_switches 词条）；ThreadContextSwitchRates
  由 Unsupported 升级 Ported（GPUI 参考面仍 Unsupported），
  基线 87→84 并同步 pinned 集。注：计数为累计值而非速率
  （速率需采样区间折算，留待 shell 历史折叠层）。
  Stage 58 已完成套接字队列深度跨层交付：
  ProcessConnection 新增 send/recv queue 字节字段（手动
  wire 同款条件序列化、旧载荷缺省缺席），Linux provider
  从 socket 表 tx/rx 列填充（解析器锁定测试含畸形列形），
  NSH 连接行渲染 queue send/recv（单侧缺失破折号，双语
  proc_insights.queue_backlog 词条）；SocketQueueBacklog
  由 Unsupported 升级 Ported（GPUI 参考面仍 Unsupported），
  基线 84→81 并同步 pinned 集。顺带补齐 Stage 57 漏检的
  iced 三处 ProcessThreadInfo 字面量。
  Stage 59 已完成 USE 瓶颈归因跨层交付（第三个 owner 规则
  新建项）：shell presentation 新增 use_bottleneck_summary
  纯规则（PSI some avg10 最高资源命名瓶颈，cpu→memory→io
  破平，无观察为 None 不编造），NSH 健康面绑定归因行
  （system.use_bottleneck 双语词条）；shell 与 NSH 双层
  锁定测试，UseBottleneckAttribution 由 Unsupported 升级
  Ported（GPUI 参考面仍 Unsupported），基线 81→78 并同步
  pinned 集。
  Stage 60 已完成监听端口拓扑跨层交付：core 新增
  ListeningSocket typed fact 与 SystemSnapshot.listening_sockets
  字段（由 network observation 携带，旧 payload serde default
  空清单），Linux network domain collector 从
  /proc/net/{tcp,tcp6,udp,udp6} 解析 TCP listener 与 bound UDP
  并按 socket inode 扫描 /proc/<pid>/fd 归属进程（无归属诚实
  pid None，256 上限确定性排序），NSH 网络详情追加监听端口行
  （归属 pid/名称、双 pid 同端口冲突标注，双语词条
  net.listening_ports/net.port_conflict）；Linux 假 proc 树锁定
  测试与 NSH demo fixture 渲染测试，ListeningPortTopology 由
  Unsupported 升级 Ported（GPUI 参考面仍 Unsupported），基线
  78→75 并同步 pinned 集。
  Stage 61 已完成 Unix 套接字对端拓扑交付：NSH 网络 facet 在
  常规连接行之外追加本地套接字拓扑段（proc_insights.unix_sockets
  双语词条），按 listener/connected 状态渲染路径或 inode
  （provider_key 无数字 inode 时破折号），数据面即已交付的
  ProcessNetworkSnapshot 本地连接行（Linux /proc/net/unix +
  fd inode 过滤）；UdsPeerTopology 由 Unsupported 升级 Ported
  （GPUI 参考面仍 Unsupported），基线 75→72 并同步 pinned 集。
  Stage 62 已完成 VMA 内存映射 facet 跨层交付（新增第八 facet）：
  core 新增 MemoryRegion/ProcessMemoryMaps typed fact（512 上限、
  truncated_count、is_shared_memory 判定），application 新增
  MemoryMaps facet 事件/请求端口（绑定既有 memory.vma-map
  capability）、投影与终局物化、platform-runtime lane/spawn/
  binding 接线，Linux provider 从 /proc/<pid>/maps 解析并按
  start_token 锁定身份（假 proc 树锁定测试含畸形行过滤），
  NSH/GPUI/Iced/Bevy 四前端各有诚实 facet 渲染（NSH 同步
  8/8 census）；MemoryVmaMap 由 Unsupported 升级 Ported，
  基线 72→69 并同步 pinned 集。顺带清除 bridge.rs 的
  ProcessBatchAction 跨 crate pub use 转发（Stage 39 遗留，
  重导出门禁）与 Iced 选择器计数。
  Stage 63 已完成 SysV 共享内存系统清单跨层交付：core 新增
  SysvShmSegment typed fact（kernel pid 0 诚实 None）与
  SystemSnapshot.sysv_shm_segments 字段（memory observation
  携带，旧 payload serde default 空），Linux memory domain
  collector 解析 /proc/sysvipc/shm（256 上限按 id 排序，Stale
  携带上次清单），NSH 内存详情追加共享内存段行（大小/连接数/
  属主 pid，双语词条）；Linux 解析锁定测试与 NSH demo 渲染
  测试，SharedMemorySegments 由 Unsupported 升级 Ported
  （GPUI 参考面仍 Unsupported），基线 69→66 并同步 pinned 集。
  Stage 64 已完成 GPU 详情面审计升级（声明审计）：NSH GPU
  详情页已渲染逐引擎利用率（含 VideoDecode/VideoEncode  codec
  引擎）、核心温度、功耗、核心时钟、驱动/VBIOS 与
  OpenGL/Vulkan 运行时版本六面，逐项核对语义规格后将
  GpuEngineUtilization/GpuTemperatureReadout/GpuPowerDraw/
  GpuCoreClockFrequency/GpuCodecUtilization/GpuFirmwareApiRuntime
  六项由 Unsupported 升级 Ported（GPUI 参考面仍 Unsupported），
  基线 66→48 并同步 pinned 集；新增详情锁定测试覆盖温度/
  时钟/VBIOS/API 行与种子注入的功耗与逐引擎行（测试拆入
  bridge_detail_tests.rs）。
  Stage 65 已完成 GPU 客户端清单跨层交付：core 新增
  GpuClientProcess typed fact（pid/comm/渲染设备/client-id/
  fdinfo 显存，读不到诚实 None）与 SystemSnapshot.gpu_clients
  字段（GPU observation 携带，旧 payload serde default 空），
  Linux GPU domain collector 扫描 /proc/*/fd 的 /dev/dri/* 设备
  fd 并解析 fdinfo（drm-client-id 与 drm-vram-memory/drm-memory/
  drm-gtt-memory 优先序，256 上限确定性排序，Stale 携带上次
  清单），NSH GPU 详情追加客户端行（首适配器承载、行带设备
  节点，双语词条 gpu.clients）；假 proc 树锁定测试与 NSH demo
  渲染测试，GpuProcessClients 由 Unsupported 升级 Ported
  （GPUI 参考面仍 Unsupported），基线 48→45 并同步 pinned 集。
  Stage 66 已完成进程生命周期追踪跨层交付：shell presentation
  新增纯差分规则 process_lifecycle_events（按 pid+start-token
  身份判定 started/exited/exec，pid 复用同刻报 exit+start，
  同 token 改名报 exec，无 token 时按 pid+name 诚实差分），
  store 在每次进程快照替换前派生并保留 256 条有界追踪
  （live fold 与 fixture seed 双通道同走该派生），NSH 事件面在
  告警行之后追加追踪行（trace.* 双语词条，分区各自预算）；
  shell 差分单元测试与 NSH 事件面锁定测试，
  ProcessEventTrace 由 Unsupported 升级 Ported
  （GPUI 参考面仍 Unsupported），基线 45→42 并同步 pinned 集。
  Stage 67 已完成 GPU reset 计数清单跨层交付：core 新增
  GpuResetReadout typed fact（设备/来源/计数原样，驱动不暴露
  计数器时无行不编造 0）与 SystemSnapshot.gpu_resets 字段
  （GPU observation 携带，serde default 空），Linux GPU domain
  collector 扫描 /sys/class/drm/card<N>/device 的 reset_count/
  gpu_reset_count/engine_reset_count 与 i915 error 文件
  Reset count 行（连接器目录跳过，64 上限确定性排序），NSH
  GPU 详情追加 reset 行（gpu.resets 双语词条）；假 sysfs 树
  锁定测试与 NSH demo 渲染测试，GpuResetTdrLogs 由 Unsupported
  升级 Ported（GPUI 参考面仍 Unsupported），基线 42→39 并
  同步 pinned 集。
  Stage 68–89 继续按同一自底向上节奏交付，二十二个阶段各自独立提交推送
  （`611a7775` 起至 `9d32ed4b`）：GPU PCIe 链路读数与降级判定、OOM 预警、
  dirty/writeback 流量、全局 FD 池、D 状态计数与占比、虚拟文件系统 backing
  分类、服务状态机/EPP/拓扑树/滚动带宽审计升级、逐设备 TRIM、SysV 与 POSIX
  消息队列、内存规整停顿与 THP 缺页、命名信号量、内核文件锁、IPC 缓冲饱和
  判定、MAC 标签审计升级、僵尸线程判定、句柄泄漏趋势、off-CPU 阻塞分解、
  memfd seals 解码。其中 Stage 80–89 均为 Divergent→Ported 升级或新事实交付。
  **基线记账更正**：Stage 69–79 每阶段把平台门 NSH `Missing` 基线下调三格
  直至 0，但这些阶段全是 `Divergent`→`Ported` 升级——`Divergent` 折叠为
  `Partial`、从不产生 `Missing` 单元，NSH 的十二个 `Unsupported` 声明自
  Stage 68 起从未减少（十二特性 × 三平台 = 36 单元）。基线因此被错误记到 0，
  NSH 自己的门禁测试自 Stage 69 起一直以
  `MissingCeilingExceeded { counted: 36, ceiling: 0 }` 失败；`ef3235c7` 把
  基线恢复为实况 36 并在注释与 NSH README 写明“只有真正交付
  `Unsupported` 声明才能下调该基线”。覆盖声明的实况为 225 特性中
  120 `Ported` / 93 `Divergent` / 12 `Unsupported`。
  Stage 74 新增的 tmpfs fixture 条目遗漏了三处计数断言与三处 capture marker
  的 `== 3` 判定（后者使 storage-health / sensor-center 抓拍场景永不 ready），
  `6007a4f7` 一并修正。`2b60f397` 把 NSH bridge 四处内联 owner 路径改为
  模块边界 `use`（inline-path 门禁由 FAIL 转 PASS）。
  尚未完成：
  对话框、菜单、设置面的呈现形式逐项对比（事实面已审计闭环，
  Stage 28/29），以及硬切换执行的前置项（standard 门禁、实机
  目检、SUMMARY_ONLY 余项）。
- **范围**：自底向上逐页复刻 GPUI 的 pure projection（行序、门控、拼写、缺失
  语义）后再接渲染；每完成一个阶段独立提交推送；验收证据以离线/headless
  census 测试为准，实机目检单列 `manual.md` 的 `RECV-0703`，不作为本条或窗口
  关闭的前置。
- **验收依据**：每一页的 GPUI pure builder（caption/stats/vital/footer）在 NSH
  census 测试中有对应断言；未渲染的面在 `feature_coverage.rs` 保持
  `Divergent`/`Unsupported` 诚实声明，渲染后才升级；NSH 测试全绿且 quick gate
  该阶段 scoped 子集干净。
- **明确不做**：不 fork 词典、design token 或图标语义（ADR-063 单一权威）；不让
  NSH 直读 OS 源；全部页面 parity 完成前不做 GPUI→NSH 硬切换、不进 release
  matrix（ADR-065）。

### NSH-0702 `OPEN` [line: mainline] [version: 0.7.0] [kind: test] [target: gpui]：GPUI 0.3 发布面全页离线回归矩阵
- 波次：0.7.0 GPUI 0.3 迁移收口
- **当前 0.7.0 非图形验收**：统一使用 `cargo nextest run --locked -j 4`，对三包
  `taskmanager-nsh-surface`、`taskmanager-nsh`、`taskmanager-nsh-tui` 合跑全部用例；
  不要求桌面会话或硬件通道。已提交的 `37ff7eb` 为 295/295，`4cf069d` 为 319/319。
  `547c5637` 的默认分类树、服务日志、Events、只读 SMART 和列选择的合跑为 339/339；
  原 GPUI/UI 参考包 1205/1205，共享 shell/application 751/751，依赖边界
  专项 20/20，NSH/CLI/共享 owner 严格 Clippy 无警告。两个实际二进制在无图形环境
  对默认，以及 0×0、1×1、40×12、80×24、100×30、175×48 的同一演示快照逐字节一致。
- **可单独复验的行为**：服务／流定向 31/31（共享 owner 定向另 4/4），
  `service_inspector_dispatches_only_its_read_ports_and_rejects_old_openings` 用实际
  fake app-host 请求链区分加载、空结果、失败、上次保留和旧开窗；事件中心定向 8/8，
  `event_center_clear_rechecks_the_rendered_batch_and_the_specific_review` 锁定批次与确认；
  SMART 定向 10/10，`generation_replacement_invalidates_the_panel_and_old_choices`
  防止设备代际误指；列选择定向 3/3。仅演示数据 PTY 验证分类行无 PID 操作、窄屏
  拒绝不完整的清除确认，以及 `q` / Ctrl+C 恢复终端。没有据此宣称外发信号恢复、
  原生桌面、真实 SMART、系统剪贴板或真实服务日志已验证。
- **共享数据与命令的非图形复验**：`9c627897` 的三包 NSH 347/347，原 GPUI/UI 参考包
  1205/1205，架构 20/20，数据/配置/CLI 等 owner（剔除只因本地环境无法执行的四项）1537/1537，严格 Clippy 通过。实际命令协议可以重跑：
  `cargo build --locked -j 4 -p taskmanager-nsh -p taskmanager-nsh-tui`，
  `python3 scripts/quality/verify_nsh_cli_protocol.py`；默认不启动窗口、不给系统执行
  动作，在隔离配置目录对齐两程序字节快照、帮助、尺寸及不可解参数失败（退出 2）。
  该提交的 POSIX `--pty` 只验证演示的键盘退出，不代表原生桌面恢复。
- **共享事实边界**：一次性日志快照与增量流各自保留有界窗（修前两条回归证实同
  位置新快照被吞及合成游标误传；修后 12/12）；在完整历史上先判真实断点再限点
  （修前分别漏断和伪断，owner 定向 19/19），成功但为空的旧范围仍保有读取时间
  来源。待确认背后的命令和不匹配确认不再进入（修前 5 条复现，修后 9/9）；真
  异步状态更新和明确取消保留。排序/预设通过同一持久化发布，隔离目录冷启与旧 token
  定向 29/29；配置/bak 的 Unix 原子替换用私密权限，定向 ConfigStore/Runtime 23/23。
- **非图形行为闭环**：
  - 配置以每次编辑前后值形成字段补丁；同一客户端还没看到发布时，A→B→A 仍逐次保存，
    不覆盖其他客户端的不同字段。文件缺失时以最后一份已接受的配置为起点，不拿未被接受的草稿补全。
    定向 38/38，覆盖隔离配置重启、不变更、队列拒绝与写入失败。
  - 服务日志一次性文本与结构化增量各自记住最后成功和失败；未供当前画面的成功不能
    擦除陈旧数据的告警。两个相反方向的假请求先失败，修后 owner 与共享画面定向 24/24。
    应用历史同范围失败、跨范围失败、上次成功为空三个用例修前均可复现，修后定向 15/15；
    失败原因与实际保留范围同时可见，成功重试清掉失败。
  - 检查器占用时拒绝旧页面的导航、搜索、选中、手动刷新和系统卡片请求；保留筛选词、
    后端完成及明确的面板换页。补了假服务端口的刷新计数、Settings 后的进程命令，以及
    SMART 命令只在当前 Performance 页面能开启确认的测试；两项确认缺口修前 0/2，修后 2/2。
    测试不派发真实进程控制、日志请求或磁盘自检。
  - 终端可选的 POSIX `--pty` 用私有演示子进程分别验证 `q` / Ctrl+C（退出 0）
    和 SIGTERM（退出 143）。确认备用屏幕、鼠标、焦点、粘贴模式都关闭，且 termios 完全恢复。
    不保证 SIGKILL、进程崩溃、事件循环长期阻塞，或未实测宿主的恢复。
- **`2cdad7ee` 离线合跑**：NSH 363/363（终端包 32/32），原 GPUI/UI 参考包 1205/1205，
  架构 20/20；共享 owner 1542/1542（四个宿主用例未纳入）。NSH/CLI/共享 owner 严格
  Clippy 通过。`bash scripts/quality/production-config-check.sh nsh nsh-tui` 编译两
  个生产配置；无显示会话运行 `python3 scripts/quality/verify_nsh_cli_protocol.py`
  及 `--pty` 均通过。生产编译不是实机画面签收。
- **0.6.2 工作流续补**：已保存视图 22/22（含桌面 Core 与终端实际入口），列选择/顺序
  32/32（含两宿主控件、配置 owner、冷启）；分区 10/10，终端共用正文可滚至第七个挂载，
  Health 不再把父盘合计当子卷空间。旧 JSON 往返仍保存首选排序，即使当前画面临时按可见列排序。
  私有演示 PTY 验证了 Settings→F4、保存、F6 取消和多行粘贴导入、导出不可用时的真实回执及退出恢复；
  它不读写系统剪贴板。
  服务/启动项/用户和进程动作的 owner/NSH 定向 56/56：相关成功刷新一次，
  应用页显示相关进程回执；成功或拒绝不被排队提示覆盖，刷新成空表也保留相关回执。
  旧目标、错误动作或失败不触发该自动刷新。
  见 `bridge_saved_views_tests.rs`、`columns_picker_tests.rs`、
  `bridge_partition_projection_tests.rs`、`bridge_inventory_receipts_tests.rs`，
  以及桌面 Core/终端 TestBackend 的对应入口回归。
- **宿主条件单列**：此前 owner 范围（只预先排除两条实时采集测试）实际为 1537 通过、2 失败；
  未改动的 `probe_endpoint_with_mock_daemon` 与 `daemon_subscription_worker_streaming_test`
  均在调用应用逻辑前被本环境 `UnixListener::bind` 拒绝（EPERM）。两项仍保留，
  不是此处可执行范围通过的含义。原 `ea0ed7a` 在同类受限环境已复现 L1 不可见和
  `live_export_diagnostic_bundle_writes_valid_json`、`live_json_snapshot_collects_valid_typed_json`
  两个真实采集失败，不删改门禁；需实机的情况使用同一 [RECV-0703](manual.md)，
  不能用演示或无头帧签收。
- **背景**：GPUI 发布面已迁至 GPUI Kit 0.13 / `gpui-pre` 0.3.16（Stage 0），三处
  窗口打开站点已改为 spawned async task；后续 NSH 各阶段都会触碰共享投影与
  图表面，需要一条在 0.3 线上可重复的全页回归证据链，防止迁移回退或共享面漂移。
  Stage 25 已形式化矩阵：GPUI scoped nextest 1205/1205 全绿（2026-12-11
  离线运行）、NSH 同 fixture census 115/115 全绿、逐页对照表落
  `crates/taskmanager-nsh/README.md`；本条保持 `OPEN` 至 standard 档
  环境项记录闭环（实机 capture 仍走 `RECV-0703`）。
  Stage 31 已跑 standard 全档：114/115 PASS（SKIP 为退役探针与无
  收据项），唯一 FAIL `ui-route` 要求 `--with-gui` 四前端交互验收
  （既定环境项）；本条保持 `OPEN` 至该验收执行或所有者改判。
  Stage 39 批量历史导出面补锁定测试后 NSH census 129/129 全绿，
  矩阵证据链继续累积；Stage 40 两条升级后 131/131 全绿；
  Stage 41 分区拓扑升级后 132/132 全绿；
  Stage 42 所有者凭据升级后 133/133 全绿；
  Stage 43 内存通道判定升级后 134/134 全绿；
  Stage 44 矩阵重验：GPUI scoped 1205/1205、NSH 134/134；
  Stage 45 GPU 节流原因升级后仍 134/134 全绿；
  Stage 46 优先级动作补齐后仍 134/134 全绿；
  Stage 47 调度策略声明审计修正后仍 134/134、ui-contract
  207/207 全绿；
  Stage 48 服务生命周期动作补齐后 135/135 全绿；
  Stage 49 两阶段终止审计修正 + 通知状态面锁定后 136/136
  全绿；
  Stage 50 声明审计收口（电池 inventory 锁定）后 137/137
  全绿；
  Stage 51 NUMA 分布交付后 138/138、ui-contract 207/207
  全绿（基线 96）；
  Stage 52 百分位聚合后 139/139、ui-contract 207/207 全绿
  （基线 93）；
  Stage 53 GPU 归因升级后 139/139、ui-contract 207/207 全绿
  （基线 90）；
  Stage 54 字段级审计与 NUMA 多节点键控修正后仍 139/139
  全绿；
  Stage 55 发掘扫描收口与计数同步（无代码变更，139/139）；
  Stage 56 内存泄漏趋势交付后 NSH 140/140、shell 390/390、
  ui-contract 207/207 全绿（基线 87）；
  Stage 57 上下文切换交付后 NSH 141/141、ui-contract
  207/207 全绿（基线 84）；
  Stage 58 队列深度交付后 NSH 142/142、ui-contract 207/207
  全绿（基线 81）；
  Stage 59 USE 瓶颈归因交付后 NSH 143/143、shell/ui-contract
  全绿（三包 741 测试，基线 78）；
  Stage 60 监听端口交付后 NSH/core/ui-contract/shell 四包
  1429 测试全绿、Linux 网络域锁定测试通过（基线 75）；
  Stage 61 Unix 对端拓扑交付后 NSH/ui-contract/shell 三包
  743 测试全绿（基线 72）；
  Stage 62 VMA 映射交付后全仓 7738 测试中本阶段相关全绿
  （余 8 项为 polkit 探针/权限/文件系统等宿主环境失败，
  与本阶段无关；基线 69）；
  Stage 63 SysV 清单交付后 NSH/core/shell/Linux/ui-contract
  五包 2366 测试通过（4 项既知 Linux 环境失败除外；基线 66）；
  Stage 64 GPU 审计升级后 NSH/ui-contract 355 测试全绿（基线 48）；
  Stage 65 GPU 客户端清单交付后五包 2369 测试通过（4 项既知
  Linux 环境失败除外；基线 45）；
  Stage 66 进程追踪交付后 shell/NSH/ui-contract 750 测试全绿
  （基线 42）；
  Stage 67 GPU reset 清单交付后五包 2374 测试通过（4 项既知
  Linux 环境失败除外；基线 39）；
  Stage 68–89 期间 NSH 自身测试保持全绿（Stage 89 实测
  `taskmanager-nsh` 169/169、`taskmanager-ui-contract` 207/207）；
  官方 `gpui` 0.3.0 迁移（`52acffec`、`531323c3`）落地后的
  GPUI scoped 批次已重新跑完，`taskmanager-gpui` +
  `taskmanager-ui-contract` + `taskmanager-ui` 为 1205/1205 全绿；
  NSH 后端链（`nsh-platform-gpui` → `gpui-fast` 0.1.22 → `gpui-pre`
  0.3.16）仍钉在上游，crates.io 上 `gpui-fast` 尚无官方 0.3 版本，
  NSH 后端迁移官方 0.3 仍属外部阻塞；前端 GPUI 0.3 迁移本身已有
  离线回归证据。
  本条仍 `OPEN`。
- **范围**：Applications / Performance（逐设备）/ Services / Startup / Users /
  System 六页在 0.3 线上的离线/headless 回归：页面投影 census、图表 hover/分离
  窗口、三处旧 `open_window` 站点不得回退为同步调用；实机 capture 与目检走
  `RECV-0703` 单列，不阻塞本条。
- **验收依据**：GPUI 侧 scoped nextest（gpui/ui-contract/ui）全绿；NSH 对同一
  fixture 的 census 断言与 GPUI pure builder 逐行一致；quick gate standard 档的
  已知环境项（`--with-gui` capture、lockfile advisory）如实记录，不冒充通过。
- **依赖**：`NSH-0701` 各阶段提交；与 `GPUI-0701`（0.7 平台新事实参考面接线）同线推进。

### CORE-61 `OPEN` [line: mainline] [version: 0.7.0] [kind: release] [target: core]：`taskforest-*` 首次 crates.io 发布
- 波次：0.7.0 独立库发布
- **背景**：0.6.0 已完成 `taskforest-*` 命名空间硬切断与 20/20 semver 通过，但 crates.io
  首次发布仍需所有者按依赖顺序执行；这是 `CORE-44` 唯一未闭合的剩余动作。
- **范围**：按 `taskforest-core` → `taskforest-contract` → `taskforest-ipc` →
  `taskforest-daemon` 的依赖顺序执行 `cargo publish`，发布后把 semver 基线从 git rev
  切换到已发布版本，并更新 `docs/QUALITY_GATES.md` 的基线说明。
- **验收依据**：每个 crate 在 crates.io 可解析；`cargo publish --dry-run` 全绿；
  semver 门以已发布版本为基线仍 PASS；下游按 registry 版本可构建。
- **blocker**：需要所有者提供 crates.io 令牌与发布授权；没有授权时保持 `OPEN`，不伪发。


### GLASS-08 `OPEN` [line: mainline] [version: 0.7.0] [kind: feature] [target: bevy]：光学玻璃测试场景、性能与真实 capture 矩阵
- 波次：GLASS optical glass
- **来源**：`GLASS-03` 方案 §9–§10；现有纯色/低频背景不能证明 blur/refraction。
- **范围与实现**：
  1. 增加仅测试/capture 使用的高频背景：棋盘、细网格、斜线、文字块、RGB 色条、噪声渐变。
  2. 对 P0 `GO` 的后端登记 `glass-optical-card`、`glass-optical-menu-over-card`、
     `glass-optical-modal`、`glass-optical-modal-menu`、compact、HC、light/dark/EyeForest；
     `NO_GO` 后端登记同名 fallback 帧与 unavailable capability。
  3. 增加像素机检：玻璃外一致性、玻璃内高频能量下降、边缘采样位移、R/B 色散差异、
     圆角外泄漏、rim 亮度、文字清晰度。
  4. 增加性能/缓存验证：空闲无额外 pass、动态图表 revision、resize/DPI/主题失效、
     嵌套层上限；真实 capture 串行执行，禁止 provenance 互踩。
- **依赖**：`GLASS-06/07` 的可运行光学切片；`GLASS-03` 裁决。
- **验收依据**：GO 后端光学场景矩阵全绿，NO_GO 后端 fallback 矩阵全绿且不计入 Optical；
  像素机检报告可复核；性能门槛有设备/方法/基线；
  720x480、1180x780、1440x900 与可用 DPI 无裁切/旧纹理；owner 目检签字。
- **证据要求**：scene registry、capture manifest、validator、机检 JSON/PNG、性能日志；
  headless 行为测试不能替代真实 capture。
- **blocker**：真实 capture 必须串行；Windows/macOS 真机由 owner 排期，不以 Linux 结果替代。
- **fallback**：无光学能力的场景保留 fallback 帧并明确标注，不纳入 Optical 通过数。


### GLASS-09 `OPEN` [line: mainline] [version: 0.7.0] [kind: docs] [target: core]：ADR-062 与旧玻璃声明收口
- 波次：GLASS optical glass
- **来源**：`GLASS-03` 方案 §11；ADR-061 当前只描述绘制式材质，不能继续承载光学完成语义。
- **范围与实现**：
  1. 新增 ADR-062：backdrop-sampled optical glass 的 P0 裁决、三端能力、纹理时序、
     嵌套上限、性能门槛、typed fallback。
  2. 修订 ADR-061 标题/正文为 frosted fallback material system；删除“真实玻璃质感”等
     可能被误读为已光学采样的表述。
  3. 更新 GPUI/Iced/Bevy/theme README 与 capability 表；`GLASS-01` 保持 fallback 身份。
  4. 清理所有把声明 blur 半径当成真实模糊的注释、测试名和 capture 文案。
- **依赖**：`GLASS-03` 裁决；`GLASS-08` 证据；各端实现验收。
- **验收依据**：ADR-061/062 边界不冲突；公开文档不声称未实现的光学能力；三端 README
  与 capability 表一致；旧 “Liquid Glass” 完成声明全部有 fallback 注记。
- **证据要求**：文档 diff、链接检查、quick gate、owner 复核记录。
- **blocker**：`GLASS-08` 未全绿前不得写“Optical glass 已完成”。
- **fallback**：文档只声明现有 painted/frosted fallback，并保留后续光学 task 入口。


### UIFRAME-154 `OPEN` [line: mainline] [version: 0.7.0] [kind: refactor] [target: gpui]：阴影阶梯与 Card 表面角色单入口收口
- **范围**：`crates/taskmanager-ui/src/overlays/dialog.rs` 的 `panel_shadow()` 直接调用
  `glass_shadow(theme, GlassSurfaceRole::Dialog.tier())`，与 `CardSurface::for_role`
  形成同一阴影阶梯的第二入口。先界定 Dialog 是否需要 unpadded surface，再把唯一
  调用链收口到 `for_role` 或显式命名的同一 owner helper；删除旧入口与调用者，不留下
  兼容门面、别名或双栈。
- **执行线索**：核对 `GlassSurfaceRole::tier()`、`CardSurface::for_role`、
  `CardSurface::unpadded_for_role` 与现有 Dialog/headless shadow 断言；用源码 owner
  绑定门或等价断言防复发。
- **验收依据**：Dialog shadow 与同 tier 测试逐项一致；产品调用点只有一个入口；
  quick gate、相关 GPUI/gui 与 ui 定向 nextest 全绿；无可见布局变化时按
  `ui-evidence-route.sh --with-gui` 的路由结论补最小证据。


### UIFRAME-155 `OPEN` [line: mainline] [version: 0.7.0] [kind: feature] [target: core]：响应式 label-width 预算事实与 Card-tier 内嵌角色
- **范围**：把 `root/responsive/dashboard.rs` 的
  `SECTION_HEADER_ONE_LINE_WIDTH = 880.0` 与
  `WINDOW_CONTROLS_ONE_LINE_WIDTH = 500.0` 从局部裸数评估为具名 label-width
  budget fact；若决定上收，先由 `presentation::chrome_rows` / 共享合同拥有事实，
  再让 GPUI 与需要同一判据的前端绑定。另审计 `GlassSurfaceRole::InlinePlot`：
  它目前是 Card tier 唯一的嵌套不透明内容轨道角色，决定是否补一个具名角色，
  或把当前单一用途写成 owner 不变量。
- **执行线索**：沿用 `CardFlowBudget`、`chrome_rows` 与现有 responsive budget 测试；
  任何阈值变更都必须走 elastic-layout playbook 的 slot budget、整组准入、
  底/右边界和 headless bounds + real capture。
- **明确不做**：不重做已被否决的 primitive-height 实验；pill / segmented / button
  的 24/28px 紧凑面是产品决定，不绑定到 38px 统一高度。
- **验收依据**：阈值或角色有唯一 owner 且有测试钉住；四端消费同一事实或不消费；
  `scene_registry_guard.py` / `parity-evidence` / `ui-evidence-route.sh --with-gui`
  按真实改动路由通过；无旧常量别名或平行判据。


### ICED-055 `OPEN` [line: iced] [version: 0.7.0] [kind: refactor] [target: iced]：summary 尺寸字面量绑定共享卡片流词汇表
- **范围**：`src/ui/components/dashboard_budget.rs` 的
  `SUMMARY_CARD_HEIGHT = 148.0` 与 `COMPACT_SUMMARY_LINE_HEIGHT = 68.0` 仍是本地
  summary 字面量。评估其与共享 `chrome_rows` / `CardFlowBudget` 的关系：语义相同
  则把事实交给共享 owner；确属 Iced 自身布局则写明 scope，并用具名预算结构包裹。
- **相邻缺口**：共享 `CardFlowBudget::card_height` 文档语义是 FLOOR，但公开面只有
  `card_height` 字段，没有 `min_height` / `fill` 一类 helper；若 GPUI/Iced/Bevy 的
  弹性行准入继续重复解释，补一个共享 helper 或把当前字段契约写成可执行断言。
- **执行线索**：核对 GPUI `dashboard/view.rs` 的 `min_h(px(layout.card_height))`、
  Iced `card_height_floor`、`bevy/widgets/layout.rs` 与 card_flow 测试；任何可见
  改动执行同场景 GPUI-vs-Iced 对照和最小真实 capture。
- **验收依据**：数值有单一 owner 或被明确登记为 renderer-local；FLOOR 语义有
  共享测试覆盖；Iced/GPUI 定向 nextest、parity 门与实图审查通过。


### BEVY-194 `OPEN` [line: bevy] [version: 0.7.0] [kind: test] [target: bevy]：光学标准层硬件复证与焦点连续性边界复核
- **范围**：按当前源码摘要重跑 standard-tier optical GPU proof，刷新
  `target/optical-gpu-evidence/receipt.json` 的 `source_digest`；receipt 只记录
  当次真实 adapter 身份，PROVEN / SOFTWARE_ADAPTER / NO_ADAPTER / SKIPPED 按门
  现有口径落盘，不把软件适配器或无 adapter 写成光学通过。另在页面重建路径复核
  通用 `FocusIdentity` 是否覆盖全部交互控件族；发现缺口再开独立 task。
- **执行线索**：`scripts/quality/bevy-optical-gpu-gate.sh`、
  `bevy_optical_capability_guard.py --require-fresh`、`NESTED_OPTICAL_CHAIN.md`
  对应断言、focus 重建行为测试。GUI 一律走后台私有合成器，不触碰宿主桌面。
- **验收依据**：freshness 门 PASS；chain camera 两层像素断言与 adapter 身份一致；
  Bevy 定向 nextest / quick gate 干净；任何未证明边界继续 typed `Painted` fallback，
  不抬高 capability 声明。


### CORE-19 `OPEN` [line: mainline] [version: 0.7.0] [kind: feature] [target: core]：Linux 现代沙箱分发渠道构建与自动化（Flatpak 与 AppImage 完善）
- **app-id 裁决**：Flatpak 保持 `io.github.YellowWhiteBlackCat.TaskForest`——与 .desktop/polkit/metainfo
  同一反向 DNS 身份，且清单文件名与 app-id 逐字一致；台账草案的 `org.taskforest.TaskForest` 与既有身份
  冲突，未采用。
- **组件元数据修正**：清单原先把 GPUI 变体的 metainfo 安装成 app-id 名，而 AppStream 以「文件名 + `<id>`」
  双重认领组件；新增 `packaging/flatpak/io.github.YellowWhiteBlackCat.TaskForest.metainfo.xml`
  （`<id>` = app-id）并改装该文件。
- **AppImage 发行名**：`packaging/linux/build-appimage.sh` 自己派生 `TaskForest-G-<版本>-<平台>.AppImage`
  （调用方只给输出目录，不能自选文件名），新增 `--print-name` 与 `--self-test`（不依赖 linuxdeploy/FUSE/网络
  即可验证 AppDir 布局与命名）。
- **门禁**：新增 `scripts/quality/test_linux_sandbox_packaging.py`（含 `--self-test`）接入 quick 的
  `linux-sandbox-packaging[-self]` 阶段：清单可解析 / app-id 反向 DNS / 被安装文件存在 / `command` 与桌面项、
  元数据安装名 / AppStream `<id>` 与 app-id 一致 / AppImage 发行名与 AppDir 布局；`--sandbox-build` 可选跑真实
  flatpak-builder 与 linuxdeploy。
- **剩余验证**：真实 `flatpak-builder` 构建与 linuxdeploy 产帧需在有 Flatpak SDK + 网络的 Linux 主机跑一次
  （本机无 flatpak-builder，本轮证据是清单/布局/命名的机械校验）；是否把两者纳入 `packaging.yml` 发布矩阵
  仍待所有者裁决（Flatpak 需在构建沙箱内取得私有共享 UI kit 依赖，`docs/RELEASE.md` 已如实登记
  「当前不在自动发布矩阵内」）。


### CORE-27 `OPEN` [line: mainline] [version: 0.7.0] [kind: test] [target: core]：长效运行内存防泄漏与句柄稳定性浸泡测试（Long-term Soak Testing）
- **新线束**：`tests/soak.rs`（根 `taskmanager-gates` 第 3 个测试目标，随 `nextest-core` 的 standard 层运行），三臂：
  1. **历史环淘汰**（平台无关、确定性）：向容量 8 的 `TelemetryStore` 灌 40 个采样，断言保留数恰为容量、
     水位在新摄入值、最早保留样本＝新窗首项（未观测＝不猜，缺省不补）；
  2. **真实采集循环**：以产品 100ms 节奏驱动 `NativePlatformRuntime` 全泳道刷新 + 事件排空，逐 tick 采
     `/proc/self/fd` 与 `VmRSS`，断言句柄不漂移、RSS 稳住并打印度量报告（Linux；非 Linux 显式记录采样缺口）；
     `Busy` 视为稳态（慢泳道跨节奏仍在跑），硬失败才判红；
  3. **资源物化**：500 轮全量图标/资源物化，计数分配器断言保留字节不增长（前端共享资源面）。
- **可拉长**：`TM_SOAK_TICKS`（默认 60）/`TM_SOAK_TICK_MS`（默认 100）；1 小时浸泡 = `TM_SOAK_TICKS=36000`。
- **保留**：quick 层宿主探针 `soak-stability`（`scripts/quality/soak_stability_guard.py`）继续运行。
- **剩余验证**：按验收需跑一次真实长驻留（≥1 小时）并归档度量报告；本机已跑通默认 60 tick（6.3s）与 8 tick 门禁，
  报告见运行日志。

### PLAT-0701 `OPEN` [line: mainline] [version: 0.7.0] [kind: feature] [target: platform-macos]：macOS 静态显示与 GPU 身份
- 波次：0.7.0 平台事实补齐
- **背景（2026-12-02 复核）**：静态显示清单并非三平台同缺。Windows 已由
  `taskmanager-windows-api::enumerate_display_monitors`（`EnumDisplayDevicesW` + 缓存注册表
  EDID）配合共享 `taskmanager-platform-portable::parse_edid` 产出 `DisplayInfo`，Linux 由
  `/sys/class/drm` 产出；缺口集中在 macOS——`MacHardwareInventoryProvider` 根本不产出
  `DisplayInfo`，连接器、厂商、型号、serial、首选 timing 与 HDR 能力只能显示 `Unsupported`，
  IOKit/PCI GPU 身份也没有 typed provider。
- **范围**：新增 macOS 只读原生边界，产出与 Linux/Windows 同构的 `DisplayInfo` 集合与 GPU
  身份 typed facts；显示器按稳定 connector/display identity 归属，GPU 按 IOKit registry
  entry 与 PCI identity 归属；EDID 解析复用 `taskmanager-platform-portable` 的纯解析器，
  不另写第二套；字段缺失保持 `None`/`Unavailable`，不把 EDID 猜测写成确定事实。
- **验收依据**：代码交付 + 契约/fixture 证据：连接器、厂商、型号、序列号、首选 timing、HDR
  能力的逐字段来源与缺失语义（`None` / typed 原因）由 headless 测试覆盖；跨平台编译检查
  通过；`docs/TELEMETRY_MANIFEST.md` 同步；能力目录由 `absent()` 转 `Present` 的每一项在
  清单里有对应行。**实机 receipt 不作为本窗口关闭的前置**，登记在 [manual.md](manual.md)
  的 `RECV-0701`。
- **依赖**：`PLAT-0706` 共享显示事实模型；`CORE-63` 文档/feature registry 同步。
- **明确不做**：macOS GPU 引擎细分利用率（`CapabilityId::TELEMETRY_GPU_ENGINES` 在 macOS
  为 `absent()`）需要未审计的 Metal/IOKit 能力，本窗口不承诺实现；保持 typed
  `Unsupported` 并写明候选路径与恢复条件，不用近似值冒充。
- **blocker**：缺 macOS 实机**不阻塞**本条实现推进（实机回执见 `RECV-0701`）；Linux 交叉
  编译结果不能替代 receipt。

### PLAT-0702 `OPEN` [line: mainline] [version: 0.7.0] [kind: feature] [target: platform-windows]：Windows 服务事件日志（实机回执与清单对齐收口）
- 波次：0.7.0 平台事实补齐
- **背景（2026-12-02 复核）**：本条原先按“Windows 服务日志整块 `Unsupported`”登记，与当前
  代码不符——`taskmanager-windows-api::query_event_log` 已走 `winevtapi` 的
  `EvtQuery`/`EvtNext`/`EvtRender`/`EvtFormatMessage`（无命令解释器），
  `WinServiceLogSnapshotProvider` 与 `WinServiceLogStreamProvider` 已注册，
  `CapabilityId::SERVICE_LOGS` 与 `SERVICE_LOG_STREAM` 在 Windows 目录均为 `Present`，
  四端也已有服务日志消费面。真正欠的是**实机回执**与**公开清单对齐**：
  `docs/TELEMETRY_MANIFEST.md` 第 144 行 Windows 列仍写“快照保持 typed `Unsupported` /
  事件日志接入；实时流保持 `Unsupported`”。
- **范围**：
  1. 把清单第 144 行 Windows 单元格改写为当前事实（与 `BUG-0602` 同批；若该条已提前修好，
     本条只剩证据与接线）。
  2. 复核既有边界约束仍然成立：读取上限、超时、权限失败与日志被清空分别 typed；
     快照与实时流的 record id 游标不重复、不丢号；事件身份含 provider、event id、
     record id、level、timestamp；遥测路径不含命令解释器。
  3. 四端真实 capture 证明服务日志场景可见；UI 只消费统一 projection。
- **窗口外**：Windows 实机的原生 receipt 由 [manual.md](manual.md) 的 `RECV-0702` 单独跟踪，
  不作为本条关闭的前置。
- **验收依据**：Windows 原生 receipt 落盘可复核；清单单元格与能力目录一致；四端 capture 覆盖
  该场景；遥测路径不含 PowerShell 或任何命令解释器。**实机 receipt 不作为本窗口关闭的
  前置**，登记在 [manual.md](manual.md) 的 `RECV-0702`。
- **依赖**：`CORE-63`；`GPUI-0701`/`ICED-0701`/`TUI-0701`/`BEVY-0701` 的消费面。
- **blocker**：缺 Windows 实机**不阻塞**本条收口（实机回执见 `RECV-0702`）；Wine 不能
  替代实机。

### PLAT-0703 `OPEN` [line: mainline] [version: 0.7.0] [kind: feature] [target: platform-windows]：Windows 进程打开文件（实机回执与清单对齐收口）
- 波次：0.7.0 平台事实补齐
- **背景（2026-12-02 复核）**：本条原先按“Windows 打开文件清单仍是 `Unsupported`”登记，与当前
  代码不符——`taskmanager-windows-api::query_process_open_files` 已走 ADR-018 路线 B
  （`SystemHandleInformation` + `NtDuplicateObject` + `NtQueryObject`），
  `WinProcessOpenFilesProvider` 已注册并带 creation-token 前后复核，
  `CapabilityId::PROCESS_INSIGHTS_OPEN_FILES` 在 Windows 目录为 `Present`，四端已有打开文件
  消费面。欠的是**实机回执**与**公开清单对齐**：`docs/TELEMETRY_MANIFEST.md` 第 122 行
  Windows 列仍写“注册为 Pending `Unsupported`（`NtQuerySystemInformation` 框架过大）”。
- **范围**：
  1. 把清单第 122 行 Windows 单元格改写为当前事实（与 `BUG-0602` 同批）。
  2. 复核边界上限与身份复核仍然成立：条数、单路径长度与总耗时有界；只返回可读路径与
     句柄类型，不读取文件内容，不伪造“全量句柄”；PID 复用返回 typed `IdentityChanged`。
  3. 四端 capture 覆盖该场景。
- **窗口外**：Windows 实机的原生 receipt 由 [manual.md](manual.md) 的 `RECV-0702` 单独跟踪，
  不作为本条关闭的前置。
- **验收依据**：Windows 原生 receipt 落盘可复核；清单单元格与能力目录一致；`IdentityChanged`
  路径在 headless 测试与 receipt 中可复核；四端 capture 覆盖该场景。**实机 receipt 不作为
  本窗口关闭的前置**，登记在 [manual.md](manual.md) 的 `RECV-0702`。
- **依赖**：`PLAT-0705` 同类 exact identity 语义；`CORE-63`。
- **blocker**：缺 Windows 实机**不阻塞**本条收口（实机回执见 `RECV-0702`）；内核对象枚举若需
  未公开 API，必须先过 ADR，不得直接引入。

### PLAT-0704 `OPEN` [line: mainline] [version: 0.7.0] [kind: feature] [target: platform-macos]：macOS 进程打开文件
- 波次：0.7.0 平台事实补齐
- **背景**：macOS 进程详情的 FD/打开文件清单仍为 `Unsupported`；现有 safe adapter 没有 `proc_pidinfo` 边界。
- **范围**：新增最小 `proc_pidinfo` 只读边界，按 PID + exact identity 返回 FD 类型与可读路径；只读取元数据，不读取内容；对受保护进程、权限不足、进程退出分别 typed；明确不声称覆盖内核全量句柄。
- **验收依据**：代码交付 + 契约/fixture 证据：FD 类型与可读路径的映射、失败原因分类
  （受保护进程 / 权限不足 / 进程退出）、审计边界隔离（`taskmanager-macos` 之外不新增
  unsafe）由 headless 测试覆盖；跨平台编译检查通过。**实机 receipt 不作为本窗口关闭的
  前置**，登记在 [manual.md](manual.md) 的 `RECV-0701`。
- **依赖**：`PLAT-0705`；`CORE-63`。
- **blocker**：`proc_pidinfo` 私有字段必须由审计边界隔离；缺 macOS 主机**不阻塞**本条实现
  推进（实机回执见 `RECV-0701`）。

### PLAT-0705 `OPEN` [line: mainline] [version: 0.7.0] [kind: feature] [target: platform-macos]：macOS 精确进程身份令牌
- 波次：0.7.0 平台事实补齐
- **背景**：macOS 当前只有秒级清单时间，target read/control/reveal 无法在 PID 复用下 fail-closed；这是控制面可信度的硬缺口。
- **范围**：用 `proc_pidinfo` 取得精确创建时间/唯一身份 token，形成与 Linux starttime、Windows 100ns creation time 同语义的 `ProcessIdentityToken`；所有 target read/control/reveal 在动作前复核，拿不到即拒绝。
- **验收依据**：代码交付 + 契约/fixture 证据：token 的生成与复核路径、拿不到即拒绝的
  fail-closed 行为由 headless 测试覆盖；共享 identity 测试三平台同构；跨平台编译检查通过。
  **实机 receipt 不作为本窗口关闭的前置**，登记在 [manual.md](manual.md) 的 `RECV-0701`。
- **下游**：本条只是令牌本身，被解锁的 macOS 控制面（结束进程、优先级、资源定位）由
  `PLAT-0707` 交付；`PLAT-0704` 的 FD 清单也依赖本条做身份复核。
- **依赖**：`CORE-63`；`PLAT-0703`/`PLAT-0704` 的句柄复核。
- **blocker**：不得用 `sysinfo` 秒级时间冒充精确 token；缺 macOS 主机**不阻塞**本条实现
  推进（实机回执见 `RECV-0701`）。

### PLAT-0706 `OPEN` [line: mainline] [version: 0.7.0] [kind: feature] [target: platform]：显示运行时遥测
- 波次：0.7.0 平台事实补齐
- **背景**：静态显示硬件详情与当前合成器运行态混在一起，刷新率、HDR 开关、VRR 策略与合成器能力没有独立 typed 事实。
- **范围**：定义 `DisplayRuntime` 事实并与静态 `DisplayInventory` 分离；Linux 读取 DRM/合成器可用信息，Windows 读取 DXGI/显示配置，macOS 读取 CoreGraphics/IOKit 可用信息；缺观测保持 gap，不从静态 EDID 推断当前模式。
- **验收依据**：三平台 fixture + 契约证据；当前模式、刷新率、HDR、VRR、合成器能力逐字段有 availability；模式切换/热插拔后 revision 正确；四端只消费同一 projection。实机 receipt 由 [manual.md](manual.md) 的 `RECV-0701`/`RECV-0702` 单独跟踪，不作为本条关闭的前置。
- **依赖**：`PLAT-0701`；`CORE-63`。
- **blocker**：合成器私有协议不可用时必须 typed `Unsupported`，不得读取截图或猜测。

### PLAT-0707 `OPEN` [line: mainline] [version: 0.7.0] [kind: feature] [target: platform-macos]：macOS 进程控制面解锁（结束进程 / 优先级 / 资源定位）
- 波次：0.7.0 平台事实补齐
- **背景（2026-12-02 复核补入）**：macOS 的 `CapabilityId::PROCESS_CONTROL`、
  `PROCESS_AFFINITY_CONTROL`、`PROCESS_RESOURCE_CONTROL` 与 `RESOURCE_REVEAL` 在
  `crates/taskmanager-platform-macos/src/provider.rs` 中全部为 `absent()`，
  `MacProcessControlProvider::end_task` 直接返回 `ProviderFailure::Unsupported`，
  `PendingProcessResourceControlProvider` 同理。这四项缺口全部卡在同一个前置上：
  没有精确进程身份令牌，控制动作就无法在 PID 复用下 fail-closed。原 0.7.0 窗口只安排了
  令牌本身（`PLAT-0705`），没有任何 task 交付被令牌解锁的控制面——用户看得到进程、
  却无法在 macOS 上结束它或定位其文件。
- **范围**：在 `PLAT-0705` 的 `ProcessIdentityToken` 之上，把 macOS 的结束进程
  （`SIGTERM`/`SIGKILL` + 同一 token 复核）、调整优先级（等效 `setpriority` 路径 + token
  复核）、资源定位（`shell.resource.reveal`，路径只是 payload、身份由 token 复核）接上
  typed provider；每个动作在产生任何桌面或进程副作用前必须复核 token，token 不可得即
  fail-closed 拒绝。
- **验收依据**：代码交付 + 契约/fixture 证据：PID 复用、进程快速退出、权限不足、错误
  token 四条路径由 headless 测试覆盖，且错误 token 不产生任何桌面/控制副作用；能力目录由
  `absent()` 转 `Present` 的每一项在 `docs/TELEMETRY_MANIFEST.md` 有对应行；三平台
  identity 测试同构。**实机 receipt 不作为本窗口关闭的前置**，登记在
  [manual.md](manual.md) 的 `RECV-0701`。
- **明确不做**：CPU 亲和性读取在 macOS 是内核无用户级硬亲和性绑定，保持 typed
  `Unsupported`（诚实缺口，不制造假能力）；挂起/恢复不纳入本条——Darwin 上没有可引用的
  documented 安全机制，不得用未公开 API 填补。
- **依赖**：`PLAT-0705`（硬前置）、`CORE-63`。
- **blocker**：缺 macOS 实机**不阻塞**本条实现推进（实机回执见 `RECV-0701`）。

### UIFRAME-156 `OPEN` [line: mainline] [version: 0.7.0] [kind: feature] [target: core]：0.7 新平台事实的共享 UI 词汇、布局预算与场景登记
- 波次：0.7.0 四端 UI 消费面
- **背景**：`PLAT-0701..0706` 会新增显示、服务日志、打开文件、身份令牌与运行时遥测五类事实；若四端各自命名、各自排版，会立即形成第二套词汇和第二套布局预算。
- **范围**：在 `taskmanager-application`/`taskmanager-shell` 定义唯一 projection 与 i18n 词条；在 `taskmanager-ui-contract` 登记新的 `FeatureId`、场景 Token 与卡片角色；在 elastic-layout playbook 下给出 720x480、1180x780、1440x900 的 slot budget；同步 `scene_registry.tsv`、`feature_coverage.rs`、`UI_PARITY_AUDIT.md` 与 capture manifest。
- **验收依据**：新增事实零本地解码；四端引用同一词汇；每个新场景有 headless 行为锚 + 真实 capture 行；布局在三种尺寸无裁切/无重叠；`scene_registry_guard.py`、`parity-evidence`、`visual_capture_coverage.py` 全绿。
- **依赖**：`PLAT-0701..0706` 的 typed contract；`CORE-63`。

### GPUI-0701 `OPEN` [line: mainline] [version: 0.7.0] [kind: feature] [target: gpui]：0.7 平台新事实参考面接线
- 波次：0.7.0 四端 UI 消费面
- **范围**：GPUI 作为参考面，接入显示静态/运行时详情、Windows 服务日志、Windows/macOS 打开文件、macOS exact identity 的 typed projection；新增/扩展 System、Performance、Services、Process Details 页面卡片；缺失字段显示共享缺省文案与原因，不补零、不隐藏整块。
- **验收依据**：`PLAT-0701..0706` 每项在 GPUI 有可见入口或 typed `Unsupported` 说明；行为测试覆盖成功/缺失/权限/身份变化；720x480、1180x780、1440x900 真实 capture；不直接读平台源。
- **依赖**：`UIFRAME-156`、`PLAT-0701..0706`。

### ICED-0701 `OPEN` [line: iced] [version: 0.7.0] [kind: feature] [target: iced]：0.7 平台新事实 Iced 消费面
- 波次：0.7.0 四端 UI 消费面
- **范围**：按 GPUI 同场景接入显示、服务日志、打开文件、exact identity 事实；Iced 只做 renderer-local 排版，不复制 projection/词表；补齐 198 场景矩阵中新增行的真实截图。
- **验收依据**：同场景 GPUI-vs-Iced 对照；每项事实有可见入口或 typed 缺省；Iced 定向 nextest + capture matrix 通过；不引入本地事实解码。
- **依赖**：`UIFRAME-156`、`PLAT-0701..0706`。

### TUI-0701 `OPEN` [line: tui] [version: 0.7.0] [kind: feature] [target: tui]：0.7 平台新事实 TUI 消费面
- 波次：0.7.0 四端 UI 消费面
- **范围**：以终端表格/详情/状态行承载显示、服务日志、打开文件与 identity 事实；对终端无法表达的能力使用 typed `Unsupported` 与 footer 原因；保持键盘可达、焦点单一 owner 与 dirty draw。
- **验收依据**：TestBackend 行为测试覆盖新场景成功/缺失/权限/身份变化；80x24 与 160x48 无裁切；真实终端 capture 与 GPUI 同语义；不读取 OS 源。
- **依赖**：`UIFRAME-156`、`PLAT-0701..0706`。

### BEVY-0701 `OPEN` [line: bevy] [version: 0.7.0] [kind: feature] [target: bevy]：0.7 平台新事实 Bevy 消费面
- 波次：0.7.0 四端 UI 消费面
- **范围**：接入显示、服务日志、打开文件与 identity 事实；使用官方 `bevy_ui_widgets` 控件，不复制 Iced/GPUI 组件；光学材质只用于既有 Glass 角色，新事实卡不得绕过 capability 声明。
- **验收依据**：Bevy 定向 nextest + 230 行矩阵扩展；每项事实可见或 typed 缺省；焦点/滚动/键盘路径通过；真实 capture 与 GPUI 同语义。
- **依赖**：`UIFRAME-156`、`PLAT-0701..0706`、`GLASS-08`。

### CORE-63 `OPEN` [line: mainline] [version: 0.7.0] [kind: docs] [target: core]：0.7 平台事实的 manifest、feature registry 与 parity 账同步
- 波次：0.7.0 文档与账本
- **范围**：更新 `docs/TELEMETRY_MANIFEST.md`、`crates/taskmanager-ui-contract/src/feature_coverage.rs`、`scripts/parity/blueprint_dispositions.tsv`、`scripts/parity/feature_evidence.tsv`、`docs/UI_PARITY_AUDIT.md` 与四端 README；新增能力必须同时有 owner、availability 语义、UI 场景与证据入口。
- **验收依据**：225 槽蓝图不出现未处置项；新事实无孤儿 FeatureId；文档不声称未实现能力；`docs` 链接检查与 parity 门全绿。
- **依赖**：`PLAT-0701..0706`、`UIFRAME-156`。

### INFRA-0704 `OPEN` [line: mainline] [version: 0.7.0] [kind: infra] [target: infra]：遥测清单逐行能力映射与三平台防漂移门禁
- 波次：0.7.0 文档与门禁完整性
- **背景**：`INFRA-0602` 已经挡住四个已知 Windows 漂移项，但当前 provider catalog
  仍以较粗的能力 ID 登记，不能把复合清单行安全地自动归属到单一能力。例如硬件清单
  同时承载主板、显示器、GPU 与内存事实，直接把整行绑定到
  `CapabilityId::HARDWARE_INVENTORY` 会把 macOS 显示器缺口误判为已支持。未映射行不能
  被静态检查的“有命中”掩盖。
- **范围**：为 `docs/TELEMETRY_MANIFEST.md` 的每个可机械归属行建立明确的
  `(平台, 清单行, CapabilityId)` 映射；必要时拆分 provider catalog 的能力身份或为
  复合事实增加独立 typed capability。门禁同时读取 Linux、Windows、macOS 的真实目录，
  对 `Present`、`absent()` 与清单声明逐项比对；无法安全归属的行必须在门禁输出中列为
  `UNMAPPED`，并保留对应 TODO，不得静默通过。
- **验收依据**：清单行 census、能力 ID census 与映射表三者一致；映射行的三平台反向
  夹具能把错误改动打红；所有 `UNMAPPED` 行都有公开台账条目或明确的复合事实归属；
  quick gate 与平台 CI 全绿。
- **依赖**：`CORE-63`、`PLAT-0701..0707`。

### DEP-0701 `OPEN` [line: mainline] [version: 0.7.0] [kind: infra] [target: infra]：0.7 依赖锁步升级与最新稳定版基线
- 波次：0.7.0 依赖治理
- **背景**：0.6.0 已把 `gpui-kit` 升到 0.12.0（`gpui-pre`/`gpui-pre-platform` 0.3.15），但四端工具链、共享 UI 包与平台依赖仍需在 0.7 开工前做一次锁步审计，避免平台事实工作被旧依赖卡住。
- **范围**：逐项核对 `gpui-kit 0.12.0`、`iced 0.14.0`、`bevy 0.20.1`、`ratatui 0.30.2`、`winit 0.30.13`、`wgpu` 27/30/31 三条外部链、`zhuge-ui-core 0.1.19`、`zhuge-ui-tokens 0.1.2`、`zhuge-ui-kit-iced 0.3.0`、`zhuge-ui-kit-bevy 0.4.2` 的 crates.io 最新稳定版与兼容矩阵；只做同 major/minor 兼容升级，跨 major 必须单独 ADR/任务；升级后删除可消除的重复版本，保留的重复必须写明上游约束。
- **验收依据**：`cargo metadata --locked` 干净；`cargo tree -d` 的重复项逐条有理由；`cargo deny`/advisories、semver、四端 nextest、quick gate 全绿；`Cargo.lock` diff 可复核；不引入 vendor/fork/patch 作为升级捷径。
- **明确不做**：不为“最新”盲目跨 major；不把上游未发布 master 当稳定版；不保留无理由的旧 pin。

### UIFRAME-153 `OPEN` [line: mainline] [version: 0.7.0] [kind: test] [target: core]：0.7.0 UIKIT 子集（001..020 / 041..060）销账与窗口关闭核对
- 波次：0.7.0 跨端 UI 资产收口
- **背景**：子台账 `zhuge_ui_kit_enterprise_100_todo.md` 中 `UIKIT-001..020`（阶段一：
  纯算法/Token）与 `UIKIT-041..060`（阶段三：TaskManager 页面平权）共 40 项的
  `[version]` 是 `0.7.0`，但唯一挂载它们的 `UIFRAME-150` 是 `0.8.0` 的 arch-risk 伞项。
  于是 0.7.0 窗口关闭时没有一处能证明这 40 项已交付或已改期。
- **范围**：建立 0.7.0 子集的**销账与核对**入口：40 项按阶段一与阶段三两条线逐项核对
  状态、依赖顺序与证据形态，并登记与 `UIFRAME-156` 场景登记的一致性。本条**不拥有**
  子项正文，也不构成第二个挂载点——子项正文仍独占子台账，挂载仍只由 `UIFRAME-150`
  承担，符合台账的分叉禁令。
- **验收依据**：40 项在 0.7.0 关闭时逐项有 `DONE` 状态或显式改期并写明理由；阶段三页面
  平权项与 `UIFRAME-156` 的场景登记无冲突；未完成项不得静默留 `OPEN`。
- **依赖**：`UIFRAME-150`（唯一挂载）；`UIFRAME-156`。
- **明确不做**：不把子项正文复制进台账；不因为伞项在 0.8.0 就把子项统一拖到 0.8.0。

### REL-0701 `OPEN` [line: mainline] [version: 0.7.0] [kind: release] [target: infra]：0.7.0 版本收口
- 波次：0.7.0 发布
- **范围**：统一 workspace 与发布库版本到 `0.7.0`，写 `CHANGELOG.md` 的 `0.7.0` 段
  （按“能力新增”口径而非纯重构口径——平台事实进入公开合同属于用户可见变化），跑完整
  发布门禁后由所有者授权 tag `v0.7.0`；`docs/RELEASE.md` 的发行面矩阵与
  `docs/TELEMETRY_MANIFEST.md` 的能力面同步到 0.7.0 事实。
- **依赖**：本窗口全部 `kind: feature` / `kind: refactor` 条目按**代码交付 + 契约/fixture
  证据 + 跨端接线**闭合；不以来自 [manual.md](manual.md) 的实机回执或人工签字为前置。
- **收尾口径**：窗口关闭时，实机回执与待签字项在人工验证台账里保持 `BLOCKED` 并写明
  恢复条件即可；0.7.0 的 CHANGELOG 只写已交付的代码面，不得把缺回执的实机能力写成
  “已验证”。
- **验收依据**：`cargo metadata --locked` 干净；`cargo nextest run --workspace --locked -j 4`
  全绿；quick gate standard clean；semver 门以 `0.7.0` 为新基线仍 PASS；发布附件计数与
  0.6.0 口径一致（36 个附件）。
- **明确不做**：不夹带 0.8.0 诊断工作台功能；不把缺实机回执的平台事实写成“已在实机验证”；
  不修改 `packaging/split-version` 的历史接管下界。


## 0.8.0 诊断工作台（产品）

> 路线图见 [2026-12-02-product-roadmap-0.7-1.0.md](../plans/2026-12-02-product-roadmap-0.7-1.0.md)。
> 目标：从“看到数字”升级为“知道为什么、和谁有关、下一步查什么”。

### DIAG-0801 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：typed 快照对比
- 波次：0.8.0 诊断工作台
- **背景**：`FeatureId::SystemSnapshotDiff` 已登记，但当前只有单点快照导出，没有两个时间点/两台主机的 typed diff。
- **范围**：在 core/application 定义可比较的事实集合与缺失语义；按 CPU、内存、磁盘、网络、GPU、进程、服务分组；缺失不等于 0，身份变化单独标注；输出可导出为 JSON 与人类可读摘要。
- **验收依据**：同一主机两个时间点、两台主机同一时刻、缺观测、身份变化四类夹具；四端至少有 GPUI/Iced/TUI 的可见入口；diff 文件可被外部工具解析。
- **依赖**：`PLAT-0701`/`PLAT-0706`（硬件与显示事实）。

### DIAG-0802 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：Chrome Trace / Perfetto 导出
- 波次：0.8.0 诊断工作台
- **背景**：`FeatureId::TraceDataStandardExport` 已登记，但当前没有通用 trace 导出。
- **范围**：把进程/线程/CPU/GPU/磁盘/网络事件映射为 Chrome Trace Event JSON；时间戳统一为单调时钟；缺失区间显式 `M`/`X` 事件，不补零；导出文件带 schema 版本与来源身份。
- **验收依据**：Trace 可被 Perfetto/chrome://tracing 打开；至少 5 类事件有 golden fixture；导出不阻塞 UI 线程。

### DIAG-0803 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：进程祖先时间线
- **波次**：0.8.0 诊断工作台
- **背景**：`FeatureId::ProcessAncestorLineage` 已登记，但当前进程详情只展示当前树，缺少启动/退出/身份变化的时间线。
- **范围**：从历史环与进程事件构造祖先链；标注每个节点的首次观测、最后观测、退出、PID 复用与身份变化；缺失事件保持 `Unavailable`。
- **验收依据**：PID 复用、父进程先退出、跨采样窗口三类夹具；四端至少 GPUI/Iced 可见；时间线与当前树身份一致。

### DIAG-0804 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：服务依赖图
- **波次**：0.8.0 诊断工作台
- **背景**：`FeatureId::ServiceDependencyGraph` 已登记，但 Linux systemd、Windows SCM、macOS launchd 的依赖关系尚未进入同一 typed 图。
- **范围**：定义服务节点、边类型（requires/wants/after/before）、缺失语义；平台 provider 填充；前端只渲染同一图。
- **验收依据**：三平台各自 fixture；环依赖、缺失节点、未知边类型有 typed 处理；图可导出。

### DIAG-0805 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform]：跨平台启动关键链
- **波次**：0.8.0 诊断工作台
- **背景**：Linux 有 systemd-analyze 关键链，Windows/macOS 仍缺同语义启动阶段事实。
- **范围**：Windows 用 ETW/SCM 启动事件，macOS 用 launchd/IOKit 启动阶段；无法取得时保持 typed `Unsupported`，不猜测。
- **验收依据**：三平台各自 receipt；阶段名称、时间戳、缺失原因统一；前端只消费同一 typed 时间线。

### DIAG-0806 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：SMART 健康趋势
- **波次**：0.8.0 诊断工作台
- **背景**：当前 SMART 是单点读数；耐久度、备用块、温度与自检结果没有趋势。
- **范围**：把 SMART 观测写入历史环；定义趋势查询与缺测语义；单点不冒充趋势；设备身份变化断开序列。
- **验收依据**：真实 SMART fixture + 合成缺测；趋势图在 GPUI/Iced/TUI 可见；设备热插拔后序列正确断开。

### DIAG-0807 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：热/功耗/频率关联
- **波次**：0.8.0 诊断工作台
- **背景**：CPU/GPU 温度、功耗、频率与负载分散在不同卡片，缺少同一时间轴关联。
- **范围**：定义关联查询与缺失对齐规则；同一时间戳才对齐，缺观测保持 gap；不推断因果，只呈现相关。
- **验收依据**：对齐/缺测/时钟回退三类夹具；GPUI/Iced 至少一页可见；导出保留原始时间戳。

### DIAG-0808 `OPEN` [line: tui] [version: 0.8.0] [kind: feature] [target: tui]：TUI 告警规则编辑
- **波次**：0.8.0 诊断工作台
- **背景**：`alert-rules-manager` 在 TUI 为 `Partial[A]`：只能查看与切换托管规则，不能创建/编辑/导入导出。
- **范围**：终端内规则编辑、字段校验、确认门、JSON 导入导出；保持键盘可达与错误反馈。
- **验收依据**：TUI 行为测试覆盖创建/编辑/删除/导入/导出/非法输入；`docs/UI_PARITY_AUDIT.md` 从 `Partial` 升级为 `Aligned` 或给出 owner 拒绝理由。

### DIAG-0809 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：诊断包脱敏与合规导出
- **波次**：0.8.0 诊断工作台
- **背景**：`FeatureId::EnterprisePrivacyRedaction` 已登记，但诊断 bundle 的字段级脱敏与合规清单尚未闭环。
- **范围**：定义敏感字段分类（路径、用户名、SSID、IP/MAC、socket、环境变量）；默认脱敏；导出附带脱敏清单与失败回执。
- **验收依据**：脱敏前后 fixture 对比；敏感字段零泄漏门；外部审计可复核清单。

### PLAT-0801 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform-windows]：Windows 每进程网络流量
- **波次**：0.8.0 诊断工作台
- **背景**：Windows 当前只有按 PID 的连接清单，每进程 rx/tx 流量仍是 typed `Unsupported`。
- **范围**：评估 ETW `Microsoft-Windows-Kernel-Network` 与 IP Helper 有界轮询；给出可用实现或带 ADR 的不可行裁决；不得用估算值冒充。
- **验收依据**：真实 Windows receipt；无权限/驱动不支持时 typed 降级；CPU 开销有基线。

### PLAT-0802 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform]：图形 API 运行时版本
- **波次**：0.8.0 诊断工作台
- **背景**：OpenGL/Vulkan/Metal/DX 的运行时版本当前在多数平台仍是 typed 缺省。
- **范围**：按 adapter 精确归属；工具缺失、多 GPU 无法归属时保持缺省；不从驱动名推断。
- **验收依据**：三平台 fixture；多 GPU 归属测试；前端显示与 GPU 身份一致。

### UIFRAME-157 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：诊断工作台共享词汇、证据 schema 与 FeatureId 收口
- 波次：0.8.0 四端诊断工作台
- **背景**：`DIAG-0801..0809` 会同时引入 diff、trace、lineage、dependency graph、startup chain、SMART trend、thermal correlation 与 redaction 八类新事实；若四端各自造词、各自解释缺失，诊断会退化成四套互相对不上的界面。
- **范围**：在 application/shell 定义唯一诊断 projection、时间线/图/导出 schema 与 i18n 词条；在 `taskmanager-ui-contract` 登记 FeatureId、场景 Token、严重度与证据类型；明确“缺观测”“无权限”“不支持”“外部阻塞”四类状态在诊断链路上的统一表达。
- **验收依据**：每个 DIAG 能力有唯一 FeatureId 与 projection；四端不出现本地诊断词表；缺失/失败不折叠成空图或 0；schema 版本与导出器一致；parity 门与文档链接检查全绿。
- **依赖**：`DIAG-0801..0809` 的 contract 草案；`CORE-63`。

### UIFRAME-158 `OPEN` [line: mainline] [version: 0.8.0] [kind: test] [target: core]：诊断工作台弹性布局与四端场景/截图矩阵
- 波次：0.8.0 四端诊断工作台
- **范围**：为 diff 表、祖先时间线、服务依赖图、启动关键链、SMART 趋势、热/功耗/频率关联与脱敏预览定义 slot budget；覆盖 720x480、1180x780、1440x900、compact、中文长文案与空/缺测状态；把新增场景写入 `scene_registry.tsv`、capture manifest 与 `UI_PARITY_AUDIT.md`。
- **验收依据**：每个场景有 headless 行为锚 + 真实 capture 行；底/右边界无裁切；图/表在缺测时保留 gap；四端场景 Token 一致；`scene_registry_guard.py`、`parity-evidence`、`visual_capture_coverage.py` 全绿。
- **依赖**：`UIFRAME-157`。

### GPUI-0801 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: gpui]：GPUI 诊断工作台（对比、祖先、依赖图、启动链）
- 波次：0.8.0 四端诊断工作台
- **范围**：新增快照对比视图、进程祖先时间线、服务依赖图与跨平台启动关键链；所有图/表消费 `UIFRAME-157` 的 projection；缺失节点、未知边、PID 复用、启动阶段不可用均有可见 typed 说明。
- **验收依据**：`DIAG-0801/0803/0804/0805` 场景可见；行为测试覆盖缺测/环依赖/身份变化；真实 capture 覆盖标准与 compact；不把单点当趋势、不把缺失补零。
- **依赖**：`DIAG-0801/0803/0804/0805`、`UIFRAME-157/158`。

### GPUI-0802 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: gpui]：GPUI 诊断工作台（trace、SMART、热功耗、脱敏导出）
- 波次：0.8.0 四端诊断工作台
- **范围**：新增 Chrome Trace/Perfetto 导出入口与进度/失败反馈、SMART 健康趋势、热/功耗/频率关联视图、诊断包脱敏预览与导出；导出前展示字段清单，失败保留 typed 回执。
- **验收依据**：`DIAG-0802/0806/0807/0809` 场景可见；Trace 可被外部工具打开；SMART 设备热插拔断开序列；关联图缺测保留 gap；脱敏预览零敏感字段泄漏。
- **依赖**：`DIAG-0802/0806/0807/0809`、`UIFRAME-157/158`。

### ICED-0801 `OPEN` [line: iced] [version: 0.8.0] [kind: feature] [target: iced]：Iced 诊断工作台（对比、祖先、依赖图、启动链）
- 波次：0.8.0 四端诊断工作台
- **范围**：按 GPUI 同场景实现快照对比、祖先时间线、服务依赖图与启动关键链；使用 Iced 原生表格/画布/滚动组件，不复制 projection；新增场景进入 198 场景矩阵。
- **验收依据**：同场景 GPUI-vs-Iced 对照；`DIAG-0801/0803/0804/0805` 可见；缺测/环依赖/身份变化有行为断言；真实 capture 覆盖标准与 compact。
- **依赖**：`DIAG-0801/0803/0804/0805`、`UIFRAME-157/158`。

### ICED-0802 `OPEN` [line: iced] [version: 0.8.0] [kind: feature] [target: iced]：Iced 诊断工作台（trace、SMART、热功耗、脱敏导出）
- 波次：0.8.0 四端诊断工作台
- **范围**：实现 trace 导出、SMART 趋势、热/功耗/频率关联与脱敏预览；导出动作走共享 application 命令与确认门，Iced 只负责选择、进度和结果展示。
- **验收依据**：`DIAG-0802/0806/0807/0809` 可见；Trace 可外部打开；脱敏预览零泄漏；真实 capture 与 GPUI 同语义。
- **依赖**：`DIAG-0802/0806/0807/0809`、`UIFRAME-157/158`。

### TUI-0801 `OPEN` [line: tui] [version: 0.8.0] [kind: feature] [target: tui]：TUI 诊断工作台（对比、祖先、依赖图、启动链）
- 波次：0.8.0 四端诊断工作台
- **范围**：用终端表格/树/时间线承载快照对比、进程祖先、服务依赖与启动关键链；图关系用可展开树与边列表表达，不伪造像素图；`DIAG-0808` 负责告警规则编辑，不并入本条。
- **验收依据**：`DIAG-0801/0803/0804/0805` 在 80x24 与 160x48 可见；缺测/环依赖/身份变化有 TestBackend 行为断言；真实终端 capture 与 GPUI 同语义。
- **依赖**：`DIAG-0801/0803/0804/0805`、`UIFRAME-157/158`。

### TUI-0802 `OPEN` [line: tui] [version: 0.8.0] [kind: feature] [target: tui]：TUI 诊断工作台（trace、SMART、热功耗、脱敏导出）
- 波次：0.8.0 四端诊断工作台
- **范围**：提供 trace 导出、SMART 趋势、热/功耗/频率文本关联与脱敏预览；导出前显示字段清单与确认门；失败在 footer 保留 typed 原因。
- **验收依据**：`DIAG-0802/0806/0807/0809` 可见；Trace 可外部打开；脱敏预览零泄漏；真实终端 capture 与 GPUI 同语义。
- **依赖**：`DIAG-0802/0806/0807/0809`、`UIFRAME-157/158`。

### BEVY-0801 `OPEN` [line: bevy] [version: 0.8.0] [kind: feature] [target: bevy]：Bevy 诊断工作台（对比、祖先、依赖图、启动链）
- 波次：0.8.0 四端诊断工作台
- **范围**：用 Bevy 官方 UI 控件实现快照对比、祖先时间线、服务依赖图与启动关键链；新场景不得依赖未证明的光学能力，缺省使用既有 Painted/Frosted fallback。
- **验收依据**：`DIAG-0801/0803/0804/0805` 可见；焦点/滚动/键盘路径通过；真实 capture 覆盖标准与 compact；capability 声明与实际挂载一致。
- **依赖**：`DIAG-0801/0803/0804/0805`、`UIFRAME-157/158`。

### BEVY-0802 `OPEN` [line: bevy] [version: 0.8.0] [kind: feature] [target: bevy]：Bevy 诊断工作台（trace、SMART、热功耗、脱敏导出）
- 波次：0.8.0 四端诊断工作台
- **范围**：实现 trace 导出、SMART 趋势、热/功耗/频率关联与脱敏预览；导出确认与失败反馈走共享命令/反馈契约，不新增本地状态机。
- **验收依据**：`DIAG-0802/0806/0807/0809` 可见；Trace 可外部打开；脱敏预览零泄漏；真实 capture 与 GPUI 同语义。
- **依赖**：`DIAG-0802/0806/0807/0809`、`UIFRAME-157/158`。

### DEP-0801 `OPEN` [line: mainline] [version: 0.8.0] [kind: infra] [target: infra]：0.8 诊断依赖升级与导出/图形链锁步
- 波次：0.8.0 依赖治理
- **范围**：为 trace 导出、图形/时间线渲染与诊断包压缩审计新增依赖；优先复用现有 owner，不引入第二套序列化/图形库；对 `wgpu` 双链、Iced/Bevy 图形依赖、`serde`/压缩/编码库做兼容矩阵；升级后删除可消除的重复版本。
- **验收依据**：新增依赖有 owner、许可证与 advisory 记录；`cargo tree -d` 逐条有理由；Trace 导出与图形测试全绿；四端 nextest + quick gate 通过。
- **依赖**：`DIAG-0802` 设计裁决；`UIFRAME-157`。

## 0.8.0 架构隐患窗口

### UIFRAME-150 `OPEN` [line: mainline] [version: 0.8.0] [kind: arch-risk] [target: core]：Zhuge UI Kit & TaskForest 企业级 100 项后续演进批次（挂载台账）
- 波次：跨端 UI 资产求同存异与企业级质量深化（阶段一至阶段五）
- **来源**：所有者指令：连带 `libs/zhuge-ui-kit` 共同规划至少 100 项切实可行的企业级后续工作台账。
- **详细台账**：完整 100 项任务由私有台账 [zhuge_ui_kit_enterprise_100_todo.md](zhuge_ui_kit_enterprise_100_todo.md) 独占持有。
  阶段一（UIKIT-001..020）纯算法/Token；阶段二（021..040）跨框架适配器；阶段三（041..060）
  TaskManager 页面平权；阶段四（061..080）平台遥测/特权；阶段五（081..100）工程化/发布。
- **版本归属**：子项按各自 `[version: ...]` 窗口交付（001..060 为 0.7.0，061..100 为
  0.8.0）；本伞项只负责“0.8.0 前 arch-risk 清零”的截止约束，不把子项统一拖到 0.8.0。
- **验收依据**：100 项全部带 `version` / `kind` / `target`；0.8.0 前 `arch-risk` 项清零；
  未完成项必须显式改期并说明理由，不得静默留在 `OPEN`。


### UIFRAME-140 `OPEN` [line: mainline] [version: 0.8.0] [kind: arch-risk] [target: core]：公共组件求同第二轴收敛（分页 / 浮层 / 滚动条 / 时序绑定）
- **2026-11-07 R94 进展**：本条其余候选（分页轴 / 浮层 / 滚动条 / 时序绑定）此前已由 R8 / R50 / R60 等轮次分别以 PUSH 或 KEEP 收口；R94 另在 P03 主线上完成「typed vocabulary 的本地化解析只有一个 owner」（core 拥有词表键、application i18n 拥有九个具名解析器、四端硬切删除 26 个本地折叠函数与 20 处行内匹配），并新增 quick stage `i18n-vocabulary-owner` 防复发。证据：`2026-11-07-r94-i18n-vocabulary-owner-push-receipt.md`。本条仍 `OPEN`：漏斗里 `denominator` 等 P01 数值律候选尚未清零。
- **2026-11-08 R95 进展**：本条在 P01 主线上完成「百分比读数只有一个 owner」
  ——`taskforest-core::core::percent` 拥有拼写（level 整数 / rate 一位小数），
  `taskmanager-shell::presentation::percent` 拥有缺省感知读数；八个 crate 的
  254 处本地拼写（含 ICED 自建的 `percent_text` helper）删除，改为 246 个 owner
  调用点；新增 quick stage `percent-readout-owner`；顺带闭合 swap 分母 0 伪造
  `0%`、`inline-path` 门 5 处早前遗留红灯、ui-contract a11y 进程格精度误判。
  证据：`2026-11-08-r95-percent-readout-owner-push-receipt.md`。本条仍 `OPEN`：
  `denominator`（ICED `WindowSlots` ↔ Bevy `ChartSlots` 的槽位律）、
  `share_of_total`、`history_window_key` 词汇族、`accept_stream` /
  `begin_stream_attempt` 流式入口族，以及 core `MISSING_PERCENT` ↔ shell
  `MISSING_VALUE` 双 dash owner 均未收口。
- **2026-11-08 R96 进展**：P01 的 `denominator` 候选清零——
  `taskmanager-shell::presentation::ChartSlots` 成为样本窗口→像素槽位网格的
  唯一 owner（ICED `WindowSlots` 93 行、Bevy `ChartSlots` 91 行、三份对
  「单样本窗口/右缘光标/框外光标」的不同答案全部硬切）；GPUI/Iced 画布逐位
  不变、Bevy ≤1 ULP（1,628,100 组量化：max 0.000122 px、设备像素翻转率
  0.039%）；同轮把 TUI/Bevy 各写一份的「runtime 状态推进了吗」合并律收回到
  `HistoryFrontendRuntime::drain_changes()`。前端漏斗 candidates 105→104、
  exact 39→38、SHARED 3345→3350。证据：
  `2026-11-08-r96-chart-slot-and-history-drain-owner-push-receipt.md`。
  本条仍 `OPEN`：剩余 exact 全部是产品事实（夹具族 / window-capture 安装绑定
  族）或已登记 KEEP 的薄委托（`accept_stream`/`begin_stream_attempt` 委托共享的
  `ServiceLogStreamLifecycle`、`share_of_total` 委托 `interval_fraction`）。
- **2026-11-08 R97 进展**：ADR-063 词汇两族收口——`HistoryWindow` 拥有目录键
  （`i18n_key()`）与 compact token（`compact_token()`），`application::i18n`
  拥有 `history_window_label()` 与 `service_log_rejection_detail()` 两个具名
  解析器；删除 5 份前端手写 match、ICED 服务日志拒绝文案的硬编码英文（zh 显示
  英文的真违规）与 GPUI 内两处重复组合；前端漏斗 candidates 104→102、
  exact 38→37、near 62→61、SHARED 3350→3354。证据：
  `2026-11-08-r97-history-window-and-rejection-copy-owner-push-receipt.md`。
- **2026-11-08 R98 进展**：`SortCol` 的稳定 token 归 shell（`saved_views::
  sort_token`/`sort_from_token`——它同时是持久化 token 与合同行 id），删除 GPUI
  `contract_id`（28 行）与 ICED `sort_col_contract_id`（21 行）两份逐字相同的
  映射；ICED 逆映射收敛为一行委托 + 文档化的历史 `"PSS"` 容错；「swap 列可见性」
  归 `shell::presentation::swap_column_visible`（ICED/TUI 各删一份逐字相同谓词、
  GPUI 反相写法改正相，读数不变）；顺带更正「合同里没有 `Pss` 行」这一过时事实
  并让测试不再跳过该列。前端漏斗 candidates 102→101、exact 37→36、SHARED
  3354→3355。证据：`2026-11-08-r98-sortcol-token-and-swap-column-owner-push-receipt.md`。
  本条仍 `OPEN`：dash 双 owner BLOCKED 等发布窗（UIFRAME-153）、px 棘轮门
  OPEN（UIFRAME-152）。**R144 现状更正**：UIFRAME-152 已由 R129 条件③
  结清（`CLOSED`）；UIFRAME-153 仅余发布窗动作，dash 源码已硬切。
- **2026-11-08 R99 进展**：输入模态词汇收口——`taskmanager_ui_contract::InputModality`
  成为三态词汇、`shows_focus_ring()` 焦点环判据与 `transition()` 一步状态机的唯一
  owner；GPUI / ICED / Bevy 三份逐项同构的本地枚举与三份判据（合计 107 行）硬切
  删除，GPUI 的 `pub use` 转发门面一并删除；三端只保留自己的捕获接线。
  顺带闭合**早前遗留**的三处跨 crate `pub use` 转发门面（ICED/Bevy `export.rs`、
  Bevy `tray.rs`）——它们由 `taskmanager-gates` 包的 `reexport_alias_gate_test`
  判红暴露，此前列出的 nextest 范围未覆盖该包，本轮起 nextest 扩到
  `--workspace`（7118/7118）。前端漏斗 candidates 101→100、exact 36→35、
  SHARED 3355→3357。证据：
  `2026-11-08-r99-input-modality-owner-push-receipt.md`。
- **2026-11-08 R100 进展**：Performance 页布局预算折叠收口——「哪个 shape 用哪套
  band」这条产品事实归 `taskmanager-ui-contract::presentation::budget` 的
  `PerformancePageBudget::for_page_layout(layout, shape)`；GPUI / ICED 各删一份逐字
  相同的 `performance_budget_from_page_layout` 薄包装。前端漏斗 candidates 100→99、
  exact 35→34、SHARED 3357→3358。证据：
  `2026-11-08-r100-performance-budget-owner-push-receipt.md`。
- **2026-11-08 R101 进展**：两族收口——① tooltip 关闭策略归
  `taskmanager-ui-contract::overlay::tooltip_dismisses`（ICED + Bevy 各删一份逐字相同
  的本地包装）；② **属性分区词汇**归 `taskmanager-application::ProcessDetailsSection`
  （变体集/规范顺序/稳定 token/目录键/循环次序）+ `i18n::process_details_section_label`
  具名解析器（ADR-063），四端删除合计 150 行本地枚举 + 顺序表 + 键表，类型名统一；
  **无可见变化**（GPUI element id 仍 `properties-overview`、ICED focus id 仍
  `iced-details-tab-overview`）。前端漏斗 candidates 99→96、exact 34→32、near 61→60、
  SHARED 3358→3364；全仓 nextest 7123/7123；quick gate 全绿。证据：
  `2026-11-08-r101-tooltip-and-details-section-owner-push-receipt.md`。
- **2026-11-08 R101b 进展（私有裁决账对账）**：`.private/evidence/frontend-duplicate-families.json`
  把 R99–R101 已收口的四组指纹仍挂在旧族上；本轮新增四个 CLOSED_PUSH 族
  （输入模态 / Performance 预算 / tooltip 策略 / 属性分区词汇），`UIK-R87-P02`、`P03`
  随上游工作落地改判 CLOSED_PUSH，残留命中登记为可复核的 KEEP 族
  （`UIK-R101-F10` 一行委托绑定、`UIK-R101-F11` 无关构造器近形配对）；
  `UIK-R87-P01` 保持开放，理由改写为「四个残留命中是无关小函数的配对，待逐条复核」。
  裁决门 `status=pass candidates=96 unclaimed=0 violations=0`。
- **2026-11-08 R102 进展**：R98 之后仍漏网的两份排序列 token 副本收口——TUI
  `preferences.rs` 的 16 臂 `sort_token` + 18 臂 `sort_from_token`（47 行）与 Bevy
  `projection.rs` 的 16 臂 `contract_token`（20 行）删除，改绑
  `shell::saved_views::sort_token`；新增 `sort_from_legacy_token` 独家持有历史拼写
  （`PSS`/`State`），canonical 逆映射保持严格、保存视图导入仍 fail-closed；
  TUI 那条「兼容 GPUI token」的过时注释随之消失。前端漏斗 candidates 96→95、near 60→59；
  全仓 nextest 7125/7125；quick gate 全绿。证据：
  `2026-11-08-r102-sort-column-token-owner-push-receipt.md`。
- **2026-11-08 R103 进展**：图表读出收口——「latest/avg/peak」的统计量集合、顺序、
  目录词与 reduction 字段绑定归 `shell::presentation::graph_readout`
  （typed `GraphSummaryItem` + `graph_summary_item_label/items/value/text`）；
  ICED ×2、TUI ×2、Bevy ×2 的文本折叠、Bevy 本地 `SummaryItem` 枚举、GPUI 的
  widget 行绑定与 `disk_stats.rs` 两份内联 reduction 全部改绑 owner。前端漏斗
  candidates 95、exact 32、near 59（`22de96f5572f27cc` 消失）、SHARED 3365→3370；
  全仓 nextest 7130/7130；quick gate 全绿。证据：
  `2026-11-08-r103-graph-readout-owner-push-receipt.md`。
- **2026-11-08 R103b 进展（P01 闭合）**：`UIK-R87-P01`（共享数值投影律）闭合——
  16 个指纹中 12 个已随 R94/R95/R96 的 owner 落地消失；剩余 8 个 near 命中逐条复核
  后全部是 8–11 token 小函数的形状碰撞（图表投影 ↔ 导航条同步、主题混合 ↔ 图表投影、
  tooltip/焦点行 ↔ 导航条同步、搜索框 ↔ 序列投影），登记为 KEEP 族 `UIK-R103-F13`
  并写明复发触发条件。至此台账 25 个族全部闭合：13 CLOSED_PUSH + 12 KEEP。
  裁决门 `status=pass candidates=95 unclaimed=0 violations=0`。
- **2026-11-08 R104 进展**：图表数据窗口收口——渲染窗口钳制（2..=600）与尾部切片
  （最新 N 个样本）归 `shell::presentation::graph_window`（上限派生自遥测库有界环
  `MAX_HISTORY_CAPACITY`）；GPUI `graph_capacity`、ICED `newest_tail` +
  `MAX_HISTORY_CAPACITY`、TUI `recent_window_with` 共三份副本删除。前端漏斗
  candidates 95→94、exact 32→31；跨产品漏斗 315→314（TF `graph_capacity` ↔ MF
  `clamp_keep` 随 TF 侧落地消失，已登记 CLOSED_PUSH）；全仓 nextest 7132/7132；
  quick gate 全绿。证据：`2026-11-08-r104-graph-window-owner-push-receipt.md`。
- **2026-11-08 R105 进展**：图表布局词汇收口——「Full 预算下扩展图表是否渲染」
  归 `PerformanceChartInventory::includes_extended_charts()`；四份本地枚举
  （GPUI ×2 + ICED ×2）与其逐字相同的 `for_inventory` 映射删除，GPUI 的渲染态
  直接携带共享 inventory，ICED 的 `engine_charts` 成为收 inventory 的自由折叠。
  前端漏斗 candidates 94→93、exact 31→30、SHARED 3372→3373；全仓 nextest
  7132/7132；quick gate 全绿。证据：
  `2026-11-08-r105-chart-inventory-owner-push-receipt.md`。
- **2026-11-08 R106 进展**：新开**类型级扫描轴**——扫描器
  （`.private/tools/r106_type_level_duplicate_scan.py`，修正 `re.MULTILINE` 缺陷 +
  剥注释防 doc 误报）在四前端 + 共享层找到 47 个跨 crate 同名类型，逐字段分诊：
  43 族 KEEP（形状/字段本质不同），唯一逐字段同形的 GPUI/ICED frame-timing `Sink`
  状态机（7 字段 + observe 主体，仅 identity/receipt env/hook 文案三处不同）连
  进程级 OnceLock 全局一并推到 owner `taskmanager_app_host::frame_timing_sink`
  （`FrameTimingSink` + `observe_opt_in_frame`）；GPUI 106→34 行、ICED 110→44 行，
  TUI/BEVY 形状本质不同不动；+3 条 headless 行为测试（首帧诚实 null、稳态
  interval、超预算绑定 receipts）；残留纯绑定 shim 登记 `UIK-R106-F14`（KEEP，
  家族账 25→26）。**无可见变化**（soak-only）。前端漏斗 candidates 94、exact 31
  （+1 为 shim 本体）、SHARED 3373；adjudication pass 0 unclaimed；跨产品
  315→313、r58 pass、delta guard pass、census pass；全仓 nextest 7135/7135（+3）；
  quick gate 全绿（fmt 首轮抓格式，修正后 clean）。证据：
  `2026-11-08-r106-frame-timing-sink-owner-push-receipt.md`。
- **2026-11-08 R107 进展**：UIFRAME-152 条件①②落地——GPUI/UI raw `px(<literal>)`
  棘轮门（详见 UIFRAME-152 条目：187 组合逐条分类台账 + 新增/增长/失效三态即红的
  quick 三 stage；18 条 spacing-debt 为条件③迁移基线）。函数级 exact 31 复核确认
  全为 owner 单行委托；`motion_durations` ×4 显式焊接从 F04 模式巧合认领改为
  `UIK-R107-F15` 专族（家族账 26→27）。**无可见变化**（零 Rust 改动）；quick gate
  clean 153s。证据：`2026-11-08-r107-px-ratchet-gate-receipt.md`。
- 波次：共享 UI 收敛（承接 zhuge-ui-core 0.1.5 的 `row_page` + `easing`）
- **来源**：`.private/plans/2026-11-05-shared-ui-convergence-ledger.md` 未闭合候选 1–7。
- **范围与实现**：
  1. `row_page` 增 page-number 轴（`page_count`/`max_page`/`clamped_page`/`page_bounds`/`page_of_index`），
     迁 MusicFrog `rules::view` 四函数与 `connections_window` 内联重复（TODO-102）；
  2. `zhuge-ui-kit-iced::surface::state_panel` 标题/消息改可选契约，删 TF 侧 `f32::EPSILON` 消隐技巧（TODO-103）；
  3. 抽滚动条轨道/滑块纯几何与浮层定位轴（TF Bevy/GPUI/Iced/TUI 四方先做差异枚举再定 owner，TODO-104/105）；
  4. `EasingClass` 数值绑定归一到 `zhuge-ui-core::easing`，先出 capture 对照，再决定统一或参数化（TODO-101）；
  5. ~~Bevy badge/card/tree/virtual-scroll 场景与 kit-bevy owner 的重叠度逐条判定（TODO-110~112）~~ **已完成（第七轮 R13：kit-bevy 0.4.0 删除 badge/tree/virtual_scroll/navigation 全部孤儿与门面，带宽算术下沉 core 0.1.7 `max_band_rows`）**；
  6. 建 owner 重复度机械门：第二套解算器/第二套窗公式/同常量重复定义即失败（TODO-108）。
- **验收依据**：每条只能以三选一结论收口（`PUSH` 已发布并两产品跟随 / `KEEP` 差异类别+承载测试+触发条件 / `BLOCKED` 转 TODO），
  全部记入台账；台账无未闭合 `PUSH` 候选且判据四条成立，方可申报"推无可推"。
- **前置**：kit 发布纪律（本地覆盖已可验证工作树）；四端与两产品测试基线已全绿。


### UIFRAME-141 `OPEN` [line: mainline] [version: 0.8.0] [kind: arch-risk] [target: core]：公共组件求同第三轴（药丸几何 / 滚动条 / 浮层定位 / 算术唯一性门）
- 波次：共享 UI 收敛（承接 kit-bevy 0.4.0 + core 0.1.7 的第七轮 R13）
- **来源**：`.private/plans/2026-11-05-shared-ui-convergence-ledger.md` 未闭合候选 3、4、5、12 与
  `.private/plans/2026-11-06-band-rule-orphan-purge-release-receipt.md` 的"未做"一节。
- **范围与实现**：
  1. ~~**药丸/chip 唯一权威**（TODO-122→123）~~ **已审结=KEEP（第九轮）**：真药丸 TF 2 / MF 2，形状与策略各异；不新增第三个盒构造器（旧清点"约 6 处"被证伪）。可选产品内整洁转 TODO-132。原计划：TF Bevy 约 6 处自写药丸几何先在一处收口
     （建立在 kit `card_surface_scene` 零边框用法上），再与 MF `stat_chip`/`status_badge` 做跨产品判定；
     只有在两侧都证明同一事实时才允许第二个 kit API——单消费者几何不进 kit 是本轮定下的边界。
  2. ~~**滚动条轨道/滑块纯几何**（TODO-104）~~ **已审结=KEEP（第九轮）**：TF Bevy/MF/TF GPUI 都把 thumb 尺寸交给原生控件，无共同算术可上收。原判据素材：TF Bevy `widgets/scrollbar.rs`、GPUI
     `taskmanager-ui/primitives/scrollbar.rs`、MF 对应件；先枚举三处现存差异并写明必要理由。
  3. ~~**浮层定位轴**（TODO-105）~~ **已审结=KEEP（第九轮）**：翻转/钳制属原生 Popover 权威；残留封顶策略差异转 TODO-131（需 capture）。原判据素材：TF Bevy `widgets/menu.rs`、GPUI overlay/tooltip、Iced popover、
     TUI `centered_popup`（终端格特例需判定留 TUI 还是参数化）。
  4. ~~**算术唯一性机械门**（TODO-125）~~ **已完成（core 0.1.8，R14）**：`UIK-BAND-001..002` 随 crate 发布，两产品 vendor + 零存量台账 + 自证；剩余同族规则转 4b。
  4b. **律法执行器去重**（TODO-129/128）：退役两产品遗留的 `bevy_bsn_guard`/`bevy_rem_guard` 三份并存状态（本轮实证 MF 遗留门把共享律法允许的 `window.top/bottom` spacer 判红）；并把门扩展到「同一几何被两处实现」「同一常量两处定义」「第二套解算器」。
  5. **MF key/value 行收敛到 `stat_row_scene`**：把 MF 内联的 label/value `SpaceBetween` 行收进
     已有权威，使 `stat_row_scene` 从单消费者变跨产品；先出差异清单，避免把不同事实强行合并。
  6. ~~**`visible_window` 适配器**（TODO-124）~~ **已闭合（R16，core 0.1.10）**：适配器实为 6 份，core 补 `visible_for_rows`/`visible_for_sticky_rows` 并等价性测试后全部删除。
  7. ~~**值归一化审计**（TODO-133）~~ **已闭合（R17/R18：core 0.1.11 `value::interval_fraction` + 0.1.12/0.1.13 门）**：
     结构普查共 13 处手写投影全部交回 owner（TF 10 / MF 3），退化答案改为调用方显式 `flat`；
     `slider_fraction` 判 KEEP（Bevy 官方 `SliderRange::thumb_position` 原生权威）；`progress.rs` 的裸 `clamp(0,1)`
     判为"已归一比例的钳制"（TODO-143 复核）。门补严后又抓到第 13 处（MF `tsdb::TimeTravelScrubber::fraction`）。
  7b. **标量线性混合唯一律**（**已完成，R20：core 0.1.14 + `tools/check_scalar_mix.py`**）：13 处 `A + (B - A) * t`
     中 11 处是同一事实的重复 ⇒ 交回 `easing::lerp`（逐位保真），owner 自己体内的 `interpolate` 也改走 `lerp`；
     逐分量色/向量混合与 f64 补间判为不同事实/需破坏线，分别留 TODO-149/148。
  8. **浮层封顶策略**（TODO-131）：45vh 相对封顶 vs 360px 绝对封顶，先出 capture 对照再统一或声明差异。
- **验收依据**：每条仍以三选一收口（`PUSH` 发布并两产品跟随 / `KEEP` 差异类别 + 承载测试 + 触发条件 /
  `BLOCKED` 转 TODO），逐条入账；台账开放候选清零且判据四条成立，才可申报"推无可推"。
- **操作纪律（本轮事故换来）**：带 `trap` 清理的脚本（`verify_consumers.sh` 会 enable local_patch 并在退出时
  disable + 还原 Cargo.lock）**不要用 `nohup … &` 启动**——会话一杀进程就带着 trap 一起没，
  结果是 `~/.cargo/config.toml` 残留 override（后续所有产品构建都悄悄走本地路径）与 `.bak` 锁文件残留。
  必须前台长跑 + 分段轮询；跑完核验 `local_patch.py status` = disabled、两产品锁为 registry 源、无 `.bak` 残留。
- **前置**：R13 已发布（core 0.1.7 / kit-bevy 0.4.0，两产品 pin 一致）；无外部条件阻断。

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
- 波次：0.9.0 四端运维面
- **背景**：exporter、计划任务、告警路由、远程主机与多主机清单都需要“默认关闭、显式开启、可审计”的同意门；四端不能各自发明开关和警告文案。
- **范围**：定义运维设置词汇、风险等级、同意门、状态/失败投影与多主机身份展示规则；在 `taskmanager-ui-contract` 登记 FeatureId 与场景；明确远程只读、无 shell、无隐式提权。
- **验收依据**：四端共享同一设置/同意/状态投影；默认关闭；敏感字段脱敏；每个开关有审计回执；场景与 capture 行登记。
- **依赖**：`OPS-0901..0908`。

### GPUI-0901 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: gpui]：GPUI 本机运维面（exporter、计划、路由、保留、恢复）
- 波次：0.9.0 四端运维面
- **范围**：新增本机运维设置/状态页，承载 exporter 开关与端点、计划任务、告警路由/静默、历史保留、崩溃恢复与升级状态；所有开关走 `UIFRAME-159` 同意门，默认关闭。
- **验收依据**：`OPS-0901..0905` 可见；默认关闭；失败/跳过/权限不足有 typed 反馈；敏感字段脱敏；真实 capture 与审计回执。
- **依赖**：`OPS-0901..0905`、`UIFRAME-159`。

### GPUI-0902 `OPEN` [line: mainline] [version: 0.9.0] [kind: feature] [target: gpui]：GPUI 只读远程与多主机清单
- 波次：0.9.0 四端运维面
- **范围**：新增远程主机添加/校验/连接状态、只读快照与历史查看、多主机清单；明确“只读”标识与主机身份，不提供远程控制入口。
- **验收依据**：`OPS-0906/0907` 可见；主机密钥变化/认证失败/超时/版本不匹配有 typed 失败；无远程 shell/写操作；真实双机 capture。
- **依赖**：`OPS-0906/0907`、`UIFRAME-159`。

### ICED-0901 `OPEN` [line: iced] [version: 0.9.0] [kind: feature] [target: iced]：Iced 本机运维面（exporter、计划、路由、保留、恢复）
- 波次：0.9.0 四端运维面
- **范围**：按 GPUI 同场景实现本机运维设置/状态页；Iced 只负责控件与布局，设置/同意/审计走共享合同；新增场景进入 198 场景矩阵。
- **验收依据**：`OPS-0901..0905` 可见；默认关闭；同场景 GPUI-vs-Iced 对照；真实 capture 与审计回执。
- **依赖**：`OPS-0901..0905`、`UIFRAME-159`。

### ICED-0902 `OPEN` [line: iced] [version: 0.9.0] [kind: feature] [target: iced]：Iced 只读远程与多主机清单
- 波次：0.9.0 四端运维面
- **范围**：实现远程主机校验/状态、只读快照/历史与多主机清单；不提供远程控制；所有失败走共享 typed 结果。
- **验收依据**：`OPS-0906/0907` 可见；失败态完整；无远程 shell/写操作；真实双机 capture。
- **依赖**：`OPS-0906/0907`、`UIFRAME-159`。

### TUI-0901 `OPEN` [line: tui] [version: 0.9.0] [kind: feature] [target: tui]：TUI 本机运维面（exporter、计划、路由、保留、恢复）
- 波次：0.9.0 四端运维面
- **范围**：以终端表单/状态表承载本机运维设置与状态；同意门保留键盘确认与风险文案；失败/跳过在 footer 保留 typed 原因。
- **验收依据**：`OPS-0901..0905` 在 80x24/160x48 可见；默认关闭；TestBackend 行为测试 + 真实终端 capture。
- **依赖**：`OPS-0901..0905`、`UIFRAME-159`。

### TUI-0902 `OPEN` [line: tui] [version: 0.9.0] [kind: feature] [target: tui]：TUI 只读远程与多主机清单
- 波次：0.9.0 四端运维面
- **范围**：以主机列表 + 只读快照/历史详情承载远程观察；明确只读标识，不提供远程控制；主机密钥/认证/超时错误可见。
- **验收依据**：`OPS-0906/0907` 可见；无远程 shell/写操作；真实双机 terminal capture。
- **依赖**：`OPS-0906/0907`、`UIFRAME-159`。

### BEVY-0901 `OPEN` [line: bevy] [version: 0.9.0] [kind: feature] [target: bevy]：Bevy 本机运维面（exporter、计划、路由、保留、恢复）
- 波次：0.9.0 四端运维面
- **范围**：用官方 Bevy UI 控件实现本机运维设置/状态页；同意门/审计/设置走共享合同；新场景使用既有 Painted/Frosted fallback，不抬高光学能力。
- **验收依据**：`OPS-0901..0905` 可见；默认关闭；焦点/滚动/键盘路径通过；真实 capture 与审计回执。
- **依赖**：`OPS-0901..0905`、`UIFRAME-159`。

### BEVY-0902 `OPEN` [line: bevy] [version: 0.9.0] [kind: feature] [target: bevy]：Bevy 只读远程与多主机清单
- 波次：0.9.0 四端运维面
- **范围**：实现远程主机校验/状态、只读快照/历史与多主机清单；不提供远程控制；失败态走共享 typed 结果。
- **验收依据**：`OPS-0906/0907` 可见；无远程 shell/写操作；真实双机 capture。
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
- **范围**：四端 `.app` 打包、Developer ID 签名、notarization、安装/卸载与 Gatekeeper 验证；无证书时只产出明确标注的未签名预发布包。
- **验收依据**：macOS 原生 runner + Apple Developer 证书；四端安装/启动/卸载 receipt；`spctl`/notarization 回执；release 矩阵更新。
- **blocker**：需要 macOS 原生环境与证书；Linux 不能替代。

### REL-1003 `OPEN` [line: mainline] [version: 1.0.0] [kind: release] [target: infra]：Windows 签名与 SmartScreen
- 波次：1.0.0 稳定与生态
- **范围**：四端 MSI 的 Authenticode 签名、升级/卸载、SmartScreen 适配与签名轮换；无证书时明确标注未签名预发布包。
- **验收依据**：Windows 原生 runner + 代码签名证书；四端安装/升级/卸载 receipt；签名校验与 SmartScreen 结果；release 矩阵更新。

### REL-1004 `OPEN` [line: mainline] [version: 1.0.0] [kind: test] [target: core]：无障碍审计
- 波次：1.0.0 稳定与生态
- **范围**：GPUI/Iced 的键盘、焦点、屏幕阅读器与 TUI 终端可达性逐场景复核；覆盖 59 个场景、模态/浮层/表格/图表/设置；修复项回写各端。
- **验收依据**：每端逐场景审计表；键盘全路径无陷阱；屏幕阅读器可读名称/角色/状态；TUI 低色彩/无 Unicode 可用；真实 capture + 行为测试。

### REL-1005 `OPEN` [line: mainline] [version: 1.0.0] [kind: test] [target: core]：性能与规模预算
- 波次：1.0.0 稳定与生态
- **范围**：10,000 进程、144Hz、长历史、多主机与四端同时运行场景的 CPU/内存/帧时间/句柄预算；建立回归门与设备/方法/基线记录。
- **验收依据**：四端真实设备 receipt；预算超限即红；浸泡测试 ≥72h；无 UI 线程阻塞 I/O；历史/告警/导出不拖垮采集。

### REL-1006 `OPEN` [line: mainline] [version: 1.0.0] [kind: test] [target: core]：安全审计
- 波次：1.0.0 稳定与生态
- **范围**：特权 helper、IPC、远程只读、导出脱敏、供应链与更新链的威胁模型；审计四个 unsafe 边界；检查权限最小化、重放/篡改/注入与凭据处理。
- **验收依据**：独立审计报告；高危/中危清零或有 owner 接受记录；fuzz/静态扫描/依赖审计全绿；远程与特权路径有负面测试。

### REL-1007 `OPEN` [line: mainline] [version: 1.0.0] [kind: feature] [target: core]：首次运行与演示数据
- 波次：1.0.0 稳定与生态
- **范围**：确定性 demo 数据、首次运行引导、空状态、隐私说明与支持矩阵；demo 不暴露真实主机，不冒充 live 采集；四端一致。
- **验收依据**：首次运行全流程行为测试；demo provenance 明确；空状态无假 0；隐私说明覆盖本地/远程/导出；真实 capture。

### REL-1008 `OPEN` [line: mainline] [version: 1.0.0] [kind: release] [target: infra]：1.0 发布就绪
- 波次：1.0.0 稳定与生态
- **范围**：发布清单、回滚方案、支持矩阵、CHANGELOG、升级/降级路径与所有者签收；四端三平台逐格证据；不夹带新平台能力。
- **验收依据**：支持矩阵逐格 PASS/明确不支持；发布/回滚演练；附件计数与校验和；所有者签收。

### REL-1009 `OPEN` [line: mainline] [version: 1.0.0] [kind: release] [target: infra]：1.x 维护与安全补丁承诺
- 波次：1.0.0 稳定与生态
- **范围**：定义 1.x 支持窗口、安全补丁 SLA、CVE 响应、依赖升级节奏与 LTS 策略；明确 1.0 后不破坏公开契约的边界。
- **验收依据**：书面政策 + 发布流程；安全补丁演练；依赖升级/回滚记录；支持窗口在 README/RELEASE 中可查。

### UIFRAME-160 `OPEN` [line: mainline] [version: 1.0.0] [kind: docs] [target: core]：1.0 四端 UI 合同冻结与支持矩阵
- 波次：1.0.0 四端稳定化
- **范围**：冻结 59 场景 Token、FeatureId、组件能力、主题/图标/字体合同与四端支持矩阵；明确 `AcceptedDifference`/`Unsupported` 的 owner 声明与复审日期；删除过期实验入口。
- **验收依据**：合同清单与四端声明一致；无 `Pending` 场景；支持矩阵逐格有证据；过期实验入口清零；文档链接与 parity 门全绿。

### GPUI-1001 `OPEN` [line: mainline] [version: 1.0.0] [kind: test] [target: gpui]：GPUI 无障碍与键盘全路径收口
- 波次：1.0.0 四端稳定化
- **范围**：按 `REL-1004` 审计 GPUI 全部场景的焦点顺序、模态陷阱、屏幕阅读器名称/角色/状态、高对比度与 reduced-motion；修复项进入同一批。
- **验收依据**：逐场景审计表；键盘全路径无陷阱；AccessKit 节点断言；真实 capture；无仅鼠标可达场景。

### GPUI-1002 `OPEN` [line: mainline] [version: 1.0.0] [kind: test] [target: gpui]：GPUI 性能、规模与长驻留预算
- 波次：1.0.0 四端稳定化
- **范围**：10,000 进程、144Hz、长历史、多主机与 72h 长驻留下的帧时间、内存、句柄与重绘预算；把预算接入回归门。
- **验收依据**：真实设备 receipt；超预算即红；空闲无额外 pass；大列表滚动/筛选不阻塞；长驻留无泄漏。

### GPUI-1003 `OPEN` [line: mainline] [version: 1.0.0] [kind: feature] [target: gpui]：GPUI 首次运行、演示数据与支持矩阵
- 波次：1.0.0 四端稳定化
- **范围**：首次运行引导、确定性 demo、空状态、隐私说明与支持矩阵入口；demo 与 live 明确区分；不暴露真实主机。
- **验收依据**：首次运行全流程行为测试；demo provenance 可见；空状态无假 0；真实 capture。

### ICED-1001 `OPEN` [line: iced] [version: 1.0.0] [kind: test] [target: iced]：Iced 无障碍与键盘全路径收口
- 波次：1.0.0 四端稳定化
- **范围**：按 `REL-1004` 审计 Iced 全部场景；重点补齐焦点环、模态陷阱、屏幕阅读器桥与高对比度；修复项进入同一批。
- **验收依据**：逐场景审计表；键盘全路径无陷阱；真实 capture；无仅鼠标可达场景。

### ICED-1002 `OPEN` [line: iced] [version: 1.0.0] [kind: test] [target: iced]：Iced 性能、规模与长驻留预算
- 波次：1.0.0 四端稳定化
- **范围**：10,000 进程、144Hz、长历史、多主机与 72h 长驻留下的帧时间、内存、句柄与重绘预算；把预算接入回归门。
- **验收依据**：真实设备 receipt；超预算即红；大列表滚动/筛选不阻塞；长驻留无泄漏。

### ICED-1003 `OPEN` [line: iced] [version: 1.0.0] [kind: feature] [target: iced]：Iced 首次运行、演示数据与支持矩阵
- 波次：1.0.0 四端稳定化
- **范围**：首次运行引导、确定性 demo、空状态、隐私说明与支持矩阵入口；demo 与 live 明确区分；不暴露真实主机。
- **验收依据**：首次运行全流程行为测试；demo provenance 可见；空状态无假 0；真实 capture。

### TUI-1001 `OPEN` [line: tui] [version: 1.0.0] [kind: test] [target: tui]：TUI 无障碍与终端可达性收口
- 波次：1.0.0 四端稳定化
- **范围**：按 `REL-1004` 审计 TUI 全部场景；覆盖低色彩/无 Unicode、窄终端、焦点/光标、帮助/快捷键与屏幕阅读器文本；修复项进入同一批。
- **验收依据**：逐场景审计表；80x24/160x48 全路径；低色彩/无 Unicode 可用；真实终端 capture。

### TUI-1002 `OPEN` [line: tui] [version: 1.0.0] [kind: test] [target: tui]：TUI 性能、规模与长驻留预算
- 波次：1.0.0 四端稳定化
- **范围**：10,000 进程、长历史、多主机与 72h 长驻留下的帧时间、内存、句柄与重绘预算；把预算接入回归门。
- **验收依据**：真实终端 receipt；超预算即红；大列表滚动/筛选不阻塞；长驻留无泄漏。

### TUI-1003 `OPEN` [line: tui] [version: 1.0.0] [kind: feature] [target: tui]：TUI 首次运行、演示数据与支持矩阵
- 波次：1.0.0 四端稳定化
- **范围**：首次运行引导、确定性 demo、空状态、隐私说明与支持矩阵入口；demo 与 live 明确区分；不暴露真实主机。
- **验收依据**：首次运行全流程行为测试；demo provenance 可见；空状态无假 0；真实终端 capture。

### BEVY-1001 `OPEN` [line: bevy] [version: 1.0.0] [kind: test] [target: bevy]：Bevy 无障碍与键盘全路径收口
- 波次：1.0.0 四端稳定化
- **范围**：按 `REL-1004` 审计 Bevy 全部场景的焦点、模态、屏幕阅读器节点、高对比度与 reduced-motion；修复项进入同一批。
- **验收依据**：逐场景审计表；键盘全路径无陷阱；AccessKit 节点断言；真实 capture；无仅鼠标可达场景。

### BEVY-1002 `OPEN` [line: bevy] [version: 1.0.0] [kind: test] [target: bevy]：Bevy 性能、规模与长驻留预算
- 波次：1.0.0 四端稳定化
- **范围**：10,000 进程、144Hz、长历史、多主机与 72h 长驻留下的帧时间、内存、句柄与重绘预算；把预算接入回归门。
- **验收依据**：真实设备 receipt；超预算即红；大列表滚动/筛选不阻塞；长驻留无泄漏。

### BEVY-1003 `OPEN` [line: bevy] [version: 1.0.0] [kind: feature] [target: bevy]：Bevy 首次运行、演示数据与支持矩阵
- 波次：1.0.0 四端稳定化
- **范围**：首次运行引导、确定性 demo、空状态、隐私说明与支持矩阵入口；demo 与 live 明确区分；不暴露真实主机。
- **验收依据**：首次运行全流程行为测试；demo provenance 可见；空状态无假 0；真实 capture。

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
