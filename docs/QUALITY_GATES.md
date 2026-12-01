# TaskForest 质量门禁

本文定义当前公开仓库的验证层级。门禁证明行为、边界和发布构造，不使用内部评分、截图数量或主机回执替代产品验证。

## 1. 合并门

对 `main` 的 pull request 和 push 同时运行 Linux 与 Windows 阻塞 CI：

| 检查 | 目的 |
|---|---|
| public-repo guard | 拒绝私有路径、真实截图、个人邮箱、凭据模式和主机路径 |
| cargo-deny | 拒绝已知漏洞、不允许的许可证和依赖策略违规 |
| Python/Shell 政策门 | 检查安装清单、自动化安全、模块边界和测试布局 |
| rustfmt / clippy / production-config | 格式、warning-free 编译与不带 test-support 的生产配置 |
| Bevy 光学能力声明门 | 把 `COMPLETE` 声明绑定到实时 `RenderAdapterInfo`、生产 WESL 证明与新鲜 receipt，禁止 palette 常量冒充证据 |
| 公共资源单源门（ADR-063） | standard `nextest-logic` 与 CI `test` job 阻塞：文案侧 `only_the_owner_holds_the_message_layer` 零容忍第二字典/`Language`/语言字面表，`no_frontend_paints_chinese_copy_the_catalog_does_not_own` 零容忍未入库中文，`t` 字面量/动态键/键对称门零容忍悬空 key，`hard_copied_widget_copy_stays_within_its_audited_census` 五端全 0；主题与字型侧（`typography_authority_gate_test`）`no_frontend_spells_a_font_family_name`/`no_frontend_spells_a_hardcoded_type_size`/`no_frontend_spells_a_hardcoded_font_weight`/`no_frontend_reimplements_a_theme_axis_codec` 四门零容忍，`the_bundled_font_collection_is_the_asset_table` 与 `the_public_axis_codecs_round_trip_and_match_the_wire_tokens` 焊死字节表与 token 词汇；每个扫描门都配阴性对照自证非空，新增绘制/字号入口须同变更登记 |
| release build | 验证四端独立前端产品发布形态（PR 用无 LTO 冒烟 profile，main 与 tag 用完整发布 profile） |
| package stage simulation | 验证 Linux 安装树、权限和 polkit 路径 |
| workspace nextest | 行为和平台无关契约 |
| public API semver gate | 拒绝相对基线的 Rust 签名级破坏；未发布的 `taskforest-*` crate 以 git rev 为基线，首次发布后改用已发布版本 |
| doctests / rustdoc | 文档代码和公开 API 链接 |
| fallback feature matrix | 验证可选 provider 不产生产品 SKU 分叉 |
| CORE-04 functional matrix | 验证每个产品意图在 GPUI/Iced/TUI/Bevy 都有显式 surface decision |
| capability delivery registry | 拒绝参考层把语义合同能力声明为已挂载组件（`Reference`）；语义合同须声明 `Ported`，集合只按挂载证据增长 |

CI 与本地门禁都使用 [`rust-toolchain.toml`](../rust-toolchain.toml) 声明的 1.100.0；`Cargo.toml` 的 `rust-version` 仅是兼容性下限。
所有 Cargo 验证使用锁文件，并行度不超过四。Windows 原生边界以及 macOS 编译/库测试在每次 PR 与 main push 的
portability workflow 中阻塞运行；macOS 打包和真实设备视觉验证仍然 deferred，跨平台编译不能替代原生 API 或设备证据。

## 2. 本地层级

### 强制测试执行器规则

这是不可豁免的仓库规则：除 doctest 外，任何测试、集成测试、GUI/headless 测试和
覆盖率测试都必须通过 `cargo nextest run ... -j 4`（覆盖率使用
`cargo llvm-cov nextest ... -j 4`）。测试命令只允许在明确带有 `--doc` 的
doctest，并且必须带 `-j 4`；裸测试命令、带 `--tests` 的变体或其它非 doctest
形式都会被 `scripts/quality/test_runner_guard.py` 拒绝。`cargo nextest list` 仅用于发现，
不能替代实际的 `nextest run`。

统一入口为：

```bash
bash scripts/quality/local-gates.sh quick
bash scripts/quality/local-gates.sh standard
bash scripts/quality/local-gates.sh extended
```

