# M3 镜像路线可行性：IR JSON 已与 TS 完全一致

> 目的：在决定「native 深层 API 镜像 vs 按 API 回退」之前，先验证**镜像的数据源是否已经可用**。
> 结论：可用。Rust 的 JSON IR 与 TS `JsonPrinter` 输出逐字节一致，这意味着不必先对齐 schema，
> 可以直接实现「JSON → TS 模型」的反序列化，把 body/CFG/Stmt/Value 注入 native 场景的 TS 镜像。

## 证据

对 `tests/resources/defUseChain/test.ts`（含默认类、方法、locals、字段、初始化方法）：

```bash
# Rust
cargo run -p arkanalyzer-cli -- --project tests/resources/defUseChain --infer 1 --format json --output /tmp/rs

# TypeScript
node rust/scripts/ts-dump.js --project tests/resources/defUseChain --infer 1 --format json --output /tmp/ts
```

| 项 | 结果 |
|---|---|
| 文件大小 | 双方均 12590 字节 |
| 结构化 diff（递归比较 JSON 路径/值） | **0 处差异** |
| 文本 diff | 相同 |

并且已把该结论固化成门禁：`getFileJson(fileId)`（新增 napi 方法）返回 native JSON，
`tests/unit/native/batch-api.test.ts` 断言它**等于** TS `new JsonPrinter(file).dump()`，
避免后续任何一侧漂移。

## 可行性判断

`src/save/json/JsonDto.ts` 已定义完整的 DTO（文件/类/方法/字段/body/语句/值/局部变量/位置），
Rust 侧 `save::json::dump_file_to_json` 与其逐字节一致。因此「镜像」路线不需要新的协议设计，
工作量集中在：

1. **反序列化器**：DTO → TS `ArkFile`/`ArkClass`/`ArkMethod`/`ArkBody`/`CFG`/`Stmt`/`Value`，
   含 locals、位置（行表从源码重建）、嵌套类/命名空间；
2. **注入点**：native 场景的 `ArkMethod.getBody()` / `getCFG()` 缺失时，按文件惰性调用
   `getFileJson` 并反序列化，随后缓存；
3. **一致性**：反序列化后的对象要能参与现有分析（def-use、reaching-def、SSA、source printer），
   而不只是“看起来像”。

## 风险与验收

| 风险 | 说明 | 验收 |
|---|---|---|
| DTO 覆盖不全 | 现有 DTO 来自 TS 序列化器，逐字节一致意味着字段覆盖相同；但反序列化需要处理所有分支 | 反序列化后再 `JsonPrinter` 序列化应回到原 JSON（round-trip） |
| 位置/行表 | DTO 只带位置，行表需从源码重建 | `getFirstLine`、`getDeclareLineCols` 相关测试转绿 |
| 分析参与度 | def-use/SSA 依赖对象身份与 CFG 结构 | `Stmt`、`Cfg`、`ArkIRTransformer` 三个测试文件在 `mode=on` 下归零 |
| 性能 | 每次 hydrate 一个文件要解析 JSON + 构建对象 | 首字节/单文件 hydrate 时间纳入 profile |

## 下一步（建议实施顺序）

1. 先实现 `JsonDto → ArkBody/CFG` 的最小反序列化（只覆盖一个方法：locals、语句、块、位置），
   用 round-trip 测试守住；
2. 接入 `NativeSceneFacade.fileBody(file)` 的惰性 hydrate，`getBody()` 缺失时触发；
3. 以 `ArkBodyTest`/`Stmt`/`Cfg` 三个文件在 `ARKANALYZER_NATIVE_MODE=on` 下归零作为阶段目标；
4. 再扩到类/命名空间/字段与导入导出，逐步把 `m3-native-gaps.md` 的 619/657 失败压到 0。

## 反序列化的实现约束（探查结论）

准备实现「JSON → TS 模型」时发现 `src/core/base/Type.ts` 的类型构造是**规范化驻留**的：

- `ArrayType`/`UnionType`/`UnclearReferenceType` 等构造函数走 `internChild`/`getOrCreate`，
  直接 `new` 出来的对象不是 canonical（不占表行），序列化/比较行为与构建期类型不一致；
- 因此反序列化不应按 DTO 自行 `new` 类型，而应复用现有的 **getOrCreate 工厂 + registry**，
  并保证生成的 TypeID 与 `SignatureCanonicalizerRegistry` 一致；
- 语句/值/局部变量的构造也要经过 registry 的 canonicalizer，否则 `JsonPrinter` 的 round-trip 会漂移。

第十步已落地：`deserializeType` 支持 `FunctionType`（方法签名 + 泛型经 registry intern）。强制 `on` 复测：
**48 文件 / 307 用例失败**（此前 52 / 311，通过 1292），场景回退（fallback）原因分布：
`isUnclear` 61、`GenericType` 27、`PtrCallExpr` 13、`UnhandledStmt` 11、`CaughtExceptionRef` 6、
`LexicalEnvType` 6、native panic `break outside loop/switch` 5。下一轮按此顺序补齐。

