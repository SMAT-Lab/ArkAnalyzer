# TS API 与 Rust API 差异

> 口径：TS 侧以 `src/index.ts` 的导出为准（npm 包对外的全部符号）；Rust 侧以 `arkanalyzer` 门面 crate（`0.1.0-beta.1`）的导出为准，必要时参考其可达的 `arkanalyzer-core` 公共项。
> 结论基于当前 HEAD 实读源码，不含"计划中"的能力。

图例：✅ 能力等价｜🔁 名称或形态不同但能力等价｜🟡 部分覆盖（字段/ID 能拼出来，但没有对应 API）｜❌ TS 有、Rust 无｜➕ Rust 独有

---

## 1. 一页对照

| 领域 | TS 入口 | Rust 入口 | 状态 |
|---|---|---|---|
| 场景构建 | `Scene.buildSceneFromProjectDir/buildSceneFromFiles/buildScene4HarmonyProject` | `Scene::build_scene_from_project_dir`、`try_build_scene_from_project_dir`、`build_scene_sdk_only` | 🟡 |
| 配置 | `SceneConfig`、`SceneOptions`、`Sdk` | 同名结构体，另有 `build_scene_config_from_project`、`load_scene_config` | ✅ ➕ |
| 模型 | `ArkFile/ArkClass/ArkMethod/ArkField/ArkNamespace/ArkBody` | 同名结构体（ID 化） | 🟡 只读子集 |
| 类型 | `Type` 及 24 个子类 | `TypeData` 枚举（24 变体）+ `type_to_string` | 🟡 |
| 签名 | 6 个 Signature 类 + `ArkSignatureBuilder` | 6 个签名结构体，无 builder | 🟡 |
| IR | `Stmt/Value/Expr/Ref/Local/Constant` 类层次 | `Stmt/StmtKind/ValueData` 枚举 | 🟡 只读子集 |
| CFG | `Cfg`、`BasicBlock` | 同名结构体 | 🟡 |
| 输出 | `Printer`、`PrinterBuilder`、8 种 Printer | `DumpFormat` + `dump_*` 函数 | 🟡 少源码/Graph/ViewTree 打印 |
| 类型推导 | `Scene.inferTypes(times=1)` | `Scene::infer_types(times)` | 🟡 初版 |
| 调用图 / RTA | `CallGraphBuilder`、`ClassHierarchyAnalysis`、`RapidTypeAnalysis`、`CallGraph` | `build_call_graph`（CHA）、`build_rta_call_graph`、`CallGraph` 查询/JSON/DOT，门面 `cha_call_graph`/`rta_call_graph` | 🟡 无 `Scene.makeCallGraph*`、无 PT 统计 |
| 指针分析 | `PointerAnalysis`、`PagBuilder`、`PAG/Pag`、`PtsSet` | `utils::sparse_bit_vector`、`graph::pta`（PtsSet/PtsBv/DiffPtsData/Context/ContextCache/三种 selector/PTAUtils 分类器/PointerAnalysisConfig/PAG 图结构层） | 🟡 数据层与上下文层已移植，Pag/PA 未移植 |
| VFG | `DVFG`、`DVFGBuilder` | 无 | ❌ |
| 数据流框架 | `GenericDataFlow`、`ReachingDefProblem` | 无 | ❌ |
| SSA | `StaticSingleAssignmentFormer` | 无 | ❌ |
| ArkUI ViewTree | `ViewTree`、`ViewTreeNode`、`ViewTreePrinter` | 无 | ❌ |
| 模块加载 | `ModuleBuilder`、`ModuleDepGraph`、`ArkModule`、`analyseByModule` | 无 | ❌ |
| C++ 前端 | `CppFrontend`、`getCxx*Extensions` | 无 | ❌ |
| 统计与内存观测 | `StageStatistics`、`StageStatisticsReporter` | 无 | ❌ |
| 工具 | `IntMap`、`IntWorkList`、`PackedSparseMap`、`Canonicalizer`、`json5parser`、`FileUtils`、`AstTreeUtils`、`Logger` 等 | 内部同名实现，未导出 | ❌ |
| AST 访问 | `ts`（ohos-typescript）、`ArkFile.getAST()` | 无 | ❌ |
| 错误模型 | 抛异常 | `ArkError` + `Result<T>` | 🔁 |

一句话：Rust 现在是 TS 的**模型 / IR / CFG / 类型 / 签名 / 输出的只读子集**；所有"分析类"子系统（调用图、VFG、数据流、SSA、ViewTree、模块化加载、C++、统计）尚未迁移。

---

## 2. 各领域差异

### 2.1 场景构建

| TS | Rust | 说明 |
|---|---|---|
| `buildSceneFromProjectDir(config)` | `build_scene_from_project_dir(&config)` | 都会扫描项目目录；Rust 版本吞掉错误，失败文件被跳过 |
| —（try/catch） | `try_build_scene_from_project_dir(&config) -> Result<()>` ➕ | 严格模式：目录不存在、文件读不到、解析诊断都会返回 `ArkError` |
| `buildSceneFromFiles(config)` | — | Rust 用 `SceneConfig::build_config(..., full_file_path)` 把额外文件追加进扫描结果，语义接近 |
| `buildScene4HarmonyProject()` | `build_scene_sdk_only(&config)` | 都只是"只建 SDK / 元信息"的那一步，不是完整的 Harmony 工程构建 |
| `analyseByModule(cb, config)` | — | Rust 没有按模块分批加载 |
| `setFile(file)`、`addSdkArkFile()`、`hasSdkFile()` | — | Rust 只能在构建阶段生成文件，不能增量塞入 |
| `dispose()` | `clear()` | 不是一回事：TS `dispose` 释放全局单例（`SignatureCanonicalizerRegistry` / `ValueUtil` / `ModelUtils` / `PointerAnalysisConfig`），Rust `clear` 只是把当前 `Scene` 重置为新场景 |

