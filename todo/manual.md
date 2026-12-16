# 人工验证台账：外部设备、实机回执与人工签字

> 本台账单列**需要外部设备、实机环境或人工签字**才能闭环的条目。它们不排期、不退出，
> 也**不阻塞任何版本窗口的关闭**：窗口按代码、契约与可离线验证的证据结案；设备回执与
> 人工复核在恢复条件具备时在这里单独销账。
>
> 实现工作不因此停摆：对应的代码与接线照常留在 [future.md](future.md) 的版本窗口里推进，
> 窗口验收只要求代码交付、契约/fixture 证据与四端接线，不以本台账条目为前置。
>
> 归口：本台账是"外部设备 + 人工验证"的唯一归口；[future.md](future.md) 不再重复承载
> 同类条目。流转协议见 [README.md](README.md)。

## 台账规则

1. 每条 header 必须带 `[line: ...] [version: external] [kind: ...] [target: ...]`，状态
   一律 `BLOCKED`——它们在等待外部条件，不是在排期。
2. 每条必须写**精确 blocker** 与**恢复条件**：谁提供什么设备或签字、拿到后跑哪条路径、
   收据落在哪里。
3. 恢复条件成立时整条迁入对应版本窗口，或直接销账为 `DONE` 并迁入
   [archive.md](archive.md)；不复制任务正文。
4. **不阻塞窗口关闭**：任何版本窗口的退出条件不得以本台账条目为前置；平台事实的窗口
   验收只看代码、契约与可离线验证的证据。

## 0.7 平台事实的实机回执

### RECV-0701 `BLOCKED` [line: mainline] [version: external] [kind: test] [target: platform-macos]：macOS 实机回执批次（显示 / GPU / 打开文件 / 身份令牌 / 控制面）
- 波次：0.7 平台事实 · 实机回执
- **覆盖事实**：`PLAT-0701`（macOS 静态显示与 GPU 身份）、`PLAT-0704`（macOS 进程打开
  文件）、`PLAT-0705`（macOS 精确进程身份令牌）、`PLAT-0707`（macOS 进程控制面解锁）。
- **背景**：这四条的实现工作在 0.7.0 窗口内照常推进，窗口验收只要求代码交付、契约与
  fixture 证据；**实机回执不作为窗口关闭的前置**，单独在本台账跟踪。
- **精确 blocker**：需要一台可运行 macOS 的主机（或 macOS runner）；当前 Linux 工作站
  无法运行 Darwin 原生路径，`proc_pidinfo` 与 IOKit/CoreGraphics 边界拿不到真实 receipt。
- **恢复条件**：拿到 macOS 主机后跑一次回执批次，逐事实核对：连接器/厂商/型号/序列号/
  首选 timing/HDR 逐字段有来源；FD 清单覆盖普通文件、目录、socket、pipe、已删除文件与
  进程退出；身份 token 在 PID 复用与快速退出下稳定；错 token 不产生任何桌面或控制副作用。
  收据脱敏后归档，并按事实逐条回填 `PLAT-0701`/`0704`/`0705`/`0707` 的回执栏。
- **不做**：不以 Linux 交叉编译、fixture 或设备存在替代实机回执；不因缺回执把窗口条目
  标成未完成。

### RECV-0702 `BLOCKED` [line: mainline] [version: external] [kind: test] [target: platform-windows]：Windows 实机回执批次（服务事件日志 / 进程打开文件）
- 波次：0.7 平台事实 · 实机回执
- **覆盖事实**：`PLAT-0702`（Windows 服务事件日志）、`PLAT-0703`（Windows 进程打开文件）。
- **背景**：这两条的能力代码与 provider 接线已在 Windows 审计边界交付，0.7.0 窗口内做的是
  清单对齐、边界复核与四端 capture；**实机回执不作为窗口关闭的前置**。
- **精确 blocker**：需要一台可运行 Windows 的主机（或 Windows runner）；当前 Linux 工作站
  无法运行 `winevtapi` 与句柄枚举路径，Wine 不能替代。
- **恢复条件**：拿到 Windows 主机后跑一次回执批次，逐条核对：服务启动/停止/失败/日志轮转
  与清空各有事件身份（provider、event id、record id、level、timestamp），快照与实时流不
  重复、不丢 record id；打开文件清单覆盖普通文件、目录、管道、删除中文件与 PID 复用，
  无权限/受保护进程返回 typed 原因。收据脱敏后归档并回填 `PLAT-0702`/`PLAT-0703`。
- **不做**：不以 Linux 侧结果或 Wine 代替 Windows 收据。

### INFRA-0702 `BLOCKED` [line: mainline] [version: external] [kind: infra] [target: infra]：0.7 三平台实机回执环境与回执批次编排
- 波次：0.7 平台事实 · 回执环境
- **阻塞原因**：需要所有者提供 Windows/macOS 实机或自托管 runner 通道；`REL-0611`
  （macOS 发行面）同源阻塞——当前发布矩阵没有 macOS job，`portability.yml` 只有月度 advisory。
- **范围**：落实可用的 Windows/macOS 实机或 runner 通道（复用 `portability.yml` 与手工
  Rehearsal 路径）；定义三平台回执的落盘目录、命名、脱敏规则与归档位置；回执批次挂在
  `RECV-0701`/`RECV-0702` 之下执行。