- `quick`：公开边界、文档、格式、依赖版本底线、模块、安装清单、自动化、测试执行器、测试布局政策门，以及 `release-pin-parity`（四个共享 crate 锁定 crates.io 精确版本，锁文件带 registry source/checksum，绝不接受本机 `[patch]` 或 Git rev 源）、`clippy-parity`、`production-config-wiring`、`clippy-ratchet`、`allow-ceiling`、`semver-checks`、`inline-path`、`flatpak-manifest`、`linux-sandbox-packaging`、`soak-stability`、根浸泡套件 `tests/soak.rs`、五份共享律法门、四类 owner 门、`wired-tests`、`chart-slot-owner`、`input-modality-owner` 和 `capture-isolation`。每道门的规则正文与自测归各自 owner；`scripts/quality/local-gates.sh` 是唯一阶段编排。私有补充层按能力探测运行：`frontend-duplicate-adjudication` 读取本仓四前端的实时漏斗并逐族裁决；`background-compositor-guard` 用 AST 拒绝裸 Wayland socket、宿主 display 或错误 `start_host` 元组；缺材料时显式 SKIP，强制开启但缺能力则真 FAIL。跨出两仓范围的旧 `funnel-adjudication-self`、`numeric-fact-census`、`owner-import-shape`、`owner-family-call-sites` 已退役：前两类由 kit 的 TF+kit CI 普查替代，后两类由公共 `inline-path` 与共享 owner 门替代。
- `standard`：quick + dependency audit、clippy、production-config、nextest、doctest、rustdoc、release build、平台无关形态矩阵，以及 Linux release/package smoke；
- `extended`：standard + coverage、mutation、Miri、fuzz 和性能/体积回归。

**范围隔离**：并行前端线共用一个工作区时，追加 `--scope <core|bevy|gpui|iced|tui>`
把 cargo 阶段（fmt/clippy/nextest/doctests/rustdoc）和源码面政策门限制在该前端的
"core + 依赖闭包 + 自身 crate"（闭包由 `cargo tree` 从锁文件推导，不是手工清单）；
跨前端的根验收层、形态矩阵和 release smoke 记为 SKIP，由主线/合并负责人在 `all`
（默认）下承担。例：Bevy 线的日常门禁是
`bash scripts/quality/local-gates.sh standard --scope bevy`（Bevy 交互矩阵为 headless，
scoped 下随 standard 直接运行）。

**共享锁降级**：开发阶段若另一条线正持续改写共享 Cargo.lock，`lock-consistency` 探针等不到稳定窗口时，本次运行
显式降级为不带 `--locked`（summary 记 FALLBACK，子脚本经 `TM_CARGO_LOCK` 同步），而不是各阶段以晦涩的锁错误
失败；合并前合并负责人仍须以 `all` + 锁定模式重跑。

默认遇到首个失败即退出；需要一次性收集多个失败时显式追加 `--keep-going`。Linux `release/package smoke` 与 CI 使用
同一入口，平台不具备 Linux 打包能力时不在 Windows/macOS 本地门禁中伪造通过。

Windows 开发机使用 `scripts/windows/local-gates.sh`，通过 Git Bash 调用同一组可移植门禁；
Windows telemetry、测试和 helper 不使用 PowerShell 或其他命令解释器采集系统事实。

Bevy UI 资源访问由 `scripts/quality/bevy_world_access_guard.py` 在 quick 与 CI 中检查：
生产源码不得接收整世界或通过 App、hook、排队闭包绕过显式参数；范围见 [Bevy 章程](../crates/taskmanager-bevy-ui/docs/BEVY_UI_FRONTEND.md)。

### 依赖解析与 API 兼容门禁

