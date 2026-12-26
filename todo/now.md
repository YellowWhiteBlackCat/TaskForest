# 现在佛：当前主攻实现及直接前置

> 当前发布基线：最新公开 tag 仍为 `v0.6.1`（`e47df0ca`，2026-12-02）；补丁线 `0.6.2` 已于
> 2026-12-14 合并到 `main`（merge commit `f4e188873ef86d0bbf05d3cb022b8b4ac8f61fdc`），尚未创建 `v0.6.2` tag。
> 根包与 41 个补丁线成员 crate 为 `0.6.2`，5 个含破坏性公开 API 的成员 crate 保持 `0.7.0`。
> 当前窗口：`0.7.0` 功能窗口；`0.8.0` / `0.9.0` / `1.0.0` 条目只住
> [future.md](future.md)。
> 每条 task 的 header 必须同时登记 `[version: ...]`、`[kind: ...]`、`[target: ...]`；
> 规则见 [README.md](README.md)。待验证收口读 [past.md](past.md)。
> 0.6.1 窗口的五条（`BUG-0601`/`DOC-0601`/`INFRA-0601`/`DEP-0602`/`REL-0614`）已办结并
> 迁入 [archive.md](archive.md)。

## 0.6.2 补丁窗口（已合并；未发布 tag）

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
  以及 application 的 `enum_variant_added`。当前版本仍为 `0.6.1`，因此 CI 正确拒绝了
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

### REL-0621 `OPEN` [line: mainline] [version: 0.6.2] [kind: release] [target: infra]：0.6.2 补丁版本收口
- **版本策略补充**：根版本与当前 0.6.1 发布线 crates 升至 0.6.2；`taskforest-core`、`taskmanager-application`、`taskmanager-platform-linux`、`taskmanager-platform-runtime`、`taskmanager-ui-contract` 保持 0.7.0（它们含破坏性公开 API 变化），相关 path 依赖按目标 crate 的实际版本同步，不能全局替换。
- 波次：0.6.2 补丁发布
- **范围**：把本窗口内全部 `kind: bug` 条目修完，更新 `CHANGELOG.md` 的 `0.6.2` 段，
  统一 workspace 版本与内部依赖到 `0.6.2`，跑完整发布门禁后由所有者授权 tag `v0.6.2`。
- **依赖**：`BUG-0602`、`INFRA-0602` 全部 `DONE`。
- **验收依据**：`cargo metadata --locked` 干净；`cargo nextest run --workspace --locked -j 4`
  全绿；`TM_CAPTURE_ISOLATION_GATE=1 bash scripts/quality/local-gates.sh standard --with-gui`
  clean；GitHub Release 只包含 `0.6.2` 产物且附件计数与 0.6.0 口径一致（36 个附件）。
- **不做**：不夹带 0.7.0 功能；不修改 `packaging/split-version` 历史接管下界；不因为
  “只有文档改动”就跳过发布门禁。