- **验收依据**：至少一次 Windows 与一次 macOS 的回执批次成功落盘并可复核；回执文件不进
  公开 Git 历史；缺失回执的平台在台账里显式保持 `BLOCKED`，不被静默跳过。
- **明确不做**：不以 Linux 交叉编译、fixture 或设备存在证明实机 receipt；不为了跑通回执
  放宽脱敏规则。
- **不阻塞窗口**：本条与 `RECV-0701`/`RECV-0702` 都不作为 0.7.0 的关闭前置；0.7.0 按代码、
  契约与可离线验证的证据结案。

### RECV-0703 `BLOCKED` [line: mainline] [version: external] [kind: test] [target: nsh]：NSH 双宿主实机验收

- **统一入口**：NSH + GPUI（`taskforest-n`）和 NSH + TUI（`taskforest-nt`）的实机
  验证集中在本条，由所有者安排统一执行，不再给每个功能开重复的实机 TODO。它不阻塞
  `0.7.0` 的代码开发、离线验收和提交推送，也不等于已通过实机或获准切换发行面。
- **固定基准**：原 `0.6.2` 的 GPUI 桌面与传统 TUI 组件以 `42e72a765cdd5d374e52e3787d7403aae83c32b1`
  为准。在同一机上用待验 `0.7.0` 的准确 SHA 对比。对照源码、按键、页面和发行件的实际行为，
  而非仅对 README 截图；先用同一演示数据、语言、主题和显示缩放，再检查实测数据。
- **所需环境**：Linux **Wayland** 桌面、Windows 桌面和 macOS 桌面；对应真实终端
  （如 Linux 终端、Windows Terminal、macOS Terminal），记录系统、架构、GPU 与驱动、
  DPI、输入法和终端程序。覆盖支持的 x86_64 / aarch64 原生组合，缺机器的格子明确记录。
  Linux NSH 引入上游 X11 链接不代表支持 X11 会话。无头帧、交叉编译或 Wine 不替代实机。
- **当前阻塞**：开发环境无可用原生图形会话；Windows/macOS 实机未提供。终端 PTY 能运行并看到
  实时进程，但同环境的原基线也无法凑齐六域遥测首帧，且诊断导出不可用、L1 缓存不可见。
  首帧迟到与后端失败保持各自的真实状态，不用快照或历史数据冒充现值。
  守护进程的两条宿主回归需要能绑定隔离临时目录中的 Unix 本地套接字；开发环境在
  应用代码前返回 EPERM，不能由纯数据回归或演示补签。

| 批次 | 实机步骤 | 通过标准 |
| --- | --- | --- |
| 桌面页面与既有设计 | 原 GPUI 与 NSH 按性能、应用、服务、系统、启动项、用户、历史逐页同场景抓拍；横／纵导航、浅／深色、高对比、100% 与高 DPI、窄宽与低高度下逐一操作。 | 标题、表头、读数、图例、空态与控制项可逐项对照；不能裁掉确认按钮、关键列或焦点。对不可避免的后台呈现差异逐项记原因，不用总截图分数替代。 |
| 原生交互 | 用真实中文输入法编辑和取消；拖列宽与性能侧栏；打开右键、设置、属性、服务详情／日志和 SMART 确认；分离图表后切换主窗设备，合回并关闭；重启应用检查可持久化设置。 | IME 未提交的组合不会触发命令；焦点和滚动归位；确认框消失前不会漏出底层动作。浮窗确为可单独管理的系统窗口，随原设备代际消费正确数据。 |
| 终端流程 | 在真实终端分别用约 40×12、80×24、120×36；键鼠、搜索粘贴、翻页、多选、属性和服务日志、确认与取消；退出和中断后检查终端。 | 与桌面共享目标身份、标签、状态、授权、时间窗和采集值；字符图取代画布不算丢失事实。窄屏无法显示完整确认时拒绝确认；退出恢复光标、输入模式和备用屏幕。记录终端本身不支持的修饰键、剪贴板、颜色和图形差异。 |
| 实时数据与安全 | 在已获批准的测试设备验证完整首帧、CPU／内存／磁盘／网络／GPU、历史回放及不可用来源；为服务／进程控制使用演示或自建一次性目标。 | 采集成功后从等待到就绪；断开设备、目标复用或权限不足时拒绝旧目标，保留缺测原因。不得用装作成功的零值，也不得对日常进程／服务执行破坏性操作。 |
| 切换发行前复验 | 仅在 NSH 包加入待验发行矩阵后，对首装、启动、升级、卸载逐项验证，并记录运行对应的源码 SHA。 | 旧版设置和兼容路径无回退；包名与应用身份相符，真实安装/卸载不误删用户数据。本轮分支推送不等于打包、发布或替换 GPUI。 |

