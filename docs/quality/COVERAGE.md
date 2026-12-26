# 覆盖率门禁口径

当前状态的覆盖率门禁说明。[QUALITY_GATES.md](../QUALITY_GATES.md) 是层级编排
的 owner，本文只解释「数字怎么来」与「缺口怎么记」。

## 两道下限

extended 层跑一次覆盖率测量，两道门读**同一份** lcov 报告：

1. 工作区总下限：`cargo llvm-cov nextest ... --fail-under-lines 71`。
2. 逐 crate 下限：`scripts/quality/per_crate_coverage_gate.py --check`，下限表在
   [`coverage-floors.toml`](coverage-floors.toml)。

只有全局下限时，热 crate 可以静默下滑、覆盖率「转移」到别的 crate；逐 crate
下限就是为此存在，零额外编译成本。

## 下限只上不下

新 crate 只经由一次刻意的播种进入强制集：

```bash
python3 scripts/quality/per_crate_coverage_gate.py --lcov target/lcov.info --baseline --write
```

写入值 = 实测值 − 1.0% 容差。播种之后下限不再回落：低于下限必须**补测试**，
不得下调下限换取绿色。未列入下限表的 crate 只被报告，不被强制。

## 已强制下限的 crate

| crate | 下限 | 口径 |
|---|---|---|
| `taskforest-core` | 85.0 | 纯逻辑核心，全宿主可达 |
| `taskmanager-application` | 76.7 | 命令/归约层，全宿主可达 |
| `taskmanager-platform-linux` | 80.3 | Linux 采集层 |
| `taskmanager-afpacket` | 68.9 | AF_PACKET 边界 |
| `taskmanager-fd-bridge` | 96.6 | SCM_RIGHTS 边界（含 fuzz seam） |
| `taskmanager-perf-ioctl` | 68.4 | perf_event_open 边界 |

## 两个 unsafe 信任根的成功路径

宿主特权与真实硬件决定可达上限。两个边界的成功路径各有**诚实口径**：

- `taskmanager-fd-bridge`：fuzz seam（`find_scm_rights_in_control`）在
  `test-support` feature 后，普通 nextest 运行即证明 fuzzer 断言的同一全度
  契约——任意字节与任意上报长度，得到恰好 well-formed `SCM_RIGHTS` 携带的 fd，
  或 `None`；绝不 panic、绝不越界读、绝不伪造 fd。
- `taskmanager-perf-ioctl`：成功路径经 `test-support` seam（软件 PMU 的
  per-thread CPU-clock 计数器）证明，走的是与 GPU PMU 计数器**同一条**受审计的
  `perf_event_open` → `ioctl` → read 链。GPU PMU 自身的成功路径（uncore
  `i915`/`xe` busy 计数器）仍需 `CAP_PERFMON` 与目标机特权回执；seam 从不声称
  该访问。

## 一个必须知道的计量陷阱：陈旧构建被合并

`cargo llvm-cov` 把 `target/llvm-cov-target` 里累积的 profraw 合并成一份报告。
如果同一源文件被**旧源码修订**的构建插桩过（改了源码没清、切换过 feature 集、
上一次测量留下的产物），合并后的报告对同一个函数带着**两套行号**——这正是
`--all-targets` 下正常出现的「两套 crate hash」所没有的、唯一的有害特征。
llvm-cov 会把两套行映射混在一起：文档注释行变成「未覆盖的 DA 行」、已覆盖的代码
可能显示成未覆盖，百分比朝哪个方向错全看运气——**错的不是覆盖率，是报告本身**。

因此逐 crate 门在判分前先跑 `detect_stale_merge`：它**不**把「一个文件出现两个
crate hash」本身当成污染——干净的 `--all-targets` 构建本来就会把同一个文件编两次
（普通 lib + `--test` 单元测试 harness），二者行映射完全相同，是正常的。真正的
污染信号是**同一函数在两套 crate hash 下出现在不同的行号**（源码改过导致行号偏移），
这时才拒绝判分（exit 1，并打印修复方式），而不是拿一份被污染的报告去比对下限。
修复方式是 `cargo llvm-cov clean --workspace`；extended 层的 coverage 阶段已经
内置这一步。

文档注释行**不是**固定的零——干净报告里它们根本不进 DA 表。早先那个「文档行
恒为 0」的印象，正是陈旧构建被合并这一缺陷的表现。

## 缺口怎么记

不可达的行是缺口，不是失败，更不是可以下调下限的理由：

- 宿主特权、设备与真实硬件决定上限时，记为缺口（回执留在私有目录），公开文档
  只记录口径。
- 覆盖率数字本身是**当前状态**，不是承诺；公开仓库不提交覆盖率趋势或主机快照。

## 相关脚本

- `scripts/quality/per_crate_coverage_gate.py` — 逐 crate 下限门（含自测）。
- `docs/quality/coverage-floors.toml` — 下限表（唯一事实源）。
