# M3 native 覆盖缺口（强制 on 的实测）

> 目的：回答「默认切 `on` 还差什么」。方法是把整个 TS 单测套件强制跑在 native 路径上，
> 记录失败面，而不是凭印象列缺口。

## 复现

```bash
cd rust && cargo build -p arkanalyzer-napi
cp target/debug/libarkanalyzer_napi.dylib /tmp/ark-native-test.node
cd ..
ARKANALYZER_NATIVE_PATH=/tmp/ark-native-test.node \
ARKANALYZER_NATIVE_MODE=on \
npx vitest run --exclude tests/unit/cppCore
```

## 结果（2026-12-14）

| 口径 | 基线（默认 `auto`，无 addon） | 强制 `on` |
|---|---|---|
| 测试文件 | 139 passed / 3 skipped | **64 failed / 79 passed** |
| 用例 | 1636 passed | **619 failed / 987 passed** |

> 2026-12-15 复查（递归扫描赋值右侧 invoke 实参之后）：**9 文件 / 16 用例失败**（通过 1668）。

> 更早复查（函数引用局部变量类型之后）：9 文件 / 17 用例失败（通过 1667）。

> 更早复查（SDK 模块名/命名空间重导出之后）：9 文件 / 18 用例失败（通过 1667）。

> 更早复查（同文件类类型解析之后）：9 文件 / 18 用例失败（通过 1666）。

> 更早复查（字段初始化语句之后）：10 文件 / 19 用例失败（通过 1665）。

> 更早复查（类装饰器与 ViewTree 之后）：13 文件 / 23 用例失败（通过 1662）。

> 更早复查（builtFileOrder 拓扑序之后）：13 文件 / 24 用例失败（通过 1660）。

> 更早复查（生成方法静态兜底之后）：14 文件 / 25 用例失败（通过 1659）。

> 更早复查（静态方法标记之后）：14 文件 / 26 用例失败（通过 1658）。

> 更早复查（导入/导出镜像之后）：14 文件 / 27 用例失败（通过 1657）。

> 更早复查（方法位置回填之后）：15 文件 / 31 用例失败（通过 1653）。

> 更早复查（built-in 项目名修正之后）：15 文件 / 36 用例失败（通过 1648）。

> 更早复查（SDK 路径/全局 API 之后）：15 文件 / 38 用例失败（通过 1646）。

> 更早复查（类继承补链之后）：15 文件 / 39 用例失败（通过 1645）。

> 更早复查（stmt 位置通道之后）：16 文件 / 48 用例失败（通过 1636）。

> 更早复查（stmt→cfg 与类签名 intern 之后）：17 文件 / 50 用例失败（通过 1634）。

> 更早复查（推断后重新 hydrate 之后）：18 文件 / 50 用例失败（通过 1632）。

> 更早复查（native 类型 DTO 增强之后）：20 文件 / 53 用例失败（通过 1629）。

> 更早复查（回退清理 + SDK 透传之后）：20 文件 / 54 用例失败（通过 1628）。
> 根因：native 构建失败后回退 TS 时，registry 里残留了失败尝试注册的 signature/model，导致回退后的
> TS 场景查询到 null 类；现在回退前 `SignatureCanonicalizerRegistry.dispose()` 并清空 `builtFileOrder`，
> 同时把 `SceneConfig.sdks_obj` 透传给 native（ViewTree 等依赖自定义 etsSdk 的用例不再缺失类）。

> 更早复查（支持 FunctionType 之后）：48 文件 / 307 用例失败（此前 52 文件 / 311）。
> GenericType/LexicalEnvType 已支持；回退集中在 `isUnclear`（字段签名 -1 哨兵，保留回退为当前最优）、
> `PtrCallExpr`、`UnhandledStmt`、`TupleType`、`CaughtExceptionRef` 与 5 次 native panic。
> `isUnclear` 回退根因已定位（字段签名 -1 哨兵），但修复会让 native 场景提前启用并暴露 IR 差异
> （失败 307→342），因此在剩余 DTO 覆盖完成前保留整场景回退。
> 场景回退原因已分类记录（见 m3-ir-json-feasibility），按 `isUnclear`/`GenericType`/`PtrCallExpr` 顺序补齐。

