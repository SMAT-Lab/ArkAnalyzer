# TS API 与 Rust API 差异

> 口径：TS 侧以 `src/index.ts` 的导出为准（npm 包对外的全部符号）；Rust 侧以 `arkanalyzer` 门面 crate（`0.1.0-beta.5`）的导出为准，必要时参考其可达的 `arkanalyzer-core` 公共项。
> 结论基于锁定基线 `arkanalyzer-master@a2655196`（2026-12-19 重锁）实读源码，不含"计划中"的能力。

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
| 输出 | `Printer`、`PrinterBuilder`、8 种 Printer | `DumpFormat` + `dump_*`：IR/DOT/JSON、source（`dump_file_to_source` / `dump_project_source`）、snapshot（JSON + ARKB 二进制）、graph-dep、viewtree | 🟡 全是函数，无 Printer 类 |
| 类型推导 | `Scene.inferTypes(times=1)` | `Scene::infer_types(times)` | 🟡 多轮 pass，单一入口 |
| 调用图 / RTA | `CallGraphBuilder`、`ClassHierarchyAnalysis`、`RapidTypeAnalysis`、`CallGraph` | `build_call_graph`（CHA）、`build_rta_call_graph`、`CallGraph` 查询/JSON/DOT，门面 `cha_call_graph`/`rta_call_graph` | 🟡 无 `Scene.makeCallGraph*`、无 PT 统计 |
| 指针分析 | `PointerAnalysis`、`PagBuilder`、`PAG/Pag`、`PtsSet` | `graph::pta`（PAG、`PointerAnalysis`、`PointerAnalysisConfig`、context/selector、`pointer_analysis_for_method/whole_project`、`pta_report_json/text`、`dump_pta_snapshot`） | 🟡 |
| VFG | `DVFG`、`DVFGBuilder` | `graph::vfg` 的 `ValueFlowGraph`/`build_vfg`、`graph::dvfg` 的 `Dvfg`/`build_dvfg`/`build_for_method` | 🟡 |
| 数据流框架 | `GenericDataFlow`、`ReachingDefProblem` | `dataflow::reaching_def::compute_reaching_definitions`（`ReachingDefResult`） | 🟡 仅 ReachingDef，无通用求解器框架 |
| SSA | `StaticSingleAssignmentFormer` | `transform::ssa::{transform_body, transform_to_ssa}`（`SsaResult`） | 🟡 |
| ArkUI ViewTree | `ViewTree`、`ViewTreeNode`、`ViewTreePrinter` | `graph::viewtree` 的 `ViewTree`/`ViewTreeNode`/`build_view_tree*`、`ArkClass::get_view_tree`/`has_view_tree`、`ArkMethod::get_view_tree`/`has_view_tree`、`dump_view_tree_to_*` | 🟡 无 `ViewTreePrinter`/`setViewTree` 缓存 |
| 模块加载 | `ModuleBuilder`、`ModuleDepGraph`、`ArkModule`、`analyseByModule` | `module_builder`（`discover_project_modules`、`build_module_dep_graph`）、`ModuleDepGraph`、`Scene::{register_module, build_scene_by_module, build_scene_streaming, dispose_module, dispose_all_modules}` | 🟡 |
| C++ 前端 | `CppFrontend`、`getCxx*Extensions` | 无 | ❌ |
| 统计与内存观测 | `StageStatistics`、`StageStatisticsReporter` | `dfx::statistics`（`StageStatistics`、`statistics_report`、`memory_usage`、`release_free_memory`）、`scene::memory_objects::MemoryObjects` | 🟡 |
| 工具 | `IntMap`、`IntWorkList`、`PackedSparseMap`、`Canonicalizer`、`json5parser`、`FileUtils`、`AstTreeUtils`、`Logger` 等 | `utils::{int_map, packed_sparse_map, sparse_bit_vector, canonicalizer, path_transfer}` 已导出；`IntMap`/`PackedSparseMap`/`SparseBitVector`/`Logger` 在门面；json5/文件扫描在 core 内部 | 🟡 |
| AST 访问 | `ts`（ohos-typescript）、`ArkFile.getAST()` | `Scene::get_ast(file_id) -> Option<&FileAst>`（需 `save_ast_by_default` 或 `set_ast`）、`Scene::parse_ast(file_id)` 按需重解析、`set_ast`/`clear_ast` | ✅ |
| 错误模型 | 抛异常 | `ArkError` + `Result<T>` | 🔁 |

一句话：Rust 已覆盖 TS 的**模型 / IR / CFG / 类型 / 签名 / AST / 输出**，以及调用图、PTA、ViewTree、VFG/DVFG、ReachingDef、SSA、模块化加载与统计；C++ 前端、通用数据流求解器、完整 `DummyMainCreater`，以及 TS 同名对象层的兼容接口仍未迁移。

---

## 2. 各领域差异

### 2.1 场景构建

