# TaskForest TODO 台账（三佛结构 + 人工验证台账）

公开工作台账：本目录是 TaskForest TODO 台账的唯一公开权威，与产品路线图
（[plans/2026-12-02-product-roadmap-0.7-1.0.md](../plans/2026-12-02-product-roadmap-0.7-1.0.md)）
一起提交进公开仓库。密钥、账号与主机绝对路径在发布前脱敏；回执、实机截图、主机快照等
证据材料仍留在本地 `.private/`，不进入公开历史。本页是台账导航、三佛流转
协议、单写纪律与各线纪律的唯一归口；task 正文只住三佛（now/past/future）、冷区
（archive）与人工验证台账（manual）。

> 2026-12-28 版本治理：当前开发窗口是 `0.8.0`（看得懂 · 诊断工作台），当前公开基线是
> `v0.7.2`（`6093bf73`）。此后台账按版本窗口组织：
> `now.md` 只放当前开发窗口（0.8.0），`future.md` 只放 0.9.0 / 1.0.0 的可排期工作，
> `past.md` 只放待验证收口，`archive.md` 只放办结，
> `manual.md` 只放需要外部设备、实机回执或人工签字的条目。当前产品面只有 NSH 与 TUI；
> GPUI 仅作为 NSH 宿主，Iced、Bevy 与独立 GPUI 产品均是 ADR-066 历史，不得作为当前交付线。
> task ID 不复用；一个 ID 只能住一个佛位，跨文件重复即门禁失败。

## 版本与字段（强制）

每个 task header 必须形如：

```text
### ID `STATUS` [line: LINE] [version: VER] [kind: KIND] [target: TARGET]：标题
```

- `version`：`0.6.0` / `0.6.1` / `0.6.2` / `0.7.0` / `0.7.1`（历史发布窗口）、
  `0.7.2`（当前公开基线）、`0.8.0` / `0.9.0` / `1.0.0`、`external`。
  版本号是**交付窗口**，不是发现版本；发现缺陷时写进下一窗口，不允许“先记着不排期”。
- `kind`：`bug`、`arch-risk`、`feature`、`refactor`、`test`、`docs`、`release`、`infra`。
- `target`：当前活动目标为 `core`、`nsh`、`tui`、`platform-linux`、`platform-windows`、
  `platform-macos`、`platform`、`zhuge-ui-core`、`zhuge-ui-tokens`、`zhuge-ui-kit`、
  `zhuge-ui-kit-ratatui`、`infra`。`gpui`、`iced`、`bevy` 及其 `zhuge-ui-kit-*` 适配目标
  仅可出现在明确标记 ADR-066 `历史/非活动` 的子台账条目中。

**SLA**：

1. `kind: bug` 必须在**当前窗口**修复；当前开发窗口为 `0.8.0`，新 bug 不得再排入
   已发布窗口。未完成的旧窗口工作必须显式改期到后续窗口，不能伪造 `DONE`。已办结的
   `DONE` 条目保留其交付版本，不再参与到期检查——它是历史，不是排期。
2. `kind: arch-risk` 必须在**三个版本内**关闭；以当前 `0.8.0` 窗口为基线，最晚 `0.9.0`。
3. `external` 只用于外部阻塞；必须写精确 blocker 与恢复条件，不得当作延期借口。
4. 到期未完成的 `bug` / `arch-risk` 由门禁直接失败，不允许静默留在 `OPEN`。

## 分叉禁令

- 一个 task ID 只能有一个正文块，只能住一个佛位；禁止在 `future.md` 与
  `archive.md` 同时出现同一 ID。
- 计划文档只记步骤与证据，不复制 task 状态；一个版本只保留一个执行计划。
  `0.6.0`、`0.6.2` 与 `0.7.0` 计划均保留为历史；`0.8.0` 启动时只能有一个当前执行计划。