- **执行与归档**：以 `cargo run --locked -j 4 -p taskmanager-nsh -- --demo` 和
  `cargo run --locked -j 4 -p taskmanager-nsh-tui -- --demo` 为可复现入口；实时检查去掉
  `--demo`。终端剪贴板只用无害的演示字符串、显式复制后手工核对，测试本机终端
  与实际使用的复用器；“已请求”不是剪贴板写入证据。信号与亲和性实测只在允许的
  一次性测试进程上检查，核对冻结的实例、能力、取消和操作结果；不要对日常进程试验。
  在真实宿主用 F1 打开帮助并确认关闭后返回原页面，检查属性的八个页签和跨数据页焦点。
  用隔离测试配置开启持久采集，检查 1h / 24h / 7d 回看、断样和旧窗标注；启动瀑布
  核对偏移、实测零和缺测，有可信历史才比前值。仅记录脱敏截图，不收集真实环境变量。
  首次进 Applications 核对默认分类树、结构行无控制目标和 C 列重排/重启；设置或 Apps
  的 F4 保存视图流程还需真实终端检验剪贴板与复用器，不把私有 PTY 导入证据当作已写剪贴板。
  服务日志用
  专用测试服务对照等待、成功空结果和权限失败。事件试验只清合成记录；切换测试
  磁盘核对 SMART 当前目标和数据缺测，不跑自检或额外扫描。
  `--snapshot`、Core 无头挂载以及私有演示 PTY 的 `q` / Ctrl+C / SIGTERM 退出
  回归仅作预检，不替代真实终端、复用器、Windows 或 macOS 的恢复证据。
  原生捕获按平台和页面串行执行，记录准确 SHA、宿主、场景、预期、实际及通过／失败／跳过；
  仅将脱敏回执存入内部归档，真实用户窗口、日志和诊断原件不进公开 Git 历史。
  缺实机或待签字的平台保持 `BLOCKED`，可复测的功能差距回填 `NSH-0701`／`NSH-0702`。

## 外部条件待满足条目（上游发版 / 原生设备 / 人工签字）

> 以下条目各自带有精确 blocker 与恢复条件；它们不阻塞任何版本窗口的关闭。


### GLASS-04 `BLOCKED` [line: mainline] [version: external] [kind: arch-risk] [target: gpui]：GPUI 元素级背景采样与折射管线（当前锁定版本 NO_GO）
- 波次：GLASS optical glass
- **来源**：`GLASS-03` P0；生产闭包锁定 `gpui-kit 0.8.1` → `gpui-pre 0.3.10` /
  `gpui-pre-wgpu 0.3.10`。`gpui-fast 0.1.12` 未启用，不是当前渲染器。
- **P0 结论**：`NO_GO`。`Scene::Primitive` 无 backdrop/custom shader primitive；生产 surface
  只申请 `RENDER_ATTACHMENT`；`record_frame` 直接向 frame view 开主 pass；公开面拿不到
  lower composite，也不能在同一 pass 采样正在写入的 target。
- **硬约束**：严禁 vendor、fork、`[patch]`、私有分支或本地 renderer 补丁；不启用
  `gpui-fast` 绕过结论。`WindowBackgroundAppearance::Blurred`/Mica/Vibrancy 不能冒充。
- **恢复触发器**：上游正式发布同时提供通用 backdrop/custom shader primitive、可采样
  lower-composite 句柄、pass 分割与 Wayland/Windows/macOS 生产路径后，迁回现在佛重跑 P0。
- **恢复后范围**：P0 重验 → `OpticalGlassElement` → Performance 卡片 → 菜单/tooltip/toast/
  模态/嵌套；每步保留 Painted/Frosted typed fallback。
- **当前 fallback**：GPUI capability 必须报告 unavailable，页面继续使用现有绘制式材质。
- **P0 报告**：GPUI NO_GO。


### GLASS-05 `BLOCKED` [line: iced] [version: external] [kind: arch-risk] [target: iced]：Iced 元素级背景采样与折射管线（当前锁定版本 NO_GO）
- 波次：GLASS optical glass
- **来源**：`GLASS-03` P0；锁定 `iced 0.14.0` / `iced_wgpu 0.14.0` / `iced_widget 0.14.2`。
- **P0 结论**：`NO_GO`。`iced_wgpu::primitive::Primitive::draw` 写入当前 target；
  `render` 只有 encoder/target view/clip，没有可采样的 lower-composite view；surface 仅
  `RENDER_ATTACHMENT`；同一 layer 的 quads → triangles → primitives → images → text 固定
  子层顺序，通用 painter-order 合成不成立。
- **硬约束**：严禁 vendor、fork、`[patch]`、私有分支或本地 `iced_wgpu` 补丁；不得用
  screenshot、CPU readback、颜色/渐变或 tiny-skia 位图冒充 backdrop。
- **恢复触发器**：上游正式发布 custom primitive 可访问 lower composite、offscreen/ping-pong
  与真实 painter-order 合成接口后，迁回现在佛重跑 P0。
- **恢复后范围**：P0 重验 → `OpticalGlassProgram`/custom widget → Performance 卡片 →
  菜单/tooltip/toast/模态/嵌套；tiny-skia/headless 始终返回诚实 fallback。
- **当前 fallback**：Iced capability 必须报告 unavailable，页面继续使用现有绘制式材质。
- **P0 报告**：Iced NO_GO。


### ICED-005 `BLOCKED` [line: iced] [version: external] [kind: test] [target: iced]：capture 证据管线（采集/机检完成；待所有者截图复核签字）

旧台账引用的 `20260829T011441Z...` 目录已不存在，且“28 场景 × 3 轮”与当前脚本/manifest 不符。现行
`scripts/capture_iced_scenarios.tsv` 有 **198 个唯一场景**（含标准/紧凑、语言、主题、页面与交互状态），每个 matrix row
由 `capture-iced-matrix.sh` 顺序采一帧。

