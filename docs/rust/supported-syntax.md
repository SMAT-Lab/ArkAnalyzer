# 支持范围

当前 Rust 路径支持：

- ArkTS（`.ets`）和 TypeScript（`.ts`）项目
- Scene 构建、内置 SDK 声明加载
- Model、IR、CFG
- text IR dump

当前 Rust 路径不支持：

- 类型推导（`inferTypes`）
- source 输出（text/DOT/JSON 已支持，JSON 待 golden 对齐）
- C++ frontend
- callgraph、pointer analysis、VFG、dataflow、SSA、statistics

不支持的能力必须返回明确错误，不能静默降级。