- **公共 API 兼容门禁（semver）**：阶段名 `semver-checks`，属 standard 层（要重建当前树与基线树，放不进 quick 预算）；缺 `cargo-semver-checks` 时本地 SKIP、CI 必装并阻塞；**scratch 写不下也记 SKIP（exit 2，门不可用）**：门先在选定 scratch（`SEMVER_SCRATCH` → `TMPDIR` → 仓库忽略的 `.tmp`）上做 128 MiB 实写容量探针，配额/空间不足的 I/O 失败绝不报成「破坏了公开 API」（R125 前 `/tmp` qgroup 耗尽即产生过这种假 FAIL）。基线遵循 ADR-060：发布库用 `taskforest-*` 命名空间，**首次发布前**基线是 git rev（`--baseline-rev`），**首次发布后**改用该已发布版本；基线里不存在的包名按新 crate 记 SKIP（改名后首批发布正属此形态），但**一个都没比较就判失败**——不接受「全员 SKIP 读成绿色」。通过只表示相对基线没有 Rust 签名级破坏，不证明行为/存档/协议兼容或平台运行正确性。**未发布的 breaking 版本 bump 不得假绿**：`cargo-semver-checks 0.51.0` 见到 major bump（含 `0.5→0.6` 的 0.x 破坏步）会输出 `0 checks: 260 skip` 并判 `no semver update required`；门现在把当前 rustdoc JSON 的版本强制回基线版本，让所有 lint 真跑，只有 `N major and 0 minor/patch checks failed` 才记为 `planned major bump`（列出被删 API 并提示发布后才能成为新基线），任何 minor/patch 级破坏仍 FAIL；quick 阶 `semver-major-bump-self` 三格钉住纯 major / 纯 minor / mixed 三类摘要不会被互相放过。
  **锁文件钉住的两侧构建**：0.51.0 无 `--locked`（基线侧本由工具占位工作区解析，不受仓库锁文件钉住）；门禁默认改走 `--current-rustdoc`/`--baseline-rustdoc`：`git archive` 落地基线树，两侧各以**自己那棵树**的 `cargo rustdoc --locked` 生成 rustdoc JSON（需 nightly；`SEMVER_RUSTDOC_TOOLCHAIN`/`SEMVER_RUSTDOC_JSON` 可控），工具只比对两份 JSON，于是**两侧都受各自锁文件钉住**，"所有 Cargo 验证使用锁文件"不再有例外；该流程不可用（工具太旧/缺 nightly/python3）时显式记录并回退 `--baseline-rev`，只改变基线侧钉法，不改变结论口径。
- **依赖解析与 lint 事实源门禁**：resolver v3（ADR-057）让依赖解析尊重 `rust-version` 下限；根
  `[workspace.lints]`（ADR-056）是唯一 lint 事实源，业务 crate 继承它，四个 unsafe 信任根 crate 显式声明例外，
  测试期 unsafe 必须登记。

## 3. 公开仓库门禁

`scripts/quality/public_repo_guard.py` 检查 Git 跟踪内容：

- 禁止 `.private/`、`docs/archive/`、内部评分/TODO/路线图和 host receipt；
- `docs/screenshots/` 只允许公开策略 README；
- 禁止常见私钥、token 和云凭据格式；
- 禁止未允许的邮箱以及真实用户 home/media 路径；
- 文本解码失败或可疑的大型系统快照必须显式处理，不能静默跳过。

正式发布额外使用 history 模式，要求所有历史作者邮箱使用 GitHub noreply，并确认历史对象
中不再包含私有路径。仓库首次公开前必须完成一次历史重写并通过该模式。

## 4. 文档门禁

公开文档遵循 [docs/README.md](README.md) 的路由：

- 每篇 living 文档不超过 200 行，AGENTS 保持短小；
- 本地链接必须存在且不能逃出仓库；
- 每个 crate 必须有 Role、Boundary、Contract and verification；
- 当前文档不能链接历史、评分、TODO 或真实回执；
- 规则变化直接重写正文，不追加日期流水。

## 5. 发布物门禁

tag 发布必须同时构建并验证全量 32 项产物（四端各 x64/arm64 DEB、RPM 与 MSI，加 Common 数据包与可选 Daemon 服务包）：

- 四端（G/I/T/B）与 Common、Daemon 的 DEB 包：`dpkg-deb --info` 和 `--contents` 完整校验；
- 四端（G/I/T/B）与 Common、Daemon 的 RPM 包：`rpm -qp --info`、`--list` 和 `--requires` 完整校验；
- 四端（G/I/T/B）Windows MSI 安装包：WiX 构建、MSI 数据库反编译和 payload 引用检查；
- 每个架构独立的 Linux/Windows SHA-256 清单（共 4 份清单）。

Windows 或 Linux 任一打包 job 失败，整个发布失败。所有必需文件验证完成后，单一 publish
job 才能创建或更新 GitHub Release，避免半成品发布。

## 6. 截图与真实环境

