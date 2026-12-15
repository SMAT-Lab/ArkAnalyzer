# `arkanalyzer-tests`

路径：`rust/crates/arkanalyzer-tests/`。

### 1. 特性

跨 crate 的集成与黄金测试，`publish = false`。依赖门面，也直接依赖 core，用来固定对外行为和内部不变量。它不是分析库，没有给用户调用的类型。

覆盖 Scene 查询、配置开关、CFG / IR、调用图、RTA、ViewTree、到达定义、try/finally，以及与 TS 文本 IR 基线的对比。ViewTree 尚未对齐的条目记在 `tests/view_tree_golden_gaps.md`。

### 2. 架构

```text
arkanalyzer-tests/tests/
  *.rs                 集成测试
  fixtures/            本 crate 的小工程
  baselines/**/*.ir    文本 IR 黄金
  cfg_expect/          CFG 块期望
arkanalyzer-core/tests/fixtures/   另一部分夹具
```

与 TS `tests/resources` 的对照约定见 [test-fixtures.md](../test-fixtures.md) 与 [test-parity.md](../test-parity.md)。对拍命令在 [xtask](xtask.md) 的 `parity`。

### 3. 关键接口

没有公开 API。入口是 `cargo test -p arkanalyzer-tests`。测试直接调用门面的 `Scene`、`dump_file`、调用图和 core 的 CFG / PTA，断言与基线文件一致。
