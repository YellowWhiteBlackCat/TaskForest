# TaskForest 宿主与 surface 架构

本文定义 NSH 统一产品的宿主边界：同一 core/application/shell 与 NSH surface 组合出
桌面与终端两个宿主后端；业务投影、页面语义和主题合同不因窗口角色复制。GPUI 只作为
NSH 桌面宿主，不是独立产品（ADR-066）。

## 1. 所有权

```text
core → application → shell/projection
                         ↓
       NSH product (GPUI host) | TUI product (terminal host)
                         ↓
                 native platform adapter
```

- `core` 只拥有领域事实和纯规则。
- `application` 只拥有命令、reducer、port 和应用生命周期。
- `shell` 和 `ui-contract` 只拥有 renderer-neutral projection、交互和语义合同。
- `taskmanager-app-host` 组合 runtime、native client 和工具包无关的 surface role 请求。
- `taskmanager-nsh` 拥有 NSH 产品语义；`nsh-platform-gpui` / `gpui-fast` 拥有窗口、
  event loop、renderer state 和 Wayland host 适配。
- `taskmanager-nsh-tui` 拥有终端事件循环、`ratatui` / `crossterm` 渲染和 alternate-screen
  生命周期，不依赖显示服务器。
- `taskmanager-platform-linux` 保持 telemetry/control adapter 责任，不转为 UI surface owner。

## 2. Surface role 合同

`taskmanager-app-host` 发布 `WindowPresentation`：

- `Standalone`：普通桌面窗口路径；
- `LayerShell(LayerShellSpec)`：仅由 layer、anchor、size、margin、exclusive zone、
  keyboard interactivity、output hint、namespace 和 fallback policy 组成。

合同只包含拥有所有权的 Rust 值，不包含 `wl_surface`、`wl_output`、Wayland event queue、
raw-window-handle 或任何 toolkit 类型。`LayerShellSpec` 在交给 adapter 前必须通过 typed
validation；`exclusive_zone` 只接受 `-1` 或非负值，namespace 不能为空。

NSH 当前使用 standalone 桌面窗口。`LayerShell` 是已登记的 typed 合同，但当前没有
宿主后端声明它；未来 NSH adapter 只能在 probe、configure、ack 和 buffer commit 全部
成功后声称 layer-shell 已生效。TUI 没有窗口角色，surface role 对它不适用。

## 3. 宿主路径

| NSH 宿主后端 | 主宿主 | 可选 surface |
|---|---|---|
| NSH 桌面宿主 | `nsh-platform-gpui` 的 GPUI Fast Wayland/desktop window | `LayerShell` 合同已定义，当前未声明 |
| NSH 终端宿主 | `ratatui` + `crossterm` alternate-screen terminal | 不适用 |

两条路径共享 application client、shell track、projection、主题和页面语义；不共享
toolkit 的窗口对象、事件循环或 renderer surface 生命周期。

## 4. Layer-shell 边界

Layer-shell 是可选的 Wayland compositor capability。adapter 必须先 probe
`zwlr_layer_shell_v1`，再创建新的 layer surface；普通 `xdg_toplevel` surface 不能原地
切换 role。协议的 configure/ack、buffer 提交、`closed`、output disconnect、缩放和
输入状态都由 NSH host adapter 负责。

layer-shell 不承诺普通窗口的标题栏、移动、最大化和装饰操作。adapter 必须返回真实
capability 或 typed unavailable/fallback，不得把不支持的操作映射为静默成功。

## 5. Fallback 与平台

layer-shell 请求默认允许回退到 standalone；严格模式可以选择 typed unavailable。没有
Wayland、没有 layer-shell global、协议版本不满足或 compositor 关闭 surface 时，均不能
伪造 layer-shell 已生效。

NSH 在 Linux 上以 Wayland 为会话面；Windows 与 macOS 使用 `gpui-fast` 的原生窗口宿主。
TUI 在三大平台都走终端宿主，覆盖 SSH、无头控制台与容器。compositor 或终端不可用时
产品必须明确失败，不把 headless fixture 当成真实宿主证据。

## 6. 原生代码与依赖

公共合同和业务 crate 保持 safe Rust。原始 Wayland protocol、GPU raw handle 和 event-loop
生命周期只能位于受审的 native boundary 或 NSH host adapter 中。不得把 Wayland 依赖通过
transitive dependency 假定为公共合同，也不得把 raw object 传入 core、application、shell
或 `taskmanager-ui-contract`。

## 7. 验证合同

- NSH standalone：验证窗口创建、configure、resize、close 和退出；
- NSH layer-shell：在真正实现后验证 anchor、zero size、exclusive zone、keyboard mode、
  output 选择、output disconnect 和 compositor restart；未实现时只能报 `SKIP`；
- TUI：验证 alternate-screen 进入/退出、resize、键盘输入和最小 cell grid；
- NSH 桌面与终端宿主验证同一 projection 与命令语义，不因 host 分支产生第二份业务状态；
- 真实 compositor/终端证据只能来自对应环境，fixture 不能替代平台验证。

不可逆的分叉边界记录在 [ADR-037](../adr/037-parallel-frontend-hosts-and-layer-shell-contract.md)
与 [ADR-066](../adr/066-two-surface-product-nsh-tui.md)。