真实主机截图和回执只保存在忽略的 `.private/` 或 `target/` 中。公开截图必须来自确定性演示数据，并检查用户名、
进程、网络、设备、路径和元数据。无真实目标环境时只能报告 SKIP，不能把 fixture、编译或静态图片写成平台验证通过。

捕获后端按能力分类，不得用一个后端的成功替代另一个后端的语义验证：

- nested Niri 已建立 IPC socket 但 `niri msg` 超时：记 `BLOCKED (compositor/backend)`，既不判产品 PASS 也不判 FAIL，
  保留本地证据等待真实 compositor 或后端修复后重跑。
- gamescope 可作为单应用、固定输出尺寸的辅助像素捕获后端：只有真实 marker、PNG、source manifest 与独立验证器全通过，
  结果才覆盖 standalone 渲染与弹性布局审查；即使广播 `zwlr_layer_shell_v1` 也不能单独证明 layer surface 已合成——
  anchor、margin、exclusive zone、keyboard interactivity、output 选择、close/restart 与窗口管理仍须在目标 compositor
  验证，未建立可复现 receipt 前只能报 `SKIP`，不能冒充 Layer-Shell PASS。

## 7. 前端交互与像素证据

每个前端由同一套合同约束，证据通道按 toolkit 能力选择，全部 fail-closed：

| 前端 | headless 交互矩阵 | 真实像素证据 |
|---|---|---|
| GPUI | `scripts/parity/accept-frontend-interactions.sh gpui --scope linux`（standard `--with-gui`；内部仍调用 `scripts/accept-gpui-interactions.sh` 作为权威 runner 与回执作者） | `scripts/capture-niri.sh` / `capture-windows.sh` |
| Iced | `scripts/parity/accept-frontend-interactions.sh iced`（standard `--with-gui` / scoped `iced` 线） | `scripts/capture-iced.sh` |
| TUI | `scripts/parity/accept-frontend-interactions.sh tui`（standard `--with-gui` / scoped `tui` 线） | `scripts/capture-tui-matrix.sh`（矩阵）/ `scripts/capture-tui.sh`（单帧） |
| Bevy | `scripts/parity/accept-frontend-interactions.sh bevy`（standard `--with-gui`，Bevy 线 scoped standard 同样运行；内部仍调用 `scripts/accept-bevy-interactions.sh` 作为权威 runner 与回执作者） | `scripts/capture-bevy.sh`（Wayland-only） |

四个前端的画面证据统一默认 `TM_CAPTURE_NIRI_BACKGROUND=1`：由私有
`dbus-run-session`（无 service activation）和 `kwin_wayland --virtual` 承载 nested Niri，
按真实 PID/app-id/window-id 绑定窗口，使用
Niri `screenshot-window` 写出 PNG；验收脚本拒绝 `TM_CAPTURE_NIRI_BACKGROUND=0`，避免调试
参数意外触碰宿主桌面。需要研究可见 compositor 行为时，必须使用独立的手工调试环境，
不得把结果写入验收 receipt。
画面外观是可记录维度：scenario 表新增 `skin` 列（复用 `TM_SKIN` 词表），capture 把请求值传给应用并从 PNG 均值亮度回读 `appearance_rendered`，再按请求模式与回读结果比对得出 `appearance_control`：全部场景一致记 `honored`，任一场景不一致记 `ignored`，其余（含无法量测或不可判定项）记 `unknown`，不伪装成可控；Bevy/Iced/TUI 在 Performance/CPU 页各有 light/dark 成对场景（Bevy `performance`/`performance-dark`、Iced `cpu`/`cpu-light`、TUI 同页切换 `TM_TUI_CAPTURE_SKIN=gnome-light|gnome-dark`），保证同页可比。

每个后台 capture 必须经 `scripts/capture_supervisor.py` 获得随机 Run UUID，并将应用 binary、KWin 的
runtime/config/data/cache/state、Niri socket、D-Bus session 与 receipt 绑定到该 UUID；supervisor 使用用户 cgroup v2
和 detached watchdog 管理完整进程树。失败、取消或父进程消失都必须留下可审计 receipt 并回收 runtime；`latest` 只能由
通过独立 validator 的完整 run 在 `flock` 下以原子 pointer 发布。并发隔离由 `scripts/test_capture_isolation.py` 证明：
A/B 同时运行、窗口互不可见、单独终止 A 不得影响 B，主机 D-Bus/Wayland/KWin 状态不变，最终两个 run 都无进程和
runtime 残留。正式 0.6.0 本地收口必须以 `TM_CAPTURE_ISOLATION_GATE=1 bash scripts/quality/local-gates.sh standard`
重跑；CI/Rehearsal 若提供真实 Wayland/KWin runner，则同样强制该变量，普通无图形 runner 只能报告环境性 SKIP，
不能把它记为隔离 PASS。

