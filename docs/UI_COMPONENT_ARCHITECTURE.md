# 自有 UI 组件层总纲

TaskForest 拥有皮肤、文案、图标、列定义、业务投影与命令映射；GPUI 组件归 `taskmanager-ui`。
Bevy/Iced 基础组件与纯文本、窗口算法和中立 surface 值统一归共享仓库 `libs/zhuge-ui-kit`（`zhuge-ui-kit-bevy`、`zhuge-ui-kit-iced`、`zhuge-ui-core`、`zhuge-ui-tokens`），直接导入 owner，不留转发或重复实现。
共享依赖由根 Cargo.toml 声明 crates.io 精确版本，并由 Cargo.lock 绑定 registry checksum；本地联调覆盖不得提交成发布状态。共享包只提供通用行为、token 与纯算法。

## 边界

| 模块 | 职责 |
|---|---|
| `taskmanager-theme` | palette、mode、skin、font、UI size、density、motion、semantic colors |
| `taskmanager-icons` | `IconId` 到资产的稳定语义映射与可选 renderer adapter |
| `taskmanager-assets` | 嵌入 SVG、字体、产品资源和 provenance |
| `taskmanager-ui` | GPUI primitives、inputs、overlays 和样式组合 |
| `taskmanager-ui-contract` | 页面、命令、焦点、语义快照和 icon identity 合同 |
| `taskmanager-gpui` | RootView、页面投影、窗口状态和 GPUI 绘制 |
| `taskmanager-iced` | Iced 页面组件、焦点/激活壳、Canvas、虚拟表格和响应式布局 |
| `taskmanager-bevy-ui` | `bsn!` 场景组合的页面、表格/图表/控件与确认面（`src/widgets.rs`） |

组件层不拥有 provider、业务 reducer、窗口组合或系统路径。慢 I/O、历史查询和权限请求
必须在更下层完成，组件只呈现 typed projection。

## 组件族

- Primitives：label、selectable text、button、icon button、badge、pill、divider、spinner、progress、tooltip、scrollbar、toolbar、state panel、card surface；
- Inputs：switch、slider、checkbox、text input、search input、select；
- Overlays：layer stack、dialog、popup、context menu、dropdown、toast；
- Layout：page viewport/frame/scaffold、list-page scaffold、scroll region；
- Data：table、row selection、data row、key/value row、status cell、empty/loading/error/recovery state；搜索高亮的匹配几何由合同层单一引擎（`taskforest_core::core::text::match_ranges_ascii_ci`，ADR-020）提供，共享 UI 层不再持有第二套匹配实现。

每个组件必须有键盘路径、焦点可见态、语义名称/角色/状态、窄窗口行为和失败/禁用表达。
危险操作只提交 typed intent；确认框关闭、取消和 Escape 不产生副作用。
只读详情 `SelectableText` 提供指针选择和 Ctrl/Cmd+C，GPUI 另有 Ctrl/Cmd+A；Iced 保留 Ctrl+A
给行摘要，多行日志逐行选择、Linux Iced 释放时同步 PRIMARY；TUI 交终端处理。Bevy 点击选整段、
无区间/可见高亮，登记 `Divergent`；应用自有选区每窗口单项，新选清旧；密集表格先解决行选择、双击、列拖宽仲裁。

## 参考语义与组件挂载

`taskmanager-ui` 拥有每条能力的语义，但这不等于每个能力都挂载了同名参考组件。能力注册表在
语义合同（semantic contract）与已挂载组件（mounted component）之间做 typed 区分：
`ComponentCapability::reference_path` 指向定义该能力语义的模块；当没有任何生产路径挂载该组件、
各端各自组合同一套语义时，该能力登记为语义合同（`is_semantic_contract`）。参考端 GPUI 对
语义合同能力声明 `Ported`（前端本地组合），不得声明 `Reference`；把“参考文件存在”当成
“参考端挂载了控件”会触发 `ReferenceComponentNotMounted` 门禁。只有真实生产路径挂载
`reference_path` 组件时，`Reference` 才成立。

当前已审计的语义合同集合（唯一权威是 `is_semantic_contract`，由
`only_the_audited_capabilities_are_semantic_contracts` 钉住）：`SearchInput`（GPUI 组合
`list_view::search_box_sized`）、`Checkbox`（GPUI 用 checked 菜单项与开关 pill 组合二态选择）、
`Tree`（GPUI 用进程树行投影实现展开/收起）、`VirtualList`（已挂载表格渲染 gpui `uniform_list`，
参考模块只提供可见区间与滚动句柄算法）。其余能力保留 `Reference`，因为审计确认参考端有真实生产
消费者挂载其组件。该集合是审计结果而非白名单：未登记不表示组件已挂载，新增能力或参考组件改挂载点时
必须在同一变更重做审计并更新注册表与测试。