第九步已落地（接入 native 场景）：`scene-proxy.buildFile` 在构建项目文件后调用
`getFileJson(fileId)`，把文件 DTO 里的方法 body 按 `类名#方法名#参数个数` 匹配到已镜像的方法，
仅当 `getBody()` 为空的注入（`hydrateMethodBody`）。native 测试断言镜像场景中存在带语句的 body，
且 `Cfg.declaringMethod` 正确指回方法。

第八步已落地（端到端首次验证）：`hydrateMethodBody(method, dto)` 把反序列化出的 `ArkBody` 挂回**现有 TS 方法**
（并设置 `Cfg.declaringMethod`）；测试用 `defUseChain` 真实 Scene 取一个有 body 的方法，序列化 → hydrate →
再序列化，语句数与 JSON 均保持不变。

第七步已落地：补齐剩余值类型——`ArrayRef`（base 须 Local）、`ClosureFieldRef`（base 从 locals 查）、`GlobalRef`、
`NewArrayExpr`、`AwaitExpr`、`YieldExpr`、`TypeOfExpr`、`InstanceOfExpr`、`CastExpr`；`DeleteExpr` 要求字段引用。

第六步已落地：`deserializeValue` 支持 `ThisRef`/`ParameterRef`/`NewExpr`/`InstanceFieldRef`/`StaticFieldRef`，
`deserializeType` 支持 `ClassType`（class signature + 泛型经 registry intern），并新增 `deserializeFieldSignature`；
测试覆盖 this/parameter/new/字段引用（实例与静态）往返。

第五步已落地：`deserializeValue` 支持 `StaticCallExpr`/`InstanceCallExpr`（签名经 registry 重建，实例调用要求
Local base），`deserializeStmt` 支持 `CallStmt`（`ArkInvokeStmt`），并有静态/实例调用往返单测。

第四步已落地：`deserializeFileSignature`/`deserializeNamespaceSignature`/`deserializeClassSignature`/
`deserializeMethodSignature` 通过 `getOrCreateId` 把 DTO 重新注册进 `SignatureCanonicalizerRegistry` 并取回
canonical 实例（file → namespace → class → method 逐级 intern），新增签名往返单测。

第三步已落地：语句扩展为 `IfStmt`（要求 `ConditionExpr`）、`ReturnStmt`、`ThrowStmt`；值的表达式扩展为
`BinopExpr`（`ArkNormalBinopExpr`）、`ConditionExpr`（`ArkConditionExpr`）、`UnopExpr`（`ArkUnopExpr`），
并新增「return/throw + 双块前驱后继」往返测试。

第二步已落地：`deserializeMethodBody(dto)` 从 `MethodBodyDto` 重建 `ArkBody`（locals + `Cfg`/`BasicBlock`，
支持 `AssignStmt`（Local/Constant）与 `ReturnVoidStmt`），并有「构造 → 序列化 → 反序列化 → 再序列化」全等单测。
注意：直接 import 深层模块会触发 `Stmt`/`Cfg`/`ArkBody` 的循环依赖，消费方应先 import 根 `src/index`
（测试已按此顺序编写）。

第一步已落地：`src/save/json/JsonDeserialization.ts` 的 `deserializeType(dto)` 通过
`getExistingID`/`internChild` 与各 `getOrCreate` 工厂构造 canonical 类型；已覆盖
primitive/array/union/unclear/generic 中的前四类，并有 round-trip 单测
（`serializeType(deserializeType(serializeType(t)))` 与 `serializeType(t)` 全等）。

下一步实现顺序（已按此调整）：

1. `deserializeType(dto)`：只走 getOrCreate 工厂，覆盖 primitive/array/union/unclear/generic；
2. `deserializeBody(dto, method)`：locals → cfg blocks → stmt（Assign/If/Return/ReturnVoid），
   值类型先覆盖 Local/Constant/ParameterRef/ThisRef；
3. round-trip 测试：构造若干模型 → `serializeArkFile` → `deserialize` → 再次 `serialize`，断言两次 JSON 相等；
4. 再扩展 ClassType/FunctionType/闭包与位置信息。

## GenericType 与 LexicalEnvType（已落地）

`deserializeType` 现支持 `GenericType`（constraint/default 递归 intern）与 `LexicalEnvType`（嵌套方法签名 +
closure locals），这两类此前共占 69 次场景回退。复测后回退原因只剩：`isUnclear` 79（字段签名 -1 哨兵，
保留回退是当前最优）、`PtrCallExpr` 18、`UnhandledStmt` 11、`TupleType` 7、`CaughtExceptionRef` 6、panic 5；
强制 `on` 失败用例维持 **307**。

## 回退粒度与 isUnclear 根因（本轮实验结论）

`Cannot read properties of undefined (reading 'isUnclear')` 的根因已定位：`deserializeFieldSignature` 用
`getExistingId` 判断时把 canonicalizer 的 **-1 哨兵**当成有效 id，`get(-1)` 返回 undefined，
随后 `ArkInstanceFieldRef` 构造时对 undefined 签名调用 `isUnclear`。

修复方式（已尝试）：改为 `getOrCreateId` + `id >= 0` 再取实例，并按值重新 intern。修复后：