- 旧计划、旧回执、事故快照不再作为当前输入；被引用的历史文件保留，未被引用的
  逐轮回执移入 `plans/archive/`，不得留在 `plans/` 根层冒充当前计划。
- 100 项 UIKIT 子台账只由 `UIFRAME-150` 挂载，不得在 `now/future/past` 再复制正文。

## 人工验证台账与历史入口

等待上游发版、原生环境实机回执或所有者裁决的条目**单列**在
[manual.md](manual.md)（人工验证台账），与实机回执批次放在同一处归口。这类条目不
退出、不排期，保留稳定 ID、归属 line、精确 blocker 与恢复条件；恢复条件具备时再迁入
对应版本窗口或直接销账。

**不阻塞纪律**：任何版本窗口的退出条件都**不得**以人工验证台账条目为前置。缺设备的
实机回执、待签字的目检一律不阻塞主线推进——实现工作照常在窗口内交付，平台事实的窗口
验收只看代码交付、契约/fixture 证据与跨端接线；“已验证”的口径必须写清是代码与契约
证据，而不是实机 receipt。门禁把这条钉成机械规则：`version: external` 的条目只能住在
`manual.md`，且状态必须是 `BLOCKED`。

0.8.0–1.0.0 的窗口归属、NSH/TUI 产品分线与依赖升级节奏以
[2026-12-02-product-roadmap-0.7-1.0.md](../plans/2026-12-02-product-roadmap-0.7-1.0.md)
为唯一路线图；路线图中保留的 0.7.0 内容仅是发布历史，`future.md` 只承载每个活动 task
的稳定 ID、状态、版本、类型与目标端。

0.6.0 的历史编排与发布回执只保留在
2026-12-01-release-0.6.0-execution-plan.md，
不再作为当前计划读取。0.6.2 的收口正文已迁入 `archive.md`；当前 `now.md` 只记录
`0.8.0` 窗口，当前执行计划是
[2026-12-28-release-0.8.0-execution-plan.md](../plans/2026-12-28-release-0.8.0-execution-plan.md)；
后续窗口启动时另建**唯一**计划文件，不得与历史计划并列为“当前”。

0.8.0–1.0.0 的产品路线见
[2026-12-02-product-roadmap-0.7-1.0.md](../plans/2026-12-02-product-roadmap-0.7-1.0.md)。
路线图负责主题、依赖与退出条件；`future.md` 负责每个活动 task 的稳定 ID、状态、版本与
目标端。两者不得互相复制正文。

## 单写纪律（并行线程）

- 每条 task 的 header 显式登记唯一 `[line: mainline|tui|zhuge-ui-kit|zhuge-ui-tokens]`（执行归属）；
  该 line 的线程独占此 task 的更新与迁移。Iced、Bevy 与独立 GPUI 的历史子项统一
  标记为 ADR-066 `历史/非活动`，不再创建对应执行线或发布承诺。
- 跨线议题以新 task 入册（挂执行归属 line），登记线在正文注记来源；不改写他线 task
  正文。
- 先更新台账，再开始一个局部实现；发现的新风险立即写入对应 task。
- 各线均不主动创建 commit；提交由所有者另行决定。
- 共享树不可编译或他线在途重构期间，改动只能声明 `STAGED` 并在台账登记阻断，不代改
  他线在途文件；禁止并发跑 capture 矩阵（provenance 互踩）与交叉修对方在途文件。

## 各线纪律

### mainline（core / application / shell / NSH 宿主）

范围：跨前端不可分叉的语义、身份、命令、可用性，以及 NSH（GPUI 宿主）发布面的
共享实现。GPUI 只表示 NSH 的宿主技术，不是独立产品线。

- `docs/ARCH.md` 已确定单向数据流、单一事实源、语义平价律和一次折叠；
  `taskmanager-shell::SystemProjectionStore` 是平台批次折叠与读投影权威，GPUI 也不能
  重新折叠 raw batch。