| TS | Rust | 说明 |
|---|---|---|
| `buildSceneFromProjectDir(config)` | `build_scene_from_project_dir(&config)` | 都会扫描项目目录；Rust 版本吞掉错误，失败文件被跳过 |
| —（try/catch） | `try_build_scene_from_project_dir(&config) -> Result<()>` ➕ | 严格模式：目录不存在、文件读不到、解析诊断都会返回 `ArkError` |
| `buildSceneFromFiles(config)` | — | Rust 用 `SceneConfig::build_config(..., full_file_path)` 把额外文件追加进扫描结果，语义接近 |
| `buildScene4HarmonyProject()` | `build_scene_sdk_only(&config)` | 都只是"只建 SDK / 元信息"的那一步，不是完整的 Harmony 工程构建 |
| `analyseByModule(cb, config)` | `build_scene_by_module(&config, &ModuleBuildOptions)` / `build_scene_streaming(&config, &opts, on_module)` ➕ | 按模块构建 / 流式回调；`dispose_module(id)`、`dispose_all_modules()` 驱逐 |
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
| `SceneOptions` | Rust `SceneOptions`（`#[non_exhaustive]`）16 个公开字段：部分同名（`support_file_exts`、`save_source_code_by_default`…），另有 `parse_threads`、`save_ast_by_default`、`emit_block_order` 等；TS 的 `languages`/`memoryLimitMB` 等未对齐，详见 [api-reference.md](api-reference.md) 5.2 |
| — | `SceneConfig::new(None)` 的默认值 ≠ `SceneOptions::default()` ➕ Rust 明确了这两套默认值 |

### 2.3 模型

| 维度 | TS | Rust |
|---|---|---|
| 引用方式 | 对象图：模型持有上层对象引用（`declaringArkFile`、`declaringArkClass`、`scene`） | 纯 ID：只存 `i32/u32`，靠 `Scene::get_*` 回查 |
| 返回形态 | 直接返回对象引用 | 返回克隆值 |
| 继承 | 所有模型继承 `ArkBaseModel`，共享 modifiers / tags / decorators / metadata 约 25 个方法 | 每个结构体各自重复实现少量 getter，`BaseModel` 类型未重导出 |
| 源码文本 | `getCode()`、`setCode()`、`clearSourceCode()` | `get_code()` / `get_source_code()`、`ArkMethod::get_code(&reg)` 已有；`source_code` 字段默认不填（`save_source_code_by_default`），`get_code` 会按需读盘；`set_source_code`/`clear_source_code` 有（名字不同） |
| 反向查找 | `getDeclaringArkFile()`、`getClassWithName()` 等 | `get_declaring_ark_file/class(&reg)`、`Scene::get_class_with_name` 已有；`get_declaring_*_id()` 仍在，可配合 `Scene` 查询 |
| 删除/裁剪 | `removeArkClass/removeArkMethod/removeField`、`compactOccupiedMemory()` | 部分：`ArkClass::{remove_field, remove_method, compact_occupied_memory}`、`ArkFile::compact_occupied_memory`、`Scene::{remove_class, remove_method, remove_field, compact_occupied_memory}` 已有；`removeArkClass/removeNamespace` 仍缺 |
| getter 命名 | `getXxx()` camelCase | `get_xxx()` snake_case，且大量字段直接 `pub` |

**`declaring` 链**：TS `ArkMethod.getDeclaringArkFile()` 一行拿到文件；Rust 也有便捷方法 `ArkMethod::get_declaring_ark_file(&reg)` / `get_declaring_ark_class(&reg)`（`ArkClass`/`ArkField`/`ArkNamespace` 同理），或者走两跳：

```rust
let class = scene.get_class(method.get_declaring_class_id());
let file = class.and_then(|c| scene.get_file(c.get_declaring_file_id()));
```

### 2.4 类型

| TS | Rust |
|---|---|
| 抽象类 `Type` + 24 个子类（`AnyType`/`ClassType`/`FunctionType`/`UnionType`/`EnumValueType`…） | 单一枚举 `TypeData` + 24 个变体 |
| `Type.isUnclear()`、`toString()`、`equals()`、`getHashCode()` | `TypeData::is_unclear(&reg)`、`type_to_string(&reg, id)`；去重由 type canonicalizer 完成，没有 equals/hash |
| 模型上的 `getReturnType(): Type`、`getType(): Type` | 给 type id：`get_return_type_id()`、`get_type_id()`；便捷方法 `ArkMethod::get_return_type(&reg)`、`ArkField::get_type(&reg)` 返回 `Option<TypeData>` |
| — | 按 id 取类型需要 `scene.registry.type_canonicalizer.get(id) -> Option<TypeData>` ➕/🟡 |

变体粒度也不完全一致：TS 有 `EnumValueType`、`AnnotationNamespaceType`、`AnnotationTypeQueryType`，Rust 用 `Keyof`/`TypeQuery` 等变体表达，二者不能逐一对齐。

### 2.5 签名

| TS | Rust |
|---|---|
| `FileSignature`/`ClassSignature`/`NamespaceSignature`/`MethodSignature`/`MethodSubSignature`/`FieldSignature` | 同名结构体 |
| `ArkSignatureBuilder` | core 的 `frontend::arkts::builder::ark_signature_builder::ArkSignatureBuilder` 有若干 `build_*_from_*_name` 辅助；未从门面重导出，功能少于 TS |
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
| def-use | `Cfg.buildDefUseChain()` 主动构建 | `Cfg::build_def_use_chains(&arena, &mut reg)`（`Scene::build_def_use_chains()`）可主动构建；构建后 `get_def_use_chains()` 读取，默认仍为空 |
| CFG 起始块 | `getStartingBlock()`（`stmtToBlock` 常驻） | `get_starting_block()`，但构建结束时 `stmt_to_block` 被清空 → 返回 `None` |
| CFG 校验 | `validate()`、`toString()` | ❌；文本输出走 `dump_file_to_ir` |
| 基本块 | `getSuccessors()/getPredecessors()` 方法 | 直接读 `successor_blocks`/`predecessor_blocks` 字段 |
| — | — | ➕ `Cfg::prune_basic_block`、`topological_sort_block_order`、`link_*`/`unlink_*` |