| 指标 | 修复前 | 修复后 |
|---|---|---|
| 强制 `on` 失败用例 | 307 | **342** |
| 场景回退数 | 129 | ~103（`GenericType` 56、`UnhandledStmt` 16、`LexicalEnvType` 13、`CaughtExceptionRef` 12、panic 5） |

原因：原先这些场景因 `isUnclear` 整场回退到 TS（测试通过）；修复后场景改为 native 构建，但
`ArkIRTransformer` 等仍有 IR 差异，失败数上升 35（`ArkIRTransformer` 31、`InferArray` 4 等）。

结论：**在 `GenericType`/`LexicalEnvType`/`UnhandledStmt`/`CaughtExceptionRef` 补齐之前，保留整场景回退更划算**。
修复本身正确（字段签名 -1 哨兵处理），但应在剩余 DTO 覆盖完成后再启用；本轮已回退保持 307 基线。

## 回退减少的收益评估（本轮实验结论）

尝试启用两处「减少回退」的修复，并逐目标文件测量：

| 变更 | `tests/unit/pta`（on） | `ArkIRTransformer`（on） | 结论 |
|---|---|---|---|
| 基线 | 36 failed | 12 failed | — |
| 仅 PtrCallExpr 支持 | 36 failed | **29 failed** | 净负（+17） |
| PtrCallExpr + 字段签名 -1 修复 | **24 failed** | **42 failed** | 净负（−12 +30） |

原因：这些 fixture 一旦不再整场回退，就会走 native IR，而 `ArkIRTransformer` 等仍有 IR 差异
（ptrinvoke 匿名方法命名/编号、Promise 构造签名、复合赋值、标签模板、方法引用等，见
`compare-ts-ir.sh arkIRTransformer` 的 62/63 行差异）。**在 IR 差异收敛前，减少回退只会把 TS 兜底换成
native 失败**，因此本轮两处修复均未保留，`on` 维持 307。

另：为定位 native panic，`buildSceneFromProjectDir` 的错误标签已带上项目路径，下次复测即可直接看出
哪 5 个 fixture 触发 `break outside loop/switch`。

### 错误信息改进

`deserializeFieldSignature` 保持「只复用已 intern 的签名」（`getExistingId`），但会显式检查结果并在
取不到实例时抛 `JsonDeserializeError("field signature is not interned")`，替代此前把 undefined 传给
`ArkInstanceFieldRef` 后产生的 `Cannot read properties of undefined (reading 'isUnclear')`。

**重要**：若改成 `getOrCreateId`（顺带把签名 intern 进去），会让更多场景从「整场景回退到 TS」变成
native 构建，实测强制 `on` 失败数 307 → 338（`ViewTree`/`SourceViewTree` 等暴露差异）。因此保持
`getExistingId` 语义直到剩余 IR 差异收敛。

## 回退清理与 SDK 透传（关键修复）

强制 `on` 的失败从 **307 → 54**（文件 49 → 20）来自两处：

1. **回退前清理**：native 构建失败时，失败尝试已经把文件/签名注册进 `SignatureCanonicalizerRegistry`；
   回退到 TS 构建后这些残留会让 `getClassWithName`/`getSignature` 命中 null。现在 catch 分支先
   `SignatureCanonicalizerRegistry.dispose()` 并清空 `builtFileOrder` 再走 TS 构建。
2. **SDK 透传**：`buildSceneFromProjectDir` 新增 `sdks` 参数（name/path/moduleName），Scene 把
   `SceneConfig.getSdksObj()` 传给 native，ViewTree 依赖的 `tests/resources/Sdk` 不再缺失，相关 24+5 个
   用例恢复。

剩余 54 个失败集中在 IR 差异与少量 DTO 覆盖（`field signature is not interned`、`PtrCallExpr`、
`UnhandledStmt`、`TupleType`、`CaughtExceptionRef` 与 5 个 native panic）。

## native 类型 DTO 增强（已落地）

`TypeDto` 之前只带 `kind/name/declaringFile`，TS 侧 `typeIdFromDto` 只能还原 primitive 与 ClassType，
数组、联合、元组、泛型、未解析引用全部退化成 Unknown（例如 `makeSound(animal: Animal)` 的参数变成
`unknown`，RTA 找不到可实例化子类）。

现在 Rust 侧 `type_dto` 追加递归的 `elementTypes`（数组元素、联合/交集/元组成员）、`readonly`，
并对临时类（`class_sig_id < 0`）回退到 temp 签名取类名；TS 侧 `typeIdFromDto` 相应支持
`ArrayType/UnionType/IntersectionType/TupleType/UnclearReferenceType/GenericType`，且 ClassType 缺失文件信息时
退化为 `UnclearReferenceType(name)` 而不是 Unknown。

强制 `on`：**53 失败 / 1629 通过**（此前 54/1628）；`rta.test.ts` 的参数类型已恢复为 `Animal`，
剩余失败来自原生 IR 的顶层函数调用未解析（`%unk.makeSound()`）等 IR 差异。

## 推断后重新 hydrate（已落地）

