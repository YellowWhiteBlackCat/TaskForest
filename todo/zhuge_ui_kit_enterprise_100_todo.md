# Zhuge UI Kit & TaskForest 企业级 100 项后续工作演进台账

> 本文件为公开工程规划台账，存放在 `todo/` 目录中并随公开仓库发布（密钥、账号与
> 主机绝对路径已脱敏）。
> 涵盖 `libs/zhuge-ui-kit` 的共享 `zhuge-ui-core`、`zhuge-ui-tokens` 算法/Token 层，
> 以及面向当前 NSH/TUI 产品的 Ratatui 适配与工程化工作。Iced、Bevy 与独立 GPUI
> 适配器条目只保留为 ADR-066 历史记录，不代表当前产品或发布矩阵。
> 按照 5 大阶段（Phase 1 至 Phase 5）推进，每阶段 20 项，每项具备唯一稳定编号、执行线归属、核心定位、范围实现与验收依据。
>
> **版本与目标（2026-12-28 起）**：每项 header 必须带 `[version: ...]`、`[kind: ...]`、
> `[target: ...]`。当前公开发布基线是 `v0.7.2`（`6093bf73`），当前开发窗口是 `0.8.0`；
> 未完成的活动项统一排入 `0.8.0` 或更晚，不能伪造 `DONE`。当前活动目标是共享算法/Token、NSH/TUI 与 infra；
> Iced、Bevy、独立 GPUI 目标只允许出现在明确标注 `ADR-066 历史/非活动` 的条目中。
> `kind: bug` 必须当前窗口修完；`kind: arch-risk` 必须三个版本内关闭。

---

## 阶段一：`zhuge-ui-core` 与 `zhuge-ui-tokens` 纯算法与 Headless 状态机深化（001 - 020）
目标：将 NSH/TUI 共享的纯 Rust 算法、离散数据结构与 Headless 交互状态机彻底沉淀，零 GUI 依赖，panic-free，高覆盖测试。

### UIKIT-001 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-core]：`zhuge-ui-core` 双向虚拟滚动物理动量与边界弹簧阻尼模型（Spring Damping Motion）
- **核心定位**：为跨端虚拟列表提供一致的弹性触顶/触底阻尼回弹曲线与惯性滚动减速算法。
- **范围与实现**：在 `zhuge-ui-core::virtual_list` 中增加 `ScrollMomentum` 与 `SpringPhysics` 纯数值算式，支持质量、刚度、阻尼比配置。
- **验收依据**：无头数学单测覆盖极端滚动速度与边界回弹点，能量递减无下溢无死循环，不依赖任何 GUI 运行时。

### UIKIT-002 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-core]：`zhuge-ui-core` 虚拟列表非均匀行高快速二分查找与前缀和树（Fenwick Tree Prefix Sum）
- **核心定位**：支持折叠树节点与展开详情卡片非均匀行高时的 O(log N) 视口索引定位。
- **范围与实现**：在 `zhuge-ui-core` 引入基于静态数组或紧凑向量的 Fenwick 树前缀和结构，计算给定像素偏移对应的行索引区间。
- **验收依据**：100,000 行动态高度更新与查询延迟 < 1微秒，单元测试覆盖连续单行高度突变与区间查询一致性。

### UIKIT-003 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-core]：`zhuge-ui-core` 表格多列排序与多重过滤谓词组合引擎（Multi-sort & Predicate Combinator）
- **核心定位**：沉淀统一的列排序优先级链（如先 CPU 降序，再 Memory 降序，再 PID 升序）与组合过滤状态机。
- **范围与实现**：在 `zhuge-ui-core` 提供 `SortKeyChain<T>` 与 `PredicateCombinator<T>`，支持布尔代数（AND/OR/NOT）与稳定排序索引生成。
- **验收依据**：NSH/TUI 消费相同的排序列输入时，输出的实体顺序与稳定置顶规则逐项一致。

### UIKIT-004 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-core]：`zhuge-ui-core` 表格列宽弹性拖拽与最小内容保护约束算法（Column Resize Constraint Solver）
- **核心定位**：多列宽联动调整时的弹性分配与最小可视保护（防挤压至 0 宽）。
- **范围与实现**：在 `zhuge-ui-core` 建立一维盒约束求解器，输入总宽、各列最小/最大限制、当前权重与拖拽位移，输出确定整数像素宽。
- **验收依据**：窗口极度缩窄时优先压缩弹性列并保护固定列底线，单测覆盖边界突变无越界。

### UIKIT-005 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-core]：`zhuge-ui-core` Headless 树状结构平铺（Flat Tree Projection）与展开/折叠深度代数
- **核心定位**：将任意嵌套的进程树/分组结构平铺为虚拟列表可单层遍历的行流。
- **范围与实现**：提供纯函数式 `FlatTreeTransformer`，负责节点展开状态字典解析、前缀引导线类型（I形、L形、T形）与深度标记。
- **验收依据**：支持 50,000 节点树在 2ms 内完成状态变更与平铺数组重建，引导线连通性单测全绿。

### UIKIT-006 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-core]：`zhuge-ui-core` 连续范围选择（Shift-Click Anchor）与离散多选状态机（Disjoint Multi-Selection）
- **核心定位**：标准化 NSH/TUI 键盘+鼠标的列表多选行为逻辑。
- **范围与实现**：实现无头 `SelectionModel<Id>`，管理 Anchor 项、Focus 项、已选集合与选择范围反转逻辑。
- **验收依据**：单元测试覆盖 Ctrl+A 全选、Shift+方向键区间扩缩、离散反选与列表数据刷新时的存活校验。

### UIKIT-007 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-core]：`zhuge-ui-core` 视口感知弹出层（Popover/Tooltip/Dropdown）防溢出碰撞检测与锚点翻转算法
- **核心定位**：悬浮窗、右键菜单、Tooltip 在靠近窗口四壁时的智能贴靠与重定向。
- **范围与实现**：建立纯几何 `OverlayPlacementSolver`，支持 12 个放置方位（TopStart..BottomEnd），根据可用空间自动翻转对齐。
- **验收依据**：单测覆盖四角边界越界测试，保证弹出层边界 100% 落在视口保护区内。

### UIKIT-008 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-core]：`zhuge-ui-core` 多模态输入焦点寻路与网格空间定向导航算法（2D Spatial Focus Navigation）
- **核心定位**：在复杂仪表盘或网格卡片中，按上下左右方向键智能寻找最近焦点候选。
- **范围与实现**：实现基于欧氏距离与投影重叠权重的 2D 空间焦点判定器 `SpatialFocusFinder`。
- **验收依据**：无头测试覆盖不规则网格排布，方向寻路结果稳定符合人类直觉。

