# 变异测试阶段

`extended` 层的 `mutants` 阶段口径。[QUALITY_GATES.md](../QUALITY_GATES.md) 是
层级编排的 owner，本文只解释「跑什么」与「怎么读结果」。

## 跑什么

`cargo-mutants --in-diff` 只对**本轮差异**做变异，不做全工作区变异：一轮
全工作区变异要跑两千多个测试，属于另一个量级的作业。范围固定为三个
「决策逻辑层」：

| crate | 为什么在范围内 |
|---|---|
| `taskforest-core` | 纯逻辑核心：事实判定的唯一权威 |
| `taskmanager-application` | 命令与归约层：用户动作如何变成事实 |
| `taskmanager-platform-linux` | Linux 采集层的解析器 |

这三层共同点是**静默损坏会毁掉用户可见事实、而测试又未必报错**：一个
改错的阈值会让界面显示一个看起来正常的错数。

## 怎么读命中率

命中率是 `caught / (caught + missed)`。期望按代码形态区分，**不要追求 100%**：

- **决策逻辑**（归约器、状态阶梯、token 映射）：80%+ 是可达的；这里的
  MISSED 是真实的测试缺口，必须补测试。
- **解析器的边界等价变异**：截断的帧在变异前后都返回 `None`，变异前后行为
  不可区分。这类 MISSED 应当留下，不靠罗列测试充数。

`cargo-mutants` 自己会把编译期就不可达的变异归入 **unviable**，它们不参与
命中率。

一个可证明等价的例子：`ProcessIoPriority::packed` 里
`(class << 13) | level` 的 `|` 变异成 `^`——`class << 13` 的低 13 位恒为 0，
而 `level` 只占低 13 位，两个运算在整个可达域上逐位相同。没有任何测试能
区分它。

## 长 `||` 链的测试口径

决策逻辑里大量出现 `a || b || c` 形式的守卫（如 ELF 头部校验、分类器分支、
状态判定）。这类链的变异 `||` → `&&` **只有在每个分支被单独驱动时才可观测**：
如果一个测试只覆盖「所有分支都真」或「所有分支都假」，`||` 与 `&&` 在这两种
情况下结果相同，变异会漏网。

因此补测试时逐分支单独驱动：构造一个**只让其中一个分支为真**的输入，断言
该分支的效应确实发生。这样删掉或合并任何一个分支都会被对应测试捕获。
等价变异（如上文 `|` → `^`）仍保留为 unviable/等价，不靠罗列测试充数。

## 期限

整轮期限由 `TM_MUTANTS_TIMEOUT`（默认 14400 秒）控制，**随工作量伸缩而不是
固定墙钟猜测**：一轮完整差异约有 1000 个 mutant，每个都要一次构建加一次测试。

被期限砍断的运行只报「interrupted」且**不产生任何分数**——那比一次慢而诚实的
运行更糟。阶段自身的外层期限用 `STAGE_TIMEOUT` 调整，两者都要大于内层：

```bash
STAGE_TIMEOUT=18000 TM_MUTANTS_TIMEOUT=16200 \
  scripts/quality/local-gates.sh extended --only mutants --keep-going
```

## 相关脚本

- `scripts/quality/mutants-in-diff.sh` — 差异变异与命中率判定。
- `scripts/quality/local-gates.sh` — 阶段编排与 `STAGE_TIMEOUT`。