> 更早复查（body hydrate 落地后）：52 文件 / 311 用例失败（此前 63 文件 / 657）。
> `getBody()` 不再为空：scene-proxy 通过 `getFileJson` + `hydrateMethodBody` 把 native JSON 注入镜像方法，
> 与 IR JSON 一致性、DTO 反序列化共同生效。

> 更早复查（镜像文件默认类之后）：63 文件 / **657** 用例失败。
> 变化原因：`file.getDefaultClass()` 不再返回 undefined，约 10 个用例得以走到断言（其中若干转为通过），
> 但同时暴露了更深的 body/IR 缺失，净失败数上升。该记录说明「浅层镜像」会移动失败面而非消除它，
> 真正的收敛点是 body/CFG/IR 的镜像或按 API 回退。

失败最集中的文件（按文件统计）：

| 文件 | 失败数 |
|---|---|
| `tests/unit/Type.test.ts` | 102 |
| `tests/unit/InferArray.test.ts` | 58 |
| `tests/unit/ArkIRTransformer.test.ts` | 56 |
| `tests/unit/core/model/ArkMethod.test.ts` | 41 |
| `tests/unit/core/model/ArkClass.test.ts` | 37 |
| `tests/unit/ViewTree.test.ts` | 37 |
| `tests/unit/ExportInfo.test.ts` | 33 |
| `tests/unit/core/model/ArkBodyTest.test.ts` | 27 |
| `tests/unit/cg/rta.test.ts` | 19 |
| `tests/unit/core/base/Stmt.test.ts` | 16 |

按目录：`core/model` 158、`core/base` 16、`core/graph` 14、`cg` 19、`pta` 25+、`save` 20+。

典型错误签名：

| 错误 | 次数 | 含义 |
|---|---|---|
| `expected undefined to not equal undefined` | 195 | 取不到 body / local / AST 等对象 |
| `Cannot read properties of undefined (reading 'getMethods')` | 48 | 文件/类的 native 镜像没有方法表 |
| `Cannot read properties of undefined (reading 'getMethodWithName')` | 47 | 类镜像缺少按名查询 |
| `Cannot read properties of undefined (reading 'getTraps')` | 28 | body 未镜像 |
| `Cannot read properties of undefined (reading 'getFirstLine')` | 25 | 源码/行表未镜像 |
| `Cannot read properties of undefined (reading 'getDefaultArkMethod')` | 11 | 默认类/方法未镜像 |

## 结论

1. **当前 native 路径只镜像“模型骨架”**（文件/类/方法签名/字段名），不提供 body、CFG、IR、
   AST、行表、类型推导结果等 TS 公共 API 的深层对象；因此绝大多数单测在 `on` 下拿不到对象而失败。
2. 双跑门禁（场景/单文件快照、text IR、CHA、PTA）证明**已镜像部分**与 TS 一致，但不能代表
   全量 API 覆盖。
3. `auto` 默认是当前唯一安全选择；`on` 需要先补齐模型深层镜像，或在 `Scene` 层做**按 API 回退**
   （native 拿不到的对象回落到 TS 构建），否则 619 个用例无法收敛。

## 关键进展：IR JSON 已与 TS 一致（2026-12-14）

`save::json::dump_file_to_json` 与 TS `JsonPrinter` 在 `defUseChain` 上**逐字节一致**
（12590 字节、0 处结构化差异），并已通过新增的 `getFileJson` + native 测试固化为门禁。
因此「镜像」路线不需要协议/序列化改造，可直接进入「JSON → TS 模型」反序列化；
详见 [m3-ir-json-feasibility.md](m3-ir-json-feasibility.md)。

## 达到 `on` 的前置清单

