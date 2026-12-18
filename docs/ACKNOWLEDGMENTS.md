# 开源致谢与第三方清单

本文是 TaskForest 所用第三方项目的公开署名清单，也是第三方事实与许可边界的唯一权威。
许可证全文不在本文复制：代码依赖随源码/锁文件分发，字体条款随包分发，详见各节链接。

## 设计基线

- **Mission Center**（GPL-3.0-or-later，
  [gitlab.com/mission-center-devs/mission-center](https://gitlab.com/mission-center-devs/mission-center)）：
  TaskForest 的部分信息层级和用户可见行为受其启发。TaskForest 是独立实现，未复制、
  移植或链接其任何 GPL 代码，因此不构成代码层面的衍生关系。

## 界面工具包

| 项目 | 许可证 | 在本项目中的角色 |
|---|---|---|
| [GPUI](https://github.com/zed-industries/zed) 0.3.0 官方发布（crates.io） | Apache-2.0 | NSH 桌面宿主底层（经 `nsh-platform-gpui` / `gpui-fast`）；TaskForest 保留自有页面、主题和语义 |
| [Ratatui](https://github.com/ratatui/ratatui) | MIT | 终端前端 |
| bevy_app / bevy_ecs | Apache-2.0 OR MIT | `taskmanager-platform-runtime` 内部 ECS 调度内核；不再有 Bevy 前端产品 |
| naga | MIT OR Apache-2.0 | GPUI/wgpu 上游传递的着色器翻译 |
| fontdb | MIT | 系统字体枚举 |
| raw-window-handle | MIT OR Apache-2.0 OR Zlib | 窗口句柄抽象 |

## 宿主与依赖边界

NSH 通过 `nsh-platform-gpui` / `gpui-fast` 消费 GPUI；GPUI 是 NSH 的宿主，不是独立
产品面。当前 workspace 不再消费 `iced`、`bevy` 门面或 `zhuge-ui-kit-iced/bevy`。
`taskmanager-platform-runtime` 仅复用 `bevy_app` / `bevy_ecs` 的调度内核。

依赖升级遵循“配套最新版”而非逐 crate 追最高版本：TaskForest 的 Windows API 直接依赖
`windows` 与 `windows-registry` 均为 0.101.0。其他 `windows` 版本来自
`windows-capture`、`sysinfo` 与 `notify-rust` 的传递边，不是 TaskForest 直接依赖。
`zbus` 与 `accesskit` 的版本边界由 GPUI/无障碍上游约束决定；这些边界不通过本地 fork
绕过。`gpui-fast` 在 Linux 上携带的 X11 传递依赖是 ADR-065 记录的宿主偏差，NSH 不
宣称 X11 会话支持。

## 平台采集与系统集成

| 依赖 | 许可证 | 用途 |
|---|---|---|
| sysinfo | MIT | 跨平台系统事实 |
| nvml-wrapper | Apache-2.0 OR MIT | NVIDIA NVML 封装 |
| starship-battery | ISC | 电池状态（archived `battery` 0.7 的维护续作） |
| smbios-lib | MIT | SMBIOS/DMI 解析 |
| raw-cpuid | MIT | CPU 拓扑与指令集 |
| nix | MIT | Unix API 安全封装 |
| libc | Apache-2.0 OR MIT | 平台 FFI 类型 |
| rustix | Apache-2.0 OR MIT | safe Unix 系统调用 |
| wayland-client / wayland-backend / wayland-scanner | MIT | Wayland 协议绑定 |
| zbus | MIT | D-Bus（systemd/会话/通知） |
| windows / windows-registry / windows-service | Apache-2.0 OR MIT | Windows API、注册表与服务绑定；Windows API 与 registry 的直接依赖均为 0.101.0 |
| windows-capture | MIT | Windows.Graphics.Capture 视觉证据采集；`windows 0.62.2` 另由 `sysinfo` / `notify-rust` 上游边传递，均不是 TaskForest 直接依赖 |
| plist | MIT | macOS 属性表解析 |

## 桌面集成与无障碍

| 依赖 | 许可证 | 用途 |
|---|---|---|
| ksni | Unlicense | StatusNotifierItem 系统托盘 |
| tray-icon | Apache-2.0 OR MIT | 跨平台托盘图标 |
| notify-rust | Apache-2.0 OR MIT | 桌面通知 |
| open | MIT | 以系统默认程序打开文件/URL |
| accesskit / accesskit_consumer / accesskit_unix | MIT OR Apache-2.0 | 屏幕阅读器无障碍树 |

## 应用基础设施

| 依赖 | 许可证 | 用途 |
|---|---|---|
| serde / serde_json | Apache-2.0 OR MIT | 序列化 |
| chrono | MIT OR Apache-2.0 | GPUI 宿主的上游时间依赖（传递） |
| time | MIT OR Apache-2.0 | GPUI 捕获时间戳格式化 |
| tracing / tracing-subscriber | MIT | 结构化日志 |
| crossbeam-channel | Apache-2.0 OR MIT | 采集线程与 UI 的消息通道 |
| bitflags | Apache-2.0 OR MIT | 位标志类型 |
| ringbuf | Apache-2.0 OR MIT | 遥测环形缓冲 |
| futures-timer | Apache-2.0 OR MIT | 异步计时 |
| sha2 | Apache-2.0 OR MIT | 证据链摘要 |
| atomicwrites | MIT | 原子落盘 |
| ctrlc | Apache-2.0 OR MIT | 终端信号处理 |

## 构建与测试（不进入发行二进制）

| 依赖 | 许可证 | 用途 |
|---|---|---|
| embed-resource | MIT | Windows 资源嵌入（build 依赖） |
| usvg | Apache-2.0 OR MIT | 图标资产测试中的 SVG 解析（dev 依赖，不进发行二进制） |
| proptest | Apache-2.0 OR MIT | 属性测试（dev 依赖） |

## 捆绑字体

字体随二进制分发以保证 CJK 与等宽字形一致，具体条款见
[资产字体许可](../crates/taskmanager-assets/assets/fonts/LICENSE.md)与
[资产许可](../crates/taskmanager-assets/ASSET-LICENSE.md)：

- **MiSans VF**（Xiaomi / Hanyi，SIL OFL 1.1）：汉字回退与可选正文字体，OFL 条款随包分发。
- **Roboto Mono VF**（Google，SIL OFL 1.1）：等宽/指标字体与最后回退，wght 100–700；
  许可证文本随包分发。

## 口径

- 本表按类别列出当前需要公开署名的第三方直接依赖，不声称覆盖 `Cargo.toml` 的每一个直接包；共享 UI 包
  （`zhuge-ui-*`）、fuzz-only（如 `libfuzzer-sys`）、独立图标工具（`icns`/`png`）及仅构建/测试用的包按对应
  源码清单或锁文件登记。版本不在此复制，以各锁文件为唯一版本权威。
- 传递依赖闭包同样以锁文件为准；发布门禁中的依赖审计负责复核许可证集合。
- 二进制发行包（MSI、deb、rpm）随包携带打包期生成的
  `THIRD-PARTY-NOTICES.txt`（[scripts/gen_third_party_notices.py](../scripts/gen_third_party_notices.py)）：
  内含非开发依赖闭包中每个第三方 crate 的许可证全文与捆绑字体的 OFL 条款；本表不复制这些全文。
- 第三方名称与商标归各自所有者；本文署名不构成赞助或背书。
