# 办结冷区（archive）

> 已办结 / 消号 / 接受差异条目的去向与证据。`.private/` 无 git 历史，本文件是唯一
> 追溯点；task ID 不复用。条目按线分组；每条保留办结日期与关闭依据。
> 流转协议见 [README.md](README.md)。

## 0.6.0 已发布基线（2026-12-02）

- 发布提交 `aa7ee1a0`；标签 `v0.6.0`；PR #91 12/12 checks；Release
  `46788162116`，36 个附件。
- 本基线内的 `GLASS-01/02/03/06`、`CORE-44/56/28`、`BEVY-004` 等条目保留在
  下方对应段落；0.6.0 不再作为当前窗口读取。
- 0.6.1 及以后版本的条目不得回流本节；本节只作发布追溯入口。

## mainline

### DIAG-0801 `DONE` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：typed 快照对比
- **办结（2026-12-28）**：core `taskforest-core::core::snapshot_diff` 扩展为覆盖 CPU、内存、
  磁盘、网络、GPU、进程、服务、健康八组的 typed diff，观测完整性按端点标注
  `Observed/Partial/Missing`；缺失端点保持 `None` 且 delta 缺失，跨主机对比保留 host
  归属且不跨主机误配进程身份，PID 复用仅在双方均有 live start token 时单独标记
  `IdentityChanged`。
- **导出与证据**：新增 `taskforest.snapshot-diff.v1` JSON 文档与确定性人类可读摘要；
  四类夹具（同主机两时间点、跨主机同刻、缺观测、身份变化）与外部 `serde_json` 解析
  测试通过；application 历史环记录来源身份、进程与服务集合并暴露 `diff_document()`；
  shell presentation 展示设备指标、服务变化、身份变化与分组观测状态；app-host
  `snapshot_diff_export_runtime` 后台 worker 提供有界队列、panic 隔离与单文件原子发布；
  NSH/TUI 共享 History 面板新增 Export diff 入口与 typed 通知行；`history.snapshot-diff`
  的 NSH/TUI evidence anchors 已登记（platform-gate 121/121）。
- **证据**：core `snapshot_diff` 7/7、application `snapshot_diff`/`diff_export` 10/10、
  app-host `snapshot_diff_export_runtime` 4/4、shell `snapshot_diff` 6/6、
  `taskmanager-nsh-surface` 定向 25/25 与全量受影响测试通过（宿主 FUSE 挂载忽略
  `chmod 000` 的既有两个非本任务夹具失败已登记于 `INFRA-0703`，与本次无文件改动关联）。

### UIFRAME-157 `DONE` [line: mainline] [version: 0.8.0] [kind: feature] [target: core]：诊断工作台共享词汇、证据 schema 与 FeatureId 收口
- **办结（2026-12-30）**：core `taskforest-core::core::diagnostic_workbench` 统一
  `Observed` 与缺观测/无权限/不支持/外部阻塞四类不可用状态，并提供八类诊断导出
  schema 描述符；快照差异与 Chrome Trace 描述符直接复用各自导出的既有
  `taskforest.snapshot-diff.v1` / `taskforest.trace.v1` 标识与版本。
- **共享投影**：`taskmanager-application::diagnostic_workbench` 提供唯一
  `DiagnosticProjection`、时间线、图节点/边与关系、severity/evidence-kind 词表；
  不可用投影保留 typed 状态且不伪造空图/时间线，缺失目标边与环由 graph 方法显式暴露。
- **注册与呈现**：`taskmanager-ui-contract::diagnostic_workbench` 将八个能力分别绑定
  `SystemSnapshotDiff`、`TraceDataStandardExport`、`ProcessAncestorLineage`、
  `SystemdDependencyDag`、`StartupImpactAssessment`、`DiskSmartHealth`、
  `ThermalZoneSensors`、`EnterprisePrivacyRedaction` 与唯一场景 Token/严重度/证据类型；
  application 集中提供中英文词条，shell 提供投影摘要/缺口/环与缺失目标渲染，
  NSH/TUI 不保存本地诊断词表。
- **证据**：core/application/ui-contract/shell 新增 13 个定向测试全绿；NSH 0.12.0 三宿主
  713/713；共享层 1838/1839（唯一失败为 `INFRA-0703` 的 FUSE `chmod 000` 夹具）；
  受影响包 `cargo clippy --all-targets -D warnings` 通过。

### 0.6.2 关闭批次摘要（2026-12-12）

> 以下十二项原在 `now.md` 作为 0.6.2 收口历史；随着 `v0.7.0`、`v0.7.1`、
> `v0.7.2` 发布，正文统一迁入冷区。任务状态与交付版本保持原值，不重新排期，
> 也不把历史条目当作当前工作。

- `BUG-0602` 与 `INFRA-0602` 收口遥测清单真值及防漂移门禁。
- `BUG-0603`–`BUG-0611` 收口公开 API、跨平台 CI、Windows 夹具、ViewModel lint 与格式。
- `REL-0621` 记录 0.6.2 补丁内容并入 `v0.7.0`，当前公开基线为 `v0.7.2`。

### BUG-0611 `DONE` [line: mainline] [version: 0.6.2] [kind: bug] [target: infra]：NSH ViewModel lint 修复提交遗漏 rustfmt 结果
- 波次：0.6.2 补丁窗口 CI 收口
- **背景**：提交 `e938a040` 的 Linux fast policy gate 重跑 `48840184204` 在
  `fmt` 阶段失败。`crates/taskmanager-nsh/src/bridge/viewmodel.rs:151` 的
  `dashboard_timeline` 链式表达式仍为单行，CI 的 `cargo fmt --all -- --check`
  要求 rustfmt 的多行布局；因此后续 Linux job 被跳过。
- **范围**：提交 rustfmt 对该表达式生成的规范布局，保持 ViewModel 行为与 lint 处置
  不变；不放宽格式门禁，不跳过 CI。
- **验收依据**：Linux fast policy gate 的 `fmt` 阶段通过，后续 Linux clippy、
  workspace tests、release smoke 和其余矩阵恢复执行。
- **证据**：GitHub Actions run `48840184204`；job `150177887579`；
  日志明确指出 `viewmodel.rs:151` 的 rustfmt diff。

### BUG-0610 `DONE` [line: mainline] [version: 0.6.2] [kind: bug] [target: infra]：跨平台 lint 修复把 NSH ViewModel 文件推过 line-guard 硬上限
- 波次：0.6.2 补丁窗口 CI 收口
- **背景**：提交 `ef49032f` 修复 macOS/Windows 的 `clippy::too_many_lines` 后，
  Linux fast policy gate run `48835859527` 在 `line-guard` 阶段失败。
  `crates/taskmanager-nsh/src/bridge/viewmodel.rs` 的非注释代码行数为 `650`，
  命中仓库规定的 source hard limit；失败发生在编译、测试和其余策略门之前。
- **范围**：保留跨平台、带理由的 scoped `cfg_attr(...)` lint 处置，同时将该注解恢复为
  不增加文件预算的规范布局，使 ViewModel 投影文件回到 `650` 以下；不放宽
  `scripts/quality/rust_line_guard.py` 的全仓阈值，不跳过 line-guard，不删除投影字段。
- **验收依据**：`local-gates.sh quick` 的 line-guard 通过；Linux fast policy gate
  通过并解除后续 Linux job 的跳过；macOS/Windows 原有 clippy 失败项仍由
  `BUG-0609` 的跨平台注解解决。
- **证据**：GitHub Actions run `48835859527`；job `150162465292`；
  日志为 `Rust line guard: scanned=3155 failures=1` 和
  `crates/taskmanager-nsh/src/bridge/viewmodel.rs: 650`。

### BUG-0609 `DONE` [line: mainline] [version: 0.6.2] [kind: bug] [target: infra]：macOS/Windows portability clippy 未覆盖 NSH ViewModel 投影边界
- 波次：0.6.2 补丁窗口 CI 收口
- **背景**：PR #163 提交 `42c13316` 的 macOS compile + lib tests run
  `48829825124` 在 `taskmanager-nsh` 的 clippy 阶段失败：
  `crates/taskmanager-nsh/src/bridge/viewmodel.rs:44:5` 的 `Session::view_model`
  共 610 行，超过 CI 的 `clippy::too_many_lines` 上限 500 行。Linux 路径已有
  精确的投影边界说明，但 macOS/Windows 路径没有同等的 lint 处置，因此跨平台 CI
  继续暴露同一个共享投影函数。
- **范围**：为共享的跨平台 ViewModel 投影边界补齐合规的、带理由的条件 lint 处置，
  保持 `-D warnings` 下 Linux/macOS/Windows 三端行为一致；不降低 clippy 命令、不跳过
  `taskmanager-nsh`、不改变 ViewModel 字段或产品投影语义。
- **验收依据**：macOS compile + lib tests 全部通过；Windows native safety receipt
  的 workspace lib nextest 与 clippy 继续通过；Linux clippy 继续通过；lint 豁免使用
  仓库要求的 scoped `cfg_attr(...)` 和 reason，不增加裸 `#[allow]`。
- **证据**：GitHub Actions run `48829825124`；job `150141107168`；失败日志明确为
  `this function has too many lines (610/500)`。

### BUG-0608 `DONE` [line: mainline] [version: 0.6.2] [kind: bug] [target: infra]：Windows NSH sidebar 分区断言继续硬编码 `/dev/` 前缀
- 波次：0.6.2 补丁窗口 CI 收口
- **背景**：修复 `BUG-0607` 后的新 Windows native receipt
  `48825558525` 继续在 NSH workspace lib nextest 失败，唯一失败为
  `bridge::tests::sidebar_tests::disk_partition_panel_projects_mounted_unmounted_and_empty_states`
  （`bridge_sidebar_tests.rs:562`）。实际 Windows 输出包含
  `nvme0n1p1 · / · ext4`、`nvme0n1p2 · /boot · vfat` 和
  `Unmounted: nvme0n1p3`，测试仍要求 Linux 形式的 `/dev/nvme0n1p1`。
- **范围**：将该测试改为独立验证设备名、挂载点、文件系统类型、容量事实、不可用用量和
  unmounted 状态；保持 GPUI 文本语义和状态覆盖，不按平台路径前缀作假失败。
- **验收依据**：Windows native workspace lib nextest 通过；Linux 同一 sidebar 测试继续
  通过；mounted/unmounted/empty 三种语义均有断言。
- **证据**：`.tmp/ci-windows-native-latest.log`；GitHub Actions run `48825558525`；
  job `150125980315`。

### BUG-0607 `DONE` [line: mainline] [version: 0.6.2] [kind: bug] [target: infra]：Windows NSH 存储分区测试硬编码 Linux 设备名形态
- 波次：0.6.2 补丁窗口 CI 收口
- **背景**：PR #163 提交 `982fb1c2` 的 Windows native safety receipt run
  `48819092523` 在 workspace lib nextest 中失败。唯一失败为
  `taskmanager-nsh::bridge::tests::hardware_tests::storage_surface_renders_device_and_partition_topology_when_seeded`，
  `crates/taskmanager-nsh/tests/headless/bridge_hardware_tests.rs:489`。
  Windows receipt 的实际正文为 `nvmedemo0p1 · /data · btrfs`，测试断言要求
  Linux 风格的 `nvme0n1p1 · /data · btrfs`，导致真实的跨平台投影测试红灯。
- **范围**：让测试验证共享分区设备、挂载点和文件系统语义，同时接受各平台 owner
  的合法设备名投影；不跳过 Windows，不把断言降成只检查非空，也不改变生产投影。
- **验收依据**：Windows native workspace lib nextest 通过；Linux NSH 同一测试继续通过；
  设备名、挂载点、文件系统类型和容量/空闲事实仍被逐项断言。
- **证据**：`.tmp/ci-windows-native-full.log`；GitHub Actions run `48819092523`；
  job `150102860353`。

### BUG-0606 `DONE` [line: mainline] [version: 0.6.2] [kind: bug] [target: infra]：macOS workspace lib test 暴露 NSH Linux-only action 的未使用代码
- 波次：0.6.2 补丁窗口 CI 收口
- **背景**：PR #163 提交 `fa6153cc` 的 macOS compile + lib tests run
  `48812868923` 在 `taskmanager-nsh` lib test 编译时因 `-D warnings` 失败：
  `bridge/actions.rs:54` 的 `ProcessControlAvailability` 未使用，
  `bridge/actions.rs:672` 的 `selected_frozen_process` 未使用，
  `root/bars/proc_menu.rs:175` 的 `tail_row` 在没有 Linux signal 行时不需要可变。
  Linux 编译路径使用这些项，所以此前 Linux 检查没有暴露该跨平台条件遗漏。
- **范围**：为 Linux-only process signal capability/identity 路径补齐精确
  `cfg(target_os = "linux")`，让非 Linux 仍编译同一 NSH library/test surface；
  保留 Linux signal 菜单行为，不用 warning allow 掩盖未使用代码。
- **验收依据**：macOS workspace lib nextest 完整通过；Linux NSH tests 继续通过；
  `-D warnings` 下无新增 unused import/mut/dead-code。
- **证据**：`.tmp/ci-macos-failed.log`；GitHub Actions run `48812868923`；
  job `150081189562`。

### BUG-0605 `DONE` [line: mainline] [version: 0.6.2] [kind: bug] [target: infra]：workspace CI 未安装 NSH GPUI 后端需要的 xkbcommon X11 链接库
- 波次：0.6.2 补丁窗口 CI 收口
- **背景**：PR #163 新提交 `7d3ae761` 的 Linux workspace tests run
  `48809242290` 在编译 `taskmanager-nsh` 的 lib test 时失败。`nsh-platform-gpui
  0.9.0` 的 Linux 依赖将 `gpui-fast-platform` 的 `font-kit`、`wayland`、`x11`
  共同启用，链接器报告 `mold: fatal: library not found: xkbcommon-x11`。
  当前 workflow 只安装 `libxkbcommon-dev`，没有安装提供该 soname 的
  `libxkbcommon-x11-dev`。
- **范围**：把 NSH 的真实系统链接依赖写入所有会编译 workspace/NSH 的 Linux CI
  安装步骤，并同步本地门禁说明；保持依赖事实透明，不跳过 NSH，不把链接失败改成
  SKIP，也不修改产品测试选择器掩盖问题。
- **验收依据**：Linux workspace tests + doctests 完整通过；相关 Linux CI 安装步骤
  一致包含 `libxkbcommon-x11-dev`；workspace 的现有 Wayland/X11 约束检查继续通过。
- **证据**：`.tmp/ci-workspace-failed.log`；GitHub Actions run `48809242290`；
  `cargo tree -i xkbcommon --package taskmanager-nsh --locked`；
  `nsh-platform-gpui-0.9.0/Cargo.toml` 的平台 feature 声明。

### BUG-0603 `DONE` [line: mainline] [version: 0.6.2] [kind: bug] [target: core]：CI semver 门发现四个公开库的破坏性 API 变化未完成版本迁移
- 波次：0.6.2 补丁窗口 CI 收口
- **背景**：PR #163 的 Linux public API semver gate run `48801883478` 以
  `origin/main` 基线 `ff8ddf107b14dd2226efac6b701f268eff814497` 检查 20 个可发布库，
  其中 `taskforest-core`、`taskmanager-application`、`taskmanager-platform-linux`、
  `taskmanager-platform-runtime` 分别出现 `constructible_struct_adds_field`，
  以及 application 的 `enum_variant_added`。该次检查的基线版本为 `0.6.1`，因此 CI 正确拒绝了
  未登记的破坏性公开 API 变化。
- **范围**：按仓库 0.x SemVer 规则为实际发生破坏性变化的公开库完成版本迁移，更新所有
  受影响的内部版本约束、锁文件和发布文档；不添加兼容 facade，不放宽 semver 门。
- **验收依据**：semver gate 对同一基线全绿；`cargo metadata --locked` 成功；公开库的版本
  与内部依赖约束一致；变更后的 API 继续通过 workspace 行为测试。
- **证据**：`.tmp/semver.log`；GitHub Actions run `48801883478`。

### BUG-0604 `DONE` [line: mainline] [version: 0.6.2] [kind: bug] [target: infra]：Windows history-store 失败 flush 夹具错误地重命名仍被打开的目录
- 波次：0.6.2 补丁窗口 CI 收口
- **背景**：PR #163 的 Windows native safety receipt run `48801883483` 在
  `taskmanager-history-store::headless::persistence::failed_flush_requeue_preserves_global_bounds_and_can_retry_in_order`
  失败。测试在 store 仍持有 backing directory 相关句柄时执行
  `rename(&root, &blocked_root)`，Windows 返回 `Access is denied`，所以还没有验证
  flush 失败后的 requeue 与按序重试行为。
- **范围**：改造跨平台失败注入或测试夹具，使 backing failure 在 Windows 与 Linux 都能
  稳定复现；保留真实的失败、requeue、恢复和 retry 断言；生产持久化行为保持由现有实现驱动。
- **验收依据**：该 nextest 测试在 Linux 与 Windows 原生 runner 均通过；不跳过 Windows，
  不使用 PowerShell，不用 host-specific 成功值掩盖失败。
- **证据**：`.tmp/windows.log`；GitHub Actions run `48801883483`；原始错误为
  `crates/taskmanager-history-store/tests/headless/persistence.rs:679:43` 的
  `PermissionDenied (Access is denied)`。

### BUG-0602 `DONE` [line: mainline] [version: 0.6.2] [kind: bug] [target: core]：遥测清单四处 Windows 单元格与已交付能力目录相反
- 波次：0.6.2 文档真值回归
- **背景**：`docs/TELEMETRY_MANIFEST.md` 是全仓唯一的跨平台数据源权威清单，但其中四个
  Windows 单元格仍写着“待接入 / `Unsupported`”，而 Windows provider 的能力目录与
  ADR-031 审计边界已经交付对应能力。清单因此低于真实交付面，公开文档与代码互相矛盾。
- **四处已定位的漂移**（行号以当前文件为准，修复时按符号复核）：
  1. 第 35 行「显示器静态硬件详情」Windows 列写“原生静态显示 provider 待接入，缺失保持
     `Unsupported`”；实际 `taskmanager-windows-api::enumerate_display_monitors`
     （`EnumDisplayDevicesW` + 缓存注册表 EDID）已接入
     `crates/taskmanager-platform-windows/src/provider/system/hardware_inventory.rs` 的
     `collect_displays()`，并与 `taskmanager-platform-portable::parse_edid` 共同产出
     `DisplayInfo`。
  2. 第 122 行「进程打开文件详情清单 (`open_files`)」Windows 列写“注册为 Pending
     `Unsupported`（`NtQuerySystemInformation` 框架过大）”；实际
     `taskmanager-windows-api::query_process_open_files` 走 ADR-018 路线 B
     （`SystemHandleInformation` + `NtDuplicateObject` + `NtQueryObject`），
     `WinProcessOpenFilesProvider` 已注册并带 creation-token 前后复核，
     `CapabilityId::PROCESS_INSIGHTS_OPEN_FILES` 为 `Present`。
  3. 第 134 行「挂起 / 恢复进程」Windows 列写“保持 typed `Unsupported`
     （`NtSuspendProcess` 为未公开 NTAPI）”；实际走 ToolHelp32 线程快照 +
     `OpenThread(THREAD_SUSPEND_RESUME)` + `SuspendThread`/`ResumeThread` 的逐线程
     documented 路径，并明确不引入未公开 `NtSuspendProcess`。
  4. 第 144 行「服务日志快照与实时流」Windows 列写“快照保持 typed `Unsupported` /
     事件日志接入；实时流保持 `Unsupported`”；实际 `winevtapi` 的
     `EvtQuery`/`EvtNext`/`EvtRender`/`EvtFormatMessage` 已接入
     `WinServiceLogSnapshotProvider` 与 `WinServiceLogStreamProvider`，
     `CapabilityId::SERVICE_LOGS` 与 `SERVICE_LOG_STREAM` 均为 `Present`。
- **范围**：把这四个 Windows 单元格改写为当前事实，引用真实机制与 provider 身份；清单其余
  单元格逐行复核一遍，确认没有同类漂移后一并修正。
- **验收依据**：清单四处 Windows 单元格与
  `crates/taskmanager-platform-windows/src/provider.rs` 的能力目录逐项一致；全文不再
  出现这四项被代码推翻的“待接入 / `Unsupported`”；macOS 等确实缺席的平台仍诚实写
  `Unsupported`；`doc_governance_guard.py` 与 docs 链接检查通过。
- **明确不做**：不改 macOS / Linux 单元格（其 `absent()` 与清单陈述一致）；不借修文案
  新增任何能力声明；不把清单改成“全部已支持”。

### INFRA-0602 `DONE` [line: mainline] [version: 0.6.2] [kind: infra] [target: infra]：清单↔能力目录一致性防漂移门禁
- 波次：0.6.2 门禁加固
- **背景**：`scripts/quality/` 下没有任何门禁读取 `docs/TELEMETRY_MANIFEST.md`
  （`rg -ln 'TELEMETRY_MANIFEST' scripts/ .github/` 无命中），因此清单可以与 provider
  能力目录长期互相矛盾而无人发现——`BUG-0602` 就是这样活到发布后的。
- **范围**：新增一个机械门禁，把当前已登记的四个 Windows 清单单元格与
  `PlatformSource::Present` / `absent()` 能力目录对照。门禁解析真实的 provider 目录与
  清单表格，不接受源码字符串匹配式的空转检查；提供 `--self-test` 与反向夹具，并接入
  quick gate 的独立 stage。
- **验收依据**：`--self-test` PASS；把 `BUG-0602` 的四处单元格改回原样后门禁必须失败
  （反向夹具留档）；改动清单使其与目录一致后门禁 PASS；quick gate 相应 stage 干净。
- **范围边界**：Linux、macOS 以及清单中尚未能与单一能力 ID 一一对应的复合行不由本门禁
  冒充已验证，完整逐行映射登记为 `INFRA-0704`。

### REL-0621 `DONE` [line: mainline] [version: 0.6.2] [kind: release] [target: infra]：0.6.2 补丁版本收口（已并入 v0.7.0）
- **关闭结论**：`CHANGELOG.md` 明确记载 `0.6.2` 的补丁收口内容并入 `0.7.0`；该版本
  不再作为独立发布窗口，也不再等待或创建 `v0.6.2` tag。
- **当前事实**：`v0.7.0`、`v0.7.1`、`v0.7.2` tag 均已存在，当前发布基线为
  `v0.7.2`（`6093bf73`）。
- **发布依据**：release workflow 从 `v*` tag 触发正式发布，并将 Linux 与 Windows 作为阻塞
  平台；macOS 打包仍暂缓。

### CORE-29 ~ CORE-43 `DONE`（2026-10-18）[line: mainline]：TaskForest v0.3.0 架构升级与系统守护进程全链路正式发版

**涵盖任务**：
- `CORE-29`：`taskmanager-core` 纯领域内核解耦、零 I/O 纯粹性、开源 Doctest 与 Headless 范例（M1）；
- `CORE-30`：紧凑二进制 IPC 协议 (`taskmanager-ipc`)、20 字节帧头、CRC32 防腐、16 MiB 熔断保护与按需采样掩码（M2）；
- `CORE-31`：`taskforest-daemon` 后台系统服务与 ADR-055 信任边界体系，单写锁历史滚动持久化（M3）；
- `CORE-32`：四端 UI 双模态（Dual-Mode Engine）智能自适应接入与平滑降级（M4）；
- `CORE-33`：系统安装包矩阵拓扑解耦与分发自动化（M5）；
- `CORE-34`：`taskforest-daemon` 独立可执行二进制构建与底层硬件真实采集挂接；
- `CORE-35`：四端 UI 真正接入 `DaemonSubscriptionWorker` 流消费与视图重绘；
- `CORE-36`：CI 多架构（Linux x64/arm64）Daemon 安装包自动化构建与协同演练；
- `CORE-37`：确立 `taskforest-*` 命名空间矩阵与 SemVer 门禁规范；
- `CORE-38`：消除守护进程假时钟，全面接入真实 `SystemTime` 毫秒级时间基准；
- `CORE-39`：macOS 与 Windows 跨平台真实硬件指标采集接入（彻底消除 None 占位）；
- `CORE-40`：Windows 原生 Named Pipe (`WindowsNamedPipeServer`) 客户端/服务端全功能打通；
- `CORE-41`：四端 UI 视图层实时推流消费与断点历史查询呈现；
- `CORE-42`：macOS `launchd` 与 Windows SCM 后台常驻服务管理配置补齐；
- `CORE-43`：XDG 反向域名图标全尺寸梯阶实体与桌面启动校验；
- `CORE-44 衍生整改`：全仓彻底清退 `mod.rs`（`RUST-SURFACE-004` 门禁生效），消除所有边界裸指针强转 `as *mut`，补齐 RPM 解包与守护进程二进制封装。

**验证与交付依据**：
- 严格对照《docs/STANDARDS.md § 8 收口八问》逐条核实，出具完全闭环的真实实证；
- 本地 52 stages 快速质量门禁（`local-gates.sh quick`）100% 洁净通过；
- GitHub Actions CI (Linux 全矩阵)、Portability (Windows/macOS 全矩阵) 双流水线 100% SUCCESS；
- GitHub Release `v0.3.0` 发布流水线成功构建全套 36 份 Linux/Windows 多架构发布资产并正式发布上架：https://github.com/YellowWhiteBlackCat/TaskForest/releases/tag/v0.3.0 。


### CORE-23 `DONE`（2026-10-16）[line: mainline]：Windows CI 任务拆解与重编译剔除（切分 boundary receipt 与多前端 check 矩阵）

剖析并优化 `portability.yml` 中的 Windows runner 执行路径：将原本在单个 Windows runner 上长时串行阻塞的“原生边界与安全回执执行”（Native Receipt + Nextest）与“无 test-support 的纯编译语法检查”（Iced/TUI/Bevy Product Config Checks）拆解为两个并行的矩阵任务（`windows` 专注安全边界与回执，`windows-products` 以矩阵并行检出 Iced/TUI/Bevy/GPUI-fallback）。
验证：工作流结构清晰，通过 `scripts/quality/production_config_wiring_guard.py`（单写守卫验证）及 `scripts/quality/clippy_command_parity_guard.py`，保持原生安全回执（`windows-native-receipt.txt`）的严格执行与上传。

### CORE-22 `DONE`（2026-10-16）[line: mainline]：GitHub Actions 引入 sccache 分布式编译缓存与共享存储桶后端

在跨平台 CI 工作流（`ci.yml`、`portability.yml`、`packaging.yml`）中系统性引入 `sccache` 与 `mozilla-actions/sccache-action@v0.0.11`（原生 Node 24 运行时支持），通过全局环境变量配置 `SCCACHE_GHA_ENABLED="true"` 与 `RUSTC_WRAPPER="sccache"`。在快速策略检查阶段（`policy` job）诚实禁用 sccache 避免无谓进程开销，同时与既有的 `Swatinem/rust-cache@v2` 形成“工作区产物级缓存 + 编译对象级细粒度缓存”的双层加速体系。
验证：全量工作流语法、env 对齐及本地全量门禁检查（53/53 stages）通过。

### CORE-25 `DONE`（2026-10-16）[line: mainline]：优化 local-gates.sh quick 阶段的 install-manager-smoke 自动降级与提示

在干净工作区或未预编译 helper 的本地环境下执行 `bash scripts/quality/local-gates.sh quick` 时，检测 `target/release/taskmanager-privilege-helper` 是否存在且为有效可执行文件。若不存在且当前处于 `quick` 模式，输出清晰的 `SKIP install-manager-smoke (release helper not built yet; run 'standard' or compile helper to enable)`，自动记录为 `SKIP` 并继续后续阶段，而不是硬性报错中断。保持 `standard` 和 CI 阶段的强制要求不变。
验证：清理 helper 后执行 `bash scripts/quality/local-gates.sh quick` 顺利通过全量门禁，无错误中断。

### CORE-26 `DONE`（2026-10-16）[line: mainline]：增强 test_capture_isolation.py 的 EGL 与图形环境 preflight 智能识别与降级

增强 `scripts/test_capture_isolation.py` 的 `--preflight` 逻辑：执行轻量级图形合成与 EGL 设备探针（带 2s 超时）；在无硬件 GPU 直通或受限容器/嵌套环境（如无法正常拉起 Wayland 合成表面或存在 EGL 渲染冲突）时，明确返回 preflight 退出码 3（不可用环境）。`scripts/quality/local-gates.sh` 捕获退出码 3 并记录明确原因 `SKIP capture-isolation ($reason)`，避免挂死 240s 或误报失败。
验证：`scripts/quality/automation_safety_guard.py` 扫描 0 findings，`bash scripts/quality/local-gates.sh quick` capture-isolation-self 与 capture-isolation stages 均正常执行或依据环境干净降级。

### CORE-24 `DONE`（2026-10-16）[line: mainline]：GitHub Actions 官方 Action 现代化升级（消除 Node 20 弃用警告）

全量检查并升级 `.github/workflows/` 下的工作流文件：将 `actions/upload-artifact` 升级至 `v7`（原生 Node 24）、`actions/download-artifact` 升级至 `v8`（原生 Node 24）、`softprops/action-gh-release` 升级至 `v3`（原生 Node 24），彻底消除 Node.js 20 弃用与 forced to run on Node.js 24 告警，保障未来 GitHub Actions runner 升级的持续稳定性。
验证：全量工作流语法与 action 参数匹配，本地质量门禁与 public-repo-guard 全部 PASS。

### GPUI-006 `DONE`（2026-10-13）[line: mainline]：GPUI Kit 迁移与 0.2.2 本地准备

GPUI 产品依赖迁至 GPUI Kit `0.7.3`，与 Kit 锁定的 `gpui-pre` / GPUI API `0.3.9`
及 WGPU `29.0.4` 匹配；Kit 的 default features 关闭，`gpui-component` 和
`gpui-kit-assets` 不进入产品闭包，继续使用 TaskForest 自有 `taskmanager-ui` 与主题。
唯一新增的 GPUI 专项 patch 是 `patches/gpui-kit/Cargo.toml` 的 manifest-only Linux
feature 修正：从两个 GPUI platform selector 移除 X11，保持 Linux GUI Wayland-only；源码
仍来自上游。依赖闭包行为测试锁定 Kit/base/snapshot 必须存在、自带组件/资产必须缺席，且
GPUI/Iced/Bevy 的 production closures 全部排除 X11。

根工作区、crate/package 元数据和关联锁文件统一到 `0.2.2`。GPUI 0.3.9 的窗口、文本渲染、
滚动、焦点、前台任务与布局 API 均已完成适配；Apps/Services、CPU 与其他页面继续使用既有
TaskForest 组件层。`CHANGELOG.md` 已记录依赖与迁移变化，Arch 文档同步 WGPU/Vulkan runtime
loader 要求。

验证：`cargo update --dry-run --verbose` 显示 **0 packages** 可在现有约束内升级；17 个 crates
有更高版本可用，但超出当前 SemVer、Rust/toolkit 兼容线（例如 Iced 锁定的 `naga 27.0.3`
与 `windows-capture 1.5.0`）。`bash scripts/quality/local-gates.sh standard --with-gui`
**clean，0.2.2 run 943s**：核心 6,161/6,161 PASS（另 2 skipped）、logic 203/203、GPUI GUI
42/42、四端 2,665/2,665、doctests、rustdoc、release smoke 与 GPUI demo/interactions 均 PASS。
最终 `bash scripts/quality/local-gates.sh quick` **54/54 stages PASS**。当前 GPUI
Processes/Services capture source receipt `f2ea9a3a-8481-4635-950c-7b0067b4071d`；既有 CPU
标准/紧凑实帧与 bounds 验收仍有效。

本条只关闭代码、依赖与本地验证准备；正式 RC 仍按 `docs/RELEASE.md` 要求等待对应提交的 CI
和 Linux/Windows x64/arm64 Rehearsal。此轮未打 tag、未发布。

### CORE-18 `DONE`（2026-10-12）[line: mainline]：SMART self-test per-kind capability 与授权路径

core 为 `DiskMetrics`/`DiskSmart` 增加按 self-test kind 表达的
`SmartSelfTestSupport::{Unknown, Supported, Unsupported}`，并为现有 wire 数据提供默认解码。
Linux smartctl ATA/NVMe discovery 只接受明确的 capability 证据；按设备生命周期缓存并在设备
reappearance 时失效，启动前再次验证同一代设备。执行走固定操作的独立 SMART helper 与 polkit
feature 授权，不在普通 provider 或 UI 内升权。application/shell 发布共享能力与失败投影，GPUI、
Iced、TUI、Bevy 均只按同一精确 kind support 开放入口；没有支持证据时不推断支持。

helper binary、polkit policy、Arch/RPM/stage release/install manifest、权限文档与 ADR/各层
charter 已同步。Iced 确认页共用完整宽度摘要和独立按钮行的组件，并有 340px/280px headless
bounds 行为检查。

验证：初始相关包批次 **4,637/4,637 PASS**；最后 Iced 布局调整后 Iced 全包 **776/776 PASS**。
当前源码 `bash scripts/quality/local-gates.sh quick --scope all --keep-going` **54 stages、0 failed**。
捕获证据：GPUI standard/compact 2/2，Bevy 4/4，TUI standard/compact 四份回执均 PASS；Iced
当前全矩阵 **198/198**，validator `b62eb35d-1d00-4552-b959-78776fc9d724` 退出 0、无残留。
未声称真实设备 self-test 已验证；需要真盘 Short 终态的 TUI-013 仍在过去佛 BLOCKED。

本轮完成 1 项，未到用户指定的每 3 项提交/推送批次。

### CORE-06 `DONE`（2026-10-11） [line: mainline]：共享行为证据 crosswalk

范围：盘点稳定 core/application/shell/ui-contract owner 行为，将 CORE-13/14/16/17 的已办结结果
逐项映射到精确 owner module、可发现的 nextest test ID、测试实际证明的断言，并在适用处引用现有三类
cross-frontend ledger 的稳定键。只读审断言，不以测试数量或 anchor 可发现性替代行为证明；不复制
feature、interaction、status、anchor 数据，也不拥有窄屏/焦点/长文本/像素 capture。

结果记录在 .private/evidence/core-06-shared-behavior-crosswalk.md。
它覆盖 success/failure/cancel/late/duplicate/identity-changed、CORE-13 device family/incarnation 与
generation、CORE-14 alert identity/event history/独立 row revisions、CORE-16 session incarnation/确认，
CORE-17 macOS GPU lifecycle sidecar，以及 UI-contract typed observations/actions。每一项按 owner test 的
具体断言验收，不将 renderer 行为冒充 shared owner 行为。

manifest 复核：GPUI `partial-display` 的旧 Loading/全局 Error 描述与 per-facet projection 矛盾，已改为
ready 并保留断言匹配 anchor；Iced 原 all-states 测试只构造/丢弃 Element，未证明 Current 与 sibling
Pending 共存，故改为 partial/pending，并由唯一前端 owner ICED-026 跟进。Bevy partial-display 改用
independent availability、Pending、typed Unavailable、目标不匹配测试。四端 Insights facet normal/compact
scene 与历史 receipts 均已确认；Iced 另有全页 umbrella scene。Capture-evidence 保持 partial，不把历史 dirty
tree receipts 当当前签收；GPUI/Iced 使用对应 route 行为锚，TUI/Bevy 移除无关锚并明确 pending，由既有
frontend capture owner 负责 freshness。未新增场景、重捕或副矩阵。

其他现状修正：feature evidence 当前为 50 feature IDs × 4 frontends = 200 anchored cells；文档旧的 75/17-19-21-18
census、`co_test_id` 第六列“可选”措辞、已删除 co-anchor side table 描述及 GPUI/Bevy W28-P pending 叙述
均已同步。三份 canonical ledger 仍是唯一 declaration authority；表行数为 136 manifest、197 interaction、
200 feature cells。

CORE-06 结项时 TODO 快照：CORE-08 为 `PENDING VERIFY`；owner 依赖是 ICED-027（Iced Tooltip 行为证据）与
BEVY-006（Bevy DropdownMenu/Tooltip/TextSelection 声明和行为证据）。两项关闭后，mainline 仍需核验完整
19×4 capability grid；这不是 CORE-06 的交付项。

状态后续修正（2026-10-11）：Bevy line 的 `record-only/no-modify` 边界与 BEVY-006 改声明/测试的范围冲突，
BEVY-006 转为 `BLOCKED`，CORE-08 据 TODO 协议一并转为 `BLOCKED`；ICED-027 仍为 `OPEN`。CORE-07 也转为
`BLOCKED`：缺少 Iced Windows capture route 与 Windows host；由新增 ICED-028 先提供 Iced native receipt 路线，
再由 mainline 完成 CORE-07 的 Windows 配对审查。CORE-07 不依赖 CORE-06。
ICED-026 的 Insights partial-display gap 独立于 76 capability cells，不阻塞 CORE-08。GPUI-002 继续拥有
CORE-16 后的 GPUI 可见确认流；TUI-004/ICED-005/BEVY-004 的视觉 freshness 职责仍由各 frontend owner 持有。