- application 的 request/session、确认、失败和反馈状态已经类型化；前端不能自行维护
  `request_id + loading + error` 平行状态。
- NSH 的 GPUI 宿主已有 revision-keyed materialization/cache、surface scope、FrameBudget、
  Performance composition root 和 page-family shell；这些是 NSH 宿主合同，不是独立产品或
  TUI 要逐字复制的 widget 实现。
- 共享语义改动先落主线，NSH/TUI 一次一批；发现缺口先入册再动工，不静默分叉。
- 历史测试数量只作回归证据，不覆盖未列开放合同；lockfile 解析仍受并行 workspace
  manifest/lock 不一致影响。

### tui（Ratatui / Crossterm 前端）

范围：TUI 自己的 terminal-cell presentation、输入、焦点、组件、性能和终端功能平价。
当前状态：底层建设进行中；不创建 commit。

**排产新政（2026-08-29，用户实证驱动）**：用户以 NSH/TUI Performance 页实截图对比
指出：内部工程合同推进的同时，**数据丰富度与功能完成度的 parity 差距被系统性忽略**。
根因是排产只读内部条目、缺一道对发布表面的审图工序。自本轮起的新工序：

1. **每轮排产第一输入 = parity 差距清单**
   （`.private/plans/2026-08-29-tui-parity-gap-inventory.md`，2026-08-29 首版：48 条
   差距，45 条为 projection 已有数据、纯 TUI 渲染工作），NSH 宿主源码为真值，每条带
   NSH 文件:行 可复核；实现后逐条销账。
2. 工程合同尾巴（P0 各条剩余小项）与 parity 修复并行，parity 优先。
3. 涉及 application/shell 契约新增或产品矩阵的，仍走 core 议题
   （`.private/plans/2026-08-29-core-agenda-tui.md`），不单方面动。

**已完成且必须保护的基础**：

- TUI 只消费 shell projection，不直接读取 `/proc`、`/sys` 或命令输出。
- 配置、历史、snapshot export、控制和失败反馈走 app-host/application typed seam。
- `TuiSurface` / `TuiInputScope` 已阻止多个 modal/input owner 同时抢键盘。
- runtime 已有可注入事件源、bounded event drain、dirty draw、TestBackend 运行路径；
  不要退回每个 100ms 无条件重绘或渲染内做阻塞工作。
- CPU/GPU/磁盘/网络/电池/风扇、Apps tree、Services、Startup、Users、AppHistory、
  设置和大量失败态已有行为/渲染测试。
- 历史专项验证：357 项 TUI nextest 全部通过；这不是新合同的完成证明。2026-08-29 工作树
  专项验证曾达到 529/529；包含并行 `capabilities.rs` WIP 的测试与本线程五批并行切片
  （第一批：HitMap 9、binding 矩阵 23、identity 8、组件 3、sparkline 7；第二批遗留
  修复：app_history 8、summary 3、组件迁移 4、surface protocol 10、性能预算 8；第三批：
  row_alignment 6、owned 行缓存+预算改写、Table 组件 4；第四批：收编+字节源、settings
  reconcile+hint 词汇表、SMART 入口 8；第五批：验收电池 21 + EndTask 回归 1）及焦点
  control/paint 切片的测试，不能把增量全部归因于单一线程。

**并行工作树记录（2026-08-29）**：`src/capabilities.rs`、`tests/gui/capabilities_tests.rs`
以及对应 ui-contract capability registry 在本线程工作期间出现，内容属于另一条并行
TUI/component-capability WIP；本线程未修改其文件。`taskmanager-theme` 的历史 Iced feature
binding 与历史 Bevy confirmation 测试路径也在并行修改。不能把测试增加量全部归因于单一线程，
也不把并行在途的 fmt 失败写成 TUI 产品失败或通过。

**TUI 验收电池**：

