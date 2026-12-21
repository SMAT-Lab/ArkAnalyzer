# `arkanalyzer`

路径：`rust/crates/arkanalyzer/src/`。

对外唯一承诺稳定的 Rust crate。`api/` 按领域再导出 [core](core.md)，不写分析。`lib.rs` 把这些符号再提到 crate 根，并额外 `pub use` 了 core 的 `base`、`graph`、`model`、`save` 以及 `arkanalyzer_parser`（对外名 `parser`）。后一条还没封上，见 [architecture/README.md](../architecture/README.md) 的偏差。设计约束见 [第 1 节](#api-constraints)。

<a id="api-constraints"></a>

## 1. Rust API 设计约束

当前版本 `0.1.0-beta.3`，还在 beta。2.1.0（M5）冻结之前，已有签名仍可能调整。规则来自 [architecture/README.md](../architecture/README.md)、[ts-migration-guide.md](../api/ts-migration-guide.md) 和 [layout-and-ids.md](../memory/layout-and-ids.md)。逐项签名见 [api-reference.md](../api/api-reference.md)。

### 1.1 谁可以依赖

Rust 用户只依赖 `arkanalyzer`。`arkanalyzer-core`、`arkanalyzer-parser` 是引擎，可以发布，文档标明 internal，不承诺稳定公共 API。napi 与 CLI 都从本 crate 进入，不绕过门面调用 core 的分析。

新的稳定符号从 `api/` 再导出到 crate 根。`lib.rs` 里现有的 `base`、`graph`、`model`、`save`、`parser` 再导出是未封上的偏差，不再扩大。构建器（`build_ark_file` 等）、`IntMap` 一类工具不进入门面。`prelude` 只收高频入口，不含调用图、PTA、快照二进制和 `parser`。

`#![warn(missing_docs)]` 盖在 crate 根上。`cargo xtask doc` 只构建本 crate。

### 1.2 门面做什么

`api/` 再导出类型，或写薄的选择与拼装（`DumpFormat`、`dump_file`、`cha_call_graph`）。分析、规范化、CFG 构建留在 core。`Scene` 是唯一存储根：一个 `IrArena`、一份 `cfgs`、一份 `Registry`。模型上存 id，不各自持有语句或类型表。

大结果一次返回。`dump_*` 给出整段 `String` 或 `Vec<u8>`，由调用方决定是否落盘。不提供按语句往返的打印入口。

还没有的能力返回 `ArkError::Unsupported`。公开入口对预期失败返回 `Result`，不用 panic 表示配置错误、IO 错误或未实现。

### 1.3 命名

类型名与 TS 相同：`Scene`、`ArkFile`、`Cfg`。方法名由 TS 名机械变成 snake_case，`ID` 写成 `_id`：`getFileSigID` → `get_file_sig_id`，`buildSceneFromProjectDir` → `build_scene_from_project_dir`。动词和词序保持不变。布尔方法保留 `is_` / `has_`。

TS 的重载拆成两个名字，例如 `get_file(id)` 与 `get_file_by_sig`。新增方法加上 `#[doc(alias = "<TS 名>")]`，让 rustdoc 能用旧名字搜到。改掉已有签名时保留旧名并标 `#[deprecated]`，同时改 [api-reference.md](../api/api-reference.md) 和 [ts-vs-rust-api.md](../api/ts-vs-rust-api.md)。

### 1.4 参数与返回值

| 情况 | 约束 |
|---|---|
| 模型互相指向 | 存 id，用 `Scene::get_file` / `get_class` / `get_method` 回查 |
| 查询一组模型 | 返回拥有的克隆（`Vec<ArkMethod>` 等）。canonicalizer 里的对象不借成长期 `&` |
| 把 id 变成名字或签名字符串 | 多一个 `&Registry`，调用方传 `&scene.registry` |
| TS 的 `null` / `undefined` | `Option`。新 API 不用 `-1` 表示缺失 |
| 配置、IO、解析、不支持 | `Result<T, ArkError>` |
| 会改写 Scene 或在 registry 里登记类型 | `&mut Scene`。`infer_types` 和这类 `dump_*` 都属于这里 |
| 只读渲染、不登记新类型 | `&Scene` 或 `&Registry` |
| 对外可见的集合顺序 | 用 `IndexMap` / `IndexSet`，保持插入序 |

`build_scene_from_project_dir` 在单文件失败时尽量继续。`try_build_scene_from_project_dir` 把项目路径和配置错误返回给调用方。解析诊断记在 `Scene.parse_diagnostics`，不自动变成 `Err`。

`Scene::clear` 只重置这一份 Scene。它不释放进程级单例。`ArkFile.getAST()` 与 `export { ts }` 留在 TypeScript 侧，Rust API 不提供 `ohos-typescript` 的 `SourceFile`。

### 1.5 标识、字符串与索引

公共方法上的 id 仍是 `u32` / `i32`。`TypeId`、`StmtId` 等 newtype 已在 core 内部使用；M5 冻结后再把 `Scene` 和模型签名换成它们。newtype 只提供 `new` / `get` / `From` / `Into`，不实现 `Deref`。

正式类型 id 从 1 起，临时 id 在 `1 << 30` 之上。是否未解析只通过 `is_unclear` 判断，业务代码不手写这段位运算。

名字和源码在公共签名上是 `&str` / `String`。源码默认不常驻，`ArkFile::load_code` 需要时从磁盘重读。不做跨 Scene 的字符串表。若以后字符串分配超过 15%，interner 只放在 `IrArena` / `Cfg` 内部，公共签名不变。

`stmt_to_block`、`block_remap` 在构建收尾释放。类名、方法名、别名索引在 `infer_types` 开始时重建，`remove_*` 之后作废。这些索引不作为公共可变字段导出；需要给调用方时做成只读 `pub fn`。

`Scene` 是 `Send + Sync`。修改入口都要求 `&mut`，常规用法是单线程构建，构建之后只读共享。没有全局 `Registry` 单例，多份 `Scene` 各持一份。

布局的触发条件和明确不做的项见 [core 的内存布局](core.md#内存布局) 与 [layout-and-ids.md](../memory/layout-and-ids.md)。

下面每节是一个二层模块：特性、自身架构、关键暴露接口。语义以 core 为准。

<a id="scene"></a>

## 2. scene

路径：`api/scene.rs`。

### 2.1 特性

Scene 的对外入口。类型就是 core 的 `Scene`，这里不另存一份模型。

- `try_build_scene_from_project_dir` 在项目路径缺失时返回 `ArkError`；`Scene::build_scene_from_project_dir` 保持尽量继续。
- `load_scene_config` 读 JSON，文件不存在或缺少 `targetProjectDirectory` 时返回错误。
- `file_count` 含 SDK / built-in 文件；`project_file_names` 只含项目文件。
- `dump_project_text` / `dump_project_dot` 只遍历项目文件，打印在 [core 的 save](core.md#save)。

### 2.2 架构

无本地状态。构建和查询转到 `Scene`，两份项目级 dump 在这里拼字符串，单文件打印调用 `save::dump_file_to_ir` / `dump_file_to_dot`。

```text
调用方
  → api/scene 的辅助函数
  → Scene::{try_build,get_files,statistics_report}
  → save 打印单文件
```

### 2.3 关键接口

```rust
pub use arkanalyzer_core::scene::{ModuleBuildOptions, ModuleBuildStats, Scene};

pub fn statistics_report(scene: &Scene) -> Option<String>;
pub fn file_count(scene: &Scene) -> usize;
pub fn project_file_names(scene: &Scene) -> Vec<String>;
pub fn dump_project_text(scene: &mut Scene) -> String;
pub fn dump_project_dot(scene: &mut Scene) -> String;
pub fn try_build_scene_from_project_dir(scene: &mut Scene, config: &SceneConfig) -> Result<()>;
pub fn load_scene_config(config_path: &str) -> Result<SceneConfig>;
```

`ModuleBuildOptions` 只有 `dispose_modules: bool`。`ModuleBuildStats` 带 `module_id`、`module_name`、`files_built`、`files_disposed`。`Scene` 的方法见 [core 的 scene](core.md#scene)。

<a id="config"></a>

## 3. config

路径：`api/config.rs`。

### 3.1 特性

配置的再导出。门面不解释项目目录、SDK 或开关，默认值与 JSON 字段都在 [core 的 config](core.md#config)。

### 3.2 架构

单行 `pub use`。没有包装类型，也没有校验。

### 3.3 关键接口

```rust
pub use arkanalyzer_core::config::{
    SceneConfig, SceneOptions, Sdk, build_scene_config_from_project,
};
```

`build_scene_config_from_project(project, ohos_sdk_home, options)` 扫描工程并挂上 SDK。

`SceneOptions.parse_threads`（JSON `parseThreads`、CLI `--threads`）控制解析线程数（0 = 自动）；`SceneOptions` 是 `#[non_exhaustive]`，不能结构体字面量构造，用 `let mut o = SceneOptions::default(); o.parse_threads = N;`。

<a id="model"></a>

## 4. model

路径：`api/model.rs`。

### 4.1 特性

只再导出六个模型类型。名字、源码、继承、方法体都通过 `Registry` 或 `Scene` 读，门面不复制字段。导入、导出、模块、签名类型不从这里导出，签名见 [signature](#signature)。

### 4.2 架构

```text
api/model.rs
  ArkFile      ← model/ark_file.rs
  ArkClass     ← model/ark_class.rs
  ArkMethod    ← model/ark_method.rs
  ArkField     ← model/ark_field.rs
  ArkNamespace ← model/ark_namespace.rs
  ArkBody      ← model/ark_body.rs
```

### 4.3 关键接口

```rust
pub use ArkFile;
pub use ArkClass;
pub use ArkMethod;
pub use ArkField;
pub use ArkNamespace;
pub use ArkBody;
```

常用方法在 core：`ArkFile::get_code` / `load_code` / `get_classes`，`ArkClass::get_methods` / `get_fields`，`ArkMethod::get_cfg(&scene)` / `get_body`，`ArkBody::get_cfg` 只返回 CFG id。

<a id="ir"></a>

## 5. ir

路径：`api/ir.rs`。

### 5.1 特性

再导出语句与值。分配只发生在 `Scene.ir_arena`，这个文件不创建 arena，也不拥有语句。

### 5.2 架构

`pub use arkanalyzer_core::base::ir::*`。对外稳定名是 `IrArena`、`Stmt`、`StmtKind`、`ValueData`；同模块的 `LocalData`、`InvokeExprData` 等也会被 `*` 带出来。本轮新增 `InvokeArgsSpan`、`PhiData`；`ValueData` 16 B、`Stmt` 24 B，打包字段走访问器（`get_origin_full_position()`、`get_declaring_stmt()`、`get_args(&arena)` 等），都带 `#[doc(alias)]` 指向 TS 原名。

### 5.3 关键接口

```rust
pub struct IrArena { /* values, stmts */ }
pub struct Stmt { pub common: StmtCommon, pub kind: StmtKind }
pub enum StmtKind { /* Assign, Invoke, If, Return, … */ }
pub enum ValueData { /* Local, Invoke, Binop, … */ }

impl IrArena {
    pub fn add_value(&mut self, v: ValueData) -> ValueId;
    pub fn add_stmt(&mut self, kind: StmtKind) -> StmtId;
}
```

<a id="cfg"></a>

## 6. cfg

路径：`api/cfg.rs`。

### 6.1 特性

再导出 `Cfg` 与 `BasicBlock`。CFG 向量在 `Scene.cfgs`。方法用 `ArkMethod::get_cfg` 按 id 取。构建收尾释放 `stmt_to_block`，起始块走缓存；按语句反查要先 `Cfg::rebuild_stmt_maps()`。

### 6.2 架构

`pub use arkanalyzer_core::graph::cfg::*`。控制流的构建在 core 的 `frontend/arkts/cfg_builder`，不在门面。

### 6.3 关键接口

```rust
pub struct Cfg;
pub struct BasicBlock;

impl Cfg {
    pub fn get_starting_block(&self) -> Option<BlockId>;
    pub fn rebuild_stmt_maps(&mut self);
    pub fn block(&self, id: BlockId) -> &BasicBlock;
    pub fn build_def_use_chains(&mut self, arena: &IrArena, reg: &mut Registry);
}
```

<a id="types"></a>

## 7. types

路径：`api/types.rs`。

### 7.1 特性

再导出 `TypeData` 与 `type_to_string`。类型表在 `Registry`，查询入口是 `Scene::get_type`。正式 id 从 1 起，临时 id 在 `1 << 30` 之上。

### 7.2 架构

`pub use arkanalyzer_core::base::type::*`。规范化在 core 的 `type_canonicalizer`，不在门面。

### 7.3 关键接口

```rust
pub enum TypeData { Any, Unknown, Boolean, Number, String, Class { /* … */ }, /* … */ }
pub fn type_to_string(reg: &Registry, type_id: u32) -> String;
```

`Scene::get_type(id) -> Option<TypeData>`。

<a id="signature"></a>

## 8. signature

路径：`api/signature.rs`。

### 8.1 特性

再导出文件、类、方法、字段、命名空间签名。去重发生在 core 的 canonicalizer。模型上只存 id，签名字符串从 `Registry` 取出。

### 8.2 架构

`pub use arkanalyzer_core::model::ark_signature::*`。

### 8.3 关键接口

```rust
pub struct FileSignature;
pub struct ClassSignature;
pub struct MethodSignature;
pub struct MethodSubSignature;
pub struct FieldSignature;
pub struct NamespaceSignature;
```

构造都是 `new(...)`。未解析名字用各签名的 `is_unclear`；`FileSignature::is_unclear` 恒为 `false`。

<a id="save"></a>

## 9. save

路径：`api/save.rs`。

### 9.1 特性

门面自己的输出选择。`DumpFormat` 与 `dump_file` / `dump_project` 写在这里，其余函数原样再导出 core。热路径一次返回整段字符串或字节，不逐节点跨出 Rust。

`DumpFormat::Text` 是文本 IR，`Dot` 是 CFG 的 Graphviz，`Json` 走 `JsonPrinter` 形状。

### 9.2 架构

```text
dump_file / dump_project
  Text → save::dump_file_to_ir / api::scene::dump_project_text
  Dot  → save::dump_file_to_dot / dump_project_dot
  Json → save::json::dump_file_to_json / dump_scene_to_json
快照、源码回写、依赖图、ViewTree → 对应 save 子模块
```

### 9.3 关键接口

```rust
pub enum DumpFormat { Text, Dot, Json }

pub fn dump_file(scene: &mut Scene, file: &ArkFile, format: DumpFormat) -> Result<String>;
pub fn dump_project(scene: &mut Scene, format: DumpFormat) -> Result<String>;

pub fn file_stmt_positions(scene: &Scene, file_sig_id: i32) -> Vec<StmtPositionEntry>;
pub fn field_initializer_json(scene: &mut Scene, field_sig_id: i32) -> Option<String>;
pub fn method_signature_json(scene: &Scene, id: i32, temp_id: Option<u32>) -> String;
pub fn file_jsdoc_json(scene: &Scene, file_sig_id: i32) -> String;

pub fn dump_file_to_source(scene: &Scene, file: &ArkFile) -> String;
pub fn dump_project_source(scene: &Scene) -> String;
pub fn dump_file_dep_graph_dot(...) -> String;
pub fn dump_module_dep_graph_dot(...) -> String;
pub fn dump_view_tree_to_dot(...) -> String;
pub fn dump_view_tree_to_json(...) -> String;

pub fn dump_scene_snapshot(scene: &Scene, include_sdk: bool) -> String;
pub fn dump_scene_snapshot_binary(...) -> Vec<u8>;
pub fn dump_scene_snapshot_filtered(...);
pub fn scene_snapshot_delta_value(...);
pub fn scene_snapshot_delta_binary(...);
pub fn dump_file_snapshot(...) / dump_file_snapshot_binary(...);
pub fn dump_class_snapshot(...) / dump_class_snapshot_binary(...);
pub fn dump_method_snapshot(...) / dump_method_snapshot_binary(...);
pub fn dump_namespace_snapshot(...) / dump_namespace_snapshot_binary(...);
pub fn dump_module_snapshot(...) / dump_module_snapshot_binary(...);
pub fn dump_call_graph_snapshot(...) / dump_call_graph_snapshot_binary(...);
pub fn dump_pta_snapshot(...) / dump_pta_snapshot_binary(...);
```

`ARKB` 布局见 [napi-protocol.md](../architecture/napi-protocol.md)。

<a id="callgraph"></a>

## 10. callgraph

路径：`api/callgraph.rs`。

### 10.1 特性

调用图与 RTA 的门面。`cha_call_graph` 就是全工程 CHA。`rta_call_graph` 用 `RtaOptions::whole_project()`，只保留已实例化的目标。`rta_call_graph_from_entries` 的 `entries` 是方法签名 id。未知算法不在这里分派，CLI 自己检查。

指针分析不在这个模块，入口在 [core 的 pta](core.md#pta)。

### 10.2 架构

类型与求解在 `graph::call_graph`、`graph::rta`。本文件只加 CHA / RTA 的短入口，以及 DOT、JSON、统计的转发。

### 10.3 关键接口

```rust
pub use CallGraph, CallGraphNode, CallGraphNodeKind, CallEdgeKind, CallSite, CallGraphStats;
pub use RtaEdge, RtaOptions, RtaOutcome, RtaResult;
pub use build_call_graph, analyze_rta, apply_rta, build_rta_call_graph, pick_entries, run_rta;

pub fn cha_call_graph(scene: &Scene) -> CallGraph;
pub fn rta_call_graph(scene: &Scene) -> CallGraph;
pub fn rta_call_graph_from_entries(scene: &Scene, entries: Vec<i32>) -> CallGraph;
pub fn call_graph_dot(graph: &CallGraph) -> String;
pub fn call_graph_json(graph: &CallGraph) -> String;
pub fn call_graph_stats(graph: &CallGraph) -> CallGraphStats;
```

`CallGraph` 上还有 `get_callees`、`get_callers`、`detect_reachable`、`add_dummy_main`。

<a id="error"></a>

## 11. error

路径：`error.rs`。

### 11.1 特性

公开 API 的错误类型。配置、IO、解析、不支持、失效 handle、内部不变量都走 `ArkError`。门面不另定义一套。解析诊断默认记在 `Scene.parse_diagnostics`，不自动变成 `Err`。

### 11.2 架构

`pub use arkanalyzer_core::error::{ArkError, Result}`。napi 再把它收成带 `code` 的 JS 错误，见 [napi 的 error](napi.md#error)。

### 11.3 关键接口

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

`Display` 只写出内部字符串。实现了 `std::error::Error`。

<a id="prelude"></a>

## 12. prelude

路径：`prelude.rs`。

### 12.1 特性

常用导入集合。不增加类型，也不改变语义。符号仍以各 `api` 模块和 crate 根为准。

### 12.2 架构

只含 `pub use`。刻意不收调用图、PTA、快照二进制和 `parser`。

### 12.3 关键接口

```rust
pub use ArkError, Result;
pub use Scene, SceneConfig, SceneOptions, build_scene_config_from_project;
pub use ArkClass, ArkField, ArkFile, ArkMethod, ArkNamespace;
pub use BasicBlock, Cfg;
pub use TypeData, type_to_string;
pub use FileSignature, ClassSignature, MethodSignature, MethodSubSignature, FieldSignature, NamespaceSignature;
pub use DumpFormat, dump_file, dump_project;
pub use dump_project_dot, dump_project_text, file_count, load_scene_config, project_file_names, try_build_scene_from_project_dir;
pub use dump_file_to_dot, dump_file_to_ir, dump_file_to_json, dump_scene_to_json;
```