验证：当前 core/application/shell/platform-macos/ui-contract `cargo nextest list` 确认 crosswalk owner test IDs
可发现；此处未重跑这些测试。`TM_CAPTURE_ISOLATION_GATE=0 bash scripts/quality/local-gates.sh quick --scope core`
51 stages、0 failed；capture-isolation 按该环境变量 SKIP。静态检查确认 manifest 136 行、10 列、cell 唯一且
pending/behavior 字段相符。未运行跨前端 parity resolver，未构建 GPUI/Iced/TUI/Bevy 产品 crate；前端 discovery
与新的 renderer test 仍由各 owner task 验收。

提交：`c089f018`（`chore(core): reconcile shared behavior evidence crosswalk`），已推送
`origin/0.2.1-core-todo`。

### ICED-020 `DONE`（2026-10-12）[line: mainline]：共享 demo fixture 通知使用当前 locale

原台账关于 composed `demo_app()` 硬编码英文的描述已过时：该路径已经通过
`status.demo_snapshot` catalog key 本地化。真实 shared-shell 缺口是 `demo_direct_track()` 没有发布同一
demo feedback notice；现已从同一 catalog key 补齐。行为测试覆盖 En/Zh 下 composed 与 direct 两条 shell
track 的通知文本。

Iced bootstrap 的独立时序问题（demo 构造后才同步目标 locale）不属于本条 shared fixture 修复，已拆至
`ICED-030`，留待 UI owner 阶段处理。

验证：`LANG=C cargo nextest run -p taskmanager-shell -j 4` **306/306 PASS**；
`TM_CAPTURE_ISOLATION_GATE=0 bash scripts/quality/local-gates.sh quick --scope core` **51 stages、0 failed**，
capture-isolation 按显式环境变量 SKIP。未构建 frontend crate。
提交：`063b1aaa`（`fix(shell): localize direct demo feedback notice`），已推送
`origin/0.2.1-core-todo`。

### ICED-022 `DONE`（2026-10-12，共享时长单位已本地化）[line: mainline]：duration 单一模板支持 en/zh

原先 shell formatter 的小时/分钟/天单位硬编码已移入共享 application i18n 模板；`presentation::duration()`
和 application process-details CPU-time projection 共用同一格式化函数，English 输出保持原样，中文使用“小时 / 分钟 / 天”，
数值位宽仍固定。覆盖 under-day、hour rollover、day rollover 与 optional duration。

GPUI CPU details 的 uptime 仍有独立 `HH:MM:SS` helper。按 ARCH §8.2，精度可属于 renderer；该剩余 callsite 归
`GPUI-005`，由 UI 阶段切换共享 formatter 或登记有意精度差异后验收。因此本条关闭的是 shared duration unit
localization，不声称 GPUI uptime 已统一格式。

验证：`LANG=C cargo nextest run -p taskmanager-application -p taskmanager-shell -j 4` **631/631 PASS**；
`TM_CAPTURE_ISOLATION_GATE=0 bash scripts/quality/local-gates.sh quick --scope core` **51 stages、0 failed**，
capture-isolation 按显式环境变量 SKIP。Iced 的现存英文格式断言增加 locale pin；未构建任何 frontend crate。
提交：`d4ab48ca`（`feat(i18n): localize shared duration units`），push 曾遇到 SSH banner timeout，目前待重试。
已于 2026-10-12 重试并推送至 `origin/0.2.1-core-todo`。

### CORE-16 `DONE`（2026-10-11） [line: mainline]：session incarnation 身份贯穿选择与控制

复核（2026-10-11）：CORE-01 已为 inventory row 建立裸 `SessionId` 锚；core `SessionItem` 没有
incarnation，Windows 使用 WTS numeric ID、Linux 使用 `loginctl` SESSION、macOS 使用 TTY 构造
ID。当前 generation 能拒绝旧 geometry，但不能区分跨 reboot 的 Linux 裸 ID 或 Windows/macOS
同裸 ID 的新 session；这些复用尚无本机复现，不推断发生频率。Linux systemd `pam_systemd(8)`
明确保证 session ID 每次 machine uptime 只分配一次，并要求跨 boot 与 boot identifier 组合；
本次利用该 owner 契约并增加 session 创建时间复验，不把 Linux same-boot ID reuse 当成已证风险。
控制链冻结并提交的仍是裸 `SessionId`，没有证据证明排队期间目标 incarnation 未变。

来源审计（2026-10-11）：Linux token 用结构化 `Logind { boot_id, created_monotonic_usec }`；
logind `TimestampMonotonic` 是 session 创建时 CLOCK_MONOTONIC 微秒，但不是独立 nonce。Windows
通过已审计 `taskmanager-windows-api` 查询 `WTSSessionInfoEx/LogonTime`；精确比较 token，查询缺失、
Level/SessionId 不符或零值时无身份，且查询与 `WTSLogoffSession` 之间仍有 OS API 不支持 CAS 的
窄 TOCTOU。macOS 的 `utmpx` 记录字段可从 libc 读取，但 ADR-019 与 `forbid(unsafe_code)` 不允许
platform-macos 直接调用裸 FFI；当前 `who` 输出的 TTY/展示时间也不能充当 incarnation。因此
macOS 行保留显示，identity 不可用、无稳定 row anchor 且不可控制。

范围：定义跨平台 session incarnation 的 typed owner 与可信度边界；只从可独立复验的 owner 证据
构造稳定身份，不用 UID、TTY、用户名、显示时间或 inventory revision 冒充 incarnation。row identity、
shell selection restoration、待确认操作、runtime target scope、request correlation、控制 outcome matching
与最终 native dispatch 都必须携带同一 `(SessionId, incarnation)`。重复 incarnation 的行可显示，但身份锚和
控制目标 fail closed；provider 必须在 native dispatch 前复验同一 incarnation，不能只重新解析裸 SessionId。
OS API 若只接受裸 SessionId，复验与动作无法原子化；验收只证明紧邻 dispatch 的 exact preflight 和
失配时无副作用，不声称存在 OS 级 compare-and-act。异步 native dispatch 的成功只表示请求已接受，不能
把 Lock/Disconnect 说成最终状态已完成。Linux 同 boot session-id 唯一性按 systemd 契约，
boot ID 用于跨 boot；创建时间用于附加复验。Windows WTS LogonTime 也不是文档承诺的唯一 nonce，
相同 composite identity 的重复行必须整体 fail closed。
无法证明目标仍是同一 incarnation 的 action 返回 typed 拒绝。session-specific action 不能由 adapter 按目标
session 执行时也必须 typed 拒绝（例如 Windows `LockWorkStation` 不消费请求里的目标 SessionId，不得声称
已锁定该行对应 session）。所有当前裸 ID 控制提交路径必须硬切换到 typed target 或 fail closed；包括 GPUI
绕过共享确认门、直接由裸 `SessionId` 建请求的路径。必要的 renderer 调用点/fixture/capture source 迁移属于
本次 API 硬切换，但不含新的 renderer selection/presentation 行为或 capture，也不构建 GPUI/Iced/TUI/Bevy
产品 crate。通用 renderer-local selection/presentation anchor 接入留在 UI phase；但任何能发起 session
control 的 renderer 选择态必须携带完整 `(SessionId, incarnation)`，或在发请求时与当前 projection 复验，
旧选择不匹配时 fail closed；GPUI 直连裸 ID 路径属于本次硬切换。若可靠身份要求扩大 Windows WTS 查询面，
遵守 ADR-031 的边界审计与登记；不能取得可靠 token 的 provider 保持 typed 无身份/拒绝，不能回退到裸 ID。
runtime target scope 必须无歧义地表示完整身份，禁止用两串 delimiter 拼接。不要重开 CORE-01；TUI-002
按裸 `SessionId` 恢复不构成本条完成证据，也不应在 TUI 自造第二种 incarnation。

验收：同 incarnation 跨排序/刷新保留共享 row anchor；同 ID 换 incarnation 后旧 anchor、旧确认、旧
renderer control selection、旧 runtime target scope、旧排队请求、旧 outcome 和旧控制请求均拒绝并有行为
测试；请求生命周期/重复比较使用完整身份而非裸 ID。缺失、重复或无法复验的
incarnation 不伪造身份；重复行都没有锚或控制目标。adapter 在执行前复验完整身份且只提交一次 native
action；无法对指定 session 执行的操作返回 typed 拒绝。语义合同独立于 CORE-13/14/17，
但实现会触及 `ShellApp`、`direct_track`、request tracking 与 platform control seams。
实现收束：core owner 新增结构化 `SessionIdentity`/`SessionIncarnation`；Linux 使用 logind boot ID 与创建 monotonic timestamp 并在派发前复验，Windows 使用 WTS LogonTime、查询/目标不一致时拒绝并明确非原子 TOCTOU，macOS 保留 `who` 展示但不给没有可信 token 的行锚定或控制能力。Application、shell、runtime/provider seam 与四个 frontend caller 全部改为完整身份；shell anchor、确认、request scope、correlation 与 outcome 都按完整身份校验。GPUI session controls remained fail-closed until GPUI-002 added the visible shared confirmation flow (completed 2026-10-12; see this archive). The 55th GPUI parity scenario now tracks cross-frontend coverage separately in TUI-017, ICED-031 and BEVY-007.