| 优先级 | 缺口 | 验收 |
|---|---|---|
| P0 | body/locals/CFG/IR 的 native 镜像（含 `getTraps`、`getFirstLine`） | `ArkBodyTest`、`Stmt`、`Cfg`、`ArkIRTransformer` 归零 |
| P0 | 类/文件按名查询与默认类/方法镜像 | `ArkClass`、`ArkMethod`、`ArkNamespace`、`Import/Export` 归零 |
| P1 | 类型系统镜像（Type/TypeInference/InferArray） | `Type.test`、`TypeInference`、`InferArray` 归零 |
| P1 | ViewTree/源码回写/打印器的 native 路径 | `ViewTree`、`save/*` 归零 |
| P2 | cg/pta 的 native 入口与 TS 对齐 | `cg`、`pta` 相关用例归零 |

退出标准：在 `ARKANALYZER_NATIVE_MODE=on` 下全量套件 0 失败，且四条双跑门禁保持通过。

## 可复跑的 native-on 门禁（2026-12-14）

`cargo xtask native-on --json <path>` 会以 `ARKANALYZER_NATIVE_MODE=on` 跑 TS 全量并解析 vitest 摘要，
`--baseline <json>` 在失败数增加时退出非 0；当前基线 **50 failed / 1634 passed（17/129 文件）**。

## 剩余 50 个失败的结构性分类（2026-12-14）

| 文件 | 失败数 | 性质 |
|---|---|---|
| `cg/rta.test.ts` | 5 | 继承补链后子类虚派发已通；剩余为 `instancedClasses` 时序/回调绑定等细节 |
| `core/model/MergeIdempotency.test.ts` | 6 | 合并/规范化幂等语义 |
| `core/model/ArkMetadata.test.ts` | 5 | **JSON IR 不携带 metadata/JSDoc**（`JsonPrinter` 本身不序列化），hydrate 后 `getMetadata` 为空/null |
| `pta/Export.test.ts` 等 | 4+3+3 | PTA/任务池/闭包相关 |
| `core/base/Stmt.test.ts` | 0 | 已由 `getFileStmtPositions` 通道修复（switch if 语句继承 case 位置） |
| 命名空间镜像实验 | （回退） | 镜像 ArkNamespace 后 `on` 48 → 57，类签名身份分裂；需先用原生类签名再重开 |
| 其它 | 14 | `DummyStmtInitializer`、`ReachingDefinition`、`InferArray`、`Cfg`、`Promise` 等 IR 差异 |

因此「JSON hydrate」路线存在两个**结构性上限**：位置（`FullPosition`）与元数据（comments/JSDoc）不在
`JsonPrinter` 的 DTO 里，靠同一份 JSON 无法恢复。后续要么为 M3 增加独立的 position/metadata 传输通道
（会打破当前“与 TS JsonPrinter 逐字节一致”的门禁），要么把这些用例列入 `on` 的已知豁免并保留 TS 回退。

## 剩余失败根因（2026-12-15 第二轮探针）

| 用例 | 证据 | 根因 |
|---|---|---|
| `pta/Export`（4） | `test1` 的 native IR 为 `instanceinvoke lo.<@%unk/%unk: %unk.foo()>`，TS 为 `@ExportNew/exp.ts: ExpTest.foo()` | 默认导入的**实例**导出（`export default p`，`p = new ExpTest()`）未被解析成类类型 |
| `taskpool`（3） | `pointTo.count()` 断言失败 | 同一类跨文件/`.d.ts` 导入类型未解析导致的 PTA 目标缺失 |
| `DummyMain`（3） | 生命周期 invoke 顺序/内容不一致 | 静态生命周期方法的类/方法可见性来自同一解析链 |
| `Cfg` case2 / `ReachingDefinition` case1 | `stmt.getOperandOriginalPosition(0)` 为 undefined | `JsonPrinter` 不携带 **operand 级位置**，Rust 模型也没有该字段（`operand_original_positions`），JSON 通道无法恢复 |
| `ArkFileTest` unhandled | native 容错解析成功，`unhandled_file_paths` 为空 | Rust 解析器接受该语法错误文件，与 TS 行为不同 |

下一步优先「默认导入实例类型」：在 Rust 侧为 `import et from './exp'` 解析目标文件的 `ExportRef::Local`，
再取其 `new X()` 的类类型，写入导入 local 的类型；这应同时改善 pta/Export、taskpool、DummyMain。