## 尺寸与密度合同

- 桌面界面尺寸只有 `UiSize::{Small, Standard, Large}` 一条产品轴；Standard 是新安装和旧配置
  缺省值，正文基准为 16px，Small 以原 14px 几何兼容高密度需求，Large 正文为 18px。
- UI size 控制字体、图标、常规控件与 toolkit 产品缩放；系统 DPI/Wayland 分数缩放由 compositor
  独立提供并与之相乘。禁止把用户 UI size 写成 DPI，或覆盖系统 scale factor。
- `RowDensity::{Comfortable, Compact}` 只控制数据行的垂直 padding 与 leading；Compact 不得缩小
  字体。页面字号、密度和窗口断点是三个独立事实，配置字段也必须独立持久化。
- GPUI 的 `FONT_*` 是根字号相对令牌，窗口按 Small/Standard/Large 设置 14/16/18px rem；旧页面
  的显式令牌因此统一响应。新增文字必须使用语义或 `FONT_*` 令牌，禁止新增裸 10–13px 正文。
- Iced 通过 application `scale_factor` 施加产品缩放，仍保留 winit/compositor DPI；Small 是旧
  1.0 基线，Standard/Large 按 16/14、18/14 放大整个控件树。TUI 不控制终端模拟器字体，但读写
  配置时必须保留桌面 `ui_size` 字段。
- Standard 下中文说明文字不得低于 12px；常规正文、表格值和可点击标签以 16px 为基准。字号
  切换必须即时重排，不能只缩放 glyph 而保留会裁字的固定行高。

## GPUI 弹性布局合同

实现顺序、预算公式、整组准入和收口清单统一见 [ELASTIC_LAYOUT_PLAYBOOK.md](ELASTIC_LAYOUT_PLAYBOOK.md)；
本节定义组件边界，playbook 定义动手流程，二者不能被页面特化覆盖。

- root 先消费窗口、装饰、告警和导航方向，生成一次 `FrameBudget`；它扣除实际 shell chrome
  后生成 `ContentBudget`，页面只消费这个内容槽位，不在每个页面重复判断窗口宽高。横向
  `LayoutProfile` 固定区分 ultra-compact、compact、standard 和 wide，垂直空间是独立 typed axis，
  因此超宽矮窗仍可合并横向 chrome，同时折叠吃高度的次级内容。
- `PageLayoutBudget` 是从 `ContentBudget` 导出的兼容页面投影；Performance、Apps、Startup、System
  各自在页面边界恰好一次映射为 exhaustive page presentation，primitive 不再接受
  `compact`/`fill` 等响应式 bool，也不能重新读取 viewport 像素。
- Performance 的设备导航、主视图和统计栏由同一份页面槽位预算分配：不足以容纳三列时，设备栏
  自动变为横向 strip；统计栏下沉为 stacked 或在极限空间隐藏，主视图始终保留可读最小宽度。
  持久化侧栏宽度只是偏好，当前帧会在槽位上限内临时收缩，不会污染独立 App 的窗口状态。
- Performance 实时图的滚动边界是硬合同：只有左侧设备选择栏（sidebar/strip）允许滚动；主视图和右侧
  统计栏必须使用固定视口与弹性分配，不能挂载 `scroll_region`、`uniform_list` 或隐式滚动句柄。
  下方内容必须在进入视口前整组适配、摘要或省略，最后一行不得靠裁切或滚动来“解决”。
- 持久化历史回放是独立的只读检查面：固定时间窗口、刷新与返回操作围住一个 bounded
  body viewport；全部记录保持可达，滚动不能移动标题、操作或视口边缘。实时设备导航不
  混入回放面；曲线覆盖选定记录窗口，缺失区间和负值坐标都不能被抹掉。
- 所有右侧 detail/stat rail 共享 label/value 槽位：复合事实必须拆成独立行，超长值只能在自己的
  bounded value 槽内截断或换行，不能把标签挤出行首、把值推过边框，或用一条超长字符串填满窄栏。
- 自适应网格必须以内容最小可读宽度为约束，允许换行但禁止压缩文字、图表和操作控件到不可见；`flex_1` 的兄弟必须显式
  `min_w(0)` / `min_h(0)`，滚动内容必须保留真实 intrinsic extent。
- 页面自身拥有 pinned trailing rail 时，`PageFrame` 的外层 trailing inset 必须归零；可点击的
  rail 宽度由 tracked viewport 内部预留，不能在 rail 外再留一条无归属空带；主内容列仍必须在
  divider 前拥有 budget 分配的内部 trailing inset，不能让图表或文字贴住 rail。
- 稀疏页面优先让主图或主详情填充剩余空间；密集表格优先保持行高和关键列可读，次要列进入隐藏、横向滚动或详情面板。
- 每个新布局至少覆盖窄窗口、标准窗口、宽窗口、垂直导航和长文本；不能用单张宽屏截图证明弹性成立。