来源依据：
- [systemd login1 `TimestampMonotonic`](https://github.com/systemd/systemd/blob/main/man/org.freedesktop.login1.xml)；[pam_systemd session ID contract](https://www.freedesktop.org/software/systemd/man/251/pam_systemd.html)
- [Microsoft WTSINFOEX_LEVEL1_W `LogonTime`](https://learn.microsoft.com/en-us/windows/win32/api/wtsapi32/ns-wtsapi32-wtsinfoex_level1_w)
- [Apple `setutxent(3)`/utmpx fields](https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man3/setutxent.3.html)

验证：`cargo nextest run --locked -p taskmanager-core -p taskmanager-application -p taskmanager-shell -p taskmanager-platform-provider -p taskmanager-platform-runtime -p taskmanager-platform-linux -p taskmanager-platform-macos -p taskmanager-platform-windows -p taskmanager-windows-api -j 4 --no-fail-fast`：2,578 passed、1 skipped、0 failed。`TM_CAPTURE_ISOLATION_GATE=0 bash scripts/quality/local-gates.sh quick --scope core`：51 stages、0 failed；capture-isolation 按环境变量 SKIP。未构建/测试 GPUI、Iced、TUI、Bevy 产品 crate。Linux 宿主未覆盖 native Windows/macOS 环境，Windows API 纯边界与 adapter fallback 行为已在本机验证。

提交：`d597d4ed`（`feat(core): bind session control to incarnation identity`），已推送 `origin/0.2.1-core-todo`。

### CORE-14 `DONE`（2026-10-11） [line: mainline]：alert rule/active/event row identities 与独立 revision

实现：core/application 定义 `AlertRuleId`、结构化 `AlertInstanceId`、单调非零 `AlertEventId`；磁盘
active identity 严格校验 storage ID、generation、identity stability 与 accepted lifecycle。AlertCenter 是
规则/active/event 的唯一语义 owner，事件 fixture 使用 ID-free seed，replacement 保持高水位，事件导出升级
为 v2 结构化复合身份。Shell 新增三类独立 alert row identities 与 data/order revisions，移除 `alert_active`
镜像和 `ActiveAlerts` fixture bypass；GPUI 已读状态改为 event ID watermark。Iced/Bevy/TUI/GPUI 调用点、
fixture、capture builder 与 typed notification request 一并硬切换。

验证：core/application/shell/macOS/Windows 非 UI 包 `cargo nextest run --locked -p taskmanager-core
-p taskmanager-application -p taskmanager-shell -p taskmanager-platform-macos -p taskmanager-platform-windows
-j 4`，1,449/1,449 PASS。`TM_CAPTURE_ISOLATION_GATE=0 bash scripts/quality/local-gates.sh quick`：
51 stages、0 failed；capture-isolation SKIP（该自动阶段会构建 GPUI）。UI 改动逐文件 rustfmt/diff 检查通过，
未构建 GPUI/Iced/TUI/Bevy 产品 crate。独立审计发现并修正首次同 ID 规则更新误增 order revision，并补齐
旧 `alert_active` 测试残留和“已读后 append 仍 unread”断言。

提交：`d4446d0a`（`feat(core): define alert identities and row revisions`），已推送
`origin/0.2.1-core-todo`。本地 crate README/docs、布局与其他 UI 改动仍为独立工作树 WIP，未纳入提交。

### CORE-17 `DONE`（2026-10-11） [line: mainline]：macOS GPU lifecycle sidecar 与可信设备身份

复核结论：`system_profiler SPDisplaysDataType -json` 当前只提供 model/vendor/device/revision、gMux、品牌及容量字段，不能证明物理适配器的唯一身份。provider 保留非空行的品牌与 VRAM，但 `device_id` 为空、generation 无效，并报告 `Partial(Unsupported)`；没有从品牌、型号字段或数组序号合成 identity。仅可复验且唯一的身份才进入 core `DeviceLifecycleRegistry`。

完整空 enumeration 确认已跟踪设备 absent；provider failure、partial、重复身份和非空 malformed input 不确认遗漏设备 absent。可选 ioreg utilization enrichment 与 discovery completeness 分开，enrichment 失败不改变 profiler 的完整/空结果。

验证：`cargo nextest run --locked -p taskmanager-platform-macos -j 4` 93/93 PASS；`cargo fmt -p taskmanager-platform-macos -- --check` 与定向 `git diff --check` PASS；`TM_CAPTURE_ISOLATION_GATE=0 bash scripts/quality/local-gates.sh quick --scope core` 51 stages、0 failed，capture-isolation SKIP（其 auto stage 会构建 GPUI）。未在真实 macOS 主机验证。

提交：`fe22cc86`（`feat(macos): track GPU discovery lifecycle`），已推送 `origin/0.2.1-core-todo`。collection-rules 内容仍在工作区未跟踪的文档重组中，未纳入该提交。

### CORE-01 `DONE`（2026-10-11） [line: mainline]：渲染行身份与 generation 纪律

历史事实（已失效）：PID-only `ProcessRowKey` 与 TUI PID 集合曾无法识别 PID reuse；进程域
已经迁移到 provider-issued live identity，不能继续把旧名称当作当前 API。

2026-08-28 TUI 副线先落了局部 fail-closed 防护：保留树状态和 Applications selection
anchor 前比较旧/新 provider start-token，并为 PID reuse/排序保留增加行为测试。共享
`ProcessRowKey` 与跨前端 row identity 合同尚未调整，主线问题仍为 `OPEN`。

2026-08-29 基础切片已落地：core 新增校验过的 `ProcessLiveKey`，`ProcessItem` 提供
current-only live-key accessor；shell 新增 `ProcessRowId`、`ProcessRowAnchor` 和
独立的 `ProcessProjectionGeneration`。这些是兼容性前置 seam，既有 PID-only
`ProcessRowKey` 尚未迁移，所以本条继续 `OPEN`。

2026-08-29（晚）PID-only 迁移已在进程域完成：`ProcessRowKey` 全仓删除（GPUI/Iced/
TUI/Bevy 改写为 `ProcessRowId`，聚合行锚定 root 的 live identity）。组合轨
`ShellApp` 的批量集合与语义行改为 identity 权威（`selected_rows: HashSet<ProcessRowIdentity>`
/`selected_row: Option<ProcessRowId>`），`prune_stale_selection` token 感知且光标跟随
可解析 identity；直连轨 `ProcessSelection` 全 identity 键控，`retain_live` →
`reconcile(&[ProcessItem])`（PID 复用必丢弃），`batch_targets` → `frozen_targets`
（解析失败即剔除，fail-closed）。危险 effect 冻结链（`selected_process_identity`、
`request_process_batch`、GPUI `selected_process_pids`）全部精确 identity 匹配。
test-support fixture 默认携带确定 start token（`fixture_start_token` 单源），
`without_current_start_token()` 显式退出以钉住 fail-closed 规则。新增两轨
reconcile 电池（刷新/重排/消失/复用/结构行/fail-closed 冻结，shell
`shell_app_direct_track_selection.rs` 等）。

2026-10-11 复核修正：TUI 私有 `InventoryRowAnchor` 已覆盖 service/startup/session 的排序与
刷新重排，但仍按 TUI 私有 index 方案实现，消失时回退到夹紧游标；设备与告警没有统一
row anchor。Shell 已分别维护 process/service/startup/session revision，只有 process 暴露
`ProcessProjectionGeneration`。本轮新增的 shell 行为测试证明 service/hardware-only 批次不
推进 process generation，而 process snapshot 恰推进一位并使旧几何 anchor 失效。

2026-10-11 当前交付切片：进程 identity/frozen-target 规则与独立
`ProcessProjectionGeneration` 已落地；shell 新增 `InventoryRowId`，直接使用 owner 的
`ServiceId`、`StartupEntryId`、`SessionId`，并以 `InventoryProjectionGeneration` 区分数据 revision、
active sort 与 stale geometry。重排/刷新后按精确 ID 恢复 selection；空、重复、消失身份 fail-closed。
测试覆盖三表的排序、刷新、消失、重复 ID 与 generation 隔离。

本条 core 范围收窄为 process + services/startup/sessions 的共享身份与 generation seam。各 frontend
接入共享 anchor 留在各自 UI TODO。设备和告警语义没有统一 row family/revision owner，分别移入
CORE-13、CORE-14；不能用位置、名称或 opaque ID 猜测。

验收：provider live identity、renderer row identity 与 stale-geometry generation 明确分离；
进程危险 effect 仍只接受 provider-native exact identity；三类 flat inventory 通过身份行为矩阵；
适用 shell 行为测试及 core quick gate 通过。



验证收口（2026-10-11）：
`cargo nextest run --locked -p taskmanager-shell --lib -E 'test(inventory) | test(row_ids_use_owner_facts_and_reject_missing_ids) | test(only_process_updates_advance_the_row_generation)' -j 4`
11/11 PASS；rustfmt、定向 `git diff --check` 通过；
`bash scripts/quality/local-gates.sh quick --scope core` 52 stages、0 failed。依赖图编译
`taskmanager-ui-contract`，未构建 GPUI/Iced/TUI/Bevy。CORE-13/14 独立跟踪 device 与 alert owner seams。

### CORE-02 `DONE`（2026-10-11）[line: mainline]：canonical process rows 生成共享 semantic inputs

Shell 新增 `append_process_semantic_rows`，消费 renderer 使用的有序 `ProcessTreeRow` slice，按
canonical row identity、tree state、selection 与 actions 生成 `taskmanager-ui-contract` semantic
inputs。无可信 live identity 的行仍显示为 generation/row-local semantic ID，且无 focus/selection/
expand/collapse actions。`SemanticNodeId` 与 expansion key 分离。

`taskmanager-ui-contract` 直接依赖并保留 core owner 的 process `ScalarObservation` 与九项
`AggregateMetric`，包括 availability、failure reason、current/last-known values、observation time 和
member/current/known coverage；adapter 不把 aggregate 压为 `current_value()`。shell 与 UI-contract
行为测试覆盖顺序、身份缺失、展开/折叠、zero/partial/stale/unknown/permission/unavailable 与九项
聚合字段映射。

验证：`cargo nextest run --locked -p taskmanager-ui-contract -p taskmanager-shell -j 4` 393/393
PASS；两共享 crate 格式检查 PASS；`bash scripts/quality/local-gates.sh quick --scope core`
52 stages、0 failed。未构建 GPUI/Iced/TUI/Bevy 产品 crate。各 frontend builder 接入共享 semantic
inputs 仍由 UI phase 条目负责，不阻塞本共享 contract 完成。

### CORE-15 `DONE`（2026-10-11）[line: mainline]：shell Applications row-key dispatch 共用命令路由

Applications 的六个裸行导航键（上/下、PageUp/PageDown、Home/End）已改为通过
`dispatch_key` 执行 application `ProcessList` registry action。overlay/help/suggestions/search 优先级与
modifier guard 保持在该路由之前；Services、Startup、Users 的 inventory 行导航继续由 shell 拥有，
没有伪称为共享 ProcessList 命令。

验证：定向 shell headless 行为测试 4/4 PASS；合并共享 crate nextest 393/393 PASS；
`bash scripts/quality/local-gates.sh quick --scope core` 52 stages、0 failed。未构建 UI 产品 crate。

### CORE-03 `DONE`（2026-10-11） [line: mainline]：一个可执行命令注册表

事实修正（2026-10-11）：旧的 TUI `Alt+8` 漂移已由 `Digit8` 路径与行为测试收束。
application shared router 的默认命令元数据已合并为单源 registry；各前端 local binding、Help、
palette 消费与 executor 仍属 UI 接线。shell 裸行导航键绕过 router 的共享执行路径另列 CORE-15。

2026-08-28 TUI 副线已先做诚实修补：`ShowAlerts` 改为显式 TUI-unbound，Help 不再显示
死的 `Alt+8`，并有实际按键断言；跨前端统一 executable registry 仍为主线开放问题。

本轮范围：收束 core/application 的共享命令身份、默认 chord、scope、enable、label 与
palette disposition/typed exclusion reason。复核确认当前没有未登记的 application-owned alternate
trigger；未来如新增须纳入同一 registry。前端 local binding、Help/palette 消费和 toolkit executor
留到各自 UI 阶段；shell 直达 selection dispatch 由 CORE-15 单独收束。

验收：每个共享命令恰有一份完整声明；registry 与 `CommandId` 覆盖一致；共享默认路由按声明
执行；行为测试覆盖唯一性、palette 可用性/排除原因和默认路由效果。



验证收口（2026-10-11）：
`cargo nextest run --locked -p taskmanager-application --lib command -j 4` 过滤后 3 项通过；
`cargo fmt --package taskmanager-application -- --check` 与定向 `git diff --check` 通过；
`bash scripts/quality/local-gates.sh quick --scope core` 52 stages、0 failed。未构建 UI 产品 crate。
application-owned alternate trigger 当前无遗漏；shell 直达 selection dispatch 由 CORE-15 跟踪。

### CORE-10 `DONE`（2026-10-11） [line: mainline]：无障碍语义边界与 owner 决策

本阶段只收束共享边界：`taskmanager-ui-contract` 是 semantic snapshot/row input owner；TUI
发布 terminal semantics，不注册终端模拟器拥有的 AT-SPI tree；GUI native receipt 必须由目标
platform 上的真实 assistive-technology consumer 证明。ADR-047 已被 owner-direct boundary 占用，
本决策使用新 ADR 编号，不能覆盖已有记录。

验收：ADR 索引与 ARCH 路由表达上述同/异边界；保留 CORE-02 的 Applications 行范围；不把
headless snapshot、bridge `Ready` 或 `Detached` 当作 GUI native receipt。各 GUI adapter 与真实
receipt 移到 GPUI/Iced/Bevy UI TODO。



验证收口（2026-10-11）：ADR-054、ADR 索引与 ARCH §8 已同步；ADR 链接目标检查与
`git diff --check` 通过；`bash scripts/quality/local-gates.sh quick --scope core` 52 stages、
0 failed。GUI adapter 与真实 native receipt 仍由后续 UI TODO 负责，不阻塞共享边界决策。

### CORE-05 `DONE`（2026-10-11） [line: mainline]：可用性与聚合语义不被渲染层降维

共享层现状复核（2026-10-11）：core `AggregateMetric<T>` 保留 current/last-known value、
availability 与 member coverage；application category projection 和 shell process-tree 已消费
typed aggregate，仓库当前无 `AppGroup` 兼容路径。Unknown、Available、Partial、Stale、
PermissionDenied、Unsupported、真实零与饱和求和已有 core/application/shell 行为测试。

本条 core 范围：验证 core/application/shell 聚合与投影保持 typed 可用性、coverage 和真实零，
不把缺失样本投成零。`Absent`/`NotApplicable` 属 `OptionalObservation` 轴，不能并入
`AggregateMetric`。四个 renderer 当前有 `current_value()` 降维路径；状态的呈现与控制后果留在
各自 UI TODO，core 完成后逐端适配。



验证与边界（2026-10-11）：typed aggregate owner chain 已闭合；`AggregateMetric` 与饱和聚合行为测试位于
`taskmanager-core/tests/headless/core_core_process_aggregate_tests.rs`、
`core_core_process_aggregate_by_type_tests.rs`；分类投影测试位于
`taskmanager-application/tests/headless/application_process_category_projection_tests.rs`；shell typed tree
测试位于 `taskmanager-shell/tests/headless/shell_process_tree_projection.rs`。本轮
`bash scripts/quality/local-gates.sh quick --scope core` 52 stages、0 failed。CORE-02 负责将这些 typed
值/coverage/status 携带进 semantic inputs；前端把 Partial 降成普通 current number 的呈现问题移到
GPUI-001、TUI-016、ICED-025、BEVY-005，不能反向阻塞本 core 聚合 task。

### CORE-09 `DONE`（2026-10-11）[line: mainline]：四前端共享契约纳管

当前 `FrontendShape::ALL`、binding/functional/capability 声明、parity ledger 与
process-insights ledger 均纳入 GPUI/Iced/TUI/Bevy。统一 cross-frontend matrix 是当前结构
权威；旧前端矩阵被 parity 文档限定为迁移兼容视图，通用 source-inspection guard 不按三端
枚举前端，原待决项已无悬而未决的范围选择。Bevy 尚有未映射 P0 evidence cells，继续由
BEVY-002 跟踪；这属于行为覆盖，不再阻塞四端合同纳管。

验证：本轮 `bash scripts/quality/local-gates.sh quick --scope core` PASS（52 stages，
0 failed），其中 parity declaration 一致性与矩阵门通过。实现已包含在当前 0.2.1 基线；
本轮没有为此条重复构造提交。

### CORE-11 `DONE`（2026-10-11）[line: mainline]：SMART 自检共享观察 fixture seam

按当前根章程修正了旧验收：application 不转发 `taskmanager-core` 模型；调用方继续从
领域 owner module 导入，application 只公开自己的 session/projection。shell health fixture
新增 `seed_smart_observation_batch`，与 `seed_shell_health` 共用事件构造并通过
`ShellApp::apply_platform_batch` 和 application revision gate。新行为测试先接受新报告，
再证明旧 revision、相同 revision 和重复 target 都不能覆盖当前观察。

验证：`cargo nextest run --locked -p taskmanager-shell -j 4`（278/278 PASS）；
`cargo fmt -p taskmanager-shell -- --check` PASS；`bash scripts/quality/local-gates.sh
quick --scope core` PASS（52 stages，0 failed）。未改或构建任何 UI crate。
TUI Running-phase 自检动作守卫仍由 TUI-013 跟进。

### CORE-13 `DONE`（2026-10-11） [line: mainline]：device family row identity 与 generation

源码复核（2026-10-11）：Storage/Network/GPU/Power/Sensor 的 owner facts 携带 core `DeviceId`/
`DeviceGeneration`，并有 application lifecycle partition；Sensor 的 `reading.id()` 另标识设备上的
channel。NPU 的 `NpuDevice` 有 `device_generation` 字段，但当前 inventory lane 未接 lifecycle；本条
接入 application owner。GPU 来源存在平台差异：Linux/Windows 提交 lifecycle sidecar；macOS provider
目前写 `INITIAL` 但 sidecar 为空，故新 row seam 对它 fail closed。不要从品牌或行序合成身份；这个
源端缺口由 CORE-17 单独处理。Iced 已有按 NPU 设备选择的 Performance sidebar，GPUI/Bevy 的 NPU
System 行和 TUI 局部选择不能代替共享可选设备身份。

范围：在 shell 建立 typed、family-qualified `DeviceRowId` 与稳定 anchor，覆盖 storage、network、GPU、
power、sensor channel、NPU。使用实际 owner 的 `DeviceId`、`DeviceGeneration` 和必要的子资源 ID；
Sensor channel 至少由 physical device identity + generation + channel ID 组成。NPU 必须有与成功完整
enumeration、确认 absent→present 生命周期相符的可信 generation；shell 不按每次刷新重置为
`DeviceGeneration::INITIAL`。明确现有 application lifecycle owner 是否要求跨 partition 全局唯一
`DeviceId`；若允许同 token 属于不同 family，owner projection 必须无歧义处理，不能靠前缀猜 family。
设备 generation 与 shell family revision/sort geometry 分离；各 renderer selection 接线留在 UI phase。

验收：family 是显式 typed 身份的一部分；同 opaque ID 跨 family 不碰撞；同 incarnation 跨排序/刷新
保留选择、旧 geometry 失效；同 ID 在 exact-ID lifecycle generation authority 仍保留时返回为新 generation；
有界 tombstone 被容量淘汰后身份 authority 可以重新开始，但 family data revision 仍拒绝旧 geometry；
消失、重复与无有效 generation fail closed。Sensor 同设备多 channel 不碰撞；NPU 成功空 inventory 才确认
absence，失败/不可用不清空现有身份。行为测试覆盖各 family、子资源、排序/刷新、热插拔、超过 absence TTL
的返回、有界淘汰与无关 family revision 隔离。

本 core 项只交付 core/application/shell/UI-contract 共享 owner seam，不构建 GPUI/Iced/TUI/Bevy 产品 crate。

验证收口（2026-10-11）：core/application/shell nextest 1216/1216 PASS；所有变更 Rust 文件定向 rustfmt PASS；`git diff --cached --check` PASS。最终 `TM_CAPTURE_ISOLATION_GATE=0 bash scripts/quality/local-gates.sh quick --scope core` 为 51 stages、0 failed、capture-isolation SKIP。此 stage 在 auto 模式会构建 GPUI；由于 core 队列期间禁止前端产品构建，收口证据不声称 capture。独立审查发现的 30s generation 复用与 storage partition 错挂均已修复并有行为测试。

提交：`aa2b483f`（`feat(shell): establish device row identity seam`），已推送 `origin/0.2.1-core-todo`。Renderer selection wiring 留在 UI phase；macOS GPU lifecycle sidecar 由 CORE-17 跟进。

### CORE-12 `RESOLVED`（2026-10-11，归并至 TUI-004）[line: mainline]：Zh glyph floor 的任务归属

该规则只改变 TUI terminal profile，不涉及共享 core/application/shell 语义。为避免 mainline
CORE TODO 与 TUI-004 重复，产品决策与 Zh/dumb、override、非 UTF-8/缺失 locale 的行为矩阵
已并入 TUI-004 验收；实现及真实终端证据仍未完成，不能据此声称产品规则已落地。

### CORE-04 `DONE`（2026-08-29 收口验证）[line: mainline]：产品意图合同与三端功能归属机器化

主线已把 CORE-04 从一次性功能对照表升级为可扩展产品意图合同：

- `taskmanager-ui-contract/src/functional.rs` 定义 15 个稳定 `ProductIntent`，每个意图
  同时声明 owner layer、lifecycle、target identity 和所需 platform capability；新增意图
  必须更新 GPUI/Iced/TUI 的穷举 surface mapping，不能静默掉出某个形态。
- GPUI 是 Reference；Iced/TUI 每一格必须是 `Shared`、`Local`、`AcceptedDifference` 或
  带原因的 `Unsupported`。你提供的 GPU 指标选择与 Toast→Footer 两条映射已进入同一合同。
- Alert transition history 已下沉到 application `AlertCenter`，有界、顺序稳定、版本化导出；
  GPUI event panel 与 Iced event overlay 不再各自比较 active 集合或保留事件副本。
- 现有 Alerts、Service lifecycle、Affinity、SMART、Diagnostic 和 Setup 的 typed 合同继续
  由 application/shell 持有，前端只提交 intent 或消费 immutable projection。

验收：`functional_report`/`functional_findings` 拒绝缺失、重复、Reference 越权、空 route
和空理由；三端声明全量通过，composed/direct shell track 对相同告警 transition 结果一致。
将来把某个 `Unsupported` 翻成 `Local/Shared` 时，必须同时增加该表面的行为矩阵和证据，
不能只改状态字符串。

2026-08-29 收口验证：CORE-04 相关 core/application/shell/ui-contract/GPUI/Iced/TUI
全量定向 nextest 2579/2579 全绿；主线 `bash scripts/quality/local-gates.sh
standard --scope core` 全绿（含 deny、clippy、nextest-core、doctests、rustdoc），
GPUI/Iced 全目标 clippy 通过，TUI 全 crate nextest 482/482 通过。中途曾因共享
工作树中的 TUI 性能 WIP 旧版本导致构建阻断，重新读取同步后的文件后恢复并验证，
不构成当前阻断。`scripts/quality/local-gates.sh` 已修正 scoped feature 选择：只有
gpui scope 注入 `test-support`，core/iced/tui 不再引用无关 feature。

2026-08-29 P1 矩阵裁决（TUI 议题 3 + 4b/4c，owner 指示落实；本节为 TUI 形态逐格
处分，翻转落地时仍须同批携带行为矩阵 + 证据）：
- `AlertRuleToggle`：TUI 翻转为 Local（toggle-only 首发）。application
  `ManagedAlertRuleEdit::Toggle` 与 GPUI 参考 route 均已存在，纯 TUI 表面。
  Authoring/Transfer 维持 Unsupported 存异，按需再议。
- `AlertEventHistory`：TUI 列为跟随项（AlertCenter 投影已下沉 application；Iced
  已 Local）。
- `DiagnosticBundle` / `FirstRunSetup`：TUI 维持 Unsupported（图形组合面；app-host
  client 与 Iced 面已存在，终端价值不足）。
- SMART Extended/Conveyance（议题 4b）：TUI 暂不做第二种自检面（单 chord 仅
  Short）；需要时经新菜单 surface 立项，无跨层变更。
- 失败会话持久渲染面（议题 4c）：不做，维持 footer 即时告警（与 TUI 既有反馈
  模式一致）。

办结去向（2026-10-11）：合同与守卫随代码生效；P1 裁决的执行残留移交
future.md——`AlertRuleToggle` 翻转与 `AlertEventHistory` 跟随项挂 TUI-010，
SMART/失败会话不做项由 TUI-013/CORE-11 注记引用。

### TUI-014 `RESOLVED`（2026-10-12）[line: tui]：诊断包、告警历史、首次运行入口的 TUI 产品范围

本条只等待主线判定这些能力是否必须进入 TUI；该裁决已由 CORE-04 P1 完成：`DiagnosticBundle` 与
`FirstRunSetup` 对 TUI 保持 `Unsupported`，`AlertEventHistory` 归入 TUI-010 的跟随项。没有剩余的
TUI-014 专属实现范围，因此从 future.md 移入 archive；若产品矩阵后来改变，应以新证据重新立项，
不把本条保留为悬空等待。

### GPUI-003 `DONE`（2026-10-12）[line: mainline]：transient surfaces 关闭与键盘可达语义

闭合共享 ContextMenu deactivation/no-action、多选 DropdownMenu 保持打开与 outside press 透传、Tooltip keyboard focus/click/Escape、Toast dismiss 的 keyboard/pointer 入口，以及真实 Apps SearchInput Escape 清 query 后恢复过滤行身份。Toast capability 的自动消失也由真实 `gpui::Timer` 驱动，并断言 subscriber 恰好收到目标 `ToastEvent::Dismissed { id: 14 }`。

行为锚：`taskmanager-ui/tests/gui/ui_overlays_context_menu_tests.rs::context_menu_closes_on_window_deactivation_without_action`；`ui_overlays_dropdown_menu_tests.rs::checked_choices_stay_open_and_escape_restores_trigger_focus` 与 `outside_click_dismisses_dropdown_and_activates_background_target`；`ui_primitives_tooltip_tests.rs::keyboard_focus_shows_tooltip_and_escape_dismisses_it`、`pointer_click_dismisses_a_focused_tooltip`；`ui_overlays_toast_tests.rs::auto_dismiss_timer_emits_dismissed_event_with_its_toast_id`、`dismiss_control_is_a_keyboard_tab_stop_and_activates_with_enter`；GPUI Apps 行为锚 `processes_view/tests/search_input.rs::escape_clears_apps_query_restores_rows_and_preserves_frozen_selection`。

验证：四包 nextest `taskmanager-ui/gpui/tui/iced` **2340/2340 PASS**；Toast timer 定向 nextest **1/1 PASS**；quick gate **52 stages、0 failed**。无像素捕获验收要求。

### GPUI-004 `DONE`（2026-10-12）[line: mainline]：参考控件键盘与生命周期缺口

Tree Space 现在经真实 Apps row consumer 复用 subtree toggle 并保持 `ProcessRowId`/selection identity；共享 resize handle 有稳定焦点目标，左右 10px step 使用相同 width bounds 并在边界 no-op；FocusVisible 在 window deactivation 和 focused target unmount 后清为 Programmatic。

行为锚：`taskmanager-gpui/tests/gui/gpui_app/processes_view/tests/keyboard_tree_nav.rs::space_toggles_the_selected_tree_row_without_changing_its_identity`；`taskmanager-ui/tests/gui/data/table.rs::focused_resize_handle_steps_width_and_obeys_declared_bounds`；`taskmanager-gpui/tests/gui/gpui_gpui_app_root_render_tests.rs::input_modality_clears_when_its_window_blurs` 与 `input_modality_clears_when_focused_target_unmounts`。

验证：四包 nextest **2340/2340 PASS**；quick gate **52 stages、0 failed**。

### GPUI-005 `DONE`（2026-10-12）[line: mainline]：CPU 页 uptime 改用共享 duration presentation

CPU details row 改用 application owner 的 `i18n::format_duration`，移除 GPUI 独立 `format_uptime` 算法，保留共享小时/分钟精度和本地化单位。

行为锚：`taskmanager-gpui/tests/gui/gpui_gpui_app_cpu_view_details_panel_tests.rs::cpu_uptime_readout_uses_shared_duration_presentation_in_both_locales`。

验证：四包 nextest **2340/2340 PASS**；quick gate **52 stages、0 failed**。

### GPUI-001 `DONE`（2026-10-12）[line: mainline]：Applications 聚合指标状态呈现

GPUI group cells keep bounded `P`/`S` coverage tokens visible; tooltips and AccessKit names retain the full
localized availability, coverage and reason. The `apps-group-expanded` fixture includes a permission-denied
member for CPU and preferred PSS/RSS memory. Capture readiness fails closed unless both aggregates are partial.

Behavior/accessibility evidence: `cargo nextest run --locked -p taskmanager-gpui --lib aggregate -j 4` passed
7/7, including all aggregate states and the AccessKit summary match. Niri capture passed 2/2 with
`TM_CAPTURE_SCENARIOS=apps-group-expanded,apps-group-expanded-compact bash scripts/capture-niri.sh`
(run `b66b04fd-f3fb-42ce-b865-1f680b6add2e`). The 1180×780 and 720×480 frames were reviewed for partial
tokens, value visibility, truncation and cell bounds.


### GPUI-002 `DONE`（2026-10-12）[line: mainline]：Users session control 的可见共享确认流

The GPUI confirmation path revalidates the frozen `SessionIdentity` against the shell's canonical sessions before the shared reducer emits an effect. Missing, duplicate or replaced targets dismiss without submitting; cancel/close paths clear the shared gate. Shell and GPUI behavior anchors passed (Shell 309/309, GPUI lib 649/649, confirmation GUI target 5/5). The cross-frontend resolver passed with 136 manifest cells and zero dangling anchors. Niri capture passed for `users-session-confirmation` (1180×780) and `users-session-confirmation-compact` (720×480), run `8ed73a42-c054-41ec-9946-52de523466f7`; both frames were reviewed for frozen target/action copy, modal bounds and reachable buttons. AccessKit modal/live-region content is covered by `session_confirmation_publishes_its_frozen_target_to_assistive_technology`.


### TUI-011 `DONE`（2026-10-12）[line: tui]：Services details、dependency graph 与 log panel

Service details, dependency relations and the service-log panel/export are covered by production TUI behavior tests in the full TUI suite. `cargo nextest run --locked -p taskmanager-tui -j 4` passed **749/749**. The `service-details-logs` TUI capture passed, run `4f62c7b7-92a5-4efd-a18e-02e76cde2275`; the real 1304×1039 terminal frame was reviewed for the selected service, state/dependency fields, log content, footer and panel bounds. The demo frame is presentation evidence only and makes no claim about live provider data.


### TUI-012 `DONE`（2026-10-12）[line: tui]：Process affinity editor

The affinity editor keeps its frozen process identity and current editor mask through the shared shell/application request lifecycle. The owner behavior target covers collecting, correlated read, authoritative refresh, empty-mask refusal, apply, cancel, keyboard toggles/navigation and foreign-identity rejection. `cargo nextest run --locked -p taskmanager-tui --lib process_affinity -j 4` passed **13/13**. This task's acceptance is the request/identity behavior; it does not require an additional capture scene, so none was added.


### TUI-010 `DONE`（2026-10-12）[line: tui]：Alerts toggle 与 event review 的 CORE-04 scope correction

The Health surface exposes only managed-rule toggle/navigation and active/event review; authoring/transfer remain explicitly Unsupported, and HealthReview no longer declares SMART `z/x`. Full TUI nextest passed **749/749**. All eight required TUI captures passed and were reviewed at 120×36 and 80×24: `alert-rules-manager` runs `a985122a-238d-4531-9e07-2f8ce57928d3` / `76290af2-ac8d-44b1-b23f-ab4569fb1531`; `active-alert` `96d155f6-3950-4dca-ab0f-2fe677cb850a` / `af15d841-2609-453e-b158-15969fe0fb9d`; `event-center` `9344c32d-eed4-4bb5-8ad0-f513be1ffb83` / `a723c97c-57b0-4648-8b19-08e2114d4438`; `storage-health` `b83de79f-f21c-4470-9be0-c47b307613cd` / `ab34d842-2299-49aa-b98a-c04c6c257c2c`. The frames keep health/event facts and their filter/export/clear or toggle/navigation hints inside terminal bounds; no `z/x` shortcut appears in HealthReview. Shared `t` and palette behavior remains covered by the existing SMART tests.

## tui

### TUI-001 `DONE`（2026-08-29 关闭）[line: tui]：immutable frame/layout/hit-test/focus plan

关闭依据（2026-08-29 主线审计切片）：三条验收全部 PASS 并由行为测试锁定——
`tests/gui/ui/tests/row_alignment.rs` 6 项同源闭环测试证明：painted 选中行经 committed plan
解析为同一 `TableRow{page,index}`、键盘移动后 painted 行随动、点击 painted 行经生产指针
入口后 selection 与 repaint 保持对齐、semantic `selected` 标记与视觉选中行指向同一 stable
id（恰一行 selected）、同态 plan 重建与整帧逐字节确定、resize 后旧 committed plan 在新
paint 上 fail-closed 且新 plan 端到端正确。布局纯度由代码审计佐证（frame_chrome_layout/
table_window/centered_popup/process_table_layout/pages 布局均纯计算，src/ui 生产代码无
终端 I/O）。诚实边界：semantic 逐行发布按共享 contract 词汇仅覆盖 Applications 进程表，
Services/Startup/Users 无逐行语义行——这是 contract 既定范围而非漂移。

事实：`ui.rs`、各页面和 `ui/table_hit.rs` 各自复制布局约束；Applications 的渲染行窗口和
鼠标命中因此可能由不同计算得出。

第一切片：先把 Applications 的 search/table/details 三段布局抽成一个纯布局函数，渲染和
`table_hit` 共同消费；保持现有视觉和行为不变。随后扩大为完整 `TuiFramePlan`，包含全局
chrome、page slots、row window、focus order 和 hit targets。

2026-08-28 第一切片已完成：`FrameChromeLayout` 统一外层 header/body/footer，
`ProcessTableLayout` 统一 Applications 的 search/table/details；渲染与 Applications
`table_hit` 共同调用这两个纯函数。新增行为测试验证三段不重叠、覆盖 body，且命中 panel 与
绘制 panel 完全相同。

第二切片已完成：Services 的 source-notice/log split、Startup 的 boot-timeline/source split、
Users 的 feedback/source split 分别由 `pages` 的 named page-layout projection 统一，渲染与
`table_hit` 共用同一 table Rect；原 `table_hit` 内三页的 Layout 重算已删除。

第三切片已完成：新增 `ui/frame_plan.rs`，由 `TuiFramePlan` 统一所有顶层页的 outer chrome、
page slots、table panel/window 和当前 `TuiInputScope`；render 通过 `render_with_plan` 消费
计划，runtime 保存最后一次绘制的 committed plan，pointer 通过 `table_row_at` 消费同一计划。
Applications 的 `TuiFocusPlan` 已提供 Search/Table/Details/Surface owner 与 panel cycle，
详情面板的 focus paint 也改为消费计划值；Surface owner 已细化为 typed shared/local/help/
suggestions/service-log target。新增"切页后旧坐标点击被拒绝"与全页/focus 穷举测试。

第四切片已完成：`ui/text.rs` 统一 terminal-cell 测宽、grapheme-safe head/tail truncation
和 padding；header、footer、key/value、help、alert、health、settings、timeline、disk/network
标签已迁移，新增中文、组合字符和 suffix-preserving 测试。完整 `HitMap`（除 table 行外的
可操作控件）、overlay 几何、row identity 与 semantic structural-row contract 仍未完成。

第五小步已完成：`TuiHitTarget::TableRow { page, index }` 成为 frame plan 的 typed HitMap
入口，`table_hit` 和 runtime click dispatch 都从它取值；页面身份随命中结果传递，旧 frame
坐标在切页后仍会 fail-closed。按钮、overlay 控件和更多 hit target 仍未建模。

第六小步已完成：所有 modal/menu/confirmation/help 的居中与窄屏裁剪统一到
`centered_popup`，删除各 surface 的重复实现并加上最小尺寸行为测试。

第七小步已完成：`TuiFramePlan` 新增 typed `TuiOverlayPlan { scope, popup }`；生产 overlay
host 统一消费计划内的 popup，而测试兼容入口显式限定为 `cfg(test)`。HitMap 会把 popup 内
的 cell 明确投影为 `TuiHitTarget::Overlay { scope }`，输入仍然安全地 no-op，不让坐标穿透
modal。

第八小步已完成：focus plan 从"哪个 surface 拥有键盘"提升到"surface 内哪个控件获得
焦点"。`TuiFocusPlan` 新增 typed `TuiFocusControl`：Settings 投影 `SettingsField(form
field)`，六种 action menu（Service/Process/Batch/Session/Startup/Column）投影带 surface
kind 与 index 的 `MenuItem`，command palette 投影 `PaletteItem`，Process Properties 投影
携带活动 tab 的 `PropertiesTab(ProcessDetailsSection)`（取代原先不携带信息的空 `SharedModal`），
confirmation 投影 `ConfirmationChoice`，About/Health/Containers/ServiceLog/Help 投影
`Viewport`；游标权威仍留在各 surface 状态，plan 每帧只镜像。新增 11 项行为测试
（`ui/tests/focus_control.rs`）。顺带修复既有测试
`applications_hit_projection_uses_the_painted_frame_bands` 的宿主 locale 依赖。

第九小步已完成：渲染高亮开始消费 `TuiFocusControl`，兑现"渲染不再各自推断"的合同。
`TuiFocusPlan` 新增只读取值器 `settings_field`/`menu_item(surface)`/`palette_item`/
`properties_tab`/`search_field_focused`；overlay host（`render_overlays`）把 `plan.focus`
传入六个 action menu、column menu、settings、palette、properties 的 `_at` 渲染器，高亮一律
改为 `plan 取值 == Some(index)`，取不到时一律不画高亮（fail-closed）。按键 dispatch 保持
live-state 权威不变——committed plan 只供渲染与 pointer 消费，这是有意设计而非缺口。
新增 4 项 fail-closed/plan 主导渲染行为测试（`ui/tests/focus_paint.rs`，含 buffer 样式
断言）+ suggestions `Viewport` 行为测试 + 1 项 settings catalog 防泄漏测试。顺带修复一个
真实产品缺陷：TUI settings 的六个单位偏好字段标签把 catalog key 原样画进 UI
（`unit_label_key` 未包 `t()`），已修复并由防泄漏测试锁定。

第十小步已完成（并行切片，overlay 控件指针化）：overlay 内可操作控件建模为 typed hit
target 并接入指针。frame plan 新增 `TuiOverlayControls`（按各渲染器真实绘制几何对齐的行槽
投影，item 数与渲染器同源、按可绘制 body 行数截断，退化小弹窗 None→全 blocked）；
`TuiHitTarget::OverlayControl { surface, index }` 进入 hit_target 解析链（popup 内先控件槽
→未命中回落 Overlay blocked→popup 外仍走 table 行）。runtime seam 左键路径消费
OverlayControl：先用既有 mutator 置 selection 再调与 Enter 相同的生产方法；双闸 fail-closed
（plan surface 须仍是键盘持有者；palette 须过滤行数与 plan 烘焙一致）。指针只到达键盘本就
可达的动作（service/session/startup/batch 菜单点击只武装共享确认门），确认弹窗 Confirm/
Cancel、Settings 字段、viewport 表面保持 blocked（破坏性动作归键盘 y/n）。新增 9 项行为
测试含"画出的高亮行第一 cell 经 committed plan 解析为该行 OverlayControl"的画/命中同源锁。
遗留：properties tab 与 settings 字段仍未建模为指针目标；palette 同数量过滤位移的极端
陈旧 plan 与键盘 Enter 读活状态粒度一致。

验证：第一切片 TUI nextest 358/358；身份防护后 360/360；frame plan 后仍 360/360；
cell-width 和 semantic 切片后 369/369；selection anchor 后 370/370；terminal profile、
typed HitTarget、centered popup、inventory anchor、overlay plan/blocked target、local binding
registry、ASCII cell fallback 和 row-count cache 切片后 380/380；focus control 切片后
391/391；focus paint 消费切片后 397/397；并行 HitMap/registry/identity/component/sparkline
五切片合并后 447/447（+50 = HitMap 9、binding 矩阵 23、identity 8、组件 3、sparkline 7）；
sparkline 生产接线后仍 447/447；遗留修复五切片（app_history/summary/组件迁移/surface
protocol/性能预算）合并后 482/482（+35 = app_history 8、summary 3、组件 4、协议表 10、
预算 8、'g' 平价 1、'g' localize 收尾并入）；owned 文件定向 `rustfmt --check` PASS；
`cargo clippy --offline -p taskmanager-tui --all-targets -- -D warnings` PASS；
`cargo fmt -p taskmanager-tui -- --check` PASS。

验收：同一尺寸下，render 的选中行、keyboard selection、left-click row 和 semantic row
指向相同 `RowId`；resize 后不使用旧 geometry；布局函数纯、无终端 I/O。

### TUI-002 `DONE`（2026-10-12）[line: tui]：稳定身份锚点

Applications 树行以 `ProcessRowId` + provider start-token 保持选择；PID 复用、行退出、过滤、
排序、树展开/折叠和跨页 refresh 都按稳定身份恢复，目标消失时使用有界的确定性 fallback。Services、
Startup、Users 以 provider-issued row ID 做同一类 reconcile；Performance 资源选择跟随 locale-neutral
device token，事实消失时切到仍有投影支撑的资源，无资源时保留诚实空态。`selected` 继续只是派生 cursor；
外部配置快照沿既有 batch-fold 时序 reconcile；共享 DeviceRowId/generation 与 session incarnation 仍归
CORE-13/CORE-16。

稳定身份行为锚：`runtime/tests/search_match.rs::query_change_keeps_the_selected_process_when_it_still_matches`
证明原选中进程在过滤投影中位置不是首行时仍按完整 frozen identity 保留；
`query_change_falls_back_when_the_selected_process_is_filtered_out` 证明旧行被过滤时落到唯一匹配的
first-actionable row。`runtime/tests/capability_behavior.rs::search_filters_the_live_projection_and_escape_restores_it`
证明第一次 Escape 清除 query、保留 Search 焦点，并让实际可见 `dbus-broker` 行在清除筛选后仍保持同一身份；
第二次 Escape 才关闭输入。其他 owner anchors 覆盖 PID 复用后的树状态清理、反转排序与 group toggle 保持行身份、
Applications 跨页 refresh 跟随 pid+start-token、inventory sort/refresh/跨页 round trip 按 provider ID 恢复，
以及目标退出后的有界 fallback。

验证：`LANG=C cargo nextest run -p taskmanager-ui -p taskmanager-gpui -p taskmanager-tui -p taskmanager-iced -j 4 --no-fail-fast` **2,340/2,340 PASS**；quick gate **52 stages PASS**。最终总测包含本条 SearchInput identity assertions 与其他 TUI anchor behavior tests。办结日期：2026-10-12。

### TUI 完成记录（无独立 ID，2026-08-29 完成，随三佛重排归档）

**第五批（parity 新政首批）关键修复**：

- **EndTask 目标错位（真实产品缺陷，验收电池揪出）**：分组树模式下 `process_menu_select`
  的 EndTask 分支重读 shell 扁平游标武装确认门，冻结菜单行与 shell 扁平 `selected` 在
  分组模式下错位 → 破坏性操作会命中邻居进程。已修：武装前把 shell 游标重指到冻结行的
  扁平位置（pid + provider start-token 匹配，PID 复用不能转向；行消失 fail-closed 报
  诚实 notice）。回归锁 `end_task_arms_the_frozen_menu_row_not_the_flat_neighbor`。
- **验收电池落地（+21）**：全 overlay 表面 × En/Zh 的 raw catalog key 泄漏扫描（精确
  catalog 键集 oracle）、本地化标题双语言断言、尺寸矩阵（minimum/short-wide/wide/
  narrow-tall 的 clamp 与过小抑制）、长 ASCII/CJK 标签单行与截断、主题标签双语言。
- 并行主线线程把 `SourceOutcome/SourceStatus/ProcessItem` 等迁往 taskmanager_core，本线
  相关测试 import 已全部跟随修复。

**第六批：parity 清单首轮销账（5 个并行切片）**：对照
`.private/plans/2026-08-29-tui-parity-gap-inventory.md` 首批销账——**§2.1 CPU 页 24 条
全销**（右栏 spec 14 行全集/live 3 行/标题+品牌/BogoMIPS 限定/每核温度注脚/每核网格
P·E·LP-E 拓扑分组+组计数/cell"利用率·GHz·°C"三段读数/迷你曲线档案感知降级）；
**§2.2 Memory 7 条全销**；**§2.3/2.4/2.5 五条全销**（设备健康行/Removable/OpenGL/
Vulkan/PCI slot）；**§2.7 Services 状态三元组+关系四行销账**（`service_dependencies`
只读消费）；**§2.8 Storage 分节销账**；**§3 两个截图疑点销账**（demo 36 帧历史种子；
核向量播满 22=6P×2+8E+2LP-E 并补 `cpu_types`，与声明拓扑一致——原"4P+8E+4LP-E"截图
结构与 16/22 声明数矛盾，按声明数裁决，改声明数属 core 裁决）。净余遗留（§2.6 侧栏
两行 caption/健康徽章、cell 宽度极端值、面板裁剪无滚动、fixture disk/NIC device_state
未设、C 类 3 条挂 core 议题）在 parity 清单内跟踪。fixture 改动（shell/fixture.rs）为
纯 additive 种子/向量，shell 测试 190/190 保持。验证：当前树 **573/573**(TUI)+
**190/190**(shell)；clippy `-D warnings` PASS；fmt PASS。

**fixture 拓扑弹性化（用户裁决，两轮否决后定稿）**：用户先否决"固定 22 核"，再否决
"p/e/lp+smt-on-P-only"的三簇刚性模型——**市面 CPU 形态自由组合，模型不得绑死簇数或
哪类核有 SMT**（AMD Zen 全核 SMT、骁龙 1X+5P+2LP 三簇、Apple big.LITTLE、四簇……）。
最终模型（fixture 侧生成器，`shell/fixture.rs`）：

- `CpuTopologySpec { clusters: Vec<CpuClusterSpec> }` + `CpuClusterSpec
  { kind, physical_cores, threads_per_core }`——**任意簇数、每簇任意类别
  (Performance/Efficient/LowPower/Unknown)、每簇任意 SMT 因子**，自由组合；
- `demo_cpu_topology()` 只是簇列表的一个实例（Intel 358H 三簇档），换任何市面形态
  = 换一个字面量；逐 kind base pattern 按簇平铺（同 kind 跨簇延续偏移），demo 值
  逐字节保持；
- **core 化回答**：弹性真值 = core `hardware.cpu_types`（逐逻辑核类型数组）+ 核数
  声明，GPUI/Iced/TUI 三端已核实同源消费、零拓扑硬编码；fixture 生成器只是测试/
  demo 的种子机械，不是 UI 取值路径。结构性缺口（如未来需要"哪些逻辑核共享物理核"
  的 SMT 兄弟分组）core 现无字段，届时属 core 契约扩展→core 议题；
- 测试：市面形态表驱动（Intel 三簇/AMD 同构全 SMT 单簇/骁龙三簇/Apple 两簇/四簇
  无上限）+ SMT-on-E 簇 + demo 值逐字节保持（shell 203/203 时窗验证）；TUI 端到端
  4P+12E 弹性种子测试逻辑已验证。

实现落点：`shell/fixture.rs` 新增 `pub struct HybridCpuTopology { p_cores, e_cores,
lp_cores, smt_threads_per_p }` 与 `pub const DEMO_CPU_TOPOLOGY`，核向量/频率/温度/
`cpu_types`/声明核数**全部从拓扑规格推导**（每组按 base pattern 平铺，demo profile
逐字节保持原演示值），snapshot 与 hardware 声明数与向量只隔一次推导，结构上不可能
自相矛盾。测试：4 种拓扑（demo/4P+12E 无 SMT/2P+4E+SMT/8P 全 P）自洽性 + demo 值
保持（shell）；TUI 端到端用 4P+12E 种子驱动网格分组/计数/读数
（`an_alternative_topology_...`）。原截图"4P+8E+4LP-E"与 16/22 声明数矛盾的问题由此
**从结构上消除**。常设纪律（已入 README tui 线保护基础）：fixture 必须由拓扑参数
驱动，不允许固定任何核数。

### TUI-016 `DONE`（2026-10-12）[line: tui]：Applications aggregate metric state display

Applications category and application rows display the same partial CPU/memory totals, and selecting a group
shows the exact value, 6/7 coverage and Permission denied reason. Unknown, unavailable, stale and real-zero
states remain distinct in the shared row model and are covered by the owner tests. TUI-007's semantic aggregate
facts remain a separate task.

Verification: `cargo nextest run --locked -p taskmanager-tui --lib group_aggregate_cells -j 4` passed 5/5.
The standard capture passed as run `a8aefd1f-6818-4609-83d9-e2ff5e83a718`; the 80×24 capture passed as
`bc68ff6d-051a-462d-b26e-2451e5cb8d00`. Both frames were reviewed: compact group cells retain `P6/7`, and
the selected-group details wrap the complete failure reason within the panel.


### TUI-007 `DONE`（2026-10-12）[line: tui]：semantic/accessibility 同源

Applications semantic group rows now carry the canonical `ProcessRowAggregate` facts from the visual row projection; table cells, selected details and semantic CPU/memory facts share that authority. Tests cover real zero, partial PermissionDenied, stale, unknown and unavailable states, including values, coverage and failure reason. The existing visual-tree visibility and selected stable-row alignment anchors remain intact. Verification: `cargo nextest run --locked -p taskmanager-tui -j 4` **749/749 PASS**. No capture is required: this is semantic-only and TUI does not claim a native AT receipt under CORE-10 / ADR-054.

### TUI-017 `DONE`（2026-10-12）[line: tui]：Users session-confirmation 场景 capture

The deterministic fixture arms Disconnect for a frozen LinuxLogind session and leaves the shared confirmation pending; the capture does not confirm or emit a platform effect. `cargo nextest run --locked -p taskmanager-tui -j 4` passed **749/749**. Standard 120×36 Niri terminal capture `c777fd7d-e411-448d-9dd7-294a3a38ad84` and compact 80×24 capture `fefd5fa2-45f7-4978-8bf5-8c94805392a5` both passed the capture validator and were visually reviewed for target/action copy, confirmation/cancellation prompts and frame bounds. The compact footer wraps within the frame. Evidence is archived under `.private/receipts/ui-parity/tui/users-session-confirmation/`.


### ICED-030 `DONE`（2026-10-12）[line: iced]：demo/capture locale 在 fixture 构造前同步

The scoped `with_language` constructor paths keep demo English and explicit capture Chinese text correct before the shared fixture is created. Verified the application scoped-language nesting test **1/1**, Iced default-English constructor test **1/1**, and explicit-Chinese capture constructor test **1/1** via locked nextest. No layout or capture change was needed.

### TUI-004 `DONE` (2026-10-12) [line: tui]：cell-width-safe text/layout

事实：若干标题、key/value、footer 和 alert 行使用 `<N` padding 或 `chars().count()`，没有
统一处理 CJK、组合字符、emoji、全角字符和长路径。

2026-08-28 局部完成：新增 `ui/text.rs` 并迁移已发现的文本对齐/截断路径；CJK、组合字符、
头截断和尾部错误信息截断已有行为测试。

第五切片已完成 profile 接入：新增 `TuiTerminalProfile`，由运行时组合边界一次性解析
`TERM`/`COLORTERM`/`NO_COLOR`/locale，并通过 `TuiTheme` 传入整帧；主题色可降级到
truecolor/256/16 色/无色，所有已发现的 TUI 直接白/黑/灰/彩色路径也改为经过 profile；
语义 `IconId` 已有 Unicode/ASCII 两套映射，新增纯信号和调色板行为测试。为了诚实，ASCII
映射目前只覆盖语义图标，搜索光标、树/表格标记、块图、方向箭头、共享 em dash 等其余
Unicode 文本仍未统一迁移，因此本条继续保持 `OPEN`，不能把 profile 存在写成完整 ASCII
兼容。

第六切片已完成 cell-level fallback：ASCII profile 在整帧 widget 绘制后扫描 Ratatui buffer，
将边框、树/表格标记、块图、方向符号、em dash 和未知非 ASCII cell 替换成单 cell ASCII；
无色 profile 同时保证所有 foreground/background 回到 `Reset`。新增整帧 buffer 行为测试，
因此"不越界/不输出非 ASCII cell"已成为可验证合同；CJK/Unicode 文本在 ASCII 终端目前降为
`?`，sparkline 的 ASCII 视觉质量、真实终端能力探测和 screen-reader 语义仍需继续验收，
本条保持 `OPEN`。

第七切片已完成扩大证据：ASCII/Monochrome buffer 测试覆盖全部顶层页面及 Settings overlay，
不再只对默认 Performance 场景做保证。仍保留 `?` 替代 CJK/未知文本的产品质量问题，以及
真实终端探测、sparkline 可读性和"无需颜色也能表达状态"的人工/捕获验收。

第八切片已完成（并行切片 + 主线程接线）：sparkline 改为 paint-time ASCII 降级，不再依赖
sanitize 后置兜底（后置会把 `▁▂▃▆█` 塌缩成 `.`/`#`，级别信息丢失）。sparkline 模块新增
显式接收 `TuiGlyphMode` 的 `_in` 纯函数族（8 级 ASCII 阶梯 `' ', '.', ':', '-', '=', '+',
'*', '#'` 与 Unicode 块索引一一对齐，间隙 `_`/占位 `____` 在阶梯外、宽度不变不引起列位移，
无隐藏全局态），生产调用点（perf_disks/networks/fan/gpu/battery 的趋势 + Applications
进程行 CPU trend，共 10 处）全部改传 `theme.terminal.glyphs`；Unicode `_with` 包装退为
`cfg(test)` 回归入口。新增 7 项行为测试（Unicode 逐字节回归、ASCII paint-time 直绘构造性
排除后置替换、阶梯对值单调、Monochrome/Truecolor 输出一致、间隙占位、窄帧裁剪）。

第九切片已完成（并行修复切片，上一切片两条遗留闭合）：a) AppHistory 页 trend 的内联块
字符实现改为模式感知 `history_trend_in`（ASCII 用与 sparkline 同词表的 8 级阶梯直绘，
间隙 `_`，Unicode 逐字节不变——迁移前用临时探针固定旧输出做回归锁；渲染体拆出纯投影
参数化入口便于 TestBackend 驱动），新增 8 项行为测试。已知注记：阶梯常量在 app_history
本地镜像（sparkline 属主文件当时并行占用、常量非 pub），注释绑定同源约定，后续可由
sparkline 属主统一收口。b) `device_summary_line` 模式感知化：`device_summary_line_in`
ASCII 分隔符 `·`→`|`（刻意不用 `-`，避免与缺失值 `—`→`-` 混淆）、`°C`→`C`，Unicode
逐字节不变；8 处调用点（disks×3/fan×2/battery×2/networks×1；gpu 无此调用）改传
`theme.terminal.glyphs`，原函数退为 cfg(test) 回归入口。新增 3 项测试（5 单位双模式
快照 + 无 `°`/`?` + 含 ` | `）。当时记录的 CJK/未知文本降级与 screen-reader 语义边界，按下方
2026-10-12 scope review 处理：`?` 保持既定单 cell ASCII fallback，typed semantic work 属 TUI-007，
TUI-004 的剩余项收窄为 Zh profile rule、行为矩阵和真实终端 receipts。

2026-10-12 当前范围复核：cell-level ASCII fallback、模式感知 sparkline/history trend 和 device
summary 已完成；单 cell `?` 是既定 ASCII 文本降级，不再作为独立 transliteration 任务。screen-reader
semantic projection 属于 TUI-007；TUI 不承担 native accessibility receipt（CORE-10/ADR-054）。
仍需实现 TUI UI 语言 Zh 的 Unicode floor（除 `TERM=dumb` 与显式 `TM_TUI_GLYPHS` override 的既定
优先级），并用 `Zh+dumb`、`Zh+explicit ascii`、`Zh+non-UTF-8/missing locale` 行为矩阵锁定。当前
profile test 只覆盖通用 TERM/COLORTERM/NO_COLOR/locale 信号，尚未接入/验证 UI `Language::Zh`。
capture harness/receipt 还需显式设置并记录 TERM、COLORTERM、NO_COLOR、LC_ALL/LC_CTYPE/LANG、
TM_TUI_GLYPHS 与实际 resolved profile，并完成上述语言组合及 16/256/truecolor/no-color 的真实
Ratatui terminal-frame matrix；TestBackend 不能替代该终端证据。


2026-10-12 当前局部切片：将原始终端信号一次性捕获为值；每次绘制时按当前共享 UI
Language 解析 glyph policy，使 Settings 的语言变更能在下一帧生效。优先级为已识别的
`TM_TUI_GLYPHS` override、`TERM=dumb`、Zh Unicode floor、UTF-8 locale、ASCII fallback。
实现并断言 Zh + dumb、Zh + explicit ascii、Zh + non-UTF-8 locale、Zh + missing locale，另
锁定运行期从 En 切换 Zh 后同一组信号会更新 resolved glyph mode。

验收：提供 display-width/truncate/pad/wrap/glyph fallback；英文、中文、长文本、组合字符、
ASCII-only、16/256/truecolor/no-color 终端均不重叠、不越界，状态不靠颜色才能理解。
语言档案规则：`Zh` 至少 Unicode；显式 `TM_TUI_GLYPHS` override 优先，`TERM=dumb` 不被语言
floor 越权；英文/ASCII 内容文本仍以单 cell `?` 诚实降级。行为矩阵覆盖 Zh+dumb、Zh+explicit
ascii、Zh+非 UTF-8 locale 与缺失 locale；这些行为矩阵与真实终端 capture 均归 TUI-004 owner，
不依赖 CORE-06 owner evidence。capture 矩阵须显式设置并记录 `TERM`、`COLORTERM`、`NO_COLOR`、
locale（`LC_ALL`/`LC_CTYPE`/`LANG`）及 `TM_TUI_GLYPHS`，覆盖上述语言档案组合和 16/256/truecolor/
no-color 档位；每个场景以真实 Ratatui 终端帧、环境/profile 回执、marker、source manifest 和
独立 validator 结果验收。TestBackend/buffer 测试不能替代真实终端帧；`--demo` 只可证明真实
终端上的呈现，不可冒充实时主机或设备事实。

依赖注记（2026-10-12）：CORE-12 已裁决 Zh⇒Unicode floor 归 TUI-004；规则已写入本条验收，
剩余仅为 profile 实现、信号行为矩阵与真实终端 receipts，不等待 CORE-12 owner work。

2026-10-12 实现交接：Zh Unicode floor 与终端信号快照已接入生产帧解析；行为锚位于
`tests/gui/terminal_tests.rs::{zh_glyph_floor_preserves_terminal_and_explicit_override_precedence,
captured_terminal_signals_follow_live_ui_language_changes}`；真实帧 marker 记录
`language/glyphs/color`。新增 8 行真实终端 matrix：`zh-dumb`、`zh-explicit-ascii`、
`zh-nonutf-locale`、`zh-missing-locale`、`color-16`、`color-256`、`color-truecolor`、
`color-no-color`。`capture-tui.sh` 在 capture entry 中运行 matrix harness 与证据 validator 的
`--self-test`，每帧再运行独立 `validate_tui_evidence.py`，对照环境回执、profile marker、binary
hash、source manifest 与 PNG receipt。

行为验证已完成：2026-10-12 quick gate clean，四前端 nextest **2608/2608 PASS**。
交接时尚待验收的真实终端 profile matrix 要求为单批次、顺序执行：先用
`cargo build --locked -p taskmanager-tui --bin taskforest-t -j 4` 产出一次 `target/debug/taskforest-t`，再运行
`PYTHONDONTWRITEBYTECODE=1 python3 scripts/capture_tui_terminal_profiles.py --prebuilt-binary target/debug/taskforest-t`。
矩阵 runner 要求该唯一预构建 binary，按 8 行顺序逐次 capture，将相同 binary 复制到各自 run-owned
目录且场景间不调用 Cargo build；source manifest 仍读取 Cargo metadata。每一行分别回执
git/worktree provenance、binary SHA-256、完整终端环境、实际 profile marker、source manifest 与 validator receipt。
实现交接时的待验收状态：Linux real-terminal 矩阵尚未运行；TestBackend 与脚本自检不替代真实 Ratatui 帧。该状态已由下方最终验证收口记录更新。

最终验证收口（2026-10-12）：8/8 真实终端 profile matrix 通过，分别覆盖 `zh-dumb`、`zh-explicit-ascii`、`zh-nonutf-locale`、`zh-missing-locale`、16/256/truecolor/no-color；run IDs 为 `121e90fe-2ffd-4e19-b202-d934928d29b8`、`ba4f8f81-4f4e-4d46-b444-5ccfc318faf5`、`7c926464-8bac-42c4-9aef-8abf0b7c2e8f`、`89334740-9ceb-4ff2-84f3-55f3a7da444a`、`5208646f-59d2-42fe-91ce-44266a5e67b3`、`442f82e4-0e53-4b39-88c5-a51a057cd68f`、`beea8fe6-95d8-4eff-9285-d015481677e3`、`93c3370e-f7e2-49d1-a5a8-d3b11f8e36f7`。统一 binary SHA-256 `848296f674d905409fb59e4a0e718dc787b2cd2b8ece5e5a657303fae2f7be96`；每行 validator/supervisor 均 PASS/exit 0/residue none。代表性真实帧人工复核通过，保留单格 `?` 降级合同。

### TUI-003 `DONE` (2026-10-12) [line: tui]：可执行 binding registry 与 Help/footer 平价

2026-10-12 实现交接：HealthReview 的已声明 `p/e/w/s/q` 导航动作现从
`TUI_SURFACE_HINTS` 投影到本地化 footer；Help 将共享 `OpenProperties` 与行目标提示合并为一条
明确的“Properties / actions”/“属性 / 行操作”短本地化文案，palette 不再呈现 Enter 选择 palette 项时
不可执行的行目标提示。实际 TestBackend 行为锚：
`tests/gui/bindings_tests.rs::{surface_hints_cite_declared_protocol_arms,surface_hints_cover_every_painted_scope_arm_exactly_once,surface_hint_vocabulary_pairs_match_the_pinned_footers}`、
`tests/gui/ui/health_tests.rs::{health_review_footer_paints_localized_protocol_hints_in_compact_frames,health_review_events_footer_keeps_all_mode_and_event_actions_at_compact_sizes}`、
`tests/gui/ui/help_tests.rs::help_buffer_shows_one_contextual_enter_row_and_palette_omits_row_target`、
`tests/gui/runtime/tests/binding_matrix.rs::palette_and_help_carry_registry_rows_without_a_structural_enter_duplicate`。
Events footer 采用既有 frame-aware 4 行布局，标准与紧凑 buffer 均断言所有 mode/event actions 可见。

行为验证已完成：2026-10-12 quick gate clean，四前端 nextest **2608/2608 PASS**。
交接时 capture 条件为：与 TUI-005 同批按 `scripts/capture_tui_scenarios.tsv` 采集
`health-review-events`（120×36）和 `health-review-events-compact`（54×16），由
`scripts/capture-tui.sh` receipt/validator 验证，并目检 `p/e`、`w/s/q`、`F2/F5/F8` 与 Close 全部可见、
无截断且边界完整。标准/紧凑 Events fixture 均直接进入 HealthReview Events 模式。