- 行为：key/paste/mouse/resize/focus gained/lost、modal trap、late completion、cancel、
  duplicate、PID reuse、selection retention。
- 内容：每页 success/loading/empty/stale/partial/permission/unsupported/real zero。
- 尺寸：minimum、short-wide、narrow-tall、wide、中文 locale、长 label/path、无
  Unicode/低色彩。
- 性能：idle dirty skip、event burst、large process list、history ring、graph gap。
- 证据：TestBackend/headless 行为 → TUI capture marker/真实终端帧 → 审查记录；真实
  Niri/终端不得被 fixture 冒充。

**已接受的终端差异**：

- NSH 宿主 sidebar 对应 TUI resource selector；桌面 hover 对应 TUI selected detail；桌面
  toast 对应 typed footer feedback；桌面 drag 有 keyboard/menu 替代。
- TUI 不控制终端字体大小；只读取/保留共享 `ui_size` token。
- NSH 宿主的 pixel layout、Entity 生命周期和 Ratatui 的 cell layout 不共享实现；只共享
  语义、theme token、icon identity 和失败后果。
- TUI 不追求 NSH 宿主的像素或手势相同，追求同一用户意图、数据语义、失败语义和可达性。

### iced（ADR-066 历史 / 非活动）

本节保留 Iced v0.6.1 时代的审计背景，不是当前产品任务或交付线。Iced 不再进入
发布矩阵；后续若要恢复，必须先以新 ADR 和新 task 明确恢复条件。以下内容只作为
历史证据，不得据此声称当前 NSH/TUI 已完成对应视觉或行为交付。

**成熟度标准（2026-08-29 起，所有者定调后的验收纪律）**：此前本线把"完成"错定在
**存在性**（组件存在/行为测试过/差异已登记）上，导致组件全在、观感全面落后的状态
被记成大量 DONE。自本条起，完成度的定义与证据要求如下，适用于全部既有与后续条目：

1. **完成度的证据单位是同场景 GPUI-vs-Iced 截图并排对照**（contact sheet 级），逐区
   核对布局层次、信息密度、数据呈现成熟度、图表正确度与美观度。PNG 存在、单元测试
   通过、能力已登记，单独或合计都**不构成 DONE**。
2. **接线正确 ≠ 视觉完成**：自定义 widget 的树转发正确、行为测试全绿只是必要条件；
   对照 GPUI 参考截图的成熟度审查通过才算完成。
3. **"已登记差异"不是豁免**：每条登记差异每轮复核三点——架构驱动是否仍成立、是否
   实质拉低成熟度、所有者是否仍认可；只登记不复核=糊弄。
4. **报菜名禁令扩展到结论形态**：禁止"已有 X 测试所以完成"式结论；结论必须描述用户
   可见的状态（同屏密度、层次、读数可读性），并附对照证据。
5. **页面级完成度以 GPUI 同页同窗高为基准**：GPUI 一屏可见的成熟度内容（如 per-core
   段），iced 折叠线下有不算有。
6. **"落地"声明的证据门槛**：声称某改动落地，必须同轮给出（a）可编译证明（cargo
   check 干净）与（b）该改动可见效果的场景 capture 或行为断言。共享树不可编译期间，
   一切改动只能声明 STAGED；禁止用改动前的截图/测试结果暗示新改动已生效。
7. **共享树并发纪律**：跨线重构期间禁止并发跑 capture 矩阵（provenance 互踩）与
   交叉修对方的在途文件；发现树不可编译时在台账登记阻断并通知所有者，而不是代改。

按此标准：ICED-024 升级为 **P0 主流（全页视觉/成熟度对齐）**，覆盖全部页面；历史
DONE 结论凡未做过并排对照的，标注"视觉对照待复核"并在 ICED-024 流中补课。

**已知基础（必须保护）**：

- Iced 已有 renderer-local component/focus/virtual-list、responsive 布局预算
  （src/ui/responsive.rs）、history runtime、Alerts route、affinity、first-run 和
  capture/behavior 测试路径。