### 2.7 输出

| TS | Rust |
|---|---|
| `Printer` 抽象类 + `PrinterBuilder`（`dumpToIR/dumpToDot/dumpToJson/dumpToTs`，写文件） | `DumpFormat` + `dump_file`/`dump_project` 等 `dump_*` 函数，**返回 `String`**（落盘由调用方） |
| `SourceMethod/SourceClass/SourceNamespace/SourceFilePrinter`（源码还原） | `dump_file_to_source`、`dump_project_source`（`save::source_printer`） |
| `GraphPrinter`、`ViewTreePrinter` | `dump_file_dep_graph_dot`、`dump_module_dep_graph_dot`；`dump_view_tree_to_dot`、`dump_view_tree_to_json` |
| `DotMethodPrinter/DotClassPrinter/DotNamespacePrinter/DotFilePrinter` | `dump_file_to_dot` 一个入口 |
| `JsonPrinter` | `dump_file_to_json`、`dump_scene_to_json`，以及各 `dump_*_snapshot` 快照（JSON 与 ARKB 二进制） |

### 2.8 类型推导

| TS | Rust |
|---|---|
| `Scene.inferTypes(times = 1)` 多轮迭代 + `inferTypesOld`/`inferSimpleTypes` 旁路 | `Scene::infer_types(times)` 单一路径，多轮 pass（无旧/简旁路） |
| 覆盖字段/参数/返回/invoke/callback，含 SDK 方法解析 | 字段/参数/返回/invoke/callback/namespace/generic 等 pass 已覆盖；`--infer 1` 下 38/38 目录 text IR 逐字节一致（见 [roadmap-drift.md](../roadmap/roadmap-drift.md)） |

### 2.9 调用图与指针分析

TS 导出：`CallGraphBuilder`、`AbstractAnalysis`、`ClassHierarchyAnalysis`、`RapidTypeAnalysis`、`PointerAnalysis`、`PagBuilder`、`PAG/Pag`、`PtsSet`、`DiffPTData`、`PointerAnalysisConfig`、`DummyCallCreator`、`CallGraph`、`PTAStat/PAGStat/CGStat`，以及 `Scene.makeCallGraphCHA/RTA`、`hasMainMethod`、`getEntryPoints`。

Rust：`graph::call_graph`（节点/调用点/边类型/查询/JSON/DOT/统计）与 `graph::rta`（worklist RTA、entry/whole-project
两种模式、回调绑定、RTA-only 图）已落地，门面露 `cha_call_graph` / `rta_call_graph` / `rta_call_graph_from_entries` /
`call_graph_json` / `call_graph_dot` / `call_graph_stats`，示例 `examples/build_call_graph.rs`。
差异：没有 `Scene.makeCallGraph*` 便捷方法；`@dummyMain` 只以 `CallGraph::add_dummy_main` 的 virtual 根形式提供
（CLI 默认使用），没有完整的 `DummyMainCreater` 生命周期编织。指针分析在 `graph::pta` 已移植（`PointerAnalysis`、`pointer_analysis_for_method/whole_project`、`pta_report_json/text`、`dump_pta_snapshot`）。

### 2.10 VFG / 数据流 / SSA

TS：`DVFG`、`DVFGBuilder`、`GenericDataFlow`（`FlowGraph`/`TransferFunction`/`DataFlowProblem`/`Solution`/`MFPDataFlowSolver`）、`ReachingDefProblem`、`ReachingDefTransferFunction`、`StaticSingleAssignmentFormer`。
Rust：`graph::vfg` 的 `ValueFlowGraph` + `build_vfg`；`graph::dvfg` 的 `Dvfg`/`DvfgNode`/`DvfgEdge`、`build_dvfg`/`build_for_method`；`dataflow::reaching_def::compute_reaching_definitions`（`ReachingDefResult`）；`transform::ssa::{transform_body, transform_to_ssa}`（`SsaResult`）。缺 TS 的通用 `GenericDataFlow` 求解器框架（`FlowGraph`/`TransferFunction`/`MFPDataFlowSolver`）与 `DVFGBuilder` 的全部节点/边语义。

### 2.11 ArkUI ViewTree

TS：`ViewTree`、`ViewTreeNode`、`ArkClass.getViewTree()`、`ArkMethod.getViewTree()`、`ViewTreePrinter`。
Rust：`graph::viewtree` 已有 `ViewTree`/`ViewTreeNode` 与 `build_view_tree*`；模型侧包了 `ArkClass::get_view_tree(&scene)`、`has_view_tree(&scene)`、`ArkMethod::get_view_tree(&scene)`、`has_view_tree(&scene)`（按需构建，无缓存）；`dump_view_tree_to_dot/json` 已有。缺 `ViewTreePrinter` 与 `setViewTree` 缓存语义。

### 2.12 模块加载

TS：`ArkModule`、`ModuleBuilder`、`ModuleDepGraph`、`DependencyType`、`FileDepGraph`、`ModuleAnalysisConfig`、`ModuleDepthLevel{BODIES,SIGNATURES}`、`Scene.analyseByModule`、`getModules/getModuleCache/disposeModule`。

Rust：`module_builder`（`discover_project_modules`、`build_module_dep_graph`、`link_module_dependencies`）、`graph::module_dep_graph::ModuleDepGraph`、`Scene::{register_module, get_module, get_module_count, get_module_by_path, build_module_dep_graph, module_topo_order, module_build_order, assign_files_to_modules, build_scene_by_module, build_scene_streaming, dispose_module, dispose_all_modules}` 已落地（`ModuleBuildOptions`/`ModuleBuildStats`/`SceneBuildReport`）。`ModuleDepthLevel` 的"依赖只到签名"与 `ModuleBuildStats` 的逐模块报表语义与 TS 不完全一致；`getModuleCache`/`analyseByModule` 无同名入口。