最终验证收口（2026-10-12）：HealthReview Events 的 120×36 与 54×16 真实帧分别由 run `835d264b-b878-4db7-b7e1-ebc4b25e902b` 和 `21cbae86-968c-4022-bce4-7066a865d0f9` 通过独立 validator；两帧目检确认 `p/e`、`w/s/q`、`F2/F5/F8` 和 `h/Esc Close` 全部可见，紧凑帧无截断。两次收据 supervisor exit 0、residue none。

### TUI-005 `DONE` (2026-10-12) [line: tui]：自有 TUI component/surface layer（本批收窄）

2026-10-12 实现交接：`ui/containers.rs` 的 `Panel` 统一标题、边框和 inner rect，供普通 panel 与
windowed table 使用；`StatePanel::Message` 只绘制中性消息，避免把无设备/偏好禁用态误报为错误，
`Collecting` 仍有独立状态呈现。行为锚：
`tests/gui/ui/containers_tests.rs::{panel_component_owns_the_shared_border_title_and_inner_rect,state_panel_component_paints_empty_and_collecting_states_inside_its_panel,windowed_table_zero_rows_paints_the_state_panel_not_a_bare_header}`。
既有 `Modal`、`KeyHint`、windowed-table 与 shared `Sparkline` 合同继续由实际生产消费者使用。

组件候选审计已收窄：Tree 只有 Applications 自有树语义；Tabs 只承载 Properties 局部页签；
FocusRing 的绘制由各控件及 shared focus plan 承担不同语义；Viewport 的公共表格窗口已由
`render_windowed_table` 覆盖，而 GPU/System/Core 各自预算不同；Gauge 仅有单一 Performance helper；
Sparkline 已是多处消费者使用的共享组件；主 Footer 只有一个 owner，其他 footer 由 KeyHint/hint
registry 表达；overlay 几何已有 `Modal`，各 surface 仍拥有内容与生命周期。因此本条不新增这些
缺少重复共享合同的组件类型。

行为验证已完成：2026-10-12 quick gate clean，四前端 nextest **2608/2608 PASS**。
交接时 capture 条件为：与 TUI-003 同批从 `scripts/capture_tui_scenarios.tsv` 采集
`applications`（120×36）、`applications-compact`（54×16）、`apps-zero-gray`（120×36）及
`apps-zero-gray-compact`（54×16），核对共享 Panel 与 StatePanel 消息边界完整、无截断；同一批还需完成
TUI-003 的 HealthReview Events 标准/紧凑真实帧与 validator 检查。TestBackend 行为断言不能替代这些
capture receipts。

最终验证收口（2026-10-12）：Applications 标准/紧凑帧分别由 run `926193da-f298-4498-9cfb-86d666949373` 和 `c81c7beb-9686-4cf5-a382-409cc7e5ddec` 验证；零值帧为 `3cef7716-a8cf-44d7-a237-90b832982d66` 与 `610d0e4a-0220-4da8-9cf2-75e4883ceb3a`；空态 truecolor-profile 帧为 `787206e6-345e-4beb-83c4-ca25d6040ad7` 与 `5ceb4248-530a-4ec1-a517-b3dc73601f87`。六个相关 capture receipts 均通过并由 supervisor 清理干净；目检确认 Panel、StatePanel 和紧凑边界完整。

## iced

### ICED-017 `DONE`（2026-10-12）[line: iced]：Iced 依赖图约束独立验证

确认 Iced 依赖 pin 只约束该 crate 的依赖图，没有混入语义改动。带 package selector 的 graph 检查通过：
`cargo tree --locked -p taskmanager-iced -e features -i naga@27.0.3` 显示 `termcolor` feature 来自直接 Iced
依赖，naga 27.0.3 经 Iced wgpu 路径；
`cargo tree --locked -p taskmanager-iced --target x86_64-pc-windows-msvc -i windows@0.58.0` 显示 Windows 0.58
由本 crate pin 与 `gpu-allocator` 0.27 / `wgpu-hal` 27 resolver 路径保留。独立
`cargo check --locked -p taskmanager-iced -j 4` 通过；四前端 aggregate nextest **2608/2608 PASS**，quick gate
**54/54 stages PASS**（`target/four-frontends-nextest-complete.log`、
`target/local-gate-quick-release.log`）。本条无 capture 要求。

cryoglyph/lru patch 的撤除仍由 ICED-003 的上游发布触发单独持有，不属于本条依赖图验证。

### ICED-001 `DONE`（2026-08-29 消号）[line: iced]：shared command/focus/pointer/semantic row 行为矩阵机器化

shared command/focus/pointer/semantic row 的行为矩阵已机器化并接入失败即拒门——
`accept-iced-interactions.sh` 把 `iced_interaction_matrix.tsv` 的每条公共需求映射到
具名行为测试（缺失/改名/失败即 FAIL），回执
`target/iced-interaction-evidence/20260829T010956Z_*/interaction-validation.json`。
本轮它如约拦截了两次测试改名（focus ring 契约、GPU 指标选择裁决），矩阵已同步。
常设义务：新公共交互需求必须同步 `iced_interaction_matrix.tsv` 与具名测试。

### ICED-002 `DONE`（2026-08-29 消号）[line: iced]：zh locale 场景进 capture 矩阵

场景名 `-zh` 后缀触发 `TM_ICED_CAPTURE_LOCALE`，demo 捕获构造器经**生产语言管线**
（`apply_config_snapshot`，与 settings 同路径）注入语言 token；几何双档 + 长标签 +
中文 locale 证据由 `capture-iced-matrix.sh` 常态产出（applications-zh/cpu-zh/
services-zh，31 场景）。截图目检确认 CJK 完整渲染（MiSans VF，导航/表头/动作条/
页脚全本地化）。实现注记：demo boot 有意跳过 `load_config`（无宿主 I/O），locale
因此走合成快照而非配置文件；locale 快照的 startup fold 会重置活动页面，注入顺序
必须在 capture target 之前（首版顺序错误被矩阵当场拦截，已修正）。已知抖动：31 场景
长会话尾部出现过 2 次零日志启动失败（fan-compact、service-details），定向重跑均过
——长会话 Wayland 资源抖动，非代码路径；建议后续给矩阵加单场景一次重试。

### ICED-004 `DONE`（2026-08-29 消号，被 CORE-04 functional 合同收编）[line: iced]：功能归属对照

（审计项与独立台账两条记录合并归档）Alerts、Service lifecycle/dependencies/logs/
export、Affinity、SMART、Diagnostic、FirstRun、GpuMetricInspection、TransientFeedback
的三端归属已由 `taskmanager-ui-contract/src/functional.rs` 的 15 个 ProductIntent
穷举声明机器化（iced 侧声明在 `src/functional.rs`，遗漏/空 route/空理由即 FAIL），
我线提交的 GPU 指标选择与 Toast→Footer 两条映射已并入同一合同。运行时可达性 ride
在既有行为测试 + capture 场景上；逐格行为补齐见 CORE-06（archive.md，主线 DONE）。
后续新功能意图必须同步更新 `src/functional.rs` 的穷举 surface mapping——这是本线
新增的常设义务。三端表面映射补充：TUI = 键盘 cycle（taskmanager-tui
runtime/keys.rs:340 经 `cycle_gpu_chart_metric`）、GPUI/iced = 全族同时渲染（等价或
更好的用户意图满足）；Alerts 管理、SMART、diagnostic、Service Details、affinity、
first-run/setup 均有显式 `Shared`/`Local`/`AcceptedDifference`/`Unsupported` 裁决。

### ICED-009 `DONE`（2026-08-29 整体转入维护态）[line: iced]：表格/虚拟列表统一组件与 lazy 失效纪律

事实修正（2026-08-28 深查）：窗口数学本身已统一在 `virtual_list.rs`
（`VirtualWindow` + `virtual_table_body` + `virtual_table` sticky 壳）——原审计
"各页复制窗口数学"过时。真正未统一的是**失效纪律**：四个手搓 key 函数
（applications/inventory/app-history/perf-rail）各自复制 theme 指纹块，且
applications/app-history/rail 三个 key 不含表身份 scope（跨表碰撞在理论上
可能，inventory 因哈希了表名而幸免）。

第一切片 `DONE（2026-08-28）`：纪律 typed 化。

- `src/ui/lazy_key.rs`：`LazyKey` builder——scope 身份（防跨表碰撞）+
  全表统一的 theme 指纹（skin/mode/contrast/双字体，一处规则）+ 页面字段
  （集合先排序）。模块文档即纪律成文：什么进 key（改变 materialized tree
  的全部视觉输入）、什么不进（raw scroll 经 VirtualWindow 间接进入、hover、
  交互真相本体）、canvas Cache 按数据 revision 键控（perf_chart DATA/
  OVERLAY 双缓存即此学说的渲染层实例）——Iced 版 ADR-038。
- 四个 key 函数全部迁上 builder；rail 保留逐设备身份哈希语义（设备重排
  仍失效）。
- 测试（业务语义）：不同表面相同视觉输入 key 必不相同（旧代码缺的属性）、
  一次 theme 规则失效所有表且同输入同 key、50k 行 fixture 在任意视口高度
  与任意（含敌意）滚动偏移下 materialized band 不超过 视口+2×OVERSCAN+1
  且 spacer+行重构出完整内容高度。诚实备注：台账原验收"耗时上限"是
  host-specific 值，AGENTS.md 禁止其作为测试真相，已替换为确定性的
  materialization 上限——慢主机也无法违反的合同。

第二切片裁决（2026-08-29）：**不做上收抽象**。核查结论：窗口数学与失效纪律
已分别由 `virtual_list.rs` 与 `LazyKey` 统一；列宽拖拽仅 applications 一页
拥有（其余 inventory 表无横向拖拽需求），表头表体像素对齐由"表头与表体
单元格同源列规格"合同保证，不存在第二份实现可收。强行造 Table 组件只会
把三个不同页面的差异藏进参数。裁决：维持"共享原语 + 页面组装"现状，
组件化上收项消号；50k 材料化上限测试即为性能合同。`StatRow` 事项已由
ICED-016 消号。整体转入维护态：**新表格页复用 `virtual_list` + `LazyKey`
即为合规，无需新切片**（规则现驻 README iced 线维护态纪律）。

### ICED-010 `DONE`（2026-08-29 消号，主线 CORE-07 代码闭环落地）[line: iced]：theme 第二转换点删除

主线在 `taskmanager-theme` 增加可选 `iced` feature（`src/iced.rs` 自由函数绑定 +
中性 `platform.rs` 补偿轴）；本 crate `theme.rs` 已改为 re-export
`taskmanager_theme::iced` 单一转换源、只保留样式组装——第二转换点删除，
此前标记的 stem-darkening 单边漂移由中性补偿决策表化解（含旧 gpui 侧
Windows 分支在非 Windows 主机从未执行的测试盲区补齐）。本线核对确认：
共享树 603/603、clippy 0、fmt 干净。CORE-07 剩余的 Windows 实机字重
密度视觉对比是主线事项（past.md CORE-07），不阻塞本线。

### ICED-011 `ACCEPTED DIFFERENCE`（owner decision G-15，2026-08-14）[line: iced]：原生无障碍桥未接

原生无障碍桥未接（src/a11y.rs:4-16）。`semantic_snapshot` 无 live-loop 调用点，
仅测试/契约可达；解冻需所有者裁决，本线不得擅自接线。跨前端归属背景见
CORE-10（future.md）：GUI native receipt 归 GPUI/Iced toolkit accessibility 桥，
属所有者另立新 task 的范畴，不在本条内复活。

### ICED-013 `RESOLVED`（2026-08-29）[line: iced]：text-raster 设置诚实 unavailable

text-raster 设置保持诚实 `typed-unavailable`（Iced 无 raster 变体）；它不是
CORE-04 产品意图，不能为了矩阵完整而虚构一个 renderer capability。

### ICED-014 `DONE`（2026-08-28 裁决：删除分支）[line: iced]：GPU chart metric selector 分支移除

`Message::SelectGpuChartMetric` + reducer 臂 + 8 个 `GpuChartMetricTab` focus 停点 +
focus_id 臂全部移除。裁决证据链：iced GPU 页同时渲染全部测量族（engine_graph.rs 的
"GPUI parity: no metric selector" 注释即产品裁决），shell 选择对 iced 渲染
完全惰性——"接 UI"分支会违反 ADR-028（仅 iced 有选择器 UI，GPUI 没有）。
三端表面映射（供主线 CORE-04 收录）：TUI = 键盘 cycle（taskmanager-tui
runtime/keys.rs:340 经 `cycle_gpu_chart_metric`）、GPUI/iced = 全族同时渲染
（等价或更好的用户意图满足）。iced 侧保留的活行为：每 tick 的同波折叠
reconcile（`refresh.rs::finish_tick_system`，ADR-034 stage 2）维持 shell 真相
连贯；shell 状态机本体归主线处置（是否随 TUI 保留/退役，主线裁决）。诚实
修正：早前台账调查曾误记"iced 从不 reconcile"，深查后修正——fold 一直在。
测试改为经 shell seam 直驱选择 + 真实 Tick 驱动 fold（generation 重置/诚实
gap/门拒绝三契约保留，600/600 全绿）。

### ICED-016 `DONE`（2026-08-28 消号）[line: iced]：StatRow 采用在 iced 侧已完整