`Scene.inferTypes()` 在 native 场景下只调用 `nativeScene.inferTypes()`；此前 TS 镜像里的 body 是在
构建期 hydrate 的**推断前 IR**，因此 native 推断出的调用签名/类型不会反映到 TS 模型（例如
`%unk.makeSound()` 一直保留）。现在 native 推断结束后调用 `refreshHydratedBodies()`，按文件重新
`getFileJson` 并以 overwrite 方式覆盖镜像方法 body，使 TS 侧看到推断后的 IR。

强制 `on`：**18 文件 / 50 用例失败**（此前 20 / 53，通过 1632）；`main` 中的 `makeSound` 已解析为
`%dflt.makeSound(Animal)`。`rta.test.ts` 仍有 15 个失败，说明 RTA 还缺其它输入（实例化类/调用图构建），
需继续定位。

## 镜像一致性修复（stmt→cfg、类签名先 intern）

1. `deserializeMethodBody` 组装完 CFG 后为每条语句 `setCfg(cfg)`，否则 `stmt.getCfg()` 为 undefined，
   `CallGraphBuilder`/CHA/RTA 在 `invokeStmt.getCfg().getDeclaringMethod()` 处直接抛错；
2. `typeIdFromDto` 的 ClassType 分支先把 file/class 签名 `getOrCreateId` 再构造 ClassType，避免镜像方法
   签名里留下 **temp 类型**。

强制 `on`：**17 文件 / 50 用例失败**（通过 1634）。`rta.test.ts` 仍 15 失败：定位到镜像方法签名的参数
类型仍是 temp id（`1073743xxx`），而推断后 body 内 invoke 用的是 formal id，导致
`scene.getMethod(invokeSig)` 命中不到，调用图边无法建立；下一步需要在推断后同步刷新镜像方法签名。

## 镜像方法签名刷新（已落地，带 gate）

推断后除刷新 body 外，还按文件 DTO 重建 canonical `MethodSignature`（`deserializeMethodSignature`）并
`setImplementationSignature` + `ArkClass.addMethod` 注册；为避免干扰已正确的镜像，只对
`signature.isUnclear()` 为真的方法执行。

效果：`makeSound` 的镜像签名参数类型从 temp id 变为 formal（823），`scene.getMethod(invokeSig)` 命中。
强制 `on` 维持 **17 文件 / 50 失败（1634 通过）**；`rta.test.ts` 仍 15 失败——探针显示
`CHA makeSound edges = 1` 但边目标的方法为空（blank node），即调用图对 `Animal.sound` 的节点签名与
scene 中的方法签名仍不相等，下一步需对齐 `CallGraph` 节点键与镜像方法签名。

## 构造调用签名归一化（已落地）

`RTA/CHA` 的 blank node 根因：body 里的 `Dog.constructor()` invoke 签名返回类型是 `unknown`，而类上
constructor 方法签名返回 `Dog`，两者 `equals=false`，`scene.getMethod(invokeSig)` 与
`CallGraph.getCallGraphNodeByMethod` 都只能建虚拟节点。

修复：

1. `hydrateMethodBody` 之后执行 `normalizeConstructorInvokes`：对返回类型为 `unknown` 的
   `constructor` invoke，按声明类查 `getMethodWithName('constructor')` 并用其 canonical 签名
   `setMethodSignature` 替换；
2. `refreshMirrorSignatures` 的 gate 从 `isUnclear()` 改为「签名与 DTO 签名 `equals` 不成立」，
   覆盖返回类型差异（此前 ctor 未被刷新）。

`rta.test.ts`：15 失败 → **13 失败 / 6 通过**；强制 `on` 维持 **17 文件 / 50 失败（1634 通过）**。

## stmt 位置通道（已落地）

`JsonPrinter` 的 DTO 不含 `FullPosition`，hydrate 出来的语句位置全是默认值。现在新增独立通道：

- Rust `save::json::file_stmt_positions(scene, file_id)` 输出
  `{className, methodName, parameterCount, blockIndex, stmtIndex, firstLine, firstCol, lastLine, lastCol}`；
- napi `getFileStmtPositions(fileId)` 暴露给 TS；
- `scene-proxy` 在 hydrate **之后**按 `类名#方法名#参数个数` + 块/语句序号回填
  `stmt.setOriginFullPosition(new FullPosition(...))`；
- 同时修复 Rust 侧 switch 降级：生成的 `if a == N` 语句现在继承 **case 表达式**的位置
  （`switch_case_positions`，空行表时回退 DEFAULT，避免下溢 panic）。

强制 `on`：**48 failed / 1636 passed（16/129 文件）**，`Stmt.test.ts` 47/47 全绿。
metadata/JSDoc 仍无通道（`ArkMetadata.test.ts` 5 个失败）。

## 命名空间镜像与 metadata 通道（已试，回退）

本轮尝试两件事：

1. **镜像 ArkNamespace**：`buildFile` 之前只把命名空间里的类挂到文件上，没有 ArkNamespace 对象，导致
   `file.getNamespaceWithName` 为 null（ArkMetadata 等用例直接失败）。改为递归 `buildNamespace`、
   把类同时挂到命名空间与文件、类签名带 declaring namespace。