## 默认导入实例类型（已落地一部分）

Rust 侧补了两处模型能力：

1. `export default <identifier>` 现在会记录 `ExportRef::Local(name)` 的默认导出（此前被
   `namespace_name_exists` 过滤掉，`exp.ts` 只有 Du/ExpTest 两个导出，默认导出缺失）；
2. 新增 `infer:import-instances` 推断：默认导入的 local 会解析目标文件的默认导出，若导出指向某个
   local 实例（`export default p`，`p = new ExpTest()`），就把该实例的类类型写入导入 local，并传播到
   `let lo = et`，使 `lo.foo()` 能解析为 `ExpTest.foo`。

效果：`imp.ts` 的 IR 从 `instanceinvoke lo.<@%unk/%unk: %unk.foo()>` 变为
`@ExportNew/exp.ts: ExpTest.foo()`（`lo2` 同样解析）。强制 `on` 仍为 **31 失败 / 1653 通过**：
`pta/Export` 的 4 个断言、`taskpool`、`DummyMain` 还依赖 PTA/PAG 层面的导出边，不是单纯的签名解析。
`exports` fixture 的 parity 多出 2 行（默认导出的别名打印：`MU` vs `MathUtils`），记录待修。

## taskpool 根因（2026-12-15 第三轮探针）

`tests/resources/concurrent/pta/taskpool/index.ets` 用 `import { taskpool } from '@kit.ArkTS'`，而
`@kit.ArkTS` 再 `export { taskpool } from '@ohos.taskpool'`（**命名导入拿到的是 re-export 的命名空间**）。

native IR：`instanceinvoke taskpool.<@%unk/%unk: %unk.execute()>`、`new @%unk/%unk: taskpool.Task`；
TS IR：`staticinvoke <@etsSdk/api/@ohos.taskpool.d.ts: taskpool.%dflt.execute(...)>`。PAG 因此没有
`vTmp/vTmp2/vTmp3` 节点（`vTmp=none`），3 个 point-to 断言失败。

本轮试过并回退：
1. 默认导入回退到目标文件 `%dflt` 类；
2. `resolve_named namespace import`（`@kit.ArkTS` → `@ohos.taskpool` 的 ExportRef::Namespace 链）；
3. 仅给项目文件类签名加命名空间链（`A.C` 可正确打印，DummyMain 21/21，但 aggregate 25 → 39，回退）。

结论：需要把「命名导入 + re-export 命名空间 + 命名空间类注册」作为整体能力实现，并同时处理
`CanonicalizerValidator` 对未注册命名空间 id 的校验；分片改动都会引入回归。

## taskpool case1 与 Promise 的 SDK 优先级（2026-12-15 探针）

**taskpool case1**（`taskpool.execute(func, v)`）：

- `thread1/2/3` 现在都是 `FunctionType`，`taskpool` 已 **2/3** 通过；
- `vTmp` 仍无 PAG 节点（`COUNTS vTmp=none,vTmp2=1,vTmp3=1`）。`PagBuilder.addStaticPagCallEdge`
  在 `calleeNode.isSdkMethod()` 处直接返回，函数实参不会入 worklist；尝试在该分支里对 FunctionType 实参
  `buildFuncPagAndAddToWorklist` + `addCallParamPagEdge` **没有效果**（SDK 调用点在更早的 plugin 路径被
  处理），已回退。

**Promise**：native 把 `Promise<AVPlayer>` 解析到内置 `lib.es5.d.ts: Promise`，基线要求
`@es2015/api/@internal/Promise.d.ts: Promise`（media.d.ts 没有 import Promise，依赖 SDK 里的全局声明）。
需要在 SDK 全局查询里让 **@es2015 SDK 声明优先于 built-in lib**，属于全局解析优先级问题。

## SDK 声明优先级（实验性落地）

`sdk_global_map` 已按 `lib.esN` 排名把 `@es2015/api/@internal/Promise.d.ts` 排在 `lib.es5` 之前，但
方法/类型解析仍可能从类名索引拿到 built-in 版本。本轮加了两个查询顺序修正：