### 2.2 配置

| TS | Rust |
|---|---|
| `SceneConfig.buildConfig(name, dir, sdks, files?)` | `build_config(name, dir, sdks, full_file_path)?` ✅ |
| `buildFromProjectDir(dir, includeDirs = [])` | `build_from_project_dir(dir, include_dirs)` ✅ |
| `buildFromProjectFiles(...)` | ❌ |
| `buildFromJson(path)` | `build_from_json(path)` / `try_build_from_json(path)?` ✅ ➕ |
| `getSdkFilesMap()`、`getEtsSdkPath()` | ❌ |
| `setCcjsonPath()`、`setCppAstPath()`、`getFileLanguages()` | ❌（Rust 无 C++ 路径与多语言标记） |
| `SceneOptions` 13 个字段 | 同名 13 个字段，但只有 5 个真正影响 Rust 构建（见 [api-reference.md](api-reference.md) 5.2） |
| — | `SceneConfig::new(None)` 的默认值 ≠ `SceneOptions::default()` ➕ Rust 明确了这两套默认值 |

### 2.3 模型

| 维度 | TS | Rust |
|---|---|---|
| 引用方式 | 对象图：模型持有上层对象引用（`declaringArkFile`、`declaringArkClass`、`scene`） | 纯 ID：只存 `i32/u32`，靠 `Scene::get_*` 回查 |
| 返回形态 | 直接返回对象引用 | 返回克隆值 |
| 继承 | 所有模型继承 `ArkBaseModel`，共享 modifiers / tags / decorators / metadata 约 25 个方法 | 每个结构体各自重复实现少量 getter，`BaseModel` 类型未重导出 |
| 源码文本 | `getCode()`、`setCode()`、`clearSourceCode()` | 只有字段 `source_code`，没有 getter（且当前构建不填充） |
| 反向查找 | `getDeclaringArkFile()`、`getClassWithName()` 等 | 多数只有 `get_declaring_*_id()`，需要自己用 `Scene` 二次查询 |
| 删除/裁剪 | `removeArkClass/removeArkMethod/removeField`、`compactOccupiedMemory()` | ❌ |
| getter 命名 | `getXxx()` camelCase | `get_xxx()` snake_case，且大量字段直接 `pub` |

**`declaring` 链的具体差异**：TS `ArkMethod.getDeclaringArkFile()` 一行拿到文件；Rust 要两跳：

```rust
let class = scene.get_class(method.get_declaring_class_id());
let file = class.and_then(|c| scene.get_file(c.get_declaring_file_id()));
```

### 2.4 类型

| TS | Rust |
|---|---|
| 抽象类 `Type` + 24 个子类（`AnyType`/`ClassType`/`FunctionType`/`UnionType`/`EnumValueType`…） | 单一枚举 `TypeData` + 24 个变体 |
| `Type.isUnclear()`、`toString()`、`equals()`、`getHashCode()` | `TypeData::is_unclear(&reg)`、`type_to_string(&reg, id)`；去重由 type canonicalizer 完成，没有 equals/hash |
| 模型上的 `getReturnType(): Type`、`getType(): Type` | 只给 type id：`get_return_type_id()`、`get_type_id()` |
| — | 按 id 取类型需要 `scene.registry.type_canonicalizer.get(id) -> Option<TypeData>` ➕/🟡 |

变体粒度也不完全一致：TS 有 `EnumValueType`、`AnnotationNamespaceType`、`AnnotationTypeQueryType`，Rust 用 `Keyof`/`TypeQuery` 等变体表达，二者不能逐一对齐。

### 2.5 签名

| TS | Rust |
|---|---|
| `FileSignature`/`ClassSignature`/`NamespaceSignature`/`MethodSignature`/`MethodSubSignature`/`FieldSignature` | 同名结构体 |
| `ArkSignatureBuilder`（可构造任意签名） | 只有结构体自身的 `new`/`new_class`，其余构造逻辑在 core 内部 |
| `signature.toString()` | `to_string_repr(&reg)`（`MethodSubSignature` 多一个 `ptr_name`） |
| `MethodSignature.getClassName()`、`getDeclaringClassSignature()` 等便捷方法 | `get_class_name()` 仅 `ClassSignature` 有；其余靠 id 回查 |
| `ArkSignature.canonicalize` 单例 | `Registry` 内的 canonicalizer，随 `Scene` 生命周期 |

### 2.6 IR 与 CFG

| 维度 | TS | Rust |
|---|---|---|
| 语句 | `Stmt` 类 + `StmtKind` 枚举，`expr`/`ref` 字段 | `Stmt { common, kind: StmtKind }`，全部用 `u32` id 引用 |
| 值 | `Value` 抽象类 + `Local`/`Constant`/`Expr`/`Ref` 层次 | `ValueData` 枚举（25 变体） |
| 常量 | `Constant` 类（含 `toHashString` 等） | `Constant` 结构体（未从门面重导出） |
| 构造 IR | `IrArena` 无对应；TS 用 `Local`/`Stmt` 对象直接 new | `IrArena::add_value`/`add_stmt` 返回 id |
| def-use | `Cfg.buildDefUseChain()` 主动构建 | `Cfg::def_use_chains` 字段存在，**没有构建器，恒为空** |
| CFG 起始块 | `getStartingBlock()`（`stmtToBlock` 常驻） | `get_starting_block()`，但构建结束时 `stmt_to_block` 被清空 → 返回 `None` |
| CFG 校验 | `validate()`、`toString()` | ❌；文本输出走 `dump_file_to_ir` |
| 基本块 | `getSuccessors()/getPredecessors()` 方法 | 直接读 `successor_blocks`/`predecessor_blocks` 字段 |
| — | — | ➕ `Cfg::prune_basic_block`、`topological_sort_block_order`、`link_*`/`unlink_*` |