### UIKIT-009 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-core]：`zhuge-ui-core` 国际化文本折行边界（UAX #14）与零分配字素簇截断（Ellipsis Engine）
- **核心定位**：在无排版引擎介入下，提供高效的字符串测量与尾部/中间省略截断。
- **范围与实现**：基于 `unicode-segmentation` 提炼 `TruncatePolicy::{End, Middle, Clip}` 迭代器，避免中间堆分配。
- **验收依据**：中英文混排、Emoji、变音符号单测覆盖，零堆分配，字符截断位置严格在字素簇边界。

### UIKIT-010 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-core]：`zhuge-ui-core` 浮点与数值单位格式化缓存（零堆分配 Byte Buffer Formatter）
- **核心定位**：消除高频遥测（每秒 60 帧）时产生的大量格式化字符串临时分配。
- **范围与实现**：提供栈上固定 32 字节缓冲区的数字与单位格式化器，支持 B/KB/MB/GB/TB 与 %/MHz/℃ 快速转换。
- **验收依据**：基准压测显示格式化零堆分配，输出结果与系统既有规则严格一致。

### UIKIT-011 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-core]：`zhuge-ui-core` 采样数据降采样（LTTB - Largest-Triangle-Three-Buckets）高保真降噪算法
- **核心定位**：在历史趋势图长周期（如 24 小时 86,400 点）渲染时，将其保真抽取至视口像素点数（如 800 点）。
- **范围与实现**：在 `zhuge-ui-core` 实现泛型 LTTB 算法，保留视觉特征极值（波峰、波谷）并维持单调时间戳。
- **验收依据**：100,000 点抽样耗时 < 5ms，抽样结果保留 100% 的极值脉冲特征。

### UIKIT-012 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-core]：`zhuge-ui-core` 趋势图断点保真（Honest Gap）与非有限值（NaN/Inf）统计分析器
- **核心定位**：统一各端图表对于采样中断（如休眠唤醒、不可用传感器）的诚实缺失语义。
- **范围与实现**：提取 `SamplingSeriesAnalyzer`，统一计算有效点数、最大值、最小值、加权平均与有效线段区间。
- **验收依据**：与 NSH/TUI 共享场景断言逐项对齐，严禁将断点伪造为 0.0。

### UIKIT-013 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-core]：`zhuge-ui-core` 快捷键上下文冲突消除与快捷键序列（Key Chord Matcher）状态机
- **核心定位**：处理类 Vim 组合键（如 `g g`、`d d`）与全局/局部快捷键的优先级裁定。
- **范围与实现**：实现无头 `KeyChordEngine`，带超时重置与上下文作用域（Global, Table, InputModal）压栈。
- **验收依据**：单测覆盖快捷键抢夺与前缀树匹配，各作用域切换时无残留按键状态。

### UIKIT-014 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-core]：`zhuge-ui-core` Headless 模态与浮层栈管理器（Modal Stack & Focus Trap State）
- **核心定位**：多层弹窗（如设置 -> 诊断详情 -> 确认杀死）堆叠时的 Esc 回退与焦点围栏。
- **范围与实现**：实现 `OverlayStack<T>`，拥有顶层判定、背景点击阻断与焦点回弹标记。
- **验收依据**：无论打开多少层模态，按 Esc 均按逆序精准退出，顶层获得唯一交互权。

### UIKIT-015 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-core]：`zhuge-ui-core` 撤销/重做命令栈（Undo/Redo History Ledger）
- **核心定位**：为视图偏好、列排序、告警规则编辑提供轻量级操作历史管理。
- **范围与实现**：实现泛型可变容量的环形命令历史栈，支持不可变状态快照。
- **验收依据**：单测覆盖溢出截断、分叉重做失效与状态完全还原。

### UIKIT-016 `OPEN` [line: zhuge-ui-tokens] [version: 0.8.0] [kind: feature] [target: zhuge-ui-tokens]：`zhuge-ui-tokens` APCA（Accessible Perceptual Contrast Algorithm）先进对比度支持
- **核心定位**：引入下一代 Web/应用无障碍感知对比度算法，提升 WCAG 2.1 之外的灰底与深色模式辨识度。
- **范围与实现**：在 `zhuge-ui-tokens` 补充 `apca_contrast(text_color, bg_color) -> f32` 纯计算函数。
- **验收依据**：与 W3C APCA 参考测试向量逐项匹配，误差 < 0.1%。

### UIKIT-017 `OPEN` [line: zhuge-ui-tokens] [version: 0.8.0] [kind: feature] [target: zhuge-ui-tokens]：`zhuge-ui-tokens` 动态色彩空间转换（Oklab, Oklch, Linear sRGB）无失真插值器
- **核心定位**：解决图表与热力图色彩在 sRGB 空间直接线性插值时出现的发灰、偏色问题。
- **范围与实现**：在 tokens 中加入 Oklab 色彩空间定义与色相环平滑旋转插值函数。
- **验收依据**：两端色阶过渡均匀无死区，色温与亮度渐变平滑，单测覆盖色域截断保真。

### UIKIT-018 `OPEN` [line: zhuge-ui-tokens] [version: 0.8.0] [kind: feature] [target: zhuge-ui-tokens]：`zhuge-ui-tokens` 语义设计 Token 跨平台编解码器与模式切换状态机
- **核心定位**：规范化深色、浅色、高对比度与跟随系统策略的状态机解析。
- **范围与实现**：提供纯类型化 `ThemeModeEvaluator`，统一处理系统偏好与用户显式覆盖的解析流水线。
- **验收依据**：单测覆盖所有桌面环境偏好输入与手动开关组合，保证结果确定且无歧义。

### UIKIT-019 `OPEN` [line: zhuge-ui-tokens] [version: 0.8.0] [kind: feature] [target: zhuge-ui-tokens]：`zhuge-ui-tokens` 响应式栅格与多阶排版模数比例尺系统（Typography Modular Scale）
- **核心定位**：消除各前端硬编码字号与间距，统一为基准模数步进（8pt 网格与 1.25 黄金字重阶梯）。
- **范围与实现**：定义 `TypeScale::{Caption, BodySmall, Body, Subheading, Heading, Display}` 与 `Spacing::{Xxs..Xxl}`。
- **验收依据**：NSH/TUI 消费同一阶梯，禁止任何裸像素字号或边距字面量。

### UIKIT-020 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: infra] [target: zhuge-ui-kit]：`zhuge-ui-kit` 核心 crate 零依赖安全与 MSRV 1.101.0 机械约束门禁
- **核心定位**：保障核心算法库绝对纯净，杜绝任何 GUI 宿主或复杂外部依赖渗入。
- **范围与实现**：在 `zhuge-ui-kit` CI 中加入 `cargo tree` 依赖审计脚本，强制 `zhuge-ui-core` 与 `zhuge-ui-tokens` 零外部复杂依赖。
- **验收依据**：`cargo tree -p zhuge-ui-core` 仅允许包含 `serde` 与 `unicode-segmentation`。

---

## 阶段二：`libs/zhuge-ui-kit` 适配记录与当前 TUI 子集（021 - 040）
目标：保留 ADR-066 之前的适配器历史，同时只为当前 TUI 维护 Ratatui 绑定；
Iced、Bevy 与独立 GPUI 条目均明确为历史/非活动。

