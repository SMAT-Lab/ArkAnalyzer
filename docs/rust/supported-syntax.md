# 支持范围

当前 Rust 路径支持：

- ArkTS（`.ets`）和 TypeScript（`.ts`）项目
- Scene 构建、内置 SDK 声明加载
- Model、IR、CFG
- 类型推导（`inferTypes`，初版 pass，尚未与 TS 逐 IR 对齐）
- text / DOT / JSON 输出、源码回写（声明 + if/else/while/for + try/catch/finally + switch + `phi(a, b)`）、ViewTree 输出
- 按签名 / 路径 / 名称查询，源码与行表 getter
- 模块发现、模块依赖图、按模块构建与释放
- callgraph（CHA/RTA）、PTA（部分）、VFG（首片）、dataflow（到达定义）、SSA、statistics
- 稀疏集合工具（`IntMap` / `PackedSparseMap` / `SparseBitVector`）与轻量 `Logger`（facade 可访问）
- text IR 与 TS 基线：`tests/resources` 44 个目录中 **31 个逐字节一致**（2026-12-16，`cargo xtask parity`）

当前 Rust 路径不支持：

- C++ frontend / ABC / ArkTS 1.2
- 与 TS 逐字节等价的全量 JSON golden

不支持的能力必须返回明确错误，不能静默降级。