### 2.7 输出

| TS | Rust |
|---|---|
| `Printer` 抽象类 + `PrinterBuilder`（`dumpToIR/dumpToDot/dumpToJson/dumpToTs`，写文件） | `DumpFormat` + `dump_file/dump_project`，**只返回字符串** |
| `SourceMethod/SourceClass/SourceNamespace/SourceFilePrinter`（源码还原） | ❌ |
| `GraphPrinter`、`ViewTreePrinter` | ❌ |
| `DotMethodPrinter/DotClassPrinter/DotNamespacePrinter/DotFilePrinter` | `dump_file_to_dot` 一个入口 |
| `JsonPrinter` | `dump_file_to_json`、`dump_scene_to_json`（初版，未与 TS golden 对齐） |

### 2.8 类型推导

| TS | Rust |
|---|---|
| `Scene.inferTypes(times = 1)` 多轮迭代 + `inferTypesOld`/`inferSimpleTypes` 旁路 | `Scene::infer_types(times)` 单一路径，初版 pass |
| 覆盖字段/参数/返回/invoke/callback，含 SDK 方法解析 | 已有局部/字段/参数/invoke/return；SDK 方法、回调参数、类表达式仍是 `%unk`（见 [m1-parity-gaps.md](m1-parity-gaps.md)） |

### 2.9 调用图与指针分析

TS 导出：`CallGraphBuilder`、`AbstractAnalysis`、`ClassHierarchyAnalysis`、`RapidTypeAnalysis`、`PointerAnalysis`、`PagBuilder`、`PAG/Pag`、`PtsSet`、`DiffPTData`、`PointerAnalysisConfig`、`DummyCallCreator`、`CallGraph`、`PTAStat/PAGStat/CGStat`，以及 `Scene.makeCallGraphCHA/RTA`、`hasMainMethod`、`getEntryPoints`。

Rust：`graph::call_graph`（节点/调用点/边类型/查询/JSON/DOT/统计）与 `graph::rta`（worklist RTA、entry/whole-project
两种模式、回调绑定、RTA-only 图）已落地，门面露 `cha_call_graph` / `rta_call_graph` / `rta_call_graph_from_entries` /
`call_graph_json` / `call_graph_dot` / `call_graph_stats`，示例 `examples/build_call_graph.rs`。
差异：没有 `Scene.makeCallGraph*` 便捷方法；`@dummyMain` 只以 `CallGraph::add_dummy_main` 的 virtual 根形式提供
（CLI 默认使用），没有完整的 `DummyMainCreater` 生命周期编织；指针分析仍缺失。

### 2.10 VFG / 数据流 / SSA（Rust 全缺）

TS：`DVFG`、`DVFGBuilder`、`GenericDataFlow`（`FlowGraph`/`TransferFunction`/`DataFlowProblem`/`Solution`/`MFPDataFlowSolver`）、`ReachingDefProblem`、`ReachingDefTransferFunction`、`StaticSingleAssignmentFormer`。
Rust：均无；`Scene::cfgs` 之外没有图算法框架。

### 2.11 ArkUI ViewTree（Rust 全缺）

TS：`ViewTree`、`ViewTreeNode`、`ArkClass.getViewTree()`、`ArkMethod.getViewTree()`、`ViewTreePrinter`。
Rust：模型上没有任何 ViewTree 字段，ArkUI 组件树完全未迁移。

### 2.12 模块加载（Rust 全缺）

TS：`ArkModule`、`ModuleBuilder`、`ModuleDepGraph`、`DependencyType`、`FileDepGraph`、`ModuleAnalysisConfig`、`ModuleDepthLevel{BODIES,SIGNATURES}`、`Scene.analyseByModule`、`getModules/getModuleCache/disposeModule`。

Rust：`Scene` 是单一扁平仓库，只能一次性全量构建；没有"按模块加载 + 依赖只到签名 + 内存驱逐"这条路径。

### 2.13 C++ 前端（Rust 全缺）

TS：`CppFrontend`、`FrontendBuilder`、`ArktsFrontend`、`getCxxSourceFileExtensions` 等辅助函数，以及 `ArkFile.getLanguage() == CXX` 分支。
Rust：只有 ArkTS/TS 子集（`.ets`/`.ts`/`.js`/`.d.ets`/`.d.ts`）。

### 2.14 统计与内存观测（Rust 全缺）

TS：`StageStatistics`、`StageStatisticsData`、`StageStatEntry`、`MemorySnapshot`、`StageStatisticsReporter`、`Scene.getStageStatistics()/printStageStatistics()/exportStageStatisticsReport()`。
Rust：只有 `Scene::build_scene_from_project_dir` 末尾的容器 shrink，没有阶段计时或内存快照。

### 2.15 工具与 AST（Rust 全缺）