### 2.13 C++ 前端（Rust 全缺）

TS：`CppFrontend`、`FrontendBuilder`、`ArktsFrontend`、`getCxxSourceFileExtensions` 等辅助函数，以及 `ArkFile.getLanguage() == CXX` 分支。
Rust：只有 ArkTS/TS 子集（`.ets`/`.ts`/`.js`/`.d.ets`/`.d.ts`）。

### 2.14 统计与内存观测

TS：`StageStatistics`、`StageStatisticsData`、`StageStatEntry`、`MemorySnapshot`、`StageStatisticsReporter`、`Scene.getStageStatistics()/printStageStatistics()/exportStageStatisticsReport()`。
Rust：`dfx::statistics` 的 `StageStatistics`、`MemorySnapshot`、`MemoryUsage`、`capture_memory`、`release_free_memory`；`Scene::statistics_report()`（`enable_statistics` 打开）、`memory_usage()`、`scene::memory_objects::MemoryObjects`（分类台账）、`dfx::build_counters`。没有 `StageStatisticsReporter`/`exportStageStatisticsReport` 类，格式不是 TS 的逐阶段报告。

### 2.15 工具与 AST

TS：`IntMap`、`IntWorkList`、`PackedSparseMap`、`Canonicalizer`、`json5parser`、`FileUtils`、`getAllFiles`、`pathTransfer`、`AstTreeUtils`、`callGraphUtils`、`entryMethodUtils`、`Logger`、`ModelUtils`、`IRUtils`、`ValueUtil`、`TSConst`/`EtsConst`/`Const`，以及 `ts`（ohos-typescript）与 `ArkFile.getAST()/setAST()`。

Rust：`utils::{int_map, packed_sparse_map, sparse_bit_vector, canonicalizer, path_transfer, hash_utils}`；门面已导出 `IntMap`/`PackedSparseMap`/`SparseBitVector`/`Logger`（`init_log_level_from_env`/`set_log_level`）。json5 解析、文件扫描在 core 内部。AST 可用：`Scene::get_ast(file_id) -> Option<&FileAst>`（`FileAst { arena, root, text }`，需 `SceneOptions::save_ast_by_default = true` 或 `set_ast`）、`Scene::parse_ast(file_id)` 按需重解析（默认路径，不占常驻内存）、`set_ast`/`clear_ast`。节点类型是 `arkanalyzer::parser::ast::{Arena, Node}`，不是 `ohos-typescript` 的 `ts.SourceFile`。

---

## 3. 同名类逐方法对照

> 只列对外有意义的公共方法；TS 的 `ArkBaseModel` 继承方法（`getModifiers`/`isPublic`/`isStatic`/`getDecorators`/`getTags`…）单独在第 3.11 节说明，不在每个类里重复。

### 3.1 Scene

| TS | Rust | 状态 |
|---|---|---|
| `buildSceneFromProjectDir(config)` | `build_scene_from_project_dir(&config)` | ✅ |
| `buildSceneFromFiles(config)` | `SceneConfig.project_files` 直设（或用 `build_config(..., Some(files))` 追加） | 🟡 |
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
| `getSceneConfig()` | `scene.options` 字段（仅选项副本，无完整 SceneConfig） | 🟡 |
| `setFile()`、`addSdkArkFile()`、`hasSdkFile()` | — | ❌ |
| `getCustomComponent()/getCustomComponentMap()` | `registry.custom_component_map` | 🟡 字段可达，类型未导出 |
| `getSdkGlobal()/getSdkGlobalMap()` | `registry.sdk_global_map` | 🟡 |
| `getGlobalVariableMap()`、`getStaticInitMethods()` | `scene.registry.sdk_global_map`（字段）；`class.static_init_method_sig_id` + `scene.get_method(id)` | 🟡 |
| `getVisibleValue()` | — | ❌ |
| `getFileLanguages()` | `get_file_languages() -> Vec<(String, i32)>` | ✅ |
| `getUnhandledFilePaths()/getUnhandledSdkFilePaths()` | `get_unhandled_file_paths() -> &[String]`；无 SDK 版本 | 🟡 |
| `getModules()/getModule()/getModuleCache()/disposeModule()` | `scene.modules` 字段、`get_module(id)`、`dispose_module(id)` / `dispose_all_modules()` | 🟡 |
| `hasMainMethod()`、`getEntryPoints()` | `has_main_method()`、`get_entry_points() -> Vec<i32>`（`pick_entries`） | ✅ |
| `makeCallGraphCHA()/makeCallGraphRTA()` | `build_cha_call_graph(&scene, &ChaOptions)`、`build_rta_call_graph(&scene, &RtaOptions)` | 🟡 |
| `getStageStatistics()/printStageStatistics()` | `Scene::statistics_report()`（`enable_statistics` 打开） | 🟡 |
| `dispose()` | `clear()` | 🟡 语义不同 |
| `clear()` | `clear()` | ✅ |
| — | `file_count()`、`project_file_names()` ➕ | 聚合辅助函数 |
| — | `try_build_scene_from_project_dir()` ➕ | 失败即返回 |

### 3.2 SceneConfig

