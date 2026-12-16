# TaskForest · 任务森林

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="crates/taskmanager-assets/assets/product/taskforest-cover-dark.png">
  <img alt="TaskForest — 护眼原生系统监视器" src="crates/taskmanager-assets/assets/product/taskforest-cover.png" width="1200">
</picture>

> **护眼原生系统监视器**：查看进程、服务、设备与系统健康，并对平台差异保持诚实。

[![CI](https://github.com/YellowWhiteBlackCat/TaskForest/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/YellowWhiteBlackCat/TaskForest/actions/workflows/ci.yml)
[![Portability](https://github.com/YellowWhiteBlackCat/TaskForest/actions/workflows/portability.yml/badge.svg?branch=main)](https://github.com/YellowWhiteBlackCat/TaskForest/actions/workflows/portability.yml)
[![Latest release](https://img.shields.io/github/v/release/YellowWhiteBlackCat/TaskForest?display_name=tag)](https://github.com/YellowWhiteBlackCat/TaskForest/releases/latest)
[![License](https://img.shields.io/github/license/YellowWhiteBlackCat/TaskForest)](LICENSE)

TaskForest 是一个用 **Rust 2024** 构建的跨平台系统监视器，目标平台是 Linux、Windows 和
macOS。四个已发行前端与两个开发中的 NSH 宿主共享同一套领域事实、命令和状态投影。

> **当前状态**：实验阶段，尚无稳定版本。最新正式发布版本是 [`v0.6.1`](https://github.com/YellowWhiteBlackCat/TaskForest/releases/tag/v0.6.1)。
> 不要把它作为生产环境的唯一监控或管理工具。

## 先看这里

- [构建一个前端](#快速开始)
- [下载已发布产物](https://github.com/YellowWhiteBlackCat/TaskForest/releases)
- [查看文档中心](docs/README.md)
- [了解平台状态](#平台状态)
- [了解当前限制](#当前限制)

## 主要能力

- CPU、内存、磁盘、网络、GPU、电池、传感器和硬件信息；
- 应用与进程树、搜索、排序、列配置、批量操作和详情检查；
- 服务、启动项、登录会话与 cgroups 容器沙箱识别（Docker/Podman/Flatpak/Snap）；
- 亮色、暗色、EyeForest 护眼主题，键盘导航、英中双语和无障碍语义；
- `taskforest-daemon` 后台守护进程、JSON 快照、类型化失败状态与可选高级采集。

不同系统和硬件上的字段并不完全相同。缺少数据源或权限时，界面显示明确的不可用原因，
而不是留白或归零。

## 前端

已发行的四个前端有各自的入口和安装包：

| 前端 | 二进制 | 定位 |
|---|---|---|
| GPUI | `taskforest-g` | 当前主桌面表面，Wayland-only |
| Iced | `taskforest-i` | 响应式桌面，Wayland-only |
| Ratatui | `taskforest-t` | 终端前端，不依赖显示服务器 |
| Bevy | `taskforest-b` | 实验性 ECS 开发前端，Wayland-only |

下一版的桌面和终端都使用 NSH。`taskforest-n` 由 GPUI Fast 绘制，
`taskforest-nt` 由 NSH 的终端后端绘制，无需图形会话。两者实际挂载同一套 NSH
导航、搜索、确认、进程树与属性、图表卡与性能回看、系统页、设置、帮助、历史和 CPU
亲和性组件。Applications 默认使用分类树，可主动切回平铺；C 打开同一个列选择器。
两端共用服务详情／日志、事件中心和所选磁盘的只读 SMART 检查器。启动瀑布保留
真实偏移，不把未测时长画成零。GPUI 宿主绘制窗口和画布，终端宿主适配字符格和按键；
不适用的宿主能力如实显示。仍有组件和实机
场景待对齐。当前仅从源码构建，不替换已发布的 `taskforest-g` 和 `taskforest-t`。
原生窗口与终端实机检查统一见 [RECV-0703](todo/manual.md)。

## 平台状态

| 平台 | 当前状态 |
|---|---|
| Linux / Wayland | 主要开发平台，覆盖最完整 |
| Windows | 原生边界和核心功能可用，仍在扩大实机验证 |
| macOS | 架构和平台适配已建立，实机验证与打包尚未完成 |

“跨平台”不等于每个平台都提供相同的系统级能力。TaskForest 用类型化结果表达可用值、
缺失、权限不足、暂时失败和平台不支持，并保留这些差异。

## 快速开始

环境要求：Rust **1.100.0**（见根目录 `Cargo.toml` 的 `rust-version`）。

在仓库根目录按需构建：

```bash
cargo build --locked --release -p taskmanager-gpui    # target/release/taskforest-g
cargo build --locked --release -p taskmanager-iced    # target/release/taskforest-i
cargo build --locked --release -p taskmanager-tui     # target/release/taskforest-t
cargo build --locked --release -p taskmanager-bevy-ui # target/release/taskforest-b
```

试用 NSH 的演示数据，不采集本机进程：

```bash
cargo run --locked -p taskmanager-nsh -- --demo      # GPUI 桌面
cargo run --locked -p taskmanager-nsh-tui -- --demo  # 交互式终端
```

去掉 `--demo` 可查看本机数据。无图形会话或交互式终端时，两种宿主都支持
`--snapshot 100 30`，输出同一份演示投影的文本帧，并非桌面截图。

## 已发布产物

[GitHub Releases](https://github.com/YellowWhiteBlackCat/TaskForest/releases) 提供已发布的
Linux 与 Windows 产物，包括四个前端的安装包和共享数据包。正式 Release 由与根
`Cargo.toml` 版本一致的 `VX.Y.Z` 或 `VX.Y.Z-rcN` tag 触发。

macOS 的打包、签名和公证暂缓；Windows 安装包在配置 Authenticode 证书前为未签名包。

## 诚实数据原则

TaskForest 把“看起来正常”让位给“知道发生了什么”：

- 未知、真实的零、暂时失败、权限不足和平台不支持不会被混成一个空值；
- 主程序以普通用户身份运行，需要更高权限的能力单独申请、单独撤销；
- 各前端共享同一语义，无法提供的能力会明确显示为不可用；
- 真实设备收据、主机截图和内部验证材料不会被伪装成公开演示。

更完整的分层、权限和验证说明见 [架构文档](docs/ARCH.md)、
[权限模型](docs/PERMISSION_MODEL.md) 和 [质量门禁](docs/QUALITY_GATES.md)。

## 当前限制

- 尚未完成所有平台和硬件组合的真实数据验证；
- 部分 SMART、GPU、风扇、节流、网络归因和无障碍场景仍依赖目标设备验证；
- Windows 包尚未配置 Authenticode 证书；
- macOS 暂无正式安装包、签名和公证流程；
- 公开仓库不提交真实主机截图、系统快照、测试回执、内部评分、路线图或 TODO。

因此当前 README 不添加未经隐私检查的真实设备截图，也不添加无法由仓库或 CI 复核的性能数字。

## 文档

- [文档中心](docs/README.md)
- [当前架构](docs/ARCH.md) · [状态所有权](docs/STATE_OWNERSHIP.md)
- [权限与信任边界](docs/PERMISSION_MODEL.md) · [质量门禁](docs/QUALITY_GATES.md)
- [发布与打包](docs/RELEASE.md) · [产品身份](docs/PRODUCT_IDENTITY.md)
- [贡献指南](CONTRIBUTING.md) · [安全策略](SECURITY.md) · [更新日志](CHANGELOG.md)
- [开源致谢](docs/ACKNOWLEDGMENTS.md) · [各 crate 的职责](crates/README.md)

## License

TaskForest 使用 Apache-2.0 许可证，详见 [LICENSE](LICENSE)。