## GPUI 动效与帧预算合同

- 动效只能表达状态、层级和因果：页面/面板出现、导航选择、恢复提示、图表数据变化和焦点反馈；禁止给虚拟化列表逐行
  添加持续动画。
- 统一使用 theme motion policy 和稳定 `ElementId`；默认过渡保持在 80/120/180ms 等级，必须有 reduced/no-motion 路径。
- 高频 telemetry 只更新动态图层；网格、渐变、静态文字和曲线几何应按数据 revision、尺寸、主题和选项缓存。hover 只刷新
 交互层，不得触发整页数据 fold 或 O(N) 重建。
- 阴影、模糊和重复 canvas pass 只用于有限层级；密集表格、侧栏和可滚动行使用边框/色阶表达层次。
- 动效验收除最终帧外，还要验证 0%、中间帧和稳定帧的布局边界；性能验收必须证明 UI-only frame 不复制历史数据。

## 页面架构与特化边界

- GPUI 顶层页面统一经过 `page_viewport` / `PageScaffold` / `PageFrame`；长内容使用
  `scroll_region`、`auto_scroll_region_fill`、`bounded_scroll_region` 或带 rail 的同族 helper，
  页面不得重新拼 flex/min-size 约束。稀疏详情页使用 fill 变体：内容不足时主图占满剩余
  视口，内容超出时保留真实滚动范围。
- Iced 的根入口是 `ui.rs::view`，统一经过 `components::page_scaffold`；Performance 的页面壳、
  设备选择、详情映射和有界 rail 位于 `ui/performance.rs`，页面模块只保留自身的数据投影和交互编排。
- Services、Startup、Users 共用 Iced 的表格/状态组件；GPUI 的 Process Insights、Dashboard、
  Process Details 与 Iced 的对应页面保持 toolkit-local，不共享 widget 状态。
- 页面特化组件必须组合已有 surface、state、row、key/value、toolbar 和 scroll primitives；
  重复第二次的几何/状态语义必须下沉到对应 toolkit 组件层：GPUI `taskmanager-ui`、Iced
  `components.rs`、Bevy `widgets.rs`（[Bevy 章程](../crates/taskmanager-bevy-ui/docs/BEVY_UI_FRONTEND.md)）。
  特化要说明数据/交互边界并补窄窗口、焦点和失败态回归；不得用 alias、改名 re-export 或
  forwarding facade 绕过组件边界，跨层类型从 owner crate 显式模块导入。
- Iced 组件入口是 `components.rs`，控件族拆在 `controls.rs` 与 `controls/`；`focus.rs` 负责
  可访问激活壳，`taskmanager-theme::surface` 负责语义玻璃 role 到 tier/elevation 的唯一映射，
  Iced `theme.rs` 负责 toolkit 样式投影，`theme/control_measurement.rs` 负责
  `ControlRole`/`resolve_size` 映射。checkbox、text_input、select、progress 与按钮均有真实生产
  挂载（Users 会话动作、Network 信号条、Applications 优先级均已收敛到共享组件），原生多行
  TextEditor 与参考端一致地无多行文本语义、仅由行为测试覆盖；焦点环遵守共享输入模态策略。
  它们与 `taskmanager-ui` 平行而非上下游关系。

## 四端对齐与“求同存异”质量基线

TaskForest 践行“求同存异”端际契约治理：四端（GPUI、Iced、TUI、Bevy）在用户意图（`ProductIntent`）、
命令集（`CommandId`）、列规范（`PROCESS_COLUMNS`）与焦点生命周期上保持 100% 强类型同源；
在渲染范式与交互表达上，充分尊重并发挥 toolkit 原生优势。Toolkit 原生差异是第一等的主动设计资产，
绝非妥协产物：

- **GPUI（TaskForest-G，参考表面）**：基于 GPUI Kit 0.12.0 / gpui-pre 0.3.15 保留模式 GPU 画布。以根字号 rem
  弹性布局预算（`UiSize::{Small, Standard, Large}`）为基准，提供浮层 Toast 栈、指针拖拽实时调宽、
  微像素平滑图表与多设备并行卡片。
- **TUI（TaskForest-T，字符网格与键盘优先）**：基于 Ratatui 的离散字符网格。
  - *Braille Sparkline*：利用 Unicode 盲文点阵（U+2800..U+28FF，单格 2×4 = 8 点分辨率）在 1 行高内
    提供纵向 4 倍、横向 2 倍精度的历史走势曲线；
  - *纯键盘驱动与单行底栏*：放弃悬浮 Toast 与鼠标悬停，通过底部单行 `footer.activity-line` 提供即时
    状态；模态使用 `Clear` + `Block` 且 `Esc` 绝对优先；
  - *真实性保障*：未支持标量严格呈现 `—`，绝不虚构零值；文本选择归属终端模拟器。