| TS | Rust | 状态 |
|---|---|---|
| `buildConfig(name, dir, sdks, fullFilePath?)` | `build_config(...)` | ✅ |
| `buildFromProjectDir(dir, includeDirs = [])` | `build_from_project_dir(dir, include_dirs)` | ✅ |
| `buildFromProjectFiles(...)` | `SceneConfig.project_files` / `build_config(..., Some(files))` | 🟡 |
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
| `getSourceTextByFullPosition()` | `get_source_text_by_full_position(&position)` | ✅ |
| `getDefaultClass()/setDefaultClass()/getDefaultClassID()/setDefaultClassID()` | `get_default_class()`、`get_default_class_id()`、`set_default_class_id()` | ✅ |
| `isProjectFile()/setProjectFile()` | `is_project_file()`、`set_project_file()` | ✅ |
| `getClasses()` | `get_classes(&reg)` | ✅ |
| `getClass()/getClassWithName()` | `get_class(&reg, sig_id)`、`get_class_with_name(&reg, name)`（含命名空间内递归） | ✅ |
| `getNamespaces()` | `get_namespaces(&reg)` | ✅ |
| `getNamespace()/getNamespaceWithName()` | `get_namespace(&reg, sig_id)`、`get_namespace_with_name(&reg, name)` | ✅ |
| `getTopClassSigIDs()` / `getTopNamespaceSigIDs()` | 同名 | ✅ |
| `getTopClassCount()/hasTopClassWithID()/getTopClassByID()` 及 namespace 版本 | `get_top_class_count()`、`has_top_class_with_id(id)`、`get_top_class_by_id(&reg, id)`；namespace 版同名（`get_top_namespace_count` 等） | ✅ |
| `addArkClass()` / `addNamespace()` | 同名 | ✅ |
| `getImportInfos()/addImportInfo()` | `get_import_infos()`、`add_import_info()` | ✅ |
| `getImportInfoBy()`、`removeImportInfo()` | `get_import_info_by(name)`；`remove_*` 仍缺 | 🟡 |
| `getExportInfos()/addExportInfo()` | `get_export_infos()`、`add_export_info()` | ✅ |
| `getExportInfoBy()`、`removeExportInfo()` | `get_export_info_by(&reg, name)`（支持 `A.B` 点路径，沿 `ExportRef::Namespace` 递归）；`remove_*` 仍缺 | 🟡 |
| `getProjectName()` | `get_project_name(&reg)` | ✅ |
| `getModuleName()` | — | ❌ |
| `setOhPackageJson5Path()/getOhPackageJson5Path()` | `oh_package_json5_path` 字段 | 🟡 |
| `getAST()/setAST()` | `Scene::get_ast(file_id)` / `set_ast(file_id, ast)`；`parse_ast(file_id)` 按需重解析；常驻需 `save_ast_by_default` | ✅ |
| `getScene()/getModuleScene()/getArkModule()` | — | ❌（无反向引用） |
| `compactOccupiedMemory()`、`clearAllReferences()` | `compact_occupied_memory()`；无 `clear_all_references()` | 🟡 |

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
| `isAnonymousClass()`、`isLibraryClass()` | `is_anonymous_class(&reg)`；无 `is_library_class()` | 🟡 |
| `getSuperClassName()` | 同名 | ✅ |
| `getSuperClass()`、`getHeritageClass()`、`getAllHeritageClasses()` | `heritage_classes` 字段 + `get_extended_class_sig_ids()` | 🟡 拿不到类对象 |
| `getImplementedInterfaceNames()` | 同名 | ✅ |
| `hasImplementedInterface()`、`getImplementedInterface()` | `has_implemented_interface(name)`；无 `get_implemented_interface()` | 🟡 |
| `getFieldWithName()/getStaticFieldWithName()/getFields()/addField()` | 同名 | ✅ |
| `getField()`、`removeField()` | `remove_field(&mut reg, &field)`；无 `get_field()` | 🟡 |
| `getMethods()/getMethodWithName()/getStaticMethodWithName()/addMethod()` | 同名（`get_methods(&reg, generated)`） | ✅ |
| `getMethodsWithName()/getStaticMethodsWithName()/getAllMethodsWithName()` | `get_methods_with_name(&reg, name)` / `get_static_methods_with_name` / `get_all_methods_with_name` | ✅ |
| `forEachMethod()`、`forEachNestedMethodOf()` | — | ❌ |
| `getGenericsTypeIDs()/setGenericsTypeIDs()/getRealTypeIDs()/setRealTypeIDs()` | `get_generic_type_ids()`、`get_real_type_ids()` 等 | ✅ |
| `getGenericsTypes()/getRealTypes()` | `get_generics_types(&reg)`、`get_real_types(&reg) -> Option<Vec<TypeData>>` | ✅ |
| `getGenericTypeIDWithName()`、`forEachHeldTypeID()` | `for_each_held_type_id(&reg, type_id, &mut f)`（自由函数 / `TypeData` 方法）；无 `get_generic_type_id_with_name` | 🟡 |
| `getAnonymousMethodNumber()` | 同名（`&mut`） | ✅ |
| `getIndexSignatureNumber()` | `index_signature_number` 字段 | 🟡 |
| `getInstanceInitMethod()/getStaticInitMethod()` | `*_sig_id` 字段 | 🟡 |
| `getDefaultArkMethod()/setDefaultArkMethod()` | `default_method_sig_id` 字段 | 🟡 |
| `getViewTree()/hasViewTree()/setViewTree()` | `get_view_tree(&scene)`（`build_view_tree`）、`has_view_tree(&scene)`（`get_root().is_some()`）；`set_view_tree` 无缓存语义不补 | 🟡 |
| `getExportType()` | — | ❌ |
| `getGlobalVariable()`、`getStaticFields()` | `get_fields()`（静态在前） | 🟡 |
| `validate()` | — | ❌ |
| `removeArkClass()/removeMethod()`、`compactOccupiedMemory()`、`clearAllReferences()` | `remove_method(&mut reg, &method)`、`compact_occupied_memory()`；无 `remove_ark_class()` / `clear_all_references()` | 🟡 |
| — | `get_decorators()`、`has_component_decorator()`、`get_modifiers()` ➕ | TS 走 `ArkBaseModel` |

