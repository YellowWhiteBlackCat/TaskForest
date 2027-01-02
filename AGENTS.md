# TaskForest 工程章程（T0）

TaskForest 是 Rust 2024 的三平台（Linux / Windows / macOS）系统监视器。**NSH 是统一产品**：
同一套应用投影与 NSH surface（`taskmanager-nsh-surface`）运行在桌面宿主（GPUI）和终端宿主
（`nsh-platform-tui`）上；`taskforest-n` 与 `taskforest-nt` 是它的两个二进制入口（ADR-066）。

## 判断主线（三原则）
- **Code is truth（代码即真相）**：需求、口头描述、文档都可能含糊失真；以可运行、可复现的
  代码与执行结果为事实。文档与代码冲突时先查真实代码与行为，再把文档改对。
- **Shift left（左移）**：校验、验证、风险排查前移到构思与生成阶段；动手前先查 owner 与
  影响面，写完即验证，不把问题留到收尾返工。
- **First principles（第一性原理）**：回到最基础的事实重新推导，不套旧模板、不照搬类比；
  制度只写当前有效事实。
- 一句话：**用代码作为判断标准 + 早期就做校验 + 依靠底层原理去推理。**

## 文档权威层级（唯一真源）
- 层级固定：`AGENTS.md`（T0：使命、主线、不可协商边界）→ [docs/README.md](docs/README.md)
  路由的 `docs/*.md`（T1：跨 crate 章程，≤200 行）→ [crates/README.md](crates/README.md)
  与各 crate README（职责 / 边界 / 契约 / 检查）→ crate `docs/`；`adr/` 只记不可逆决策；
  `todo/` 与 `plans/` 是台账与路线图的唯一权威。
- 一项事实只有一个权威来源；下层展开上层，不重定义、不回抄。规则变化直接重写当前正文，
  删除旧表述与阶段流水；`README.md` 只做人向产品介绍，不是导航。
- 公开文档不含 `.private/`、真实截图、个人邮箱、凭据与主机绝对路径；任务路由与必读集合查
  [docs/README.md](docs/README.md)，术语查 [docs/GLOSSARY.md](docs/GLOSSARY.md)。

## 不可协商边界
- 单向数据流：frontend → application → core/shell → platform runtime →
  app-host/native composition → OS。`core` 拥有 typed facts 与纯规则，`application` 拥有
  命令/reducer/ports；一个事实一个权威；禁止跨 crate forwarding facade；frontends 不直接
  读 OS 源，阻塞采集不占 UI 线程，渲染与键盘消费同一缓存投影。
- 同异律：NSH 桌面与终端共享同一 application projection、shell 语义与交互词汇；宿主差异
  只是绑定并须登记，改共享语义必须两端同批落地（[docs/ARCH.md](docs/ARCH.md) §8、
  [docs/HOST_ARCHITECTURE.md](docs/HOST_ARCHITECTURE.md)）。
- 公共 UI 资源单源（ADR-063）：`locales/*.json` + `taskmanager-application::i18n` 唯一持有
  文案，`taskmanager-theme` owns all design tokens，`IconId` + `taskmanager-icons` +
  `taskmanager-assets` 唯一持有图标语义；frontends bind, never fork. No second dictionary、
  `Language`、key enum、palette、glyph set、saved-theme decoder、font family 或手写
  size/weight；门禁零容忍。
- 安全与真实：业务 crate 是 safe Rust，`unsafe` 只在四个审计边界 crate；应用默认无特权，
  权限按能力 typed 请求且可观察；缺失、陈旧、权限不足、不支持与真实零必须区分，绝不伪造
  成功或 0；生产代码无 panic。
- 平台与组合：条件编译只用于平台轴（ADR-051）；共享层不按前端身份 `cfg`，工作区没有
  `ui-*` feature；发布库三平台平权或按平台后缀特化，命名空间 `taskforest-*`。
- 演进：core 演进硬切换，同一变更删除旧 API/别名/兼容层/双栈；只有私有 ingress decoder
  可规范化已发布格式（[docs/WIRE_DOMAIN_BOUNDARIES.md](docs/WIRE_DOMAIN_BOUNDARIES.md)）。
  导入 owner 类型用模块边界 `use`，禁长限定路径；模块用 `foo.rs` + `foo/`，禁 `foo/mod.rs`。
- 测试与证据：非 doctest 一律 `cargo nextest run ... -j 4`，只有显式
  `cargo test --doc ... -j 4` 可跑 doctest（细则见 [docs/QUALITY_GATES.md](docs/QUALITY_GATES.md) §2）；
  测试证明真实行为与副作用，不用源码文本代理语义；Windows 采集、测试与 helper 不用 PowerShell
  等命令解释器。

## 工作协议
- 日常在 `main` 推进；保留无关工作。使用共享 `target/` 与 `.tmp/`，并行不超过四；临时产物
  自建自收。
- 验证按当前环境最大化：本机可证的行为必须实测到边界；本机不可证的目标平台差异保留 typed
  未验证/人工台账并继续共享层推进，不因缺少他平台环境阻塞；但不得把未验证写成完成，安全、
  精确身份、权限与零伪造观测等核心不变式缺口仍须阻塞。细则见
  [docs/CROSSPLATFORM_STRATEGY.md](docs/CROSSPLATFORM_STRATEGY.md) 与
  [docs/QUALITY_GATES.md](docs/QUALITY_GATES.md)。
- 收口前跑 `bash scripts/quality/local-gates.sh quick`，按 [docs/STANDARDS.md](docs/STANDARDS.md) §8
  过八问并报告 pass/fail/skip 与证据；可见布局改动走完
  [docs/ELASTIC_LAYOUT_PLAYBOOK.md](docs/ELASTIC_LAYOUT_PLAYBOOK.md) 的预算、应用与真实 capture。
- 其余细节（lint 继承、unsafe 豁免、semver、`foo.rs`/文件规模、安装树等）归对应 T1 owner；
  不在 T0 复制。