### UIKIT-021 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-bevy]：[ADR-066 历史/非活动] `zhuge-ui-kit-bevy` BSN 声明式场景宏生成效率与编译期语法诊断增强
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：优化 Bevy BSN 宏展开，提供清晰的报错信息与极致编译速度。
- **范围与实现**：重构 `bsn!` 过程宏，支持类型推导提示与 rem 单位静态检查。
- **验收依据**：非法单位在编译期报错并指出源文件行列，宏展开后无冗余临时变量。

### UIKIT-022 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-bevy]：[ADR-066 历史/非活动] `zhuge-ui-kit-bevy` 基于 `VirtualScrollSlot` 的实体回收池与复用流水线
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：消除 Bevy UI 在长列表高速滚动时频繁创建/销毁 Entity 造成的帧率抖动。
- **范围与实现**：在 `zhuge-ui-kit-bevy` 提供 `SlotEntityPool`，复用固定的可见行 Entity 节点，仅更新组件数据。
- **验收依据**：万行列表在 144Hz 滚动下零 Entity 内存抖动与 GC 开销。

### UIKIT-023 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-bevy]：[ADR-066 历史/非活动] `zhuge-ui-kit-bevy` 官方 Headless Button / Toggle 场景与无障碍 AccessKit 节点合成器
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：为 Bevy UI 节点自动挂载标准的 AccessKit 角色、标签与动作组件。
- **范围与实现**：在 BSN 模板中自动关联 `AccessibilityNode` 与键盘/点击交互系统。
- **验收依据**：屏幕阅读器可识别所有按钮与开关的状态切换，行为测试通过。

### UIKIT-024 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-bevy]：[ADR-066 历史/非活动] `zhuge-ui-kit-bevy` 响应式布局容器组件与 rem 自动转换器
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：根据窗口当前根字号（Root Rem）动态计算并更新 UI 节点的 `Val::Px`。
- **范围与实现**：实现 `RemScalingPlugin`，在窗口大小或 DPI 变动时无闪烁同步所有标度。
- **验收依据**：DPI 缩放变动时整窗布局按比例平滑伸缩，无文字截断或布局穿透。

### UIKIT-025 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-bevy]：[ADR-066 历史/非活动] `zhuge-ui-kit-bevy` ECS 驱动的模态遮罩与焦点锁定系统（Modal Backdrop & Focus Fence）
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：在 Bevy UI 场景中实现类似 HTML `<dialog>` 的强交互拦截层。
- **范围与实现**：通过 ECS System 控制只允许当前模态子树接收 `Interaction` 事件，背景实体事件一律短路。
- **验收依据**：模态开启期间，背景进程列表无法被点击或滚动，单测与 Wayland capture 验证。

### UIKIT-026 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-bevy]：[ADR-066 历史/非活动] `zhuge-ui-kit-bevy` 光学玻璃（WESL Shader）通用材质接入封装
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：将磨砂玻璃、高斯模糊与折射效果封装为通用的 Bevy `UiMaterial`。
- **范围与实现**：封装 `OpticalGlassMaterial` 与材质初始化插件，规范 Uniform 传入接口。
- **验收依据**：下游调用只需一行 `commands.spawn((OpticalGlassBundle, ...))` 即可启用液态玻璃质感。

### UIKIT-027 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-iced]：[ADR-066 历史/非活动] `zhuge-ui-kit-iced` 0.14 自定义高性能虚拟滚动表格 Widget（Iced Virtual Table）
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：为 Iced 提供企业级数据表格组件，原生支持列宽拖拽、双向滚动与行缓存。
- **范围与实现**：在 `zhuge-ui-kit-iced` 编写完整的 `iced_core::Widget` 实现，接入 `zhuge-ui-core` 的带律算式。
- **验收依据**：支持 10 万行渲染，帧率稳定 60fps，鼠标拖拽列宽平滑无延迟。

### UIKIT-028 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-iced]：[ADR-066 历史/非活动] `zhuge-ui-kit-iced` 自定义 Canvas 图表双缓冲与视口裁剪优化
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：彻底消除复杂波形图重绘时的 CPU 栅格化开销。
- **范围与实现**：基于 `iced::widget::canvas::Cache` 封装 `MetricChartCanvas`，分离静态网格层与动态折线层。
- **验收依据**：采样点刷新仅重绘动态层，CPU 占用下降 70% 以上。

### UIKIT-029 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-iced]：[ADR-066 历史/非活动] `zhuge-ui-kit-iced` 富文本高亮徽章与标签组合组件（Badge & Tag Primitives）
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：统一各类状态标识（Running, Sleeping, Stopped, Alert）在 Iced 的排版与圆角表现。
- **范围与实现**：提供 `StatusBadge` 与 `SearchHighlightText` 原语，精确遵循 tokens 规范。
- **验收依据**：视觉接触表比对与 GPUI 对应的 Tag 结构完全等价。

### UIKIT-030 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-iced]：[ADR-066 历史/非活动] `zhuge-ui-kit-iced` 键盘焦点导航环与按键消息拦截适配器
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：解决 Iced 默认组件焦点管理分散的问题，提供全局焦点链。
- **范围与实现**：实现 `FocusChainManager`，处理 Tab / Shift+Tab 循环与组件焦点环高亮绘制。
- **验收依据**：纯键盘可在表格行、输入框、工具栏按钮间顺畅切换焦点。

### UIKIT-031 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-iced]：[ADR-066 历史/非活动] `zhuge-ui-kit-iced` 无闪烁动态模态框与轻量 Toast 通知浮层
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：标准化 Iced 弹窗与浮动回执的挂载方式，避免污染主视图布局树。
- **范围与实现**：提供 `ModalLayer` 与 `ToastOverlay` 包装器，利用 Element 叠加绘制。
- **验收依据**：模态框弹出不改变底层内容滚动位置，Toast 自动淡出。

### UIKIT-032 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-gpui]：[ADR-066 历史/非活动] `zhuge-ui-kit-gpui` 独立适配包脚手架创建与 GPUI 0.1 依赖接入
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：在 `zhuge-ui-kit` 单仓库中建立官方 GPUI 适配器 crate，与 Iced/Bevy 平级。
- **范围与实现**：新建 `crates/zhuge-ui-kit-gpui`，配置 workspace 继承与 GPUI 基础绑定。
- **验收依据**：`cargo check -p zhuge-ui-kit-gpui` 通过，包含基础渲染环境。

### UIKIT-033 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-gpui]：[ADR-066 历史/非活动] `zhuge-ui-kit-gpui` 虚拟表格与固定表头 View 实现
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：将当前 GPUI 进程表格的通用能力（带律滚动、表头吸顶）沉淀为通用组件。
- **范围与实现**：在 `zhuge-ui-kit-gpui` 实现 `VirtualTableView`，统一消费 core 层的排版预算。
- **验收依据**：下游 `taskmanager-gpui` 成功替换为该通用组件，单测全绿。

