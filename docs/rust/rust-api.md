# Rust API 概览

对外稳定入口是 `arkanalyzer` crate；`arkanalyzer-core`、`arkanalyzer-parser` 是内部实现 crate。

## 快速开始

```rust
use arkanalyzer::{Scene, SceneConfig};

let mut config = SceneConfig::new(None);
config.build_from_project_dir("path/to/project", &[]);

let mut scene = Scene::new();
scene.build_scene_from_project_dir(&config);

for name in arkanalyzer::project_file_names(&scene) {
    println!("{name}");
}
```

## 公共 API 分组

| 模块 | 内容 |
|---|---|
| `Scene` | 构建、查询、dump |
| `SceneConfig` / `SceneOptions` | 项目与 SDK 配置 |
| `ArkFile` / `ArkClass` / `ArkMethod` / `ArkField` | 模型 |
| `ArkBody` | 方法体 |
| `Cfg` / `BasicBlock` | 控制流图 |
| `IrArena` / `Stmt` / `ValueData` | IR |
| `TypeData` / `type_to_string` | 类型 |
| `FileSignature` / `ClassSignature` / `MethodSignature` | 签名 |
| `ArkError` / `Result` | 错误模型 |

## 查询、反向引用与源码

```rust
let file = scene.get_file_by_path("src/main.ts").expect("file");
let class = scene.get_class_with_name("Foo").expect("class");
let method = scene.get_method_with_name("bar").expect("method");

let declaring_file = class.get_declaring_ark_file(&scene.registry).expect("file");
let declaring_class = method.get_declaring_ark_class(&scene.registry).expect("class");
let code = method.get_code(&scene.registry).expect("source");

let cfg = method.get_cfg(&scene).expect("cfg");
let start = cfg.get_starting_block().expect("starting block");
```

- 文件：`get_file_by_sig` / `get_file_by_path` / `get_file_by_name`。
- 类/方法/命名空间：`get_class_with_name` / `get_method_with_name` / `get_namespace_with_name`。
- 类型：`Scene::get_type(id)` 返回 `Option<TypeData>`。
- 反向引用：`get_declaring_ark_file` / `get_declaring_ark_class` / `get_declaring_ark_namespace`。
- 源码：`ArkFile::get_code` / `ArkClass::get_code` / `ArkMethod::get_code` / `ArkNamespace::get_code`，行表用 `ArkFile::get_line_starts`。
- CFG：`ArkMethod::get_cfg(&scene)` 直达；构建收尾会释放 `stmt_to_block`，`get_starting_block`
  依赖缓存的起始块继续可用，需要按语句查询时调用 `Cfg::rebuild_stmt_maps()`。

## 模型编辑

```rust
scene.remove_method(method_id);
scene.remove_field(field_id);
scene.remove_class(class_id);
scene.remove_file(file_id);
scene.compact_occupied_memory();
```

删除会同步维护类的方法/字段索引与 canonicalizer；返回值表示模型是否存在（重复删除返回 `false`）。
`compact_occupied_memory` 在场景不再变动后收缩 IR、CFG 与模型索引的容量。

## 源码保留与懒读

构建默认不保留各文件的 `source_code`（`SceneOptions.save_source_code_by_default = false`），
`ArkFile::load_code()` 在需要时从磁盘重读；类/方法/命名空间的 `get_code` 走同一路径。
保留行表用于定位，因此位置与源码切片仍然可用。需要常驻源码时把该选项设为 `true`。

## 注释与 JSDoc

`SceneOptions` 的 `enable_leading_comments` / `enable_trailing_comments` / `enable_jsdoc` 打开后，构建会为
class / method / field / namespace 挂上元数据：

```rust
let comments = class.get_comments();
let jsdoc = method.get_jsdoc();
```

`get_comments` 返回 `CommentItem { content, position }`，`get_jsdoc` 返回解析后的 `JsDocBlock`（description /
params / tags / returns / throws）。注释来自声明所在行的前导/尾随 trivia；装饰器行会被跳过，SDK 与语句级注释目前不挂载。

## 列式场景快照

```rust
let json = arkanalyzer::dump_scene_snapshot(&scene, false);
```

一次调用返回整份模型的列式 JSON：`files` / `classes` / `methods` / `fields` 各列按实体顺序对齐，
含 id、名称、路径、类别、修饰符、装饰器、签名、方法体块数与语句数。`include_sdk` 为 `true` 时包含 SDK 声明。
这是 HomeGraph“一个 buffer 跨边界”的模型侧入口。

## 统计与内存观测

```rust
let mut config = arkanalyzer::SceneConfig::new(None);
config.options.enable_statistics = true;
let mut scene = arkanalyzer::Scene::new();
scene.build_scene_from_project_dir(&config);
scene.infer_types(1);
println!("{}", scene.statistics_report().unwrap_or_default());
```

报告包含 `builder` / `builderSdk` / `builderFiles` / `builderBodies` / `inferTypes` 各阶段耗时与 RSS、
`signatures[post-build]` / `signatures[post-infer]` 快照与自定义计数；`Scene::statistics_report()` 在未开启时返回 `None`。

## Scene 辅助函数

```rust
let count = arkanalyzer::file_count(&scene);
let names = arkanalyzer::project_file_names(&scene);
let text = arkanalyzer::dump_project_text(&mut scene);
```

- `file_count`：包含 SDK/built-in 文件的总数。
- `project_file_names`：只返回项目文件。
- `dump_project_text`：返回所有项目文件的文本 IR。
- `dump_file_to_dot` / `dump_project_dot`：返回 CFG DOT。
- `DumpFormat` + `dump_file` / `dump_project`：按格式输出。

## 源码回写与统计

- `dump_file_to_source` / `dump_project_source`：声明层 + 控制流语句（if/else、while/for、try/catch/finally、switch）与
  **Phi**（渲染为 `phi(a, b)`）回写。
- 统计：`Scene::statistics_report()`（需 `SceneOptions.enable_statistics`）返回 builder / builderSdk / builderFiles /
  builderBodies / inferTypes 阶段与 peak RSS；CLI 侧使用 `arkanalyzer-cli --statistics`。
- 工具：`IntMap` / `PackedSparseMap` / `SparseBitVector`，以及轻量 `Logger`（`ARKANALYZER_LOG_LEVEL`、
  `ARKANALYZER_LOG_FILE`）。

## 当前限制

- `Scene::infer_types` 已有初版 pass（局部/字段/参数/invoke/return），但尚未与 TS 推理链逐 IR 对齐。
- JSON 输出为初版实现，尚未与 TS golden 对齐。
- callgraph/RTA、PTA、VFG、dataflow、SSA、statistics 已有 Rust 实现，但成熟度不一（PTA 为部分对拍、VFG/dataflow 为首片）。
- C++ frontend / ABC 不在当前 Rust 路径。
- 不支持的能力会返回 `ArkError::Unsupported`，不会静默降级。

## 示例

仓库内：

- `crates/arkanalyzer/examples/build_scene.rs`
- `crates/arkanalyzer/examples/dump_ir.rs`

运行：

```bash
cargo run -p arkanalyzer --example build_scene -- path/to/project
cargo run -p arkanalyzer --example dump_ir -- path/to/project
```

## 文档与路线

- 对外 API 参考：[api-reference.md](api-reference.md)
- API 文档：`cargo xtask doc --open`（只出 `arkanalyzer` 门面；需要内部 crate 用 `cargo xtask doc --workspace --open`）
- 目录结构：`docs/rust/directory-structure.md`
- 路线图：`docs/rust/roadmap.md`
- 支持范围：`docs/rust/supported-syntax.md`