历史 run `e1683430-e617-45c7-9af2-49f4355deb18`、`d5383806-d759-4ae1-a256-69d214dc3117`、`775777a8-b22d-41bf-8f1d-0c731c5129b0` 与 `93cdabd7-7638-4176-b03e-edabcdccd61f` 均已被后续 source freeze supersede。当前 run `b62eb35d-1d00-4552-b959-78776fc9d724` 在 Iced self-test confirmation 布局修复后通过 198/198 sequential scenarios；窗口/PID、marker、尺寸、PNG 内容/hash、source provenance 全部由 `validate_iced_matrix.py` 通过，supervisor `exit_code=0`、`residue=none`。binary SHA-256 `f3ee6eeb4edc4f98f0037f38b66ec6c0437d80bc13d7df7badff9b334830ad73`，source manifest SHA-256 `f7dd1e66d31e743c72be3d1ad5f77b57d368c9bbc3d7fc78bec29cef676e5348`。完整收据、6 张当前联系表与全分辨率图像索引已固定到 当前 ICED-005 review bundle；原始图像和逐场景 provenance 留在 `target/iced-evidence/runs/b62eb35d-1d00-4552-b959-78776fc9d724`。`capture-iced-matrix.sh` 的 900 秒验证预算覆盖当前 198 张 PNG。

源复核和修复（2026-10-12）：六张旧联系表中发现 CPU per-core 读数把历史 gap `NaN` 格式化为 `NaN%`。GPUI/TUI/Bevy 使用当前 typed CPU observation 并把非有限值视为缺失；Iced 已改用同一 typed observation，历史曲线仍消费共享 history。缺失当前值显示 `—`，可用频率事实独立保留。行为锚验证缺失/非有限 utilization 与独立 frequency；Iced nextest 775/775 PASS，全仓 quick gate 54/54 stages PASS。修复后完整矩阵已重采并通过。

Codex pre-review（2026-10-12）：当前六张联系表均已查看，SMART self-test confirmation standard/compact 全分辨率帧已放大复核。标准尺寸的目标摘要和 Confirm/Cancel 完整可见；紧凑尺寸的相同 controls 在 bounded stats-rail scroll 的初始视口下方。其余联系表未见明显裁切或重叠。`cpu-eyeforest` 全分辨率画面呈浅色，但 `appearance.tsv` 对它记为 `appearance_control=unknown`；仍需所有者确认 EyeForest 的预期观感。

阻塞：只剩所有者逐屏视觉复核并签字，记录 reviewer/date/decision。当前联系表覆盖 198 场景；原 PNG 与每场景 provenance 同目录可放大查看。签字时须人工确认 EyeForest 主题观感并登记结论；Codex pre-review 不代替所有者签收。CORE-07 所需的 Windows GPUI/Iced 字重配对验收独立于本条。


### ICED-008 `BLOCKED` [line: iced] [version: external] [kind: feature] [target: iced]：文本能力面（选择、富文本、测量）

第一切片 `DONE（2026-08-28）`：SelectableText 落地，capability 矩阵
`TextSelection` 由 Divergent 翻转为 Ported（CORE-08 守卫测试同步更新，
登记差异只剩 toast）。

- `src/ui/components/selectable_text.rs`：只读可选文本，语义对照
  `taskmanager-ui::SelectableText`（GPUI-05）逐条移植——单击锚定/拖拽扩展
  （拖拽出界后继续：iced 事件全量投递到树，拖拽会话期内停止按 bounds 过滤）、
  双击取词（`.`/`:`/`-`/`_` 计入标识符，IP/MAC 整体选中）、三击全选、
  窗口内单一活动选区（`Message::TextSelectionClaimed` + InputState 单槽
  所有权，对应 GPUI 的 SelectionRegistry）、拖拽结束写入 primary 剪贴板
  （iced 0.14 `Kind::Primary`，Wayland/X11 中键粘贴）、Ctrl/Cmd-C 写标准
  剪贴板。选区按字节区间存（与参考一致）；cosmic `hit_test` 给字节偏移、
  `grapheme_position` 要字形索引，两单位经 unicode-segmentation 换算。
- 已登记的未移植项：键盘全选（Ctrl-A）——本前端 Ctrl-A 属共享命令词表
  （行摘要复制），widget 内绑定会全局遮蔽；写进 capabilities 注释。
- 消费者：网络详情页 IPv4/IPv6/MAC 三行改为可选值，每字段的 Copy 按钮退场
  （README 页面级差异登记表同步更新）。
- 消费者（2026-08-29 续）：service details 日志块逐行可选——每行一个
  SelectableText（行级选择 + 既有 Copy/Export 整块动作覆盖同等意图）。
  架构取舍入账：整块多行高亮需要 paragraph 行度量/字形 advance API，
  iced 0.14 未暴露，估计几何会错位——不做近似实现；capabilities 注释
  已登记该 row-wise 决定。真真实验证：capture 矩阵 28 场景 PASS
  （20260829T011441Z，含 service-details-compact）。
- 测试（业务语义）：双击 IPv4/MAC 整体选中、分隔符只选自身不吞邻词、
  多字节字符内不可起选、claim 消息经 IcedApp::demo 驱动单槽所有权换手。
  像素级 hit-test 需活体文字引擎，归真实 capture 验收通道。

实现交接时记录的剩余项：canvas 内文本测量工具（图表徽标，需 Paragraph + 无限边界布局的
包装函数）；该 helper 已在下方收口时实现。若上游暴露行度量 API，再升级整块多行选区。富文本通用化已落地：
`highlight.rs` 迁入 `components/`（组件词汇表家址），cell/segments 经
`crate::ui::components::highlight` 供任意页面消费。

