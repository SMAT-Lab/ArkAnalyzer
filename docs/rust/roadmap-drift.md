# 主干漂移与 IR 差异报告

> 生成方式：`cargo xtask parity --json /tmp/parity.json`（2026-12-16 第 4 轮复跑），TS 侧为 `build-oracle.sh` 从
> pinned 主干提交构建的 oracle，Rust 侧为 `rust-poc` 工作树（HEAD `0db05944` + 未提交改动）。
> 本文件由 [roadmap.md](roadmap.md) §3.4 的同步流程产出，取代手工维护的对拍数字；
> 每次 oracle commit 变化后重跑并整表替换。

## 1. 口径

| 项 | 值 |
|---|---|
| oracle commit | `cedbda49ab838ad189d9e396b99fa65988961e8c`（`arkanalyzer-master`，`2.0.0-beta.3`） |
| oracle 产物 | 474 个文件，`treeSha256 = 9b101bce66a6eb19c1c27c8808f2e89aae1cf254461673c02784bff43ea9e5fa` |
| oracle tsc | `4.9.5`（`node_modules/.bin/tsc`，即 `ohos-typescript`） |
| 语料 | 主干 `tests/resources` 的 **38 个目录**（`build-oracle.sh --print-resources`） |
| 对比方式 | 每目录 `--infer 1` text IR 逐字节 |

## 2. 汇总（2026-12-16 第 4 轮）

| 指标 | 第 3 轮 | 本轮 |
|---|---|---|
| 语料目录 | 38 | 38 |
| 逐字节一致 | 25 | **26**（`cfg` 已收口） |
| 有差异 | 13 | **12** |
| 差异行 | +982 / −879 | **+972 / −869** |

| 目录 | 增 | 删 |
|---|---|---|
| `Sdk` | 253 | 264 |
| `viewtree` | 167 | 123 |
| `callgraph` | 152 | 122 |
| `arkIRTransformer` | 118 | 112 |
| `pta` | 92 | 88 |
| `type` | 69 | 59 |
| `inferType` | 64 | 62 |
| `exports` | 21 | 16 |
| `save` | 12 | 10 |
| `classTransformer` | 11 | 9 |
| `model` | 7 | 1 |
| `reachingDef` | 3 | 3 |

本轮关闭与推进：

| 项 | 根因 | 改动 |
|---|---|---|
| `cfg` 收口（3→0） | TS 的 `elementAccessCalleeToInvoke` 在 Array/String 分支会物化下标实参（消耗一个 temp id）然后 `stmts.pop()` 丢弃该赋值；Rust 没有这一步，导致该方法后续 temp 编号整体差 1 | `value_transformer.rs::element_access_callee_to_invoke` 补同样的「物化 + 丢弃」，只推进计数器 |
| `save` / `pta` / `viewtree` 改善（−6 / −4 / −1） | 赋值语句里 TS 的语句顺序是「左侧物化 → 右侧物化 → assign」，Rust 之前是「右侧 → 左侧 → assign」 | `assignment_to_value_and_stmts` 非解构分支改为 left-stmts 在前 |

分支比主干多出的 6 个语料（`condExprTempBranch`、`emptyForLoop`、`genericTypeLiteral`、`moduleMainEntry`、
`nsAnonNumbering`、`nsAnonObject`）不在 pinned 语料内，`parity` 跳过并打印提示；它们目前没有任何测试引用，
判定「上游进主干」还是「删除」待决（roadmap D9）。

## 3. 差异分类

六类，前四类归并到 roadmap §4 建议的「内建签名 / 打印顺序 / 归属顺序 / 默认体」，后两类单列。

### A. 内建与未知类型解析方向不一致

同一处调用，两边判定不同，且方向不统一（既有 Rust 过度解析，也有 Rust 欠解析）：

