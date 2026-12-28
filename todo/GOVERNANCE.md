# 台账治理入口

本页只记录可执行命令与归档规则；字段定义、SLA 与分叉禁令以
[README.md](README.md) 为唯一归口。

## 每次台账编辑后

```bash
python3 scripts/quality/todo_ledger_guard.py --self-test
python3 scripts/quality/todo_ledger_guard.py --plans
python3 scripts/quality/todo_ledger_guard.py
```

三条命令必须全部 PASS。第一条验证门禁自身能识别缺字段、非法目标端、非法
`external` 与 SLA 越界；第二条验证 `plans/` 根层没有事故快照；
第三条验证全部活跃 task 的字段、ID 唯一性、佛位、版本 SLA，以及
`2026-12-02-product-roadmap-0.7-1.0.md` 与 `future.md` 的版本/ID 对齐。当前公开发布基线
为 `v0.7.2`（`6093bf73`），当前开发窗口是 `0.8.0`；`now.md` 只接受 `0.8.0`，
`future.md` 只接受 `0.9.0` 及以后窗口。ADR-066 后当前产品面只有 NSH/TUI，GPUI 仅为 NSH 宿主。

## 发布窗口

`v0.7.2` 已发布，当前开发窗口是 `0.8.0`（看得懂 · 诊断工作台）。新工作必须：

1. 进入 `now.md` 仅当它属于当前 `0.8.0` 窗口；未完成的旧窗口工作显式改期到
   `future.md` 的 `0.9.0` 或更晚，不能伪造 `DONE`；
2. 需要外部设备、原生回执或人工签字的条目只进 `manual.md`，不阻塞窗口关闭；
3. 台账门禁三条命令 PASS；
4. `git status` 不包含 `.private/` 路径（它必须始终被 ignore）。

0.6.1 窗口已于 2026-12-02 关闭（`v0.6.1`，`e47df0ca`）：`BUG-0601`、`DOC-0601`、
`INFRA-0601`、`DEP-0602` 与 `REL-0614` 已办结并迁入 `archive.md`。

0.8.0 窗口的当前执行计划是
`plans/2026-12-28-release-0.8.0-execution-plan.md`；0.6.0、0.6.2 与 0.7.0 计划均保留为历史，
不得再作为“当前计划”读取。

## 归档规则

- `plans/` 根层只保留被当前台账或公开文档引用的计划；
- 其余逐轮回执、事故快照、草稿移入 `plans/archive/`，并在
  `plans/archive/README.md` 登记；
- `evidence/` 与 `soak/` 按日期保留最近一次发布回执，旧批次移入
  `evidence/archive/<YYYY-MM>/` 与 `soak/archive/<YYYY-MM>/`；
- 删除任何私有文件前先确认没有 TODO 引用；有引用的先改链接，再移动。

## 人工验证台账

- 需要外部设备、原生实机环境或人工签字的条目只住 `manual.md`；`future.md` 不再承载
  `version: external` 条目（门禁机械拒绝）。
- `manual.md` 条目状态一律 `BLOCKED`：它们在等待外部条件，不是在排期。
- **不阻塞窗口关闭**：任何版本窗口的退出条件不得以 `manual.md` 条目为前置。缺设备的
  实机回执与待签字的目检不阻塞主线推进；恢复条件具备时整条迁入对应版本窗口或直接销账
  进 `archive.md`，不复制正文。