### UIKIT-034 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-gpui]：[ADR-066 历史/非活动] `zhuge-ui-kit-gpui` 响应式折叠侧边栏与弹性分栏 View
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：提供可拖拽调节宽度、支持一键收起的桌面级分栏容器。
- **范围与实现**：封装 `SplitRailView`，包含折叠动画与最小可见保护。
- **验收依据**：侧栏折叠与展开平滑，状态持久化到配置，单元测试覆盖。

### UIKIT-035 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-gpui]：[ADR-066 历史/非活动] `zhuge-ui-kit-gpui` 贝塞尔平滑趋势折线图与面积图 Canvas Painter
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：标准化 GPUI 高保真图表渲染管线。
- **范围与实现**：提供 `SmoothTrendPainter`，支持 Catmull-Rom 样条插值与半透明渐变填充。
- **验收依据**：与 `four_frontend_parity_ledger_test` 的图表忠实度断言一致。

### UIKIT-036 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-gpui]：[ADR-066 历史/非活动] `zhuge-ui-kit-gpui` 统一 Tooltip 与上下文弹出菜单控制器
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：解决 GPUI 鼠标悬浮延迟触发、位置避让与点击外部关闭的标准流。
- **范围与实现**：封装 `PopoverController`，统一处理全局点击事件捕获。
- **验收依据**：弹出菜单在按 Esc 或点击非菜单区域时确定关闭。

### UIKIT-037 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-ratatui]：`zhuge-ui-kit-ratatui` 独立适配包创建与终端字符网格组件封装
- **核心定位**：为当前 TUI 提取通用的 Ratatui 增强组件库，与 NSH 共享算法和 Token。
- **范围与实现**：新建 `crates/zhuge-ui-kit-ratatui`，封装通用的 Table、List、Tabs 装饰器。
- **验收依据**：`cargo check -p zhuge-ui-kit-ratatui` 通过，包含无头测试。

### UIKIT-038 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-ratatui]：`zhuge-ui-kit-ratatui` ANSI 256/TrueColor 语义调色板自适应映射器
- **核心定位**：将 `zhuge-ui-tokens` 的 RGBA 颜色精确降级映射到终端 16 色、256 色或 TrueColor。
- **范围与实现**：实现最近邻色彩距离匹配算法与高对比度终端模式适配。
- **验收依据**：在不支持真彩色的旧终端下依然保证文本可读性与 WCAG 对比度。

### UIKIT-039 `OPEN` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit-ratatui]：`zhuge-ui-kit-ratatui` 字符级微型火花线（Sparkline）与进度条组件
- **核心定位**：在终端单元格内提供 1/8 高度级别（ ▂▃▄▅▆▇█）的高密度趋势刻画。
- **范围与实现**：接入 `zhuge-ui-core` 的区间归一化，生成精确的 Unicode 柱状图字符串。
- **验收依据**：断点不虚假填充，空值显示空格，与 TUI 现有断言 100% 吻合。

### UIKIT-040 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: zhuge-ui-kit]：[ADR-066 历史/非活动] 跨工具包无障碍统一协议（AccessKit Node Adapter Protocol）
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：定义从通用 UI 状态到 AccessKit Node 的标准化转换接口。
- **范围与实现**：在 `zhuge-ui-core` 声明 `A11ySemanticProvider` trait，供四端统一实现。
- **验收依据**：四端生成的无障碍树结构在 AccessKit Consumer Oracle 验证下拓扑同构。

---

## 阶段三：NSH/TUI 页面级视觉与交互验证（041 - 060）
目标：保留 Iced/Bevy/独立 GPUI 的历史审计项为非活动记录，并为 NSH/TUI
维护同屏信息密度、图表精度、可达性与主题切换的证据。

### UIKIT-041 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: iced]：[ADR-066 历史/非活动] ICED-024 进程列表页同窗高 GPUI 对照视觉成熟度复核与排版修平
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：解决 Iced 进程列表一屏信息密度落后于 GPUI 参考面的问题。
- **范围与实现**：比对 GPUI 参考截图，收敛 Iced 单元格内边距、字体垂直居中与状态徽标尺寸。
- **验收依据**：同屏可视行数与 GPUI 达到 100% 对等，通过 `validate_capture_evidence.py`。

### UIKIT-042 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: iced]：[ADR-066 历史/非活动] Iced 性能监控页 Per-Core 栅格一屏可见性与热力图色彩阶梯对齐
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：在 128 核大工作站下，Iced 核心网格必须一屏完整呈现且色彩过渡平滑。
- **范围与实现**：重构 `core_grid.rs`，支持自适应动态多列排布与 Oklab 色彩阶梯。
- **验收依据**：GPUI-vs-Iced 并排 Contact Sheet 视觉复核通过，无折叠线溢出。

### UIKIT-043 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: iced]：[ADR-066 历史/非活动] Iced 存储健康与 SMART 诊断面板排版对齐与特权引导态优化
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：对齐磁盘健康指标、坏道数、温度警示与特权提权引导的布局美观度。
- **范围与实现**：优化 `system_table.rs` 中的存储分区图与 SMART 报告展现。
- **验收依据**：在缺失特权或缺少 smartctl 时，提示引导条与 GPUI 视觉层次一致。

### UIKIT-044 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: iced]：[ADR-066 历史/非活动] Iced 服务管理与实时日志滚动流性能与换行对齐
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：提升 Iced 服务日志面板在大文本量下的渲染性能与控制台等宽排版。
- **范围与实现**：接入虚拟日志滚动器，支持关键词高亮与自动吸底。
- **验收依据**：万行日志每秒追加 100 行无卡顿，选中文本复制准确。

### UIKIT-045 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: iced]：[ADR-066 历史/非活动] Iced 系统引导分析关键链时间轴（systemd-analyze）渲染对齐
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：将开机耗时瀑布流（Firmware -> Loader -> Kernel -> Userspace）精准呈现。
- **范围与实现**：利用 Canvas 绘制甘特图时间轴与耗时最长关键路径高亮条。
- **验收依据**：与 GPUI 开机启动分析页达到视觉与数据对齐。

### UIKIT-046 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: iced]：[ADR-066 历史/非活动] Iced 容器与沙箱隔离指标卡片折叠与配额可视化
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：完善 Iced 下 Docker/Podman 容器的 CPU/内存 Hard/Soft 限额柱状图。
- **范围与实现**：实现双重配额指示条，直观反映当前占用与配额安全裕度。
- **验收依据**：容器配额数据变动时指示条动效平滑，超额时显式告警色。

### UIKIT-047 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: bevy]：[ADR-066 历史/非活动] Bevy UI GLASS-06-A 离屏相机同帧下层合成与纹理重绑完成
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：打破当前 Bevy UI 离屏相机的脚手架状态，实现真正生产级的下层内容采样。
- **范围与实现**：配置 `UiTargetCamera` 分离交互 Shell 与背景场景，确保同帧合成无单帧延迟。
- **验收依据**：背景高频动态波形图在毛玻璃后方清晰模糊流动，无反馈循环黑块。