- `find_method_across_named_classes` 先查 `sdk_global_map`（排名序）再扫类名索引；
- `resolve_class` 的 unclear 分支先用 `get_sdk_global(name)`，再退回 `find_class_by_name`。

强制 `on` 维持 **16 失败 / 1668 通过**；`Promise.test` 仍失败（`Promise<AVPlayer>` 仍是 unclear 引用，
推断阶段没有把 `%0` 的类型收敛成 `@internal Promise`，需要进一步查 unclear 收敛路径）。

## unclear 引用收敛（部分）

新增推断 pass `infer:unclear-locals`：把 `UnclearReference` 类型的局部变量经 `resolve_unclear_type_at`
收敛为真实类/数组类型；`find_method_signature_by_class_and_name` 也优先使用排名后的 SDK 全局类。

强制 `on` 维持 **16 失败 / 1668 通过**；`Promise` 仍未解决：镜像里 `%0` 仍是 `UnclearReferenceType`
（native `TypeDto` 可能缺少 class 声明文件信息，镜像 `typeIdFromDto` 回退成 unclear），需要先让
ClassType DTO 带上完整文件/项目信息再谈 `then` 的 SDK 排名。

## unclear 收敛进入收敛循环 → Promise 通过（2026-12-15）

上一轮的 `infer:unclear-locals` 只在推断前段跑一次；实际 `%0` 的 `UnclearReference(Promise)` 是在
`resolve_instance_invokes` 之后才出现的。把该 pass 放进收敛循环（`infer:converge:unclear`），并在
`infer:converge:callback` 中重新做回调参数推断；同时回调参数泛型替换后对结果再做一次 unclear 收敛。

效果：`Promise` 的 `.then/.catch` 解析到 `@es2015/api/@internal/Promise.d.ts: Promise`，闭包参数
`%AM1$test2` 类型变为 `media.AVPlayer`，`Promise.test` **通过**；强制 `on` **16 → 15 失败
（1669 通过，8/138 文件）**。

## 内建全局类名解析与 taskpool 进一步定位（2026-12-15）

`Function`/`Object` 这类全局类名在 SDK 类型引用里此前落到 `UnclearReference`（`%unk/%unk: Object[]`）。
现在 `build_type_from_type_reference` 依次尝试：`BUILTIN_OBJECT` → `sdk_global` 排名类 → 同文件默认类，
`Object[]`/`Function` 均解析到 `@built-in/lib.es5.d.ts`。

效果：`pta` parity **113/109 → 111/107**，`save` 29/26；强制 `on` 维持 **15 失败**。

`taskpool case1` 的根因也进一步收窄：`execute` 的签名现在完整
（`Function, @built-in/lib.es5.d.ts: Object[]`），但 `CallGraph.getArkMethodByFuncID(10)` 仍拿不到方法
（`scene.getMethod(sig)` 未命中），TaskPoolPlugin 在入口就返回。需要对齐「调用点签名」与「镜像方法模型」
的签名身份（declare/实现槽位、静态标记、返回类型）。

## taskpool 全绿 + SDK 命名空间镜像（2026-12-15）

三处修复叠加后 taskpool **3/3 通过**：

1. **文件项目名用 native 签名**：SDK 文件镜像此前用场景项目名（`taskpool/...`），native 签名是
   `etsSdk/...`；napi 新增 `NativeFile.getProjectName()`，镜像 FileSignature 以 native 为准；
2. **SDK 文件命名空间镜像**：只对非项目文件创建 `ArkNamespace` 对象与命名空间限定的类签名
   （`taskpool.%dflt`、`taskpool.Task`），项目文件保持扁平以避开此前的验证器回归；
3. **TypeDto 带命名空间与泛型参数**：`declaringNamespace` + `typeParameters`，镜像
   `typeIdFromDto` 据此构造命名空间限定的 ClassType 与 `Promise<Object>` 这类泛型实参，
   `scene.getMethod(executeSig/constructorSig)` 终于命中。

`taskpool` **3/3**；强制 `on` **15 → 14 失败（1670 通过，7/139 文件）**；`pta` parity 保持 111/107。