CORE-08 2026-10-12 interaction evidence slice 已补：拖动选区、双击取词、三击整段选择与选中片段
PRIMARY/standard clipboard payload 都由真实 Iced SelectableText event 路径断言；测试直接挂载生产组件，
尚未从 Network details 或 Service logs 页面根树驱动。该状态为交接时记录；后续 Iced nextest 已通过，像素
hit-test 的活体文字引擎限制仍归 capture 证据，不伪造 headless 几何证明。

当前阻塞收口（2026-10-12）：canvas 文本 paragraph measurement 与测量宽度截断已经实现于 `src/text_metrics.rs`，由图表 readout/legend 生产调用；measured text 行为锚包含在 Iced nextest 774/774 PASS 中。SelectableText 行为、PRIMARY/standard payload 与富文本 highlight 也已实现并验证。仅整块多行选择仍缺 paragraph 行度量/字形 advance；当前 Iced 0.14 text renderer 没有该 API，禁止以估算几何替代。待上游暴露可观察的行度量 API 后恢复此条，届时补多行 range selection/highlight 的实际 widget 行为和视觉验收。

**前提订正（2026-10-21，核过 Cargo.lock 锁定的 iced_core-0.14.0 源码）**：上一段"当前 Iced 0.14
text renderer 没有该 API"**不成立**。`Paragraph::grapheme_position(line, index)`（line = layout run
序号，index = 行内 grapheme 序号）、`Paragraph::span_bounds(index)`（按行矩形）与
`Paragraph::hit_test(point)`（cosmic-text 真实命中）全部是公开 API，多行选区所需几何在公开面内。
仓库已落接缝 `crates/taskmanager-iced/src/text_metrics.rs`（`MeasuredParagraph` / `MeasuredLine` /
`line_at_y`），`SelectableText` 已消费该接缝：行号不再写死 0，含换行的值按多行块处理，选区逐行
高亮，字形/字节/行三套单位由成形缓冲换算，不再估算。整块多行 range selection 因此**不再是上游阻塞
项**：由 ICED-043 作为新能力实现（未来佛→现在佛），本条剩余部分随之收口。禁止另起平行几何实现。


### CORE-07 `BLOCKED` [line: mainline] [version: external] [kind: bug] [target: core]：theme token→前端绑定的单一转换源

2026-10-11 现状复核：中性字重补偿决策在 `taskmanager-theme/src/platform.rs`；GPUI 与 Iced
各自消费 toolkit 的绑定在前端 crate（Iced 为 `taskmanager-iced/src/theme_binding.rs`），
`taskmanager-iced/src/theme.rs` 只负责样式组装。旧记录中“theme crate 新增可选 Iced feature /
`src/iced.rs`”不符合当前源码，应视为过时记录；不得为收口把绑定重新移回 theme owner。

代码和决策表门已闭合。最终证据需要 Windows 真机下 GPUI 与 Iced 的字重 450 视觉密度对照，
包含 Iced 字重梯量化到偏重端的审查，以及确认两边实际 Windows 文本栈/DirectWrite 轴。Iced
Windows WGC route 的本地实现、完整 paired-bundle fail-closed 测试和交叉目标编译已完成，按
ICED-028 归档；其真实 Windows receipt 与目检属于本条。当前 Linux 工作站不能运行
Windows.Graphics.Capture。故 CORE-07 仍标为 `BLOCKED`，直到取得同场景、同窗口高度、同主题的
GPUI/Iced Windows 配对回执并完成字重与文本栈目检。原生 Windows Git Bash checkout 到
`0.2.1-core-todo` 的干净 HEAD 后，从仓库根运行 `bash scripts/capture-iced-windows.sh`；默认 pair 是
`performance-cpu`、1180×780、`windows-dark`，回执写入被忽略的
`target/windows-evidence/<pair-id>/<stamp>_<head>_clean/{iced,gpui}/`。执行后目检两张 PNG 及 Iced
450→Medium/500 映射和双方真实文本栈；脚本自动运行完整 receipt validator。场景名 `windows-dark`、
Linux Niri 收据、Wine 或交叉编译都不能替代该实机证据。
CORE-06 的共享行为 crosswalk 不是本条前置。


### CORE-20 `BLOCKED` [line: mainline] [version: external] [kind: feature] [target: platform]：Windows 平台深度遥测补齐（WLAN Wi-Fi 状态、DirectML/MCDM NPU 安全探针与网络流量速率评估）
- 停放位：人工验证台账（等待外部条件具备，不退出、不排期）

- **阻塞原因**：当前 Linux 工作站无 Windows 物理 Wi-Fi 无线网卡及 DirectML NPU 硬件环境，无法验证 `wlanapi.dll` 与 `DirectML` 真实硬件探针；待切入原生 Windows 物理环境后恢复。
- **背景与目标**：推进 [docs/TELEMETRY_MANIFEST.md](../docs/TELEMETRY_MANIFEST.md) 中 Windows 平台的 typed 缺口，深化无线网络、硬件加速器及每进程网络流量支持。
- **范围与实现**：
  1. **Wi-Fi 状态**：在 `taskmanager-windows-api` 中封装 `wlanapi.dll`（`WlanOpenHandle` / `WlanQueryInterface`），解析当前连接 SSID、BSSID、信号强度（RSSI）、信道频率与 802.11 PHY 类型，消除 Wi-Fi 详情页的 `Unsupported`；
  2. **NPU 探针**：调研 MCDM / DirectML 设备枚举接口，在不引入重型依赖的前提下，建立安全的只读硬件探针，返回 typed NPU 识别信息；
  3. **进程网络流量速率**：评估低开销无侵入方案（如基于 ETW 的 `Microsoft-Windows-Kernel-Network` 跟踪或有界 IP Helper 快速轮询）；若由于权限或 CPU 开销判定不可行，按 ADR 规范记录不可逆裁决。
