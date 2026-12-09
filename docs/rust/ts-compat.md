# TS API 兼容

保持不变的公共面：

- `src/index.ts` 的导出列表
- 类名、继承关系、方法签名、重载、getter
- `export { ts }`
- `ArkFile.getAST()`
- 现有 vitest 用例

注意：

- `ts` 和 `getAST()` 依赖 `ohos-typescript`，不能由 Rust AST 直接替代。
- `SignatureCanonicalizerRegistry.getInstance()` 需要单独做单例门面。
- `instanceof` 和 `Map` key 依赖 TS wrapper 缓存。
- 未迁移的 callgraph/VFG/dataflow/SSA/C++ 暂时保留 TS 实现。