发布指针除 `latest` 软链与 UUID 外还写结构化 `latest.json`，绑定 run、采集时刻与该 run 的
`source_manifest_sha256`；`scripts/evidence_status.py` 对当前树重算同一份前端作用域清单并比对，给出
`CURRENT`/`STALE`/`UNANCHORED` 的机械判定与差异文件清单，`--require-fresh` 可作门禁。参考态与候选态分离：
`scripts/evidence_promote.py` 把指定帧显式提升进 `target/<root>/reference/` 并拒绝静默覆盖。live 主机与编译
fixture 是两种数据制度，各占独立证据根（`screenshot-evidence` / `screenshot-evidence-demo`），跨前端对比必须在同一制度内进行。

Bevy 交互矩阵（统一矩阵 `scripts/parity/cross_frontend_matrix.tsv` 的 bevy 投影）由机械发现驱动：脚本先对 lib 目标做 nextest discovery，矩阵中的每个命名测试必须真实存在，然后完整运行 lib 目标；矩阵之外不存在"已登记但未运行"的用例。真实像素走嵌套 Niri，validator 对 app_id、PID/窗口身份、PNG、marker、source provenance 和当前 worktree fail-closed；无 compositor 时只报告 SKIP。

### 7.2 Bevy 光学玻璃证明

Bevy 生产材质桥在 `src/glass/optical/capability.rs` 声明能力上限；实际 capability 只由实时 `RenderAdapterInfo` 推导，无 adapter 时报告 `UNSUPPORTED`，主题立即返回 typed `Painted` 回退。quick 的 `bevy-optical-capability` 静态核对声明、门禁接线和 receipt 新鲜度；standard 的 `bevy-optical-gpu` 用 nextest discovery 确认被忽略的 `production_shader_renders_optical_effects_and_tracks_the_backdrop` 仍存在，再强制运行它，把 blur、refraction、dispersion、specular、grain、opacity、rounded clipping 和 lower-scene tracking 的通过结果写入 `target/optical-gpu-evidence/receipt.json`；`bevy-optical-capability-receipt` 复核同一源码摘要。测试打印 adapter 身份和操作清单，receipt 区分 `PROVEN`、`SOFTWARE_ADAPTER`、`NO_ADAPTER`、`SKIPPED`、`REGRESSION`；无 adapter 或软件 adapter 明确记录 `PAINTED`，不标记为光学证明，`TM_OPTICAL_GPU_GATE=1` 在二者下 fail-closed。receipt 的 `max_nested_layers=2` 与 `nesting_layers_proven=true` 是硬事实：离屏 chain camera 把第一层的真实光学像素重新发布，第二层因此采样到下层的成像结果；GPU proof 以「chain target 与 painted lower composite 的像素差」断言这条链，而 `bevy-optical-capability` 守卫核对回执天花板与 `capability.rs` 声明一致、未被证明的天花板高于一层即 fail-closed。超过两层仍由主题 typed fallback 拒绝，不得重新贴标签。

UI 边界改动由 `scripts/quality/ui-evidence-route.sh` 按真实渲染消费面路由：合同测试树、声明模块与 dev-only 前端测试树只要求 headless 交互矩阵，不索取像素回执；被真实渲染消费的合同输入模块与产品前端才在 `--require-capture` 下按消费端要求新鲜回执，未列出的 `ui-contract` 路径保持四端 fail-closed。`locales/*` 不再只按路径粗判：`scripts/quality/locale_keyset_classifier.py` 读取目录**内容**——仅当整键增删、无存活键值变更、目录文件集与跨目录键关系不变时才判为 key-set-only（只走 headless）；任一已存键值改变、形状/对称变化、目录不可解析、缺失一侧，或改动集含非目录路径，都 fail-closed 到四端。路径分类表与内容分类器均由 `scripts/quality/ui_evidence_route_guard.py` 机械钉住（quick）。

