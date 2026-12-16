# `arkanalyzer-core`

路径：`rust/crates/arkanalyzer-core/src/`。

引擎。`scene` 是唯一存储根，模型、语句、CFG 用 id 指回这一份数据。门面再导出见 [arkanalyzer](arkanalyzer.md)。会改变行为的三层文件树见 [关键三层](#关键三层)。SDK 声明在 `assets/sdk/`，不在 `src/`。

下面每个二层模块分特性、自身架构、关键暴露接口。

<a id="scene"></a>

## 1. scene

路径：`scene.rs`。

### 1.1 特性

根对象。一次构建把项目文件和 SDK 声明放进同一个 `Scene`：parser 产出 AST，`model/builder` 写模型和 IR，`cfg_builder` 把 CFG 挂进 `cfgs`，然后 [inference](#inference) 做多轮推导。

`try_build_scene_from_project_dir` 在项目路径缺失时返回 `ArkError`；`build_scene_from_project_dir` 尽量继续。解析诊断记入 `parse_diagnostics`，不自动让构建失败。类名、方法名、类型别名索引在 `infer_types` 开始时重建，`remove_*` 之后作废。构建收尾释放 `stmt_to_block`，只保留起始块。

按模块构建时先 `build_scene_sdk_only`，再按拓扑序建文件，`dispose_modules` 为真则建完一个模块就释放。

### 1.2 架构

```text
Scene
  registry          类型、签名、模型表
  ir_arena          全部 Stmt / Value，一个 Scene 一个 arena
  cfgs              Vec<Cfg>，与 Scene 同寿命
  modules           ArkModule + module_dep_graph
  *_name_index      推断期索引，不进入公共可变契约
  parse_diagnostics / statistics
```

跨模块顺序见 [implementation-architecture.md](../implementation-architecture.md)。

### 1.3 关键接口

```rust
pub fn new() -> Self;
pub fn try_build_scene_from_project_dir(&mut self, config: &SceneConfig) -> Result<()>;
pub fn build_scene_from_project_dir(&mut self, config: &SceneConfig);
pub fn build_scene_sdk_only(&mut self, config: &SceneConfig);
pub fn build_scene_by_module(&mut self, config: &SceneConfig, options: &ModuleBuildOptions) -> Vec<ModuleBuildStats>;
pub fn infer_types(&mut self, times: u32);

pub fn get_file(&self, id: i32) -> Option<ArkFile>;
pub fn get_file_by_sig(&self, sig: &FileSignature) -> Option<ArkFile>;
pub fn get_file_by_path(&self, path: &str) -> Option<ArkFile>;
pub fn get_file_by_name(&self, name: &str) -> Option<ArkFile>;
pub fn get_files(&self) -> Vec<ArkFile>;
pub fn get_sdk_files(&self) -> Vec<ArkFile>;
pub fn get_class(&self, id: i32) -> Option<ArkClass>;
pub fn get_class_with_name(&self, name: &str) -> Option<ArkClass>;
pub fn get_method(&self, id: u32) -> Option<ArkMethod>;
pub fn get_method_with_name(&self, name: &str) -> Option<ArkMethod>;
pub fn get_static_method_with_name(&self, name: &str) -> Option<ArkMethod>;
pub fn get_namespace_with_name(&self, name: &str) -> Option<ArkNamespace>;
pub fn get_type(&self, type_id: impl Into<TypeId>) -> Option<TypeData>;

pub fn remove_file(&mut self, file_sig_id: i32) -> bool;
pub fn remove_class(&mut self, class_sig_id: i32) -> bool;
pub fn remove_method(&mut self, method_sig_id: u32) -> bool;
pub fn remove_field(&mut self, field_sig_id: i32) -> bool;
pub fn compact_occupied_memory(&mut self);
pub fn clear(&mut self);

pub fn dispose_module(&mut self, module_id: i32) -> usize;
pub fn dispose_all_modules(&mut self) -> usize;
pub fn statistics_report(&self) -> Option<String>;
```

`ModuleBuildOptions { dispose_modules: bool }`。`ModuleBuildStats` 含 `module_id`、`module_name`、`files_built`、`files_disposed`。

<a id="config"></a>

## 2. config

路径：`config.rs`。

### 2.1 特性

一次构建的输入：项目目录、SDK、包含目录、语言和开关。`SceneConfig::new(None)` 使用工程默认，不是 `SceneOptions::default()`。工程默认打开 built-in、方法体构建，扩展名含 `.ets` / `.ts` / `.js` / `.d.ets` / `.d.ts`，并忽略 `node_modules`、`build`、hvigor 包装文件。源码默认不常驻。

C++ 的 `ccjson` 与语言分派还不在这里。扩展名可以标成 `CXX`，构建仍走 ArkTS parser。见 [cpp-frontend-integration.md](../cpp-frontend-integration.md)。

### 2.2 架构

```text
SceneConfig
  target_project_* / project_files / include_dirs
  sdks_obj: Vec<Sdk { name, path, module_name }>
  options: SceneOptions
JSON 字段 supportFileExts、ignoreFileNames、enableJSDoc、enableStatistics 等
  → merge_options_from_json
  → build_config 扫描文件
```

### 2.3 关键接口

```rust
pub struct Sdk { pub name: String, pub path: String, pub module_name: String }
pub struct SceneOptions { /* 注释、统计、源码常驻、built-in、方法体、tsconfig */ }
pub struct SceneConfig { pub options: SceneOptions, /* 项目与 SDK */ }

impl SceneConfig {
    pub fn new(options: Option<&Value>) -> Self;
    pub fn build_from_project_dir(&mut self, target_project_directory: &str, include_dirs: &[String]);
    pub fn build_config(&mut self, name: &str, dir: &str, sdks: Vec<Sdk>, full_file_path: Option<&[String]>);
    pub fn try_build_from_json(&mut self, config_json_path: &str) -> Result<()>;
    pub fn build_from_json(&mut self, config_json_path: &str);
    pub fn get_project_files(&self) -> &[String];
    pub fn get_target_project_directory(&self) -> &str;
}
pub fn build_scene_config_from_project(project: &str, ohos_sdk_home: Option<&str>, options: Option<&Value>) -> SceneConfig;
```

`try_build_from_json` 在文件缺失、JSON 非法或没有 `targetProjectDirectory` 时返回 `ArkError`。`build_from_json` 丢掉这个错误。

<a id="module_builder"></a>

## 3. module_builder

路径：`module_builder.rs`。

### 3.1 特性

从 Harmony 工程的 `build-profile.json5` 与 `oh-package.json5` 发现模块，并连接模块依赖。JSON5 解析用 [json5](#json5)。模块对象存在 `Scene.modules`。按模块构建和 `dispose_module` 的编排在 [scene](#scene)。

### 3.2 架构

```text
discover_project_modules → Vec<ArkModule>
build_module_dep_graph   → ModuleDepGraph
link_module_dependencies → dependencies / devDependencies / dynamic
```

依赖图类型在 [graph](#graph) 的 `module_dep_graph`。

### 3.3 关键接口

```rust
pub fn normalize_path(input: &Path) -> String;
pub fn discover_project_modules(project_dir: &Path) -> Vec<ArkModule>;
pub fn build_module_dep_graph(project_dir: &Path) -> ModuleDepGraph;
pub fn link_module_dependencies(graph: &mut ModuleDepGraph);
```

<a id="model"></a>

## 4. model

路径：`model/`。

### 4.1 特性

建好之后的 ArkTS 对象：文件、类、方法、字段、命名空间、模块、导入导出、签名与元数据。名字和类型 id 通过 `Registry` 解析，模型本身不复制字符串表。声明者反查（`get_declaring_ark_file` 等）也读 registry 里的关系。AST 到这些对象的写入在 [builder](#builder)。

源码默认懒读：`ArkFile::load_code` 从磁盘重读；行表仍保留，位置切片可用。

### 4.2 架构

文件树见 [关键三层](#关键三层) 的 `model/`。运行时关系：

```text
ArkFile → 顶层类 / 命名空间 / import / export，源码与行表
ArkClass → 方法与字段 id、继承、装饰器
ArkMethod → 参数、ArkBody、CFG id
ArkBody → local 名到 value id，只持有 CFG id
ArkField → 类型 id、初始化语句 id
```

### 4.3 关键接口

```rust
impl ArkFile {
    pub fn get_name(&self, reg: &Registry) -> String;
    pub fn get_code(&self) -> Option<&str>;
    pub fn load_code(&self) -> Option<String>;
    pub fn get_line_starts(&self) -> Option<&[u32]>;
    pub fn get_classes(&self, reg: &Registry) -> Vec<ArkClass>;
    pub fn get_default_class(&self, reg: &Registry) -> Option<ArkClass>;
    pub fn is_project_file(&self) -> bool;
    pub fn get_import_infos(&self) -> Vec<ImportInfo>;
    pub fn get_export_infos(&self) -> Vec<ExportInfo>;
}
impl ArkClass {
    pub fn get_methods(&self, reg: &Registry, generated: bool) -> Vec<ArkMethod>;
    pub fn get_fields(&self, reg: &Registry) -> Vec<ArkField>;
    pub fn get_method_with_name(&self, reg: &Registry, name: &str) -> Option<ArkMethod>;
    pub fn get_super_class_name(&self) -> String;
    pub fn has_component_decorator(&self) -> bool;
    pub fn get_comments(&self) -> Vec<CommentItem>;
    pub fn get_jsdoc(&self) -> Vec<JsDocBlock>;
}
impl ArkMethod {
    pub fn get_cfg<'a>(&self, scene: &'a Scene) -> Option<&'a Cfg>;
    pub fn get_body(&self) -> Option<&ArkBody>;
    pub fn get_parameters(&self, reg: &Registry) -> Vec<MethodParameter>;
    pub fn get_code(&self, reg: &Registry) -> Option<String>;
    pub fn is_static(&self) -> bool;
}
impl ArkBody {
    pub fn get_cfg(&self) -> Option<u32>;
    pub fn get_locals(&self) -> &IndexMap<String, u32>;
}
```

`ArkField` 还有 `get_type_id`、`get_initializer`、`get_question_token`、`get_exclamation_token`。签名类型见 [arkanalyzer 的 signature](arkanalyzer.md#signature)。

<a id="builder"></a>

## 5. builder

路径：`model/builder/`。

### 5.1 特性

把 parser 的 AST 写成 [model](#model)。每个构建器写回 `Scene` 的 registry 与 IR arena，不单独持有存储。方法体里的值与语句变换在 [common](#common) 的 transformer。控制流交给 [graph](#graph) 的 `cfg_builder`。

### 5.2 架构

```text
ark_file_builder      文件：导入、导出、命名空间、类
ark_class_builder     类、继承、装饰器
ark_method_builder    方法声明；method_builder 做嵌套接线
body_builder          方法体 IR
ts_node2_type         AST 类型节点 → TypeId
metadata_builder      leading / trailing 注释与 JSDoc
```

其余文件对应字段、导入、导出、签名。完整列表在 [关键三层](#关键三层) 的 `model/` 与 `model/builder/`。

### 5.3 关键接口

构建器函数不通过门面导出。core 内部入口是 `build_ark_file`，以及各类 `build_*`。对外看到的是写完之后的 `ArkFile` / `ArkClass` / `ArkMethod`。

<a id="base"></a>

## 6. base

路径：`base/`。

### 6.1 特性

与具体工程无关的基元：IR、类型、位置、常量、装饰器、陷阱、运算符、def-use，以及 id newtype。一个 Scene 一个 `IrArena`。正式类型 id 从 1 起，临时 id 在 `1 << 30` 之上。newtype 不实现 `Deref`。

### 6.2 架构

文件树见 [关键三层](#关键三层) 的 `base/` 与 `common/`。`ir.rs` 是 arena，`type.rs` 是 `TypeData`，`ids.rs` 是 `TypeId` / `StmtId` / `ValueId` / `BlockId` / `FileId` / `ClassId` / `MethodId` / `FieldId` / `NamespaceId`。布局决策见 [layout-decisions.md](../layout-decisions.md)。

### 6.3 关键接口

```rust
pub struct IrArena;
impl IrArena {
    pub fn add_value(&mut self, v: ValueData) -> ValueId;
    pub fn add_stmt(&mut self, kind: StmtKind) -> StmtId;
}
pub enum ValueData { /* Local, Invoke, Binop, FieldRef, … */ }
pub enum StmtKind { /* Assign, Invoke, If, Return, … */ }
pub enum TypeData { Any, Unknown, Boolean, Number, String, /* Class, Union, … */ }
pub fn type_to_string(reg: &Registry, type_id: u32) -> String;
```

`Cfg::build_def_use_chains` 按需使用 `def_use_chain`，不在每次构建时自动跑。

<a id="common"></a>

## 7. common

路径：`common/`。

### 7.1 特性

挂在 `Scene.registry` 上的名字表、类型与签名规范化，以及 AST/IR 变换。不单独对外承诺稳定 API。类名、方法名、别名索引的重建在 [scene](#scene)，多轮编排在 [inference](#inference)。

### 7.2 架构

```text
Registry
  类型表、模型表、SDK 全局
  type / signature / temp_signature canonicalizer
value_transformer   AST 表达式 → ValueData
ir_transformer      语句形态
type_inference / sdk_inference   推导原语
build_counters      构建期计数，结束时并入 statistics
```

### 7.3 关键接口

`Registry` 由 `Scene.registry` 公开持有。业务代码通过 `Scene::get_type` 和模型的 `get_signature` 使用它，不直接操作 canonicalizer。判断临时类型只走 `is_unclear` / `is_formal` / `is_temp`。

<a id="graph"></a>

## 8. graph

路径：`graph/`。

### 8.1 特性

Scene 上的图：CFG、支配、CHA 调用图、RTA、VFG 首片、ViewTree、模块与文件依赖。指针分析在 [pta](#pta)。CFG 向量存在 `Scene.cfgs`。DOT / JSON 打印在 [save](#save)。门面再导出见 [arkanalyzer 的 callgraph](arkanalyzer.md#callgraph)。

### 8.2 架构

`cfg_builder` 从方法体 IR 建 if / loop / switch / try。`call_graph` 是 CHA。`rta` 在 CHA 上按已实例化类裁边。`vfg` 仍是首片。文件树见 [关键三层](#关键三层) 的 `graph/` 与 `graph/pta/`。

### 8.3 关键接口

```rust
impl Cfg {
    pub fn get_starting_block(&self) -> Option<BlockId>;
    pub fn cache_starting_block(&mut self);
    pub fn rebuild_stmt_maps(&mut self);
    pub fn build_def_use_chains(&mut self, arena: &IrArena, reg: &mut Registry);
}
pub fn build_call_graph(scene: &Scene) -> CallGraph;
impl CallGraph {
    pub fn get_callees(&self, caller: i32) -> Vec<&CallSite>;
    pub fn get_callers(&self, callee: i32) -> Vec<&CallSite>;
    pub fn detect_reachable(&self, from: i32, to: i32) -> bool;
    pub fn stats(&self) -> CallGraphStats;
    pub fn dump_dot(&self) -> String;
    pub fn dump_json(&self) -> String;
}
pub fn build_rta_call_graph(scene: &Scene, options: &RtaOptions) -> CallGraph;
pub fn analyze_rta(scene: &Scene, static_graph: &CallGraph, options: &RtaOptions) -> RtaOutcome;
pub fn pick_entries(scene: &Scene) -> Vec<i32>;
```

`RtaOptions::whole_project()` 与 `from_entries(entries)`。`CallEdgeKind` 是调用边种类。

<a id="pta"></a>

## 9. pta

路径：`graph/pta/`。

### 9.1 特性

指针分析，从 TS `src/callgraph/pointerAnalysis/` 移植。`this` 在 Rust 里按 `ThisRef` 建模，和 TS 把 this 映射到 PagNode 的计数口径不同。列式快照经 [save](#save) 以 CSR（`points_to.offsets` / `nodes`）导出。CLI 入口见 [cli 的 pta](cli.md#pta)。

没有进程级单例。`PointerAnalysisConfig::create` 返回拥有的配置。

### 9.2 架构

```text
pag_builder → Pag
pointer_analysis::solve  工作列表，处理 addr / copy / this
glue       接到 Scene 的 IR 与调用图
context    callsite / obj / func，k 限
pts_ds     points-to 集合
```

### 9.3 关键接口

```rust
pub enum ContextType { CallSite, Obj, Func }
pub enum PtaAnalysisScale { WholeProgram, MethodLevel }
impl PointerAnalysisConfig {
    pub fn create(k_limit: usize, output_directory: impl Into<PathBuf>) -> Result<Self, PtaConfigError>;
}
pub fn pointer_analysis_for_method(scene: &Scene, cg: &CallGraph, method_sig_id: i32, config: &PointerAnalysisConfig) -> Option<MethodAnalysis>;
pub fn pointer_analysis_for_whole_project(scene: &Scene, cg: &CallGraph, config: &PointerAnalysisConfig) -> Option<WholeProjectAnalysis>;
impl PointerAnalysis {
    pub fn solve(&mut self);
}
```

<a id="inference"></a>

## 10. inference

路径：`inference.rs`。

### 10.1 特性

`infer_types(scene, times)` 的编排。轮次夹在 1 到 5。开始时重建类名、方法名、类型别名索引，然后 hydrate 调用签名，每一轮做 class 推导并解析 `new`。其余解析 pass 按阶段记入 `statistics`。

具体规则在 [common](#common) 的 `type_inference`、`sdk_inference` 与两个 transformer。和 TS 逐 IR 对齐的缺口以 [m1-parity-gaps.md](../m1-parity-gaps.md) 为准。

### 10.2 架构

这个模块是一个文件。三层是内部阶段，不是子目录：重建索引 → `infer:hydrate` → 每轮 `infer:class` 与 `new`。

### 10.3 关键接口

```rust
pub fn infer_types(scene: &mut Scene, times: u32);
```

调用方使用 `Scene::infer_types`，它转到这个函数。

<a id="dataflow"></a>

## 11. dataflow

路径：`dataflow/`。

### 11.1 特性

数据流分析的首片，目前只有到达定义。不在每次 Scene 构建时自动跑。通用求解器还没有从 TS 的 `GenericDataFlow` 整段迁完。

### 11.2 架构

`reaching_def.rs` 读 [base](#base) 的 def-use 和 [graph](#graph) 的 `Cfg`，产出每条语句的到达定义集合。前置可以是 `Cfg::build_def_use_chains`。

### 11.3 关键接口

```rust
pub struct ReachingDefResult;
pub fn compute_reaching_definitions(arena: &IrArena, registry: &Registry, cfg: &Cfg) -> ReachingDefResult;
```

<a id="transform"></a>

## 12. transform

路径：`transform/`。

### 12.1 特性

SSA 的定义侧 phi 插入。读侧重命名还没有做完。它改写 [base](#base) 里的语句和 [graph](#graph) 的块，不另建一套 Scene。

### 12.2 架构

`ssa.rs` 在已有 CFG 上插入 phi。源码回写还不能打印这些 phi，见 [save](#save)。

### 12.3 关键接口

```rust
pub struct SsaResult;
pub fn transform_to_ssa(cfg: &mut Cfg, arena: &mut IrArena) -> SsaResult;
```

<a id="save"></a>

## 13. save

路径：`save/`。

### 13.1 特性

所有文本、图和快照输出。热路径一次生成整段结果。门面的 `DumpFormat` 在 [arkanalyzer 的 save](arkanalyzer.md#save) 选择实现。源码回写覆盖声明层以及 if / else、while / for、try / catch / finally、switch；Phi 还没有回写。

### 13.2 架构

```text
mod.rs            dump_file_to_ir、dump_file_to_dot
json.rs           与 TS JsonPrinter 对齐
source_printer    源码回写
graph_printer     文件依赖、模块依赖 DOT
view_tree_printer ViewTree 的 DOT 与 JSON
snapshot.rs       列式快照与增量
binary.rs         ARKB：魔数 + 版本 1，decode 可还原成 JSON 值
```

协议字段见 [napi-protocol.md](../napi-protocol.md)。

### 13.3 关键接口

```rust
pub fn dump_file_to_ir(scene: &mut Scene, file: &ArkFile) -> String;
pub fn dump_file_to_dot(scene: &mut Scene, file: &ArkFile) -> String;
pub fn dump_file_to_json(scene: &mut Scene, file: &ArkFile) -> String;
pub fn dump_scene_to_json(scene: &mut Scene) -> String;
pub fn dump_scene_snapshot(scene: &Scene, include_sdk: bool) -> String;
pub fn dump_scene_snapshot_binary(...) -> Vec<u8>;
```

文件、类、方法、命名空间、模块、调用图、PTA 各有 JSON 与 `ARKB` 一对函数，名字是 `dump_*_snapshot` 与 `dump_*_snapshot_binary`。增量是 `scene_snapshot_delta_value` / `scene_snapshot_delta_binary`。

<a id="sdk"></a>

## 14. sdk

路径：`sdk.rs`、`sdk_assets.rs`。声明文件在 `assets/sdk/`。

### 14.1 特性

构建开始时加载 SDK 的 `lib.es*.d.ts`，放进同一个 `Scene`，用 registry 与项目文件分开索引。资产随 core crate 打包，`include_str!` 和 `cargo package` 都能带上。是否把 SDK 文件算进查询结果，由调用方的 `include_sdk` 决定。

### 14.2 架构

`es_version_entry` 选入口声明，`fetch_built_in_files` 展开引用到的 `lib.*.d.ts`。`load_global_api` 把全局 API 放进 registry。类型解析规则在 [common](#common) 的 `sdk_inference`。

### 14.3 关键接口

```rust
pub fn fetch_built_in_files() -> Vec<(String, &'static str)>;
pub fn fetch_built_in_files_with_entry(entry: &str) -> Vec<(String, &'static str)>;
pub fn load_global_api(reg: &mut Registry, ark_file: &ArkFile);
pub fn get_sdk_global(reg: &Registry, name: &str) -> Option<SdkGlobal>;
pub fn get_lib_file(name: &str) -> Option<&'static str>;
```

<a id="statistics"></a>

## 15. statistics

路径：`statistics.rs`。

### 15.1 特性

`SceneOptions.enable_statistics` 打开后，`Scene.statistics` 记录 `builder`、`builderSdk`、`builderFiles`、`builderBodies`、`inferTypes`，以及推断内部阶段的耗时与 RSS。签名快照分 `post-build` 与 `post-infer`。未打开时 `statistics_report()` 返回 `None`。V8 heap 两列保持 0，因为这条路径不读 Node 堆。

### 15.2 架构

阶段计时在 `StageStatistics`。构建期细计数来自 [common](#common) 的 `build_counters`，构建结束时折成毫秒并入报告。`capture_memory` 读进程 RSS。

### 15.3 关键接口

```rust
impl Scene {
    pub fn statistics_report(&self) -> Option<String>;
}
pub fn capture_memory() -> MemorySnapshot;
```

<a id="json5"></a>

## 16. json5

路径：`json5.rs`。

### 16.1 特性

解析 Harmony 工程里的 JSON5（`build-profile.json5`、`oh-package.json5`）。不参与 ArkTS 源码解析。调用方是 [module_builder](#module_builder)。

### 16.2 架构

单函数，返回 `serde_json::Value`。注释和尾逗号在这里吃掉，后面的模块发现只看 JSON 值。

### 16.3 关键接口

```rust
pub fn parse_json5(text: &str) -> Value;
```

<a id="utils"></a>

## 17. utils

路径：`utils/`。

### 17.1 特性

引擎内部工具，不通过门面导出。TS 侧仍保留自己的 `IntMap`、`Logger` 等。`.c` / `.cpp` 等由 `file_utils` 标为 `CXX`，但 Scene 尚未按语言分派。业务代码不手写临时 id 的位运算，走 `type_utils`。

### 17.2 架构

| 文件 | 职责 |
|---|---|
| `file_utils.rs` | 扩展名与语言 |
| `get_all_files.rs` | 收集工程文件 |
| `path_transfer.rs` | 路径变换 |
| `type_utils.rs` | `is_unclear` 等 |
| `canonicalizer.rs` | 通用规范化 |
| `int_map.rs` / `packed_sparse_map.rs` / `sparse_bit_vector.rs` | 稀疏映射与位集，PTA 使用 |
| `hash_utils.rs` | 哈希 |

### 17.3 关键接口

这些函数只在 core 内部使用。对外判断类型走 `Scene::get_type` 与 `type_to_string`。文件收集由 `SceneConfig::build_from_project_dir` 调用 `get_all_files`。

<a id="error"></a>

## 18. error

路径：`error.rs`。

### 18.1 特性

引擎的 `ArkError` 与 `Result`。门面原样再导出，见 [arkanalyzer 的 error](arkanalyzer.md#error)。配置错误和项目路径不存在从 `Scene::try_build_*` 传出。解析诊断先记在 `Scene.parse_diagnostics`。napi 再收成带 `code` 的 JS 错误，见 [napi 的 error](napi.md#error)。

### 18.2 架构

一个枚举加类型别名。没有错误码字段；稳定 code 在 napi 层映射。

### 18.3 关键接口

```rust
pub enum ArkError {
    Config(String),
    Io(String),
    Parse(String),
    Unsupported(String),
    InvalidHandle(String),
    Internal(String),
}
pub type Result<T> = std::result::Result<T, ArkError>;
```


<a id="内存布局"></a>

## 19. 内存布局

路径：决策全文在 [layout-decisions.md](../layout-decisions.md)。方案空间（S1–S8，含 SoA / CSR / 字符串驻留）在 [memory-optimization-rust-vs-ts.md](../memory-optimization-rust-vs-ts.md)。这里写引擎当前采用的布局，以及尚未落地的那几项要长成什么样、什么条件下才做。

### 19.1 特性

当前瓶颈是查表和解析，不是把结构体拆成列。`viewtree`（304 文件）端到端约 1.76 s，峰值 RSS 约 33 MB，其中 SDK 占大头。源码默认懒读后，`scene` RSS 下降约 13%，`viewtree` 下降约 10%。因此热数据保持数组套结构体（AoS）。SoA、全局字符串驻留、方法级 Arena 都先不做。

已经落地的是：一个 Scene 一块 Arena、两段 TypeId、id newtype、构建期临时索引用完即弃、模块驱逐代替拆 Arena。PTA 的列式快照在出边界时打成 CSR，IR 本体不是 CSR。

### 19.2 架构

一块 `Scene` 里的常驻数据：

```text
Scene
├── registry                 类型表、签名表、模型表。名字是 String，不进全局 interner
├── ir_arena                 AoS：Vec<ValueData> 与 Vec<Stmt>
│     values[i]              一条值的全部字段紧挨着放
│     stmts[i]               Stmt { common, kind }，kind 里嵌操作数
├── cfgs: Vec<Cfg>           与 Scene 同寿命。块是 Vec<BasicBlock>
│     收尾释放 stmt_to_block、block_remap，只留起始块
├── modules                  模块列表。增量用 dispose_module，不拆 arena
└── *_index                  推断期 HashMap。infer_types 开始时重建，remove_* 后作废
```

语句和值用下标当 id。`StmtId` / `ValueId` / `TypeId` 等是 newtype，只提供 `new` / `get` / `From` / `Into`，不实现 `Deref`。公共方法里仍有裸 `u32` / `i32`，等 API 冻结再换。正式类型 id 从 1 起；临时 id = `TEMP_TYPE_BASE + idx`，`TEMP_TYPE_BASE = 1 << 30`。判断只走 `is_unclear` / `is_formal` / `is_temp`。

SoA 若以后做，只拆 `stmts`，`values` 仍是 AoS：

```text
现在（AoS）                    触发后（只拆语句）
stmts: Vec<Stmt>              stmt_kind:  Vec<StmtKind>
  [i] = { pos, kind{op,…} }   stmt_op1:   Vec<u32>
                              stmt_op2:   Vec<u32>
                              stmt_extra: Vec<…>
values: Vec<ValueData>        values 保持 AoS
```

变长邻接用 CSR 的地方只有出边界的 PTA 快照，不是 IR：

```text
points_to.offsets[i] .. offsets[i+1]   第 i 个指针节点的目标区间
points_to.nodes[range]                  这些目标的 id
```

求解过程里的 points-to 集合仍是稀疏位集（`sparse_bit_vector`），不把 PAG 改成列式。

| 方案 | 现在 | 以后怎么做 |
|---|---|---|
| S1 Arena | 每 Scene 一个 `IrArena` 加一份 `cfgs`。`clear` 整块重建 | 不拆成方法级或文件级 Arena。跨方法的签名、值、类型都是全局 id |
| S2 SoA | 不做 | `infer:class` 或构建阶段有超过一半时间在顺序扫 `stmts`，或万级工程里布局本身超过峰值 RSS 的 40%，再拆 `stmts` 的 `kind` / `op1` / `op2` / `extra` |
| S3 CSR | 仅 PTA 快照的 `offsets` + `nodes` | IR 的后继、def-use 仍是块上的 `Vec`。没有 profile 证据不把调用图改成 CSR |
| S4 字符串 | 源码懒读。名字是普通 `String` | 字符串分配超过 15% 再做 per-Scene interner 和 `Symbol(u32)`，只放在 `IrArena` / `Cfg` 内部，公共 API 仍是 `&str` / `String`。不做跨 Scene 的全局表 |
| S5 两段 TypeId | 已采用 | temp 段里区分方法和类的规则不变 |
| S6 驱逐 | `dispose_module` 按模块丢掉文件 | 不按代拆 Arena |
| S7 并行 | 每个 worker 自己一份 Scene | 不共享 arena，也不共享 handle |
| S8 批量边界 | 快照和 dump 一次返回整段 | 不把每条语句拆成一次调用 |

明确不做：全局字符串 interner、方法级或文件级 Arena、现在就把全部裸 id 换成 newtype、没有 profiling 证据时上 SoA / CSR 或给热结构加 `#[repr(C)]`。

### 19.3 关键接口

布局不另暴露一套 API。调用方仍用这些入口碰到底层存储：

```rust
Scene::get_type(id) -> Option<TypeData>          // 接受 u32 或 TypeId
TypeId::is_formal / is_temp / is_unclear
Cfg::rebuild_stmt_maps()                         // 恢复按语句找块；构建期的映射已释放
Cfg::build_def_use_chains(arena, registry)       // 按需，不在每次构建里跑
Scene::dispose_module(module_id) -> usize
Scene::compact_occupied_memory()
Scene::clear()
dump_pta_snapshot(...)                           // CSR：points_to.offsets / nodes
```

每改一阶段都要复跑 `cargo xtask check-all` 和 `cargo xtask parity`，IR 文本不得变化。

<a id="关键三层"></a>

## 20. 关键三层

从 [architecture.md](../architecture.md) 第 8 节移来。二层总图仍在该文。这里只展开会改变行为的目录。上面各节是模块说明；napi 与 parser 的三层分工写在本节末尾，模块正文见 [napi.md](napi.md)、[parser.md](parser.md)。

### 20.1 `model/` 与 `model/builder/`

`model/` 是建好之后的对象，`builder/` 负责从 AST 写进 Scene。

```text
model/
├── ark_file.rs            # 语言、源码懒读
├── ark_class.rs           # 继承、方法与字段索引
├── ark_method.rs          # 参数、方法体、get_cfg
├── ark_field.rs
├── ark_namespace.rs
├── ark_body.rs            # 只持有 CFG id
├── ark_module.rs
├── ark_import.rs
├── ark_export.rs
├── ark_signature.rs
├── ark_base_model.rs
├── ark_metadata.rs        # 注释与 JSDoc
└── builder/
    ├── ark_file_builder.rs
    ├── ark_class_builder.rs
    ├── ark_method_builder.rs
    ├── method_builder.rs
    ├── ark_field_builder.rs
    ├── ark_namespace_builder.rs
    ├── ark_import_builder.rs
    ├── ark_export_builder.rs
    ├── ark_signature_builder.rs
    ├── body_builder.rs          # 方法体 IR，交给 cfg_builder
    ├── metadata_builder.rs
    ├── ts_node2_type.rs         # AST 类型节点 → TypeId
    └── builder_utils.rs
```

名字和类型不复制在模型上，解析时读 `common/registry`。

### 20.2 `base/` 与 `common/`

`base` 是与工程无关的数据。`common` 是挂在 `Scene.registry` 上的表和变换。

```text
base/
├── ir.rs                  # IrArena、Stmt、ValueData
├── type.rs                # TypeData；正式 id 从 1，临时 id 在 1<<30 之上
├── ids.rs                 # TypeId / StmtId / … newtype，不实现 Deref
├── position.rs
├── def_use_chain.rs
├── constant.rs
├── decorator.rs
├── trap.rs
└── operators.rs

common/
├── registry.rs                  # 类型表、模型表、canonicalizer
├── type_canonicalizer.rs
├── signature_canonicalizer.rs
├── temp_signature_canonicalizer.rs
├── type_inference.rs
├── sdk_inference.rs
├── value_transformer.rs         # 表达式 → ValueData
├── ir_transformer.rs
├── build_counters.rs
├── consts.rs
└── ts_const.rs
```

一个 Scene 一个 `IrArena`。判断临时类型只走 `is_unclear` / `is_formal` / `is_temp`。

### 20.3 `graph/` 与 `graph/pta/`

CFG 和调用图直接放在 `graph/`。指针分析单独成 `pta/`，因为它有自己的 PAG 和求解循环。

```text
graph/
├── cfg.rs                 # 起始块缓存；rebuild_stmt_maps 恢复按语句查询
├── cfg_builder.rs         # if / loop / switch / try
├── dominance.rs
├── call_graph.rs          # CHA
├── rta.rs
├── vfg.rs                 # 首片
├── view_tree.rs
├── view_tree_builder.rs
├── ets_component.rs
├── module_dep_graph.rs
├── depends_graph.rs
└── pta/
    ├── pag.rs
    ├── pag_builder.rs
    ├── pointer_analysis.rs
    ├── pts_ds.rs
    ├── context.rs
    ├── config.rs
    ├── ir_adapter.rs
    ├── glue.rs
    ├── plugins.rs
    ├── report.rs
    └── stat.rs
```

`Cfg` 存在 `Scene.cfgs`。PTA 的列式结果由 `save/snapshot` 打成 CSR，不在 `pta/` 里做 napi。

### 20.4 `inference.rs` 的阶段

这个模块是一个文件，三层是它内部的阶段，不是子目录。

1. 重建类名、方法名、类型别名索引。
2. `infer:hydrate`：补齐调用签名。
3. 每一轮（1 到 5）：`infer:class`，再解析 `new` 表达式。

具体规则在 `common` 的 `type_inference`、`sdk_inference` 和两个 transformer。

### 20.5 `save/`

输出全部在这里一次生成。

```text
save/
├── mod.rs                 # text IR、CFG DOT
├── json.rs                # 与 TS JsonPrinter 对齐
├── source_printer.rs      # 声明层与 if / loop / try / switch；Phi 尚未回写
├── graph_printer.rs       # 文件依赖、模块依赖 DOT
├── view_tree_printer.rs
├── snapshot.rs            # 场景 / 文件 / 类 / 调用图 / PTA 列式快照
└── binary.rs              # ARKB：魔数 + 版本 1
```

### 20.6 `napi/api/` 与 `convert/`

`api/` 每个文件对应一种 handle。重活集中在 `api/scene.rs`：构建、推导、快照、调用图、PTA、ViewTree、模块驱逐。`file` / `class` / `method` / `field` / `namespace` / `body` / `cfg` / `ir` / `types` 按 id 读 Scene，不重建 IR。

`convert/` 只产生小 DTO。类型过边界是 `type_id + kind`，TS 工厂再恢复成 `ClassType` 等。

### 20.7 parser 的三层分工

`scanner_tables.rs` 与 `character_codes.rs` 侍候 `scanner`。`factory.rs` 与 `for_each_child.rs` 侍候 `ast`。`syntax_kind` 与各类 flags 是枚举，没有 Scene。`serialize.rs` 给黄金对比用，源码回写不在 parser，在 `save/source_printer.rs`。
