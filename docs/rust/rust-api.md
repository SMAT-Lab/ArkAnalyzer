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

## 当前限制

- `Scene::infer_types` 已有初版 pass（局部/字段/参数/invoke/return），但尚未与 TS 推理链逐 IR 对齐。
- JSON 输出为初版实现，尚未与 TS golden 对齐。
- callgraph/VFG/dataflow/SSA/C++ 不在当前 Rust 路径。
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