## SDK 方法按名兜底解析（2026-12-15）

RTA 的 `Promise.then`/`PromiseConstructor.resolve` 在 IR 里已解析，但调用图查不到方法模型（镜像 Function
类型缺少方法签名细节，方法签名身份不一致），导致 SDK 派发门禁用例没有边。`Scene.getMethod` 增加兜底：
**仅当声明类是 SDK 文件** 且精确签名未命中时，按「方法名 + 参数个数」在类内匹配。

效果：`rta.test.ts` **3 → 2 失败**（SDK 派发门禁通过）；强制 `on` **14 → 13 失败（1671 通过，7/139 文件）**。

尝试过的项目命名空间镜像（把 SDK 命名空间方案推广到项目文件）会触发 `CanonicalizerValidator` 7 项、
`rta` 3 项、`MergeIdempotency` 1 项回归，已回退。

## Function 类型携带方法签名（2026-12-15）

napi `TypeDto` 之前对 `Function` 只给名字，镜像只能退化成 Unknown，导致函数类型字段/参数身份不一致。
现在 TypeDto 增加 `functionSignature`（JsonPrinter 的 MethodSignatureDto JSON），镜像用
`deserializeMethodSignature` 构造真实 `FunctionType`。

- `rta` SDK 派发门禁保持通过（Scene 的 SDK 按名兜底仍生效）；
- `rta` 字段回调仍失败：镜像字段 `Holder.cb` 的类型是声明式的匿名函数类型 `Holder.%AM0()`，而初始化
  语句里的 `onReady` 只有推断后才成为 `%dflt.onReady()`；尝试在推断后替换字段签名不生效
  （FieldSignature 的规范化/注册未刷新），已回退，留待后续；
- 强制 `on` 维持 **13 失败 / 1671 通过（7/139 文件）**。

## rta 字段回调的字段类型（2026-12-15 探针）

- 镜像字段 `Holder.cb` 的类型是声明式的匿名函数类型 `Holder.%AM0()`，而初始化语句的 `onReady`
  在推断后才是 `%dflt.onReady()`；
- 在 TS 侧推断后替换字段签名（`removeField` + `setSignature` + `addField` + `registerClass`）**不生效**：
  `field.getType()` 仍返回旧类型（FieldSignature 规范化/类索引未刷新）；
- 在 Rust 侧新增 `resolve_field_function_types`（把匿名 Function 字段的类型换成初始化函数引用对应的
  `FunctionType`）可以编译运行，但 `rta` 字段回调仍失败——IR 里仍是 `instanceinvoke this.<%unk.cb()>`，
  RTA 需要的是 TS 的 `ptrinvoke this.cb<...onReady()>` 形态；
- 期间遇到一次 addon 构建 OOM（node 被 SIGKILL），定位为并行任务的内存压力而非代码问题，重试即恢复。

强制 `on` 维持 **13 失败 / 1671 通过**。

## 函数型字段调用的 ptrinvoke 形态（2026-12-15）

`this.cb()` 在 TS 里生成 `ptrinvoke this.cb<...onReady()>`（字段作为函数指针）；Rust 之前一律生成
`instanceinvoke this.<%unk.cb()>`，RTA 的字段回调逻辑因此拿不到目标。

现在 `property_access_callee_to_invoke` 在调用前先查基类上同名字段：若字段类型是 `Function`，就用字段引用
作为 `PtrInvokeExpr.ptr`、字段函数类型的方法签名作为调用签名。

效果：`rta` 字段回调用例通过，`rta.test.ts` **2 → 1 失败**（只剩项目命名空间隔离）；强制 `on`
**13 → 12 失败（1672 通过，7/139 文件）**；parity 保持（arkIRTransformer 40/41、save 29/26、pta 111/107、
callgraph 162/132）。

## 项目命名空间镜像（2026-12-15 实验）

在「类只挂到命名空间、不进文件顶层」+「ArkClass 记录 declaringNamespaceSigID」+「heredity 优先在同命名空间
解析」的组合下：