- **Iced（TaskForest-I，纯函数式 TEA）**：基于 Elm 架构（Model-Update-View）。
  - *纯函数式虚拟表格*：通过 `VirtualWindow` 与 `lazy` 仅材料化可视行，杜绝命令式状态泄漏；
  - *单行紧凑控件条（Presets Ribbon）*：在 720×480 等小视口下，预设条收敛为 32px 横向滑轨，工具栏
    强制单行或纯图标，为数据网格保留至少 7–9 行有效高度；
  - *底部反馈行*：操作反馈收敛于窗口底栏，维持纯函数界面的平静与稳定。
- **Bevy UI（TaskForest-B，纯数据驱动 ECS）**：基于 Bevy 0.20 实体-组件-系统。
  - *100% `bsn!` 场景树*：无 DOM 树或命令式回调，所有元素为携带响应式组件的实体；
  - *拾取穿透纪律*：按钮子实体强制挂载 `Pickable::IGNORE`，确保点击事件穿透父按钮；
  - *自适应弹性槽位*：列宽采用 flex 比例自适应而非鼠标拖拽把手，保障游戏/引擎视口稳定。

各端声明的 `AcceptedDifference` 或 `Divergent` 必须明确绑定上述质量基线，严禁以“实现困难”
为由引入未经治理的功能缺失或静默降级。

## 视觉不变量

- 颜色只能来自 `taskmanager_theme` token；禁止在组件中新增产品色 literal。间距、字体、行高、
  圆角和动画使用 token；`px(...)` 只用于明确的几何合同（Bevy 前端升格为 rem 尺寸轴并机械强制）。
- 可选择的应用汇总行使用 `ProcessRowId::Application(root_identity)`；root identity 仅是实时树查找键，
  不是代表 PID。分类标题是结构行，真实进程行才使用 `ProcessRowId::Process(identity)`。
- 渲染入口先完成数据 fold；同一 projection 同时服务鼠标、键盘和辅助技术。
- 组件不复制 core 文本匹配、时间、格式化或可用性规则；共享规则只有一个实现。typed vocabulary（告警指标、严重级别、服务动作、会话动作、NPU 引擎、开机档位与范围）的目录键由 `taskforest-core` 拥有，本地化解析由 `taskmanager-application::i18n` 的具名解析器拥有；前端只调用解析器，不自己写 `t(<x>.i18n_key())`，也不自己持有第二套词汇表。
- 组件层保持零第三方 GPUI 组件依赖；上游代码只作研究材料，不复制 GPL UI 源码。

## 交互状态机合同

跨 crate 的 owner 台账、确认/request/ECS/quit/feedback 迁移与批处理顺序只见
[`STATE_OWNERSHIP.md`](STATE_OWNERSHIP.md)，本文件不复制状态矩阵。

组件层只补充 renderer 约束：每个前端至多一个阻断式 primary surface；输入先解析唯一
`InputScope`，键盘、指针、焦点、辅助语义和 dismiss 消费同一 projection。GPUI
`GpuiSurfaceKind::{Shared, Local}`、Iced/TUI 对应 scope 只组合 shared application surface 与真正的
renderer-local payload；Cancel/Escape/Close/Scrim/PageChanged/TargetUnavailable/Completed 不产生
平台 effect。Render 只消费 immutable frame，mount/paint/focus 协调可以留在 toolkit，session、
surface 迁移、后台 completion 和 effect 必须在 event/update system 完成。

GPUI 与 Iced 的持久显示偏好均由一次 config snapshot 原子投影；长寿命设置表单使用
Clean/Dirty/Conflict。projection cache 只返回 owned snapshot，不向 view 暴露 `RefCell` guard。

## 验收

组件改动需要行为回归、焦点/语义回归和适用的当前构建视觉证据；边界门禁必须继续证明
没有回流到外部组件层。质量入口见 [`QUALITY_GATES.md`](QUALITY_GATES.md)，视觉入口见
[`screenshots/README.md`](screenshots/README.md)，实现细节见 `crates/taskmanager-ui/README.md`
与 `crates/taskmanager-theme/README.md`。

GPUI 帧断言只读取 debug selector 的几何：vendored `debug_bounds` 是帧级缓存且不随帧
清理，所以“某元素在新帧消失”不能在同一窗口内断言——缺席只能取“该窗口从未画过”语义，
需要对照时另开一个只渲染目标状态的新窗口，存在性断言必须落在真实画出的帧上。测试
harness 必须在每帧按 typed snapshot 重建元素，禁止用 `mem::take`/`mem::replace` 交付
一次性 `Div`：GPUI 在 `add_window` 期间可能先渲染一次，被消费的元素会让断言帧为空。
