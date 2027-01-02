# 跨平台策略总纲

三平台是同等交付面，但不是同一事实源。共同能力进入 core/application/platform contract；
OS 特性留在 adapter；没有合格来源的能力保持 typed `Unsupported`，不以临时脚本或假数字
扩大支持面。

## 平权口径

**平权的两根轴是分开的。** 平台轴与宿主轴独立演进。平台轴：Linux、Windows、
macOS 对同一 feature 各自给出 typed 结果——真实可用，或五种 typed 不可用能力状态
（变体名与 `PermissionDenied`/`PermissionRequired` 两轴规则见 [GLOSSARY](GLOSSARY.md)
的「平权」条）。**平台 typed 降级是产品承诺的一部分**：平台 `Unsupported` 属于合规
状态，宿主缺入口属于 parity 缺陷。

### NSH 桌面与终端的语义对等

ADR-066 收敛为 NSH 统一产品：桌面（GPUI 仅作为宿主）与终端（`nsh-platform-tui`）两个
宿主后端。两者共享同一套 typed domain facts、application commands 与 shell projection，
但按各自宿主能力作出显式裁决：

1. **数据契约同源**：feature、命令、失败原因、可用性和历史投影只有一个 owner。
   `scripts/parity/feature_evidence.tsv` 只登记 `nsh | tui` 的真实 nextest 锚点，并由
   `taskmanager-ui-contract` 在编译期嵌入校验。
2. **交互深度显式**：CORE-04 注册表要求每个产品意图在 NSH 桌面与终端都有
   shared/local/accepted-difference/typed-unsupported 裁决。终端限制必须给出 reason，
   不允许静默缺入口。
3. **视觉证据按能力成立**：TUI 由 `scripts/capture-tui-matrix.sh` 与终端场景矩阵提供真实
   像素回执；NSH 桌面由 `scripts/capture-nsh.sh` 提供真实捕获；未取得回执时只能报
   `SKIP`。Headless 测试与 fixture 不能替代真实像素证据。

承诺边界（不得越过）：

- 允许表述：NSH 桌面与终端共享同一语义入口和 typed 平台裁决；两个发布入口都进入官方
  发行矩阵；平台缺口一律 typed 且可见。
- 禁止表述：NSH/TUI「像素完全一致」；某 Linux-only 能力「跨平台可用」；仅凭 headless
  测试宣称视觉完成；缺口以 `0`/空值/静态占位表示；用 fixture 截图冒充 NSH 真机回执。

## 环境感知验证与有界推进

验证证据按环境分层，每个结论只能宣称该环境实际证明的部分：

1. **平台无关层**：`core`/`application`/`shell` 的纯规则、typed facts、fixture 与行为测试在任意
   开发环境最大化执行。
2. **当前宿主平台层**：本机可运行的原生采集、控制、投影与交互必须实测；不能运行的目标平台
   用交叉编译、契约/映射测试和 typed 边界检查验证接口、编译与失败语义。
3. **目标平台实机层**：真实 OS API、权限、硬件与视觉回执只证明对应平台/主机/场景；缺目标
   环境时记录为 typed 未验证（typed unverified）或人工验证台账（`todo/manual.md` 的 RECV
   批次），不得写成完成。

推进规则：

- 本机可证的必须证到最大；跨平台差异先在共享层用 typed 状态、capability surface 与 adapter
  边界建模，再进入各平台实现。
- 非核心平台缺口（平台 adapter 细节、宿主/视觉验证、实机回执）不阻塞共享层、其他平台与已
  可证交付推进，后续按台账补齐。
- 核心不变式缺口（缺失/权限/不支持/真实零混淆、无精确身份授权、无确认门副作用、伪造观测、
  绕过安全边界）仍须阻塞，并以 typed `Unsupported` 或未验证状态保持诚实。
- 平台声明不因“能编译”升级为实机完成；未验证项必须在台账、README 或支持矩阵中带 owner、
  原因与恢复条件。

## 安全选择顺序

1. 复用成熟 safe crate 或标准 API，并把结果转换为 typed domain facts。
2. 若只剩小型、稳定、必要的 native ABI，建立独立 audited boundary crate，并为句柄、长度、
   分配、等待、错误和身份复核建立上限与测试。
3. 如果边界不值得审计，保留 capability descriptor，返回 `Unsupported` 或
   `MissingDependency`，记录候选 API 到 ADR，不在 adapter 内偷偷扩大权限。

业务 crate 不承载 `unsafe`；权限只通过 `taskmanager-escalation` 和 OS 原生授权路径进入。
Windows 生产、测试和开发辅助代码均禁止 PowerShell、CMD 或其他命令解释器承担遥测。