- **验收依据**：Windows 原生运行下，Wi-Fi 页面能实时反映无线状态与物理速率；Windows native receipt 新增对应测试通过。


### CORE-21 `BLOCKED` [line: mainline] [version: external] [kind: feature] [target: platform]：Linux 平台 eBPF 现代化遥测探测原型与无特权桥接
- 停放位：人工验证台账（等待外部条件具备，不退出、不排期）

- **阻塞原因**：依赖特权 helper 加载与支持 BPF ringbuf 的特定内核运行时，需要独立的物理 root 测试环境；暂留未来佛作为技术储备。
- **背景与目标**：当前 Linux 进程网络归属依赖 `AF_PACKET` raw socket 与 `taskmanager-fd-bridge` 传递 fd，在大流量吞吐下存在开销。探索使用现代 eBPF（cgroup_skb / sockops）实现近乎零损耗的进程网络流量与 RTT 统计。
- **范围与实现**：
  1. **架构边界**：遵循 ADR-023 / ADR-025 的权限模型，内核 BPF 程序由独立提权 helper 加载并挂载，主程序保持纯 safe 且无特权；
  2. **数据通道**：BPF 程序将聚合好的 (PID, in_bytes, out_bytes, rtt) 写入 BPF ringbuf 或 map，主程序通过只读 fd 读取并映射至 core 网络事实模型；
  3. **平滑降级**：当内核版本过低（<5.8）或 BPF 子系统受锁定/不可用时，无缝回退至既有 `AF_PACKET` 路径或 typed `Unsupported`。
- **验收依据**：在支持 eBPF 的 Linux 内核上完成端到端流量采集测试，网络高负载下对比 `AF_PACKET` 观察到显著降低的系统态 CPU 占用。


### TUI-013 `BLOCKED` [line: tui] [version: external] [kind: test] [target: tui]：SMART self-test 可达入口

SMART self-test 可达入口已落地——核查确认 application/shell 能力齐备
（ArmConfirmation/确认门/请求会话/queue_effect 关联），TUI 按 registry-first 新增
chord `t`（Performance·Disk，scope 含 SMART 支撑守卫，冻结身份 + 共享确认门 +
palette 同臂），8 项行为测试；functional.rs 声明同步为 Local（主线收尾）。跨层遗留
CORE-11 的 shared SMART projection/fixture seam 已收束。遵循 owner-direct 导入：TUI 直接从
`taskmanager-core` owner module 导入阶段类型，application 不增加类型 facade。

实现证据：`src/smart_self_test.rs` 只以冻结 target 的 `device_id + device_generation` 匹配当前
SMART projection observations；`menus.rs::smart_self_test_target` 通过该 guard 同时限制 Performance·Disk
`t` 与 palette arm。`runtime/keys.rs::route_shared_surface` 在 pending SMART gate 的最终 `y` 前重查，
若精确生命周期已 Running 则 dismiss gate 并消费按键，未向 shared gate 交付可产出 effect 的 `y`。

新增 assertion-bearing 行为锚：
`tests/gui/runtime/tests/smart_self_test.rs::{running_exact_target_blocks_both_keyboard_and_palette_arming,
y_dismisses_when_the_frozen_target_becomes_running_after_arm,
running_reports_for_other_device_lifecycles_do_not_block_confirmation}`。测试通过 canonical shell SMART fixture
注入报告，覆盖 t/palette arm guard、gate 打开后 Running recheck、以及 device ID/generation 双精确匹配。

Health-review `z`/`x` shortcut 属于 TUI-010 的 CORE-04 scope correction，由该条移除；TUI-013
只保留 Performance·Disk Short `t` 与 palette 同臂。Bevy 对应 UI 缺口由 BEVY-002 跟进；
Extended/Conveyance 及失败会话持久渲染面不属于本条范围。

自动行为验证已完成：quick gate clean；四前端 nextest **2608/2608 PASS**，包含上述三个测试锚和既有
`t_on_a_smart_capable_disk_arms_the_shared_confirmation_with_the_frozen_identity`,
`palette_runs_the_same_smart_arm_under_the_same_scope`,
`y_confirms_the_displayed_intent_into_the_typed_smart_effect`。

真盘验收（本条 owner 独立排期，不依赖 CORE-06 的合并实机 session）：选用实际报告支持
`Short` 的磁盘，通过 TUI `t` 入口和共享确认门发起一次真实 Short 自检；记录冻结的目标磁盘身份、
typed 支持状态、确认前后 request、设备报告的 Running 与最终完成/失败结果，并核对 TUI 投影仍指向
同一磁盘、运行中不可重复确认/发起。结果以实际设备/provider 观察为准；目标不支持、设备不可用
或未观察到最终结果时记录精确 `SKIP`/阻断原因，不得写成通过。保留私有 owner receipt，含运行版本与
工作树 provenance、脱敏设备身份、时间、设备/provider 结果及对应 TUI marker/真实终端 capture；
demo scene 或 `smart-self-test-confirm` 确认页截图不能替代真盘观察。