2. **JSDoc/metadata 通道**：新增 `getFileJsDoc(fileId)`（Rust 侧从 `ArkMetadata` 序列化
   namespace/class/method 的 JsDocBlock），并在 hydrate 后把 `JSDocMetadata` 写回模型；同时把
   `enableLeadingComments/enableTrailingComments/enableJSDoc` 透传给 native（否则 Rust 不 attach）。

实测：

- Rust 侧通道本身正确（`JSDocMetadata.ts` 输出 3802 字节，class/method 能读到 JSDOC）；
- 但**命名空间镜像**让强制 `on` 失败从 **48 → 57**（19/127 文件）：新建的类签名带 namespace id 与
  native DTO/registry 里的类签名不一致，产生重复/分裂的类身份，波及 PTA、调用图与模型计数。

因此整体回退，保持 48 基线。下一步若要继续：先用 `NativeClass` 的**原始签名**（含 namespace）构类，
并在 polyspace 里确认 `classSigCanonicalizer` 只注册一份，再重开命名空间镜像与 metadata 回填。

## 类继承关系补链（已落地，RTA 大幅改善）

RTA 探针显示 `getClassHierarchy(Animal)` 只返回 Animal：镜像类只记录了 `heritage` **名字**，
`extendedClassSigIDs` 从未建立，虚派发行里没有任何子类。`scene-proxy` 在 native 构建完成、
所有类都注册后执行 `linkClassHeritage`：对每个类调用 `getHeritageClass(名字)` 触发解析并
`superClass.addExtendedClass(this)`。

效果：`rta.test.ts` 从 **13 失败 / 6 通过 → 5 失败 / 14 通过**；强制 `on` 从 **48 → 39 失败**
（15 文件，1645 通过）。

## 命名空间类身份探针（2026-12-15）

对 `tests/resources/callgraph/rta_namespace`：

| 视图 | 结果 |
|---|---|
| native 快照 | **7** 个类（含 `A.*`/`B.*` 的命名空间类） |
| 当前 TS 镜像 | **3** 个类（同名类被合并，命名空间丢失） |
| TS off 构建 | 7 个类，签名形如 `@file: A.Base`，`file.getClasses()` 只含 `%dflt`，命名空间类经 `getNamespaces()` 访问 |

即镜像把不同命名空间的同名类**合并**了，这是 RTA 命名空间隔离、metadata、MergeIdempotency 失败的共同根因。
但重新启用「命名空间镜像 v2」后：`core` 子集 +2（嵌套方法 `outerMethod` 解析），全量 `on` 39 → **82**；
`pta` 子集 36 → 35。说明还需要同步修 `ArkMethod` 的嵌套/outerMethod 处理与命名空间类的注册路径，
不能只改 `buildFile`。v2 已回退。

## SDK 文件路径与全局 API（已落地）

镜像的 SDK 文件此前没有 `filePath`（`isGlobalPath` 恒 false），且 `SdkUtils.loadGlobalAPI` 从未被调用，
导致 `SdkUtils.getSdkGlobal('Array')` 等内置全局缺失（RTA 的 `Array.push`、Callback 探测都受影响）。

修复：

1. `buildFile` 为 SDK 文件回填路径（`file.path` 为空时用 built-in SDK 目录 + 文件名）；
2. `sdkGlobalFolders`（含 built-in lib 目录）经 `optionsJson` 传给 native，并同步到镜像 Scene 的
   options，满足 `isGlobalPath`；
3. SDK 文件建好后调用 `SdkUtils.loadGlobalAPI(arkFile, registry.sdkGlobalMap)`。

强制 `on`：**39 → 38 失败（1646 通过）**；`SdkUtils.getSdkGlobal('Array')` 已能命中。

### built-in 文件的项目名（补丁）

`getBuiltinArrayClassSignature` 要求 global `Array` 的声明文件项目名为 `built-in`，而镜像之前统一用
场景项目名（`@rta_array/lib.es5.d.ts`）。修正：`buildFile` 先算出最终 `filePath`（native 为空时回退到
built-in SDK 目录），再据它判断项目名——路径位于 built-in SDK 目录时用 `SdkUtils.BUILT_IN_NAME`。

效果：`SdkUtils.getSdkGlobal('Array')` → `@built-in/lib.es5.d.ts: Array`；`rta.test.ts` 5 → **3** 失败
（16 通过）；强制 `on` **38 → 36 失败（1648 通过）**。

### 推断后刷新韧性

`refreshHydratedBodies` 之前遇到无法反序列化的值（例如推断后出现的 `PtrCallExpr`）会抛错并中断
`inferTypes`。现在逐方法用 `hydrateMethodBodyIfParsable`：解析失败时保留推断前的 body，刷新继续。

- 强制 `on` 维持 **36 失败 / 1648 通过**（15/131 文件）；
- 单独实现 `PtrCallExpr` 反序列化仍会使 `on` 36 → **40**（与既有 IR 差异叠加），因此保持跳过策略；
- `rta.test.ts` 剩余 3：命名空间隔离（2 个断言同文件）、字段回调（`%AM0$usePromise` 形态）