TS：`IntMap`、`IntWorkList`、`PackedSparseMap`、`Canonicalizer`、`json5parser`、`FileUtils`、`getAllFiles`、`pathTransfer`、`AstTreeUtils`、`callGraphUtils`、`entryMethodUtils`、`Logger`、`ModelUtils`、`IRUtils`、`ValueUtil`、`TSConst`/`EtsConst`/`Const`，以及 `ts`（ohos-typescript）与 `ArkFile.getAST()/setAST()`。

Rust：json5 解析、文件扫描、canonicalizer 都在 core 内部，未通过门面导出；AST 不可得——这是 `ts-compat.md` 已明确的不可迁移项（依赖 `ohos-typescript` 的节点类型）。

---

## 3. 同名类逐方法对照

> 只列对外有意义的公共方法；TS 的 `ArkBaseModel` 继承方法（`getModifiers`/`isPublic`/`isStatic`/`getDecorators`/`getTags`…）单独在第 3.11 节说明，不在每个类里重复。

### 3.1 Scene

| TS | Rust | 状态 |
|---|---|---|
| `buildSceneFromProjectDir(config)` | `build_scene_from_project_dir(&config)` | ✅ |
| `buildSceneFromFiles(config)` | — | ❌ |
| `buildScene4HarmonyProject()` | `build_scene_sdk_only(&config)` | 🟡 |
| `inferTypes(times = 1)` | `infer_types(times)` | 🟡 无默认值 |
| `inferTypesOld()`、`inferSimpleTypes()` | — | ❌ |
| `getFile(sig \| id)` | `get_file(id)` | 🟡 只接受 id |
| `getFiles()` | `get_files()` | ✅ 都是项目文件 |
| `getSdkArkFiles()` | `get_sdk_files()` | ✅ |
| `getClass(sig \| id)` | `get_class(id)` | 🟡 |
| `getClasses()` | `get_classes()` | ✅ |
| `getNamespace(sig \| id)` | `get_namespace(id)` | 🟡 |
| `getNamespaces()` | `get_namespaces()` | ✅ |
| `getMethod(sig, refresh?)` | `get_method(id)` | 🟡 无 `refresh`（Rust 无缓存失效机制） |
| `getMethods()` | `get_methods()` | ✅ 都含 generated 方法（TS 传 `getMethods(true)`，Rust 同） |
| — | `get_fields()` ➕ | Rust 直接在 Scene 上汇总字段 |
| `getProjectName()` | `scene.project_name` | 🔁 公共字段 |
| `getRealProjectDir()` | `scene.real_project_dir` | 🔁 |
| `getOptions()` | `scene.options` | 🔁 |
| `getIncludeDirs()` | `scene.include_dirs` | 🔁 |
| `getBuiltFileOrder()` | `scene.built_file_order` | 🔁 |
| `getSceneConfig()` | — | ❌ 只有 options 副本 |
| `setFile()`、`addSdkArkFile()`、`hasSdkFile()` | — | ❌ |
| `getCustomComponent()/getCustomComponentMap()` | `registry.custom_component_map` | 🟡 字段可达，类型未导出 |
| `getSdkGlobal()/getSdkGlobalMap()` | `registry.sdk_global_map` | 🟡 |
| `getGlobalVariableMap()`、`getStaticInitMethods()` | — | ❌ |
| `getVisibleValue()` | — | ❌ |
| `getFileLanguages()` | — | ❌ |
| `getUnhandledFilePaths()/getUnhandledSdkFilePaths()` | — | ❌ |
| `getModules()/getModule()/getModuleCache()/disposeModule()` | — | ❌ |
| `hasMainMethod()`、`getEntryPoints()` | — | ❌ |
| `makeCallGraphCHA()/makeCallGraphRTA()` | — | ❌ |
| `getStageStatistics()/printStageStatistics()` | — | ❌ |
| `dispose()` | `clear()` | 🟡 语义不同 |
| `clear()` | `clear()` | ✅ |
| — | `file_count()`、`project_file_names()` ➕ | 聚合辅助函数 |
| — | `try_build_scene_from_project_dir()` ➕ | 失败即返回 |

### 3.2 SceneConfig

| TS | Rust | 状态 |
|---|---|---|
| `buildConfig(name, dir, sdks, fullFilePath?)` | `build_config(...)` | ✅ |
| `buildFromProjectDir(dir, includeDirs = [])` | `build_from_project_dir(dir, include_dirs)` | ✅ |
| `buildFromProjectFiles(...)` | — | ❌ |
| `buildFromJson(path)` | `build_from_json(path)`、`try_build_from_json(path)` | ✅ ➕ |
| `getTargetProjectName()` | `get_target_project_name()` | ✅ |
| `getTargetProjectDirectory()` | `get_target_project_directory()` | ✅ |
| `getProjectFiles()` | `get_project_files()` | ✅ |
| `getIncludeDirs()` | `config.include_dirs` | 🔁 |
| `getOptions()` | `config.options` | 🔁 |
| `getSdksObj()` | `config.sdks_obj` | 🔁 |
| `getSdkFiles()`、`getSdkFilesMap()`、`getEtsSdkPath()` | `sdk_files` 字段（未使用） | 🟡 |
| `getFileLanguages()` | — | ❌ |
| `setCcjsonPath()/getCcjsonPath()`、`setCppAstPath()/getCppAstPath()` | — | ❌ |

### 3.3 ArkFile