| 位置 | TS oracle | Rust |
|---|---|---|
| `callgraph/benchMarks/example/log.ts` | `console.<@%unk/%unk: %unk.log()>` | `console.<@callgraph/calltest/callTest1.ts: %dflt.log()>` |
| `inferType/ArktsExtend.ets` | `%4.<@inferType/ArktsExtend.ets: GlobalFancy.fancy()>` | `%4.<@%unk/%unk: %unk.fancy()>` |
| `arkIRTransformer/expression/MethodReference.ts` | `ptrinvoke a<@arkIRTransformer/...: %dflt.foo()>()` | `ptrinvoke a<@%unk/%unk: %unk.a()>()` |

判定规则：`MethodSignature` 的声明者要么命中真实类，要么落 `%unk`；Rust 目前按「首个别名/任意同类名」兜底，
TS 按符号解析结果。这一类要按「TS 的未解析位置逐个对齐」，不能一律兜底。

### B. 内建签名本身（返回类型声明者、参数泛型、结果类型）

| 位置 | TS oracle | Rust |
|---|---|---|
| `Sdk/api/@internal/Promise.d.ts` | `then(...): @Sdk/.../Promise.d.ts: Promise<T>` | `then(...): @built-in/lib.es5.d.ts: Promise<T>` |
| `save/enums.ts` | `ObjectConstructor.entries(%AC2\|ArrayLike<T>)` | `ObjectConstructor.entries()` |
| `reachingDef/loop/LoopSample.ts` | `IteratorYieldResult.done` | `IteratorReturnResult.done` |
| `reachingDef/loop/LoopSample.ts` | `key.<@%unk/%unk: Object.toString()>` | `key.<@built-in/lib.es5.d.ts: Object.toString()>` |

- 同名类型 `Promise` 有两个声明者（SDK 与 built-in），Rust 选 built-in，TS 选 SDK：**声明者优先级**问题。
- 内建方法的重载/泛型签名在 Rust 侧被简化成无参签名：**重载解析缺失**。
- `for-of` 的结果类型固定取 `IteratorReturnResult`，TS 按实际产出取 `IteratorYieldResult`：**窄化分支**问题。

### C. 语句与表达式形态

| 位置 | TS oracle | Rust |
|---|---|---|
| `arkIRTransformer/expression/IncrementExpressionTest.ts` | `%7[0] = %7[0] + 5` | `%8 = %7[0]` + `%7[0] = %8 + 5` |
| `viewtree/bindPopup/bindPopupTest.ets` | `if %2 == undefined goto ...` | `if %3 != undefined goto ...` |
| `save/control_flow.ts` | `%22 = lrc[i]` 在 `%23` 之前 | 在 `%23` 之后 |

- 复合赋值的展开粒度不同（TS 保留原地更新，Rust 先拆 temp）：**表达式 lowering 粒度**。
- 条件取反 + temp 编号位移：语义等价，文本不等价；门禁是逐字节，因此仍需对齐。
- 块内语句顺序（`save`、`pta`、`viewtree`）：**插入点选择**问题，与主干 `Stmt.block` 归属链有关。

### D. 类型打印与身份

| 位置 | TS oracle | Rust |
|---|---|---|
| `type/intersectionType.ts` | `IB&IA` | `IA&IB` |
| `type/intersectionType.ts` | `%dflt()#A&%dflt()#B` | `%AC5$%dflt-animal` |
| `exports/Lottie_Report.ets` | `%0.<%AC1$Foo-%instInit.b>` | `@exports/exportSample.ts: %dflt.[static]b` |
| `exports/exportSample.ts` | 字段指向匿名类实例签名 | 指向文件默认导出签名 |

联合/交集成员顺序按「每一处引用」渲染（TS），Rust 按 canonical 身份排序；匿名类实例字段的声明者选取不同。
这是 roadmap §3.10-2 的开放问题，需要「按引用位置存序」的方案。

### E. 导出语句

| 位置 | 差异 |
|---|---|
| `Sdk/api/@internal/component/ets/@ohos.multimedia.image.d.ts` | 缺 `export {image as default};` |
| `exports/class/exportClassInstanceWithNewIndependent.ts` | 多 `export {default};` |