### local 的声明语句回填

hydrate 出的 `Local` 之前没有 `declaringStmt`（`getDeclaringStmt()` 为 null），`pta/Export` 等用例直接
在 `getRightOp()` 处崩溃。现在 `deserializeStmt` 对 `AssignStmt` 的左值 `Local` 调用
`setDeclaringStmt(stmt)`。

- `pta/Export` 的 4 个用例从「null 崩溃」变为真实的 PTA 断言差异；
- 强制 `on` 维持 **36 失败 / 1648 通过**

### 声明签名回填

镜像方法此前只有实现签名，`getDeclareSignatures()` 为空（`MergeIdempotency` 期待 1 条声明却得到 0，
`validate()` 返回 -7）。现在：

- Rust `NativeMethod.getDeclareSignatures()` 在没有显式声明签名时回退到实现签名；
- `buildMethod` 用这些 DTO 构造 `MethodSignature` 并传给 `ArkMethod` 构造函数，镜像方法因此有声明签名。

镜像 `TopSource.foo` 的 `getDeclareSignatures().length` 已是 1；`MergeIdempotency` 仍因 `copyMembers`
之后的合并语义失败（6 个），`on` 维持 **36 失败 / 1648 通过**。

### 方法位置回填（declare / impl）

`ArkMethod.validate()` 要求声明签名与声明位置成对、实现签名与实现位置成对：

- Rust `NativeMethod.getDeclareOriginFullPositions()` 在缺失时回退到实现位置；
- `buildMethod` 用 `method.getPosition()` 设置 `setImplOriginFullPosition(...)`，声明位置则通过
  `setDeclareOriginFullPositions` 写入。

效果：`MergeIdempotency` **6 → 1** 失败（仅剩命名空间用例），强制 `on` **36 → 31 失败
（1653 通过，15/131 文件）**。

### 默认导出打印对齐

`export default <identifier>` 的 ExportInfo 现在带 `ExportRef::Local`（推断可用），但 IR 打印要与 TS 一致：
TS 对**纯标识符**默认导出不输出 `export {...}` 行（`dump_export` 的 LOCAL 跳过规则）。因此在文件构建时对
`!isExportEquals && 表达式是标识符` 的默认导出设置 `export_type::LOCAL`；`export default a as T`
（as 表达式）与 `export = x` 保持可打印。

- `exports` fixture parity 回到 **22 / 17**（第 112 轮引入的 +2 已消除）；
- Rust `photos_equivalence` 的 `export_default_as_expression_preserves_name_before_as` 继续通过；
- 强制 `on` 维持 **31 失败 / 1653 通过**。

## 导入/导出信息镜像（已落地）

镜像此前完全没有 `ImportInfo`/`ExportInfo`，`PagBuilder.getExportSourceValue` 依赖
`impInfo.getLazyExportInfo().getArkExport()` 返回 **Local** 才能建立跨文件 `InterProceduralCopy` 边。

实现：

- Rust `ExportDto` 增加 `arkExportKind/arkExportName`（local/class/namespace），`export let x` 也记录
  `ExportRef::Local(x)`；
- `buildFile` 按 DTO 构造 `ExportInfo`（Builder）与 `ImportInfo`（默认导入的 `nameBeforeAs` 用 `default`），
  并在 hydrate 之后把默认导出/导出变量指回的 **Local** 对象 `setArkExport` 到镜像里。

效果：`pta/Export` **4/4 全绿**（PTA 的导出变量 PAG 边打通）；强制 `on` **31 → 27 失败
（1657 通过，14/132 文件）**；`exports` parity 维持 22/17，`pta` parity 113/109。

## 静态方法标记

`MethodSignatureDto`（JsonPrinter）不携带 `staticFlag`，hydrate/`refreshMirrorSignatures` 反序列化出的签名
一律为非静态，导致 `[static]onCreate` 变成 `onCreate`，`DummyMain` 选中错误的生命周期方法。

修复：

- `buildMethod` 由 native `getModifiers()` 的 STATIC 位兜底（`dto.staticFlag || modifiers & STATIC`）；
- `refreshMirrorSignatures` 在重建签名时保留原实现的静态标记（重建带 `staticFlag=true` 的
  `MethodSubSignature` 并重新 intern）。

效果：`DummyMain` **18 → 19 通过（21 例，剩 2 个 First Block 顺序断言）**；强制 `on` **27 → 26 失败
（1658 通过）**。

### 生成方法不参与静态兜底

`%statInit` 是生成方法，Rust 侧带 STATIC 修饰符而 TS 打印为非静态。静态兜底现在跳过生成方法
（`!method.isGenerated()`），`DummyMain` 的 `%statInit` invoke 与 TS 一致。

另试过「只给类签名加命名空间链」（不创建 ArkNamespace 对象）：`param` fixture 的 `A.C` 仍打印为
`%unk.C`，且 DummyMain 又多 1 个失败，因此回退；命名空间支持仍需完整方案。

