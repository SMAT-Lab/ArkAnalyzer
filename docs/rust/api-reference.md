# arkanalyzer 对外 API 参考

- crate：`arkanalyzer`（版本 `0.1.0-beta.3`）
- 语言标准：Rust 2024，最低 Rust 1.85
- 角色：Rust 侧唯一对外门面。`arkanalyzer-core`、`arkanalyzer-parser` 是实现 crate，外部使用者不需要直接依赖。
- 状态：beta。公共 API 已覆盖 Scene/模型/IR/CFG、查询与反向引用、源码/行表、callgraph/RTA、模块构建、source/Graph/ViewTree printer 与 PTA 报告；类型推导与 JSON 输出仍在与 TS 对齐，签名可能随迁移调整。

本文按“怎么用”组织：先场景构建，再查询与输出，再逐类列出模型、IR、CFG、类型、签名与错误。每个类型给出公共字段与方法签名，非显而易见的语义差异写在方法说明里。

---

## 目录

- [1. 引入依赖](#1-引入依赖)
- [2. 最小示例](#2-最小示例)
- [3. API 总览](#3-api-总览)
- [4. Scene](#4-scene)
- [5. SceneConfig / SceneOptions / Sdk](#5-sceneconfig--sceneoptions--sdk)
- [6. 模块级辅助函数与 dump](#6-模块级辅助函数与-dump)
- [7. 模型：ArkFile / ArkClass / ArkMethod / ArkField / ArkNamespace / ArkBody](#7-模型arkfile--arkclass--arkmethod--arkfield--arknamespace--arkbody)
- [8. IR：IrArena / Stmt / StmtKind / ValueData](#8-irirarena--stmt--stmtkind--valuedata)
- [9. CFG：Cfg / BasicBlock](#9-cfgcfg--basicblock)
- [10. 类型：TypeData / type_to_string](#10-类型typedata--type_to_string)
- [11. 签名](#11-签名)
- [12. 错误：ArkError / Result](#12-错误arkerror--result)
- [13. prelude](#13-prelude)
- [14. 调用图与 RTA](#14-调用图与-rta)
- [15. 使用约定与已知限制](#15-使用约定与已知限制)
- [16. 生成 rustdoc](#16-生成-rustdoc)

---

## 1. 引入依赖

工作区内：

```toml
[dependencies]
arkanalyzer = { path = "rust/crates/arkanalyzer" }
```

发布后按版本引入：

```toml
[dependencies]
arkanalyzer = "0.1.0-beta.3"
```

一个依赖即可：门面 crate 已重导出场景、配置、模型、IR、CFG、类型、签名与错误类型。

---

## 2. 最小示例

```rust
use arkanalyzer::{Scene, SceneConfig, project_file_names};

let mut config = SceneConfig::new(None);
config.build_from_project_dir("path/to/project", &[]);

let mut scene = Scene::new();
scene.build_scene_from_project_dir(&config);

for name in project_file_names(&scene) {
    println!("{name}");
}
```

严格模式（失败即返回错误）：

```rust
use arkanalyzer::{ArkError, Scene, SceneConfig};

let config = SceneConfig::new(None);
let mut scene = Scene::new();
match scene.try_build_scene_from_project_dir(&config) {
    Ok(()) => println!("built {} files", arkanalyzer::file_count(&scene)),
    Err(ArkError::Config(msg)) => eprintln!("config: {msg}"),
    Err(ArkError::Io(msg)) => eprintln!("io: {msg}"),
    Err(other) => eprintln!("failed: {other}"),
}
```

输出：

```rust
use arkanalyzer::{DumpFormat, Scene, SceneConfig, dump_file, dump_project, dump_project_dot, dump_project_text};

let mut config = SceneConfig::new(None);
config.build_from_project_dir("path/to/project", &[]);
let mut scene = Scene::new();
scene.build_scene_from_project_dir(&config);

let text = dump_project_text(&mut scene);
let dot = dump_project_dot(&mut scene);
let json = dump_project(&mut scene, DumpFormat::Json).unwrap();

for file in scene.get_files() {
    let one = dump_file(&mut scene, &file, DumpFormat::Text).unwrap();
    let _ = one;
}
```

遍历方法与 CFG：

```rust
use arkanalyzer::{Scene, SceneConfig};

let mut config = SceneConfig::new(None);
config.build_from_project_dir("path/to/project", &[]);
let mut scene = Scene::new();
scene.build_scene_from_project_dir(&config);

let string_type_id = scene.registry.string_type_id();
for class in scene.get_classes() {
    for method in class.get_methods(&scene.registry, false) {
        let Some(body) = method.get_body() else { continue };
        let Some(cfg_id) = body.get_cfg() else { continue };
        let cfg = &scene.cfgs[cfg_id as usize];
        for stmt_id in cfg.get_stmts() {
            let line = scene.ir_arena.stmt_to_string(&scene.registry, stmt_id, string_type_id);
            println!("{line}");
        }
    }
}
```

从 JSON 配置构建：

```rust
use arkanalyzer::{Scene, load_scene_config};

let config = load_scene_config("path/to/config.json").unwrap();
let mut scene = Scene::new();
scene.build_scene_from_project_dir(&config);
```

```json
{
  "targetProjectName": "demo",
  "targetProjectDirectory": "/abs/path/to/demo",
  "sdks": [{ "name": "etsSdk", "path": "/abs/path/sdk/openharmony/ets", "moduleName": "" }],
  "options": { "enableBuiltIn": true, "enableMethodBodyBuild": true }
}
```

---

## 3. API 总览

| 分组 | 类型 / 函数 | 用途 |
|---|---|---|
| 场景 | `Scene` | 持有全部模型、IR arena 与 CFG，是唯一的入口对象 |
| 配置 | `SceneConfig`、`SceneOptions`、`Sdk` | 项目目录、SDK、扫描与构建选项 |
| 构建入口 | `build_scene_config_from_project`、`load_scene_config` | 从项目目录或 JSON 生成配置 |
| 查询 | `file_count`、`project_file_names` | 文件计数与项目文件名 |
| 输出 | `dump_project_text`、`dump_project_dot`、`DumpFormat`、`dump_file`、`dump_project`、`dump_file_to_ir`、`dump_file_to_dot`、`dump_file_to_json`、`dump_scene_to_json` | text IR / DOT / JSON |
| 模型 | `ArkFile`、`ArkClass`、`ArkMethod`、`ArkField`、`ArkNamespace`、`ArkBody` | 代码模型 |
| IR | `IrArena`、`Stmt`、`StmtKind`、`ValueData` | 三地址码 |
| CFG | `Cfg`、`BasicBlock` | 控制流图 |
| 类型 | `TypeData`、`type_to_string` | 类型表示与渲染 |
| 调用图 | `CallGraph`、`CallEdgeKind`、`cha_call_graph`、`rta_call_graph`、`call_graph_json`、`call_graph_dot` | CHA / RTA 调用图与导出 |
| 签名 | `FileSignature`、`ClassSignature`、`NamespaceSignature`、`MethodSignature`、`MethodSubSignature`、`FieldSignature` | 去重后的符号签名 |
| 错误 | `ArkError`、`Result` | 统一错误模型 |
| 便捷导入 | `prelude` | 一次性导入常用类型与函数 |

固定约定：

- `Scene::get_classes()` / `get_methods()` 按 canonicalizer 枚举工程模型，**包含 namespace 内的类与方法**（与 TS `Scene.getClasses()` 一致）。
- 模型都是“ID + canonicalizer”结构。`ArkFile`、`ArkClass` 等的 id 是各自 canonicalizer 中的下标，`Scene` 是根据 ID 取模型的唯一入口。
- `Scene::get_*` 返回**克隆**的模型值，不是引用；修改克隆不会回写 `Scene`。
- IR 与 CFG 通过 `Scene::ir_arena`、`Scene::cfgs` 直接访问；`ArkBody::get_cfg` 只返回 `cfgs` 的下标。
- 需要 `&Registry` 的参数统一传 `&scene.registry`。
- `dump_*` 与 `infer_types` 需要 `&mut Scene`，因为会在 registry 中登记临时类型与字符串类型。

---

## 4. Scene

```rust
pub struct Scene { /* 12 个公共字段 */ }
```

持有 `Registry`（全部模型与类型/签名 canonicalizer）、`IrArena`（语句与值）、`cfgs` 以及项目级元信息。生命周期内可复用：`clear` 之后可重新构建。

### 4.1 字段

| 字段 | 类型 | 含义 |
|---|---|---|
| `registry` | `Registry` | 模型、签名、类型与 SDK 全局符号的去重仓库 |
| `ir_arena` | `IrArena` | 全部语句与值 |
| `cfgs` | `Vec<Cfg>` | 全部方法体 CFG，`ArkBody::get_cfg` 返回其下标 |
| `project_name` | `String` | 项目名，用于拼 `FileSignature` |
| `real_project_dir` | `String` | 规范化后的项目根目录 |
| `options` | `SceneOptions` | 本次构建使用的选项副本 |
| `include_dirs` | `Vec<String>` | 额外的 import 解析目录 |
| `built_file_order` | `Vec<i32>` | 项目文件实际构建顺序（file sig id） |
| `module_path2name_map` | `IndexMap<String, String>` | build-profile.json5 中 module srcPath 到 name 的映射 |
| `overrides` | `IndexMap<String, String>` | oh-package.json5 的 overrides |
| `es_version` | `String` | `ES2017` 或 `ES2021`，来自 build-profile，默认 `ES2021` |
| `tolerant_parse` | `bool` | 是否容错解析；`build_scene_from_project_dir` 会置为 `true` |

### 4.2 方法

| 方法 | 说明 |
|---|---|
| `pub fn new() -> Scene` | 空场景，选项为 `SceneOptions::default()`，不含内置 SDK；通常随后用 config 构建 |
| `pub fn try_build_scene_from_project_dir(&mut self, config: &SceneConfig) -> Result<(), ArkError>` | 严格构建：目录为空返回 `Config`，目录不存在返回 `Io`，任一文件读取失败或解析诊断立即返回错误 |
| `pub fn build_scene_from_project_dir(&mut self, config: &SceneConfig)` | 容错构建：内部错误被丢弃，解析失败的文件跳过，其余继续构建（`tolerant_parse = true`） |
| `pub fn build_scene_sdk_only(&mut self, config: &SceneConfig)` | 只建 SDK / built-in 与项目元信息，不解析项目文件 |
| `pub fn get_file(&self, id: i32) -> Option<ArkFile>` | 按 file sig id 取文件 |
| `pub fn get_files(&self) -> Vec<ArkFile>` | 项目文件（不含 SDK / built-in） |
| `pub fn get_sdk_files(&self) -> Vec<ArkFile>` | SDK / built-in 文件 |
| `pub fn get_class(&self, id: i32) -> Option<ArkClass>` | 按 class sig id 取类 |
| `pub fn get_classes(&self) -> Vec<ArkClass>` | 项目文件中所有顶层类 |
| `pub fn get_namespace(&self, id: i32) -> Option<ArkNamespace>` | 按 namespace sig id 取命名空间 |
| `pub fn get_namespaces(&self) -> Vec<ArkNamespace>` | 项目文件中的命名空间 |
| `pub fn get_method(&self, id: u32) -> Option<ArkMethod>` | 按 method sig id 取方法（含 SDK 方法） |
| `pub fn get_methods(&self) -> Vec<ArkMethod>` | 项目类的方法，**含**编译器生成方法（默认构造、`%dflt` 等），与 TS `Scene.getMethods()` 一致；需要过滤时用 `ArkClass::get_methods(&reg, false)` |
| `pub fn get_fields(&self) -> Vec<ArkField>` | 项目类的字段 |
| `pub fn infer_types(&mut self, times: u32)` | 尽力而为的类型推导，迭代 times 轮；尚未与 TS 推导链逐 IR 对齐 |
| `pub fn clear(&mut self)` | 重置为 `Scene::new()` |

### 4.3 构建语义

`build_scene_from_project_dir` 的顺序固定：

1. `build_scene_sdk_only`：写 `project_name`、`real_project_dir`、`options`、`include_dirs`，解析 `build-profile.json5` 与 `oh-package.json5`，构建内置 SDK 与 `config.sdks_obj` 中的 SDK，最后标记项目文件起始下标。
2. 预扫描项目文件，收集 `@Component` 等自定义组件名。
3. 逐个项目文件解析、建模型、建方法体与 CFG。
4. 处理闭包捕获、补默认构造、解析 export 别名与 unclear 构造、hydrate invoke 签名。
5. 收缩各类容器，并**清空 `Cfg::stmt_to_block`、`block_remap`、`for_of_spliced`** 以节省内存。

第 5 步对外可见的后果：

- 构建完成后 `Cfg::get_starting_block()` 返回 `None`（它依赖 `stmt_to_block`）。
- `Cfg::insert_after`、`insert_before`、`remove` 依赖 `stmt_to_block` 定位，构建完成后需要先重建映射才能生效。
- `Cfg::topological_sort_block_order` 同样依赖起始块，构建完成后调用不会改变 `block_order`。

需要后处理 CFG 时，先重建映射：

```rust
for cfg in &mut scene.cfgs {
    let block_stmts: Vec<(u32, Vec<u32>)> = cfg
        .blocks
        .iter()
        .enumerate()
        .map(|(id, block)| (id as u32, block.stmts.clone()))
        .collect();
    for (id, stmts) in block_stmts {
        cfg.update_stmt_to_block(id, &stmts);
    }
}
```

---

## 5. SceneConfig / SceneOptions / Sdk

### 5.1 SceneConfig

| 字段 | 类型 | 含义 |
|---|---|---|
| `target_project_name` | `String` | 项目名 |
| `target_project_directory` | `String` | 项目根目录 |
| `sdks_obj` | `Vec<Sdk>` | 需要加载的 SDK |
| `sdk_files` | `Vec<String>` | 预留字段，当前构建不使用 |
| `project_files` | `Vec<String>` | 待解析的项目文件绝对路径 |
| `include_dirs` | `Vec<String>` | import 解析附加目录 |
| `options` | `SceneOptions` | 构建选项 |

| 方法 | 说明 |
|---|---|
| `pub fn new(options: Option<&Value>) -> SceneConfig` | 用默认选项创建；传入 `Some(json)` 时按 camelCase 键覆盖（见 5.3） |
| `pub fn build_config(&mut self, target_project_name: &str, target_project_directory: &str, sdks: Vec<Sdk>, full_file_path: Option<&[String]>)` | 显式指定项目名、目录与 SDK；`full_file_path` 中的文件追加到扫描结果 |
| `pub fn build_from_project_dir(&mut self, target_project_directory: &str, include_dirs: &[String])` | 项目名取目录 basename，扫描项目文件，`include_dirs` 去重后保存 |
| `pub fn try_build_from_json(&mut self, config_json_path: &str) -> Result<(), ArkError>` | 读 JSON：文件不存在或读取失败返回 `Io`，JSON 非法或缺少 `targetProjectDirectory` 返回 `Config` |
| `pub fn build_from_json(&mut self, config_json_path: &str)` | 同上，错误被忽略 |
| `pub fn get_project_files(&self) -> &[String]` | 扫描到的项目文件 |
| `pub fn get_target_project_name(&self) -> &str` | 项目名 |
| `pub fn get_target_project_directory(&self) -> &str` | 项目根目录 |

`SceneConfig::new(None)` 的选项不是 `SceneOptions::default()`，前者是“可直接构建 HarmonyOS 工程”的默认值：

| 选项 | `SceneConfig::new(None)` 默认 | `SceneOptions::default()` 默认 |
|---|---|---|
| `support_file_exts` | `.ets` `.ts` `.js` `.d.ets` `.d.ts` | `.ets` `.ts` |
| `ignore_file_names` | `node_modules`、`build-tools`、`hvigorfile.ts`、`hvigorfile.js`、`hvigor-wrapper.js`、`build`、`.cxx`、`.test`、`.preview` | 空 |
| `enable_built_in` | `true` | `false` |
| `enable_method_body_build` | `true` | `false` |
| `tsconfig` | `Some("tsconfig.json")` | `None` |
| `sdk_global_folders` | `component`、`@internal` | 空 |

### 5.2 SceneOptions

| 字段 | 类型 | 当前是否影响 Rust 构建 | 说明 |
|---|---|---|---|
| `support_file_exts` | `Vec<String>` | 是 | 参与扫描的文件扩展名，统一转小写并去重 |
| `ignore_file_names` | `Vec<String>` | 是 | 扫描时忽略的目录或文件名 |
| `enable_built_in` | `bool` | 是 | 是否加载内置 ES 库与 SDK 全局符号 |
| `enable_method_body_build` | `bool` | 是 | 是否为项目文件构建默认方法体与 CFG |
| `sdk_global_folders` | `Vec<String>` | 是 | 判定 SDK 全局声明目录 |
| `save_source_code_by_default` | `bool` | 否 | 与 TS 配置对齐保留；当前 Rust 路径不填充源码文本 |
| `enable_leading_comments` | `bool` | 否 | 同上 |
| `enable_trailing_comments` | `bool` | 否 | 同上 |
| `enable_jsdoc` | `bool` | 否 | 同上 |
| `enable_oh_modules_body` | `bool` | 否 | 同上 |
| `tsconfig` | `Option<String>` | 否 | 已保留配置入口，解析路径尚未接入 |
| `validate_canonicalizers` | `bool` | 否 | 调试开关 |
| `enable_statistics` | `bool` | 否 | 统计开关 |

### 5.3 JSON 配置键

`SceneConfig::new(Some(&json))`、`try_build_from_json`、`load_scene_config` 与 `build_scene_config_from_project` 接受同一组键：

| 键 | 类型 | 对应字段 |
|---|---|---|
| `targetProjectName` | string | `target_project_name` |
| `targetProjectDirectory` | string | `target_project_directory` |
| `sdks[]` | `{name, path, moduleName}` | `sdks_obj` |
| `options.supportFileExts` | string[] | `support_file_exts` |
| `options.ignoreFileNames` | string[] | `ignore_file_names` |
| `options.saveSourceCodeByDefault` | bool | `save_source_code_by_default` |
| `options.enableLeadingComments` | bool | `enable_leading_comments` |
| `options.enableTrailingComments` | bool | `enable_trailing_comments` |
| `options.enableJSDoc` | bool | `enable_jsdoc` |
| `options.enableBuiltIn` | bool | `enable_built_in` |
| `options.enableOhModulesBody` | bool | `enable_oh_modules_body` |
| `options.enableMethodBodyBuild` | bool | `enable_method_body_build` |
| `options.tsconfig` | string | `tsconfig` |
| `options.sdkGlobalFolders` | string[] | `sdk_global_folders` |
| `options.validateCanonicalizers` | bool | `validate_canonicalizers` |
| `options.enableStatistics` | bool | `enable_statistics` |

### 5.4 Sdk

| 字段 | 类型 | 含义 |
|---|---|---|
| `name` | `String` | SDK 名，参与 `FileSignature` 的 project 部分，例如 `etsSdk` |
| `path` | `String` | SDK 中 ets 目录的绝对路径 |
| `module_name` | `String` | 非空时按模块 SDK 处理，本轮构建会跳过 |

### 5.5 build_scene_config_from_project

```rust
pub fn build_scene_config_from_project(
    project: &str,
    ohos_sdk_home: Option<&str>,
    options: Option<&Value>,
) -> SceneConfig
```

按项目目录生成可直接构建的配置：项目名取目录 basename；SDK 从 `ohos_sdk_home` 推导，缺省读环境变量 `OHOS_SDK_HOME`，存在的候选目录为 `<home>/openharmony/ets`（名为 `etsSdk`）与 `<home>/hms/ets`（名为 `hmsSdk`）。

---

## 6. 模块级辅助函数与 dump

| 函数 | 说明 |
|---|---|
| `pub fn file_count(scene: &Scene) -> usize` | 场景内文件总数，含 SDK 与 built-in |
| `pub fn project_file_names(scene: &Scene) -> Vec<String>` | 项目文件名（相对项目根），不含 SDK |
| `pub fn dump_project_text(scene: &mut Scene) -> String` | 所有项目文件的 text IR 拼接 |
| `pub fn dump_project_dot(scene: &mut Scene) -> String` | 所有项目文件的 CFG DOT 拼接 |
| `pub fn try_build_scene_from_project_dir(scene: &mut Scene, config: &SceneConfig) -> Result<()>` | 等价于 `Scene::try_build_scene_from_project_dir` |
| `pub fn load_scene_config(config_path: &str) -> Result<SceneConfig>` | 读 JSON 配置并校验 `targetProjectDirectory` |
| `pub fn dump_file_to_ir(scene: &mut Scene, ark_file: &ArkFile) -> String` | 单文件 text IR |
| `pub fn dump_file_to_dot(scene: &mut Scene, ark_file: &ArkFile) -> String` | 单文件 CFG DOT |
| `pub fn dump_file_to_json(scene: &mut Scene, file: &ArkFile) -> String` | 单文件 JSON 模型 |
| `pub fn dump_scene_to_json(scene: &mut Scene) -> String` | 全部项目文件的 JSON 数组 |

### DumpFormat

| 变体 | 说明 |
|---|---|
| `Text` | 可读 ArkIR 文本 |
| `Dot` | CFG 的 Graphviz DOT |
| `Json` | 模型 JSON |

| 函数 | 说明 |
|---|---|
| `pub fn dump_file(scene: &mut Scene, file: &ArkFile, format: DumpFormat) -> Result<String>` | 按格式 dump 单个文件 |
| `pub fn dump_project(scene: &mut Scene, format: DumpFormat) -> Result<String>` | 按格式 dump 全部项目文件 |

当前三种格式的实现都返回 `Ok`；`Result` 是为后续可失败格式预留的签名。JSON 输出为初版，尚未与 TS golden 对齐。

---

## 7. 模型：ArkFile / ArkClass / ArkMethod / ArkField / ArkNamespace / ArkBody

### 7.1 ArkFile

| 字段 | 类型 | 含义 |
|---|---|---|
| `language` | `i32` | 文件语言标识（原始常量，见第 14 节） |
| `absolute_file_path` | `String` | 绝对路径 |
| `project_dir` | `String` | 所属项目或 SDK 根目录 |
| `source_code` | `Option<String>` | 源码文本（当前 Rust 路径不填充） |
| `line_starts` | `Option<Vec<u32>>` | 行首偏移 |
| `file_sig_id` | `i32` | `FileSignature` 的 id |
| `default_class_id` | `i32` | 默认类的 class sig id |
| `project_file` | `bool` | 是否项目文件，false 表示 SDK 或 built-in |
| `top_class_sig_ids` | `IndexSet<u32>` | 顶层类 id |
| `top_namespace_sig_ids` | `Vec<u32>` | 顶层命名空间 id |
| `anonymous_class_number` | `u32` | 匿名类计数 |
| `anonymous_namespace_number` | `u32` | 匿名命名空间计数 |
| `oh_package_json5_path` | `String` | 所属 oh-package.json5 路径 |
| `import_infos` | `Vec<ImportInfo>` | import 记录 |
| `export_infos` | `Vec<ExportInfo>` | export 记录 |

| 方法 | 说明 |
|---|---|
| `pub fn new(language: i32) -> ArkFile` | 新建空文件模型 |
| `pub fn get_file_sig_id(&self) -> i32` | 文件签名 id |
| `pub fn get_id(&self) -> i32` | 同 `get_file_sig_id` |
| `pub fn get_default_class_id(&self) -> i32` | 默认类 id |
| `pub fn is_project_file(&self) -> bool` | 是否项目文件 |
| `pub fn get_language(&self) -> i32` | 语言标识 |
| `pub fn get_file_signature<'a>(&self, reg: &'a Registry) -> &'a FileSignature` | 文件签名 |
| `pub fn get_name(&self, reg: &Registry) -> String` | 文件名（相对） |
| `pub fn get_project_name(&self, reg: &Registry) -> String` | 所属项目或 SDK 名 |
| `pub fn get_top_class_sig_ids(&self) -> &IndexSet<u32>` | 顶层类 id 集合 |
| `pub fn get_top_namespace_sig_ids(&self) -> &[u32]` | 顶层命名空间 id |
| `pub fn set_default_class_id(&mut self, id: i32)` | 设置默认类 |
| `pub fn set_language(&mut self, language: i32)` | 设置语言 |
| `pub fn add_ark_class(&mut self, cls: &ArkClass)` | 登记顶层类 id |
| `pub fn get_default_class(&self, reg: &Registry) -> Option<ArkClass>` | 取默认类 |
| `pub fn set_file_signature(&mut self, reg: &mut Registry, sig: &FileSignature)` | 登记签名并回写 `file_sig_id` |
| `pub fn set_file_path(&mut self, path: &str)` | 设置绝对路径 |
| `pub fn get_absolute_file_path(&self) -> &str` | 绝对路径 |
| `pub fn set_project_dir(&mut self, dir: &str)` | 设置项目或 SDK 根目录 |
| `pub fn get_project_dir(&self) -> &str` | 项目或 SDK 根目录 |
| `pub fn set_project_file(&mut self, v: bool)` | 标记是否项目文件 |
| `pub fn get_classes(&self, reg: &Registry) -> Vec<ArkClass>` | 顶层类，不含内部类 |
| `pub fn add_import_info(&mut self, info: ImportInfo)` | 追加 import 记录 |
| `pub fn get_import_infos(&self) -> Vec<ImportInfo>` | import 记录 |
| `pub fn add_export_info(&mut self, info: ExportInfo)` | 追加 export 记录 |
| `pub fn get_export_infos(&self) -> Vec<ExportInfo>` | export 记录 |
| `pub fn add_namespace(&mut self, ns_sig_id: i32)` | 登记顶层命名空间 |
| `pub fn get_namespaces(&self, reg: &Registry) -> Vec<ArkNamespace>` | 顶层命名空间 |

### 7.2 ArkClass

| 字段 | 类型 | 含义 |
|---|---|---|
| `base` | `BaseModel` | 修饰符、装饰器、tag 等公共模型数据 |
| `source_code` | `Option<String>` | 源码文本 |
| `origin_full_position` | `Option<FullPosition>` | 源码位置 |
| `declaring_file_id` | `i32` | 声明所在文件 |
| `declaring_namespace_sig_id` | `Option<i32>` | 声明所在命名空间 |
| `class_sig_id` | `i32` | 类签名 id |
| `default_method_sig_id` | `Option<u32>` | 默认方法 id |
| `instance_init_method_sig_id` | `Option<u32>` | 实例初始化块方法 |
| `static_init_method_sig_id` | `Option<u32>` | 静态初始化块方法 |
| `heritage_classes` | `IndexMap<String, Option<HeritageClassWithInfo>>` | 继承与实现关系 |
| `generic_type_ids` | `Option<Vec<u32>>` | 泛型形参类型 id |
| `real_type_ids` | `Option<Vec<u32>>` | 泛型实参类型 id |
| `method_name_index` | `IndexMap<String, Vec<u32>>` | 实例方法名到方法 id |
| `static_method_name_index` | `IndexMap<String, Vec<u32>>` | 静态方法名到方法 id |
| `extended_class_sig_ids` | `Vec<u32>` | 被继承的类 |
| `top_field_sig_ids` | `Vec<u32>` | 实例字段 id |
| `top_static_field_sig_ids` | `Vec<u32>` | 静态字段 id |
| `anonymous_method_number` | `u32` | 匿名方法计数 |
| `index_signature_number` | `u32` | 索引签名计数 |

| 方法 | 说明 |
|---|---|
| `pub fn new(declaring_file_id: i32, declaring_namespace_sig_id: Option<i32>) -> ArkClass` | 新建空类模型 |
| `pub fn get_category(&self) -> u32` | 类种类，取值见第 14 节 |
| `pub fn set_category(&mut self, category: u32)` | 设置类种类 |
| `pub fn set_modifiers(&mut self, modifiers: u32)` | 设置修饰符位图 |
| `pub fn set_decorators(&mut self, decorators: Vec<Decorator>)` | 设置装饰器 |
| `pub fn get_class_sig_id(&self) -> i32` | 类签名 id |
| `pub fn get_id(&self) -> i32` | 同 `get_class_sig_id` |
| `pub fn get_declaring_file_id(&self) -> i32` | 声明文件 id |
| `pub fn get_declaring_namespace_sig_id(&self) -> Option<i32>` | 声明命名空间 id |
| `pub fn get_signature<'a>(&self, reg: &'a Registry) -> &'a ClassSignature` | 类签名 |
| `pub fn get_name(&self, reg: &Registry) -> String` | 类名 |
| `pub fn is_default_ark_class(&self, reg: &Registry) -> bool` | 是否是文件默认类 |
| `pub fn is_declare(&self) -> bool` | 是否 declare 声明 |
| `pub fn get_origin_full_position(&self) -> Option<FullPosition>` | 源码位置 |
| `pub fn set_origin_full_position(&mut self, position: FullPosition)` | 设置源码位置 |
| `pub fn get_generic_type_ids(&self) -> Option<&[u32]>` | 泛型形参 |
| `pub fn get_real_type_ids(&self) -> Option<&[u32]>` | 泛型实参 |
| `pub fn set_generic_type_ids(&mut self, ids: Option<Vec<u32>>)` | 设置泛型形参 |
| `pub fn set_real_type_ids(&mut self, ids: Option<Vec<u32>>)` | 设置泛型实参 |
| `pub fn get_top_field_sig_ids(&self) -> &[u32]` | 实例字段 id |
| `pub fn get_top_static_field_sig_ids(&self) -> &[u32]` | 静态字段 id |
| `pub fn get_extended_class_sig_ids(&self) -> &[u32]` | 被继承类 id |
| `pub fn set_signature(&mut self, reg: &mut Registry, class_sig: &ClassSignature)` | 登记签名并回写 `class_sig_id` |
| `pub fn get_anonymous_method_number(&mut self) -> u32` | 取当前匿名方法序号并自增，注意需要 `&mut self` |
| `pub fn add_method(&mut self, reg: &mut Registry, method: &ArkMethod)` | 登记方法到 registry 与方法名索引 |
| `pub fn get_method_with_name(&self, reg: &Registry, name: &str) -> Option<ArkMethod>` | 按名取实例方法 |
| `pub fn get_static_method_with_name(&self, reg: &Registry, name: &str) -> Option<ArkMethod>` | 按名取静态方法 |
| `pub fn add_field(&mut self, field: &ArkField)` | 登记字段 id |
| `pub fn get_field_with_name(&self, reg: &mut Registry, name: &str) -> Option<ArkField>` | 按名取实例字段 |
| `pub fn get_static_field_with_name(&self, reg: &mut Registry, name: &str) -> Option<ArkField>` | 按名取静态字段 |
| `pub fn get_fields(&self, reg: &Registry) -> Vec<ArkField>` | 全部字段，静态在前 |
| `pub fn get_methods(&self, reg: &Registry, generated: bool) -> Vec<ArkMethod>` | 全部方法；`generated` 为 false 时过滤编译器生成方法 |
| `pub fn get_modifiers(&self) -> u32` | 修饰符位图 |
| `pub fn get_decorators(&self) -> Vec<Decorator>` | 装饰器 |
| `pub fn has_component_decorator(&self) -> bool` | 是否带组件类装饰器 |
| `pub fn get_super_class_name(&self) -> String` | 父类名；struct 无继承时返回 `CustomComponent` |
| `pub fn get_implemented_interface_names(&self) -> Vec<String>` | 实现的接口名 |

### 7.3 ArkMethod

| 字段 | 类型 | 含义 |
|---|---|---|
| `base` | `BaseModel` | 修饰符、装饰器、tag |
| `declaring_class_id` | `i32` | 声明类 |
| `outer_method_sig_id` | `Option<u32>` | 外层方法（闭包或嵌套函数） |
| `implement_sig_id` | `Option<u32>` | 实现签名 id |
| `declare_sig_ids` | `Option<Vec<u32>>` | 声明签名 id（重载） |
| `local_class_sig_ids` | `Option<IndexMap<String, u32>>` | 方法内局部类 |
| `impl_origin_full_position` | `Option<FullPosition>` | 实现位置 |
| `declare_origin_full_positions` | `Option<Vec<FullPosition>>` | 声明位置 |
| `generic_type_ids` | `Option<Vec<u32>>` | 泛型形参 |
| `source_code` | `Option<String>` | 源码文本 |
| `body` | `Option<ArkBody>` | 方法体 |
| `captured_globals` | `IndexMap<String, u32>` | 引用到的全局名到类型 id |

| 方法 | 说明 |
|---|---|
| `pub fn new(declaring_class_id: i32) -> ArkMethod` | 新建空方法模型 |
| `pub fn get_declaring_class_id(&self) -> i32` | 声明类 id |
| `pub fn get_implement_sig_id(&self) -> Option<u32>` | 实现签名 id |
| `pub fn get_declare_sig_ids(&self) -> Option<&[u32]>` | 声明签名 id |
| `pub fn get_outer_method_sig_id(&self) -> Option<u32>` | 外层方法 id |
| `pub fn get_method_sig_id(&self) -> Option<u32>` | 方法签名 id，即 `Scene::get_method` 的入参 |
| `pub fn get_signature<'a>(&self, reg: &'a Registry) -> Option<&'a MethodSignature>` | 方法签名，优先实现签名 |
| `pub fn get_name(&self, reg: &Registry) -> String` | 方法名 |
| `pub fn get_return_type_id(&self, reg: &Registry) -> u32` | 返回类型 id |
| `pub fn get_parameters(&self, reg: &Registry) -> Vec<MethodParameter>` | 形参列表 |
| `pub fn get_decorators(&self) -> Vec<Decorator>` | 装饰器 |
| `pub fn get_body(&self) -> Option<&ArkBody>` | 方法体 |
| `pub fn set_body(&mut self, body: ArkBody)` | 设置方法体 |
| `pub fn get_impl_origin_full_position(&self) -> Option<FullPosition>` | 实现位置 |
| `pub fn set_impl_origin_full_position(&mut self, position: FullPosition)` | 设置实现位置 |
| `pub fn get_generic_type_ids(&self) -> Option<&[u32]>` | 泛型形参 |
| `pub fn set_generic_type_ids(&mut self, ids: Option<Vec<u32>>)` | 设置泛型形参 |
| `pub fn is_generated(&self) -> bool` | 是否编译器生成 |
| `pub fn set_generated(&mut self, v: bool)` | 标记编译器生成 |
| `pub fn get_asterisk_token(&self) -> bool` | 是否带生成器方法标记 |
| `pub fn set_asterisk_token(&mut self, v: bool)` | 设置生成器方法标记 |
| `pub fn get_question_token(&self) -> bool` | 是否可选方法 |
| `pub fn set_question_token(&mut self, v: bool)` | 设置可选方法标记 |
| `pub fn is_static(&self) -> bool` | 是否静态方法 |
| `pub fn set_modifiers(&mut self, modifiers: u32)` | 设置修饰符位图 |
| `pub fn set_decorators(&mut self, decorators: Vec<Decorator>)` | 设置装饰器 |
| `pub fn get_modifiers(&self) -> u32` | 修饰符位图 |
| `pub fn set_declare_signatures(&mut self, reg: &mut Registry, signatures: Vec<MethodSignature>)` | 登记声明签名（重载） |
| `pub fn set_implementation_signature(&mut self, reg: &mut Registry, signature: MethodSignature)` | 登记实现签名 |
| `pub fn get_declare_signatures(&self, reg: &Registry) -> Option<Vec<MethodSignature>>` | 声明签名 |
| `pub fn get_implementation_signature(&self, reg: &Registry) -> Option<MethodSignature>` | 实现签名 |
| `pub fn get_declare_origin_full_positions(&self) -> Option<&[FullPosition]>` | 声明位置 |
| `pub fn set_declare_origin_full_positions(&mut self, positions: Vec<FullPosition>)` | 设置声明位置 |
| `pub fn get_declare_signature_index(&self, reg: &Registry, target: &MethodSignature) -> i32` | 目标声明签名的下标，找不到返回 -1 |
| `pub fn validate(&self, reg: &Registry) -> bool` | 签名与位置是否自洽，两者全空即无效 |

### 7.4 ArkField

| 字段 | 类型 | 含义 |
|---|---|---|
| `base` | `BaseModel` | 修饰符、装饰器、tag |
| `declaring_class_id` | `i32` | 声明类 |
| `field_sig_id` | `i32` | 字段签名 id |
| `origin_full_position` | `FullPosition` | 源码位置 |
| `source_code` | `Option<String>` | 源码文本 |
| `initializer` | `Vec<u32>` | 初始化语句 id |

| 方法 | 说明 |
|---|---|
| `pub fn new(declaring_class_id: i32) -> ArkField` | 新建空字段模型 |
| `pub fn get_category(&self) -> u32` | 字段种类标记 |
| `pub fn set_category(&mut self, category: u32)` | 设置字段种类 |
| `pub fn get_field_sig_id(&self) -> i32` | 字段签名 id |
| `pub fn get_id(&self) -> i32` | 同 `get_field_sig_id` |
| `pub fn get_declaring_class_id(&self) -> i32` | 声明类 id |
| `pub fn get_signature<'a>(&self, reg: &'a Registry) -> &'a FieldSignature` | 字段签名 |
| `pub fn get_name(&self, reg: &Registry) -> String` | 字段名 |
| `pub fn get_type_id(&self, reg: &Registry) -> u32` | 字段类型 id |
| `pub fn get_modifiers(&self) -> u32` | 修饰符位图 |
| `pub fn get_decorators(&self) -> Vec<Decorator>` | 装饰器 |
| `pub fn set_signature(&mut self, reg: &mut Registry, field_sig: &FieldSignature)` | 登记签名并回写 `field_sig_id` |
| `pub fn is_static(&self) -> bool` | 是否静态字段 |
| `pub fn add_modifier(&mut self, modifier: u32)` | 追加修饰符位 |
| `pub fn set_decorators(&mut self, decorators: Vec<Decorator>)` | 设置装饰器 |
| `pub fn set_question_token(&mut self, v: bool)` | 设置可选标记 |
| `pub fn set_exclamation_token(&mut self, v: bool)` | 设置确定赋值标记 |
| `pub fn get_question_token(&self) -> bool` | 是否可选 |
| `pub fn get_exclamation_token(&self) -> bool` | 是否确定赋值 |
| `pub fn set_origin_full_position(&mut self, position: FullPosition)` | 设置源码位置 |
| `pub fn get_origin_full_position(&self) -> FullPosition` | 源码位置 |
| `pub fn get_initializer(&self) -> &[u32]` | 初始化语句 id |
| `pub fn set_initializer(&mut self, initializer: Vec<u32>)` | 设置初始化语句 |
| `pub fn is_public(&self, reg: &Registry) -> bool` | 是否 public |
| `pub fn clear_all_references(&mut self)` | 清空 initializer、declaring_class_id、source_code |

### 7.5 ArkNamespace

| 字段 | 类型 | 含义 |
|---|---|---|
| `base` | `BaseModel` | 修饰符、装饰器、tag |
| `source_codes` | `Option<Vec<String>>` | 各声明处源码 |
| `origin_full_positions` | `Vec<FullPosition>` | 各声明位置 |
| `declaring_file_id` | `i32` | 声明文件 |
| `declaring_namespace_sig_id` | `Option<i32>` | 外层命名空间 |
| `namespace_sig_id` | `i32` | 命名空间签名 id |
| `export_infos` | `IndexMap<String, ExportInfo>` | export 记录 |
| `default_class_sig_id` | `i32` | 默认类 id |
| `top_class_sig_ids` | `Vec<u32>` | 顶层类 |
| `top_namespace_sig_ids` | `Vec<u32>` | 顶层子命名空间 |
| `anonymous_class_number` | `u32` | 匿名类计数 |
| `anonymous_namespace_number` | `u32` | 匿名命名空间计数 |

| 方法 | 说明 |
|---|---|
| `pub fn new(declaring_file_id: i32, declaring_namespace_sig_id: Option<i32>) -> ArkNamespace` | 新建空命名空间模型 |
| `pub fn get_namespace_sig_id(&self) -> i32` | 签名 id |
| `pub fn get_id(&self) -> i32` | 同 `get_namespace_sig_id` |
| `pub fn get_declaring_file_id(&self) -> i32` | 声明文件 |
| `pub fn get_declaring_namespace_sig_id(&self) -> Option<i32>` | 外层命名空间 |
| `pub fn get_default_class_sig_id(&self) -> i32` | 默认类 id |
| `pub fn get_signature<'a>(&self, reg: &'a Registry) -> &'a NamespaceSignature` | 命名空间签名 |
| `pub fn get_name(&self, reg: &Registry) -> String` | 命名空间名 |
| `pub fn get_top_class_sig_ids(&self) -> &[u32]` | 顶层类 id |
| `pub fn get_top_namespace_sig_ids(&self) -> &[u32]` | 顶层子命名空间 id |
| `pub fn add_ark_class(&mut self, cls: &ArkClass)` | 登记顶层类 |
| `pub fn get_classes(&self, reg: &Registry) -> Vec<ArkClass>` | 顶层类 |
| `pub fn get_default_class(&self, reg: &Registry) -> Option<ArkClass>` | 默认类 |
| `pub fn add_namespace(&mut self, ns_sig_id: i32)` | 登记子命名空间 |
| `pub fn get_namespaces(&self, reg: &Registry) -> Vec<ArkNamespace>` | 子命名空间 |
| `pub fn add_export_info(&mut self, info: ExportInfo)` | 追加 export 记录 |
| `pub fn get_export_infos(&self) -> Vec<ExportInfo>` | export 记录 |
| `pub fn get_modifiers(&self) -> u32` | 修饰符位图 |
| `pub fn set_modifiers(&mut self, modifiers: u32)` | 设置修饰符位图 |
| `pub fn is_exported(&self) -> bool` | 是否 export 声明 |

### 7.6 ArkBody

| 字段 | 类型 | 含义 |
|---|---|---|
| `locals` | `IndexMap<String, u32>` | 局部变量名到值 id |
| `used_globals` | `Option<IndexMap<String, u32>>` | 使用的全局名到类型 id |
| `cfg` | `Option<u32>` | `Scene::cfgs` 的下标 |
| `alias_type_map` | `Option<IndexMap<String, (u32, u32)>>` | 别名类型到类型 id 与语句 id |
| `traps` | `Option<Vec<Trap>>` | try/catch 区间 |

| 方法 | 说明 |
|---|---|
| `pub fn new(locals: IndexMap<String, u32>, cfg: u32) -> ArkBody` | 用局部变量表与 CFG 下标构造 |
| `pub fn get_locals(&self) -> &IndexMap<String, u32>` | 局部变量表 |
| `pub fn add_local(&mut self, name: &str, local: u32)` | 登记局部变量 |
| `pub fn get_cfg(&self) -> Option<u32>` | CFG 下标 |
| `pub fn set_cfg(&mut self, cfg: u32)` | 设置 CFG 下标 |
| `pub fn get_traps(&self) -> Option<&[Trap]>` | trap 区间 |
| `pub fn set_alias_type(&mut self, name: &str, alias_type_id: u32, stmt: u32)` | 记录别名类型 |
| `pub fn clear_all_references(&mut self)` | 清空所有引用数据 |

---

## 8. IR：IrArena / Stmt / StmtKind / ValueData

IR 采用 arena 加整数 id：值与语句的 id 分别是 `IrArena::values`、`IrArena::stmts` 的下标，从 0 开始。语句通过 id 引用值，CFG 通过 id 引用语句。

```rust
pub struct IrArena {
    pub values: Vec<ValueData>,
    pub stmts: Vec<Stmt>,
}
```

`values` 是值与表达式的 arena，`stmts` 是语句的 arena，下标即 id。

| 方法 | 说明 |
|---|---|
| `pub fn new() -> IrArena` | 空 arena |
| `pub fn add_value(&mut self, v: ValueData) -> u32` | 追加值，返回 id |
| `pub fn add_stmt(&mut self, kind: StmtKind) -> u32` | 追加语句，返回 id |
| `pub fn clone_stmt(&mut self, id: u32) -> u32` | 克隆语句（连同值）并返回新 id |
| `pub fn value(&self, id: u32) -> &ValueData` | 取值的不可变引用 |
| `pub fn value_mut(&mut self, id: u32) -> &mut ValueData` | 取值的可变引用 |
| `pub fn stmt(&self, id: u32) -> &Stmt` | 取语句 |
| `pub fn stmt_mut(&mut self, id: u32) -> &mut Stmt` | 取语句可变引用 |
| `pub fn value_uses(&self, id: u32, acc: &mut Vec<u32>)` | 收集该值及其子孙被引用的值 id |
| `pub fn stmt_uses(&self, id: u32, acc: &mut Vec<u32>)` | 收集语句引用的值 id |
| `pub fn stmt_def(&self, id: u32) -> Option<u32>` | 语句定义的值，仅 `Assign` 有 |
| `pub fn stmt_is_branch(&self, id: u32) -> bool` | 是否分支语句，仅 `If` |
| `pub fn stmt_expected_successor_count(&self, id: u32) -> u32` | 期望后继块数：`If` 为 2，`Return` 为 0，其余为 1 |
| `pub fn value_to_string(&self, reg: &Registry, id: u32, string_type_id: u32) -> String` | 渲染值；`string_type_id` 取 `reg.string_type_id()` |
| `pub fn stmt_to_string(&self, reg: &Registry, id: u32, string_type_id: u32) -> String` | 渲染语句为单行 ArkIR |

### Stmt

```rust
pub struct Stmt {
    pub common: StmtCommon,
    pub kind: StmtKind,
}
```

`common` 存放语句位置等附属信息，`kind` 是语句形态。

### StmtKind

| 变体 | 形态 | 含义 |
|---|---|---|
| `Assign` | `{ left: u32, right: u32 }` | 赋值与 phi |
| `Invoke` | `{ invoke_expr: u32 }` | 调用 |
| `If` | `{ condition_expr: u32 }` | 分支 |
| `Return` | `{ op: u32 }` | 带值返回 |
| `ReturnVoid` | — | 空返回 |
| `Throw` | `{ op: u32 }` | 抛出 |
| `Dummy` | `{ marker: String }` | 占位语句 |
| `AliasTypeDefine` | `{ alias_type_id, right_type_id, modifiers, import_rhs }` | 类型别名定义 |

### ValueData

| 变体 | 说明 |
|---|---|
| `Local(LocalData)` | 局部变量 |
| `Constant(Constant)` | 常量 |
| `ArrayRef { base, index }` | 数组元素访问 |
| `InstanceFieldRef { base, field, dynamic }` | 实例字段访问 |
| `StaticFieldRef { field }` | 静态字段访问 |
| `ParameterRef { index, param_type_id }` | 形参引用 |
| `ThisRef { type_id }` | this |
| `CaughtExceptionRef { type_id }` | catch 捕获的异常 |
| `ClosureFieldRef { base, field_name, type_id }` | 闭包捕获字段 |
| `GlobalRef { name, reference, used_stmts }` | 全局符号引用 |
| `InstanceInvokeExpr { base, invoke }` | 实例方法调用 |
| `StaticInvokeExpr { invoke }` | 静态方法调用 |
| `PtrInvokeExpr { ptr, invoke }` | 函数指针调用 |
| `ConditionExpr { binop }` | 条件表达式 |
| `NormalBinopExpr { binop }` | 普通二元表达式 |
| `NewExpr { class_type_id }` | new 对象 |
| `NewArrayExpr { base_type_id, size, from_literal }` | new 数组 |
| `DeleteExpr { field }` | delete 字段 |
| `AwaitExpr { promise }` | await |
| `YieldExpr { yield }` | yield |
| `TypeOfExpr { op }` | typeof |
| `InstanceOfExpr { op, check_type_id }` | instanceof |
| `CastExpr { op, cast_type_id }` | 类型断言 |
| `PhiExpr { phi_args }` | phi 节点 |
| `UnopExpr { unop }` | 一元表达式 |

`LocalData`、`InvokeExprData`、`BinopExprData`、`StmtCommon` 可通过 `arkanalyzer::api::ir` 引用；`Constant` 位于 `arkanalyzer_core::base::constant`，尚未重导出（见第 14 节）。

---

## 9. CFG：Cfg / BasicBlock

```rust
pub struct Cfg {
    pub blocks: Vec<BasicBlock>,
    pub block_order: Vec<u32>,
    pub stmt_to_block: HashMap<u32, u32>,
    pub starting_stmt: Option<u32>,
    pub def_use_chains: Vec<DefUseChain>,
    pub removed_blocks: HashSet<u32>,
    pub entry_block: u32,
    pub block_remap: HashMap<u32, u32>,
    pub for_of_spliced: HashMap<u32, usize>,
}
```

| 字段 | 含义 |
|---|---|
| `blocks` | 块表，块 id 是下标 |
| `block_order` | 遍历顺序，`get_blocks` 返回的是它 |
| `stmt_to_block` | 语句到块的反查表，构建结束时被清空 |
| `starting_stmt` | 起始语句 id |
| `def_use_chains` | 过程内 def-use 链 |
| `removed_blocks` | 已被删除的块 |
| `entry_block` | 入口块 id |
| `block_remap` | 块重映射，构建结束时被清空 |
| `for_of_spliced` | `for...of` 展开记录，构建结束时被清空 |

| 方法 | 说明 |
|---|---|
| `pub fn new() -> Cfg` | 空 CFG |
| `pub fn add_block(&mut self, block: BasicBlock) -> u32` | 追加块，写 `stmt_to_block` 与 `block_order`，返回块 id |
| `pub fn block(&self, id: u32) -> &BasicBlock` | 取块，越界会 panic |
| `pub fn block_mut(&mut self, id: u32) -> &mut BasicBlock` | 取块可变引用 |
| `pub fn get_blocks(&self) -> &[u32]` | 遍历顺序的块 id，即 `block_order` |
| `pub fn get_stmts(&self) -> Vec<u32>` | 按 `block_order` 展开所有语句 id |
| `pub fn get_starting_block(&self) -> Option<u32>` | 起始块；依赖 `stmt_to_block`，构建后被清空则返回 `None` |
| `pub fn set_starting_stmt(&mut self, stmt: u32)` | 设置起始语句 |
| `pub fn update_stmt_to_block(&mut self, block: u32, changed: &[u32])` | 重建语句到块的映射 |
| `pub fn insert_after(&mut self, to_insert: &[u32], point: u32) -> usize` | 在语句后插入，返回插入位置；找不到 point 返回 0 |
| `pub fn insert_before(&mut self, to_insert: &[u32], point: u32) -> usize` | 在语句前插入 |
| `pub fn remove(&mut self, stmt: u32)` | 删除语句 |
| `pub fn link_basic_block(&mut self, predecessor: u32, successor: u32)` | 连接前驱与后继 |
| `pub fn unlink_basic_block(&mut self, predecessor: u32, successor: u32)` | 断开连接 |
| `pub fn link_exceptional_basic_block(&mut self, predecessor: u32, exceptional_successor: u32)` | 连接异常边 |
| `pub fn link_predecessors_of_basic_block(&mut self, block: u32, predecessors: &[u32])` | 批量设置前驱 |
| `pub fn replace_basic_block_in_predecessors(&mut self, old: u32, new: u32)` | 用 new 替换前驱中的 old |
| `pub fn unlink_predecessors_of_basic_block(&mut self, block: u32)` | 断开所有前驱 |
| `pub fn unlink_successors_of_basic_block(&mut self, block: u32)` | 断开所有后继 |
| `pub fn unlink_predecessors_and_successors_of_basic_block(&mut self, block: u32)` | 同时断开前驱与后继 |
| `pub fn prune_basic_block(&mut self, block: u32) -> bool` | 只有一个后继时合并或删除该块，多后继返回 false |
| `pub fn get_unreachable_blocks(&self) -> Vec<u32>` | 从起始块不可达的块 |
| `pub fn topological_sort_block_order(&mut self)` | 按可达顺序重排 `block_order` |

### BasicBlock

| 字段 | 类型 | 含义 |
|---|---|---|
| `id` | `i32` | 块编号 |
| `stmts` | `Vec<u32>` | 语句 id 序列 |
| `predecessor_blocks` | `Vec<u32>` | 前驱块 |
| `successor_blocks` | `Vec<u32>` | 后继块 |
| `exceptional_successor_blocks` | `Option<Box<Vec<u32>>>` | 异常后继 |
| `exceptional_predecessor_blocks` | `Option<Box<Vec<u32>>>` | 异常前驱 |

| 方法 | 说明 |
|---|---|
| `pub fn new() -> BasicBlock` | 空块 |
| `pub fn add_stmt(&mut self, stmt: u32)` | 追加语句 |
| `pub fn add_head(&mut self, stmts: &[u32])` | 在头部插入 |
| `pub fn add_tail(&mut self, stmts: &[u32])` | 在尾部插入 |
| `pub fn get_head(&self) -> Option<u32>` | 首条语句 |
| `pub fn get_tail(&self) -> Option<u32>` | 末条语句 |
| `pub fn insert_after(&mut self, to_insert: &[u32], point: u32) -> usize` | 在语句后插入，返回位置 |
| `pub fn insert_before(&mut self, to_insert: &[u32], point: u32) -> usize` | 在语句前插入，返回位置 |
| `pub fn remove(&mut self, stmt: u32)` | 删除语句 |
| `pub fn remove_head(&mut self)` | 删除首条语句 |
| `pub fn remove_tail(&mut self)` | 删除末条语句 |
| `pub fn add_successor_block(&mut self, block: u32)` | 追加后继 |
| `pub fn add_predecessor_block(&mut self, block: u32)` | 追加前驱 |
| `pub fn remove_successor_block(&mut self, block: u32) -> bool` | 删除后继，返回是否存在 |
| `pub fn remove_predecessor_block(&mut self, block: u32) -> bool` | 删除前驱，返回是否存在 |
| `pub fn add_exceptional_successor_block(&mut self, block: u32)` | 追加异常后继 |
| `pub fn add_exceptional_predecessor_block(&mut self, block: u32)` | 追加异常前驱 |

---

## 10. 类型：TypeData / type_to_string

```rust
pub fn type_to_string(reg: &Registry, type_id: u32) -> String
```

把类型 id 渲染成 ArkTS 风格字符串。类型存放在 `Registry` 的 type canonicalizer 中，`TypeData` 是它的枚举表示，共 24 个变体：

| 变体 | 说明 |
|---|---|
| `Any`、`Unknown`、`Boolean`、`Number`、`BigInt`、`String`、`Null`、`Undefined`、`Void`、`Never` | 基础类型 |
| `Literal { literal }` | 字面量类型 |
| `UnclearReference { name, real_generic_type_ids }` | 尚未解析的引用 |
| `Union { type_ids, curr_type_id }` | 联合类型 |
| `Intersection { type_ids }` | 交叉类型 |
| `Array { base_type_id, dimension, readonly_flag }` | 数组 |
| `Tuple { type_ids, readonly_flag }` | 元组 |
| `Class { identity_sig_key, class_sig_id, temp_sig_id, real_generic_type_ids }` | 类实例类型 |
| `Generic { name, default_type_id, constraint_id, index }` | 泛型形参 |
| `Function { identity_sig_key, method_sig_id, temp_sig_id, real_generic_type_ids }` | 函数类型 |
| `Closure { identity_sig_key, method_sig_id, temp_sig_id, real_generic_type_ids, lexical_env_type_id }` | 闭包类型 |
| `Keyof { op_type_id }` | keyof |
| `TypeQuery { ... }` | typeof 类型 |
| `AliasType { ... }` | 类型别名 |
| `LexicalEnv { ... }` | 词法环境，用于闭包捕获 |

| 方法 | 说明 |
|---|---|
| `pub fn is_unclear(&self, reg: &Registry) -> bool` | 是否仍是未解析类型，会检查嵌套子类型 |
| `pub fn for_each_held_type_id(&self, reg: &Registry, f: &mut dyn FnMut(u32))` | 遍历该类型直接持有的子类型 id |

---

## 11. 签名

签名都做了 canonicalize 去重：相同签名只有一个 id，模型通过 id 引用签名。

| 类型 | 关键字段 | 方法 |
|---|---|---|
| `FileSignature` | `project_name: String`、`file_name: String`、`hash_code: u32` | `new`、`is_unclear`、`to_string_repr` |
| `ClassSignature` | `class_name: String`、`declaring_file_sig_id: i32`、`declaring_namespace_sig_id: Option<i32>`、`hash_code: u32` | `new`、`get_class_name`、`is_unclear`、`to_string_repr` |
| `NamespaceSignature` | `namespace_name: String`、`declaring_file_sig_id: i32`、`declaring_namespace_sig_id: Option<i32>`、`hash_code: u32` | `new`、`is_unclear`、`to_string_repr` |
| `MethodSignature` | `method_sub_signature: MethodSubSignature`、`declaring_class_sig_id: i32`、`declaring_class_temp_sig_id: Option<u32>`、`hash_code: u32` | `new`、`is_unclear`、`is_match`、`to_string_repr` |
| `MethodSubSignature` | `method_name: String`、`parameters: Vec<MethodParameter>`、`return_type_id: u32`、`static_flag: bool` | `new`、`value_equals`、`to_string_repr` |
| `FieldSignature` | `field_name: String`、`type_id: u32`、`static_flag: bool`、`declaring_class_sig_id: Option<i32>`、`declaring_namespace_sig_id: Option<i32>`、`declaring_class_temp_sig_id: Option<u32>`、`hash_code: u32` | `new_class`、`is_unclear`、`to_string_repr` |

完整签名：

| 方法 | 说明 |
|---|---|
| `pub fn new(project_name: &str, file_name: &str) -> FileSignature` | 文件签名 |
| `pub fn new(class_name: &str, declaring_file_sig_id: i32, declaring_namespace_sig_id: Option<i32>) -> ClassSignature` | 类签名 |
| `pub fn new(namespace_name: &str, declaring_file_sig_id: i32, declaring_namespace_sig_id: Option<i32>) -> NamespaceSignature` | 命名空间签名 |
| `pub fn new(declaring_class_sig_id: i32, method_sub_signature: MethodSubSignature, declaring_class_temp_sig_id: Option<u32>) -> MethodSignature` | 方法签名 |
| `pub fn new(method_name: &str, parameters: Vec<MethodParameter>, return_type_id: u32, static_flag: bool) -> MethodSubSignature` | 方法子签名 |
| `pub fn new_class(field_name: &str, declaring_class_sig_id: i32, type_id: u32, static_flag: bool, declaring_class_temp_sig_id: Option<u32>) -> FieldSignature` | 类字段签名 |
| `pub fn is_unclear(&self) -> bool` | 是否未解析，各类签名均提供 |
| `pub fn get_class_name(&self) -> &str` | 类名 |
| `pub fn is_match(&self, other: &MethodSignature) -> bool` | 两个方法签名是否匹配 |
| `pub fn value_equals(&self, other: &MethodSubSignature) -> bool` | 子签名按值比较 |
| `pub fn to_string_repr(&self, reg: &Registry) -> String` | 渲染成字符串 |
| `pub fn to_string_repr(&self, reg: &Registry, ptr_name: Option<&str>) -> String` | 子签名渲染，`ptr_name` 用于函数指针场景 |

`FileSignature::to_string_repr` 是唯一不接收 `Registry` 的版本；其余签名渲染都需要 registry 把 id 解析成名字。

---

## 12. 错误：ArkError / Result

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

| 变体 | 触发场景 |
|---|---|
| `Config` | 项目目录为空、配置文件缺字段、JSON 非法 |
| `Io` | 目录或文件不存在、读写失败 |
| `Parse` | 严格模式下源文件解析诊断，含位置信息 |
| `Unsupported` | 未迁移能力被调用；不会静默降级 |
| `InvalidHandle` | N-API 句柄无效，Rust 侧不产生 |
| `Internal` | 内部不变量被破坏 |

`ArkError` 实现 `Display` 与 `std::error::Error`，可直接用 `?` 转换到 `Box<dyn std::error::Error>`。

---

## 13. prelude

`arkanalyzer::prelude` 一次性导入常用项：

```rust
use arkanalyzer::prelude::*;

// 等价于分别导入：
// ArkError, Result
// BasicBlock, Cfg
// SceneConfig, SceneOptions, build_scene_config_from_project
// ArkClass, ArkField, ArkFile, ArkMethod, ArkNamespace
// DumpFormat, dump_file, dump_project
// Scene, dump_project_dot, dump_project_text, file_count, load_scene_config,
// project_file_names, try_build_scene_from_project_dir
// ClassSignature, FieldSignature, FileSignature, MethodSignature,
// MethodSubSignature, NamespaceSignature
// TypeData, type_to_string
// dump_file_to_dot, dump_file_to_ir, dump_file_to_json, dump_scene_to_json
```

---

## 14. 调用图与 RTA

### 14.1 入口

| 函数 | 说明 |
|---|---|
| `cha_call_graph(&scene)` | 类层次调用图：每条调用语句连到声明的目标方法（静态调用 `Direct`，实例调用按目标声明类分 `Virtual` / `Interface`） |
| `rta_call_graph(&scene)` | 全程序 RTA 调用图：实例分派语句只连**已实例化**的目标，构造器与静态调用保留为 `Direct` |
| `rta_call_graph_from_entries(&scene, entries)` | 从给定方法签名 id 出发的 RTA，只有可达方法贡献实例化集合与分派边 |
| `build_call_graph` / `build_rta_call_graph` / `analyze_rta` / `run_rta` / `apply_rta` / `pick_entries` | 底层入口；`run_rta` 返回增量（`RtaResult`），`apply_rta` 可并回已有图，`pick_entries` 优先 `main`、否则退化为所有有 CFG 的方法 |
| `call_graph_json(&graph)` | `{ entries, nodes, edges }`，节点含 `kind`（`real`/`virtual`）与 `sdk`，边含 `caller`/`callee`/`stmt`/`kind` |
| `call_graph_dot(&graph)` | DOT，边标签为 `call` / `virtual` / `interface` |
| `call_graph_stats(&graph)` | `CallGraphStats`：节点数、边数、`direct/virtual/interface` 边数、SDK 节点数、virtual 节点数 |
| `CallGraph::add_dummy_main(entries)` | 造出 `@dummyMain` virtual 根并连到入口（对应 TS `DummyMainCreater`），返回其节点 id |

```rust
use arkanalyzer::{Scene, SceneConfig, rta_call_graph, call_graph_json};

let mut config = SceneConfig::new(None);
config.build_from_project_dir("path/to/project", &[]);
let mut scene = Scene::new();
scene.build_scene_from_project_dir(&config);
scene.infer_types(1);

let graph = rta_call_graph(&scene);
println!("{}", call_graph_json(&graph));
```

### 14.2 图模型

- `CallGraph`：节点 `(方法签名 id → CallGraphNode { signature, kind, is_sdk })`、调用点 `CallSite { caller, callee, stmt, kind }`；查询 `get_callees` / `get_callers` / `get_call_sites_of(caller)` / `call_sites_at_stmt` / `get_invoke_stmts_of` / `get_call_pairs` / `has_edge` / `edge_kind_counts` / `entries` / `set_entries` / `detect_reachable`。
- 边类型 `CallEdgeKind`：`Direct`（静态调用、`new`、可解析的函数指针目标）、`Virtual`、`Interface`。同一 `(caller, callee, stmt, kind)` 去重。
- 未解析调用（`method_sig_id < 0`）保留为 `CallGraphNodeKind::Virtual` 节点，id 为负数，签名文本取调用表达式的声明签名（常见 `@%unk/%unk: %unk.foo()`）。
- 顶层函数落在默认类 `%dflt` 中，签名形如 `@proj/main.ts: %dflt.main()`。

### 14.3 RTA 语义要点

- 类身份按类签名 id；命名空间内的类需要 `Scene::get_all_classes()`（`get_classes()` 只含顶层类），调用图与 RTA 内部已使用前者。
- `Callback<T>` 形参、函数类型实参、形参转发、字段回调（`this.cb = fn` / `this.cb()`）与闭包捕获都参与回调绑定，回调边记为 `Virtual`。
- 数组字面量视为 `Array` 实例，因此 `array.push(...)` 这类内建调用能通过实例化闸门。
- 已知限制：无指针分析、无 CG 统计（`CGStat`）、无 `DummyMainCreater`；SDK 接收者类型缺失时只能保留 virtual 节点。

---

## 15. 使用约定与已知限制

**不变性与克隆成本。** `Scene::get_*`、`ArkClass::get_methods`、`ArkFile::get_classes` 都返回克隆值。遍历大工程时优先批量获取一次并复用，避免在循环里反复查询。

**`&mut Scene` 的边界。** 经 `Scene` 的 `dump_*` 与 `infer_types` 需要 `&mut Scene`：前者会在 registry 里登记字符串类型，后者改写值与签名。`IrArena::value_to_string` 这类不登记新类型的接口只要求 `&Registry`。

**构建后 CFG 映射被清空。** 见 [4.3](#43-构建语义)：`stmt_to_block`、`block_remap`、`for_of_spliced` 在构建结束时清空以省内存，需要按语句改写 CFG 时先重建映射。

**未从门面重导出的类型。** 下列类型出现在公共签名里，但没有通过 `arkanalyzer::*` 重导出：`Registry`、`BaseModel`、`Decorator`、`FullPosition`、`Trap`、`Constant`、`ImportInfo`、`ExportInfo`。多数场景不需要写出这些类型，例如传 `&scene.registry` 无需命名 `Registry`；若确实需要，目前只能依赖 `arkanalyzer-core`，后续会把它们补进门面。

**枚举常量。** `ArkFile::language`、`ArkClass::get_category`、`get_modifiers` 返回原始 `i32` 或 `u32`，对应的常量模块（语言、类种类、修饰符 tag）尚未重导出。类种类当前取值：0 class、1 struct、2 interface、3 enum、4 type literal、5 object、6 union。

**能力范围。** 已覆盖项目扫描、SDK 声明加载、模型与 IR 与 CFG 构建、text IR 与 DOT 输出、初版 JSON、初版类型推导、调用图（CHA / RTA）与其 JSON / DOT 导出。未覆盖指针分析、VFG、dataflow、SSA、C++ 前端；这些能力不会静默降级，而是返回 `Unsupported`。与 TS 实现的差异见 [m1-parity-gaps.md](m1-parity-gaps.md)。

**线程。** `Scene` 是 `Send + Sync`，但所有修改入口都要求 `&mut`，常规用法是单线程构建、构建后只读共享。

---

## 16. 生成 rustdoc

完整签名、源码跳转与 trait 实现以 rustdoc 为准。在 `rust/` 目录执行：

```bash
cargo xtask doc              # 只出对外 API（arkanalyzer 一个 crate）
cargo xtask doc --open       # 生成后直接打开
cargo xtask doc --workspace  # 连同 core / parser / cli / napi / tests 出整仓文档
```

入口：`rust/target/doc/arkanalyzer/index.html`。

`cargo xtask doc` 会先清空 `target/doc`，只构建 `arkanalyzer` 这一个 crate，因此产物里不会出现内部 crate。实现细节：内部 crate 的类型在门面签名里以纯文本渲染（不产生跨 crate 链接），所以单 crate 构建本身是自洽的；需要点开 `Registry` 这类内部类型时才用 `--workspace`。

文档完整性由 `crates/arkanalyzer/src/lib.rs` 的 `#![warn(missing_docs)]` 把关，当前构建无缺失文档告警。