### 3.5 ArkMethod

| TS | Rust | 状态 |
|---|---|---|
| `getName()`、`getSignature()`、`getMethodSigID()`、`getId()` | 同名 | ✅ |
| `getParameters()`、`getReturnTypeID()` | 同名 | ✅ |
| `getReturnType()` | `get_return_type(&reg) -> Option<TypeData>` | ✅ |
| `getDeclaringClassID()` | `get_declaring_class_id()` | ✅ |
| `getDeclaringArkClass()`、`getDeclaringArkFile()` | `get_declaring_ark_class(&reg)`、`get_declaring_ark_file(&reg)` | ✅ |
| `getImplementationSignature()`、`getDeclareSignatures()`、`getDeclareSignatureIndex()` | 同名 | ✅ |
| `getSubSignature()` | `MethodSignature::method_sub_signature` 字段 | 🟡 |
| `getBody()/setBody()` | 同名 | ✅ |
| `getCfg()` | `get_cfg(&scene) -> Option<&Cfg>` | ✅ |
| `getParameterRefs()`、`getThisInstance()`、`getReturnValues()`、`getReturnStmt()` | `get_parameter_refs(&scene)`、`get_this_instance(&scene)`、`get_return_values(&scene)`、`get_return_stmt(&scene)`（另有 `get_return_void_stmt`） | ✅ |
| `getLocalClassSigID()`、`getOuterMethodSigID()` | `get_outer_method_sig_id()`；无 local class 便捷方法 | 🟡 |
| `getGenericTypeIDs()` | 同名 | ✅ |
| `getGenericsTypes()`、`isGenericsMethod()`、`forEachHeldTypeID()` | `is_generics_method()`；其余仍缺 | 🟡 |
| `isGenerated()/setIsGeneratedFlag()` | `is_generated()`、`set_generated()` | 🔁 |
| `getAsteriskToken()/setAsteriskToken()`、`getQuestionToken()/setQuestionToken()` | 同名 | ✅ |
| `isPublic()` | `is_public()` | ✅ |
| `getCode()/setCode()` | `source_code` 字段 | 🟡 |
| `getImplOriginFullPosition()`、`getDeclareOriginFullPositions()` | 同名 | ✅ |
| `isDefaultArkMethod()`、`isAnonymousMethod()` | `is_default_ark_method(&reg)`、`is_anonymous_method(&reg)` | ✅ |
| `buildBody()` | — | ❌ 方法体只能由构建器生成 |
| `validate()` | 同名 | ✅ |
| `matchMethodSignature()` | — | ❌ |
| `getViewTree()/hasViewTree()` | `get_view_tree(&scene)`（`build_view_tree_for_method`）、`has_view_tree(&scene)` | ✅ |
| `clearAllReferences()`、`compactOccupiedMemory()` | — | ❌ |
| — | `is_static()`、`get_modifiers()`、`get_decorators()` ➕ | TS 走 `ArkBaseModel` |

### 3.6 ArkField