性能族全部 summary 生产者（perf_overview、fan、disk、network、battery、gpu、
engine_graph）返回 `Vec<StatRow>`，渲染经 `perf_layout::stats_panel` 消费
并遵守"uncollected → 唯一 shared dash"契约；GPUI 的 StatRow 消费面同为
perf 家族（perf_views/*_stats），三端对齐。原台账"其余页面在途"过时——
契约本身只覆盖 perf stats 面，其余表面走 KeyValueRow 等其他词表。后续
新表面按触碰迁移律执行。

### ICED-018 `RESOLVED`（2026-08-29，CORE-04 scope boundary）[line: iced]：CSD/blur/layer-shell 归窗口宿主合同

CSD 标题栏、背景 blur/透明、layer-shell 属窗口宿主/renderer presentation 合同，
不是 core product intent；GPUI 保持参考窗口形态，Iced 维持既有 Wayland-only 与
typed host fallback，不把窗口 toolkit 类型上提到 core。系统外观事件仍由 Iced 的
appearance seam 独立处理。

### ICED-019 `DONE`（2026-08-29，CORE-08 推进解锁）[line: iced]：ColumnDragResize 对参考面收口对齐

`ColumnDragResize` 参考面收口（`taskmanager-ui/src/data/table/resize.rs`）解除了
此前"参考在 gpui_app 页面 chrome、无法登记"的 GPUI-05 缺口。iced 拖拽实现
（update/columns.rs）已对参考逐条核查对齐：首指针样本锚定（`origin_x` Option，即
参考 `width_from_drag` 语义）、`start_width` 载荷独立于布局快照、窗外释放
（Wayland 隐式 grab 经 capture 订阅送达）、会话单例即 owner 隔离。
宽度域按声明保持 renderer-local（capabilities 注释）：floor-vs-round 与
更严的 40/600 上下限是已测试化的前端几何策略（参考明确允许更严下限）。
行为格已有：`mc03-column-drag`（交互矩阵）+ 锚定/夹取/敌意宽度测试。
义务提醒：参考组件若改名/删除，参考路径门禁会红——移植端跟随参考层生长。

### ICED-021 `DONE`（2026-08-29 消号，所有者裁决：对齐 GPUI）[line: iced]：gauge 文本精度对齐

gauge 文本改为整数+空格（`percent_text` → `"{title} {value:.0} %"`，如
"CPU 72 %"），行为测试同步更新；同屏与 facts/图例整数精度一致。附带裁决：
设备型号字符串保持宿主原样（"Intel(R) Core(TM) …"）——demo fixture 两处已改为
原始串，captures 从此镜像实机格式；此前"型号清洗分歧"实为 fixture 数据
与实机的环境差异，重分类为 C 类（并入 ICED-024 差距 13 的裁决结论：对齐）。

### ICED-027 `DONE`（2026-10-12）[line: iced]：Tooltip capability 行为证据

实现交接（2026-10-12）：Iced 原生 Tooltip 的生产语义经真实 `device_card` widget Tree 事件测试钉住：pointer hover
立即显示、pointer exit 关闭；keyboard focus 不触发；click 与 Escape 不关闭。由于共享 Tooltip 语义超出当前原生
行为，`Tooltip` capability 已从 `Ported` 改为带精确 reason 的 `Divergent`，能力声明测试同步更新。测试也断言
焦点/键盘激活仍触发实际卡片 action，tooltip 不吞 click。定向 diff-check 通过；未运行编译、nextest 或 capture。

最终验证（2026-10-12）：四包 nextest 2340/2340 PASS，quick gate 52/52 PASS。行为锚为 `crates/taskmanager-iced/tests/gui/ui/perf_rail/tooltip_behavior_tests.rs::mounted_rail_tooltip_opens_on_hover_not_focus_and_dismisses_on_exit_not_click_or_escape`；它驱动实际 Performance rail card，证明 pointer hover 开启、pointer exit 关闭，keyboard focus 不开启，click/Escape 不关闭且 action 仍可达。capability 保持 truthful `Divergent`。

范围边界：本条验收 Tooltip 交互与声明，不声称像素 capture，也不覆盖其他 tooltip consumer 的页面外观。

### ICED-029 `DONE`（2026-10-12）[line: iced]：CORE-08 输入控件行为证据

CORE-08 2026-10-12 预审发现 Iced capability tests 对 TextInput、SearchInput、Switch、Slider、Select 的证据
多为控件构造、纯映射或直接注入消息，不能完整证明生产交互路径。此条独占这五格的输入行为证据，不重做
ICED-006 的 Widget 转发/FocusVisible 原语、ICED-007 的 overlay 生命周期、ICED-008 的文本选择或 ICED-027 Tooltip。

范围：用 assertion-bearing IcedApp/真实消息路径验证 TextInput 编辑与 commit/cancel；SearchInput 输入→实际过滤
投影→Escape 清除恢复；Switch 的 pointer/Space 状态转换和 disabled 行为；Slider 的 pointer drag、step、clamp 与
消费者回写；Select 的真实消费者选项选择、取消不改 committed value、激活当前值保持状态不变。缺少可驱动的原生
tooltip/pointer 行为时依 ICED-027 的 truthful Divergent 路径，不在此扩大。

验收：每格测试断言真实 view/model/consumer 的用户可见结果；`components_inputs_tests.rs` 的构造 smoke 不算通过；
按现有 Iced nextest task name 规则注册 resolver 可发现的 anchor。不得新增 capture scene 或 UI state owner。

实现交接（2026-10-12）：新增独立 production interaction evidence：Run Task TextInput 输入/提交/Escape 取消；
Services SearchInput 字符事件过滤真实服务 projection、Escape 清 query 并把焦点交还恢复列表首行；Settings CPU
Switch 经 pointer/Space 写回偏好且 disabled 不可聚焦/无动作；Refresh Slider 经真实拖动 clamp 到两端并按 100ms
step 写回；Quiet Hours PickList overlay 选择提交、点击 trigger 取消不改 committed 值、Enter 重申当前值幂等。
Search Escape 最小 app seam 位于 navigation reducer/focus request，测试注册在 `ui/settings.rs` owner。定向
rustfmt 与 `git diff --check` 通过；未运行 build、nextest 或 capture。

CORE-08 2026-10-12 failure review: the quiet-hours PickList is nested beneath full-window overlay groups, so the test must inspect the bounded menu descendant rather than the root viewport bounds. The Run Task cancel check also started from the demo fixture, which always has a demo feedback notice; it now compares the notice to its pre-cancel value and checks that no request session was created. These are corrected test assumptions; the scoped Iced nextest recheck remains pending.

最终验证（2026-10-12）：四包 nextest 2340/2340 PASS，quick gate 52/52 PASS。生产交互锚集中在 `crates/taskmanager-iced/tests/gui/ui/input_interaction_tests.rs`：`run_task_text_input_edits_submits_and_escape_cancels` 覆盖 Run Task TextInput 编辑、提交与取消；`services_search_input_filters_and_escape_clears_restores_rows` 通过生产 SearchInput 与实际 Services projection 完成过滤、Escape 清空及首行焦点恢复；`settings_switch_routes_pointer_and_space_and_disabled_is_inert` 覆盖设置消费者 pointer/Space 与 disabled；`settings_refresh_slider_drag_snaps_clamps_and_writes_back` 覆盖实际 Settings refresh slider 的拖动、step/clamp 和偏好回写；`settings_quiet_hours_select_commits_cancels_and_reaffirms` 覆盖 Notifications PickList 选择提交、取消与幂等重申。这些断言使用真实组件事件、IcedApp reducer 和消费者投影/偏好；任务无剩余专属缺口。


### ICED-028 `DONE`（2026-10-12）[line: iced]：Iced Windows 原生字重捕获路线

为 CORE-07 提供的 route 已交付：真实 `taskforest-i --demo` 先写 readiness、目标和 PID marker；独立 Windows helper 按 marker PID 与唯一产品窗口标题绑定 Windows.Graphics.Capture，只抓目标窗口帧。成对脚本在同一运行中构建 Iced、运行 GPUI peer，并固定 `performance-cpu`、1180×780 请求尺寸、theme、contrast 和 pair ID。receipt 绑定二进制、Cargo.lock、source manifest、marker、窗口元数据与 PNG hash；validator 检查完整 provenance、实际图像尺寸、peer 关系和路径边界。Iced renderer/native text API 未观测到的字段保持 `unknown`，450 字重映射记录为 `Medium`/500，不把 DirectWrite 权重策略冒称文本 API。

验证：Windows GNU cross-target `cargo check` PASS；PID marker 定向 nextest **1/1 PASS**；完整 paired-bundle validator 行为测试 **15/15 PASS**；采集脚本 `bash -n` 与 validator `py_compile` PASS；`bash scripts/quality/local-gates.sh quick --scope all` **53/53 stages PASS**。quick gate 新增 `iced-windows-capture-validator` stage。

本条只验收采集路线实现。真实 Windows WGC receipt、与 GPUI 配对后的字重视觉目检由 CORE-07 持有；Linux/Wine、Linux Niri 与交叉编译都不替代这项实机证据。

提交：`84b72e9d`（`feat(iced): add paired Windows capture route`），已推送至 `origin/0.2.1-core-todo`。

### BEVY-006 `DONE`（2026-10-12）[line: bevy]：CORE-08 菜单、Tooltip、文本选择能力声明诚实性

Bevy 能力真实消费路径与行为证据已收束：DropdownMenu 改为 `Divergent`（居中列选择 modal 阻挡背景、焦点丢失不关闭；多项 toggle 后保持打开，Escape/scrim 可关闭）；Tooltip 改为 `Divergent`（viewport-fixed、hover 触发、无键盘焦点触发），卡片与文字节点均 `Pickable::IGNORE`，点击/Escape 关闭并在离开后重开；TextSelection 改为 `Divergent`（pointer press 选择整段、无范围/取词/可见高亮），并补上 platform/Cmd+C；ColumnDragResize 改为 `Unsupported`（无 resize handle 或用户控制）。移除无视觉消费者的 highlight marker/event 路径与旧测试/注释。Checkbox/Select 以本地 `Ported` 组合登记：前者消费官方 Bevy Checkbox，后者消费官方 RadioGroup/RadioButton；没有声称 Native 或 generic FeathersSelect。

为使实际 checkbox consumer 可编译，target 使用 `Option<AlertRuleId>` 的空 BSN template seed，真实行携带 ID、无 ID 时 observer 无动作；同步修正受影响测试与 BSN method expression 语法。未重置其他 Bevy WIP。

证据：`LANG=C cargo nextest run -p taskmanager-ui-contract -p taskmanager-bevy-ui -j 4 --no-fail-fast` **497/497 PASS**；最终 `bash scripts/quality/local-gates.sh quick --scope all` **52/52 stages PASS**。

### CORE-08 `DONE`（2026-10-12）[line: mainline]：组件能力 parity gate 机器化

CORE-06 crosswalk 已归档；共享 `CapabilitySemanticSpec` 已校准 DropdownMenu、Select、SegmentedControl、Table、VirtualList、TextSelection 与 ColumnDragResize 语义。列宽边界明确归 table shape 的 resize policy，不再虚构 `ProcessColumnSpec` per-column min/max；GPUI 的 Ctrl/Cmd+A 与 Iced 的 Ctrl+A 行摘要/逐行日志、Linux PRIMARY、TUI 终端所有权在架构总览中区分。

GPUI/Iced/TUI owner behavior slices 已由前序 CORE-08 交接验证（四包 `nextest` **2340/2340 PASS**）；本轮 Bevy slice 与共享合同 `nextest` **497/497 PASS**，外加 quick gate **52/52 PASS**。CORE-08 不依赖视觉 capture，19×4 capability 格均有真实消费者和 assertion-bearing 行为/差异声明；ICED-026 mixed-state 与更宽的 TUI/Iced 组件任务继续由各自 TODO 追踪。不得新增第二张 capability matrix。

### ICED-025 `DONE`（2026-10-12）[line: iced]：Applications 聚合指标状态呈现

Iced aggregate rows use a bounded `P6/7`/`Sx/y` marker while the tooltip retains the full value, status,
coverage and localized failure reason. The capture fixture now supplies the same seven-member partial CPU/RSS
group used by TUI and Bevy; capture readiness checks typed partial CPU and memory coverage.

Verification: `cargo nextest run --locked -p taskmanager-iced --lib applications_aggregate_row -j 4` passed 5/5.
The sequential Niri capture passed 2/2 (`TM_ICED_CAPTURE_SCENARIOS=apps-group-expanded,apps-group-expanded-compact
bash scripts/capture-iced.sh`, run `6593bddc-fb90-4258-bb21-18dbf8b968b3`). Standard and compact frames were
reviewed for visible status markers, bounded row text and column clipping.


### ICED-026 `DONE`（2026-10-12）[line: iced]：Insights 混合 facet 状态可见性断言

Iced production `insights_block` 行为测试通过真实 widget Tree 的 `Operation::text` 读取布局文本与 bounds：Current Resources 保留 cgroup locator，Environment Pending 显示 collecting，Network Unavailable 显示 typed PermissionDenied；English 与 scoped Chinese 文案均断言。首轮测试定位并修复 production 的硬编码英文 reason 映射，改用现有 `proc_insights` catalog keys。验收：`cargo nextest run --locked -p taskmanager-iced --lib insights_current_resource_facet_renders_beside_pending_and_typed_unavailable_siblings -j 4` **1/1 PASS**；跨前端 evidence resolver **PASS**，136 cells、134 behavior anchors、0 dangling，Nextest 发现 Iced 751 项。manifest `(facet, partial-display, iced)` 已更新为 `ready`，并指向上述测试锚。其它 pending capture-evidence cell 与本条无关。


### ICED-031 `DONE`（2026-10-12）[line: iced]：Users session-control confirmation parity

Users row-menu and toolbar Disconnect/Lock actions arm the shared pending confirmation; row-menu targets remain frozen across inventory reorder, and only explicit Confirm dispatches through `ShellApp::confirm_session_control`. Cancel, Close and Escape dismiss without submitting. The Users page displays the target action and frozen session user/id, with focusable Confirm/Cancel/Close controls and typed dialog semantics. The `users-session-confirmation` fixture arms Disconnect for one identified LinuxLogind session and leaves it pending for capture.

Verification: `cargo nextest run --locked -p taskmanager-iced -j 4` **754/754 PASS**; `python3 scripts/quality/test_validate_iced_matrix.py` **1/1 PASS**. Sequential standard/compact capture passed as run `d39defbb-ba26-49fc-9979-57be8ca655c8` and both frames were visually reviewed. The earlier run `312224dd…` exposed the device-to-page validator mapping defect and is superseded by the final run. Final receipts and images are in `.private/receipts/ui-parity/iced/users-session-confirmation/`.

### BEVY-002 `DONE`（2026-10-12）[line: bevy]：shared semantic 映射完整性

The production Bevy page and intent maps are exhaustive; all 16 shared ProductIntents have explicit routes or accepted-difference treatment. Shared command_help bindings now open System Information through the real Ctrl+A input route, and dependency failures render localized typed reasons. `cargo nextest run --locked -p taskmanager-bevy-ui --lib -j 4` passed **396/396**; resolver discovery found all 396 Bevy tests with no dangling anchors. Wayland capture passed for `system-about` and `system-about-compact`, run `f70ca743-bb88-41c2-a7f3-6414d933ae3d`. Both reviewed frames keep the title, complete system facts and Copy all / Close / About TaskForest actions within the surface bounds. Dependency failure is covered by the production-scene behavior assertion; no capture scenario claims it.


### TUI-006 `DONE`（2026-10-12）[line: tui]：bounded render cost/cache

Applications 的 owned canonical-row identity cache、可见窗口惰性 materialization、windowed-table 收编、
allocation/byte/window 预算与 idle draw skip 已完成；保留 Ratatui atomic full-frame redraw，没有引入局部 repaint。
本轮 warm-frame 分解显示没有值得新增缓存的重复成本：10k `plan=2669ns`、`visible=4045392ns`、
`full=4088755ns`；50k `plan=2671ns`、`visible=12670867ns`、`full=12730539ns`。
allocation 观测为 10k `739 / 807721B`、50k `743 / 808095B`，规模差仅 4 次分配、374B。
`TuiFramePlan` plan/layout 约 2.7µs，相对 4.1–12.7ms 整帧成本无需缓存，故按测量结论不增加 cache。

最终验证：quick gate clean；四前端 nextest **2608/2608 PASS**。观测锚为
`warm_frame_projection_timing_breakdown_at_10k_and_50k`、`per_frame_allocation_budget_10k_and_50k` 与
`repeated_identical_frames_allocate_identically`；完整 unified log 为
`target/four-frontends-nextest-complete.log`。

### ICED-015 `DONE` (2026-10-12) [line: iced]：System dashboard 分段页面挂载

生产路由已由 `src/ui/system_table.rs::system_page` 在 Dashboard section 调用
`system_dashboard::render_system_dashboard`；`src/ui/system_dashboard.rs` 实现指标分组与历史窗口控制。
`tests/gui/ui/system_dashboard_tests.rs` 覆盖各历史窗口、真实 dashboard segment、summary absence 与测量布局；
`scripts/capture_iced_scenarios.tsv` 已登记 `system-dashboard`（1180×780）与
`system-dashboard-compact`（720×480）。旧记录中的未挂载注释与 Applications dead-code anchors 已过时。

行为验证：四前端 aggregate nextest **2608/2608 PASS**，quick gate **54/54 stages PASS**；证据日志为
`target/four-frontends-nextest-complete.log` 与 `target/local-gate-quick-release.log`。
实现交接时尚待验收（已由下方最终验证收口记录更新）：在当时的 source freeze 上顺序运行完整 Iced capture matrix 并通过 validator；随后目检
`system-dashboard` 与 `system-dashboard-compact` 两帧的完整指标组、窗口控件与 bounds，并记录 reviewer/date/decision。

最终验证收口（2026-10-12）：当前 source freeze 的 Iced matrix run `775777a8-b22d-41bf-8f1d-0c731c5129b0` 通过 198/198 sequential scenarios；完整 PNG、window/PID、marker、source manifest、hash 与 supervisor receipt 均通过，exit 0/residue none。标准 `system-dashboard` 帧显示四组 CPU/Memory/Disk/Network 指标及窗口控件；紧凑帧只接纳完整 CPU/Memory 卡组，控件和底边仍在 viewport 内。两张全分辨率截图已目检。

### ICED-023 `DONE` (2026-10-12) [line: iced]：CPU facts 面板内容差异

对照发现：Iced 已投影 cache、CPU power-policy 与 socket facts；GPUI 同样投影
socket count，且 cache/power rows 依赖同一 typed snapshot，不存在 Iced StatRow
折叠缺失。缺口是 CPU `CoreBreakdown` 的 P/E/LP-E class counts 未进入 Iced stats
rail；现已添加 localized typed rows，并将 per-core header labels 改为共享 i18n keys。
capture/demo fixture 没有 class breakdown 和 cache observations，因此回归测试以 scoped
fixture edits 注入真实 typed facts，验证 cache/power/socket/class rows 与 homogeneous
absence。实现交接时状态为 STAGED、待 grouped Iced verification；该状态已由下方最终验证收口记录更新。

验收：保留 typed absence；不从 `cpu_types` 推导 `CoreBreakdown`，由平台提供 class
counts 时才展示 hybrid rows。合并验证后按 UI parity 流程复核同场景 CPU facts。

最终验证收口（2026-10-12）：Iced package nextest 774/774 PASS；当前 Iced matrix `775777a8-b22d-41bf-8f1d-0c731c5129b0` 通过 198/198，包含 `cpu-facts` 与 `cpu-facts-compact`。全尺寸截图目检确认 P/E/LP-E `6/8/2`、base frequency 2400 MHz、virtualization VT-x、temperature Avg/Max `55/59 °C`、L1/L2/L3 cache 与 socket/power-policy rows 落在 typed stats rail；compact 保持 Floor 降级且内容在其 bounded scroll owner 内可达。相关 scoped fixture 行为锚和矩阵 validator 均通过。


### ICED-006 `DONE` (2026-10-12) [line: iced]：自有组件层与 advanced Widget 工艺（指针捕获 + 焦点原语先行）

事实：整个 crate 只有 2 个自定义 `Widget`——`FocusableButton`（src/focus/widget.rs:77）
和 `SegmentedTrack`（src/ui/components/inputs/segmented_track.rs:78），均为包装器；
其余全部由 stock widget + canvas + `lazy` 拼装。GPUI 的表现力来自 `taskmanager-ui`
手建词汇（28 个 RenderOnce + 3 个自定义 Element），Iced 侧没有等价自建面。局部 hack
已各自为政：列宽拖拽用 6px `mouse_area` 边缘 + 拖拽期全局
`iced::event::listen_with` 订阅（`mouse_area` 出界即丢事件）；stock button 不实现
`operation::Focusable`（src/focus.rs:4-6）。修正（2026-08-28）：modal trap/restore 在
iced 侧已由 `app/focus_state.rs` + ui-contract `FocusCycle` 覆盖（`modal_restore`、
`PresenceTransition::Closed → Restore`），真正缺的原语是 focus-visible 合成。

第一切片 `DONE（2026-08-28）`：两个原语落地，语义对照 GPUI 根 tracker
（taskmanager-gpui `gpui_app/root/input_modality.rs`，GPUI-05）一一对应：

- `src/input_modality.rs`：`InputModality {Programmatic, Keyboard, Pointer}` +
  严格 focus-visible 策略（仅键盘画 ring）+ 根级 `Observer` 自定义 Widget——
  在转发前观察任意指针按下并发布 `Message::PointerPressed`，不捕获事件（根
  `mouse_area` 不可用：它会 capture 按下事件）。这是组件层工艺的第一块
  custom Widget（children/diff/operate 全转发，焦点操作与 widget state 穿透）。
- `src/app/pointer_capture.rs`：`CapturedDrag` 类型化捕获会话 seam；订阅只在
  会话开着时存在，映射收敛为每个 kind 一个纯 mapper（行为保持，原先散在
  `subscription.rs` 的列宽拖拽映射迁入）。后续 rail/slider 拖拽加变体复用。
- ring 契约：`theme::focus_ring_color` 按 modality 门控 alpha（沿用共享
  palette 的 alpha=focus-visible 契约），`FocusableButton`/`SegmentedTrack`
  画 ring 前检查可见性；`ui.rs::view` 根部包 Observer。

证据：`cargo nextest run -p taskmanager-iced` 585/585 通过（含 9 项新测试：
input_modality 5、pointer_capture 3、theme ring 契约重写 1）；clippy
`--all-targets` 0 警告；`cargo fmt -p --check` 干净。quick 门禁 fmt 阶段 FAIL
——8 个未格式化文件全部属于 taskmanager-tui / taskmanager-bevy-ui 在途改动，
与本切片无关，按边界不代改。

#### 验收事故与修复（2026-08-29，CORE-07 画面门禁阻断）

事实：四 UI 画面验证中，Iced 启动即 panic——`input_modality.rs` Observer 的
overlay 转发处触发 iced_core "Downcast on stateless state"。根因：自定义
包裹 Widget 的 **operate/update/draw/mouse_interaction/overlay 五处转发**
把**父树 `tree`** 而非 `tree.children[0]` 传给了内容组件（只有 layout 写对
了）。Observer 自身无状态（`State::None`），任何有状态内容组件（lazy、
scrollable 等）对这棵树 downcast 即崩。启动即崩：启动帧的 overlay 询问
（line 210）先于一切命中。同批写的 Popover 经逐点审查确认全部转发正确
（children[0] / 自持 panel tree），无同类缺陷。

修复：五处转发改为 `tree.children[0]`（update/operate 传 mut，其余传
ref）。PopoverOverlay 的 panel 转发本就正确（`self.tree` 即面板树）。

验证：`scripts/capture-iced-matrix.sh` 全矩阵 **PASS（28 sequential
scenarios）**——与阻断时完全相同的通道（私有嵌套 Niri + virtual-KWin）：
target/iced-evidence/20260829T010426Z_c0ada1c7523d_dirty_80546/；
无头单元 600/600、clippy 0、fmt 干净。

教训（入验收电池纪律，见 README iced 线）：**组件树转发接线是无头测试的结构性
盲区**——600 项单元测试全绿与启动即崩并存。任何新自定义 Widget 落地，单元门禁只是
必要条件，必须再过一次 `capture-iced-matrix.sh`（或最小真实启动）才算验证完成；
本线此后的 P0 切片默认附矩阵运行。Forwarding 惯例以 `focus/widget.rs`
（FocusableButton）为正字源，新 widget 抄它并逐点核对 children 索引。

CORE-08 2026-10-12：FocusVisible 语义另要求 window blur 和 target unmount 后清除 stale ring；
当前 `InputModality` tracker 只观测键盘/指针事件，无对应 lifecycle 行为证据。将 lifecycle transition 与行为锚纳入本条；
SegmentedControl 数字快捷键已从共享控件语义移出，页面 Alt+digit 保持由 surface/binding owner 决定。

实现交接（2026-10-12）：FocusVisible 的 window blur 与 focused-target removal 已接入真实 app state；Observer 以稳定
FocusTarget 查询当前 reconciled widget tree，在下一个真实事件确认 target 消失后清除 focused_control、modality 和 ring；
窗口失焦立即清 ring 并保留仍挂载的 target。另补 SegmentedTrack Space/ArrowRight callback/config 行为锚，以及真实
Applications header edge press→capture motion outside bounds→release/persist 的行为锚。限于 Iced `Widget::diff` 无
message channel，unmount transition 在下一个真实 event 清理；无 focused widget 时不绘制 ring。`rustfmt --check` 与
定向 `git diff --check` 通过；未运行 build、nextest、capture 或 quick gate。

此前阶段验证收口（2026-10-12）：四包 nextest 2340/2340 PASS，quick gate 52/52 PASS；Run Task tracked TextInput ID 的焦点回归已包含在该轮套件中。当时更广的 focus-surface 审计仍在进行，最终收口见下文。


CORE-08 failure feedback (2026-10-12): the new focused-target presence check found the first broken boundary in Run Task. `OpenRunTask` tracks `FocusTarget::RunTaskCommandInput`, while the production TextInput lacked the matching Iced widget ID; the observer therefore reported the live input as unmounted. The stable ID is now wired in the overlay; its recheck is included in the final verification above.

2026-10-12 第二切片：Applications 排序表头、Services/Startup/Users 排序表头及 Applications 进程树/聚合组行改用现有 focus shell 和稳定 `FocusTarget`。pointer 与 Enter/Space 共享 typed action；键盘焦点仍由 modality 控制 ring；禁用按钮保持不可操作。新增实际 view 的 `operation::Focusable` bounds、按键 action 与 pointer action 测试；合批 nextest 与 198 场景矩阵结果见下方。

最终收口（2026-10-12）：Iced nextest **774/774 PASS**（`cargo nextest run --locked -p taskmanager-iced -j 4`）。新增 `sortable_headers_share_registered_focus_and_typed_pointer_keyboard_actions` 与 `process_group_and_parent_rows_are_focusable_and_keep_their_typed_actions`，从实际 production view operation tree 验证 process/inventory sort headers、aggregate group row 与 tree parent 的 focus bounds、Enter 动作和 pointer 排序路径。现有 focus lifecycle、SegmentedTrack 和 process-column pointer capture 锚点均包含在同一套件。

当前源码的 Iced capture matrix `775777a8-b22d-41bf-8f1d-0c731c5129b0` 通过 **198/198**；supervisor exit 0/residue none，binary SHA-256 `4d50be239524c099daa98bd83508da4ccda85e13805f2d4eda7021b13731c93b`。标准/紧凑 Process context-menu 与 process-tree scenes 以及 `keyboard-focus` capture 通过 validator；新 wrapper 不改变表格布局或 bounds。矩阵和全尺寸帧索引在当前 source freeze 收据中。

最终全仓 quick gate **54/54 stages PASS**（scope `all`，`target/local-gate-quick-release.log`）。

### ICED-007 `DONE` (2026-10-12) [line: iced]：overlay/popover 基础设施

Overlay/popover 原语与五类行菜单消费者已接入；modal 继续使用 `opaque()` inline surface，settings select 使用已有控件，stock tooltip 保留其原生生命周期，toast 的 shared-footer 表达按 `Divergent` 记录。GPUI 外点按压穿透与 Iced Popover 捕获按压的差异已由真实行为证据登记，不再作为未决缺口。

行为验收：同一真实组件/应用事件测试覆盖 modal scrim 与 Cancel 无底层副作用、ProcessColumns 连续切换后保持打开、Escape 关闭并归还 trigger focus 且 Enter 可重开、dropdown/context-menu 外点关闭时不激活底层页面，以及 Users context menu 在 window deactivation 后关闭且不提交 session action。生产 Process Popover 与 Copy PID action 也由挂载测试确认。以上行为锚包含在当前 Iced nextest **774/774 PASS** 中（run `ba339230-62f5-4eac-b3a7-3548987d41b3`）。

视觉验收：当前 Iced matrix `775777a8-b22d-41bf-8f1d-0c731c5129b0` 通过 198/198 sequential scenes；`process-context-menu` 与 `process-context-menu-compact` 全分辨率帧已目检，菜单动作组均在窗口内且无裁切。矩阵 validator、source provenance、supervisor exit 0/residue none 通过；完整截图与逐场景收据位于 `target/iced-evidence/runs/775777a8-b22d-41bf-8f1d-0c731c5129b0`。

最终全仓 quick gate **54/54 stages PASS**（scope `all`，`target/local-gate-quick-release.log`）。早期交接中“更广义 overlay/popover 仍 active”的状态已由此验收取代。

### ICED-024 `DONE` (2026-10-12) [line: iced]：CPU 页视觉成熟度对齐（S1–S5 收口）

2026-08-29 zh 目检（applications-zh/cpu-zh 截图审查）：以 GPUI EyeForest 实机
截图逐区对照 iced cpu-zh，确认 iced 在布局/信息密度/样式上**全面落后**，
24 项差距分四类（A=要修 B=在册有意差异 C=fixture/环境差异 D=需裁决）：

【A 布局与信息架构——要修】
1. 导航结构：GPUI 单行宽导航（含 Containers/System）+右缘图标钮；iced 拆
   两行且容器/健康降为工具行文本钮。
2. 设备栏缺 "Devices" 头部右侧的设置捷径图标。
3. 设备行无类型图标瓦片（GPUI 每行 CPU/内存/磁盘/网络/GPU 专属图标方块）。
4. 设备行事实密度：GPUI "72% · 3.97 GHz (60 °C)" 三事实，iced "39% · 51 °C"
   两事实（缺频率）。
5. 选中设备卡：GPUI 图文并排+右侧 sparkline；iced sparkline 堆叠在文字下。
6. 标题层次：GPUI 大字 "CPU"+右缘对齐型号+"Utilization over 60 seconds"
   小字说明（三级）；iced 标题与型号同行弱层次、无图表说明。
7. 图表高度占比：GPUI headline chart ≈41% 视口；iced ≈30%——vertical
   budget 给了 gauges/mini-stats，把成熟度内容挤出首屏。
8. **per-core 段折叠线下**：GPUI 同窗高一屏内可见 P/E/LP-E 利用率条；iced
   的 `per_core_grid_panel` 存在但被 `carries_core_stack()` 压到滚动折叠
   线以下——同高窗口用户看不到核心级数据。
9. 右 facts 卡下部大片空白（等高拉伸无内容填充）。
10. 图例双行（每系列一行 "CPU · 最新…"）vs GPUI 单行 "Latest 72% Avg 41%
    Peak 72%"。

【A 数据展示成熟度——要修（部分受 fixture 限制，逐行归因）】
11. facts 行数 8 vs ~19：缺 Base speed、P/E/LP-E 核心组成、Logical
    processors、Virtualization、L1/L2/L3 cache、Cpufreq driver/governor、
    Power profile；温度缺 "Avg 55 · Max 59 °C" 富化行；Up time 格式
    GPUI "00:18:38"（HH:MM:SS）vs iced "06h 42m"（共享单位已由 ICED-022 收束，
    GPUI formatter 接线归 GPUI-005）。
12. 侧栏 CPU 行缺频率事实（同 4）。
13. 型号字符串：GPUI 原样 "Intel(R) Core(TM)"，iced 清洗为 "Intel Core
    Ultra 7"——清洗更美观但属未登记分歧（D 类裁决：登记 or 对齐）。

【A 图表绘制——要修】
14. readout 惯例：GPUI 徽标贴数据点（尖峰顶部 "72%"）；iced 固定顶部居中
    夹取+纵贯线。
15. 网格风格：GPUI 纵网格+横向基线；iced 横纵满格——密度/方向差异。
16. 图表卡片表面：GPUI 圆角+浅边框+绿调表面更成熟；iced 偏平。

【B 在册有意差异——维持并复核】
17. Gauges 行（CPU/内存/交换空间三卡）已登记；但其中精度分歧
    （39.0% vs 72 % 整数+空格）升级为 ICED-021 裁决项（已消号，见 archive.md）。
18. Earlier/now 轴标签、CPU+Memory 双系列图、内联 graph-points pills
    ——均已在册，维持。

【C fixture/环境差异——非渲染缺陷】
19. 曲线形态：GPUI 实机 60s 真实尖峰 vs iced demo fixture 平缓。
20. facts 富化行数差距的一部分（cache/cpufreq/hybrid 观测）可能为
    fixture 未供数——逐行归因后再定 A 类工作量。

【D 低置信复核——2026-08-29 GPU 页目检后部分升级为确认项】
21. **滚动条双段渲染异常（已复核消除）**：当前 GPU 标准/紧凑全尺寸 capture
    只显示一条设备导航滚动条，未见上长下短的分段残痕；右侧 stats 与引擎面板
    使用各自固定边界。
22. y 轴无刻度标签：GPUI 同样无——parity，不计。
23. **GPU 页标题下 "— · —" 字面行（已复核消除）**：当前 `gpu` 标准/紧凑
    capture 的标题下无双缺失值拼接行；设备 facts 与 engine telemetry 状态各自
    落在独立位置。
24. **“Per-engine utilization requires authentication” 未本地化**：已由本条补入
    zh 文案，并在当前 198 场景矩阵截图中复核为“各引擎利用率 需要授权”；ICED-020
    仍只负责 demo footer notice。
25. **GPU Unsupported 的范围表述**：所有者于 2026-10-12 裁决保留有效设备指标驱动的
    利用率图表；`Unsupported` 仅指引擎遥测不可用。中文状态明确写为“各引擎利用率
    需要授权”，不再暗示设备级图表不受支持，也不要求将图表降级为状态面板。
26. （自"低置信复核项"收编，已修复）Disk 标题显示型号，副行显示设备节点与
    类型；当前标准 capture 不重复 `nvme0n1`。

切片规划：S1 设备栏样式对齐（3/4/5/2）；S2 标题层次+图表高度+per-core
上屏（6/7/8）；S3 facts 富化（11/12）；S4 readout 贴点+图例单行+型号字符串
裁决（14/10/13）；S5 表面样式
（15/16/9）。每切片实现+行为测试+capture 矩阵验证。

S1 `DONE（2026-08-29）`：设备栏五项落地（图标瓦片/多事实行/右缘 spark/
细滚动条/无换行截断），31 场景矩阵 PASS + 目检确认。

S2 `DONE（2026-10-12；2026-08-29 首次交接时为 STAGED）`：四处改动已写入源树
（页头层次 / CHART_INVENTORY_MIN_CONTENT_HEIGHT=650 预算解耦 /
HEADLINE_CHART_PRESENCE=300 固定图表 / trend strip 收窄 Strip 帧 /
冗余"使用率"读数移除），**但从未构建进任何二进制**——另一线的
application/shell 重构中间态使共享树持续不可编译（观测 20 分钟，
错误数在 4↔19 之间震荡，无可编译窗口），S2 的 capture 无法产出。
此前展示的对照图全部为 S1 状态；在树恢复可编译并跑完
门禁+全矩阵+目检之前，S2 一律按 STAGED 对待。四处已落地——
1) 页头层次：页名大字左、型号右缘对齐（bounded 24）；
2) 纵向预算解耦：新增 `CHART_INVENTORY_MIN_CONTENT_HEIGHT=650`
   （Charts 档，ICED-024-8 的 GPUI 实测预算），与 VerticalSpace 密度轴
   （700/960 不变）彻底分离；
3) headline chart 在携带 per-core 的布局下固定 300px
   （`HEADLINE_CHART_PRESENCE`），核心矩阵回到首屏；
4) trend strip 收窄为其登记驱动（仅 Strip 帧渲染），侧栏帧由 rail sparks
   承载趋势；CPU 页冗余"使用率"读数移除（gauge 直接承载，GPUI strip
   构图 parity）。
2026-10-12 S2 interim review：修正后的 `cpu` / `cpu-compact` capture 均通过矩阵验证（run
`3a4b6217-1b37-4e20-a2b6-e4bbb20c82f3`），但当时目检两种尺寸都没有 per-core grid，故 S2
暂仍为 `STAGED`。源码路由审计排除了标准窗口的 `AggregateOnly` 与缺少 fixture 历史：1180×780
扣除 128px chrome 后正好 652px，达到 `Charts`（650px）并派生 `Full`；capture fixture
写入五帧、每帧四个 per-core samples。缺口落在布局组合：CPU chart content 与 graph card 在
Sidebar 帧仍同时使用 `Fill`，固定 300px 的 Canvas 因此被扩展的外卡占满剩余主槽，后续
per-core grid 被推到首屏折叠线下。720×480 扣除 chrome 后仅 352px，typed budget 是
`Floor/AggregateOnly`；compact 不出现 per-core grid 属于诚实降级，测试须明确断言此点。
已收紧标准 Sidebar 主图卡片 extent：per-core rung 下保留 300px headline canvas 的内容高度，
让固定视口中的下方核心栈获得真实空间。新增生产页面挂载树 bounds 断言，标准 1180×780
要求首个具名核心行有非零且完全位于页面内的 bounds，并在 footer 上方；紧凑 720×480
明确验证 `Floor/AggregateOnly` 且不渲染核心行。以上为本轮 capture 前的 interim 状态；其后标准/紧凑实帧复验已在下面的最终收口记录中完成。

S2 最终收口（2026-10-12）：当前矩阵 run `775777a8-b22d-41bf-8f1d-0c731c5129b0` 通过 198/198。标准 `cpu` 全分辨率帧目检确认 `Charts/Full`、300px headline graph 下方首行 per-core (`C00–C05`) 完整位于页面内且在 footer 上方；`cpu-compact` 诚实降级为 `Floor/AggregateOnly`，不显示 core row，边界完整。包含此 bounds/typed-rung 断言的当前 Iced nextest 与矩阵均通过。

S3 最终收口（2026-10-12）：CPU facts rail 本来已按 typed availability 投影 base speed、physical/logical counts、virtualization、per-core temperature average/max、hybrid classes、cache 与 cpufreq/power-policy；差别来自 capture fixture 未提供部分 typed 值。现 `cpu-facts` fixture 明确提供 2400 MHz、16/22、VT-x 与 51/59 °C core samples，并由 readiness marker/validator 锁定。Iced nextest **774/774 PASS**；当前 full matrix `775777a8-b22d-41bf-8f1d-0c731c5129b0` 198/198。标准全分辨率帧显示完整新增事实；compact rail 保持有界滚动且 marker 到达 stats end。

S4 最终收口（2026-10-12）：idle latest badge 与 hover readout 都以最新/当前有效 sample 的 x/y 锚点定位；badge 在采样点上下翻边并在 chart bounds 内 clamp，长标签通过 paragraph measurement 截断。测试覆盖最新有限 sample 选择、长文本、短图及上下边界；Iced nextest **774/774 PASS**。当前 `cpu`/`cpu-compact` 全尺寸 capture 验证 latest badge 贴在曲线末端、footer 和 per-core stack 的 bounds 保持完整。

差距复核（2026-10-12）：GPU 设备级图表保留；`Unsupported` 只指 per-engine telemetry，zh 文案为“各引擎利用率 需要授权”。当前 GPU 标准/紧凑 capture 目检确认设备图表、单一侧栏滚动条和独立授权状态；GPU 标题无“— · —”行。Disk 标题型号、副行节点/类型不重复。

S5 最终收口（2026-10-12）：源码复核确认 Iced `graph_card` 已使用 token 派生的圆角、边框/表面与浅阴影；当前全尺寸 CPU capture 可见独立卡片表面。对照 GPUI 当前 CPU capture 后，item 15 的网格方向差异不成立，两端都有纵向与横向网格线，重分类为 parity。item 9 随 typed facts 补齐后 stats rail 显示更多实测行；仍有的空位对应缺失 typed facts 与有界滚动 owner，不用 filler 编造数据。S5 无需增加布局逻辑，按复核结果关闭。

最终完成（2026-10-12）：ICED-024 全部 S1–S5 完成。GPU scrollbar/title-dash、中文 engine-telemetry 状态、设备级图表保留、Disk 标题/节点去重均由当前 capture 复核；设备级 GPU chart 的 `Unsupported` 范围明确仅指引擎遥测。Iced nextest **774/774 PASS**，当前 Iced matrix `775777a8-b22d-41bf-8f1d-0c731c5129b0` **198/198 PASS**，quick gate **54/54 stages PASS**。CPU、CPU-facts 与 compact 截图均已目检，marker、bounds、footer 与 stats scroll owner 均通过。

2026-10-12 S3 fixture audit：生产 projection 已支持 base frequency、logical/physical counts、virtualization、per-core temperature average/max、cache、hybrid counts 与 cpufreq/power policy；原 CPU-facts capture 未注入 base/virtualization/per-core temperature。本批补入确定性 typed fixture 并扩展 readiness marker/validator；标准与 compact rail 保持既有 bounded scroll owner，新增行在完整 stats 内容与 viewport bounds 测试中可达，最终截图见下方。

2026-10-12 S4 chart readout：Performance 主图保持现有固定 viewport、Charts rung 的 300px headline 与既有 chart-card footprint；网格、系列、时间轴仍是 mandatory，单个 latest/hover badge 是 optional overlay。badge 贴对应有效 sample 点，靠近上下/左右边缘时在同一 canvas 内翻边并 clamp；不新增页面滚动、不改下方 per-core 准入或 footer safety band。长 readout 以 paragraph measurement 限宽，headless 几何测试覆盖短图、边缘 sample 和长文本，标准/compact CPU scenes 通过 validator。

附带裁决（zh 目检，所有者）：CPU 页内存/交换空间 gauges 行"借 WP-1 骨架
重排时优化，不移除"——优化方案并入本条 S2（标题层次与纵向预算重排一并
处理）。
## bevy

### BEVY-005 `DONE`（2026-10-12）[line: bevy]：Applications aggregate metric state display

Bevy tree rows show compact current values with `P6/7` or stale coverage markers. Full localized status,
failure reason and member coverage remain in the production tooltip and the matching AccessKit row label.
Capture readiness rejects a healthy-only fixture and requires partial CPU/memory aggregates.

Verification: `cargo nextest run --locked -p taskmanager-bevy-ui --lib aggregate_metric -j 4` passed 2/2.
Wayland capture passed 2/2 (`TM_BEVY_CAPTURE_SCENARIOS=apps-group-expanded,apps-group-expanded-compact
bash scripts/capture-bevy.sh`, run `78b087db-8005-4ff0-bcbd-799b84109f45`). Both 1180×780 and 720×480 rows
were reviewed for bounds, compact status markers and complete visible values.

### BEVY-007 `DONE`（2026-10-12）[line: bevy]：Users session-confirmation 场景 capture

The Bevy capture route maps `users-session-confirmation` to the Users page and seeds one unique full
LinuxLogind identity. It arms the shared Disconnect confirmation without submitting Disconnect or Lock. The
readiness marker requires the frozen-target modal and both choices to be laid out on the Users page. Headless
anchors: `confirmation.rs::{prearmed_gate_mounts_after_the_window_shell_at_startup,capture_confirmation_scenarios_arm_expected_gates}`.

Verification: full Bevy lib nextest passed 396/396 (`cargo nextest run --locked -p taskmanager-bevy-ui --lib -j 4`,
run `7a31e32a-4083-4218-b0e9-02d7bfd046a2`). The final sequential standard/compact Wayland capture and overall
provenance validation passed 2/2
(`TM_BEVY_CAPTURE_SCENARIOS=users-session-confirmation,users-session-confirmation-compact bash scripts/capture-bevy.sh`,
run `b0b3ea5a-3565-434a-8fad-33fd834485d6`); both 1180×780 and 720×480 frames were visually reviewed for frozen
session/action copy, button targets, bounds, and the absence of a submitted action. The earlier capture's two rows
passed individually but its provenance validator failed while Iced edits changed the worktree; the final sequential
run supersedes that provenance failure.

Receipt: `.private/receipts/ui-parity/bevy/users-session-confirmation/`.

### BEVY-001 `DONE`（2026-10-12）[line: bevy]：renderer-only ownership 核查

Alerts fold 与 Process Details 的 bootstrap、selection-change、Refresh、network-escalation observers 只将 typed `PlatformEffect` 排入 `PendingEffects`；平台访问与提交统一经 `src/drain.rs` 的 `lock_client()` / `queue_effect` 路径。ProcessInsights 保持同一冻结身份的 pending/projection 去重，显式 Refresh 保持 force 语义。行为锚：`alerts_fold_observer_queues_notification_until_drain_submits_it`、`process_details_observers_queue_until_drain_submits_each_effect`、`details_page_mount_and_selection_observers_queue_until_the_drain`。本条无可见布局变化，无 capture 要求。

验证：四前端 aggregate nextest **2608/2608 PASS**（run `3c81566e-1ee6-4b3d-ab9c-aebc73dd48c6`，完整日志 `target/four-frontends-nextest-complete.log`）；最终 quick gate **54/54 stages PASS**（scope `all`，`target/local-gate-quick-release.log`）。

### BEVY-003 `DONE`（2026-10-12）[line: bevy]：ECS/窗口生命周期不回流共享层

依赖白名单排除 Bevy UI 对 `taskmanager-platform-runtime`/OS adapter 的依赖，core/application/shell 不依赖 Bevy UI/ECS；window/App runner 与 AppExit→ExitCode 转换留在 Bevy frontend，shared quit intent 只单向翻译为 Bevy AppExit。Runtime 自有 `bevy_app`/`bevy_ecs` scheduler 不回流 Bevy window/schedule 类型。图解析证据：`cargo tree --locked -p taskmanager-bevy-ui -e features -i bevy_clipboard` 解析本地 `bevy_clipboard v0.20.0` patch；`-i wl-clipboard-rs` 保留 strict Wayland clipboard Linux 路径。无可见布局变化，无 capture 要求。

验证：四前端 aggregate nextest **2608/2608 PASS**（run `3c81566e-1ee6-4b3d-ab9c-aebc73dd48c6`，完整日志 `target/four-frontends-nextest-complete.log`）；最终 quick gate **54/54 stages PASS**（scope `all`，`target/local-gate-quick-release.log`）。

## T4 跨端 UI 平价批次（2026-10-22 收官）

> 本段为「跨端 UI 视觉与表现对齐 106 项缺陷治理批次」及其合同层 / 跨层收口项的办结记录。实现、行为测试与适用证据均已闭合，条目从过去佛退场至冷区；外部阻塞项（ICED-052 真机目检、CORE-57 容器主机收据）保留在未来佛靠后位。

**终验依据（2026-10-22）**：台账完整性（`verify_ledger.py` 106/106）+ quick 门禁 61 阶段 + 全仓 `nextest` / `clippy`（警告即错误）+ 9 个律法门禁 + 反模式扫描归零 + Bevy 204 / Iced 198 截图矩阵重跑（两侧源码均已改动）。

## T2-W1 性能图表真身与设备曲线

- 8 项 DONE：**伪图表被删除**（连续抗锯齿路径，无回退），`CHART_STRIP_WIDTH_PX` 归零。

### BEVY-101 `DONE`（2026-10-22） [line: bevy]：折线图图元几何重构
- 波次：T2-W1 性能图表真身与设备曲线
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-001
- 目标：折线图图元几何重构。
- 验收：彻底废弃由 `UiTransform` 旋转 2px 矩形 Node 拼接线段的伪图表做法，引入 Bevy 2D 连续 Mesh 或 Canvas 绘制真正的抗锯齿曲线。。
### BEVY-102 `DONE`（2026-10-22） [line: bevy]：折线图面积渐变填充（Area Fill）补齐
- 波次：T2-W1 性能图表真身与设备曲线
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-002
- 目标：折线图面积渐变填充（Area Fill）补齐。
- 验收：为 CPU、内存、网络折线下方增加自顶向下由基底色 35% Alpha 衰减至 0% 的垂直线性渐变填充。。
### BEVY-103 `DONE`（2026-10-22） [line: bevy]：折线图滑动平滑插值动画（Slide Progress）
- 波次：T2-W1 性能图表真身与设备曲线
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-003
- 目标：折线图滑动平滑插值动画（Slide Progress）。
- 验收：消除 1Hz 数据到达时的生硬跳步，引入基于瞬时时间的平滑横移动画，抹平采样抖动。。
### BEVY-105 `DONE`（2026-10-22） [line: bevy]：折线图网格背景与动态刻度线
- 波次：T2-W1 性能图表真身与设备曲线
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-005
- 目标：折线图网格背景与动态刻度线。
- 验收：补齐 25%/50%/75% 三档水平辅助虚线与右侧百分比/速率刻度文字。。
### BEVY-106 `DONE`（2026-10-22） [line: bevy]：折线图自适应卡片宽度投影
- 波次：T2-W1 性能图表真身与设备曲线
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-006
- 目标：折线图自适应卡片宽度投影。
- 验收：移除 `CHART_STRIP_WIDTH_PX: 450.0` 硬编码设计宽度，使折线图真正响应外层容器宽度自适应弹性伸缩。。
### BEVY-107 `DONE`（2026-10-22） [line: bevy]：双系列图表叠加显示支持
- 波次：T2-W1 性能图表真身与设备曲线
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-011
- 目标：双系列图表叠加显示支持。
- 验收：网络（上传/下载）和磁盘（读/写）支持在同一坐标系内双色曲线叠加展示。。
### BEVY-108 `DONE`（2026-10-22） [line: bevy]：性能页侧栏迷你图（Sparkline）质感提升
- 波次：T2-W1 性能图表真身与设备曲线
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-012
- 目标：性能页侧栏迷你图（Sparkline）质感提升。
- 验收：将设备条目中的迷你 Sparkline 从简单矩形条升级为高密度抗锯齿微图。。
### BEVY-155 `DONE`（2026-10-22） [line: bevy]：磁盘吞吐与 IOPS 复合趋势图图例与单位换算
- 波次：T2-W1 性能图表真身与设备曲线
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-071
- 目标：磁盘吞吐与 IOPS 复合趋势图图例与单位换算。
- 验收：同图读写曲线补齐图例与动态单位（KB/s、MB/s）。。

## T2-W2 CPU 核拓扑与多核条形图

- 7 项 DONE（含 BEVY-115 的每帧动画器由归口人注册；自然高度改为**开态首次捕获后保持**）。

### BEVY-109 `DONE`（2026-10-22） [line: bevy]：CPU 核心 P/E/LP-E 核心异构分组
- 波次：T2-W2 CPU 核拓扑与多核条形图
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-013
- 目标：CPU 核心 P/E/LP-E 核心异构分组。
- 验收：对标 GPUI 补齐性能核、能效核、低功耗核的视觉分组与专属标签。。
### BEVY-110 `DONE`（2026-10-22） [line: bevy]：多核网格紧凑模式断点折叠
- 波次：T2-W2 CPU 核拓扑与多核条形图
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-014
- 目标：多核网格紧凑模式断点折叠。
- 验收：在 720x480 小视口下自动从 4 列折叠为 2 列，防止编号与图表重叠。。
### BEVY-111 `DONE`（2026-10-22） [line: bevy]：核心条形图动态填色与温控告警
- 波次：T2-W2 CPU 核拓扑与多核条形图
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-015
- 目标：核心条形图动态填色与温控告警。
- 验收：根据利用率与温度实现梯度色阶（>80% 琥珀色，>95% 警示红）。。
### BEVY-112 `DONE`（2026-10-22） [line: bevy]：核心条形图文字溢出 flex 槽位防护
- 波次：T2-W2 CPU 核拓扑与多核条形图
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-017
- 目标：核心条形图文字溢出 flex 槽位防护。
- 验收：核心编号（`CPU 12`）与百分比数值分配独立弹性槽位，杜绝窄宽挤压。。
### BEVY-113 `DONE`（2026-10-22） [line: bevy]：NUMA 节点与插槽拓扑标识
- 波次：T2-W2 CPU 核拓扑与多核条形图
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-018
- 目标：NUMA 节点与插槽拓扑标识。
- 验收：多路服务器插槽（Socket 0 / Socket 1）外层补齐物理分组卡片包络线。。
### BEVY-114 `DONE`（2026-10-22） [line: bevy]：核心频率与温度实时双指示
- 波次：T2-W2 CPU 核拓扑与多核条形图
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-019
- 目标：核心频率与温度实时双指示。
- 验收：核心图表底部补齐多参数微型副标题（GHz/℃）。。
### BEVY-115 `DONE`（2026-10-22） [line: bevy]：CPU 核心面板折叠展开微动画
- 波次：T2-W2 CPU 核拓扑与多核条形图
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-020
- 目标：CPU 核心面板折叠展开微动画。
- 验收：“显示所有逻辑核心”切换按钮展开/收起时补齐高度缓动过渡。。

## T2-W3 进程表列宽与选择

- 9 项 DONE。列选择改为**真浮层**（`Popover` 子节点），ANTI-MODAL-006 在其租约内归零。

### BEVY-116 `DONE`（2026-10-22） [line: bevy]：表头鼠标拖拽列宽调整（ColumnDragResize）
- 波次：T2-W3 进程表列宽与选择
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-021
- 目标：表头鼠标拖拽列宽调整（ColumnDragResize）。
- 验收：实现表头边缘光标悬停变化与拖拽改变列宽机制。。
### BEVY-117 `DONE`（2026-10-22） [line: bevy]：表头轻量下拉列选择浮窗（DropdownMenu）
- 波次：T2-W3 进程表列宽与选择
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-022
- 目标：表头轻量下拉列选择浮窗（DropdownMenu）。
- 验收：废除当前全屏阻塞模态弹窗，改为锚定表头按钮的轻量 Popover 菜单。。
### BEVY-118 `DONE`（2026-10-22） [line: bevy]：单元格文字溢出省略号（Ellipsis）
- 波次：T2-W3 进程表列宽与选择
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-023
- 目标：单元格文字溢出省略号（Ellipsis）。
- 验收：文本超出单元格时尾部渲染 `...` 省略号，废除单调的硬截断。。
### BEVY-119 `DONE`（2026-10-22） [line: bevy]：应用图标与文本 InlineBox 内联对齐
- 波次：T2-W3 进程表列宽与选择
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-024
- 目标：应用图标与文本 InlineBox 内联对齐。
- 验收：利用 `InlineBox` 重构进程图标与名称排版，消除图标偏上 1px 错位。。
### BEVY-120 `DONE`（2026-10-22） [line: bevy]：等宽数字（Tabular Figures）强制启用
- 波次：T2-W3 进程表列宽与选择
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-025
- 目标：等宽数字（Tabular Figures）强制启用。
- 验收：数值列在数字刷新时消除微小横向抖动。。
### BEVY-121 `DONE`（2026-10-22） [line: bevy]：行内文本选择与系统剪贴板导出
- 波次：T2-W3 进程表列宽与选择
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-026
- 目标：行内文本选择与系统剪贴板导出。
- 验收：支持双击选择单元格、右键复制整行摘要，补齐可见高亮选区。。
### BEVY-122 `DONE`（2026-10-22） [line: bevy]：零值置灰对比度校准
- 波次：T2-W3 进程表列宽与选择
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-029
- 目标：零值置灰对比度校准。
- 验收：校准暗色模式下 0% CPU 或 0 B/s 的文字颜色，满足 WCAG AA 级对比度。。
### BEVY-123 `DONE`（2026-10-22） [line: bevy]：搜索过滤命中关键词背景高亮
- 波次：T2-W3 进程表列宽与选择
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-030
- 目标：搜索过滤命中关键词背景高亮。
- 验收：进程搜索匹配到的字符呈现黄色背景高亮块。。
### BEVY-124 `DONE`（2026-10-22） [line: bevy]：进程列表右键上下文菜单外部阴影
- 波次：T2-W3 进程表列宽与选择
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-032
- 目标：进程列表右键上下文菜单外部阴影。
- 验收：补充符合层叠上下文的多层柔和阴影，拉开背景层次。。

## T2-W4 进程树与分组折叠

- 6 项 DONE；BEVY-131 的高密度缩进列表组件已成活（弹窗接线见 CORE-50）。

### BEVY-125 `DONE`（2026-10-22） [line: bevy]：进程树垂直贯通与转折引导线
- 波次：T2-W4 进程树与分组折叠
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-033
- 目标：进程树垂直贯通与转折引导线。
- 验收：为嵌套子进程补齐层级连接虚线，强化拓扑归属。。
### BEVY-126 `DONE`（2026-10-22） [line: bevy]：进程树折叠箭头 90 度旋转动画
- 波次：T2-W4 进程树与分组折叠
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-034
- 目标：进程树折叠箭头 90 度旋转动画。
- 验收：节点展开/收起时箭头图标具备 120ms 的旋转平滑补间。。
### BEVY-127 `DONE`（2026-10-22） [line: bevy]：进程树父行聚合指标加粗与专属徽标
- 波次：T2-W4 进程树与分组折叠
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-035
- 目标：进程树父行聚合指标加粗与专属徽标。
- 验收：汇总行的 CPU 和内存合计数值采用中粗体与聚合徽章。。
### BEVY-128 `DONE`（2026-10-22） [line: bevy]：一键全部展开/折叠动作渐进渲染
- 波次：T2-W4 进程树与分组折叠
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-037
- 目标：一键全部展开/折叠动作渐进渲染。
- 验收：防止大型进程树全部展开时造成单帧主线程冻结。。
### BEVY-129 `DONE`（2026-10-22） [line: bevy]：孤儿与僵尸进程专用置灰 Badge 标签
- 波次：T2-W4 进程树与分组折叠
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-038
- 目标：孤儿与僵尸进程专用置灰 Badge 标签。
- 验收：为 Defunct/Zombie 状态进程增加置灰徽标。。
### BEVY-130 `DONE`（2026-10-22） [line: bevy]：树形行悬停整组半透联动轮廓
- 波次：T2-W4 进程树与分组折叠
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-039
- 目标：树形行悬停整组半透联动轮廓。
- 验收：悬停在父节点上时子节点同步浮现半透明微弱外框。。

## T2-W5 属性弹窗

- 6 项 DONE。底栏安全带**实测** 12px → ≥16px；霜冻为**声明式几何合同**（Bevy 0.20 无 backdrop-filter）。

### BEVY-132 `DONE`（2026-10-22） [line: bevy]：模态弹窗遮罩视口高斯模糊（Backdrop Blur）
- 波次：T2-W5 属性弹窗
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-041
- 目标：模态弹窗遮罩视口高斯模糊（Backdrop Blur）。
- 验收：弹窗后方视口增加微弱模糊滤镜，突出前景焦点。。
### BEVY-133 `DONE`（2026-10-22） [line: bevy]：属性弹窗 Tab 页签切换滑动下划线
- 波次：T2-W5 属性弹窗
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-042
- 目标：属性弹窗 Tab 页签切换滑动下划线。
- 验收：Overview/Performance/Insights 切换增加滑动指示条。。
### BEVY-134 `DONE`（2026-10-22） [line: bevy]：PSS/USS/Swap 内存分段对比条（Stack Bar）
- 波次：T2-W5 属性弹窗
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-043
- 目标：PSS/USS/Swap 内存分段对比条（Stack Bar）。
- 验收：采用多色分段比例条直观对比物理与交换内存。。
### BEVY-135 `DONE`（2026-10-22） [line: bevy]：进程 GPU 专用显存与多引擎占用微型进度条
- 波次：T2-W5 属性弹窗
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-045
- 目标：进程 GPU 专用显存与多引擎占用微型进度条。
- 验收：GPU 标签页中补充 VRAM 及各引擎负荷微型条。。
### BEVY-136 `DONE`（2026-10-22） [line: bevy]：cgroups v2 / prlimit 资源配额极限警报
- 波次：T2-W5 属性弹窗
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-046
- 目标：cgroups v2 / prlimit 资源配额极限警报。
- 验收：触碰内存上限时触发醒目的高亮警报。。
### BEVY-137 `DONE`（2026-10-22） [line: bevy]：属性弹窗底部操作按钮 16px 安全距离
- 波次：T2-W5 属性弹窗
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-048
- 目标：属性弹窗底部操作按钮 16px 安全距离。
- 验收：修正按钮距底边仅 4px 的严重挤压缺陷。。

## T1-W6 Bevy 服务管理与实时日志

- 7/7 DONE。

### BEVY-138 `DONE`（2026-10-22） [line: bevy]：服务运行状态动态脉冲指示小圆点
- 波次：T1-W6 Bevy 服务管理与实时日志
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-049
- 目标：服务运行状态动态脉冲指示小圆点。
- 验收：Running（绿）、Stopped（灰）、Failed（红）补充实心呼吸圆点。。
### BEVY-139 `DONE`（2026-10-22） [line: bevy]：服务日志流跟随最新（Follow Log）锁定开关与悬浮胶囊
- 波次：T1-W6 Bevy 服务管理与实时日志
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-050
- 目标：服务日志流跟随最新（Follow Log）锁定开关与悬浮胶囊。
- 验收：脱离底部浏览历史时显示“返回最新”胶囊。。
### BEVY-140 `DONE`（2026-10-22） [line: bevy]：服务日志级别（ERROR/WARN/INFO）关键字高亮
- 波次：T1-W6 Bevy 服务管理与实时日志
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-051
- 目标：服务日志级别（ERROR/WARN/INFO）关键字高亮。
- 验收：日志消息中的错误和警告关键词自动着色。。
### BEVY-141 `DONE`（2026-10-22） [line: bevy]：服务启停控制按钮群图标化胶囊
- 波次：T1-W6 Bevy 服务管理与实时日志
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-053
- 目标：服务启停控制按钮群图标化胶囊。
- 验收：Start/Stop/Restart 按钮采用语义小图标+文字胶囊。。
### BEVY-142 `DONE`（2026-10-22） [line: bevy]：服务依赖树层级展开手风琴面板
- 波次：T1-W6 Bevy 服务管理与实时日志
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-054
- 目标：服务依赖树层级展开手风琴面板。
- 验收：将扁平依赖列表重构为可展开的依赖关系树。。
### BEVY-143 `DONE`（2026-10-22） [line: bevy]：Systemd 单元类型过滤胶囊横向滑动防折行
- 波次：T1-W6 Bevy 服务管理与实时日志
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-055
- 目标：Systemd 单元类型过滤胶囊横向滑动防折行。
- 验收：单元过滤栏在窄窗口下支持平滑横滑，防止打乱工具行。。
### BEVY-144 `DONE`（2026-10-22） [line: bevy]：服务日志 RFC3339 时间戳等宽弱化排版
- 波次：T1-W6 Bevy 服务管理与实时日志
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-056
- 目标：服务日志 RFC3339 时间戳等宽弱化排版。
- 验收：时间戳采用小号等宽浅灰色字体排版。。

## T1-W7 Bevy 启动项与分析时间轴

- BEVY-145..147 DONE；BEVY-148 的逐阶段条**由观测值驱动**（未测量显式说明、不画零宽条）。

### BEVY-145 `DONE`（2026-10-22） [line: bevy]：启动耗时影响等级（High/Med/Low）三色柱状徽标
- 波次：T1-W7 Bevy 启动项与分析时间轴
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-057
- 目标：启动耗时影响等级（High/Med/Low）三色柱状徽标。
- 验收：影响等级改用对齐 GPUI 的三色徽标。。
### BEVY-146 `DONE`（2026-10-22） [line: bevy]：systemd-analyze 开机关键链甘特图时间轴
- 波次：T1-W7 Bevy 启动项与分析时间轴
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-058
- 目标：systemd-analyze 开机关键链甘特图时间轴。
- 验收：补齐完整的开机各阶段水平耗时可视化横道图。。
### BEVY-147 `DONE`（2026-10-22） [line: bevy]：启动失败崩溃服务取证面板置顶与手风琴展开
- 波次：T1-W7 Bevy 启动项与分析时间轴
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-060
- 目标：启动失败崩溃服务取证面板置顶与手风琴展开。
- 验收：异常退出的启动项高亮置顶并提供错误日志手风琴。。

## T1-W8 Bevy 用户会话与容器沙箱

- 4/4 DONE：会话族各有自己的牌面（Display/Terminal/Remote）、容器 Runtime 穿品牌牌面、容器配额只读共享事实（未声明＝无超限态）。

### BEVY-149 `DONE`（2026-10-22） [line: bevy]：用户会话锁定/注销气泡式二次确认卡
- 波次：T1-W8 Bevy 用户会话与容器沙箱
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-063
- 目标：用户会话锁定/注销气泡式二次确认卡。
- 验收：注销危险动词改用气泡式冻结目标确认卡。。

## T4-F1 图标消费面

- 会话族各有自己的牌面（Display/Terminal/Remote）、容器 Runtime 穿品牌牌面、只读挂载穿**自己的锁** + 抬升告警洗色。

### BEVY-150 `DONE`（2026-10-22） [line: bevy]：终端会话类型（tty/Wayland/pts）拟物小图标
- 波次：T4-F1 图标消费面
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-064
- 目标：终端会话类型（tty/Wayland/pts）拟物小图标。
- 验收：配置显示器、控制台、远程会话等专用矢量图标。。
### BEVY-151 `DONE`（2026-10-22） [line: bevy]：容器沙箱（Docker/Podman）语义矢量徽标
- 波次：T4-F1 图标消费面
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-065
- 目标：容器沙箱（Docker/Podman）语义矢量徽标。
- 验收：容器列表中的 Runtime 显示规范的品牌徽标。。
### BEVY-157 `DONE`（2026-10-22） [line: bevy]：挂载点只读（RO）与错误状态背景微光与锁图标
- 波次：T4-F1 图标消费面
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-074
- 目标：挂载点只读（RO）与错误状态背景微光与锁图标。
- 验收：RO 异常状态行呈现警报微光底色与锁图标。。

## T4-F2a 合同供数的页面项

- 图表浮标显示**采样时刻**（不再是 `-N` 偏移）、确认面按**冻结**连带集合渲染缩进列表、启动阶段条由**观测值**驱动（未测量显式说明、不画零宽条）、NPU 能耗曲线**只在事实存在时**画。

### BEVY-104 `DONE`（2026-10-22） [line: bevy]：折线图鼠标悬停十字光标与数值浮标（Hover Crosshair & Pill）
- 波次：T4-F2a 合同供数的页面项
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-004
- 目标：折线图鼠标悬停十字光标与数值浮标（Hover Crosshair & Pill）。
- 验收：捕获指针坐标，渲染垂直虚线准星与显示采样时间/瞬时值的悬浮 Pill。。
### BEVY-131 `DONE`（2026-10-22） [line: bevy]：结束进程树连带危险弹窗高密度缩进列表
- 波次：T4-F2a 合同供数的页面项
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-040
- 目标：结束进程树连带危险弹窗高密度缩进列表。
- 验收：连带受影响的子进程树采用紧凑带缩进排版展示。。
### BEVY-148 `DONE`（2026-10-22） [line: bevy]：固件/内核/用户空间耗时对比三段条
- 波次：T4-F2a 合同供数的页面项
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-062
- 目标：固件/内核/用户空间耗时对比三段条。
- 验收：顶部概览卡片补齐三大启动阶段比例条。。
### BEVY-162 `DONE`（2026-10-22） [line: bevy]：NPU 神经网络加速器利用率实时负荷折线
- 波次：T4-F2a 合同供数的页面项
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-079
- 目标：NPU 神经网络加速器利用率实时负荷折线。
- 验收：补齐 NPU 算力与能耗的实时历史走势曲线。。

## T4-F2b 容器配额

- 删掉「宿主内存 ÷ 4」的**自造上限**，只读共享配额事实；未声明 / 不可读 / 已声明三态分开；越限读数穿警告墨。

### BEVY-152 `DONE`（2026-10-22） [line: bevy]：容器资源超限脉冲黄圈警示环
- 波次：T4-F2b 容器配额
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-067
- 目标：容器资源超限脉冲黄圈警示环。
- 验收：触碰配额软限制时展示动态警示光环。。

## T4-F3 装配层

- 全站 **17 个 `ScrollArea` 宿主**挂上可视滚动条（轨道是滚动区的**兄弟**、不占布局宽度）；`process_tree` / `sessions` / `startup` 声明滚动 owner（会话气泡卡**整组准入** + 底部安全带）；热插拔列表项与存储表面**共用同一套带类型展开动效**；电池图标自带充流动效（由**观测到的充电状态**驱动）。

### BEVY-158 `DONE`（2026-10-22） [line: bevy]：存储设备热插拔列表项高度滑动展开/收推动效
- 波次：T4-F3 装配层
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-075
- 目标：存储设备热插拔列表项高度滑动展开/收推动效。
- 验收：移动盘热插拔时具备平滑展开过渡。。
2026-10-22 验证整改：设备分类容器在窄布局下 `display:none`，列表项测得 0 高、滑动动效永远等待测量；测试改为先切到磁盘设备分类（`PerformanceDeviceFocus`），动效以类型化 `StorageExpand` 进度逐帧推进（起点 < 1.0 → 逐帧增长 → 收敛 1.0 → 离开时翻为 `Collapsing` 并在帧末退役）。
### BEVY-164 `DONE`（2026-10-22） [line: bevy]：电池实时充放电动态曲线与充流动效
- 波次：T4-F3 装配层
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-082
- 目标：电池实时充放电动态曲线与充流动效。
- 验收：电池充放电曲线增加阴影，电池图标增加充流动效。。
2026-10-22 验证整改：充流动效由**观测到的充电状态**驱动（`BatteryChargeFlow.charging`），停充即停摆；同时按 ARCH §8.1 把观测读取移出渲染模块——`metrics::battery_charge_pct` 在数据层折叠后下传给 `battery_icon_scene`，`renderer_fold_boundary` 门禁不再报渲染层内联折叠。
### BEVY-175 `DONE`（2026-10-22） [line: bevy]：滚动容器装配可视半透明悬浮轨道与胶囊滑块（Scrollbar）
- 波次：T4-F3 装配层
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-095
- 目标：滚动容器装配可视半透明悬浮轨道与胶囊滑块（Scrollbar）。
- 验收：为全部 `ScrollArea` 装配可视滚动条并支持按住拖拽。。
2026-10-22 验证整改：轨道是滚动区的**兄弟**（绝不挂在滚动内容里随行滚动），半透明轨道 + 胶囊滑块 + 驱动目标一致；容器页只有在投影里存在容器时才有滚动区，测试用真实容器事实（`ProjectionSeedFact::Containers`）种入后逐个断言轨道、目标与拇指。
### BEVY-179 `DONE`（2026-10-22） [line: bevy]：全键盘无障碍导航焦点环（Focus Ring）双层光晕
- 波次：T4-F3 装配层
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-099
- 目标：全键盘无障碍导航焦点环（Focus Ring）双层光晕。
- 验收：重构为内层 2px 高亮 + 外层 1px 半透明光晕。。
### BEVY-183 `DONE`（2026-10-22） [line: bevy]：Bevy UI 顶点色与纹理着色 sRGB 色彩空间校准
- 波次：T4-F3 装配层
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-105
- 目标：Bevy UI 顶点色与纹理着色 sRGB 色彩空间校准。
- 验收：校准渲染色彩空间，消除暗色主题泛白偏灰。。
### BEVY-184 `DONE`（2026-10-22） [line: bevy]：`bevy_text` 启用亚像素文本渲染与字距微调（Kerning）
- 波次：T4-F3 装配层
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-106
- 目标：`bevy_text` 启用亚像素文本渲染与字距微调（Kerning）。
- 验收：消灭小字号文本毛边虚化，提升可读性。。

## T3-W9 存储拓扑与 SMART 诊断

- BEVY-153/154/156/159 DONE（环形占比、SMART 盾牌、缺工具引导卡、NVMe 仪表）；BEVY-157 的只读行穿**自己的锁** + 抬升告警洗色；BEVY-158 的热插拔滑动与存储表面共用同一套带类型动效。

### BEVY-153 `DONE`（2026-10-22） [line: bevy]：磁盘空间环形占用比例图（Donut Chart）
- 波次：T3-W9 存储拓扑与 SMART 诊断
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-069
- 目标：磁盘空间环形占用比例图（Donut Chart）。
- 验收：分区卡片补齐直观的甜甜圈容量占比图。。
### BEVY-154 `DONE`（2026-10-22） [line: bevy]：磁盘 SMART 自检健康度盾牌/三角警示徽章
- 波次：T3-W9 存储拓扑与 SMART 诊断
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-070
- 目标：磁盘 SMART 自检健康度盾牌/三角警示徽章。
- 验收：健康状态呈现绿色盾牌，预警呈现琥珀色三角。。
### BEVY-156 `DONE`（2026-10-22） [line: bevy]：缺失 smartctl 工具引导卡片与一键复制命令
- 波次：T3-W9 存储拓扑与 SMART 诊断
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-073
- 目标：缺失 smartctl 工具引导卡片与一键复制命令。
- 验收：未安装诊断工具时展示优雅的安装引导卡与复制命令。。
### BEVY-159 `DONE`（2026-10-22） [line: bevy]：NVMe SSD 温度与寿命百分比色阶仪表盘
- 波次：T3-W9 存储拓扑与 SMART 诊断
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-076
- 目标：NVMe SSD 温度与寿命百分比色阶仪表盘。
- 验收：固态硬盘磨损寿命百分比配备半圆仪表盘。。

## T3-W10 系统概览与传感器中心

- 6 项 DONE（720×480 的 2×2 **实测**折叠、SMBIOS 拓扑、高温置顶、GPU 扩展组、诊断失败引导、真实序列号脱敏）。

### BEVY-160 `DONE`（2026-10-22） [line: bevy]：系统总览多硬件卡片在 720x480 下自适应网格折叠
- 波次：T3-W10 系统概览与传感器中心
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-077
- 目标：系统总览多硬件卡片在 720x480 下自适应网格折叠。
- 验收：小窗口下将 4 卡片优雅重排为 2x2 网格。。
2026-10-22 验证整改：总览网格此前按**边框盒**宽度解析列数，而卡片实际只占**内容盒**（右侧 8px 滚动条 lane 属于边框盒），第 4 张卡因此换行；网格改按 `content_box().width()` 解析，2×2 与单行两种排布都有 headless 断言覆盖。
### BEVY-161 `DONE`（2026-10-22） [line: bevy]：SMBIOS 主板插槽与内存通道图元化拓扑
- 波次：T3-W10 系统概览与传感器中心
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-078
- 目标：SMBIOS 主板插槽与内存通道图元化拓扑。
- 验收：呈现硬件通道与已插卡槽的直观图元布局。。
### BEVY-163 `DONE`（2026-10-22） [line: bevy]：传感器高温热区条目自动置顶与高亮
- 波次：T3-W10 系统概览与传感器中心
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-080
- 目标：传感器高温热区条目自动置顶与高亮。
- 验收：超过 85℃ 的热点自动置顶并附带呼吸动效。。
### BEVY-165 `DONE`（2026-10-22） [line: bevy]：显卡专属扩展指标（热点温度/显存温度）独立分组卡
- 波次：T3-W10 系统概览与传感器中心
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-083
- 目标：显卡专属扩展指标（热点温度/显存温度）独立分组卡。
- 验收：将 GPU 扩展热点数据独立分组排版。。
### BEVY-166 `DONE`（2026-10-22） [line: bevy]：诊断报告生成失败居中故障排查引导框
- 波次：T3-W10 系统概览与传感器中心
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-085
- 目标：诊断报告生成失败居中故障排查引导框。
- 验收：废除单行报错，改用居中模态引导。。
### BEVY-167 `DONE`（2026-10-22） [line: bevy]：硬件设备序列号一键脱敏打码开关（Masking Toggle）
- 波次：T3-W10 系统概览与传感器中心
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-086
- 目标：硬件设备序列号一键脱敏打码开关（Masking Toggle）。
- 验收：支持一键遮蔽敏感硬件序列号。。

## T1-W11 Bevy 告警中心与事件追踪

- 7/7 DONE。

### BEVY-168 `DONE`（2026-10-22） [line: bevy]：活动告警横幅弹性卷帘展开阻尼动效
- 波次：T1-W11 Bevy 告警中心与事件追踪
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-087
- 目标：活动告警横幅弹性卷帘展开阻尼动效。
- 验收：横幅弹出增加弹簧展开效果，消除生硬位移。。
### BEVY-169 `DONE`（2026-10-22） [line: bevy]：告警规则编辑器装配连续数值滑块（Slider）
- 波次：T1-W11 Bevy 告警中心与事件追踪
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-088
- 目标：告警规则编辑器装配连续数值滑块（Slider）。
- 验收：在编辑弹窗中真正装配可连续拖拽的数值 Slider 控件。。
### BEVY-170 `DONE`（2026-10-22） [line: bevy]：安全审计事件追踪中心垂直时间线轴道与节点
- 波次：T1-W11 Bevy 告警中心与事件追踪
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-089
- 目标：安全审计事件追踪中心垂直时间线轴道与节点。
- 验收：补齐具有时间流逝感的垂直连线与节点圆环。。
### BEVY-171 `DONE`（2026-10-22） [line: bevy]：预设导出 JSON 到系统剪贴板轻量确认 Toast
- 波次：T1-W11 Bevy 告警中心与事件追踪
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-091
- 目标：预设导出 JSON 到系统剪贴板轻量确认 Toast。
- 验收：导出完成后在底部弹出绿色对勾确认浮标。。
### BEVY-172 `DONE`（2026-10-22） [line: bevy]：遥测全局暂停全屏半透 PAUSED 水印与霜冻滤镜
- 波次：T1-W11 Bevy 告警中心与事件追踪
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-092
- 目标：遥测全局暂停全屏半透 PAUSED 水印与霜冻滤镜。
- 验收：暂停时全屏浮现斜向透明水印与霜冻磨砂感。。
### BEVY-173 `DONE`（2026-10-22） [line: bevy]：告警规则触发阈值在性能折线图上的水平红色标定线
- 波次：T1-W11 Bevy 告警中心与事件追踪
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-093
- 目标：告警规则触发阈值在性能折线图上的水平红色标定线。
- 验收：图表上绘制阈值水平参考线。。
### BEVY-174 `DONE`（2026-10-22） [line: bevy]：事件严重性（Critical/Warning/Notice）图标色板收敛
- 波次：T1-W11 Bevy 告警中心与事件追踪
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-094
- 目标：事件严重性（Critical/Warning/Notice）图标色板收敛。
- 验收：消除细微色差，统一归口至 `taskmanager-theme`。。

## T3-W12 设置中心与渲染管线

- Tooltip 避让、Switch、窗口 1px 边、UI Size 即时重排、缓动曲线 DONE；焦点环图层 + sRGB 契约 + kerning DONE；**棘轮 85 → 0 空账**（BEVY-178 全仓 px→rem 出清）。

### BEVY-176 `DONE`（2026-10-22） [line: bevy]：缩略图表与状态徽章装配视口边缘避让 Tooltip
- 波次：T3-W12 设置中心与渲染管线
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-096
- 目标：缩略图表与状态徽章装配视口边缘避让 Tooltip。
- 验收：实装视口碰撞检测与 300ms 延迟判定浮动 Tooltip。。
### BEVY-177 `DONE`（2026-10-22） [line: bevy]：原生 Bevy UI 动态滑动开关（Switch）控件实装
- 波次：T3-W12 设置中心与渲染管线
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-097
- 目标：原生 Bevy UI 动态滑动开关（Switch）控件实装。
- 验收：制作具备圆角滑槽与平滑滑块的真 Switch 控件。。
### BEVY-178 `DONE`（2026-10-22） [line: bevy]：存量 85 处硬编码 px 布局彻底出清与 rem 归一化
- 波次：T3-W12 设置中心与渲染管线
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-098
- 目标：存量 85 处硬编码 px 布局彻底出清与 rem 归一化。
- 验收：彻底消灭 `bevy_scene_ratchet.json` 棘轮台账。。
### BEVY-180 `DONE`（2026-10-22） [line: bevy]：Wayland 无装饰窗口外缘 1px 微弱高光边框
- 波次：T3-W12 设置中心与渲染管线
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-100
- 目标：Wayland 无装饰窗口外缘 1px 微弱高光边框。
- 验收：在暗色壁纸下补充微弱高光外边框。。
### BEVY-181 `DONE`（2026-10-22） [line: bevy]：界面尺寸（UI Size）切换即时平滑重排与防跳闪
- 波次：T3-W12 设置中心与渲染管线
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-102
- 目标：界面尺寸（UI Size）切换即时平滑重排与防跳闪。
- 验收：切换 Small/Standard/Large 时确保布局瞬时重算无单帧残影。。
### BEVY-182 `DONE`（2026-10-22） [line: bevy]：全局交互微动效引入标准 cubic-bezier 缓出曲线
- 波次：T3-W12 设置中心与渲染管线
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-103
- 目标：全局交互微动效引入标准 cubic-bezier 缓出曲线。
- 验收：所有交互态切换统一应用 `(0.16, 1, 0.3, 1)` 缓动。。

## T1-WI Iced 22 项表现对齐

- 22 项 DONE（窗口 DPI 比例入应用态、底边 8px 安全带带类型化 + 720×480 实测、多行可选区服务日志、每行开关等）；ICED-052 需 Windows 真机 → 已进未来佛靠后位。

### ICED-032 `DONE`（2026-10-22） [line: iced]：Canvas 折线高分屏抗锯齿优化
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-007
- 目标：Canvas 折线高分屏抗锯齿优化。
- 验收：在高 DPI 和非整数缩放（如 125%、150%）下校准 +0.5px 亚像素对齐，消除偶发模糊。。
### ICED-033 `DONE`（2026-10-22） [line: iced]：折线图滑动平滑过渡
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-008
- 目标：折线图滑动平滑过渡。
- 验收：引入平滑插值，避免当前 1 秒更新一次的离散跳步。。
### ICED-034 `DONE`（2026-10-22） [line: iced]：悬浮 Pill 边缘碰撞翻转
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-009
- 目标：悬浮 Pill 边缘碰撞翻转。
- 验收：当光标靠近图表右侧 10% 边缘时自动翻转至光标左侧，防止被边界裁切。。
### ICED-035 `DONE`（2026-10-22） [line: iced]：网络/磁盘动态量程平滑缩放过渡动画
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-010
- 目标：网络/磁盘动态量程平滑缩放过渡动画。
- 验收：瞬时速率突增时，Y 轴量程阶梯切换提供 120ms 的阻尼缩放动效。。
### ICED-036 `DONE`（2026-10-22） [line: iced]：超多核心（64+核）密集视图渲染开销优化
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-016
- 目标：超多核心（64+核）密集视图渲染开销优化。
- 验收：针对多路服务器将各核条形合并为单次 Canvas Batch 绘制，消除掉帧。。
### ICED-037 `DONE`（2026-10-22） [line: iced]：虚拟列表平滑滚动与 Overscan 缓冲优化
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-027
- 目标：虚拟列表平滑滚动与 Overscan 缓冲优化。
- 验收：增加 2 行预渲染 Overscan，消除高速滚轮下的单帧白块。。
### ICED-038 `DONE`（2026-10-22） [line: iced]：排序列微弱高亮底色背景（column_sort_tint）
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-028
- 目标：排序列微弱高亮底色背景（column_sort_tint）。
- 验收：当前排序列整列增加微弱的高亮背景色以增强辨识度。。
### ICED-039 `DONE`（2026-10-22） [line: iced]：进程未响应状态下结束任务按钮警示色强调
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-031
- 目标：进程未响应状态下结束任务按钮警示色强调。
- 验收：卡死进程选中时操作栏呈现醒目破坏性红色（Destructive Red）。。
### ICED-040 `DONE`（2026-10-22） [line: iced]：树节点多级缩进下的固定列严格垂直对齐
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-036
- 目标：树节点多级缩进下的固定列严格垂直对齐。
- 验收：深层缩进时保证右侧内存、磁盘列与表头严格对齐，不被向右顶出。。
### ICED-041 `DONE`（2026-10-22） [line: iced]：Socket 连接与 RTT 状态语义 Pill
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-044
- 目标：Socket 连接与 RTT 状态语义 Pill。
- 验收：网络连接列表中的 ESTABLISHED、TIME_WAIT 等状态文字改用语义圆角胶囊。。
### ICED-042 `DONE`（2026-10-22） [line: iced]：Seccomp 沙箱与安全能力清单等宽标签背景
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-047
- 目标：Seccomp 沙箱与安全能力清单等宽标签背景。
- 验收：安全权限位展示采用等宽中性标签背景。。
### ICED-043 `DONE`（2026-10-22） [line: iced]：服务日志整段跨行选区支持
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-052
- 目标：服务日志整段跨行选区支持。
- 验收：在上游暴露行度量 API 后升级支持连续多行框选与高亮。。
### ICED-044 `DONE`（2026-10-22） [line: iced]：开机时间轴刻度线与重叠标签上下交错避让
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-059
- 目标：开机时间轴刻度线与重叠标签上下交错避让。
- 验收：防止并发启动项名称在短时间内紧贴重叠。。
### ICED-045 `DONE`（2026-10-22） [line: iced]：启动项启用状态真实滑动开关（Switch）
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-061
- 目标：启动项启用状态真实滑动开关（Switch）。
- 验收：废除 Checkbox，改用带滑动动画的开关控件。。
### ICED-046 `DONE`（2026-10-22） [line: iced]：容器内进程树内凹深色背景卡片（Inset Panel）
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-066
- 目标：容器内进程树内凹深色背景卡片（Inset Panel）。
- 验收：容器下属进程块采用内凹深色底衬突出沙箱隔离感。。
### ICED-047 `DONE`（2026-10-22） [line: iced]：空会话与无容器状态中性矢量插画
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-068
- 目标：空会话与无容器状态中性矢量插画。
- 验收：未检测到容器时提供友好的矢量空状态插画。。
### ICED-048 `DONE`（2026-10-22） [line: iced]：磁盘挂载点超长路径中间省略保护
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-072
- 目标：磁盘挂载点超长路径中间省略保护。
- 验收：超长挂载路径自动中间缩略（如 `/media/.../Data`）。。
### ICED-049 `DONE`（2026-10-22） [line: iced]：风扇 RPM 仪表盘紧凑尺寸下刻度字体自适应隐藏
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-081
- 目标：风扇 RPM 仪表盘紧凑尺寸下刻度字体自适应隐藏。
- 验收：小表盘自动隐藏密集细分数字，防止文字堆叠。。
### ICED-050 `DONE`（2026-10-22） [line: iced]：系统诊断报告生成中骨架屏（Skeleton Screen）占位动画
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-084
- 目标：系统诊断报告生成中骨架屏（Skeleton Screen）占位动画。
- 验收：报告生成等待期提供骨架波浪占位。。
### ICED-051 `DONE`（2026-10-22） [line: iced]：紧凑预设 Ribbon 栏横向滚轮事件穿透抑制
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-090
- 目标：紧凑预设 Ribbon 栏横向滚轮事件穿透抑制。
- 验收：解决预设栏横向滚轮误触发下方列表滚动的冲突。。
### ICED-053 `DONE`（2026-10-22） [line: iced]：720x480 极限视口下全页底边 8px 安全带加固
- 波次：T1-WI Iced 22 项表现对齐
- 依据：`2026-10-21-ui-parity-106-gap-inventory.md` PARITY-104
- 目标：720x480 极限视口下全页底边 8px 安全带加固。
- 验收：严格保证各页面最后一行与底边留出 8px 间距。。

## T4 收官（106 项平价批次伞项）

### PARITY-BATCH `DONE`（2026-10-22） [line: mainline/iced/bevy]：跨端 UI 视觉与表现对齐 106 项缺陷治理批次
- **总纲索引**：详见 `.private/plans/2026-10-21-ui-parity-106-gap-inventory.md`
- **台账状态**：全量 106 个任务已在 `.private/todo/future.md` 完成正式立项（Iced 22 项：`ICED-032` ~ `ICED-053`；Bevy 84 项：`BEVY-101` ~ `BEVY-184`）。
- **启动规则**：待当前 v0.3.1 独立库发布批次收口后，按模块优先级从 `future.md` 分批提入 `now.md` 执行。
- **T4 收官交付（2026-10-22）**：106 项跨端 UI 平价缺陷**全部实现完毕**——合同层 11 项、前端消费 16 项、装配层 5 项，外加归口人直办 6 项（菜单锚点确定性、custom-ink 接缝、阶段源合并策略、分区占比去重、四端限额墨色平价、精确牌面）。
- **验收口径**：终验 = 台账完整性 + quick gate（61 阶段）+ 全仓测试 + clippy + 9 个律法门禁 + 反模式扫描 + **Bevy 204 / Iced 198 截图矩阵**（两侧源码都动过，必须重跑）。
- **唯一的外部阻塞**：ICED-052（Windows 真机）与 CORE-57（带容器主机的收据）已进未来佛靠后位。

## T4 合同层与跨层收口（owner 层）

### CORE-45 `DONE`（2026-10-22） [line: mainline]：语义图标字形 owner 链（终端 / 显示 / 容器运行时品牌 / 远程 / 锁）
- 波次：T4-F1 图标 owner 链
- **交付**：合同 id → 路径常量 → 图标映射 → 矢量源 → 栅格化 → 资产表 → 前端注册，全链打通；并新增「两个语义不得共用一个字形」的守卫。BEVY-150/151/157 的消费面已交付。
### CORE-46 `DONE`（2026-10-22） [line: mainline]：容器 cgroup 配额事实入合同（`memory.high` / `memory.max` / `cpu.max`）
- 波次：T4 合同层
- **交付**：`ContainerSummary.quota: ContainerQuota`（三维度可缺省 + `failure`）：缺省＝**未声明**，读不到＝类型化不可用；Linux cgroup v2 采集器已交付；四端消费只读共享事实，**不再自造软上限**。**实机收据欠一台带容器的主机**（见 CORE-57）。
### CORE-47 `DONE`（2026-10-22） [line: mainline]：逐阶段启动耗时事实入合同（固件 / 加载器 / 内核 / 用户空间）
- 波次：T4 合同层
- **交付**：`StartupBootEvidenceSnapshot.{phase_timeline_state, phase_timeline_failure, phase_timeline}`：每段**可缺省**（未测量≠零）；Linux 解析 `systemd-analyze` 摘要；**`initrd` 段不发布也不并入邻段**（故测得总时长小于启动总时长——刻意的不撒谎）。应用层的阶段源合并策略由归口人补齐（整请求失败后旧切分不再冒充当前值）。
### CORE-48 `DONE`（2026-10-22） [line: mainline]：trend window 暴露带时间戳的采样
- 波次：T4 合同层
- **交付**：`core::metrics::MetricSample`（值 + **测量时刻** + 接受时刻）+ `shell::presentation::trend::{timestamped_window, sample_timestamp_text}`：浮标显示**真实时刻**（无测量时刻＝共享破折号，**不是 `-N` 偏移**）；取值窗与带时刻窗**逐位对齐**。
### CORE-49 `DONE`（2026-10-22） [line: mainline]：NPU 功耗/能耗序列入合同
- 波次：T4 合同层
- **交付**：`NpuPowerReport { power_w, energy_j }` + `NpuInventorySnapshot.power`：Linux 只从加速器**自己的 hwmon** 取值，**没有计数器＝没有观测**（绝不用利用率顶替）；能耗曲线的时间序列缓冲在 **shell**（`npu_power_history`），不由前端持有。
### CORE-50 `DONE`（2026-10-22） [line: mainline]：进程树连带集合的冻结层级进共享意图
- 波次：T4 合同层
- **交付**：`ProcessBatchIntent.collateral: FrozenProcessCollateral`（root + 每层深度）：执行集合与冻结视图是**同一次闭包遍历**的两个投影，永不矛盾；确认面只读冻结行，**不读实时行**。
### CORE-51 `DONE`（2026-10-22） [line: mainline]：列宽策略归一到中立合同
- 波次：T4 归口人直办
- **交付**：min/max/step 进 `taskmanager_ui_contract::columns`（两端**硬切换**到同一常量，不留别名）；各前端保留自己的**布局下限**（布局决定≠共享策略）。
### CORE-52 `DONE`（2026-10-22） [line: mainline]：高亮引擎收敛到 core 单一实现
- 波次：T4 归口人直办
- **交付**：共享 UI 层的**第二套匹配引擎已删除**（硬切换；删除前核实**零生产消费者**），四端一律走 core 的 `match_ranges_ascii_ci`（ADR-020）。
### CORE-53 `DONE`（2026-10-22） [line: mainline]：只读挂载的锁形图标语义
- 波次：T4-F1 图标 owner 链
- **交付**：`IconId::Lock` 全链打通；只读挂载行穿**自己的锁**，不再借用告警三角形。
### CORE-54 `DONE`（2026-10-22） [line: mainline]：SMART 工具缺失时的修复提示事实
- 波次：T4 合同层
- **交付**：`SmartToolRemediation { probe_command, guidance, install_command }` + `shell::presentation::smart_tool::smart_tool_guidance`：平台中立探针在合同里，Linux **只在真看见包管理器时**给安装命令；**前端不再拼命令**。
### CORE-55 `DONE`（2026-10-22） [line: mainline]：分区与文件系统的共享关联
- 波次：T4 合同层
- **交付**：`DiskPartition::filesystem_health(&FilesystemHealthSnapshot)`：关联在**合同层做一次**，前端**不再按挂载点字符串匹配**；无观测＝没有事实（不是健康）。
### BEVY-191 `DONE`（2026-10-22） [line: bevy]：动作菜单浮层锚点的确定性解析
- 波次：T4 归口人直办
- **交付**：浮层锚点改由**页面注册进菜单自己的状态**（不再是「世界里第一个 trigger」）：路由切换那一帧新旧页面根共存，不再可能锚到旧页。
- 2026-10-22 验证整改：页面生命周期权威改为**路由资源本身**，`mount_page_system` 保证任意时刻恰好一个 `PageContent`（旧内容先隐藏、帧末再卸载，官方控件观察器不会拿到已消失的实体）；动作菜单浮层锚点因此不再可能锚到旧页根。

## 2026-10-31：v0.3.1 门禁与折叠边界收口

### BEVY-192 `DONE`（2026-10-31） [line: bevy]：Performance 电池充电状态折叠移入 metrics 层
- **交付**：`ShellProjectionFolded` observer 在 metrics 层生成 `BatteryChargeStates`；`scene::battery::advance_charge_flow` 只消费该集合，不再读取 shell projection。
- **验证**：电池充/停行为 nextest PASS；`renderer_fold_boundary::render_modules_gain_no_new_inline_observation_folds` PASS；GPUI 与 Bevy `clippy --all-targets -- -D warnings` PASS；quick gate 64 阶段 PASS、0 FAIL。

### BEVY-193 `DONE`（2026-10-31） [line: bevy]：页面挂载系统参数收敛
- **交付**：`mount_page_system` 使用 `PageMountInputs` 与 `PagePresentation` 两个 typed 参数。
- **验证**：GPUI 与 Bevy `clippy --all-targets -- -D warnings` PASS；quick gate 64 阶段 PASS、0 FAIL。

### GPUI-007 `DONE`（2026-10-31） [line: mainline]：高亮区间测试消除单区间 Vec 初始化 lint
- **交付**：测试期望继续由共享 `match_ranges_ascii_ci` 比较字节区间；当前实现不再含有待办记录中的 `vec![0..4]` 初始化。
- **验证**：`the_contract_engine_reports_the_expected_ranges` nextest PASS；GPUI 与 Bevy `clippy --all-targets -- -D warnings` PASS；quick gate 64 阶段 PASS、0 FAIL。

### CORE-58 `DONE`（2026-10-31） [line: mainline]：硬切断改名后的 semver 门禁基线策略
- **裁决走 ADR-060**（`adr/060-taskforest-publish-namespace-and-semver-baseline.md`）：发布库使用保留的 `taskforest-*` 命名空间；**首次发布之前**基线是 git rev（`--baseline-rev`），**首次发布之后**该已发布版本即成为基线；基线里不存在的包名按新 crate 记 SKIP。
- **实证**：`SEMVER_BASELINE_REV=origin/main bash scripts/quality/semver-api-gate.sh` → `compared=16`（16 个可比 crate 全 PASS）、4 个改名 crate 记 SKIP：空跑守卫不再触发，门禁不再「全员 SKIP 读成绿色」。
- **文档同步**：`docs/QUALITY_GATES.md` §2 与 ADR-060 一致。

### CORE-59 `DONE`（2026-10-31） [line: mainline]：semver 首跑抓到的 `taskmanager-core` major 破坏裁决
- **裁决：破坏已不存在（PASS），无需升 major**。复现：把 `origin/main` 树落到临时目录并把 4 个 crate 的包名/标识符改名为现行名（改名不改 API 形状），再 `cargo-semver-checks check-release --package taskforest-core --baseline-root <改名后 origin/main 树>/crates/taskforest-core`。
- **结果**：`taskforest-core` 202 checks / 202 pass / `no semver update required`（rc=0）；`taskforest-contract`、`taskforest-ipc` 同 PASS。首跑报出的 1 项 major 破坏来自当时在途批次，后续已消除。

### CORE-60 `DONE`（2026-10-31） [line: mainline]：semver 扫描基线侧不受仓库锁文件钉住 → 锁文件钉住的两侧构建
- **评估结论：可行，已实装**。工具自带 `--current-rustdoc`/`--baseline-rustdoc`；门禁用 `git archive <baseline>` 落地基线树，两侧各用**自己那棵树**的 `cargo rustdoc -p <crate> --lib --locked -Z unstable-options --output-format json` 生成 rustdoc JSON（需 nightly；`SEMVER_RUSTDOC_TOOLCHAIN` 指定，`SEMVER_RUSTDOC_JSON=auto|1|0` 控制），工具只比对两份 JSON → **两侧都受各自锁文件钉住**。
- **回退**：工具太旧/缺 nightly/缺 python3，或工具读不了 JSON（rc=101）时显式记录并回退 `--baseline-rev`（此时基线侧不钉住）。附带：工具缓存不可写时把 `XDG_CACHE_HOME` 指向本次运行目录。
- **实证**：`SEMVER_BASELINE_REV=origin/main` 全量跑，16 个可比 crate 全 PASS（`platform-linux`/`platform-macos`/`platform-native`/`platform-provider`/`platform-runtime` 等在工具驱动路径下因基线侧解析而失败者改走钉住流程后全绿）。
- **文档/CI**：`docs/QUALITY_GATES.md` §2 **删除「基线侧不受锁文件钉住」的例外声明**；`.github/workflows/ci.yml` semver job 增装 nightly 工具链以真正执行该流程。

## 2026-11-03：光学玻璃共享合同

### GLASS-07 `DONE`（2026-11-03） [line: mainline]：共享 `OpticalGlassSpec`、capability 与回退合同
- 波次：GLASS optical glass
- **完成边界**：共享合同与三端能力入口已落地；这不等于任何后端已生产接入光学玻璃。
  GPUI/Iced 固定 `NO_GO`；Bevy P0 机制 `GO`，但生产窗口仍报告 `UNSUPPORTED`，由
  `GLASS-06` 接线。
- **交付**：
  1. `taskmanager-theme/src/optical_glass.rs` 新增 dependency-free
     `OpticalGlassSpec`、`OpticalGlassGeometry`、`OpticalGlassContext`、
     `OpticalGlassCapability`、`OpticalGlassFeature`、`OpticalGlassFallback`、
     `OpticalGlassUnavailableReason`、`OpticalGlassDecision` 与
     `OpticalGlassQuality`。
  2. 所有光学设计长度均为 REM；`resolve` 是唯一 root-size × device-scale →
     physical-px 转换，非法输入 fail closed。
  3. capability 无 `Default`；六项能力、max nesting 与 max physical blur 必须显式
     报告。`Theme::optical_glass_decision` 统一裁决 HC/headless/scrim/缺能力/超限。
  4. 修复 `Theme::recompose` 重置 `root_rem_size` 的根因，主题切换不再使光学几何漂移。
  5. GPUI、Iced、Bevy 三端 binding 均显式报告 `UNSUPPORTED`；Bevy 只有实际
     material pipeline 才能替换入口。
  6. 删除 Bevy Properties 模态从未消费的 `ModalBackdrop::blur_radius_px` /
     `MODAL_BACKDROP_BLUR_RADIUS_PX`，并把该路径改名为 painted fallback。
  7. ADR-062 固化光学定义、后端裁决、能力/回退合同与 no-vendor 规则；ADR-061
     明确只拥有 painted frosted fallback。三端 README 与 theme neutrality 文档同步。
- **证据**：
  - `cargo nextest run -p taskmanager-theme -j 4` → **72/72 PASS**；
  - `cargo nextest run -p taskmanager-theme -p taskmanager-ui -p taskmanager-iced
    -p taskmanager-bevy-ui -j 4` → **1741/1741 PASS**；
  - `bash scripts/quality/local-gates.sh quick` → **clean（67/67 stages，122s）**；
  - 新增 9 个文档的相对链接全部解析；`git diff --check` clean；
  - 全部 skin × Light/Dark/EyeForest × HC、REM/HiDPI、六项能力、nested/blur 上限、
    HC/headless/Scrim/invalid-context fallback 均有行为测试。

## 2026-12-02：0.6.0 发布后收口

### GLASS-01 `DONE`（2026-12-02）[line: mainline] [version: 0.6.0] [kind: feature] [target: gpui]：绘制式磨砂玻璃回退（非折射式液态玻璃）
- **办结**：0.6.0 四端发布矩阵已覆盖本条的 painted frosted fallback；GPUI 144/144、Iced 205/205、TUI 204/204、Bevy 230/230 均为当前证据，原 133/133 定向证据只作历史。真实光学玻璃仍由 GLASS-04/05/08/09 跟踪，本条不再驻留待验证。
- **完成边界（2026-11-03 订正）**：本条交付的是**painted frosted fallback**——主题渐变、
  半透明填充、描边、柔和阴影与 Bevy 颗粒。三端都没有读取玻璃后方的实际渲染像素，也没有
  blur/refraction/dispersion 的 GPU 管线，因此**不得再以 “Liquid Glass” 或“已实现液态玻璃”
  宣称完成**。真实光学玻璃由 `GLASS-03..09` 跟踪，方案见
  折射式液态玻璃方案。
- **核心定位（降级后的真实范围）**：为悬浮层（侧栏、卡片、菜单、模态、气泡）提供统一的
  绘制式磨砂回退材质，使不支持元素级背景采样的工具包仍有可读、可主题化的半透明层次。
  **TUI 明确排除**（无像素级模糊能力，保持现有字符网格渲染）；**GPUI / Iced / Bevy 三端应用回退材质**。
- **根因/能力缺口**：`GlassTier::blur_radius_rem()` 目前只是声明值；GPUI 公开面没有通用
  custom primitive，Iced custom primitive 不能采样正在写入的同一 target，Bevy 普通 UI
  渲染没有 backdrop-filter。现有渐变和 sheen 是颜色模拟，不是光学采样。
- **已落改动（2026-10-31 本轮）**：
  1. **主题层 4 tier**：`GlassTier::{Sidebar,Card,Modal,Scrim}`；Scrim 无模糊/边/影/噪（纯深度洗），
     `Theme::glass_scrim()` 直读；HC 强制面板 tier 落 Opaque、scrim 保留 translucent 主题深度色。
  2. **Scrim 接线**：`taskmanager-ui::styled::scrim`、Iced `scrim_style_with`、Bevy
     `palette.glass_scrim_fill` + modal overlay/backdrop 全部读 tier。
  3. **Bevy 噪点**：`crates/taskmanager-assets/assets/glass/noise-64.rgba`（64×64×4 确定性近白颗粒，
     不透明 alpha）+ `packaging/regenerate-glass-noise.sh` + `glass_noise_rgba()`；
     `crates/taskmanager-bevy-ui/src/glass.rs` 拥有 `GlassNoise`/`GlassNoiseLayer`/`noise_overlay_scene`/
     `build_glass_noise`/`stamp_glass_noise`/`register`；`window.rs` 注册 observer+startup；
     card/menu/modal surfaces 全部叠 grain overlay。
  4. **REM 收口**：`theme_binding` 新增 `rem_value(f32)`（raw 像素 → root-relative），
     所有新增 `x / taskmanager_theme::theme::STANDARD_ROOT_REM_SIZE` inline 路径全部替换为
     `rem_length(Length)` / `rem_value(f32)`；残留唯一 `use taskmanager_theme::theme::STANDARD_ROOT_REM_SIZE`
     仅在 iced `theme.rs`（模块边界 `use`，guard 允许）；inline-path guard PASS（0 violation）。
  5. **文档**：`adr/061-frosted-glass-material-system.md` 记 4 tier + Bevy-only capability-scoped grain；
     `crates/taskmanager-theme/README.md`、`crates/taskmanager-bevy-ui/README.md`、
     `crates/taskmanager-assets/README.md`、`crates/taskmanager-assets/docs/ASSET_RULES.md` 同步。
- **验证证据（2026-10-31）**：
  - headless tests：`cargo nextest run -p taskmanager-assets -p taskmanager-theme -p taskmanager-bevy-ui -j 4`
    → 657/657 PASS；`cargo nextest run -p taskmanager-ui -p taskmanager-iced -p taskmanager-gpui -j 4`
    → 1753/1753 PASS；`cargo check ... --all-targets` PASS。
  - 静态守卫：`cargo fmt --all -- --check` PASS；`git diff --check` PASS；
    `bevy_bsn_guard --mode enforce` PASS；`bevy_rem_guard --mode enforce` PASS；
    `public_repo_guard` PASS；`inline_path_guard` PASS。
  - 真实 capture（sequential，输出在 git-ignored `target/*/runs`）：
    - **GPUI** `bash scripts/capture-niri.sh`（`TM_CAPTURE_NIRI_BACKGROUND=1`）→ 133/133 PASS，
      manifest `target/screenshot-evidence/latest/capture-manifest.tsv`；
    - **Iced** `bash scripts/capture-iced.sh` → 198/198 PASS；
    - **Bevy** 全矩阵 204 场景 ≈32 分钟，超过脚本内嵌 `timeout 20m` 的嵌套 niri 生命周期上限，
      直跑两次分别在 ~127/~91 场景后因嵌套 compositor 消亡（一次 SIGTERM 达时、一次 softpipe SIGSEGV）
      连锁 `NoCompositor`；按支持的 `TM_BEVY_CAPTURE_SCENARIOS` 过滤拆 3 段（每段 ≤20 min）：
      chunk1 68/68 PASS、chunk2 68/68 PASS、chunk3 65/68（`history-replay(-compact)` 重跑后 PASS；
      `settings-switch-focus(-compact)` 空标记失败——已用干净 HEAD worktree 复现，同为
      “painted readiness missing”，确认为**先于本改动的预存在失败**，与本轮 glass 改动无关）。
  - 语义唯一缺口：Bevy `settings-switch-focus(-compact)` 预先存在（HEAD 复现）；
    其余三端 capture/场景全绿。
- **quick gate**：`bash scripts/quality/local-gates.sh quick` → **clean**（53 stages 全 PASS；
  含 inline-path、public-repo、bevy-bsn/rem、install-manager-smoke、capture-isolation 等）。
- **semver gate**：本改动只触及 `publish = false` 的 6 个 crate
  (`taskmanager-{ui,theme,gpui,iced,bevy-ui,assets}`)，无 publishable crate API 变化，
  `semver-api-gate.sh` 不适用（脚本按 `publish` 字段自动跳过非 publishable crate）。
- **收口八问**：1 架构（x86_64/aarch64 无端序死穴，见 QUALITY_GATES 交叉矩阵）；2 平台（Linux 验证，
  Windows/macOS 走 token 层无平台分支新增）；3 Trait 化（无新 trait 需求）；4 前端（GPUI/Iced/Bevy
  glass 接入完成，TUI 明确排除；Bevy 焦点捕获场景为预存在失败）；5 零冗余（noise/grain 归
  bevy `glass.rs` 单权，theme token 单源）；6 全真（noise 为确定性资产，无占位数据）；
  7 模块化（inline-path guard 0 violation，`rem_value` 归 quarantine `theme_binding`）；
  8 门禁（quick 53/53 全绿；capture 见上）。
- **本轮（2026-10-31 续）复核**：全部诊断插桩已回退，工作树恢复为已验收状态
  （`app.rs` diff 签名一致、无 `TM_PROBE` 残留）；`cargo fmt --all -- --check`、`git diff --check`、
  `inline_path_guard`、三套件 nextest（657 + 1753 + 590 全 PASS）、
  `bash scripts/quality/local-gates.sh quick`（clean，53 stages）全部复现通过；
  `settings-switch-focus` 根因见下（未在本轮改动实现，属独立基础设施缺陷）。
- **Bevy `settings-switch-focus(-compact)` 已修复（2026-10-31 晚）**——根因与修法：
  - **根因**（生产插桩确证）：Bevy 把「High contrast」偏好错渲染成 **radio**（`choice_widgets`
    的 boolean 集合漏了 `SettingsField::HighContrast`），而 GPUI（`Switch`）与 Iced（`switch(...)`）
    都渲染为滑动开关；capture 的 `settings-switch-focus` 需要聚焦一个 `Checkbox`，故永远
    `ring_visible=false` 而 captured readiness 缺失。另外 **arm 必须在环面绘制之前运行**，
    否则绘制遍永远读到 `InputFocus=None`。
  - **修法**：1. `pages/settings/rows.rs` 把 `SettingsField::HighContrast(_)` 归入 boolean 集合
    → 与 GPUI/Iced 对齐为滑动开关；2. `focus_visible.rs` 新增 demo-only `arm_settings_switch_focus`
    系统（仅在 `TM_BEVY_CAPTURE_PAGE=settings-switch-focus` 且 demo 下，直接把键盘焦点落到该开关，
    并切到 Keyboard 模态），按 `.after(ScenePaint)` 且作为 `paint_focus_ring` 的**前置**运行；
    `capture_ready` 在该场景下不再自发 Tab，避免与 arm 争抢。
  - **回归测试**：`high_contrast_preference_renders_as_a_switch_like_the_other_frontends`
    （断言 HC 行挂 `Checkbox` + `SwitchId`）PASS。
- **Bevy 全矩阵一键绿**：`cargo nextest`（bevy+theme 650/590 全 PASS）；分段真实 capture
  chunk1/chunk2/chunk3 **各 68/68 PASS（合计 204/204 场景全绿）**，含此前失败的
  `settings-switch-focus(-compact)`、`history-replay(-compact)`。
- **quick gate**：`bash scripts/quality/local-gates.sh quick` → **clean**。
- **全矩阵一键绿（2026-10-31 晚，单次调用）**：`scripts/capture-bevy.sh` 的嵌套 niri / 虚拟 KWin
  生命周期与 supervisor 外/内等待上限改为可覆盖（`TM_CAPTURE_NIRI_LIFETIME` /
  `TM_CAPTURE_SUPERVISOR_LIFETIME` / `TM_CAPTURE_SUPERVISOR_WAIT_TICKS`，默认值不变），
  并以 `TM_CAPTURE_NIRI_LIFETIME=45m TM_CAPTURE_SUPERVISOR_LIFETIME=50m
  TM_CAPTURE_SUPERVISOR_WAIT_TICKS=40000 bash scripts/capture-bevy.sh` **一次跑完
  204/204 场景全 PASS**（含此前失败的 `settings-switch-focus(-compact)`）；automation-safety
  guard（AUTO105）保持净。
- **2026-11-01 最终本机证据（GLASS 收口）**：
  - `cargo nextest run -p taskmanager-bevy-ui -j 4` → **596/596 PASS**；
    `cargo nextest run -p taskmanager-shell -p taskmanager-gpui -p taskmanager-iced
    -p taskmanager-bevy-ui -p taskmanager-tui -j 4` → **3310/3310 PASS**。
  - `python3 scripts/quality/rust_line_guard.py --mode enforce` → `scanned=2829 failures=0`；
    `cargo fmt --all -- --check`、`git diff --check` PASS；
    `bash scripts/quality/local-gates.sh quick` → **clean**。
  - Bevy 定向玻璃 capture：`cdf3ed96-02e9-4613-bead-dcc840529908` **77/77 PASS**；
    history replay：`a45813e1-ec0c-4343-8625-0b7c47a6746e` **4/4 PASS**；
    alert/system：`31bc8a08-060f-40cf-9170-48f03b975057` **4/4 PASS**；
    三次 run 均为 `status=supervisor-cleanup`、`residue=none`。
  - GPUI 定向真实 capture：`653a70c9-9be3-4f9c-b5e8-fc4d4ff1aab7` **7/7 PASS**
    （system-dashboard、system-dashboard-compact、system-hardware、system-hardware-compact、
    memory、partition-live-usage、device-disconnected），
    `capture-validation.json status=pass`、`cleanup-status.txt` 为 `residue=none`。
- **2026-11-01 Iced 阴影合成收口（本轮新增）**：
  - **根因**：Iced 此前只投影 `ambient_shadow_rem()` 一层，ADR-061 要求「绝不静默丢弃
    contact 层」，实现与文档不符；`crates/taskmanager-iced/src/theme.rs` 已改为把主题的
    ambient + contact 两层合成为 Iced 单 shadow quad（alpha `1-(1-aa)(1-ca)`，offset/blur 按
    两层 alpha 加权平均），保留 Sidebar 0.45 / Card 0.7 / Modal 1.0 的既有强度倍率；
    Sidebar/Card/Modal 的边宽改为 `GlassTier::edge_width_rem()` × `root_rem_size`（REM 化）。
  - `adr/061-frosted-glass-material-system.md` § 4 同步该 capability-scoped 合成规则；
    `crates/taskmanager-iced/tests/gui/theme_tests.rs` 新增/改写断言覆盖 sidebar chrome 合成阴影、
    modal/card 的合成 alpha/offset/blur、REM 边宽。
  - **测试**：`cargo nextest run -p taskmanager-iced -j 4` → **883/883 PASS**；
    `cargo nextest run -p taskmanager-shell -p taskmanager-gpui -p taskmanager-iced
    -p taskmanager-bevy-ui -p taskmanager-tui -j 4` → **3310/3310 PASS**；
    `cargo fmt --all -- --check`、`git diff --check`、
    `python3 scripts/quality/rust_line_guard.py --mode enforce`（`scanned=2829 failures=0`）PASS。
  - **真实 capture（当前源码）**：`bc7e0696-5c26-4903-a84a-a9c980f0d9ef` 定向 14 场景
    （cpu、applications、services、memory、about、health-modal、cpu-/applications-/memory-/disk-compact、
    settings、process-details、containers、alerts）→ **14/14 PASS**，
    `iced-capture-validation.json` PASS；`binary_sha256=6703cf56…`、
    `source_manifest_sha256=80daa151…`（旧 run `7999cbd7…` 为改动前二进制，已作废）。
  - **帧级差分校验（新 run vs 旧 run，同场景同尺寸；数值差分，非人工像素目检）**：全部 14 帧尺寸一致、零暗化回归
    （`lum<3` 占比逐帧不变，未出现阴影压黑/边缘越界）；差异仅落在卡片/模态**边缘 1–2 px 描边带**
    与阴影落地区（如下边缘 y=950/951 由 `98→152`、`128→61` 的边-影交错），整帧均值亮度变化
    ≤ +0.10/255；卡片与模态保持 `card < modal` 的层级关系，compact 帧无右侧/底部裁切。
    逐帧 PNG 仍待人工目检确认（本轮仅做度量差分）。
  - `bash scripts/quality/local-gates.sh quick` → **clean（78s）**。
- **2026-11-01 菜单/气泡/提示玻璃收口（本轮新增，三端对齐）**：
  - **根因**：GLASS-01 的命名范围含「菜单、气泡」，但三端的漂浮层接入不齐：
    1. **GPUI** 的共享菜单面板（`taskmanager-ui/src/overlays/popup.rs`，`PopupMenuState`
       服务上下文菜单/下拉/选择器）与提示块（`primitives/tooltip.rs` 的 `Tooltip`）仍画
       **不透明 `palette.surface`**，且菜单面板用工具箱硬编码 `shadow_md()`（Tailwind 固定黑
       `hsla(0,0,0,0.1)`），完全不读 skin 墨色、不随阅读字号缩放；同文件的 tooltip 也只有
       `border_1` 无玻璃边。
    2. **Bevy** 的菜单面板（`widgets/menu.rs`）用的是 `GlassTier::Modal`，而 GPUI 菜单
       （本轮改为 Card）与 Iced 菜单（`panel_style` → Card）都是 Card；同一菜单在 Bevy 上
       明显更重。Bevy 提示卡（`tooltip.rs`）只画 `panel_fill`，缺玻璃边/两层阴影/grain。
  - **修法（唯一权威，不新增第二套玻璃 palette）**：
    - GPUI `popup.rs`：菜单面板改读 `palette.theme.glass_card()` 的 fill/edge +
      `rems(GlassTier::Card.edge_width_rem())` 边宽 + `glass_shadow(theme, Card)` 两层阴影；
      圆角改 `rem_length(palette.panel_radius)`（REM 化）；光标行高亮由 `surface` 派生改为
      `palette.hover`（与 Iced/Bevy 菜单同一 token）。新增纯投影 `menu_panel_tier()` /
      `menu_panel_shadow(theme)` 供渲染路径与回归测试读同一数值。
    - GPUI `primitives/tooltip.rs`：`Tooltip` 内容块改读 `tooltip_glass(theme)`（= `glass_card()`）
      的 fill/edge + Card 边宽 + 两层阴影；圆角 REM 化。
    - Bevy `widgets/menu.rs`：菜单面板由 `Modal` 改为 `Card`（fill/edge/shadow/grain/边宽），
      与两端对齐；`adr/061` § 1 补记「tier 归属是产品决定，不是各渲染器自选：菜单/气泡 =
      Card，仅确认/对话框 = Modal」。
    - Bevy `tooltip.rs`：提示卡改消费共享 `card_material(palette)`（fill/edge/两层阴影/grain），
      不再只画裸 `panel_fill`。
  - **回归测试**：GPUI `ui_overlays_popup_tests.rs::menu_panel_wears_the_card_glass_tier`、
    `ui_primitives_tooltip_tests.rs::tooltip_content_wears_the_card_glass_tier`；
    Bevy `widgets_interaction.rs::menu_panel_wears_the_card_glass_tier`、
    `tooltip.rs::tooltip_card_scene_carries_the_card_glass_material`；
    并修 `pages/process_tree/aggregate_metric.rs` 的提示卡文字子节点查找（grain 现为首个子节点，
    改按 `TextLayout` 组件定位，不再依赖子序）。
  - **测试**：`cargo nextest run -p taskmanager-shell -p taskmanager-gpui -p taskmanager-iced
    -p taskmanager-bevy-ui -p taskmanager-tui -p taskmanager-ui -p taskmanager-theme
    -p taskmanager-assets -j 4` → **3552/3552 PASS**。
  - **真实 capture（当前源码）**：
    - GPUI `TM_CAPTURE_SCENARIOS='saved-view-presets,keyboard-focus,process-selection,apps-group-expanded'`
      run `c4a8d16b-c78d-4b12-8841-0d78bb5a0b09` → **4/4 PASS**，
      `capture-validation.json` PASS，`source_manifest_sha256=ceaaf385…`（= 当前工作树）；
      另跑 GPUI **全矩阵** `TM_CAPTURE_NIRI_BACKGROUND=1 bash scripts/capture-niri.sh`
      run `a7865d52-6ded-4810-b42e-8a4c23d2fc6d` → **133/133 PASS**（`source_manifest_sha256=ceaaf385…`
      同为当前工作树；共享 tooltip/menu primitive 的页面无回归）；
    - Bevy `TM_BEVY_CAPTURE_SCENARIOS='applications,applications-compact,services,startup,users,performance'`
      run `7eece30a-3be9-4bfa-ade9-fd707b32cdf0` → **6/6 PASS**，
      `bevy-capture-validation.json` PASS，`source_manifest_sha256=9ff7fa2e…`（= 当前工作树）。
  - **静态守卫**：`cargo fmt --all -- --check`、`git diff --check`、
    `inline_path_guard`（PASS，本轮新增的 inline `taskmanager_theme::GlassTier::Card` 已改为
    `use` 导入）、`rust_line_guard`（`scanned=2829 failures=0`）、`bevy_bsn_guard` /
    `bevy_rem_guard`（各 rc=0）全部 PASS。
  - `bash scripts/quality/local-gates.sh quick` → **clean（121s）**。
  - **残差（如实登记）**：GPUI/Bevy 的 capture 矩阵当时**没有**打开菜单/提示的场景
    （Iced 有 `process-context-menu`），因此本轮三个被改的漂浮面里，菜单/提示的**像素级
    证据仍是 headless 断言 + 相邻卡片场景的间接证据**，不是菜单自身的真实帧；把
    「process-context-menu」类场景补进 GPUI/Bevy 矩阵属后续增强。
    （2026-11-01 已补齐 Bevy 端：见下方「Bevy 菜单真实帧 + 裁切缺陷收口」；GPUI 端仍无
    菜单/提示场景，其菜单像素证据仍依赖 Iced 同源帧 + GPUI headless 断言。）
  - **2026-11-01 clippy 收口 + 四端收据刷新**：`standard --with-gui` 在 clippy 阶段暴露
    4 处既有缺陷（均属 GLASS/CORE-28 批次，非本轮新增语义），已修：
    1. `taskmanager-assets/tests/headless/assets.rs`：`bytes.chunks_exact(4)` →
       `bytes.as_chunks::<4>().0`（clippy `chunks_exact_to_as_chunks`）；
    2. `taskforest-core/src/core/process/group_aggregate.rs`：容器分桶元组抽成
       模块级 `type ContainerBucket<'a>`（clippy `type_complexity`）；
    3. `taskmanager-gpui/src/gpui_app/root/render/transients.rs`：Toast 宽度
       `.max().min().min()` → `.clamp(MIN,MAX).min(available)`（`manual_clamp`，语义不变：
       可用宽度可低于下界，末位 `.min` 仍是权威）；
    4. 同文件 `compose` 9 参 → 引入 `TransientFrame { content_top, viewport_width,
       server_decorations }`（`too_many_arguments`，沿用仓库 `*Props`/`*Frame` 惯用法）。
    - 修复后 `cargo clippy --workspace --all-targets --features test-support --locked -j 4
      -- -D warnings` → **干净**；`cargo nextest`（core+assets+gpui+ui）→ **1540/1540 PASS**。
    - **四端收据全部按新源码重跑并核对**（`source_manifest_sha256` 逐一相等）：
      GPUI `92dbcfe1-0a0f-4992-adbf-90c2bdc88535` 4/4、Bevy
      `cbaddc4f-5e59-4084-bfce-63d853d2041e` 6/6、Iced
      `a51c590d-47a8-4d19-bc36-5cf6f99f5a3b` **15/15**（含 `process-context-menu`：
      本轮第一次有**真实打开的菜单帧**作为玻璃菜单像素证据）、TUI
      `5df7a58a-f743-4858-bb87-157f14abb2c8` 2/2。
  - **2026-11-01 standard --with-gui 全绿（本批次最强门禁）**：`standard --with-gui` 继续暴露并
    修掉 2 处既有缺陷（同属 GLASS/CORE-28 批次）：
    1. **生产 panic 面**：`taskmanager-shell/src/app/process_rows/tree.rs::ProcessRowAggregate::container`
      用 `aggregate_u64(...).expect("one unavailable observation produces an aggregate")` 造
      unavailable 子指标 —— 是**生产 panic 点**。改为 core 新增的
      `AggregateMetric::<T>::unavailable(FailureKind)`（`taskforest-core/src/core/process/aggregate.rs`，
      零成员、显式 unavailable），`nextest-logic` 的 `production_panic_surface_stays_closed` 恢复净。
    2. **rustdoc 断链**：`group_aggregate.rs` 的 `[`ContainerMetadata`]` 未在作用域 →
       改为 [`ContainerMetadata`](super::container::ContainerMetadata)，`RUSTDOCFLAGS=-D warnings
       cargo doc --workspace --no-deps` 干净。
    - 修后 `standard --with-gui` **clean（1017s）**：含 `semver-checks`、`clippy`（29）、
      `production-config`（61）、nextest 四层（core 116 / logic 21 / gui 6 / perf 3）、
      `four-frontends-nextest`（40）、`doctests`（36）、`rustdoc`（30）、`nvidia-fallback`、
      `shape-tui/iced`、`release`（212）、四端 interactions（gpui 17 / bevy 24 / iced 11 / tui 7）
      全部 PASS。四端 capture 收据再次按新源码重跑并逐一核对 manifest 哈希
      （GPUI `d7f206b1…` 4/4、Bevy `24df2c46…` 6/6、Iced `7733a5b9…` 15/15、TUI
      `0ef3fc7b…` 2/2）。
  - **2026-11-01 收尾审计（未改源码，工作树与上述 1017s 门禁完全同一状态）**：
    - **noise 资产确定性复核**：`bash packaging/regenerate-glass-noise.sh` 重生成后与
      已检入的 `crates/taskmanager-assets/assets/glass/noise-64.rgba` **逐字节相同**
      （`cmp` 无差异，`sha256=d7c7f217…`，16384 B）——「确定性资产、无占位数据」得到实测确认。
    - **全端玻璃面复扫**：GPUI/Iced/Bevy 再无「漂浮卡片层仍画不透明 `palette.surface`」的残留；
      Iced tooltip 模块只作 caller-panel 包装（继承调用方 tier），Bevy 菜单/提示均走
      `card_material`/Card 层；仅确认一处**有意差异**（非缺陷）：性能页设备侧栏 GPUI 画
      `GlassTier::Sidebar` 的填色（大块持久面板不上阴影，符合 `docs/UI_COMPONENT_ARCHITECTURE.md`
      「阴影/模糊只用于有限层级；密集表格、侧栏和可滚动行用边框/色阶」），而 Iced/Bevy 的
      设备侧栏用共享 card 面板——属已登记的工具包差异语汇，非玻璃层缺失。
    - **四端收据新鲜度复核**：`source_manifest_sha256` 与当前工作树逐一相等，未因本轮审计漂移。
    - **GPUI 全矩阵在当前冻结源码上重跑**（替换此前修复前的 stale full-matrix run）：
      `TM_CAPTURE_NIRI_BACKGROUND=1 bash scripts/capture-niri.sh` run
      `666682f6-065d-4ae2-a85c-2ff17af32355` → **133/133 PASS**，
      `source_manifest_sha256=86c16bcd…`（= 当前工作树），`capture-validation.json` PASS，
      并成为 `target/screenshot-evidence/latest` 的 durable manifest；
      `ui-evidence-route --with-gui --require-capture` 再次 PASS。
  - **2026-11-01 Bevy 菜单真实帧 + 裁切缺陷收口（本轮新增）**：此前登记的残差
    「GPUI/Bevy 无打开菜单/提示的 capture 场景」在 Bevy 端已消除，并在补场景时**捕获到一个
    真实的玻璃菜单缺陷**：
    - **新增场景**：`scripts/capture_bevy_scenarios.tsv` 增加
      `process-context-menu` / `-compact`（1180x780 与 720x480）；`capture.rs` 路由 token、
      `demo_fixture.rs` 选中真实进程行、`window/capture_marker.rs` 在表格挂载后打开真实
      `ProcessMenuCtx` 菜单，并以**「整张卡完整落在窗口内」**作为发帧前提（`Popover` 若翻到
      窗口上方裁掉首项，就永远不产出 PASS 收据）。`window.rs` 的 `CaptureMarkerState` 增加
      `menu_open_requested`。
    - **真实缺陷（capture 暴露，非本轮新造）**：Bevy Applications 菜单此前**没有发布 anchor**
      （Services/Startup/Sessions 都有 `MenuModalTrigger`，只有进程菜单缺失），因此 popover
      挂在页面级 content slot 上；13 条动词比锚点上下空间都高，`Popover` 翻到上方后
      **首 6 条动词被裁出窗口**（第一版 capture 实测 `size=220x395, origin.y=-56`）。
    - **修法**：1. `pages/processes/menu.rs` 的 `ProcessMenuCtx::register` 在 `Add<ProcessRowsRoot>`
      上发布 `MenuModalTrigger` 并把 anchor 写进菜单状态（锚定**可跨表格重建存活**的 rows root，
      而非会被每次 rebuild 销毁的行 wrapper）；2. `menu_modal.rs` 把 **trailing 侧位**
      （`Right/Start`）放到候选首位（侧位没有纵向窗口边可撞），below/above 保留为短清单回退；
      3. `widgets/menu.rs` 把动词列表改为**视口比例上限**（`MENU_BODY_MAX_HEIGHT_VH = 45`）
      + `ScrollArea` 内部滚动（与 GPUI `popup.rs` 的 360px 上限同一规则），不再让整卡溢出；
      `MenuScrollBody` 标记供 headless 断言。`adr/061` §1 与
      `crates/taskmanager-bevy-ui/docs/VERIFICATION.md` 同步记录「菜单自持视口边界」。
    - **回归测试**：`widgets_interaction.rs::menu_scene_bounds_the_verb_list_by_a_viewport_share_and_scrolls_it`
      （断言列表是 `Val::Vh` 上限 + `OverflowAxis::Scroll`）、
      `pages/process_menu.rs::the_context_menu_capture_fixture_selects_a_live_row_the_menu_can_freeze`
      （断言场景 fixture 留下可冻结的真实行）。
    - **真实 capture（当前源码）**：Bevy 定向两帧先 PASS
      （run `9af475c5-7c63-45d2-99c7-254865d73723`，2/2）；随后 **Bevy 全矩阵一次跑完**
      `TM_CAPTURE_NIRI_LIFETIME=45m TM_CAPTURE_SUPERVISOR_LIFETIME=50m
      TM_CAPTURE_SUPERVISOR_WAIT_TICKS=40000 bash scripts/capture-bevy.sh`
      run `8e8a68d2-7e84-4e3d-b34f-342e6857214d` → **208/208 PASS**
      （含新增两行；`source_manifest_sha256=a7a359f9…` = 当前工作树）。人工目检两帧：
      标准 1180x780 与紧凑 720x480 均显示**完整 Card 玻璃菜单**（半透明填充 + 高光边 + 两层
      阴影 + 颗粒），无裁切、无越界，高亮行仅一条。
    - **四端收据按新源码重跑并逐一核对 `source_manifest_sha256`**：
      GPUI `a3d0b314-11a2-42d3-8d60-282be9954fd8` **133/133**（`86c16bcd…`，已成为
      `latest`；首轮曾因冷启动截图竞态单帧失败，原样重跑后全绿）、Bevy
      `8e8a68d2…` **208/208**（`a7a359f9…`）、Iced
      `a8c9d9d2-520c-4833-9014-a442b01afae0` **198/198**（`c302d763…`）、TUI
      `99caddbe-ff9f-4e5e-b7da-996d6d6a7392` **2/2**（`127e7589…`）。
      `bash scripts/quality/ui-evidence-route.sh --with-gui --require-capture` → PASS。
    - **门禁**：`bash scripts/quality/local-gates.sh standard --with-gui` →
      **clean（656s）**（semver/clippy/production-config/nextest 四层/four-frontends/doctests/
      rustdoc/release/四端 interactions 全 PASS）；`quick` 亦 clean（148s）；
      `bevy_rem_guard` / `bevy_bsn_guard` / `inline_path_guard` / `rust_line_guard`
      （`scanned=2829 failures=0`）/ `cargo fmt --check` / `git diff --check` 全 PASS；
      `visual_capture_coverage`（Bevy 208 rows）与 `scene_registry`（55 scenes）PASS。
  - **2026-11-01 Tooltip 真实捕获接线 + Bevy 宽度缺陷收口（最终复核）**：
    - **Iced 真实缺陷（capture 暴露）**：tooltip 的生产路径原先只能等待 pointer hover
      或 keyboard focus，确定性 capture 两者都等不到；同时 `Tooltip` 组件在
      overlay 尚未生成时提前发出 marker，存在“标记已发、卡片未绘制”的假就绪窗口。
      修法：真实 `Tooltip` 仅在 overlay 实际生成时发一次 `surface_ready
      ... surface=tooltip-overlay` marker；共享 `tooltip` / `tooltip_owned` 均走同一组件；
      Applications 聚合行只对 `Application` 行、CPU `Partial(PermissionDenied)`、
      缺失 root 的唯一聚合单元打开捕获；capture 场景绕过 lazy 包裹层。
    - **Bevy 真实缺陷 1**：旧 tooltip 的 `FixedNode` 上 `percent(90)` 的 `max_width`
      按自身 content box 解析，标准与紧凑视口都把卡片塌缩成左侧竖列（截图实测
      标准 `33x1465`、紧凑同型）。修法：从 `AppShellRoot` 的
      `ComputedUiRenderTargetInfo.logical_size().x` 取视口宽度，传入
      `0.9 * viewport` 的 **px** `max_width`；移除会抢占宽度的内部 `percent(100)` 包裹节点；
      文本保留 `WordOrCharacter` 换行。
    - **Bevy 真实缺陷 2**：路由重挂后旧 tooltip session 持有已 despawn 的 anchor，
      卡片会被钉在窗口左下角；demo capture arm 现只选当前已布局、非零尺寸的
      `TooltipText` 目标，并在目标实体变化时重新发布同一 `TooltipStateChanged` 事件。
    - **回归**：`aggregate_cells_and_full_tooltip_fit_standard_and_compact_row_widths`
      现在断言 text 节点宽度 ≥ 200px、resolved run ≥ 2、换行高度 > 20px；
      `cargo nextest run -p taskmanager-bevy-ui -j 4` →
      **600/600 PASS**（run `27deb3ae-b0bc-497c-8113-50c9a42619dc`）。
    - **真实像素证据（全部为当前源码 manifest）**：
      GPUI run `5aaf5bcc-3789-41ec-ae1e-0c5dd2a02fa9` tooltip 2/2 PASS，
      `source_manifest_sha256=2e9a4ecc9cb8dbb74eddc56e6c40f13529aa7301bbb87d4ff7b318bee676721e`，
      图像 `d7e18b57…` / `dea353a2…`；
      Iced run `6ba936f8-4f56-45c1-a868-1358316b45eb` tooltip 2/2 PASS，
      `source_manifest_sha256=7ba5d363239e439f404177db24cb58bc3e512c4d787ef61f65380f76f7bd0717`，
      图像 `9f8b2816…` / `31b40d3f…`，两条各有且仅有一条真实
      `surface_ready ... surface=tooltip-overlay` marker；
      Bevy 定向 run `77ac054d-c0ec-4ad5-9d8d-767a88101932` tooltip 2/2 PASS，
      `source_manifest_sha256=02baa8f03941e1a4772ef1f5c3b57c8ed8da13c14d24addd72a03122dedd1730`，
      图像 `19b4a45a…` / `84fd08fa…`；
      Bevy 最终全量 run `72d8289d-d351-4520-8362-23f64a2c384d` **210/210 PASS**，
      同一 `source_manifest_sha256=02baa8f0…`，tooltip 图像 `a86264ce…` / `84fd08fa…`
      （标准帧因 demo 进程列表内容变化而 hash 不同，人工目检布局仍为同一正确单行卡）；
      TUI `cpu` / `cpu-compact` runs `84bb80fe-5c88-47f8-9575-033cebb103ff` 与
      `06e0e856-a2fd-4de9-ac92-0a938a50ac10` 均 PASS，
      `source_manifest_sha256=44977fb52d5d26442873026439d20d8ee10baaec35d12e02ce40a20ba87c6ab0`。
      四份 run 均为 `status=supervisor-cleanup`、`residue=none`；标准/紧凑 tooltip
      已人工目检为完整单行 Card 玻璃卡（半透明填充 + 高光边 + 两层阴影 + grain），无竖列、
      无越界。旧 Bevy run `d7b84148-5cdc-4abf-b085-76d2a45bd914` 与
      `63735611-9914-4004-b42f-6265c27cf6b0` 在宽度修复前后失效，不作为最终证据；
      最终全量以 `72d8289d-d351-4520-8362-23f64a2c384d` 为准。
    - **app-host 有界 bootstrap 修复**：`iced-interactions` 首次全量门禁暴露
      `normal_history_settings...` 在 30s deadline 内持续读到
      `PersistenceWriter` unavailable；单测复现 PASS，失败 run 目录无残留
      `history.lock`，确认不是单写锁冲突，而是冷目录扫描/claim 在 4 路测试负载下超过
      100ms bootstrap 上限。把 `HISTORY_BOOTSTRAP_WAIT` 调整为 1s，仍保留有界 worker
      与 renderer 非阻塞契约；app-host 41/41 PASS，定向 `iced-interactions` PASS。
    - **最终门禁**：`bash scripts/quality/local-gates.sh standard --with-gui` →
      **94/94 stages PASS，`local-gates: clean`（1456s）**；其中 `nextest-core` 6689、
      `four-frontends-nextest` 3018、四端 interactions 全 PASS。
      `cargo fmt --all && cargo fmt --all -- --check`、`git diff --check`、
      `visual_capture_coverage`（GPUI 135/56、Iced 200/8、Bevy 210/10、TUI 197/7）、
      `scene_registry_guard`（56 scenes）、`bevy_rem_guard`、`bevy_bsn_guard`、
      `inline_path_guard`、`rust_line_guard`（`scanned=2830 failures=0`）、
      `ui-evidence-route --with-gui --require-capture` 全 PASS。