依赖更新（2026-10-12）：CORE-18 已完成共享 per-kind support/authorization、Linux fixed helper/polkit 路径和四端投影；该依赖已解除。
唯一剩余阻塞：缺少经设备 capability 明确支持 `Short` 的完整真实磁盘自检收据。TUI-015 Linux live-launch receipt 仅证明该主机有
`smartctl` 且发现 NVMe namespaces；它不证明所选设备报告支持 Short，也不证明由 TUI 发起的
自检实际进入 Running 并到达最终结果。2026-10-12 的本机尝试见
SKIP receipt：TUI 弹出 Short 确认并显示 queued，
但没有可观察的 Running/最终 report；设备页同时显示 `IdentityChanged`，普通用户对 NVMe namespace 的只读
`smartctl -a` 也被拒绝。该收据不判断设备是否在无可观察回执的情况下接受了动作，因此不是 PASS 或确认 no-op。
取得完整真实设备收据前保持 `BLOCKED`，不得以 demo fixture 或确认页 capture 替代。收据应包含脱敏设备身份
与 generation、typed Short 支持状态、确认前后的 request、Running 与最终完成/失败结果、同一目标投影、防重复确认
证据及运行 provenance/终端 marker。


### TUI-015 `BLOCKED` [line: tui] [version: external] [kind: test] [target: tui]：跨平台 TUI live composition

实现边界已核实：`taskmanager-tui/Cargo.toml` 只依赖 `taskmanager-app-host`/CLI，不直接依赖 OS adapter；
`src/main.rs` 是 thin `run_cli` shim；`runtime.rs` 从 `NativeAppHost::production()` 取 app-host client；
`taskmanager-platform-native/src/lib.rs` 通过 target cfg 选择 Linux/macOS/Windows adapter。TUI source 没有
OS-specific `cfg`、native adapter import、`std::process::Command` 或 command-interpreter shortcut。

Linux 证据已完成：`cargo build --locked -p taskmanager-tui --bin taskforest-t -j 4` PASS；真实 PTY
`./target/debug/taskforest-t` live launch 收到 `source=live_host` capability receipt 与 13 次 CPU/温度/频率更新，按
`q` 退出 0。详细主机、binary hash 与 typed capability outcome 记录在
Linux live launch receipt。`scripts/capture-tui.sh` 仍只证明
Linux demo frame，不替代以下缺口。

阻塞：Windows 与 macOS 的原生 TUI binary build/live launch receipts 必须由相应原生 OS owner 提供；当前 Linux
工作站无法运行这两个 native composition/runtime。收齐两份 receipt 后再恢复 `PENDING VERIFY` 并复核全部三平台。


### ICED-003 `BLOCKED` [line: iced] [version: external] [kind: test] [target: iced]：cargo deny/advisories 与 dependency-floor 门

cargo deny/advisories 与 dependency-floor 门在主线 CORE-07 验证轮已 PASS
（2026-08-28/29）；cryoglyph 上游发版后撤 patch 时按 ADR-045 走一轮矩阵。

