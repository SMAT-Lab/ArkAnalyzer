# 支持范围

> 当前锁定基线：`arkanalyzer-master@a2655196`（2026-12-19 重锁）。
> `cargo xtask parity --fail-on-diff` 在 `--infer 1` 下为 **38/38 目录逐字节一致、+0/−0**。

当前 Rust 路径支持：

- ArkTS（`.ets`）和 TypeScript（`.ts`）项目
- Scene 构建、内置 SDK 声明加载
- Model、IR、CFG
- 类型推导（`inferTypes`，多轮 pass；当前锁定基线的 text IR 已逐字节对齐）
- text / DOT / JSON 输出、源码回写（声明 + if/else/while/for + try/catch/finally + switch + `phi(a, b)`）、ViewTree 输出
- 按签名 / 路径 / 名称查询，源码与行表 getter
- 模块发现、模块依赖图、按模块构建与释放
- callgraph（CHA/RTA）、PTA、VFG/DVFG、dataflow（到达定义）、SSA、statistics
- 稀疏集合工具（`IntMap` / `PackedSparseMap` / `SparseBitVector`）与轻量 `Logger`（facade 可访问）
- Scene IR 访问框架与校验器（`pass::ScenePassMgr`、`pass::validators::SceneValidator`）

当前 Rust 路径不支持或仍不等价：

- C++ frontend / ABC / ArkTS 1.2
- 通用数据流求解器框架（`GenericDataFlow` / `MFPDataFlowSolver`）；Rust 只提供到达定义
- 完整的 `DummyMainCreater`（Rust 的 `CallGraph::add_dummy_main` 只建虚拟根和入口边，不合成方法体/CFG）
- TS 同名的对象层兼容 API；Rust 使用 ID + `Registry` 和函数式入口，详见
  [ts-vs-rust-api.md](ts-vs-rust-api.md)

不支持的能力必须返回明确错误，不能静默降级。