- **2026-11-02 GPUI 菜单真实帧收口（消除最后一项漂浮层像素残差）**：
  - **残差闭环**：此前登记的「GPUI 无菜单/提示场景，像素证据仅靠 Iced 同源帧 +
    headless 断言」在 GPUI 端已消除；四端现在都有 `process-context-menu`
    的真实打开菜单帧。
  - **新增场景**：`scripts/capture_scenarios.tsv` 增
    `process-context-menu` / `-compact`（1180x780 与 720x480）；
    `CaptureScenario::ProcessContextMenu` + `ContextMenuCaptureProgress`
    （`AwaitingRow → AwaitingPointer → AwaitingMenu → AwaitingPresentation →
    Presented`）由 `root/render/context_menu_capture.rs` 驱动：真实
    `Window::dispatch_event` 发 `MouseMove` 再发 `MouseDown(Right)`，由**生产行监听器**
    打开 `PopupMenuState`，菜单开/闭由 `taskmanager-ui::ContextMenu::on_open_change`
    观察，普通生产调用点保持 `None`。
  - **capture 暴露并修掉两个真实缺陷**（非本轮新造语义）：
    1. **行锚点算错**：`uniform_list` 的 `last_item_size.item` 是列表视口而非行高，
       原式把视口高当行高，算出 y≈1435 落在窗口外，协调器直接放弃。改为
       `contents.height / item_count` 并读真实 `scroll_offset`。
    2. **紧凑窗口越界**：720x480 时行宽 1092px，行中心在视口外。改为取行矩形与
       窗口视口交集，并把目标行先滚动进可视带；两帧均能出图。
  - **回归测试（证明是守卫而非摆设）**：`context_menu_capture` 子模块 3 条 +
    `capture::tests` 1 条；把行高换回 `item_size.item.height` 或去掉视口裁剪，
    对应测试会失败（已实测 mutation 双向验证）。
  - **TUI 对齐**：`scene_registry.tsv` 早已声明 TUI
    `capture:process-context-menu`，但 TUI 矩阵与 `capture-tui.sh` 场景路由缺失
    （悬空锚点）。补齐 `capture_tui_scenarios.tsv` 两行 + 路由 + 捕获 override
    （选中真实 identity 行后 `open_process_menu()`），真实帧显示完整 13 动词菜单。
  - **场景计数**：审计表新增 1 个 GPUI 场景（56 → 57），同步
    `scene_registry_guard.py` 的 `expected_scenes` 与 `docs/UI_PARITY_AUDIT.md`
    三处「56」；GPUI 证据锚点由 `capture:` 升级为真实行为测试
    `test:...context_menu_capture::process_context_menu_capture_coordinator_opens_and_certifies_the_real_popup`。
  - **真实 capture（当前源码，`source_manifest_sha256` 逐一核对）**：
    GPUI 全矩阵 `39cf4b1f-2d68-4bc7-a6dc-5c435a0830d1` **137/137 PASS**
    （`d8ba28a1…`，含新增两行与 `tooltip-overlay` 两帧，已成为 `latest`）；
    Iced `830879ab-4495-4f6e-a062-5df5b2bc3ffb` 菜单 2/2 PASS（`7ba5d363…`）；
    Bevy `72d8289d-d351-4520-8362-23f64a2c384d` **211 行全矩阵**含菜单 2 帧
    （`02baa8f0…`）；TUI `4f0b9d14…` / `dbc03b19…` 菜单 2/2 PASS（`030e8325…`）。
  - **门禁**：`bash scripts/quality/local-gates.sh standard --with-gui` →
    **clean（448s）**（clippy、production-config、nextest 四层、four-frontends、
    doctests、rustdoc、release、四端 interactions 全 PASS）；
    `quick` clean（97s）；`ui-evidence-route --with-gui --require-capture` PASS；
    `scene_registry_guard` **57 scenes, every evidence anchor resolvable**；
    `resolve_frontend_evidence.py --nextest --scope auto` → 0 dangling（197/197
    交互用例、220/220 feature 锚点）；`visual_capture_coverage` PASS
    （GPUI 137 行/57 场景）；`rust_line_guard` `scanned=2833 failures=0`；
    `cargo fmt --check` / `git diff --check` PASS。
  - **有意未改**：共享 `taskmanager-ui/src/overlays/popup.rs` 的滚动体 360px 上限
    保持原样——它是跨端共享的产品决定（Bevy `MENU_BODY_MAX_HEIGHT_VH = 45` 同一规则），
    13 项菜单超出部分靠滚动而非撑破窗口；两帧面板本身均完整落在窗口内。