导出别名（`as default`、聚合导出）在 Rust 模型里没有完整保留。

### F. 默认体

| 位置 | TS oracle | Rust |
|---|---|---|
| `model/file/CompilationErrorFile.ts` | `%dflt(): unknown`（无 body） | `%dflt(): void { label0: ... }` |

解析失败文件在 TS 侧不产方法体，Rust 侧补了默认构造体。判定应按「AST 是否缺失」而不是「有无执行语句」。

## 4. 与 oracle 自身漂移的关系

对照 [`roadmap.md`](roadmap.md) §2.5：主干相对 `rust-poc` 分叉点已有 **22/44 目录 / 112 文件 / +999 −998** 的语义漂移，
主要集中在 `@%unk` → `@built-in/...` 的内建解析。本报告的 13 个差异是在**漂移之后**的基线上量的，
因此：

- 旧口径下 `cfg`（93 行）、`save`（124 行）、`pta`（150 行）的大头是「Rust 用新形态、oracle 用旧形态」，已不再计入；
- 现在的 `cfg`（3 行）、`reachingDef`（3 行）只剩 temp 编号与 `Iterator` 结果类型这类真实差异；
- `Sdk`（517 行）仍是最大头，但构成从「内建未解析」变成「声明者选择 + 重载泛型」。

## 4.1 已试过但撤回的改动（避免重复踩）

| 尝试 | 结果 | 原因 |
|---|---|---|
| 语法错误文件只建默认类、不建成员与 body（对齐 `model/CompilationErrorFile`） | `model` 收口，但 `typeInference` 回归（`MyComponent2.ets` 也带诊断） | TS 并不按「有诊断」判断：`CompilationErrorFile.ts` 是解析直接失败，`.ets` 的诊断不阻止建模。要精确对齐需要区分「致命解析失败」，否则会伤到合法 ArkTS |
| 未知接收者 + 方法名命中 `Object` 成员时，改用 `Object` 桩签名（期望对齐 `@%unk/%unk: Object.toString()`） | **零变化**（972/869 不变） | 触发条件在这些用例里不成立：Rust 走到该分支前，接收者已被推断成具体类型或已按 `find_method_by_name` 解析 |
| 把 `--infer 2` 当作「多跑一轮能收敛」 | **零变化**（Rust 两轮输出逐字节相同） | Rust 单轮已到不动点；差距不是轮数，而是 TS 单轮里各推导步骤的**顺序/重试**（例如 `count.toString()` 在 TS 里先拿到 `string` 再解析到 `String.toString()`，Rust 在拿到类型前就解析成 `Object` 桩） |

## 5. R1-b 收口顺序（按修复杠杆排序）

1. **B（内建签名）**：声明者优先级 + 重载/泛型签名 + `for-of` 结果类型。影响 `Sdk`、`save`、`reachingDef`、`type`，一次改动覆盖约 600 行差异。
2. **D（类型身份与打印顺序）**：先定「按引用位置存序」，再改匿名类字段声明者。影响 `type`、`exports`、`inferType`。
3. **C（语句形态与顺序）**：复合赋值 lowering、条件取反归一、块内插入点。影响 `arkIRTransformer`、`save`、`pta`、`viewtree`、`cfg`。
4. **A（解析方向）**：按 TS 的未解析位置逐类对齐，禁止无差别兜底。影响 `callgraph`、`inferType`、`arkIRTransformer`。
5. **E / F（导出与默认体）**：行数小，但语义明确，可并行收尾。

每类收口后重跑 `cargo xtask parity --json`，把本报告 §2 的表整表替换，并在 §3 标注已关闭类别。

## 6. 复现

```bash
cd rust
cargo xtask oracle --check                 # 确认 oracle 与 rust/oracle.lock 一致
cargo xtask parity --json /tmp/parity.json # 38 个语料目录
cargo xtask parity Sdk --json /tmp/sdk.json
```

单目录排查：

```bash
rust/scripts/compare-ts-ir.sh tests/resources/type 1
```
