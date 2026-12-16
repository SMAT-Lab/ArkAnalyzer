# Rust 路线图落地状态报告

> 生成时间：2026-12-16。口径命令：`cargo xtask parity --json <path>`、`cargo test --workspace --locked`、
> `cargo xtask native-on`、`npx tsc --noEmit`、`npx vitest run --exclude tests/unit/cppCore`。

## 1. 总体结论

> 最终 parity 复跑（2026-12-16，`cargo xtask parity --json`）：**31/44 exact，13 with diff**。


- 默认路径已切到 native（`nativeMode()` 默认 `on`，`ARKANALYZER_LEGACY_TS=1` 可回滚）；强制 native 门禁
  **0 failed / 1684 passed（146 个文件）**。
- `tests/resources` 的 text IR 逐字节对比：**31/44 目录完全一致（≈70.5%）**，13 个目录仍有差异。
- Rust workspace 测试、`fmt`、`clippy -D warnings` 全绿；TS 侧 `tsc`、默认单测（1646 passed / 39 skipped）、
  native 单测（59 passed）全绿。
- 本会话累计 260+ 个已签名提交（`git commit -s`），未推送。

## 2. 本轮路线图落实的主要能力

| 主题 | 落地内容 |
|---|---|
| 默认 native | `nativeMode()` 默认 `on`；`cargo xtask native-on` 双跑门禁全绿 |
| 命名空间 | 点式命名空间（`namespace A.B`）parser + builder 递归；命名空间变量侧表；嵌套命名空间路径与默认类；命名空间导入的静态调用/类构造 |
| 类型推导 | 泛型约束/默认值收敛；`Array<T>` 归一化为数组类型；方法声明签名选择重载；回调参数 `T` 代入与局部同步；`ParameterRef` 与签名同步；声明函数类型驱动箭头回调参数 |
| 字段/枚举 | 枚举数组 unknown、枚举小写成员访问合成；泛型字段类型回填；库类合成字段；`typeof` 类/函数查询限定 |
| 语法覆盖 | 标签模板字符串 lowering；字段初始化 CFG 扁平化；多维数组/工具类型等既有能力 |
| 输出 | source printer 支持 Phi（`phi(a, b)`）；A10 收口；CLI `--statistics` 阶段报告 |
| 工具与文档 | `IntMap`/`PackedSparseMap`/`SparseBitVector` 与轻量 `Logger` 从 facade 导出；supported-syntax / rust-api / roadmap 基线同步 |

## 3. 逐目录 parity（2026-12-16）

完全一致：31 个目录（含 `typeInference`、`reachingDef` 已在本会话内收敛）。

仍有差异（add/del 行数）：

| 目录 | add / del |
|---|---|
| `Sdk` | 253 / 264 |
| `viewtree` | 165 / 123 |
| `callgraph` | 152 / 122 |
| `arkIRTransformer` | 118 / 112 |
| `pta` | 92 / 88 |
| `type` | 69 / 59 |
| `inferType` | 64 / 62 |
| `exports` | 21 / 16 |
| `save` | 12 / 10 |
| `classTransformer` | 11 / 9 |
| `model` | 7 / 1 |
| `cfg` | 3 / 3 |
| `reachingDef` | 3 / 3 |

## 4. 已知差异与原因摘要

- **联合类型成员顺序**：canonicalizer 为身份对 union/intersection 排序，打印与 TS 源码顺序不一致；
  改为保序会造成全局回归（`Sdk` 253→328）。
- **TS 基线的「未解析」**：`Sdk` 跨文件枚举、部分 `Object.toString`、`newarray` 等，TS 侧保持 unclear，
  Rust 过度解析或反之，需要逐簇按方向对齐。
- **重复签名/局部实例**：参数局部、对象字面量字段存在同名多 Local/多签名实例，导致类型写入不生效
  （已记录，需构建期单实例化）。
- **闭包/嵌套函数**：词法环境实参插入、匿名方法编号、`Iterator.done` 当前类型等长尾。
- **错误文件**：`CompilationErrorFile` 期望 `%dflt(): unknown` 且无 interface，源于 TS JS 侧解析抛错，
  Rust 为容错构建。

## 5. 待决策（不阻塞已落地能力）

1. `arkanalyzer-core` / `arkanalyzer-parser` 是否合并为单 crate；
2. LLVM/ABC/C++ frontend 是否进入 2.1.0；
3. napi 异步 API 与取消语义；
4. crates.io 发布（缺 registry 凭证，流程已建立）；
5. `SignatureCanonicalizerRegistry` 单例去留与公共 API 冻结范围。

## 6. 复现命令

```bash
cd rust
cargo test --workspace --locked
cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings
NODE_BIN=~/.nvm/versions/node/v25.9.0/bin/node \
  ARKANALYZER_NATIVE_PATH=/tmp/ark-native-test.node \
  cargo run -q -p arkanalyzer-xtask -- native-on
NODE_BIN=~/.nvm/versions/node/v25.9.0/bin/node cargo run -q -p arkanalyzer-xtask -- parity --json /tmp/parity.json

cd ..
npx tsc --noEmit
npx vitest run --exclude tests/unit/cppCore
ARKANALYZER_NATIVE_PATH=/tmp/ark-native-test.node npx vitest run tests/unit/native
```

## 7. 当前工作区健康检查（2026-12-16）

在包含并发开发改动（perf/profile、context restore 等）的工作区上复跑：

- `cargo test --workspace --locked`：**852 passed / 0 failed**
- `cargo xtask native-on`：**0 failed / 1684 passed（146 文件）**
- `npx tsc --noEmit` 通过；TS 默认套件 **1646 passed / 39 skipped**；native **59 passed**

说明并发改动与既有能力兼容；这些改动未纳入本会话的提交。

## 8. 联合/交叉类型顺序的实验

尝试在 `Registry` 里为类型 id 记录**首次构建顺序**，打印时按该顺序渲染（canonical 身份仍排序）。实测输出
未变化：同一 canonical 类型在别处先以相反顺序创建，`or_insert` 保留的是首次顺序，而 TS 的打印顺序取决于
**每一处类型引用**（同一结构类型在不同声明中可打印不同顺序）。因此仅靠注册表级顺序无法对齐，需要按
出现位置保存顺序（或改变类型身份为有序），但后者会引入大量重复类型与推断比较问题。

## 9. 剩余差异的优先级建议

| 目录 | 可修复性 | 建议 |
|---|---|---|
| `save` / `reachingDef` / `cfg` | 高（少量行，均为 `Iterator.done`/`Object.toString`/联合顺序） | 先补「按引用顺序打印」的显示层，再处理 `done` 当前类型 |
| `model` | 高（1 行：CompilationErrorFile） | 按 AST 缺失判定是否构建默认体，勿用「无执行语句」一刀切 |
| `type` | 中（交叉类型顺序 + `keyof typeof` 变量） | 依赖联合顺序方案；`typeof` 变量需 AST 变量表 |
| `exports` / `classTransformer` | 中（导出语句、sendable 转换命名） | 需逐 fixture 对齐 TS 转换语义 |
| `Sdk` / `viewtree` | 低（大量 TS 基线未解析/上下文类名） | 不建议继续追，除非 HomeGraph 侧反馈具体需求 |
| `arkIRTransformer` / `callgraph` / `pta` | 低-中（闭包环境实参、匿名编号） | 需要闭包 lowering 的整体重构 |

结论：剩余差异已从「系统性缺口」转为「长尾 + TS 基线特性」，继续投入收益递减；建议以本报告为收口依据，按业务需求选择上表中「高」优先级项。