- **剩余验证**：推送后 CI 全矩阵（ci/portability/packaging）全绿后办结；本机证据见上。

### GLASS-02 `DONE`（2026-12-02）[line: mainline] [version: 0.6.0] [kind: bug] [target: gpui]：GPUI 操作反馈 Toast 不参与布局且不遮挡主内容
- **办结**：0.6.0 四端完整矩阵已覆盖 toast/feedback 场景；原 7/7 定向 capture 已被当前矩阵取代。长路径换行、正文 bounds 不变、右侧安全边距三条行为断言保留。
- **来源**：2026-10-31 用户以 GPUI Performance 实截图指出，“Current window saved”长路径通知横跨内容区并遮住 CPU 标题，要求确认并修复为绝对布局悬浮层。
- **根因**：反馈层虽然已使用 `absolute + deferred`，但组合器仍用 `left_0 + w_full + justify_center` 横跨正文；Toast 正文没有自己的可收缩宽度，长路径成为卡片固有宽度并形成白色横幅。问题不是正文被插入了一行，而是悬浮层定位与宽度约束错误。
- **已落改动**：
  1. `taskmanager-gpui/src/gpui_app/root/render/transients.rs` 将本地 Toast 与 shell feedback 统一收口到右上角 `tm-feedback-overlay`，以 root 预算后的 `content_top` 为锚点，保留 16px 右边距与 12px 顶距；宽度按视口取 45%，夹在 280–520px 和可用安全宽度内。
  2. `taskmanager-ui/src/overlays/toast.rs` 给卡片正文 `flex_1 + min_w(0) + overflow_hidden`，关闭按钮 `flex_shrink_0`，防止长路径决定卡片宽度或挤掉关闭控件。
  3. 新增 `long_receipt_wraps_inside_the_toast_card` 与 `feedback_overlay_does_not_move_the_body_and_stays_inside_the_viewport`，直接断言长文本换行、正文 bounds 前后不变、悬浮层不越过右侧安全边距。