### UIKIT-048 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: bevy]：[ADR-066 历史/非活动] Bevy UI GLASS-06-C 性能监控卡片真实光学玻璃磨砂/折射上屏实证
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：让 Bevy 性能卡片具备工业级的光学厚度、折射与微高光边缘。
- **范围与实现**：将 WESL 光学着色器挂载至 Performance 主卡片，调节色散与反射参数。
- **验收依据**：Wayland 下截取高分辨率实机画面，像素审查确认包含折射与柔和模糊。

### UIKIT-049 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: bevy]：[ADR-066 历史/非活动] Bevy UI GLASS-06-D 菜单、Tooltip 与模态框二级嵌套光学折射落地
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：支持浮层在已经带磨砂效果的卡片上方二次叠加模糊。
- **范围与实现**：构建多级采样纹理链或深度分层混合，杜绝嵌套区域伪影。
- **验收依据**：打开模态框内的下拉菜单，两层玻璃折射与边框高光互不干扰。

### UIKIT-050 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: bevy]：[ADR-066 历史/非活动] Bevy UI 进程树折叠箭头交互热区与行高对齐
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：改善 Bevy 进程树在鼠标点击展开时的命中精度与对齐。
- **范围与实现**：优化 Chevron 点击热区为最小 24x24 虚拟盒子，行高锁定为 2rem。
- **验收依据**：快速双击与键盘左右箭头展开收起反应敏捷，无任何跳动。

### UIKIT-051 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: bevy]：[ADR-066 历史/非活动] Bevy UI 空间焦点寻路在键盘操作下的焦点环视觉微调
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：让 Bevy 在纯键盘导航下拥有醒目且优雅的外发光焦点环。
- **范围与实现**：利用带平滑过渡的 Outline 组件实现焦点移动时的缓动跟随。
- **验收依据**：焦点在控件间移动时有丝滑的位移动效，无边缘撕裂。

### UIKIT-052 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: bevy]：[ADR-066 历史/非活动] Bevy UI 系统拓扑图（Topology Graph）节点连线与弹性布局美化
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：将 NUMA 节点、CPU Socket、PCIe 总线与存储设备的拓扑图做成一流表现。
- **范围与实现**：基于力导向或分层布局算法计算节点位置，使用抗锯齿贝塞尔曲线绘制拓扑总线。
- **验收依据**：拓扑关系清晰可读，支持鼠标悬停高亮关联链路。

### UIKIT-053 `OPEN` [line: tui] [version: 0.8.0] [kind: feature] [target: tui]：TUI 性能监控核心网格在小窗（80x24）与大窗（160x48）自适应重排
- **核心定位**：让终端版在标准 VT100 小窗与超宽终端下均具备最佳信息排布。
- **范围与实现**：在 `ui/perf_core_grid.rs` 引入多级响应式断点策略，大窗多列并列，小窗紧凑单列。
- **验收依据**：动态调整终端窗口大小时，界面无字符重叠错位，全部核心数据可读。

### UIKIT-054 `OPEN` [line: tui] [version: 0.8.0] [kind: feature] [target: tui]：TUI 容器配额状态条高密度文本符号渲染（Unicode Block/Bar 优化）
- **核心定位**：在字符网格内榨取极致的视觉表达力。
- **范围与实现**：采用 Unicode 1/8 字符组合构建带百分比标注的复合进度条。
- **验收依据**：直观展示容器内存硬限、软限与当前使用量三合一刻度。

### UIKIT-055 `OPEN` [line: tui] [version: 0.8.0] [kind: feature] [target: tui]：TUI 模态框边框投影与背景遮罩半透明置灰（Dither Masking）
- **核心定位**：给终端模态框提供深度感与层次感。
- **范围与实现**：利用半调字符（░▒▓）或调色板变暗滤镜处理模态背景区域。
- **验收依据**：弹窗弹出时底层背景明显暗化沉底，突出焦点模态框。

### UIKIT-056 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: gpui]：[ADR-066 历史/非活动] GPUI 浮层与 Toast 回执层级解耦与非侵入式自动退场动画
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：确保 GPUI Toast 不挤压主页面内容且在多任务执行时优雅排队。
- **范围与实现**：重构 Toast 挂载容器为全屏悬浮绝对定位层，支持垂直堆叠与定时滑出。
- **验收依据**：长操作执行后 Toast 平滑滑入并在 3 秒后淡出，不引发主列表重新排版。

### UIKIT-057 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: feature] [target: gpui]：[ADR-066 历史/非活动] GPUI 分离式独立图表窗口（Detached Chart Window）多屏放置联动
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：允许用户将 CPU/GPU/网络图表单独拆分为独立置顶小窗口。
- **范围与实现**：利用 GPUI 多窗口能力创建无边框轻量级监控窗，与主进程保持数据同步。
- **验收依据**：多显示器下副屏置顶小窗实时刷新，主窗口关闭时安全联动退出。

### UIKIT-058 `OPEN` [line: mainline] [version: 0.8.0] [kind: test] [target: infra]：NSH/TUI 真实 Wayland/终端截图 Contact Sheet 并排对比自动化渲染工具
- **核心定位**：将 NSH/TUI 58 个场景的实际截图拼接为直观的对比台账大图。
- **范围与实现**：编写自动合成脚本，标注 NSH 宿主、终端渲染引擎、版本号与差异高亮框。
- **验收依据**：一键生成全场景对齐接触表，直接作为视觉验收与交付证据。

### UIKIT-059 `OPEN` [line: mainline] [version: 0.8.0] [kind: test] [target: core]：NSH/TUI 全键盘无障碍导航（Tab/Shift-Tab/Arrow/Esc）同态测试闭环
- **核心定位**：通过自动化用例断言 NSH/TUI 在相同按键序列下的焦点轨迹一致。
- **范围与实现**：在 NSH/TUI 行为测试中增加同态事件序列回放。
- **验收依据**：NSH/TUI 从启动到选中指定进程并触发结束任务的按键步数与选中态一致。

### UIKIT-060 `OPEN` [line: mainline] [version: 0.8.0] [kind: test] [target: infra]：深色/浅色/高对比度（Dark/Light/High-Contrast）NSH/TUI 一秒切换无闪烁验证
- **核心定位**：验证 NSH/TUI 主题热重载与色彩切换平滑度。
- **范围与实现**：在运行状态下注入 `ThemeChanged` 事件，检查全部组件是否同帧换肤。
- **验收依据**：换肤无残留旧主题纹理，无布局重算抖动，WCAG 对比度立即重新生效。

---

## 阶段四：跨平台底层遥测深度补齐与特权隔离强化（061 - 080）
目标：消除系统数据盲区，实现 Linux、Windows、macOS 平台事实的真实对齐，并由 NSH/TUI
消费同一 typed projection。