真实捕获的 provenance 与当前工作树绑定：validator 比较 git head、rustc 版本与 worktree clean/dirty 三元组；捕获期间工作树由 clean 变 dirty 会让校验失败且该次捕获不发布，dirty 状态下三元组不变即通过：捕获必须单跑并等待安静的稳定窗口，失败后在同一稳定状态重跑，不修改 validator。

### 7.3 弹性布局收口协议

所有响应式、密集详情、图表分组或固定 viewport 改动必须先遵循 [ELASTIC_LAYOUT_PLAYBOOK.md](ELASTIC_LAYOUT_PLAYBOOK.md)：由根预算推导完整 slot footprint 与 mandatory/elastic/optional 分配，lower band 只能整组准入、摘要或隐藏，底部安全带与右侧 label/value bounds 必须有 headless 断言；随后运行当前构建的真实 capture 并通过独立 validator，逐页覆盖最小、正常、tall、wide-short、窄宽与长文本状态。单张截图、fixture 或编译通过不得替代这套证据；推导步骤与状态矩阵以 playbook 为唯一权威，本节只规定收口必须留下的证据。

## 8. 验证器质量

验证器必须自动发现范围、执行目标、检查结果和副作用，并在范围为空、解析失败或回执不完整时 fail-closed。禁止用源码字符串存在性、恒真断言、固定测试数量或 `echo PASS` 证明行为。

- 静态策略守卫的禁用 token 列表按（去行注释后的）精确子串匹配生产源，夹具文本必须避开；发生碰撞时修改夹具（例如改用真实设备节点名），不得放宽或绕过守卫。
- **探测器的可见范围就是它的结论边界。** 读 Rust 的探测与普查门不得声称自己读懂了它匹配不到的代码：签名解析由唯一的平衡扫描器承担（以 `[^)]*` 取参数表、以 `<[^>]*>` 取泛型表会把带嵌套括号的签名整条漏掉，从而把"未复查"报成"无重复"），新增门一律复用该权威并保留"嵌套签名仍被看见"的夹具。逐条比对（增量/差集）门必须记录并登记探测器身份，身份未登记即拒绝比较；只改扫描逻辑同样轮换身份。
- **消失与删除都必须可归因、可证伪。** 已登记的命中从报告消失只有三条合法通道：确实被推掉（附落地证据）、被明确改判、或探测器自身变更（附涉及条目与理由/触发器）；声称"已推掉"却仍在最新报告出现的回执必须反向判红。"共享 owner 已存在""已分类""不适用"都不是删除条目的理由，此类条目改为显式类别呈现，由裁决决定 KEEP/RETIRE。报告新增任何条目类别时，判定器必须在同一变更内读取并裁决它——出现无人读取的类别即硬失败，"pass" 不得建立在"没读"之上。

## 9. 并行隔离验证与视觉对等（标准，2026-08-29 起）

**并行隔离验证**（`scripts/verify-isolated.sh <line> [gate]`，各行通用）：行门禁只在本行自己的差异上跑——脚本按本行
足迹清单（`scripts/isolated-paths/<line>.txt`）把本行未提交改动（含 intent-to-add 未跟踪文件）应用到 HEAD 私有
worktree 内执行 fmt/clippy/nextest/capture，主 checkout 永不被验证流程改动。这样兄弟线在共享 checkout 里的未提交
重构（哪怕暂时编译不过）永远不阻塞本行门禁；本行也不得因他行撕裂而宣布 SKIP。足迹清单是行声明：本行拥有或改动的
路径（含共享 crate 的行内改动）必须全部列入，隔离验证才携带全部本线事实。Cargo 锁回退沿用全仓约定（`TM_CARGO_LOCK`
空值 = 解锁，未设 = `--locked`）。

**视觉对等目检**（渲染行收口门禁）：绿色门禁只证明行为与来源，不证明观感。渲染行每轮收口必须把本行捕获与参考行捕获
逐页并排目检，差距逐条记账——修掉的进提交，暂缓的写入该行公开文档的"已知边界/存异"清单（如
`crates/taskmanager-bevy-ui/docs/BEVY_UI_FRONTEND.md`）。装饰禁止用文本字形冒充（嵌入字体无该字形即渲染 tofu）；图标走
语义注册表（`IconId` → 共享 SVG → 各 toolkit 材质化），行门禁须含机械反字形扫描与有界行单行契约测试。