| TS | Rust | 状态 |
|---|---|---|
| `getFilePath()` / `setFilePath()` | `get_absolute_file_path()` / `set_file_path()` | 🔁 |
| `getFileSignature()` | `get_file_signature(&reg)` | ✅ |
| `getFileSigID()`、`getId()` | `get_file_sig_id()`、`get_id()` | ✅ |
| `getLanguage()` / `setLanguage()` | 同名 | ✅ |
| `getName()` | `get_name(&reg)` | ✅ |
| `getCode()/setCode()/clearSourceCode()` | `source_code` 字段 | 🟡 |
| `getLineStarts()` | `line_starts` 字段 | 🟡 |
| `getSourceTextByFullPosition()` | — | ❌ |
| `getDefaultClass()/setDefaultClass()/getDefaultClassID()/setDefaultClassID()` | `get_default_class()`、`get_default_class_id()`、`set_default_class_id()` | ✅ |
| `isProjectFile()/setProjectFile()` | `is_project_file()`、`set_project_file()` | ✅ |
| `getClasses()` | `get_classes(&reg)` | ✅ |
| `getClass()/getClassWithName()` | — | ❌ |
| `getNamespaces()` | `get_namespaces(&reg)` | ✅ |
| `getNamespace()/getNamespaceWithName()` | — | ❌ |
| `getTopClassSigIDs()` / `getTopNamespaceSigIDs()` | 同名 | ✅ |
| `getTopClassCount()/hasTopClassWithID()/getTopClassByID()` 及 namespace 版本 | — | ❌ |
| `addArkClass()` / `addNamespace()` | 同名 | ✅ |
| `getImportInfos()/addImportInfo()` | `get_import_infos()`、`add_import_info()` | ✅ |
| `getImportInfoBy()`、`removeImportInfo()` | — | ❌ |
| `getExportInfos()/addExportInfo()` | `get_export_infos()`、`add_export_info()` | ✅ |
| `getExportInfoBy()`、`removeExportInfo()` | — | ❌ |
| `getProjectName()` | `get_project_name(&reg)` | ✅ |
| `getModuleName()` | — | ❌ |
| `setOhPackageJson5Path()/getOhPackageJson5Path()` | `oh_package_json5_path` 字段 | 🟡 |
| `getAST()/setAST()` | — | ❌ |
| `getScene()/getModuleScene()/getArkModule()` | — | ❌（无反向引用） |
| `compactOccupiedMemory()`、`clearAllReferences()` | — | ❌ |

### 3.4 ArkClass

| TS | Rust | 状态 |
|---|---|---|
| `getName()`、`getSignature()/setSignature()` | 同名 | ✅ |
| `getClassSigID()`、`getId()` | 同名 | ✅ |
| `getCategory()/setCategory()` | 同名 | ✅ |
| `getCode()/setCode()` | `source_code` 字段 | 🟡 |
| `getOriginFullPosition()/setOriginFullPosition()` | 同名 | ✅ |
| `getDeclaringArkFile()` | `get_declaring_file_id()` | 🟡 只给 id |
| `getDeclaringArkNamespace()` | `get_declaring_namespace_sig_id()` | 🟡 |
| `isDefaultArkClass()` | `is_default_ark_class(&reg)` | ✅ |
| `isAnonymousClass()`、`isLibraryClass()` | — | ❌ |
| `getSuperClassName()` | 同名 | ✅ |
| `getSuperClass()`、`getHeritageClass()`、`getAllHeritageClasses()` | `heritage_classes` 字段 + `get_extended_class_sig_ids()` | 🟡 拿不到类对象 |
| `getImplementedInterfaceNames()` | 同名 | ✅ |
| `hasImplementedInterface()`、`getImplementedInterface()` | — | ❌ |
| `getFieldWithName()/getStaticFieldWithName()/getFields()/addField()` | 同名 | ✅ |
| `getField()`、`removeField()` | — | ❌ |
| `getMethods()/getMethodWithName()/getStaticMethodWithName()/addMethod()` | 同名（`get_methods(&reg, generated)`） | ✅ |
| `getMethodsWithName()/getStaticMethodsWithName()/getAllMethodsWithName()` | — | ❌ |
| `forEachMethod()`、`forEachNestedMethodOf()` | — | ❌ |
| `getGenericsTypeIDs()/setGenericsTypeIDs()/getRealTypeIDs()/setRealTypeIDs()` | `get_generic_type_ids()`、`get_real_type_ids()` 等 | ✅ |
| `getGenericsTypes()/getRealTypes()` | — | ❌ 只有 id |
| `getGenericTypeIDWithName()`、`forEachHeldTypeID()` | — | ❌ |
| `getAnonymousMethodNumber()` | 同名（`&mut`） | ✅ |
| `getIndexSignatureNumber()` | `index_signature_number` 字段 | 🟡 |
| `getInstanceInitMethod()/getStaticInitMethod()` | `*_sig_id` 字段 | 🟡 |
| `getDefaultArkMethod()/setDefaultArkMethod()` | `default_method_sig_id` 字段 | 🟡 |
| `getViewTree()/hasViewTree()/setViewTree()` | — | ❌ |
| `getExportType()` | — | ❌ |
| `getGlobalVariable()`、`getStaticFields()` | `get_fields()`（静态在前） | 🟡 |
| `validate()` | — | ❌ |
| `removeArkClass()/removeMethod()`、`compactOccupiedMemory()`、`clearAllReferences()` | — | ❌ |
| — | `get_decorators()`、`has_component_decorator()`、`get_modifiers()` ➕ | TS 走 `ArkBaseModel` |

### 3.5 ArkMethod