### UIKIT-061 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform-linux]：Linux cgroups v2 内存 Thrashing（PSI 压力停顿指标）实时解析
- **核心定位**：捕获系统与容器因内存不足导致的页面颠簸与 CPU 停顿时间。
- **范围与实现**：解析 `/proc/pressure/{cpu,memory,io}` 与各 cgroup 节点的 psi 文件，暴露 `some` 与 `full` 10s/60s 均值。
- **验收依据**：在内存高压测试下，界面准确弹出系统颠簸告警，数据与内核输出一致。

### UIKIT-062 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform-linux]：Linux eBPF 零开销短期活跃短命进程捕获与生命周期追踪
- **核心定位**：捕获常规轮询（1秒一次）会遗漏的短命进程（如 make 编译过程产生的大量编译器子进程）。
- **范围与实现**：设计可选的轻量 eBPF 探测模块（内核 sched_process_fork/sched_process_exit），无侵入式采集。
- **验收依据**：短于 100ms 的进程被完整记录进进程历史回溯，不影响系统吞吐。

### UIKIT-063 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform-linux]：Linux Network Socket TCP RTT 往返时延与重传率深采
- **核心定位**：提供进程级网络连接质量透视。
- **范围与实现**：通过 `inet_diag` Netlink 协议批量提取各 TCP 连接的 `tcpi_rtt` 与丢包重传计数。
- **验收依据**：网络明细面板展示真实物理网络质量，异常高延迟连接红色标记。

### UIKIT-064 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform-linux]：Linux NVMe SMART 厂商专属健康属性与寿命百分比解码
- **核心定位**：完整支持现代 PCIe 4.0/5.0 NVMe 固态硬盘的寿命预警。
- **范围与实现**：直读 NVMe Admin Command Log Page 0x02，解析 Percentage Used、Available Spare 与温度传感器序列。
- **验收依据**：与 `nvme-cli` 输出逐字节对齐，健康度百分比真实显示。

### UIKIT-065 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform-linux]：Linux DRM/KMS 现代 GPU 引擎显存专用配额与频率探测
- **核心定位**：覆盖 Intel Xe / AMD Radeon / NVIDIA 的图形与计算引擎独立负载。
- **范围与实现**：通过 `/sys/class/drm` 与供应商专用 sysfs/ioctl 接口获取 3D、Compute、Video、Copy 各引擎占比。
- **验收依据**：运行 3D 应用时 3D 引擎升高，运行视频解码时 Video 引擎升高。

### UIKIT-066 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform-windows]：Windows DirectML / MCDM 神经处理单元（NPU）安全探针
- **核心定位**：补齐 Windows 平台对于 Intel NPU、Qualcomm Snapdragon X Elite NPU 的监控能力。
- **范围与实现**：调用 Windows MCDM（Microsoft Compute Driver Model）性能计数器，采集 NPU 利用率与显存开销。
- **验收依据**：在带 NPU 的 Windows 设备上成功显示 NPU 设备项与负载波形图。

### UIKIT-067 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform-windows]：Windows WLAN 物理层信号强度、RSSI 与信道干扰遥测
- **核心定位**：对齐 Linux 下的 Wi-Fi 深度遥测。
- **范围与实现**：封装 `WlanQueryInterface`，提取当前 BSSID、信道、802.11 协议标准（Wi-Fi 6/7）与信号质量。
- **验收依据**：网络页准确展示无线网络名称与信号格数。

### UIKIT-068 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform-windows]：Windows ETW（Event Tracing for Windows）轻量级磁盘 IOPS 追踪
- **核心定位**：获取毫秒级准确的进程级磁盘读写吞吐与 IOPS 计数。
- **范围与实现**：创建低开销 ETW 实时消费会话，按 PID 聚合文件读写字节流。
- **验收依据**：进程列表磁盘活动列与 Windows 资源监视器读数一致。

### UIKIT-069 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform-windows]：Windows 进程 PSS/Private Working Set 真实内存采样
- **核心定位**：杜绝使用粗糙的 Commit Charge 误导用户，展示精确物理工作集。
- **范围与实现**：利用 `QueryWorkingSetEx` 批量采样进程虚拟地址页属性。
- **验收依据**：正确分离共享内存与专用物理内存，数据与 Sysinternals Process Explorer 一致。

### UIKIT-070 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform-windows]：Windows 服务控制管理器（SCM）非阻塞异步状态同步
- **核心定位**：解决 Windows 服务列表刷新时的偶发 UI 阻塞。
- **范围与实现**：采用后台工作线程池配合 `EnumServicesStatusEx` 异步通知。
- **验收依据**：服务页上下翻滚顺滑，启动/停止服务反馈迅速。

### UIKIT-071 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform-macos]：macOS IOKit 硬件传感器（M系列芯片各核心温度与功耗）提取
- **核心定位**：在 Apple Silicon 芯片上实现精确到 P-Core / E-Core / GPU / ANE 的功耗监控。
- **范围与实现**：通过 IOHIDEventSystem 或 SMC 桥接读取芯片热区传感器与电池循环寿命。
- **验收依据**：在 M1/M2/M3/M4 Mac 上准确呈现各核心温度与总封装功率。

### UIKIT-072 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform-macos]：macOS Unified Memory 架构显存/内存统一配额与压缩内存解析
- **核心定位**：展现 macOS 统一内存架构独有的 Wired, Compressed, App Memory 分布。
- **范围与实现**：调用 `host_statistics64` 获取 vm_statistics64 事实。
- **验收依据**：内存饼图与活动监视器（Activity Monitor）百分比严格匹配。

### UIKIT-073 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: platform-macos]：macOS launchd 守护进程状态与开机项关联审计
- **核心定位**：解析 `/Library/LaunchDaemons` 与 `~/Library/LaunchAgents` 开机自启项。
- **范围与实现**：读取 plist 元数据与 launchctl 活跃状态，提供开机自启禁用/启用建议。
- **验收依据**：启动项页面成功罗列用户与系统启动代理，支持状态观测。

### UIKIT-074 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：跨平台特权 Helper IPC 通道通信完整性校验与防重放攻击
- **核心定位**：防范本地提权漏洞与恶意程序劫持特权通道。
- **范围与实现**：在守护进程与 UI 前端之间引入基于本地 Unix Domain Socket / Named Pipe 的临时凭据与请求序列号校验。
- **验收依据**：未授权连接直接被内核级拒绝，单测验证重放请求被丢弃。

### UIKIT-075 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：特权操作审计日志（Audit Log）防篡改本地环形持久化
- **核心定位**：记录所有提权杀死进程、调整优先级与停用服务的安全操作痕迹。
- **范围与实现**：写入带 HMAC 签名的本地轮转日志，保存在系统安全目录。
- **验收依据**：在安全审计页可随时查阅并导出不可篡改的操作记录。