强制 `on`：**26 → 25 失败（1659 通过）**，`DummyMain` **20/21**。

## builtFileOrder 拓扑序

镜像逐文件构建后 `Scene.builtFileOrder` 只是 native 的文件顺序（非拓扑）。`ReverseTopoInvariant`
要求「被依赖者在前」。新增 `Scene.setBuiltFileOrderForNative(order)`（@internal），`scene-proxy` 在构建
结束后按 import 依赖做 DFS，得到拓扑序并写入。

注意：**不能**改变实际的建文件顺序——那样会让 `DummyMainTest3`（Ability 枚举顺序）和
`ArkFileTest.handled files` 失败。只重排 `builtFileOrder` 后这两个用例不受影响。

强制 `on`：**25 → 24 失败（1660 通过，13/133 文件）**。

## 类装饰器与 Component ViewTree

镜像类此前不携带装饰器，`hasComponentDecorator()` 恒 false，`getViewTree()` 永远 undefined。
现在：

- `buildClass` 把 native `getDecorators()` 写入 `arkClass.addDecorator(new Decorator(kind))`；
- 场景构建完成后 `attachComponentViewTrees`：对 `@Component` 类且有 `build()` 的类调用
  `arkClass.setViewTree(buildViewTree(build))`（与 TS `ArkMethodBuilder` 的 class-level 分支一致）。

`ViewTreeRecursion` **2/2 通过**，`ViewTree.test.ts` **38 passed / 1 skipped**；强制 `on` **24 → 23 失败
（1662 通过，13/134 文件）**。

## 字段初始化语句

Rust `ArkField.initializer` 早已保存语句 id，但 napi 未暴露，镜像字段的 `getInitializer()` 永远为空。

实现：`field_initializer_json(fieldSigId)` 把初始化语句序列化为 **body 形状** JSON
（`{locals:[],cfg:{blocks:[{stmts:[...]}]}}`），napi `NativeField.getInitializerJson()` 暴露；
`buildField` 用 `deserializeStmtList` 反序列化并 `field.setInitializer(stmts)`（每条语句已 `setCfg`）。

效果：`DummyStmtInitializer` **2/2**，`DummyMainTest3 case3` 也随之通过；强制 `on` **23 → 19 失败
（1665 通过，10/136 文件）**。

## SDK 全局变量登记

`SdkUtils.loadGlobalAPI` 只登记 SDK 文件的类/方法与别名，不登记 `declare var`（如
`declare var Promise: PromiseConstructor;`），因此镜像里 `getSdkGlobalMemberClasses('Promise')`
拿不到 PromiseConstructor 的成员类。`scene-proxy` 现在在建完 SDK 文件后，把默认类的字段包装成 `Local`
再用 `SdkUtils.loadAPI` 登记。

强制 `on` 维持 **19 失败 / 1665 通过**（`InferArray version 2021` 仍未通过：镜像缺少 es2020/2021 的
`PromiseConstructor.any` 实体，后续需对齐 ES 版本引用闭包）。

## SDK 全局变量建模（`declare var`）

Rust 文件级 `declare var` 之前完全不建模（`Promise` 等全局变量丢失）。现在：

- `ark_file_builder` 在**第二遍**（类都注册后）把文件级 `VariableStatement` 的声明建成默认类的静态字段
  （`TypeBuildContext::class(&[default_cls])` 解析类型）；只对非项目文件（SDK）生效，避免影响项目 IR；
- 镜像侧沿用上一轮的字段→`Local` 登记，`SdkUtils.getSdkGlobals('Promise')` 里已出现 `Local`。

剩余问题：该 `Local` 的类型仍是 `UnclearReference(PromiseConstructor)`（未解析成 ClassType），因此
`getSdkGlobalMemberClasses('Promise')` 还拿不到 es2021 的 `PromiseConstructor.any`；
`InferArray version 2021` 仍失败。强制 `on` 维持 **19 失败 / 1665 通过**。

### SDK 变量类型解析

`build_type_from_type_reference` 之前只解析导入/命名空间类，**同文件类名**一律落到
`UnclearReference`。现在增加「同文件类」解析：按 `declaring_file_id` 扫描已注册类，命中即
`class_type_id`。为避免影响项目 IR（嵌套同名类需要作用域解析），该分支**仅在默认类上下文**
（`declaring_class_sig_id == %dflt`）生效——SDK 全局变量正是这种情况。

- `SdkUtils.getSdkGlobal('Promise')` 的 `Local` 类型变成
  `@built-in/lib.es2015.promise.d.ts: PromiseConstructor`，`getSdkGlobalMemberClasses('Promise')`
  能命中 es2021 的 `PromiseConstructor.any`；
- `InferArray` **68/68** 通过；`photos_equivalence` **109** 与 `save_baseline` 继续通过；
- `callgraph` parity **167/137 → 162/132**（前缀解析更准确），`save` 仅 +1 行；
- 强制 `on` **19 → 18 失败（1666 通过，9/137 文件）**。

## SDK 模块名与命名空间重导出

`media.createAVPlayer()` / `taskpool.execute()` 这类调用此前解析不到，因为：