| TS | Rust | 状态 |
|---|---|---|
| `getName()`、`getSignature()`、`getMethodSigID()`、`getId()` | 同名 | ✅ |
| `getParameters()`、`getReturnTypeID()` | 同名 | ✅ |
| `getReturnType()` | — | ❌ 只有 type id |
| `getDeclaringClassID()` | `get_declaring_class_id()` | ✅ |
| `getDeclaringArkClass()`、`getDeclaringArkFile()` | — | ❌ 需经 `Scene` 二次查询 |
| `getImplementationSignature()`、`getDeclareSignatures()`、`getDeclareSignatureIndex()` | 同名 | ✅ |
| `getSubSignature()` | `MethodSignature::method_sub_signature` 字段 | 🟡 |
| `getBody()/setBody()` | 同名 | ✅ |
| `getCfg()` | — | ❌ 需 `body.get_cfg()` + `scene.cfgs[idx]` |
| `getParameterRefs()`、`getThisInstance()`、`getReturnValues()`、`getReturnStmt()` | — | ❌ |
| `getLocalClassSigID()`、`getOuterMethodSigID()` | `get_outer_method_sig_id()`；无 local class 便捷方法 | 🟡 |
| `getGenericTypeIDs()` | 同名 | ✅ |
| `getGenericsTypes()`、`isGenericsMethod()`、`forEachHeldTypeID()` | — | ❌ |
| `isGenerated()/setIsGeneratedFlag()` | `is_generated()`、`set_generated()` | 🔁 |
| `getAsteriskToken()/setAsteriskToken()`、`getQuestionToken()/setQuestionToken()` | 同名 | ✅ |
| `isPublic()` | — | ❌ |
| `getCode()/setCode()` | `source_code` 字段 | 🟡 |
| `getImplOriginFullPosition()`、`getDeclareOriginFullPositions()` | 同名 | ✅ |
| `isDefaultArkMethod()`、`isAnonymousMethod()` | — | ❌ |
| `buildBody()` | — | ❌ 方法体只能由构建器生成 |
| `validate()` | 同名 | ✅ |
| `matchMethodSignature()` | — | ❌ |
| `getViewTree()/hasViewTree()` | — | ❌ |
| `clearAllReferences()`、`compactOccupiedMemory()` | — | ❌ |
| — | `is_static()`、`get_modifiers()`、`get_decorators()` ➕ | TS 走 `ArkBaseModel` |

### 3.6 ArkField

| TS | Rust | 状态 |
|---|---|---|
| `getName()`、`getSignature()/setSignature()`、`getFieldSigID()/getId()` | 同名 | ✅ |
| `getType()` | — | ❌ 只有 id |
| `getTypeID()` | `get_type_id(&reg)` | ✅ |
| `getCategory()/setCategory()` | 同名 | ✅ |
| `getInitializer()/setInitializer()` | 同名 | ✅ |
| `getDeclaringClassID()`、`getDeclaringArkClass()` | 只有 id | 🟡 |
| `getQuestionToken()/setQuestionToken()`、`getExclamationToken()/setExclamationToken()` | 同名 | ✅ |
| `getOriginFullPosition()/setOriginFullPosition()` | 同名 | ✅ |
| `isPublic()` | 同名 | ✅ |
| `validate()` | — | ❌ |
| `getCode()/setCode()`、`clearSourceCode()` | `source_code` 字段 | 🟡 |
| `compactOccupiedMemory()` | — | ❌ |
| — | `get_modifiers()/add_modifier()/get_decorators()` ➕ | TS 走 `ArkBaseModel` |

### 3.7 ArkNamespace