- Iced 与 TUI/GPUI 共享 shell/application 语义，但不共享 widget state；所有有意差异
  需要挂在同一 shared semantic 上。
- 9 个 canvas::Program 图表（perf_chart、device_chart、rail/trend sparkline、core
  grid、spinner）已覆盖 GPUI 同级的图表视觉（双缓存、hover、渐变、fill_text）；
  渲染表达力不是当前瓶颈。
- 规模与纪律：src 约 38k 行、tests 约 19k 行；`Message` 约 132 变体（src/app.rs:105）；
  `#![forbid(unsafe_code)]`（src/lib.rs:24）。

**维护态规则**：新表格页复用 `virtual_list` + `LazyKey` 即为合规（ICED-009 维护态
裁决 2026-08-29；档案见 archive.md）。

**明确不做（防止跑偏到错误战场）**：

- 默认不做渲染原语/wgpu/自绘管线：canvas 已够用，`forbid(unsafe_code)` 保持不变。
  `GLASS-05` 是所有者批准的能力审计例外，但只允许上游正式发布的公开 custom-primitive
  接口；禁止 vendor/fork/`[patch]` 或本地 `iced_wgpu` 补丁。`patches/cryoglyph` 是既有
  供应链补丁（仅 lru 底线，与上游逐字节一致），不是渲染扩展点，也不能作为先例。
- 不做跨工具包 widget 抽象：iced 组件层与 `taskmanager-ui` parallel，不共享 widget
  代码。
- 不重构动画/帧泵：条件 `frames()` 订阅 + motion policy + 单一 `iced::Animation`
  （modal 入场）已接近正确形态。
- 不接 a11y 桥：G-15 冻结（见 ICED-011，archive.md）。

**验收电池（对齐 TUI 惯例）**：

- 行为：key/mouse/resize/focus、modal 开关、迟到/重复/取消、拖拽出界、菜单外点关闭、
  长列表滚动、PID 复用后的选择保持。
- 内容：每页 success/loading/empty/stale/partial/permission/unsupported/real zero。
- 尺寸：minimum、窄高、中文 locale、长 label/path、Wayland HiDPI。
- 证据：headless 行为测试 → Iced capture marker/真实 Niri 帧 → 审查记录；不得互相
  冒充。任何新自定义 Widget 落地，单元门禁只是必要条件，必须再过一次
  `capture-iced-matrix.sh`（或最小真实启动）才算验证完成（ICED-006 验收事故教训：
  组件树转发接线是无头测试的结构性盲区）。

**负责人边界**：

- 本线程负责 Iced 实现与本台账维护；ICED-001..005 审计项逐项消号。
- 历史记录不产生新活动线；当前共享语义改动先落主线，NSH/TUI 一次一批。
- 不创建 commit；提交由所有者决定。

### bevy（ADR-066 历史 / 非活动）

本节保留 Bevy v0.6.1 时代的审计背景，不是当前产品任务或交付线。Bevy 与独立 GPUI/Iced
产品均已从发布矩阵移除；以下条目只能作为历史参考，不能作为当前产品声明或排期依据。

## 全线纪律（当前不允许的捷径）

- 不把 TUI 的 cell、Ratatui widget 或 GPUI Entity 上提到 core/application/shell。
- 不为填平表面差异制造零值、默认成功、假历史或未经确认的 capability。
- 不为新能力新增 vendor、fork、`[patch]` 或私有分支来绕开发布依赖的公开 API；锁定版本
  做不到就登记 `NO_GO`/`BLOCKED` 与上游恢复条件，禁止把本地补丁包装成已支持。
- 不用单个宽屏截图、源码字符串、固定测试数量或"help 中出现了"证明功能已接通。
- 先做最小可验证切片，跑行为/渲染门禁，再扩大范围。