2026-10-12 trigger audit：上游主线已把 lru floor 提至 0.18.2，但尚无可替代本地
patch 的兼容发行版。上游 master 当前仍标为 0.1.0，同时将 wgpu 提到 30、etagere
提到 0.3，并改用 cosmic-text git revision；Iced 当前锁定线仍需 wgpu 27、etagere
0.2 与 cosmic-text 0.15。crates.io/docs.rs 仍只列 0.1.0（其 lru floor 为 0.16、
wgpu 为 27、etagere 为 0.2），GitHub releases 页面也没有发布条目。
([upstream master manifest](https://github.com/iced-rs/cryoglyph/blob/master/Cargo.toml),
[published 0.1.0 dependency/version record](https://docs.rs/crate/cryoglyph/0.1.0),
[upstream releases](https://github.com/iced-rs/cryoglyph/releases))。
本地 patch 因此仍是针对已发布 API/依赖线的最小 floor 修正。精确恢复条件：上游
发布能替代本地 patch、维持 Iced 当前依赖兼容线且声明 lru >= 0.18.2 的发行版；
届时同一切片撤除 root patch 与 vendored source，并重跑 dependency-floor、
deny/advisories 和完整 Iced 矩阵。当前只有未发布、依赖线已前进的 master manifest，
不能直接切换，故保持未来佛并记为 BLOCKED。


### ICED-012 `BLOCKED` [line: iced] [version: external] [kind: feature] [target: iced]：reduced-motion 无 OS 事件源

iced 0.14 + winit 0.30 不暴露 prefers-reduced-motion（src/app/motion.rs:23-28），
config 是当前唯一诚实开关。上游暴露能力后接 OS 源；在那之前不伪造 OS 值。

2026-10-12 trigger audit：当前 lockfile 仍解析 winit 0.30.13；其官方
`WindowEvent` 清单含 `ThemeChanged`，没有 prefers-reduced-motion 的系统偏好事件
([winit 0.30.13 WindowEvent](https://docs.rs/winit/0.30.13/winit/event/enum.WindowEvent.html))。
`src/app/motion.rs` 的 Normal/Reduced/NoMotion 仍只由配置词汇驱动。精确恢复条件：
Iced/winit 提供可读取且可观察变化的 OS reduced-motion 来源；届时接入 OS 值并保留
显式配置优先级。在上游能力出现前不推断系统偏好、不改代码，故保持未来佛并记为
BLOCKED。


### ICED-052 `BLOCKED` [line: iced] [version: external] [kind: bug] [target: iced]：解决 Windows WGC 与特定 Linux 环境下中性字重偏粗的问题，精准还原 Normal/Medium 灰度
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-101
- **停放理由（必须阻塞）**：Windows 一列的 450→Medium 吸附是**共享策略**（`taskmanager-theme/src/platform.rs::effective_weight`），改它会同时改 GPUI 在 Windows 的渲染，属**需实机裁定**的决策（CORE-07 的决策表已闭合、只等配对回执）；目检回执需要**真实 Windows 主机**。
- **精确恢复条件**：拿到 Windows 主机后：① 按 CORE-07 的决策表裁定 DirectWrite 轴的 450 落点；② 跑 `scripts/capture-iced-windows.sh` 取 `font_weight_450_name/value` 的成对回执；③ 复核两列一致。在此之前**不得**用 Linux 侧结果代替 Windows 收据，也**不得**单方面改共享策略。


### BEVY-190 `BLOCKED` [line: bevy] [version: external] [kind: feature] [target: bevy]：Bevy 文本的亚像素抗锯齿（上游缺能力）
- 波次：T3-W12 设置中心与渲染管线
- **停放理由（必须阻塞）**：Bevy 0.20 **没有亚像素抗锯齿变体**（上游源码里是 `// TODO: Add subpixel antialias support`）：这半边需要的不是本仓库的改动，而是**上游能力**。当前前端显式钉住 `AntiAliased` + hinting（**不假装有亚像素**）。
- **精确恢复条件**：Bevy 提供可选的亚像素抗锯齿变体（且 Linux Wayland 下可启用）后，由本条把文本抗锯齿接到该变体，并补一条「亚像素模式下边缘不糊」的 capture 证据。在此之前**不得**用灰度抖动或字体合成冒充亚像素。


### CORE-57 `BLOCKED` [line: mainline] [version: external] [kind: test] [target: core]：容器配额的**真实 cgroup 收据**（需要带容器的主机）
- 波次：T4 合同层
- **停放理由（必须阻塞）**：合同、Linux 采集器与四端消费**都已交付并有断言**，但这台主机**没有容器 cgroup**（无 docker / podman / kubepods），因此「一个声明了配额的容器」的**实机收据**取不到。
- **精确恢复条件**：在一台**真的跑着容器**的 Linux 主机上采集一次 `ContainerSummary.quota`，核对 `memory_hard_limit_bytes` / `memory_soft_limit_bytes` / `cpu` 与 cgroup v2 的 `memory.max` / `memory.high` / `cpu.max` **逐项一致**（含 `quota_us == None` 的「max」形状），并把该收据与本条一起归档。


### REL-0611 `BLOCKED` [line: mainline] [version: external] [kind: release] [target: infra]：macOS 发行面（打包 / 签名 / 公证）
- **现状事实**：`docs/RELEASE.md` 明写「macOS 打包、签名和公证**暂缓**」；
  当前官方发布矩阵是 Linux（四端 × DEB/RPM × amd64/arm64）+ Windows（四端 × MSI × x64/arm64）
  + 共享 `taskforest-common` 与 `taskforest-daemon` 服务包 = 32 项构建产物
  + 4 份 sha256 = 36 个附件。
  `packaging/macos/` 已有 `build-app.sh`、`Info.plist`、`Info-Iced.plist`、`icon.icns`
  与 7 档 PNG 图标，但 `.github/workflows/release.yml` **没有 macOS job**。
  `docs/CROSSPLATFORM_STRATEGY.md` 的平台矩阵对 macOS 的原则是
  「能编译不等于实机完成；缺 receipt 保持 contract/Unsupported」。
- **范围**（本条是**可选项**，不是 0.6.0 的必需项；需所有者裁决是否进 0.6.0）：
  1. 四端 `.app` 打包脚本从 `build-app.sh` 扩到 G / I / T / B 四端
     （当前只有 `Info.plist` 与 `Info-Iced.plist` 两个变体）。
  2. 签名（Developer ID Application）与公证（notarization）流水线；
     无证书时按 MSI 的既有口径产出明确标注的未签名预发布包。
  3. release workflow 增加 macOS job；产物命名接入
     `TaskForest-<UI>-<版本>-<平台>.<格式>` 的统一规则。
  4. 四端在 macOS 上的**实机 receipt**（Wayland 无关，macOS 是独立路径）——
     没有实机回执就不能声称 macOS 发行面已交付。
- **验收依据**：四端 `.app` 可构建、可公证、可安装；产物命名与矩阵一致；
  macOS 原生边界检查（`portability.yml` 的月度 advisory）转正；
  `docs/RELEASE.md` 的发行面矩阵同步更新。
- **blocker**：需要 macOS 原生 runner + Apple Developer 证书；
  **签名与公证无法在 Linux 上完成**，必须由 macOS owner 排期。
- **明确不做**：在拿到实机 receipt 之前，不得把 macOS 写进「已交付平台」；
  不得用 Linux 的编译通过冒充 macOS 发行面完成。