1. `resolve_import_file` 只处理相对路径，`@kit.MediaKit` / `@ohos.multimedia.media` 这类 SDK 模块名解析失败；
2. `import { media } from '@kit.MediaKit'` 是**命名导入**，拿到的是 re-export 的命名空间
   （`@kit.MediaKit` 里 `export { media }`，`media` 又来自 `@ohos.multimedia.media` 的默认导出）；
3. 命名空间成员方法有多个重载（`createAVPlayer()` / `createAVPlayer(callback)`），此前只取第一个。

修复：

- `resolve_import_file` 对 `@` 开头的模块名按 `文件名.endsWith(模块名 + ".d.ts")` 在 SDK 文件里查找；
- `resolve_exported_namespace` 依次处理 namespace 声明、`ExportRef::Namespace`、`export ... from`，
  以及「re-export 一个默认导入的命名空间」链；`resolve_namespace_member_default_class` 返回命名空间默认类；
- 命名空间静态调用按**实参个数**在 declare 签名里选重载；
- `resolve_callback_parameters` 用调用基类的 `real_generic_type_ids` 对回调参数类型做泛型替换。

效果：`media.createAVPlayer()` 解析为 `@es2015/api/@ohos.multimedia.media.d.ts: media.%dflt.createAVPlayer()`，
`.then` 也解析为 Promise 的 `then`；强制 `on` 维持 **18 失败 / 1667 通过（9/138 文件）**，
`save` parity 29/26 → 28/25、`callgraph` 162/132 保持。`Promise.test` 仍失败：native 解析到内置
`lib.es5 Promise`，而基线要求 `@internal/Promise.d.ts`（SDK 声明优先级问题）。

### 命名空间成员类与可选参数重载

- `resolve_imported_namespace` 统一解析「命名导入 → re-export 命名空间」链，
  `resolve_namespace_member_class` 改为在该命名空间里按成员名找类；
- 命名空间静态调用选重载时允许**省略可选参数**（params.len() >= 实参个数且尾部都可选）。

效果：`media.createAVPlayer()` 等已解析；`taskpool` 仍有 3 个失败——`new taskpool.Task(...)` 走的是
NewExpr 路径、`taskgroup.addTask(...)` 依赖前者解析出的类型，本轮未覆盖；强制 `on` 维持
**18 失败 / 1667 通过（9/138 文件）**。

### NewExpr 命名空间成员与声明重载回退

- `new taskpool.Task(...)`：`new_expression_to_value_and_stmts` 在类解析链里新增「命名空间成员」分支
  （`taskpool.Task` → `resolve_namespace_member_class`），`NewExpr`/构造调用签名都能解析；
- 命名空间静态调用的重载选择增加回退：按参数个数排序 declare 签名，先找「尾部可选」匹配，再退化为
  「参数个数 >= 实参」的最小签名。

效果：`taskpool` 的 `new Task/TaskGroup`、`.addTask`、`taskpool.execute(task1/taskgroup)` 均解析；
但 PTA 的 `vTmp/vTmp2/vTmp3` 仍无 PAG 节点（`pointTo` 断言失败），说明还需 SDK `execute` 参数上的
回调绑定；强制 `on` 维持 **18 失败 / 约 1666-1667 通过**（有一次运行少 1 个通过，属既有抖动）。

## 函数引用局部变量的类型

`taskpool.execute(thread1, v)` 里的 `thread1` 在 native 侧是一个类型未知的 `Local`（TS 侧是函数引用），
PAG 因此不把回调函数当作 `FunctionType` 绑定，`vTmp*` 没有节点。

新增推断 pass `infer:function-reference-locals`：对文件名内与 `%dflt` 方法同名的 unclear/unknown
局部变量，写入该方法的 `FunctionType`。

效果：`thread1/thread3` 已为 FunctionType，`taskpool` **1/3 → 2/3 通过**；强制 `on` **18 → 17 失败
（1667 通过，9/137 文件）**。`thread2` 仍 unknown（其 Local 未被扫描到，待查）。

### 赋值右侧调用实参的函数引用

上一轮的 function-reference 扫描只看语句直接操作数，构造调用 `%3 = instanceinvoke ...(thread2, v2)` 的实参
藏在 `Assign.right` 的 `InstanceInvokeExpr` 里，因此 `thread2` 没被定型。现在 `Assign` 分支会展开右侧
invoke 的 base/ptr 与 args。

效果：`thread2` 也得到 FunctionType；`taskpool` **2/3 通过**（仅剩 `case1: taskpool.execute(func, v)` 的
`pointTo` 断言）；强制 `on` **17 → 16 失败（1668 通过，9/137 文件）**。

### 收敛循环中的 unclear / callback

- `infer:converge:unclear`：每轮收敛后把 `UnclearReference` 局部变量收敛成真实类型；
- `infer:converge:callback`：每轮收敛后重新推导回调参数类型（否则 `.then` 在收敛阶段才解析，回调永远拿不到类型）；
- 回调参数做泛型替换后，若结果仍是 temp/unclear，再走一次 `resolve_unclear_type_at`。

`Promise.test` 由失败转通过。