| TS | Rust | 状态 |
|---|---|---|
| `getName()`、`getSignature()/setSignature()`、`getFieldSigID()/getId()` | 同名 | ✅ |
| `getType()` | `get_type(&reg) -> Option<TypeData>` | ✅ |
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
| `getClass()/getClassWithName()` | `get_class(&reg, sig_id)`、`get_class_with_name(&reg, name)` | ✅ |
| `getNamespaces()`、`addNamespace()` | 同名 | ✅ |
| `getNamespace()/getNamespaceWithName()` | `get_namespace(&reg, sig_id)`、`get_namespace_with_name(&reg, name)` | ✅ |
| `getDefaultClass()/setDefaultClass()` | `get_default_class()`；setter 无 | 🟡 |
| `getExportInfos()/addExportInfo()` | 同名 | ✅ |
| `getExportInfoBy()` | `get_export_info_by(name)` | ✅ |
| `getCodes()/setCodes()/addCode()` | `source_codes` 字段 | 🟡 |
| `getOriginFullPositions()/setOriginFullPositions()` | `origin_full_positions` 字段 | 🟡 |
| `getLine()/getColumn()/getLineColPairs()` | `get_line()`、`get_column()`、`get_line_col_pairs() -> Vec<(i32, i32)>` | ✅ |
| `getTopClassSigIDs()`、`getTopNamespaceSigIDs()` | 同名 | ✅ |
| `hasTopClassWithID()`、`getTopClassByID()` 及 namespace 版本 | `has_top_class_with_id(id)`、`get_top_class_by_id(&reg, id)`、`get_top_class_count()`；namespace 版同名 | ✅ |
| `getAllMethodsUnderThisNamespace()`/getAllClassesUnderThisNamespace()/getAllNamespacesUnderThisNamespace()` | `get_all_methods_under_this_namespace(&reg)`、`get_all_classes_under_this_namespace(&reg)`、`get_all_namespaces_under_this_namespace(&reg)` | ✅ |
| `getDeclaringArkFile()`、`getDeclaringArkNamespace()` | 只有 id | 🟡 |
| `removeArkClass()/removeNamespace()`、`validate()` | — | ❌ |
| — | `get_modifiers()/set_modifiers()`、`is_exported()` ➕ | TS 走 `ArkBaseModel` |

### 3.8 ArkBody

| TS | Rust | 状态 |
|---|---|---|
| `getLocals()`、`addLocal()` | 同名；但 `LocalMap` 按名查找/迭代需 `&StringIntern`（`&scene.ir_arena.strings`）；`add_local(&mut StringIntern, …)` | 🟡 见 D11 |
| `setLocals()` | `locals` 字段 | 🟡 |
| `getUsedGlobals()/setUsedGlobals()` | `used_globals` 字段（键为驻留 `SharedStr`） | 🟡 见 D18 |
| `getCfg()/setCfg()` | 同名 | ✅ |
| `getAliasTypeMap()` | `alias_type_map` 字段 | 🟡 |
| `getAliasTypeMapIDs()`、`getAliasTypeByName()` | `get_alias_type_map_ids() -> Option<&IndexMap<String, (u32, u32)>>`、`get_alias_type_by_name(&reg, name) -> Option<TypeData>` | ✅ |
| `setAliasType()` | 同名 | ✅ |
| `getTraps()` | 同名 | ✅ |
| `getExportLocalByName()` | `body.locals.get(&scene.ir_arena.strings, name)`（等价；TS 还顺手 setSignature） | 🟡 |
| `clearAllReferences()` | 同名 | ✅ |
| `compactOccupiedMemory()` | — | ❌ |

### 3.9 Cfg / BasicBlock

| TS (Cfg) | Rust | 状态 |
|---|---|---|
| `getBlocks()`、`getStmts()` | `get_blocks() -> impl Iterator<Item = BlockId>`（不再是 `&[BlockId]`）；`get_stmts()` 同名 | 🟡 见 D16 |
| `addBlock()` | 同名 | ✅ |
| `setBlocks()` | `set_blocks(&mut arena, blocks)` | ✅ |
| `getStartingBlock()/getStartingStmt()/setStartingStmt()` | `get_starting_block()`、`starting_stmt` 字段 | 🟡 起始块常为 `None` |
| `insertAfter()/insertBefore()/remove()` | 同名（`insert_*` 需先重建 `stmt_to_block`） | 🟡 |
| `updateStmt2BlockMap()` | `update_stmt_to_block()` | 🔁 |
| `buildDefUseChain()/buildDefUseStmt()`、`getDefUseChains()` | `build_def_use_chains(&mut arena, &mut reg)`（`Scene::build_def_use_chains()` 亦可）、`get_def_use_chains() -> &[DefUseChain]` | ✅ |
| `getDeclaringMethod()/setDeclaringMethod()` | — | ❌ |
| `getUnreachableBlocks()` | 同名 | ✅ |
| `validate()`、`toString()` | — | ❌ |
| `compactOccupiedMemory()` | — | ❌ |
| — | `prune_basic_block()`、`topological_sort_block_order()`、`link_*`/`unlink_*` ➕ | |

| TS (BasicBlock) | Rust | 状态 |
|---|---|---|
| `getId()/setId()` | `id` 字段（`i32`） | 🟡 |
| `getStmts()`、`addStmt()/addHead()/addTail()` | `stmts` 字段（`BlockStmts`，`Deref<[StmtId]>`）；`add_stmt()/add_head()/add_tail()` 同名 | 🟡 字段是 `BlockStmts` 不是 `Vec` |
| `insertAfter()/insertBefore()`、`remove()`、`removeHead()/removeTail()` | 同名 | ✅ |
| `getHead()/getTail()` | 同名 | ✅ |
| `getSuccessors()/getPredecessors()` | `successor_blocks`/`predecessor_blocks` 字段 | 🟡 |
| `addSuccessorBlock()/addPredecessorBlock()` | 同名 | ✅ |
| `addPredecessorBlocks()`、`setPredecessorBlock()/setSuccessorBlock()`、`prependSuccessorBlock()`、`clearSuccessors()`、`replacePredecessors()` | `set_predecessor_block` / `set_successor_block`；其余仍缺 | 🟡 |
| `removePredecessorBlock()/removeSuccessorBlock()` | 同名 | ✅ |
| `removePredecessorBlockAt()` | `remove_predecessor_block_at(index: usize) -> bool` | ✅ |
| `getExceptionalSuccessorBlocks()/getExceptionalPredecessorBlocks()`、`addExceptional*Block()` | 同名方法（`exceptional_successor_blocks()` / `exceptional_predecessor_blocks()`），异常边合并到 `exceptional_blocks` | ✅ |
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
| `isPublic` | `ArkMethod::is_public()`、`ArkField::is_public(&reg)`；ArkClass 无（`base.is_public()` 可达） |
| `isDeclare` | `ArkClass::is_declare()` |
| `isExported` | `ArkNamespace::is_exported()` |
| decorators | `get_decorators()/set_decorators()`（class/method/field；namespace 无） |
| tags / metadata | `BaseModel::{get_tags, set_tags, add_tag, contains_tag, get_metadata}`（经 `arkanalyzer::model::ark_base_model::BaseModel` / 模型 `base` 字段）；无模型上的转发方法 |
| 其余 `isReadonly/isAbstract/isExport/isPureVirtual` 等 | `BaseModel` 上有 `is_readonly()/is_abstract()` 等（走 `base` 字段）；没有模型上的转发方法 |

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

### 4.8 增量构建与模块驱逐

TS 支持 `setFile`/`addSdkArkFile` 的增量塞入。Rust 走模块路径：`Scene::register_module` → `build_scene_by_module` 或 `build_scene_streaming(config, &ModuleBuildOptions, on_module)` 按模块构建，`dispose_module(id)`/`dispose_all_modules()` 做内存驱逐（`ModuleBuildOptions`/`ModuleBuildStats`）。没有与 `setFile` 等价的单文件增量入口。

### 4.9 生命周期与线程

Rust `Scene` 是 `Send + Sync`，但所有修改入口要 `&mut`；TS 是普通可变对象，无线程约束。Rust 的用法是"构建期可变、之后只读共享"。

### 4.10 AST

TS 可经 `ArkFile.getAST()` 拿到 `ohos-typescript` 的 AST 节点。Rust 的 AST 是 `FileAst { arena, root, text }`：`Scene::get_ast(file_id)`（需 `SceneOptions::save_ast_by_default` 或先 `set_ast`）、`Scene::parse_ast(file_id)`（按需重解析，默认可用）、`set_ast`/`clear_ast`。节点 API 在 `arkanalyzer::parser::ast`（`Arena::get`、`Node::node_field/nodes_field/str_field` 等）。默认不常驻 AST：photos（1801 文件）约 2.4M 个节点，常驻代价数百 MB。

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

> 合并 API 与 HomeGraph 两个驱动后的全局优先级见 [roadmap.md](../roadmap/roadmap.md) 第 3 节；本节只给 API 等价视角的排序。

已在 2026-12-19 补齐：`get_declaring_ark_file/class(&reg)`、`ArkMethod::get_cfg(&scene)`、`get_return_type(&reg)` / `get_type(&reg)`、`build_def_use_chains()`、`get_methods_with_name()` 家族、`is_anonymous_class()`、`is_public()`、`is_generics_method()`、IR 便捷读取（`get_parameter_refs` / `get_this_instance` / `get_return_values` / `get_return_stmt`）等；`Scene::get_file_by_sig`、`get_class_with_name`、`get_type` 也已存在。

同日第二批补齐：`ArkFile`/`ArkNamespace` 的 name/id 查找与顶层集合 helper、`get_source_text_by_full_position`、`get_import_info_by`/`get_export_info_by`、`get_view_tree(&scene)`（class/method）、`get_generics_types`/`get_real_types`、`get_alias_type_by_name`/`get_alias_type_map_ids`、`remove_predecessor_block_at`、`get_file_languages`/`has_main_method`/`get_entry_points`。

仍缺、按影响排序（2026-12-19 重核）：

1. **C++ 前端、ABC、ArkTS 1.2**：不属于当前纯 Rust 路径。`pass` 层已迁到 `arkanalyzer-core::pass`；TS `src/pass` 仍保留给现有 Vitest 与 native 镜像。
2. **通用数据流求解器**：只有到达定义入口，缺 `FlowGraph` / `TransferFunction` / `DataFlowProblem` / `Solution` / `MFPDataFlowSolver` 对应的可扩展框架。
3. **完整 `DummyMainCreater`**：`CallGraph::add_dummy_main` 只建虚拟根和入口边，不合成 dummy main 的方法体、局部变量与 CFG。
4. **模型编辑与校验的零散缺口**：`buildBody()`、`forEachMethod()`、`validate()`、`toString()`、`removeImportInfo()` / `removeExportInfo()` 等；部分可用替代入口，部分确实未提供。
5. **Rust API 稳定性与同名兼容层**：PTA/VFG/SSA/dataflow/模块入口多数不在 `api::*` + `prelude` 冻结面；Rust 不提供 TS 类层次/Printer 对象层的一比一兼容。

### ❌ 保留项（判定：不补）

上表剩下的 ❌ 是 TS 遗留/内部或设计取舍，不是遗漏：

- TS 遗留/旁路：`inferTypesOld`、`inferSimpleTypes`、`getVisibleValue`、`getExportType`（TS 端直接硬编码返回常量）、`matchMethodSignature`。
- 构建期内部：`setFile`/`addSdkArkFile`/`hasSdkFile`、`buildBody`（Rust 方法体只能由 builder 生成）、C++ 路径 `setCcjsonPath`/`setCppAstPath`（C++ 前端不在范围，决策 D2）。
- 无反向引用（T1 设计）：`getScene`/`getModuleScene`/`getArkModule`、`getDeclaringMethod`/`setDeclaringMethod`。
- Rust 没有缓存字段或没有该层 API：`validate()`（仅 `ArkMethod::validate`）、`toString()`（文本走 `dump_*`）、`clearAllReferences`（部分类型有）、`compactOccupiedMemory`（Scene/ArkFile/ArkClass 有，其余不补）、`getFileLanguages`（SceneConfig 层）、`getModuleName`（`ArkModule::get_module_name()` 已有）。
- 用迭代代替回调：`forEachMethod`/`forEachNestedMethodOf` → `get_methods(&reg, generated)`。

---

## 7. 维护方式

- TS 一侧的导出清单变更（`src/index.ts`）时，更新第 1、2 节。
- Rust 门面新增 `pub use` 或 core 新增公共 getter 时，更新第 3 节对应行。
- 该文只记录"现有能力"，不记录计划；路线图见 [roadmap.md](../roadmap/roadmap.md)，IR 级差异见 [roadmap-drift.md](../roadmap/roadmap-drift.md)。
