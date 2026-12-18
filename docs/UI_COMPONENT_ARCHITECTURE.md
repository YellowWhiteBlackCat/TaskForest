# 自有 UI 组件层总纲

TaskForest 当前只有两个产品面：NSH 桌面（GPUI 宿主）与 TUI 终端。GPUI 是 NSH
的宿主后端，不是独立产品；Iced、Bevy、GPUI 产品与 `taskmanager-ui` 组件层已随
ADR-066 删除。v0.6.1 的旧前端源码保存在私有 `TaskForest-v0.6.1-archive` 仓库。

## 边界

- NSH 组件树在 `crates/taskmanager-nsh/src/root.rs` 与 `root/`；TUI 组件树在
  `crates/taskmanager-nsh-tui/src/root.rs` 与 `root/`。两者都是产品 crate，不是共享组件库。
- `taskmanager-ui-contract` 拥有组件能力、命令绑定、CORE-04 功能矩阵与交互状态机；
  `taskmanager-theme` 拥有设计 token；`IconId` + `taskmanager-icons` +
  `taskmanager-assets` 拥有图标语义与资产；`taskmanager-application::i18n` 拥有文案。
- 前端只绑定这些 owner，不读 OS 源，不复制字典、palette、字体族、图标表或手写尺寸。
- 组件层不拥有业务事实；页面状态来自 `taskmanager-shell` 的投影，命令经 application
  的 typed intent 提交。

## 组件族

NSH 桌面：

- `root.rs` — 根组件、页面分派、tick 与共享 shell 会话；
- `root/bars.rs`、`root/bars/` — 对话框、菜单、告警、事件、保存视图与列条；
- `root/table.rs`、`root/rows.rs`、`root/sort_header.rs` — 进程表、行与列宽；
- `root/sidebar.rs`、`root/charts.rs` — Performance 设备栏与图表；
- `root/settings_bar.rs`、`root/hardware_cards.rs`、`root/page_text.rs`、
  `root/run_bars.rs` — 设置、Hardware 卡片、System 文本与 Run/affinity 条。

TUI 终端：

- `ui.rs`、`ui/pages/` — 页面分派与各页渲染；
- `ui/process_table.rs`、`ui/process_data.rs`、`ui/process_details/` — 进程表与详情；
- `ui/performance.rs`、`ui/perf_*.rs` — Performance 设备页与图表；
- `ui/confirmations.rs`、`ui/header.rs`、`ui/footer.rs`、`ui/frame_plan.rs` — 框架、
  确认流与有界帧计划。

## 参考语义

`taskmanager-ui-contract` 是唯一矩阵：`capabilities.rs`、`keybindings.rs`、
`functional.rs`、`feature_coverage.rs`。NSH 是桌面参考面，TUI 是终端面；两者都必须
对每个契约项显式声明 `Reference`/`Shared`/`Local`/`Ported`/`Divergent`/`Unsupported`
之一，静默缺行是 drift。

NSH 的 CORE-04 功能声明随 `NSH-0701` 平权工作落地。在声明存在前，门禁检查 TUI 与
共享契约，不伪造 NSH 全绿表。

## 尺寸与密度

- `taskmanager-theme` 拥有 `UiSize`、`FontSize`、`RowDensity`、`ControlRole`、
  `LayoutBands` 与 duration token；页面不得手写第二套数字。
- NSH 通过 GPUI 宿主解析 `WindowRem`；TUI 使用 `TerminalCells`，命中目标按整格向上
  取整并记录舍入，不伪造亚格几何。
- 行高、控制高度、字体阶梯与窗口最小尺寸只能从 owner 读取；新增 token 先改 owner，
  再改消费者。

## 弹性布局

可见布局变更必须走 [`ELASTIC_LAYOUT_PLAYBOOK.md`](ELASTIC_LAYOUT_PLAYBOOK.md)：
推导 slot budget，按整组接纳低优先级内容，保护底边与右边，运行 headless bounds 与
真实 capture。NSH 的 frame budget 由宿主扣除真实 titlebar/alert/navigation 区域；
TUI 的 viewport 由终端行列决定，超出时整组丢弃而不是半裁。

## 动效与帧预算

- 角色、缓动与时长由 `taskmanager-ui-contract::presentation::motion` 与
  `taskmanager-theme` 共同拥有；页面只绑定。
- NSH 使用 `nsh-core` 的动画原语经 GPUI 宿主落地；TUI 只做整格重绘，终端没有亚格
  插值。
- 不得构造零时长动画来伪造动效；`NoMotion`/`Reduced` 必须走 owner 的策略折叠。

## 页面架构

- NSH 根持有六个共享页面与产品条；页面特化组件组合既有 primitive、surface、row、
  key/value 与 toolbar，不另起第二套几何或状态语义。
- TUI 页面同样组合 `ui/` 的共享 table、panel、kv、footer 与 confirmation 组件。
- 第二次出现的几何/状态语义必须下沉到对应 owner；不得用 alias、改名 re-export 或
  forwarding facade 绕过组件边界。

## 两产品对齐

NSH 是桌面参考面，TUI 是终端面。TUI 的每项差异必须在
`crates/taskmanager-nsh-tui/src/functional.rs` 或 `feature_coverage.rs`
登记 `Ported`/`Divergent`/`Unsupported` 及理由；NSH 的对应声明随 `NSH-0701` 落地。
禁止用“已对齐” prose 代替登记表。

## 视觉不变量

- 缺失值显示共享 dash `—`，绝不伪造 `0`；不可用、权限不足、暂不可用与不支持保持
  typed 区分。
- 焦点环只在键盘 modality 下出现；指针焦点不画环。
- 状态 severity、告警 marker、SMART 读数、百分比与数量单位只从 owner 折叠。
- 图标使用 `IconId` 语义；文本 glyph 不冒充图标。

## 交互状态机

焦点、overlay dismissal、confirmation、command launch、text edit、column drag 与
window capture 的 typed 状态机在 `taskmanager-ui-contract` 与 `taskmanager-shell`。
NSH/TUI 只绑定这些状态机，不复制 match 表或本地 vocabulary。

## 验收

- `bash scripts/quality/local-gates.sh quick`。
- 受影响 crate 的 `cargo nextest run --locked -p <crate> -j 4`。
- 可见布局变更完成 elastic-layout playbook 的 bounds 与真实 capture。
- TUI 真实 capture 走 `scripts/capture-tui.sh`；NSH 的真实 capture 随 NSH 平权验收
  进入发布证据，未采集时不得以 headless 结果冒充。
