# 能力登记表

`taskmanager-ui-contract` 是组件能力、命令绑定、CORE-04 功能矩阵与平台覆盖账本的
唯一机器检查权威。NSH 桌面与终端两个宿主后端各自声明自己的决定：

- 桌面：`crates/taskmanager-nsh/src/feature_coverage.rs` 与 NSH 根组件树；
- 终端：`crates/taskmanager-nsh-tui/src/functional.rs`、`feature_coverage.rs`。

NSH 的 CORE-04 功能声明随 `NSH-0701` 平权工作落地；在声明存在前，门禁不得伪造一张
全绿表。历史 Iced/Bevy 登记表已随 ADR-066 删除，源码保存在私有
`TaskForest-v0.6.1-archive` 仓库。