- `CanonicalizerValidatorSmoke` **全绿**（此前 7 项回归消失）；
- `rta` **19/19 全绿**（命名空间隔离通过）；
- 但强制 `on` 从 **12 → 39 失败**：新增回归集中在 `pta/FunctionBuiltin`、`pta/closure`、
  `ModelRelationshipID`/`OriginNameRemoval`（嵌套方法 outerMethod）等——说明把类从文件顶层移走影响了
  函数内建/嵌套方法等路径（含 SDK 全局注册与 file.getClasses() 调用方）。

已整体回退，保持 12 失败基线。下一步需要把「类只挂命名空间」与这些调用方一起改：`SdkUtils.loadGlobalAPI`
要遍历命名空间内的类、嵌套方法查找要按命名空间作用域解析，再重新打开。

## 项目命名空间镜像落地（2026-12-15）

上一轮「类只挂命名空间」造成 pta/嵌套方法回归；改为**双挂**（既加入命名空间、也保留在文件顶层）后：

- `ArkClass` 记录 `declaringNamespaceSigID`（仅项目类），`getDeclaringArkNamespace()` 可用；
- `linkClassHeritage` 优先在**同名命名空间**内解析父类/接口再回退，修复 `B.Impl extends B.Base` 被错连到 `A.Base`；
- 命名空间对象、命名空间限定的类签名均已建立。

效果：`rta` **19/19 全绿**（命名空间隔离通过）、`CanonicalizerValidatorSmoke` 全绿、pta/嵌套方法无回归；
强制 `on` **12 → 11 失败（1673 通过，6/140 文件）**。

## 命名空间树按签名路径构建（2026-12-15）

native `file.getNamespaces()` 会把嵌套命名空间也平铺返回，之前递归时按「顶层」重复创建，导致
`MergeNs.NestedNs` 不在 `MergeNs` 下、且出现重复项。现在先用 `NativeNamespace.getSignatureText()`
解析路径（`@file: MergeNs.NestedNs`），按深度排序逐层建 `ArkNamespace` 并挂到正确的父命名空间。

效果：`MergeIdempotency` **7/7 通过**；`rta`/Validator/pta 无回归；`callgraph` parity
**162/132 → 158/128**；强制 `on` **11 → 10 失败（1674 通过，5/141 文件）**。

## JSDoc 与语句注释通道落地（2026-12-15）

- Rust 新增 `file_jsdoc_json(file)`：按命名空间/类/方法导出 JsDocBlock（描述、params、tags、returns、throws）；
- napi `NativeFile.getFileJsDoc()` 暴露该 JSON；`buildSceneFromProjectDir` 的 optionsJson 现在接收
  `enableJSDoc/enableLeadingComments/enableTrailingComments`，并在 flags 之后应用（此前被 flags 覆写）；
- 注释选项开启时强制保留源码文本；镜像用 `IRUtils.setComments` + 原生 stmt 位置（以「上一行行尾」为
  前导 trivia 起点、按分号位置计算 trailing）补齐语句注释。

效果：`ArkMetadata` **5/5 通过**；强制 `on` **10 → 5 失败（1679 通过，4/142 文件）**。

## 语句位置与 CFG 块顺序通道（2026-12-15）

- `SceneOptions.emit_block_order` + `Registry.emit_block_order`：native 的 file JSON 仍按 block id 排序
  （与 JsonPrinter 一致），额外输出 `blockOrder`（CFG 创建序）；
- 镜像按 `blockOrder` 注册 BasicBlock，从而 `cfg.getStmts()` 的顺序与 TS 创建序一致
  （数据流/SSA 的节点编号因此对齐）；
- 原生位置映射改为按 **block id** 查找（不再依赖下标），并在源码可用时为赋值语句推导左操作数位置；
- napi 构建默认保留源码文本，供位置/注释推导使用。

效果：
- `Cfg`、`ReachingDefinition`、`SSA`、`Stmt` 全部通过；
- 强制 `on` **5 → 1 失败（1683 通过，145 文件）**，只剩 `ArkFileTest > unhandled file`；
- `batch-api` 的 IR JSON 对比保持通过（排序后的 blocks 与 JsonPrinter 相同）。
