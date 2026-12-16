# TaskForest 产品身份

## 用户可见名称

| 表面 | 名称 | 标识 |
|---|---|---|
| 共享品牌 | TaskForest / 任务森林 | Eye-friendly native system monitor |
| GPUI | TaskForestG | `io.github.YellowWhiteBlackCat.TaskForestG` |
| Iced | TaskForestI | `io.github.YellowWhiteBlackCat.TaskForestI` |
| Bevy | TaskForestB | `io.github.YellowWhiteBlackCat.TaskForestB` |
| NSH + GPUI | TaskForestN | `io.github.YellowWhiteBlackCat.TaskForestN` |
| NSH + TUI | TaskForest | `taskforest-nt`，不注册桌面应用 |
| TUI | TaskForest | 终端进程，无桌面 app id |

GPUI、Iced、TUI 与 Bevy 四大前端均已全部纳入官方发行包矩阵，享有平等的安装包分发地位
（提供 DEB、RPM、MSI 官方安装包）。NSH（`TaskForestN`）为 ADR-065 指定的 Tier-1 后继产品。
NSH 桌面版和终端版各自通过平权审计与发行验收后才进入官方安装包矩阵。各端独立二进制分别为
`taskforest-g`、`taskforest-i`、`taskforest-t`、`taskforest-b`、`taskforest-n`、`taskforest-nt`。

"已发行四端平权"仅指已发行四端发行物与前端语义同权，不含"跨平台功能对等"，也不表示三个平台具备
相同的系统级能力。平台能力一律以 typed 结果呈现——要么是可用值，要么是 typed 不可用
（五种 `CapabilityStatus` 变体与两轴规则见 [GLOSSARY](GLOSSARY.md)）；未注册的期望身份以
typed 缺席作答（`CapabilityId::EXPECTED_SURFACE`，机制见
[TELEMETRY_MANIFEST](TELEMETRY_MANIFEST.md) 与
[ADR-053](../adr/053-product-expected-capability-surface.md)）。平台按 typed 原因诚实降级
是产品承诺的一部分，typed 缺席不视为落空，也不得用空值、静态占位或未接线按钮伪装为
已实现功能。

## 程序与兼容名称

仓库和 crate 仍使用 `taskmanager` / `taskmanager-*` 内部名称，以保持配置、包和升级兼容。
Linux 发行包安装已发行各前端对应的可执行文件（`taskforest-g`、`taskforest-i`、`taskforest-t`、`taskforest-b`；`taskforest-n` 和 `taskforest-nt` 在验收前只以开发构建存在）；兼容 CLI 名称为 `taskmanager`。

公开安装与产品说明只使用上表中的 TaskForest 标识；兼容名称只保留在必要的内部实现边界。

## 发布产物命名

所有 GitHub Release 资产遵循唯一约定：

```
TaskForest-<UI>-<版本>-<平台>.<格式>
```

- `<UI>`：发行包前端的单字母后缀（GPUI 为 `G`；Iced 为 `I`；TUI 为 `T`；Bevy 为 `B`；NSH 为 `N`，验收后适用）；
  共享数据包为 `Common`，可选守护进程服务包为 `Daemon`；
- `<版本>`：完整 Cargo 版本；预发布后缀统一连写为 `rcN`（如 `0.1.0-rc5`，不带点），
  与 git tag（`v0.1.0-rc5`）逐字一致；
- `<平台>`：统一为 `x64` / `arm64`，与 DEB `Architecture`（`amd64`/`arm64`）和
  RPM arch（`x86_64`/`aarch64`）一一对应，包内元数据不改；
- `<格式>`：`deb` / `rpm` / `msi`（AppImage 若发布为 `AppImage`）。

示例：`TaskForest-G-0.1.0-rc5-x64.deb`。产物矩阵的权威表在
[RELEASE.md](RELEASE.md)。

## 特权 helper 与 polkit 命名空间

Linux 安装树中的特权面统一使用产品前缀，全部落在 `/usr/libexec/taskforest-*`：
`taskforest-setup-helper`、`taskforest-privilege-helper`、`taskforest-net-launcher`、
`taskforest-process-control-helper`、`taskforest-smart-self-test-helper`（udev 规则资产为
`/usr/share/taskforest/setup/99-taskforest.rules`）。cargo 构建产物名仍是内部的
`taskmanager-*`，安装时映射为发行名。

polkit action id 与桌面 app id 共用同一 reverse-DNS 命名空间：
`io.github.YellowWhiteBlackCat.TaskForest.<feature>`。特权 helper action 包括
`perf-helper`、`net-launcher`、`process-control`、`smbios-helper`、
`rapl-helper`、`msr-helper` 和 `smart-self-test`；每个 `.policy` 安装文件名
与 action id 同名，模板在 `polkit/`。`first-run-setup` 的安装文件是
`packaging/linux/io.github.YellowWhiteBlackCat.TaskForest.setup.policy`。

## 图标权威

- 应用矢量母版：`packaging/linux/io.github.YellowWhiteBlackCat.TaskForest.svg`；内嵌的 `crates/taskmanager-assets/assets/product/taskforest-logo.svg` 由再生脚本同步。
- 托盘 SVG：`packaging/tray/taskforest-tray.svg`
- 16px 光学母版：`crates/taskmanager-assets/assets/product/taskforest-logo-small.svg`，供标题栏及三平台最小尺寸使用。
- 品牌封面：`crates/taskmanager-assets/assets/product/taskforest-cover.png` 与 `taskforest-cover-dark.png`，使用相同标识，README 按明暗主题选择。
- freedesktop 图标 token：`io.github.YellowWhiteBlackCat.TaskForest`（现代 reverse-DNS 规范）与 `taskforest-taskboard`（兼容映射）
- 平台派生资产由 `bash packaging/regenerate-icons.sh` 统一生成。

PNG、ICNS、ICO 和内嵌 RGBA 都是派生产物，不允许手工维护平台分叉。Windows EXE、MSI
快捷方式和卸载列表必须使用同一 ICO；macOS bundle 必须包含对应 ICNS。
应用标识采用显示器、松树和两根监测柱；托盘使用同构的 22px 光学母版。每个 ICO 层直接
取对应尺寸的 SVG 栅格化结果，避免从大图反复缩放；封面是独立的品牌插画，不作为桌面图标源。

## 平台消费契约

- Wayland `app_id` 与 `.desktop` 文件名及 reverse-DNS 图标全量一致；
- 桌面包同时安装可执行文件、desktop entry、AppStream metadata 和 hicolor 阶梯图标；
- macOS 只把完整 `.app` bundle 视为安装形态；
- Windows MSI 使用固定 UpgradeCode，并为对应前端可执行文件建立开始菜单入口；
- 用户级开发安装与系统包由不同所有权回执管理，不能互相删除文件。

产品 URL 统一为 `https://github.com/YellowWhiteBlackCat/TaskForest`。
