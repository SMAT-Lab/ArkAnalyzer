# ArkAnalyzer Rust

ArkAnalyzer 的 Rust workspace。对外稳定入口是 `arkanalyzer` crate；`arkanalyzer-core` 和 `arkanalyzer-parser` 是引擎实现 crate，`arkanalyzer-napi` 是 Node 适配器。

## 当前能力

- ArkTS/TypeScript parser 子集
- Scene 构建、SDK 声明加载
- Model、IR、CFG
- text IR dump

类型推导、JSON/DOT 输出和 C++/callgraph/VFG 等仍在迁移中。

## 快速开始

```rust
use arkanalyzer::{Scene, SceneConfig};

let mut config = SceneConfig::new(None);
config.build_from_project_dir("path/to/project", &[]);
let mut scene = Scene::new();
scene.build_scene_from_project_dir(&config);
```

## 常用命令

```bash
cargo xtask check
cargo xtask check-all
cargo xtask fix
cargo xtask doc
cargo run -p arkanalyzer --example build_scene -- path/to/project
cargo run -p arkanalyzer --example infer_types -- path/to/project
cargo run -p arkanalyzer --example dump_ir -- path/to/project
cargo run -p arkanalyzer --example dump_dot -- path/to/project
cargo run -p arkanalyzer --example dump_json -- path/to/project
cargo run -p arkanalyzer-cli -- --project path/to/project --infer 1 --format json --output out/json
cargo run -p arkanalyzer-cli -- --project path/to/project --infer 1 --format dot --output out/dot
cargo build -p arkanalyzer-napi --release
```

本地检查说明见 `docs/rust/local-checks.md`；启用 Git hooks 后，`pre-commit` 检查 fmt，`pre-push` 执行 `cargo xtask check-all`。

## 目录

- `crates/arkanalyzer` — Rust 公共门面
- `crates/arkanalyzer-core` — Scene/Model/IR/CFG/Inference/Save
- `crates/arkanalyzer-parser` — ArkTS/TS parser
- `crates/arkanalyzer-napi` — Node-API 适配器
- `crates/arkanalyzer-cli` — 纯 Rust CLI
- `crates/arkanalyzer-tests` — 集成测试
- `internal/` — 迁移记录和研究资料，不发布
- `../docs/rust/` — Rust 侧设计文档（仓库根目录）

完整目录设计见仓库 `docs/rust/directory-structure.md`。
