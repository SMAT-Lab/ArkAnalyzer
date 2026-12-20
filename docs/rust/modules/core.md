# `arkanalyzer-core`

路径：`rust/crates/arkanalyzer-core/src/`。

引擎。`scene` 是唯一存储根，模型、语句、CFG 用 id 指回这一份数据。门面再导出见 [arkanalyzer](arkanalyzer.md)。会改变行为的三层文件树见 [关键三层](#关键三层)。SDK 声明在 `assets/sdk/`，不在 `src/`。

下面每个二层模块分特性、自身架构、关键暴露接口。

<a id="scene"></a>

## 1. scene

路径：`scene.rs`。

### 1.1 特性

根对象。一次构建把项目文件和 SDK 声明放进同一个 `Scene`：`frontend` 把源码转成 ArkIR（解析、建模、降级、CFG），然后 [inference](#inference) 做多轮推导。CXX 文件当前跳过。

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

跨模块顺序见 [architecture/README.md](../architecture/README.md)。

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

`SceneOptions.parse_threads` 控制解析阶段线程数（JSON `parseThreads`、CLI `--threads`）：`0` = 自动（`available_parallelism`），`1` = 顺序；`resolved_parse_threads()` 返回生效值。

C++ 的 `ccjson` 还不在这里。语言分派在 `frontend`：ArkTS 走 `frontend/arkts` 的解析与建模链，CXX 文件显式跳过。见 [cpp-frontend.md](../architecture/cpp-frontend.md)。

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
pub struct SceneOptions { /* 注释、统计、源码常驻、built-in、方法体、tsconfig、parse_threads */ }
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

路径：`frontend/arkts/builder/`。

### 5.1 特性

把 parser 的 AST 写成 [model](#model)。每个构建器写回 `Scene` 的 registry 与 IR arena，不单独持有存储。方法体里的值与语句变换在 `frontend/arkts/lowering/value_transformer/`。控制流交给 `frontend/arkts/cfg_builder`。

### 5.2 架构

```text
ark_file_builder      文件：导入、导出、命名空间、类
ark_class_builder     类、继承、装饰器
ark_method_builder    方法声明；method_builder 做嵌套接线
body_builder          方法体 IR
ts_node2_type         AST 类型节点 → TypeId
metadata_builder      leading / trailing 注释与 JSDoc
```

其余文件对应字段、导入、导出、签名。完整列表在 [关键三层](#关键三层) 的 `frontend/arkts/`。

### 5.3 关键接口

构建器函数不通过门面导出。core 内部入口是 `build_ark_file`，以及各类 `build_*`。对外看到的是写完之后的 `ArkFile` / `ArkClass` / `ArkMethod`。

<a id="base"></a>

## 6. base

路径：`base/`。

### 6.1 特性

与具体工程无关的基元：IR、类型、位置、常量、装饰器、陷阱、运算符、def-use，以及 id newtype。一个 Scene 一个 `IrArena`。正式类型 id 从 1 起，临时 id 在 `1 << 30` 之上。newtype 不实现 `Deref`。和 TS 类层次、当前 text IR 的对照见 [6.4](#ir-compare)。

### 6.2 架构

文件树见 [关键三层](#关键三层) 的 `base/`。`ir.rs` 是 arena，`type.rs` 是 `TypeData`，`ids.rs` 是 `TypeId` / `StmtId` / `ValueId` / `BlockId` / `FileId` / `ClassId` / `MethodId` / `FieldId` / `NamespaceId`。布局决策见 [layout-and-ids.md](../memory/layout-and-ids.md)。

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

`IrArena` 还有若干侧池：`invoke_args`（`InvokeExprData.args: InvokeArgsSpan` 指向它）、`operand_positions`（`Vec<u8>` varint 字节池）与 `stmt_operand_entries`、`local_original_values`、`alias_type_defines`、`strings`（`SharedStr` 驻留）。

`Cfg::build_def_use_chains` 按需使用 `def_use_chain`，不在每次构建时自动跑。

<a id="ir-compare"></a>

### 6.4 与 TS IR 的对照

TS 侧是 `src/core/base` 的类层次（`Stmt.ts`、`Expr.ts`、`Ref.ts`、`Local.ts`、`Constant.ts`）。Rust 侧是 `base/ir.rs` 的 `Stmt` / `StmtKind` / `ValueData`，值与语句都进同一个 `IrArena`。text IR 门禁是 `cargo xtask parity`（`--infer 1`，oracle `a2655196`）。2026-12-19 重锁后这一跑：**38/38 目录逐字节一致、+0 / −0**。按目录的增删行在 [roadmap-drift.md](../roadmap/roadmap-drift.md)。

存储不一样。TS 语句自己持有 `block`、起止位置、操作数位置和 `metadata`，值是对象并互相引用。Rust 的 `Stmt` 是 24 B：`common: StmtCommon`（12 B，`origin_full_position` 与 `block` 打包在一个字里）+ `kind: StmtKind`（12 B）。操作数位置、调用实参、别名定义都进 `IrArena` 的侧池（`operand_positions: Vec<u8>`、`invoke_args`、`alias_type_defines`），操作数是 `ValueId`；块归属走 `StmtCommon::block()`。

语句一一对应。`DummyStmt` 定义在 `src/core/common/ArkIRTransformer.ts`，两边都是一条标记字符串。

| TS | Rust `StmtKind` |
|---|---|
| `ArkAssignStmt` | `Assign { left, right }` |
| `ArkInvokeStmt` | `Invoke { invoke_expr }` |
| `ArkIfStmt` | `If { condition_expr }` |
| `ArkReturnStmt` | `Return { op }` |
| `ArkReturnVoidStmt` | `ReturnVoid` |
| `ArkThrowStmt` | `Throw { op }` |
| `DummyStmt` | `Dummy { marker: u32 }`（`marker` 是 `IrArena::strings` intern id，`stmt_dummy_marker(stmt)` 取文本） |
| `ArkAliasTypeDefineStmt` | `AliasTypeDefine(u32)`（`IrArena::alias_type_defines` 下标，`alias_type_define(stmt)` 取） |

值的变体也能对上，有两处形态不同。常量在 TS 是 `BooleanConstant` / `NumberConstant` / `BigIntConstant` / `StringConstant` / `NullConstant` / `UndefinedConstant` 六个子类，Rust 是一个 `Constant { value: String, type_id }`。类型别名在 TS 是语句加一个 `AliasTypeExpr` 值（`originalObject`、`transferWithTypeOf`）；Rust 没有这个 `ValueData`，左右类型 id 直接放在 `AliasTypeDefine` 上。

| TS | Rust `ValueData` |
|---|---|
| `Local` | `Local(LocalData)` |
| `Constant` 六个子类 | `Constant(Constant)` |
| `ArkArrayRef` | `ArrayRef { base, index }` |
| `ArkInstanceFieldRef` | `InstanceFieldRef { base, field }`（`field.is_dynamic()`） |
| `ArkStaticFieldRef` | `StaticFieldRef { field }` |
| `ArkParameterRef` | `ParameterRef { index, param_type_id }` |
| `ArkThisRef` | `ThisRef { type_id }` |
| `ArkCaughtExceptionRef` | `CaughtExceptionRef { type_id }` |
| `ClosureFieldRef` | `ClosureFieldRef { base, field_name, type_id }` |
| `GlobalRef` | `GlobalRef { name, reference, used_stmts }` |
| `ArkInstanceInvokeExpr` | `InstanceInvokeExpr { base, invoke }` |
| `ArkStaticInvokeExpr` | `StaticInvokeExpr { invoke }` |
| `ArkPtrInvokeExpr` | `PtrInvokeExpr { ptr, invoke }` |
| `ArkConditionExpr` | `ConditionExpr { binop: Box<BinopExprData> }` |
| `ArkNormalBinopExpr` | `NormalBinopExpr { binop: Box<BinopExprData> }` |
| `ArkNewExpr` | `NewExpr { class_type_id }` |
| `ArkNewArrayExpr` | `NewArrayExpr { base_type_id, size, from_literal }` |
| `ArkDeleteExpr` | `DeleteExpr { field }` |
| `ArkAwaitExpr` | `AwaitExpr { promise }` |
| `ArkYieldExpr` | `YieldExpr { yield_value }` |
| `ArkTypeOfExpr` | `TypeOfExpr { op }` |
| `ArkInstanceOfExpr` | `InstanceOfExpr { op, check_type_id }` |
| `ArkCastExpr` | `CastExpr { op, type_id }` |
| `ArkPhiExpr` | `PhiExpr(Box<PhiData>)`（`PhiData { args, arg_to_block }`） |
| `ArkUnopExpr` | `UnopExpr { op, operator, type_id }` |
| `AliasTypeExpr` | 无对应变体，见 `StmtKind::AliasTypeDefine` |

字段和调用在 TS 上持有 `FieldSignature` / `MethodSignature` 对象。Rust 的 `FieldRefData` / `InvokeExprData` 存 `field_sig_id` / `method_sig_id`，外加临时签名 id、实例化类型 id 和实参泛型；`FieldRefData`（8 B）把字段签名 id、临时签名 id 与 dynamic 位打包在一个字里（访问器 `get_field_sig_id()` / `temp_sig()` / `is_dynamic()`），`InvokeExprData.args` 是 `InvokeArgsSpan { start, len }`（`invoke.get_args(&arena)`）。运算符两边都是字符串（`+`、`==`、`!`），常量定义在 `base/operators.rs`。

访问器命名按 TS 机械推导：`LocalData::get_declaring_stmt()` / `get_const_flag()`、`StmtCommon::get_origin_full_position()`、`FieldRefData::get_field_sig_id()` / `is_dynamic()`；各结构带 `#[doc(alias)]` 指向 TS 原名。

打包结构（`LocalData` 12 B、`FieldRefData` 8 B、`StmtCommon` 12 B）的位域字段没有公开字段，只有访问器；`SceneOptions` 是 `#[non_exhaustive]`（`let mut o = SceneOptions::default(); o.parse_threads = N;`）。

下面是当前 text IR 仍对不齐的形态。每行左边是 TS oracle，右边是 Rust。

**类型怎么打印。** 同一类型，一边是短名，一边带 `@文件: 声明者`，两个方向都有。`Sdk` 里 `HorizontalAlign` 在 Rust 侧变成 `@Sdk/.../enums.d.ts: HorizontalAlign`；装饰器返回类型反过来，`@built-in/...: %dflt()#ClassDecorator` 在 Rust 侧收成 `ClassDecorator`。`type` 的别名右侧同样收成短名（`numberA`、`GlobalType<boolean>`）。交集按引用处的书写顺序打在 TS 上，Rust 按身份排序：`IB&IA` 对 `IA&IB`。匿名交集在 Rust 里变成 `%AC5$%dflt-animal`，`keyof` 的匿名类编号也因此错位（`%AC8` 对 `%AC10`）。同名 `Promise<T>` 的声明者，TS 取 `@Sdk/.../Promise.d.ts`，Rust 取 `@built-in/lib.es5.d.ts`。

**调用落到哪。** `callgraph` 里未解析调用被挂到语料中的同名方法：`console.<@%unk/%unk: %unk.log()>` 对 `console.<@callgraph/calltest/callTest1.ts: %dflt.log()>`。同名类还会选错文件（`Cat.sound`、`Circle`、`swap`）。另一头是欠解析：`GlobalFancy.fancy()`、`Map.get`、`Promise.then` 在 Rust 侧变成 `@%unk/%unk: %unk.*()`，参数列表清空。具名函数被收成匿名方法：`times2(number)` 对 `%AM0(number)`。`Object.toString` 两个方向都有：`FunctionExpectIR.ts` 的 84 对全是 `@%unk` → `@built-in`；`reachingDef/LoopSample.ts` 则是 `@built-in` → `@%unk`。`new Point` 会落到 `@hmsSdk/.../visionBase.Point`。

**内建重载。** 带类型参数的签名在 Rust 侧收成无参：`ObjectConstructor.entries(%AC2|ArrayLike<T>)` 对 `entries()`，`keys(%AC3)`、`create(any)`、`PromiseConstructor.resolve(T)` 同样。`for-of` 的完成标志固定取 `IteratorReturnResult.done`，TS 取 `IteratorYieldResult.done`（`reachingDef` 1 处，`save` 3 处）。

**语句形态。** 复合赋值拆出临时变量：`%7[0] = %7[0] + 5` 对 `%8 = %7[0]` 再 `%7[0] = %8 + 5`。类型断言被拆开：`foo2 = <Foo>bar` 对 `%7 = < Foo` 和 `foo2 = %7 > bar`。闭包调用少传槽位：`(%closures0, 'abc')` 对 `('abc')`。setter 被印成 getter 赋值：`Set-accessor(unknown)>('new value')` 对 `Get-accessor()>() = 'new value'`。条件极性相反，临时变量编号跟着移：`if %2 == undefined` 对 `if %3 != undefined`。`newarray` 的联合元素被折成单一类型：`(Article|Article|...)[6]` 对 `(Article)[6]`。

**类、字段、命名空间。** `viewtree` 里组件类被套进用例命名空间：`Tmp` 对 `Case1.Tmp`，`HelloComponent` 对 `Case2.HelloComponent`；builder 参数类型被丢掉，只剩 `builder`。`classTransformer` 的实例初始化调用从 `BusCreator.create()` 变成 `constructor()`，`new @%unk: Bus` 被解到 `@classTransformer/project/Car.ts: Bus`。匿名类字段被当成另一个文件的静态字段：`%0.<%AC1$Foo-%instInit.b>` 对 `@exports/exportSample.ts: %dflt.[static]b`。命名空间导入被当成对象字段：`%dflt.[static]z` 对 `t.<@%unk: %unk.z>`，后面的 `staticinvoke` 变成 `instanceinvoke`。

**导出。** Rust 多出 `export {default}`、`export {a}`、`export {MathUtils}`、`export {BusCreatorVar}` 等。`save/sample.ts` 去掉 `export {Person}`，加上 `export {sum}` 和 `export {fileContent}`。`Sdk` 缺 11 条 `export {X as default}`（`image`、`hilog`、`i18n`、`media`、`sensor`、`taskpool`、`webview`、`worker`、`collections`、`lang`、`utils`）。

**默认体。** 解析失败的文件在 TS 侧是无体签名 `%dflt(): unknown`。Rust 补一个空构造：

```text
%dflt(): void {
  label0:
    this = this: @model/file/CompilationErrorFile.ts: %dflt
    return
}
```

`model/CompilationErrorFile.ts` 还多一个空的 `interface Main`。`callgraph/temp/temp.ts` 同样补了这段体，并多建出整个 `FileExtAbility`。这 3 行新增是 `callgraph` 相对上一轮 +152 → +155 的差额。

<a id="common"></a>

## 7. 原 common 领域（已归位）

路径：`registry/`、`frontend/arkts/lowering/`、`inference/`、`dfx/`、`scene/memory_objects/`。原 `common/` 兼容门面已在 M5 删除。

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

CFG 数据结构在 `graph/cfg/`。从方法体 IR 建 if / loop / switch / try 的 `cfg_builder` 在 `frontend/arkts/`。`call_graph` 是 CHA。`rta` 在 CHA 上按已实例化类裁边。`vfg` 仍是首片。文件树见 [关键三层](#关键三层) 的 `graph/` 与 `graph/pta/`。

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

具体规则在 `registry/type_ids`、`inference/sdk` 与两个 transformer。text IR 仍对不齐的形态见 [6.4](#ir-compare)，按目录的增删行在 [roadmap-drift.md](../roadmap/roadmap-drift.md)。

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

协议字段见 [napi-protocol.md](../architecture/napi-protocol.md)。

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

`es_version_entry` 选入口声明，`fetch_built_in_files` 展开引用到的 `lib.*.d.ts`。`load_global_api` 把全局 API 放进 registry。类型解析规则在 `inference/sdk.rs`。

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

阶段计时在 `StageStatistics`。构建期细计数来自 `dfx/build_counters`，构建结束时折成毫秒并入报告。`capture_memory` 读进程 RSS。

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

<a id="pass"></a>

## 18. pass

路径：`pass/`。

### 18.1 特性

Scene 建完之后的 IR 访问框架，对应 TS `src/pass`。`ScenePassMgr` 按文件、类、方法遍历，`Dispatcher` 按 `StmtKind` / `ValueData` 分派语句和嵌套值。`validators::SceneValidator` 是内置校验器。这与 `inference/passes/` 的类型推导阶段不是同一层。

`instanceof` 改成枚举匹配。上下文参数按 Rust 类型存放。TS 的 `src/pass` 仍保留，供现有 Vitest 与 native 镜像路径使用。

### 18.2 架构

```text
pass/
├── context.rs
├── visitor.rs           # File/Class/Method pass 与分层 Context
├── dispatcher.rs
├── scene_pass_mgr.rs
└── validators/
    ├── scene_validator.rs
    ├── models.rs
    ├── checks.rs
    └── summary.rs
```

### 18.3 关键接口

```rust
ScenePassMgr::new(props).run(&scene);
SceneValidator::new().validate(&scene) -> SceneSummary;
```

<a id="error"></a>

## 19. error

路径：`error.rs`。

### 19.1 特性

引擎的 `ArkError` 与 `Result`。门面原样再导出，见 [arkanalyzer 的 error](arkanalyzer.md#error)。配置错误和项目路径不存在从 `Scene::try_build_*` 传出。解析诊断先记在 `Scene.parse_diagnostics`。napi 再收成带 `code` 的 JS 错误，见 [napi 的 error](napi.md#error)。

### 19.2 架构

一个枚举加类型别名。没有错误码字段；稳定 code 在 napi 层映射。

### 19.3 关键接口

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

## 20. 内存布局

路径：决策全文在 [layout-and-ids.md](../memory/layout-and-ids.md)。方案空间（S1–S8，含 SoA / CSR / 字符串驻留）在 [optimization-rust-vs-ts.md](../memory/optimization-rust-vs-ts.md)。这里写引擎当前采用的布局，以及尚未落地的那几项要长成什么样、什么条件下才做。

### 20.1 特性

当前瓶颈是查表和解析，不是把结构体拆成列。`viewtree`（304 文件）端到端约 1.76 s，峰值 RSS 约 33 MB，其中 SDK 占大头。源码默认懒读后，`scene` RSS 下降约 13%，`viewtree` 下降约 10%。因此热数据保持数组套结构体（AoS）。SoA、全局字符串驻留、方法级 Arena 都先不做。

已经落地的是：一个 Scene 一块 Arena、两段 TypeId、id newtype、构建期临时索引用完即弃、模块驱逐代替拆 Arena。PTA 的列式快照在出边界时打成 CSR，IR 本体不是 CSR。

### 20.2 架构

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

### 20.3 关键接口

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

## 21. 关键三层

从 [architecture/README.md](../architecture/README.md) 第 8 节移来。二层总图仍在该文。这里只展开会改变行为的目录。上面各节是模块说明；napi 与 parser 的三层分工写在本节末尾，模块正文见 [napi.md](napi.md)、[parser.md](parser.md)。

### 21.1 `model/` 与 `frontend/arkts/`

`model/` 是建好之后的对象。源码到 ArkIR 的转换在 `frontend/arkts/`：`builder/` 从 AST 写进 Scene，`lowering/` 降级方法体，`cfg_builder/` 生成 CFG。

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
└── ark_metadata.rs        # 注释与 JSDoc

frontend/arkts/
├── parse.rs
├── builder/
│   ├── ark_file_builder.rs
│   ├── ark_class_builder.rs
│   ├── ark_method_builder/
│   │   ├── mod.rs
│   │   ├── declaration.rs
│   │   ├── constructor.rs
│   │   ├── lookup.rs
│   │   └── wiring.rs
│   ├── method_builder.rs
│   ├── ark_field_builder.rs
│   ├── ark_namespace_builder.rs
│   ├── ark_import_builder.rs
│   ├── ark_export_builder.rs
│   ├── ark_signature_builder.rs
│   ├── body_builder.rs          # 方法体 IR，交给 cfg_builder
│   ├── metadata_builder.rs
│   ├── ts_node2_type/           # AST 类型节点 → TypeId
│   │   ├── mod.rs
│   │   ├── context.rs
│   │   ├── reference.rs
│   │   ├── composite.rs
│   │   ├── query.rs
│   │   ├── generics.rs
│   │   └── literal.rs
│   └── builder_utils.rs
├── lowering/
└── cfg_builder/
```

名字和类型不复制在模型上，解析时读 `registry/`。

### 21.2 `base/`、`config/`、`sdk/`、`registry/`

`base` 是与工程无关的数据；`registry` 是挂在 `Scene.registry` 上的表和变换；原 `common/` 兼容门面已在 M5 删除。

```text
base/
├── ir/                    # IrArena、Stmt、ValueData
│   ├── mod.rs             # 公共类型再导出
│   ├── shared.rs          # SharedStr、StringIntern、SharedMethodSignature
│   ├── model.rs           # 值/语句数据类型
│   ├── arena.rs           # IrArena
│   ├── position_index.rs  # InvokePositionIndex
│   ├── operands.rs        # 原 common/ir_utils.rs
│   └── display.rs         # 文本表示
├── type/                  # TypeData；正式 id 从 1，临时 id 在 1<<30 之上
│   ├── mod.rs
│   ├── model.rs           # TypeData、LiteralValue
│   ├── display.rs         # type_to_string*
│   ├── resolve.rs         # replace_type_with_real
│   └── predicates.rs      # is_unclear、should_be_replaced
├── ids.rs                 # TypeId / StmtId / … newtype，不实现 Deref
├── position.rs
├── def_use_chain.rs
├── constant.rs
├── decorator.rs
├── trap.rs
├── operators.rs
├── consts.rs
└── ts_const.rs

config/
├── mod.rs                 # SceneConfig / SceneOptions / Sdk
├── files.rs               # 原 utils/file_utils.rs + get_all_files.rs
└── json5.rs

sdk/
├── mod.rs                 # SDK 入口
└── assets.rs              # 随包 SDK 资产

registry/
├── mod.rs                 # 类型、模型表与 canonicalizer 门面
├── store.rs               # Registry 状态与模型表
├── types.rs               # 类型 ID 构造
├── signatures.rs          # 签名路由
├── type_ids.rs            # 原 common/type_inference.rs
└── canonicalize/
    ├── mod.rs
    ├── type_canonicalizer.rs
    ├── signature_canonicalizer.rs
    └── temp_signature_canonicalizer.rs

```

一个 Scene 一个 `IrArena`。判断临时类型只走 `is_unclear` / `is_formal` / `is_temp`。

### 21.3 `graph/` 与 `graph/pta/`

CFG 和调用图直接放在 `graph/`。指针分析单独成 `pta/`，因为它有自己的 PAG 和求解循环。

```text
graph/
├── cfg/                   # CFG 数据结构；构建在 frontend/arkts/cfg_builder
│   ├── mod.rs
│   ├── block_order.rs
│   ├── block_stmts.rs
│   └── edge_list.rs
├── dominance.rs
├── call_graph.rs          # CHA
├── rta/
│   ├── mod.rs
│   ├── model.rs
│   ├── hierarchy.rs
│   ├── callbacks.rs
│   └── solve.rs
├── cha/
│   └── mod.rs
├── vfg.rs                 # 首片
├── viewtree/
│   ├── mod.rs             # ViewTree 模型与入口
│   ├── components.rs      # 系统/原子组件表
│   ├── lookup.rs          # 查找 helper
│   ├── state.rs           # 构建状态与状态值解析
│   └── builder.rs         # TreeBuilder
├── view_tree.rs           # 兼容 re-export
├── view_tree_builder.rs   # 兼容 re-export
├── ets_component.rs       # 兼容 re-export
├── module_dep_graph.rs
├── depends_graph.rs
└── pta/
    ├── pag/
    │   ├── mod.rs
    │   ├── model.rs
    │   ├── node.rs
    │   ├── store.rs
    │   ├── edges.rs
    │   └── func.rs
    ├── pag_builder/
    │   ├── mod.rs
    │   ├── model.rs
    │   ├── ports.rs
    │   ├── contexts.rs
    │   ├── stmt_graph.rs
    │   ├── build.rs
    │   ├── edges.rs
    │   ├── calls.rs
    │   └── plugin_hooks.rs
    ├── pointer_analysis/
    │   ├── mod.rs
    │   ├── solver.rs
    │   ├── fields.rs
    │   └── dynamic.rs
    ├── pts_ds.rs
    ├── context.rs
    ├── config.rs
    ├── ir_adapter.rs
    ├── glue/
    │   ├── mod.rs
    │   ├── analysis.rs
    │   ├── external.rs
    │   ├── resolver.rs
    │   ├── dispatch.rs
    │   └── functions.rs
    ├── plugins/
    │   ├── mod.rs
    │   ├── types.rs
    │   ├── manager.rs
    │   ├── container.rs
    │   ├── sdk.rs
    │   ├── function.rs
    │   ├── storage.rs
    │   ├── task_pool.rs
    │   └── worker.rs
    ├── report.rs
    └── stat.rs
```

`Cfg` 存在 `Scene.cfgs`。PTA 的列式结果由 `save/snapshot` 打成 CSR，不在 `pta/` 里做 napi。

### 21.4 `inference/` 的阶段

推导编排在 `inference/mod.rs`，具体 pass、类型解析、值传播、调用解析和查找按职责分目录：

```text
inference/
├── mod.rs                  # infer_types 编排、轮次、指纹、计时
├── scratch.rs              # RetainAlloc / InferScratch / Recycled
├── passes/
│   ├── mod.rs
│   ├── declarations.rs     # enum、构造器、alias、export、finalize、参数
│   ├── calls.rs            # hydrate、callback、invoke 参数、function field
│   ├── values.rs           # unknown 同步、keyof、this/super、数组/赋值传播
│   ├── modules.rs          # import/export/namespace 传播
│   ├── generics.rs         # 泛型约束与类泛型局部
│   └── static_invokes.rs   # 静态调用、new 表达式、for-of
├── types/
│   ├── mod.rs
│   ├── resolve.rs          # resolve_unclear_type*
│   ├── alias.rs            # alias_replacement 与 alias type defines
│   └── generics.rs         # substitute_type、specialize_return_type
├── values/
│   ├── mod.rs              # infer_value*、infer_stmt、assign_type
│   ├── method.rs           # infer_class / infer_field / infer_method
│   └── propagate.rs        # 赋值、cast、binop、condition、return 传播
├── calls/
│   ├── mod.rs              # resolve_invoke* 与实例调用解析
│   ├── overload.rs         # 重载选择、函数引用
│   └── lookup.rs           # 方法/签名查找辅助
├── members.rs              # 字段、accessor、数组元素、实例字段
├── closures.rs             # 闭包字段、捕获函数、ptr invoke
├── imports.rs              # import/export/namespace 解析
└── lookup.rs               # 纯查找 helper
```

1. 重建类名、方法名、类型别名索引。
2. `infer:hydrate`：补齐调用签名。
3. 每一轮（1 到 5）：`infer:class`，再解析 `new` 表达式。

具体规则在 `registry/type_ids`、`inference/sdk` 和两个 transformer。

### 21.5 `save/`

输出全部在这里一次生成。

```text
save/
├── mod.rs                 # 门面与再导出
├── ir_text.rs             # text IR、CFG DOT
├── json/                  # 与 TS JsonPrinter 对齐
│   ├── mod.rs             # 入口与公共再导出
│   ├── model.rs           # 文件/类/方法序列化
│   ├── value.rs           # 值/类型/语句序列化
│   ├── signatures.rs      # 签名 JSON
│   └── extras.rs          # 位置、JSDoc、字段初始化
├── source_printer/        # 声明层与 if / loop / try / switch；Phi 尚未回写
│   ├── mod.rs
│   ├── types.rs
│   ├── declarations.rs
│   ├── values.rs
│   ├── control_flow.rs
│   └── body/
├── graph_printer.rs       # 文件依赖、模块依赖 DOT
├── viewtree_printer.rs
├── snapshot.rs            # 场景 / 文件 / 类 / 调用图 / PTA 列式快照
└── binary.rs              # ARKB：魔数 + 版本 1
```

### 21.6 `napi/api/` 与 `convert/`

`api/` 每个文件对应一种 handle。重活集中在 `api/scene.rs`：构建、推导、快照、调用图、PTA、ViewTree、模块驱逐。`file` / `class` / `method` / `field` / `namespace` / `body` / `cfg` / `ir` / `types` 按 id 读 Scene，不重建 IR。

`convert/` 只产生小 DTO。类型过边界是 `type_id + kind`，TS 工厂再恢复成 `ClassType` 等。

### 21.7 parser 的三层分工

`scanner_tables.rs` 与 `character_codes.rs` 侍候 `scanner`。`factory.rs` 与 `for_each_child.rs` 侍候 `ast`。`syntax_kind` 与各类 flags 是枚举，没有 Scene。`serialize.rs` 给黄金对比用，源码回写不在 parser，在 `save/source_printer.rs`。

### 21.8 `scene/`

`Scene` 的构建、查询、索引、修改、模块生命周期和 IR 释放按职责拆分，`mod.rs` 只保留类型定义与门面：

```text
scene/
├── mod.rs                 # Scene 定义、new/default、infer_types
├── build.rs               # 项目/SDK 构建链与默认方法体
├── closures.rs            # 闭包降级与词法环境
├── constructors.rs        # 默认构造器补齐
├── queries.rs             # 文件/类/方法/字段/类型查询
├── indexes.rs             # 名称索引与别名索引
├── mutation.rs            # remove_*、clear、def-use、trap
├── modules.rs             # 模块注册、依赖图、流式构建与驱逐
├── memory.rs              # 模块 IR 释放与 ID 重映射
├── reports.rs             # 构建报告、统计与内存报告
└── memory_objects/        # 原 dfx/memory_objects.rs
```

### 21.9 `frontend/arkts/lowering/value_transformer/`

AST 表达式与声明的降级实现在 `frontend/arkts/lowering/value_transformer/`；旧 `common::value_transformer` 兼容路径已在 M5 删除：

```text
frontend/arkts/lowering/value_transformer/
├── mod.rs                 # ValueTransformer 状态、分发、pending/drain
├── literals.rs            # 字面量、this、标识符、模板字符串
├── expressions.rs         # 二元/一元、条件、await/yield、类型操作
├── calls.rs               # 调用、参数、invoke 处理
├── members.rs             # 属性/元素访问与导入/命名空间解析
├── builders.rs            # ArkUI builder 语句与组件创建
├── declarations.rs        # 字段初始化、enum、解构、赋值、变量声明
├── arrays.rs              # 数组字面量、解构、new array
├── objects.rs             # 对象字面量、类表达式、new 表达式
└── lookup.rs              # 方法/类/签名查找与类型辅助
```

`frontend/arkts/lowering/ir_transformer/` 承载 AST 语句与控制流降级，旧 `common/ir_transformer.rs` 兼容路径已在 M5 删除：

```text
frontend/arkts/lowering/ir_transformer/
├── mod.rs                 # DUMMY_* 常量、IrTransformer 与门面
├── statements.rs          # 声明、块、return/throw/for/while/switch/try 语句
├── expressions.rs         # 逻辑表达式短路控制流
└── builders.rs            # if 分支构建与额外赋值判断
```