## 平台矩阵

| 平台 | 事实源与组合 | 当前原则 |
|---|---|---|
| Linux | `/proc`、`/sys`、systemd/OpenRC、SMART、hwmon、DRM、NVML、审计 boundary | 参考实机面；权限和硬件差异必须 typed、可恢复；图形前端仅支持 Wayland，不再提供 X11 原生表面 |
| macOS | `sysinfo`、`starship-battery`、plist、安全系统命令和原生 composition | 能编译不等于实机完成；缺 receipt 记 typed 未验证并单列台账，不阻塞共享层实现，也不冒充可用 |
| Windows | `sysinfo`、`raw-cpuid`、`starship-battery`、安全 registry/service crate、ADR-031 boundary | safe/native-first；缺合格 seam 不实现 PDH/WMI/命令解释器旁路；实机 receipt 单列台账，不以本机编译代替 |

## 统一能力规则

- 平台 adapter 只发布 capability registration、facts、failure 和 provenance，不改变 shared
  command、history 或 UI 语义。
- provider unavailable、权限失败、驱动缺失和 confirmed absent 必须分开；一个字段失败不
  能让同一设备或其他平台条目消失。
- 产品期望面（`CapabilityId::EXPECTED_SURFACE`）是"每个平台都必须作答"的能力身份全集，
  是产品事实而非平台能力声明；未注册期望能力由 runtime catalog 兜底作答，"无条目"不是
  合法产品答案。作答机制见 [TELEMETRY_MANIFEST](TELEMETRY_MANIFEST.md)，决策与不可逆性见
  [ADR-053](../adr/053-product-expected-capability-surface.md)。
- 稳定 identity、generation、last-success 和 recovery 由 runtime/application 管理；热插拔、
  重排、counter rollback 和 PID reuse 都必须断开旧 baseline。
- 标准二进制在运行时发现 Intel、AMD、NVIDIA、NVMe、ATA、Wi-Fi 等能力；硬件 vendor 不是
  Cargo feature、包名或发行 SKU。
- 目标机 receipt 只证明对应平台/硬件/权限场景，不得外推到其他平台。

## 提权规则

默认启动不需要 root/setcap/setuid。单项能力在用户明确请求后经：

- Linux polkit/pkexec helper；
- Windows UAC/native helper（ADR-035 Stage 2 接线：MSI 内置 helper，未配置或缺失时诚实返回 typed `HelperUnavailable`，不伪造提权）；
- macOS 原生授权 seam。

授权、拒绝、超时、helper 缺失和恢复必须转为 UI 可见的 typed outcome；主程序不能因为一项
能力需要权限而整体失败。

## 实现边界

平台细节进入以下 crate，而不进入 `taskforest-core` 或 renderer：

- `taskmanager-platform-linux`：Linux provider、`/proc`/`/sys`、init、SMART、GPU 和控制；
- `taskmanager-platform-macos`：macOS provider SPI、safe command 和 fallback；
- `taskmanager-platform-windows`：Windows provider SPI、safe/native seam 和 fallback；
- `taskmanager-platform-native`：可执行组合边界；
- `taskmanager-platform-provider` / `runtime`：跨平台 provider contract、catalog、lane 和 delivery。

每个 crate 的入口、允许依赖、失败模型和验证命令见对应 `README.md`；信任决策见 `adr/`。

---

## 跨平台全覆盖与独立库发布铁律

TaskForest 始终是「一后端三平台、NSH 双宿主」的系统级工程：架构覆盖 x86_64 与 aarch64，
操作系统覆盖 Linux、Windows、macOS，产品只有 NSH 统一产品，桌面与终端是它的两个宿主
后端（ADR-066）。

面向 crates.io 发行的所有独立底层库（`taskforest-core`、`taskforest-contract`、`taskforest-ipc`、`taskforest-telemetry`、`taskforest-daemon`），必须无条件恪守 [STANDARDS.md §7](STANDARDS.md) 规定的五条发布铁律：
1. **绝对平台无关律**（纯 safe-Rust、零系统 I/O、跨 target 100% 确定性行为一致）；
2. **三平台对等平权律**（三主流系统对称平权实现，无服务时自动回退 Standalone）；
3. **平台小尾巴特化律**（仅 `-linux`/`-windows`/`-macos` 后缀适配层允许平台隔离特化）；
4. **统一命名空间矩阵**（独占使用已验证的 `taskforest-*` 专属命名空间）；
5. **CI 强制三平台交叉编译门禁**（Linux、Windows、macOS 交叉编译与零警告检查）。