| TS | Rust | 状态 |
|---|---|---|
| `getName()`、`getSignature()`、`getNamespaceSigID()/getId()` | 同名 | ✅ |
| `getClasses()`、`addArkClass()` | 同名 | ✅ |
| `getClass()/getClassWithName()` | — | ❌ |
| `getNamespaces()`、`addNamespace()` | 同名 | ✅ |
| `getNamespace()/getNamespaceWithName()` | — | ❌ |
| `getDefaultClass()/setDefaultClass()` | `get_default_class()`；setter 无 | 🟡 |
| `getExportInfos()/addExportInfo()` | 同名 | ✅ |
| `getExportInfoBy()` | — | ❌ |
| `getCodes()/setCodes()/addCode()` | `source_codes` 字段 | 🟡 |
| `getOriginFullPositions()/setOriginFullPositions()` | `origin_full_positions` 字段 | 🟡 |
| `getLine()/getColumn()/getLineColPairs()` | — | ❌ |
| `getTopClassSigIDs()`、`getTopNamespaceSigIDs()` | 同名 | ✅ |
| `hasTopClassWithID()`、`getTopClassByID()` 及 namespace 版本 | — | ❌ |
| `getAllMethodsUnderThisNamespace()`/getAllClassesUnderThisNamespace()/getAllNamespacesUnderThisNamespace()` | — | ❌ |
| `getDeclaringArkFile()`、`getDeclaringArkNamespace()` | 只有 id | 🟡 |
| `removeArkClass()/removeNamespace()`、`validate()` | — | ❌ |
| — | `get_modifiers()/set_modifiers()`、`is_exported()` ➕ | TS 走 `ArkBaseModel` |

### 3.8 ArkBody

| TS | Rust | 状态 |
|---|---|---|
| `getLocals()`、`addLocal()` | 同名 | ✅ |
| `setLocals()` | `locals` 字段 | 🟡 |
| `getUsedGlobals()/setUsedGlobals()` | `used_globals` 字段 | 🟡 |
| `getCfg()/setCfg()` | 同名 | ✅ |
| `getAliasTypeMap()` | `alias_type_map` 字段 | 🟡 |
| `getAliasTypeMapIDs()`、`getAliasTypeByName()` | — | ❌ |
| `setAliasType()` | 同名 | ✅ |
| `getTraps()` | 同名 | ✅ |
| `getExportLocalByName()` | — | ❌ |
| `clearAllReferences()` | 同名 | ✅ |
| `compactOccupiedMemory()` | — | ❌ |

### 3.9 Cfg / BasicBlock

| TS (Cfg) | Rust | 状态 |
|---|---|---|
| `getBlocks()`、`getStmts()` | 同名 | ✅ |
| `addBlock()` | 同名 | ✅ |
| `setBlocks()` | — | ❌ |
| `getStartingBlock()/getStartingStmt()/setStartingStmt()` | `get_starting_block()`、`starting_stmt` 字段 | 🟡 起始块常为 `None` |
| `insertAfter()/insertBefore()/remove()` | 同名（`insert_*` 需先重建 `stmt_to_block`） | 🟡 |
| `updateStmt2BlockMap()` | `update_stmt_to_block()` | 🔁 |
| `buildDefUseChain()/buildDefUseStmt()`、`getDefUseChains()` | `def_use_chains` 字段（无构建器） | ❌ |
| `getDeclaringMethod()/setDeclaringMethod()` | — | ❌ |
| `getUnreachableBlocks()` | 同名 | ✅ |
| `validate()`、`toString()` | — | ❌ |
| `compactOccupiedMemory()` | — | ❌ |
| — | `prune_basic_block()`、`topological_sort_block_order()`、`link_*`/`unlink_*` ➕ | |

| TS (BasicBlock) | Rust | 状态 |
|---|---|---|
| `getId()/setId()` | `id` 字段（`i32`） | 🟡 |
| `getStmts()`、`addStmt()/addHead()/addTail()` | 同名 | ✅ |
| `insertAfter()/insertBefore()`、`remove()`、`removeHead()/removeTail()` | 同名 | ✅ |
| `getHead()/getTail()` | 同名 | ✅ |
| `getSuccessors()/getPredecessors()` | `successor_blocks`/`predecessor_blocks` 字段 | 🟡 |
| `addSuccessorBlock()/addPredecessorBlock()` | 同名 | ✅ |
| `addPredecessorBlocks()`、`setPredecessorBlock()/setSuccessorBlock()`、`prependSuccessorBlock()`、`clearSuccessors()`、`replacePredecessors()` | — | ❌ |
| `removePredecessorBlock()/removeSuccessorBlock()` | 同名 | ✅ |
| `removePredecessorBlockAt()` | — | ❌ |
| `getExceptionalSuccessorBlocks()/getExceptionalPredecessorBlocks()`、`addExceptional*Block()` | 同名字段与方法 | ✅ |
| `validate()`、`toString()`、`compactOccupiedMemory()` | — | ❌ |

### 3.10 类型与签名

见 [2.4](#24-类型) 与 [2.5](#25-签名)。要点是：TS 用**类层次 + 对象方法**，Rust 用**枚举 + 全局函数 + registry 解析**；TS 的 `equals/getHashCode` 由 canonicalizer 替代。

### 3.11 ArkBaseModel 的继承面

TS 的 `ArkFile/ArkClass/ArkMethod/ArkField/ArkNamespace` 都继承 `ArkBaseModel`，因此额外拥有约 25 个方法：`getModifiers/setModifiers/addModifier/removeModifier/containsModifier`、`isStatic/isPublic/isPrivate/isProtected/isReadonly/isAbstract/isExport/isDefault/isDeclare/isPureVirtual/isExported`、`getTags/setTags/addTag/removeTag/containsTag`、`getDecorators/setDecorators/addDecorator/removeDecorator`、`getMetadata/setMetadata`、`forEachHeldTypeID`。

Rust 只保留了其中一部分，且分散在各结构体上：

| 能力 | Rust |
|---|---|
| modifiers 读写 | `get_modifiers()/set_modifiers()/add_modifier()`（class/method/field/namespace） |
| `isStatic` | `ArkMethod::is_static()`、`ArkField::is_static()` |
| `isPublic` | `ArkField::is_public(&reg)`；ArkClass/ArkMethod 无 |
| `isDeclare` | `ArkClass::is_declare()` |
| `isExported` | `ArkNamespace::is_exported()` |
| decorators | `get_decorators()/set_decorators()`（class/method/field；namespace 无） |
| tags / metadata | ❌（`BaseModel` 字段存在但类型未重导出） |
| 其余 `isReadonly/isAbstract/isExport/isPureVirtual` 等 | ❌ |

---

## 4. 形态差异（不是"少 API"，而是"用法不同"）

> 面向迁移的用法说明、命名规则与已知不一致清单见 [ts-migration-guide.md](ts-migration-guide.md)。

### 4.1 对象图 → ID + Registry

TS：`class.getDeclaringArkFile()` 直接拿对象，模型互相持有引用。
Rust：模型只存 id，所有解析都要显式带 `&Registry`：

```ts
const file = cls.getDeclaringArkFile();
const method = cls.getMethodWithName('foo');
```

```rust
let file = scene.get_file(cls.get_declaring_file_id());
let method = cls.get_method_with_name(&scene.registry, "foo");
```

### 4.2 返回克隆，不是引用

`Scene::get_file`、`ArkClass::get_methods` 返回的是克隆。改克隆不会回写 `Scene`；要改模型得走 `set_*` 方法并自己把结果登记回 `Registry`（`set_signature`/`add_method` 这类接口需要 `&mut Registry`）。

### 4.3 getter 形态

- 命名：`getXxx` → `get_xxx`。
- TS 的许多字段是私有 + getter，Rust 直接 `pub`：`scene.project_name`、`file.source_code`、`method.body`。
- TS 的 `getXxx()` 在 Rust 中部分退化为字段读取（`config.options`、`body.locals`）。

### 4.4 错误模型

| | TS | Rust |
|---|---|---|
| 失败方式 | `throw Error` | `Result<T, ArkError>` |
| 是否强制 | 调用方 try/catch 或忽略 | `try_*` 版本强制处理；不带 `try_` 的版本静默吞错 |
| 分类 | 普通 `Error` 消息 | `Config/Io/Parse/Unsupported/InvalidHandle/Internal` |

Rust 同时提供"静默"（`build_scene_from_project_dir`）和"严格"（`try_build_scene_from_project_dir`）两种入口，TS 只有抛异常一种。

### 4.5 修改模型要显式传 registry

TS：`obj.setSignature(sig)` 内部自己 canonicalize。
Rust：`obj.set_signature(&mut scene.registry, &sig)` —— registry 是外部可见的依赖。

### 4.6 没有单例

TS 有多个全局单例需要 `dispose()`（`SignatureCanonicalizerRegistry`、`ValueUtil`、`ModelUtils`、`PointerAnalysisConfig`），多 Scene 场景要小心。
Rust 没有单例：所有 canonicalizer 在 `Registry` 里，多个 `Scene` 可并存（代价是 `Registry` 显式传递）。

### 4.7 输出形态

TS：`new PrinterBuilder(...).dumpToIR(file, path)`，直接落盘。
Rust：`dump_project(&mut scene, DumpFormat::Text)` 返回 `String`，落盘由调用方决定。

### 4.8 增量构建

TS 支持 `setFile`/`addSdkArkFile`/`disposeModule` 的增量与驱逐策略；Rust 只能一次性全量构建 `Scene`，或 `clear()` 后重来。

### 4.9 生命周期与线程

Rust `Scene` 是 `Send + Sync`，但所有修改入口要 `&mut`；TS 是普通可变对象，无线程约束。Rust 的用法是"构建期可变、之后只读共享"。

### 4.10 AST

TS 可经 `ArkFile.getAST()` 拿到 `ohos-typescript` 的 AST 节点；Rust 不暴露 AST（parser crate 是内部实现），只暴露模型/IR/CFG。

---

## 5. 同一个操作的两种写法

**建场景 + 取类名**

```ts
const scene = new Scene();
scene.buildSceneFromProjectDir(config);
for (const file of scene.getFiles()) {
    for (const cls of file.getClasses()) {
        console.log(cls.getName());
    }
}
```

```rust
let mut scene = Scene::new();
scene.build_scene_from_project_dir(&config);
for file in scene.get_files() {
    for class in file.get_classes(&scene.registry) {
        println!("{}", class.get_name(&scene.registry));
    }
}
```

**按名找方法并取返回类型**

```ts
const cls = scene.getClass(sig);                 // 或 file.getClassWithName('Foo')
const m = cls?.getMethodWithName('bar');
const ret = m?.getReturnType().toString();
```

```rust
let class = scene.get_class(class_sig_id).unwrap();
let method = class.get_method_with_name(&scene.registry, "bar").unwrap();
let ret_id = method.get_return_type_id(&scene.registry);
let ret = arkanalyzer::type_to_string(&scene.registry, ret_id);
```

**导出 IR**

```ts
new PrinterBuilder('./out').dumpToIR(file);
```

```rust
let text = arkanalyzer::dump_file_to_ir(&mut scene, &file);
std::fs::write("out/file.ir", text)?;
```

---

## 6. 缺口优先级（按对使用方的影响）

> 合并 API 与 HomeGraph 两个驱动后的全局优先级见 [roadmap.md](roadmap.md) 第 3 节；本节只给 API 等价视角的排序。

1. **按签名查询 / 反向引用**（`getFile(sig)`、`getDeclaringArkFile()`）：几乎每个消费者都要写 `scene.get_file(id)` 这种两跳代码；补一组 `get_file_by_sig`/`get_declaring_*` 成本不高，收益最大。
2. **类型对象**（`getReturnType(): Type`、`getType(): Type`）：现在只有 id，读类型要先拿 `registry.type_canonicalizer`；建议加 `Scene::get_type(id) -> Option<TypeData>`。
3. **方法直接拿 CFG**（`ArkMethod.getCfg()`）：现在必须 `body.get_cfg()` + `scene.cfgs` 下标，且构建后 `stmt_to_block` 被清空，改写 CFG 前要先重建映射。
4. **def-use 构建**：字段在、构建器缺，任何数据流/Slice 类需求都卡在这里。
5. **模型源码与注释**：`getCode()`/leading comments 缺失，docstring 抽取类需求无法迁移。
6. **模块化加载与内存驱逐**：大工程（万级文件）的关键路径，Rust 目前只能全量构建。
7. **调用图 / VFG / 数据流 / SSA**：完整子系统，属于后续里程碑，不是补 getter 能解决的。

---

## 7. 维护方式

- TS 一侧的导出清单变更（`src/index.ts`）时，更新第 1、2 节。
- Rust 门面新增 `pub use` 或 core 新增公共 getter 时，更新第 3 节对应行。
- 该文只记录"现有能力"，不记录计划；路线图见 [roadmap.md](roadmap.md)，IR 级差异见 [m1-parity-gaps.md](m1-parity-gaps.md)，接入侧缺口见 [homegraph-integration-gaps.md](homegraph-integration-gaps.md)。