### UIKIT-076 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：无特权模式下所有传感器与指标的“诚实缺失”（Honest Absence）验证
- **核心定位**：无特权运行严禁伪造零值或假装成功。
- **范围与实现**：在所有平台抽象层引入严格的 `Result<Telemetry, UnavailableReason>`。
- **验收依据**：受权限限制的字段在 UI 上统一呈现破折号（—）或锁定图标，绝不展示 0%。

### UIKIT-077 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：平台层 I/O 阻塞彻底隔离（UI 线程零 I/O 硬件看门狗）
- **核心定位**：杜绝挂死的文件系统（如挂起卡死的 NFS 挂载点）导致 UI 界面假死。
- **范围与实现**：在 UI 线程植入看门狗计时器，如果一帧阻塞超过 16ms 立即断言崩溃并打印堆栈。
- **验收依据**：制造人为的 `/proc` 阻塞读取，UI 依然以 60fps 响应并标记该数据源超时。

### UIKIT-078 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：硬件热插拔（USB/Thunderbolt/GPU/NIC）事件动态重连管线
- **核心定位**：无需重启程序即可感知外接显卡、网卡或移动硬盘的插入与拔出。
- **范围与实现**：监听 Linux udev、Windows WM_DEVICECHANGE、macOS IOKit 通知。
- **验收依据**：插拔移动硬盘时，存储页与性能页在 500ms 内自动重排且无内存泄漏。

### UIKIT-079 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：冷休眠与从挂起状态恢复（Resume from Suspend）时钟对齐
- **核心定位**：解决笔记本电脑合盖唤醒后历史趋势图时间戳错乱、CPU 出现虚假波峰的问题。
- **范围与实现**：引入单调递增时钟 `Instant` 与系统墙上时钟 `SystemTime` 的动态漂移补偿。
- **验收依据**：休眠唤醒后历史趋势图诚实绘制时间断层，不产生计算越界。

### UIKIT-080 `OPEN` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：多用户桌面环境会话（Wayland/X11/RDP/SSH）归属精准识别
- **核心定位**：准确分离属于当前图形登录用户的进程与后台系统服务进程。
- **范围与实现**：通过 `logind` / `WTSGetActiveConsoleSessionId` 锁定会话 ID，支持快速过滤“我的进程”。
- **验收依据**：多用户登录服务器下，用户可以一键折叠其他用户的进程。

---

## 阶段五：NSH/TUI 企业级工程化、自动化测试与 Crates.io 发布标准（081 - 100）
目标：构建不可破的质量工程大堤，达成 NSH/TUI 生产发布与共享库平滑升级标准。

### UIKIT-081 `OPEN` [line: mainline] [version: 0.8.0] [kind: infra] [target: infra]：`cargo semver-checks` 全仓发布分支与 crates.io 历史基线自动化对分比对
- **核心定位**：杜绝任何不小心的破坏性 API 改动潜入 minor/patch 发布版本。
- **范围与实现**：配置 `cargo semver-checks` 针对上一个 crates.io 正式 tag 进行全方位比对。
- **验收依据**：任何破坏公共 API 的提交在本地 CI 阶段被严格拦截。

### UIKIT-082 `OPEN` [line: mainline] [version: 0.8.0] [kind: infra] [target: infra]：全仓向 `taskforest-*` 命名空间原子硬切断并彻底清除遗留别名
- **核心定位**：落实 CORE-44，彻底完成所有 crate 的正式重命名与发布命名空间锁定。
- **范围与实现**：一枪切断，同时删除所有旧别名、兼容 facade 与旧模块路径，无等待期。
- **验收依据**：全仓无任何废弃别名，一次编译通过并通过依赖防火墙审计。

### UIKIT-083 `ACCEPTED DIFFERENCE` [line: zhuge-ui-kit] [version: 0.8.0] [kind: infra] [target: infra]：[ADR-066 历史/非活动] `libs/zhuge-ui-kit` 四包独立发布清单（Manifest）与语义版本发布脚本
- **状态**：ADR-066 历史/非活动；正文仅作历史追溯，不进入当前 NSH/TUI 交付或发布矩阵。
- **核心定位**：建立规范的 UI Kit 发布流水线。
- **范围与实现**：编写自动发版与依赖升级脚本，支持 dry-run、打包体积审计与 Git Tag 生成。
- **验收依据**：一键完成 crates.io 发布并在 GitHub Release 生成标准格式更新日志。

### UIKIT-084 `OPEN` [line: mainline] [version: 0.8.0] [kind: infra] [target: infra]：下游产品（TaskForest, MusicFrog, ZhuGeTower）无缝升级与版本迁移指引
- **核心定位**：保障组织内多个依赖产品在 UI Kit 升级时不产生版本踩踏。
- **范围与实现**：在 UI Kit 仓库提供详细的 `MIGRATION.md`，提供弃用代码迁移自动化正则或工具。
- **验收依据**：下游三个独立产品在不改动业务逻辑的情况下顺利提升依赖版本并全绿。

### UIKIT-085 `OPEN` [line: mainline] [version: 0.8.0] [kind: infra] [target: infra]：72 小时内存泄漏与文件句柄浸泡测试（Long-term Soak Test）自动化监控
- **核心定位**：证明生产环境 24x7 长期运行下的内存平稳性与零句柄泄漏。
- **范围与实现**：搭建专用持续浸泡测试工作站，利用 Valgrind / Heaptrack 记录 72 小时内存走势曲线。
- **验收依据**：连续运行 3 天，RSS 内存波动 < 5MB，文件描述符数量严格恒定。

### UIKIT-086 `OPEN` [line: mainline] [version: 0.8.0] [kind: infra] [target: infra]：极端压力测试：10,000 个高频进程树高频进退高压力压测
- **核心定位**：验证应用在极端 fork 炸弹或海量微服务场景下的抗压能力。
- **范围与实现**：编写合成压测引擎，模拟 10,000 个进程并发创建、退出、更名与高频状态变动。
- **验收依据**：NSH/TUI 界面不卡死、不崩溃，降采样与折叠算法正常平稳降级运行。

### UIKIT-087 `OPEN` [line: mainline] [version: 0.8.0] [kind: infra] [target: infra]：无头离屏 GPU 测试在多后端（Vulkan, Metal, DX12, Mesa llvmpipe）全覆盖
- **核心定位**：确保图形测试不依赖物理显示器，能在云端 CI 中稳定执行。
- **范围与实现**：接入 Mesa llvmpipe 纯软件光栅渲染，运行所有 Shader、磨砂玻璃与图表渲染用例。
- **验收依据**：GitHub Actions Linux CI 节点在无物理显卡状态下 100% 跑通所有视觉测试。

### UIKIT-088 `OPEN` [line: mainline] [version: 0.8.0] [kind: infra] [target: infra]：模糊测试（Fuzz Testing）：cgroup 文本、SMBIOS 字节与网络帧解码器
- **核心定位**：防止畸形或恶意的系统底层文件导致解码器恐慌（Panic）。
- **范围与实现**：基于 `cargo fuzz` 建立三个针对 `/proc`、cgroup v2、SMBIOS DMI 表的 Fuzzing 靶场。
- **验收依据**：经历 1 亿次畸形变异输入测试，解码器 100% 返回不可用错误，零 Panic。