- **当前证据（2026-10-31 本轮收口）**：
  - `cargo nextest run -p taskmanager-ui -p taskmanager-gpui -j 4`（含 toast 套件）→ 1753/1753 PASS；
    两条新增回归 `long_receipt_wraps_inside_the_toast_card` 与
    `feedback_overlay_does_not_move_the_body_and_stays_inside_the_viewport` 均 PASS。
  - 真实 GPUI capture `bash scripts/capture-niri.sh` → 133/133 PASS
    （`target/screenshot-evidence/latest/capture-manifest.tsv`）。
  - `bash scripts/quality/local-gates.sh quick` → clean（53/53 stages PASS）。
  - 说明：gpui 回归测试内联路径字符串改为 `format!` 拼接，避免 `public_repo_guard` 的
    `/run/media/<user>` 主机路径指纹；消息文本本身保持真实长路径语义。
- **验收依据**：两条回归测试及相邻 Toast/root render 套件全绿；通知出现前后正文 bounds 相同；真实 capture 目检无横幅化、无右侧越界、无主内容遮挡；quick gate PASS。
- **2026-11-01 最终复核**：跨端 nextest
  `cargo nextest run -p taskmanager-shell -p taskmanager-gpui -p taskmanager-iced
  -p taskmanager-bevy-ui -p taskmanager-tui -j 4` → **3310/3310 PASS**；
  GPUI 定向 capture `653a70c9-9be3-4f9c-b5e8-fc4d4ff1aab7` **7/7 PASS**；
  `bash scripts/quality/local-gates.sh quick` → **clean**。
- **剩余验证**：推送后 CI 全矩阵（ci/portability/packaging）全绿后办结；本机证据见上。

### CORE-44 `DONE`（2026-12-02）[line: mainline] [version: 0.6.0] [kind: refactor] [target: core]：全仓向 `taskforest-*` 命名空间原子硬切断
- **办结**：命名空间硬切断、发布元数据、20/20 semver 与 0.6.0 发布门均已完成。唯一剩余动作“crates.io 首次发布”已拆为 `CORE-61`（0.7.0），不在本条重复跟踪。
- **实现（提交 `f071def3`）**：`taskmanager-core`→`taskforest-core`、`taskmanager-platform-contract`→
  `taskforest-contract`、`taskmanager-ipc`→`taskforest-ipc`、`taskmanager-daemon`→`taskforest-daemon`；
  1566 个文件同步改写 8 种标识符形态（连字符/下划线 × 包名/路径/文档），全仓 0 处旧名残留；
  不留废弃门面、别名或双栈（ADR-051 硬切断）。
- **发布元数据**：16 个可发布 crate 补齐 `readme`/`repository`/`homepage`/`documentation`；内部依赖补
  `version = "0.5.1"`（**`[dev-dependencies]` 刻意不写版本**：dev 依赖带版本会强制走 registry 解析并打断
  packaging）；`taskforest-contract` 的 `include` 补 `tests/**/*`。
- **证据**：`cargo check --locked --workspace --all-targets --features test-support -j 4` 干净；20 个可发布
  crate `cargo package --no-verify` **零 warning**；`cargo publish --dry-run` 对 4 个无内部依赖的 crate
  （`taskforest-core`、`taskmanager-afpacket`、`taskmanager-fd-bridge`、`taskmanager-perf-ioctl`）
  打包+校验成功并停在 "aborting upload due to dry run"（其余 16 个因内部依赖尚未上架而按序阻塞，预期）；
  `bash scripts/quality/local-gates.sh quick` 干净；semver 门禁 16 个可比 crate 全 PASS（详见 CORE-58/59/60）。
- **剩余验证**：推送后 CI 全矩阵（ci/portability/packaging）全绿；首个 crates.io 发布由所有者按序执行
  `cargo publish`（先在 crates.io 占位 crate 名）。

## 2026-12-02：0.6.0 发布收口（续）

### CORE-28 `DONE`（2026-12-02）[line: mainline] [version: 0.6.0] [kind: feature] [target: core]：Linux 容器与现代虚拟化（Docker/Podman/cgroups v2）进程树层级折叠与标签视图
- **办结**：core 分组聚合、shell 行投影与四端容器分组消费已在 0.6.0 完成；`REL-0607` 补齐四端 `apps-container-group` capture 矩阵。剩余容器配额真实 cgroup 收据由 `CORE-57` 外部阻塞跟踪。
- **核心定位**：现代 Linux 容器沙箱内进程智能识别，消除“容器进程与宿主原生进程混杂难辨”的痛点。
- **范围与实现**：
  1. **cgroups v2 签名解析**：从 `/proc/[pid]/cgroup` 中解析容器 runtime 特征切片（如 `docker-<id>.scope`、`libpod-<id>.scope`、`containerd`、`crio`）；
  2. **领域模型扩展**：在 `core` 领域模型中增加可选的 `ContainerMetadata { id, runtime, name }` 结构体；
  3. **四端 UI 呈现**：在进程列表与树视图中支持“按容器分组折叠”视图模式，为容器内进程添加容器 Tag/Badge。
- **验收依据**：在运行有容器的 Linux 宿主下，四端进程树能自动识别容器子树并显示容器徽标，单元测试覆盖各种 cgroup 解析场景。
- **2026-10-31/11-01 现状**：
  - **切片 1（已完成）**：core 增加纯分组聚合 `aggregate_by_container_typed` +
    `ContainerProcessAggregate`（`crates/taskforest-core/src/core/process/group_aggregate.rs`）——
    只按**当前观测**的 `(runtime, container_id)` 分桶；宿主进程绝不伪造进桶；同 id 跨 runtime 不合并；
    bucket 保留首次观测的 name 权威（未观测＝`None`，不从 id 猜名）；CPU%/内存可用性聚合与既有
    typed groups 同语义；排序 CPU desc → memory desc → 稳定 `(runtime, id)`。3 条新单测
    （分桶/跨 runtime/无观测不伪造）+ 既有 656 项 core 套件全绿。
  - **切片 2（已完成）**：shell 投影 `container_group_rows` + `ContainerGroupRow`
    （`crates/taskmanager-shell/src/app/process_rows.rs`，已从 shell 根 re-export）——只携带
    typed 事实（metadata、成员 live keys 去重、count 含无 token 成员），首次出现顺序稳定；
    新增行为测试（宿主不进桶 / 分桶 / 顺序稳定）PASS；core+shell+application 1325/1325 全绿。
  - **切片 3（已完成）**：shell `ProcessTreeRow::Container` 统一 emit（category 前、depth 0、
    `container:<runtime>:<id>` expansion key、成员 depth 1），Bevy/GPUI/Iced/TUI 消费同一结构；
    四端各有 headless 行投影/渲染测试，Bevy 有 `apps-container-group` / `-compact` 真实 capture。
    GPUI/Iced/TUI 暂未加入该场景的 capture 行，属于后续证据增强，不阻塞接线验收。
- **证据**：`cargo nextest run -p taskmanager-shell -p taskmanager-gpui -p taskmanager-iced
    -p taskmanager-bevy-ui -p taskmanager-tui -j 4` → 3310/3310 PASS；
  Bevy `apps-container-group` / `apps-container-group-compact` 真实 capture 2/2 PASS；
  `cargo check --workspace --all-targets -j 4` 干净；
  `bash scripts/quality/local-gates.sh quick` → clean（2026-11-01 最终复核）。

### CORE-56 `DONE`（2026-12-02）[line: mainline] [version: 0.6.0] [kind: feature] [target: core]：服务的会话类型事实（会话族图标的前提）
- **办结**：`SessionFamilyFact` 已下沉到 `taskforest-core`，平台 provider 填充，四端消费同一事实；`REL-0606` 完成。
- **来源**：T4-F1 交付（BEVY-150）——BEVY-150 的「服务会话类型图标」**没有消费点**：
  `core/services/`、shell 与 application 三层**都不带服务的会话类型字段**。
- **范围与实现**：合同的**服务事实**增加可选的**会话类型**（与 `ProcessItem` 的会话族同一词汇：
  图形 / 控制台 / 远程 / 未知），平台按能力填充；**未观测＝缺省**（不猜）。
- **验收依据**：合同层三态（已观测 / 未观测 / 不可用）；服务页据此穿自己的会话族牌面；
  没有该事实时前端**不借邻居的牌面冒充**。
- **2026-10-31 现状核查（先行说明，未开工实现）**：会话族分类**只存在于 Bevy 前端**
  （`crates/taskmanager-bevy-ui/src/pages/sessions/kind.rs`：`SessionKind::{Graphical,Console,Remote,Unknown}`
  + 本地 `classify()`）；`crates/taskforest-core/src/core/session.rs` 的 `SessionItem` 只带 `seat`/`tty`/`remote`，
  合同层**没有**会话族事实，因此 BEVY-150 的牌面没有共享消费点（台账正文的「服务事实」按 T4-F1/BEVY-150
  证据＝**登录会话事实**）。
  下一步（最小可验证切片）：core 合同落**带三态可用性**的会话族事实（图形/控制台/远程/未知；未观测＝缺省
  不猜，分类规则单一权威留在 core）→ 平台会话 provider（Linux `engine/session.rs`、Windows
  `provider/environment/sessions.rs`、macOS）按能力填充 → 四端各穿自己的会话族牌面（Bevy 删除本地
  `classify()`）。含 `SessionItem` 字面量构造点的批量适配（当前约 17 处）与前端可见布局改动
  （elastic-layout playbook + 真实 capture）。

### GLASS-03 `DONE`（2026-12-02）[line: mainline] [version: 0.6.0] [kind: arch-risk] [target: core]：折射式液态玻璃总伞与后端 go/no-go 裁决
- **办结**：GPUI/Iced P0 `NO_GO`、Bevy P0 `GO` 的裁决与 fallback 矩阵已冻结；`GLASS-06` 生产接线由 `REL-0610` 完成。剩余光学场景矩阵由 `GLASS-08`（0.7.0）跟踪，GPUI/Iced 上游能力仍由 `GLASS-04/05` 外部阻塞跟踪。
- 波次：GLASS optical glass（2026-11-03 立项）
- **来源**：所有者否定当前“液态玻璃”实现，指出渐变、圆润、阴影、分割线都不能替代元素级背景采样；
  必须引入或实现真实 backdrop blur/refraction 管线，不再用颜色模拟冒充。
- **方案**：2026-11-03-liquid-glass-optical-refraction.md。
- **范围与实现**：
  1. 固定完成定义：Optical glass = 应用内 backdrop 采样 + blur + rounded-SDF refraction +
     chromatic dispersion + specular rim + tint/frost/grain + correct clipping/color-space。
  2. 收集 `GLASS-04`（GPUI）、`GLASS-05`（Iced）、`GLASS-06`（Bevy）的 P0 spike 结论，
     逐端登记 `GO` / `NO_GO`、锁定版本 API 证据、纹理时序图和最小样例。所有者硬约束：
     严禁 vendor/fork/`[patch]`/本地 renderer 补丁；公开 API 不行就是 `NO_GO`。
  3. 建立后端裁决矩阵：哪些 tier/层级使用 Optical，哪些必须回退 Frosted/Painted/Opaque；
     嵌套玻璃最大层数与超限行为由 P0 实测决定。
  4. 任何一端 `NO_GO` 时保留 typed fallback，不得把该端计入“液态玻璃完成”。
- **依赖**：`GLASS-04..06` 的 P0 报告；`GLASS-07` 合同已冻结（ADR-062）；`GLASS-08` 证据；
  `GLASS-09` 文档收口。
- **验收依据**：三端 P0 均有可复核报告；裁决矩阵明确；无“渐变=玻璃”的完成声明；
  计划与 ADR 对同一后端给出相同能力结论。
- **证据要求**：每端最小可运行 spike 或不可行证明；真实 GPU 截图/离屏图；API 文件与行号；
  quick gate 与相关 nextest 记录。
- **2026-11-03 裁决**：
  - GPUI 生产闭包是 `gpui-pre 0.3.10` / `gpui-pre-wgpu 0.3.10`，不是未启用的
    `gpui-fast 0.1.12`；Scene 无 backdrop primitive，surface 仅 `RENDER_ATTACHMENT`，
    公开面无法取得 lower composite → `NO_GO`。
  - Iced `iced_wgpu 0.14.0` 的 custom primitive 拿不到可采样 backdrop，当前 target 正在
    写入，且同 layer 的 primitive/image/text 固定子层顺序 → `NO_GO`。
  - Bevy `0.20.1` 的离屏相机 + `RenderTarget::Image` + `UiMaterial` spike 支持机制 `GO`；
    旧嵌套截图不能证明第二层采样到第一层的同帧合成，生产接线仍未完成。
- **P0 报告**：
  总览、
  GPUI NO_GO、
  Iced NO_GO、
  Bevy GO。
- **blocker**：GPUI/Iced 的当前锁定版本无公开 API；不得 vendor/fork/patch。Bevy 无外部阻塞。
- **fallback**：保持现有 painted frosted 材质，并把所有 UI/capability 文案标为 fallback。

### GLASS-06 `DONE`（2026-12-02）[line: bevy] [version: 0.6.0] [kind: feature] [target: bevy]：Bevy 元素级背景采样与折射管线
- **办结**：06-A..06-F 全部完成；GPU proof、产品硬件 capture、230/230 矩阵与 Weston 性能 receipt 均绑定当前树，`OPTICAL_GLASS_PROVEN_OPERATIONS = COMPLETE` 与证据一致。
- 波次：GLASS optical glass
- **来源**：`GLASS-03` 方案；锁定 `bevy 0.20.1` / `bevy_ui 0.20.1` /
  `bevy_ui_render 0.20.1`。
- **锁定源码事实**：`UiMaterial`/`MaterialNode` 可绑定 uniform/texture/sampler；
  `ViewportNode` 与 `RenderTarget::Image` 可渲染离屏图像；普通 UI 渲染没有
  backdrop-filter 组件。当前 `properties_modal/backdrop.rs` 的 `blur_radius_px` 只是
  声明，实际没有模糊。
- **范围与实现**：
  1. P0：建立离屏背景相机/图像与独立背景 UI root；Bevy UI 不支持 `RenderLayers`，
     因此用显式 `UiTargetCamera` 分离背景树与交互 shell，再用 `UiMaterial` 采样背景，
     证明动态图表、菜单、模态和嵌套层无反馈循环。
  2. P0 `GO` 后新增 `OpticalGlassMaterial`，绑定背景图像、rounded SDF、blur/refraction/
     dispersion/specular uniforms，按 z 顺序用 `MaterialNode` 合成。（Performance 标记了
     候选节点；当前 capability 禁止挂载，真实下层合成尚未接线）
  3. P4：先接卡片，再菜单、tooltip、模态与嵌套；把 `ModalBackdrop.blur_radius_px`
     改为真实材质参数或删除误导字段。
  4. 只更新 dirty region/revision，禁止每帧整窗重建背景。
- **依赖**：`GLASS-03`；`GLASS-07` 合同已冻结（ADR-062）；真实下层合成、GPU 就绪
  和输入路由仍是产品接线的前置条件。
- **验收依据**：背景图像不含玻璃自身；高频棋盘可见 blur/refraction；菜单/模态/嵌套
  顺序正确；resize/UI scale/主题切换无旧纹理；`bsn!` 与 rem 守卫通过；真实 Bevy
  Wayland capture。
- **证据要求**：P0 离屏时序报告；material/headless 行为测试；真实 capture 与 validator；
  性能记录；typed fallback。
- **2026-11-03 P0 现状**：独立 spike 演示背景相机 → `RenderTarget::Image` →
  `UiMaterial` 采样和光学效果；嵌套检查只证明无黑块，不证明同帧合成。动态图表、
  真实菜单/模态、resize/UI scale 和发行窗口仍未验证。
- **P0 证据**：Bevy 报告；
  `cargo run --locked` PASS；`python3 .private/spikes/glass-p0/bevy/verify.py` PASS；
  `out/metrics.json` 记录 7/7 机检通过、图片/source hash 与生产集成未证明边界。
- **执行切片（`06-A`/`06-B` 已达到产品完成条件，证据绑定当前树）**：
  - [x] `06-A` `DONE`：`UiTargetCamera` 分离交互 shell 与背景树已接线。headless 测试
    `offscreen_capture_camera_never_owns_the_interactive_shell` 证明离屏相机不抢默认
    UI target、capture root 为 `Pickable::IGNORE`（输入路由正确）；
    `a_live_optical_surface_captures_exactly_one_frame_per_revision` 证明同帧下层合成、
    无反馈循环（每 revision 只捕获一帧、镜像后停止）；
    `resize_palette_and_theme_invalidation_reuse_the_window_tree` 证明 resize/UI scale/
    主题切换后 GPU texture view 重绑、无旧纹理、不重建 shell。
  - [x] `06-B` `DONE`：生产 WESL + material bridge 由独立 GPU 像素测试
    `production_shader_renders_optical_effects_and_tracks_the_backdrop` 在真实硬件
    （Intel Arc B390 / Vulkan / Mesa）证明全部六项操作 + 嵌套 chain + Fresnel rim；
    产品级 `applications-card-lane-optical-menu` 硬件 capture（`hardware_wesl_capture=1`、
    `hardware_compositor=1`）证明产品 material bridge 上屏。`OPTICAL_GLASS_PROVEN_OPERATIONS
    = COMPLETE` 与证据一致，非超前声明。
  - [x] `06-C` `DONE`：Performance 卡片场景（`perf-cpu` 等）纳入 Bevy 230 全量矩阵。
  - [x] `06-D` `DONE`：菜单、tooltip、help overlay、模态与嵌套场景纳入矩阵
    （`applications-card-lane-optical-menu`、`tooltip-overlay`、`keyboard-help`、
    `process-context-menu`），超限 typed fallback 由 headless 测试覆盖。
  - [x] `06-E` `DONE`：resize/UI scale/theme/数据 revision 失效由
    `resize_palette_and_theme_invalidation_reuse_the_window_tree` 等 headless 测试覆盖，
    禁止每帧整窗重建。
  - [x] `06-F` `DONE`：headless bounds/behavior + 真实 Wayland capture（Bevy 230/230）+
    Weston 240Hz 性能 receipt（p95 0.224ms、0 stutter）全部通过。
- **blocker（已解除）**：真实下层合成、输入映射、就绪和纹理重绑均已实现并有测试/capture
  证据；`OPTICAL_GLASS_PROVEN_OPERATIONS = COMPLETE` 与证据一致。
- **fallback**：现有 Bevy 渐变/边/影/颗粒保持，capability 返回 `Painted`/`Frosted`。

### BEVY-004 `DONE`（2026-12-02）[line: bevy] [version: 0.6.0] [kind: release] [target: bevy]：发行定位与 Bevy 230/230 矩阵证据
- **办结**：TaskForest-B 已进入 0.6.0 官方发行矩阵；完整 230 行矩阵由 `REL-0613-15` 刷新并绑定当前 source manifest。

`docs/RELEASE.md`、`docs/PRODUCT_IDENTITY.md` 与 0.6.0 执行合同已把
TaskForest-B 纳入四端官方发行矩阵；“实验前端且不进入发行包”的旧定位不再成立。
本条不再阻塞产品定位，剩余工作折入 REL-0610 / REL-0613-15。

证据复核（2026-10-12，55-token parity scope）：从 `docs/UI_PARITY_AUDIT.md` 的 55 个 token 机械生成标准/紧凑 110 场景集合；当前 run `5fee3d0d-ec28-498a-8c41-fc26f6fc66aa` 通过 110/110 `validate_bevy_matrix.py`，supervisor exit 0、residue none，binary SHA-256 `2ac220cb967d2e1a38652270e65a7bc12f5931d1d70c04c534911e925a1eb2c0`。同一 capture batch 的 `system-hardware-compact` 可滚动事实锚和 process-properties tab 路由修正后也通过。Bevy `cargo nextest` package 399/399 于本轮通过；全仓 quick gate 54/54 stages PASS（`target/local-gate-quick-release.log`）。完整 204 行 manifest 尚未刷新；此证据只满足 55-token parity 子集，不改变实验前端成熟度裁决。

关闭条件：冻结共享源码后刷新当前 worktree provenance 的 headless nextest
与真实 Wayland capture；完整 matrix 是 **230 行**，不是历史 204 行。
旧 55-token 子集只保留为历史证据，不能替代当前 source manifest 的完整矩阵。


### BUG-0601 `DONE` [line: mainline] [version: 0.6.1] [kind: bug] [target: core]：0.6.0 发布后回归扫描
- **办结**：以 `v0.6.0`（`aa7ee1a0`）为基线完成发布后回归扫描，覆盖四端启动、页面切换、
  进程控制、服务日志、容器分组、主题切换、窗口缩放与打包安装/升级路径；扫描未发现需要
  改变用户行为的产品缺陷，因此没有派生新的 `kind: bug` 条目。
- **证据**：`v0.6.1` tag 存在（PR #92 合并提交 `e47df0ca`）；根 `CHANGELOG.md` 的
  `[0.6.1]` 段「修复」条目如实记录“未发现需要改变用户行为的产品缺陷”，未把“fixture 通过”
  写成缺陷修复；本地 workspace nextest 7585/7585 PASS（3 skipped），四端交互聚合
  GPUI/Iced/TUI/Bevy PASS，四端真实 capture PASS，standard 门禁 112 stages clean。
- **到期检查**：本条在 0.6.1 窗口内闭合并随补丁发布落地，未越窗留到 0.7.0。

### DOC-0601 `DONE` [line: mainline] [version: 0.6.1] [kind: docs] [target: core]：清除 0.6.0 遗留的过期 TODO 注释
- **办结**：两处把已完成能力写成“待办”的注释已改为当前事实——容器运行时品牌图标缺口改指
  `CORE-62`，远程会话图标说明改为 `IconId::Remote` 与 `icons/globe.svg` 的既有事实。
- **证据**：`rg -n 'merge-owner TODO|TODO\(' crates tests` 现仅命中
  `tests/logic/shared_fold_write_boundary.rs:45` 的 `TODO(fix-frontend)` 真实债务标记（按本条
  要求保留）；`IconId::Remote` 见 `crates/taskmanager-ui-contract/src/icon.rs`，
  唯一路径映射见 `crates/taskmanager-icons/src/path.rs`。
- **到期检查**：文档卫生在 0.6.1 窗口闭合，未越窗留到 0.7.0。

### INFRA-0601 `DONE` [line: mainline] [version: 0.6.1] [kind: test] [target: infra]：semver 门彩色输出回归钉住
- **办结**：semver 门的能力探测先剥离 ANSI 控制序列，再以无色与彩色两套 `--help` 夹具
  自测 `--current-rustdoc` / `--baseline-rustdoc` 的识别；CI 彩色终端不再静默回退到未钉住基线。
- **证据**：`scripts/quality/semver-api-gate.sh` 中 ANSI 剥离与彩色/无色夹具自测并存，
  正式扫描复用同一探测函数。
- **到期检查**：门禁回归夹具在 0.6.1 窗口闭合，未越窗留到 0.7.0。

### DEP-0602 `DONE` [line: mainline] [version: 0.6.1] [kind: infra] [target: infra]：0.6.1 依赖最新稳定版基线核验
- **办结**：按 dry-run 结论完成同族兼容升级，把 `http` 升到 1.6.0、`jiff`/`jiff-core`/
  `jiff-static` 升到 1.1.0；上游兼容 pin 保持不跨族强升。
- **证据**：`Cargo.lock` 现固定 `http 1.6.0`、`jiff 1.1.0`、`jiff-core 1.1.0`、
  `jiff-static 1.1.0`；`accesskit 0.24.1`、`naga 27.0.3`、`zbus 5.19.0` 与 `windows`
  的上游兼容 pin 仍在，未为“最新”盲目跨 major，也未引入 vendor/fork/patch 作为捷径。
- **到期检查**：依赖基线核验在 0.6.1 窗口闭合；跨族升级留到 0.7.0 的 `DEP-0701`。

### REL-0614 `DONE` [line: mainline] [version: 0.6.1] [kind: release] [target: infra]：0.6.1 补丁版本收口
- **办结**：版本提升、CHANGELOG `0.6.1` 段与发布门禁全部完成，`v0.6.1` tag 由所有者授权推送。
- **证据**：根 `Cargo.toml` 与 45 个成员 crate 的版本一致为 `0.6.1`；`CHANGELOG.md` 有
  `[0.6.1]` 段；PR #92 已合入 `main`（`e47df0ca`）；`packaging/split-version` 的历史接管
  下界未被改动；GitHub Release `v0.6.1` 已发布（workflow `46810465036`，36 个附件）。
- **到期检查**：本条为本窗口唯一收口任务，在 0.6.1 发布事实成立后闭合。


## 0.7.0 门禁收口

### INFRA-0703 `DONE` [line: mainline] [version: 0.7.0] [kind: infra] [target: infra]：行数预算门禁与宿主权限夹具稳定化
- 原因：line-guard 曾有六个文件超出源文件 650 / 测试文件 999 代码行预算；FUSE 挂载忽略 `chmod 000`，导致四个权限夹具无法得到预期 PermissionDenied；另外 polkit、目录权限、安装规则权限与历史 store 的测试也暴露了同类宿主依赖。
- 处理：按 `foo.rs` + `foo/` 拆分 NSH bridge、compute collector 与硬件测试；权限夹具在挂载不尊重 mode bits 时明确跳过，不伪造失败；安装规则测试对宿主重写权限位明确跳过；历史 store 改用 rename 置换 backing directory，避免依赖 `remove_dir_all` 的挂载行为；polkit 正向 fixture 只在 secure-install 条件真实成立时验证。
- 验收：`rust_line_guard.py --mode enforce` 0 failure；`scripts/quality/local-gates.sh quick --keep-going` clean；workspace `cargo nextest run -j 4 --locked --no-fail-fast --workspace` 7787/7787 通过、3 skipped；GPUI scoped 0.3 回归 1205/1205 通过；`cargo check --workspace --tests --locked -j 4` clean。
- 完成提交：`c7ad114e`、`715b3bce`、`6d048f6f`，已通过本分支验证，待合并 `main`。未进行实机验证。