### UIKIT-089 `OPEN` [line: mainline] [version: 0.8.0] [kind: infra] [target: infra]：文档硬门机制增强：全仓 Markdown 坏链、行数上限与陈旧名词自动扫描
- **核心定位**：维持文档系统与代码同等高度的工程质量。
- **范围与实现**：完善 `scripts/check_docs.py`，严格限制单篇文档行数、相对链接有效性与术语一致性。
- **验收依据**：任何死链接或废弃架构名词提交即被 CI 门禁直接咬住。

### UIKIT-090 `OPEN` [line: mainline] [version: 0.8.0] [kind: infra] [target: infra]：多语言本地化（i18n）缺失键与格式化占位符静态编译期检查
- **核心定位**：杜绝因漏翻或占位符不匹配导致的界面字符串崩溃或缺失。
- **范围与实现**：编写 `i18n-lint`，静态校验所有源码中的 `t!("...")` 键是否在所有语言 JSON 中 100% 存在且参数匹配。
- **验收依据**：任何一门语言少一个键或占位符少一个 `{count}`，编译直接报错。

### UIKIT-091 `OPEN` [line: mainline] [version: 0.8.0] [kind: infra] [target: infra]：发布包体积削减：剥离非必要依赖与图标静态矢量压缩
- **核心定位**：交付极其紧凑的企业级原生二进制文件。
- **范围与实现**：配置 LTO（Link Time Optimization）、codegen-units = 1、panic = abort 与 strip 选项；SVG 资源进行 scour 压缩。
- **验收依据**：发布构建的独立二进制体积精简 40% 以上，冷启动速度提升至 50ms 以内。

### UIKIT-092 `OPEN` [line: mainline] [version: 0.8.0] [kind: infra] [target: infra]：CI 多架构交叉编译与运行验证（x86_64, aarch64 Linux/Windows/macOS）
- **核心定位**：落实三平台双架构（共 6 个目标靶机）的完全对齐发布标准。
- **范围与实现**：建立矩阵式 CI 流水线，编译产出 Linux x86_64/aarch64, Windows x86_64/ARM64, macOS Universal 二进制。
- **验收依据**：所有目标产物均能顺利通过无头烟雾测试。

### UIKIT-093 `OPEN` [line: mainline] [version: 0.8.0] [kind: release] [target: infra]：Linux Flatpak / AppImage 自动化沙箱打包与桌面集成验证
- **核心定位**：提供主流 Linux 发行版（Ubuntu, Fedora, Arch, openSUSE）开箱即用的分发包。
- **范围与实现**：编写标准 Flatpak Manifest 与 AppImage 打包配方，配置必要的特权穿越与 Wayland 接口。
- **验收依据**：打包产物在纯净 Fedora Silverblue 与 Ubuntu 系统上一键双击启动并获得完整遥测。

### UIKIT-094 `OPEN` [line: mainline] [version: 0.8.0] [kind: release] [target: infra]：Windows MSIX / portable zip 签名打包与 SmartScreen 规则适配
- **核心定位**：提供标准 Windows 安装包与免安装便携版。
- **范围与实现**：配置 Windows 打包脚本，生成带有完整清单、应用图标与高 DPI 资产的安装程序。
- **验收依据**：在纯净 Windows 11 环境顺利安装、启动并在任务管理器中显示正确元数据。

### UIKIT-095 `OPEN` [line: mainline] [version: 0.8.0] [kind: release] [target: infra]：macOS .app 签名、公证（Notarization）与沙箱权利描述符
- **核心定位**：满足 Apple Gatekeeper 安全策略，实现零拦截安装。
- **范围与实现**：集成 `gon` 或 Xcode 命令行工具，执行签名、公证与装订流程。
- **验收依据**：下载后的 DMG/app 双击无任何未受信任提示，直接流畅运行。

### UIKIT-096 `OPEN` [line: mainline] [version: 0.8.0] [kind: infra] [target: infra]：跨前端基准性能对比测试套件（Startup Time, Frame Time, Memory RSS）
- **核心定位**：用客观数据持续量化 NSH（GPUI 宿主）, TUI 的资源开销。
- **范围与实现**：实现自动化的基准测试探针，记录从启动到首帧时间、稳态内存占用、滚动时平均帧耗时。
- **验收依据**：输出结构化的对比报表，任何一端性能回退超过 10% 即发出警报。

### UIKIT-097 `OPEN` [line: mainline] [version: 0.8.0] [kind: infra] [target: infra]：`scripts/quality/local-gates.sh` 跨平台支持（Windows bash 与 macOS zsh 无缝适配）
- **核心定位**：让本地开发门禁在所有开发者的操作系统上均可无障碍运行。
- **范围与实现**：消除脚本中对 Linux 特定工具（如 GNU sed、xargs 参数）的强依赖，提供 POSIX 兼容分支。
- **验收依据**：在 Windows Git Bash 与 macOS Terminal 上执行 `bash scripts/quality/local-gates.sh quick` 完全顺畅。

### UIKIT-098 `OPEN` [line: mainline] [version: 0.8.0] [kind: release] [target: infra]：自动化版本发布 Changelog 生成与 Git Tag 联动工具
- **核心定位**：基于 Conventional Commits 自动化提取版本变更记录。
- **范围与实现**：配置版本发布小工具，自动区分 Features, Fixes, Performance, Refactor 与 Breaking Changes。
- **验收依据**：生成清晰可读、符合规范的 CHANGELOG.md 条目。

### UIKIT-099 `OPEN` [line: mainline] [version: 0.8.0] [kind: infra] [target: infra]：供应链安全扫描（cargo audit, cargo deny, CVE 依赖漏洞日常阻断）
- **核心定位**：全天候守护项目供应链安全，防止引入含已知漏洞的第三方库。
- **范围与实现**：配置 daily 定时任务扫描 RustSec 顾问数据库与开源许可证合规性。
- **验收依据**：零已知 CVE，所有间接依赖许可证符合 Apache-2.0 / MIT 商业友善要求。

### UIKIT-100 `OPEN` [line: mainline] [version: 0.8.0] [kind: release] [target: infra]：企业级发布就绪审核（Enterprise Release Readiness Sign-off Checklist）
- **核心定位**：作为向 crates.io 及全球用户公开发布前的终极质检关卡。
- **范围与实现**：包含：① 58 个场景 Wayland/DirectX 截图矩阵 100% 验收；② 225 个蓝图特性 100% 测试通过；③ 零待决 Panic / Unsafe 违规；④ 浸泡测试 72 小时无泄漏；⑤ 跨端 Contact Sheet 视觉复核通过。
- **验收依据**：技术所有者与架构师签署发布回执，正式触发 crates.io 推送流水线。

