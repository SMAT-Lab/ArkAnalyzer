# ArkAnalyzer Rust

ArkAnalyzer 的 Rust workspace。对外稳定入口是 `arkanalyzer` crate；`arkanalyzer-core` 和 `arkanalyzer-parser` 是引擎实现 crate，`arkanalyzer-napi` 是 Node 适配器。

## 当前能力

- ArkTS/TypeScript parser 子集
- Scene 构建、SDK 声明加载、类型推导
- Model、IR、CFG
- CHA/RTA 调用图、指针分析（PTA）、值流图（DVFG）、到达定义与 SSA
- text IR / DOT / source / JSON 输出与二进制快照
- 模块化构建、释放与内存统计
- Node-API 原生绑定（`arkanalyzer-napi`）

C++ 前端不在 Rust 路径内，继续由 TypeScript 侧提供。

公开冻结面为 `arkanalyzer::api::*` 与 `arkanalyzer::prelude`；其余根级
re-export 保留兼容但不在冻结范围内。错误、格式与调用图种类枚举标了
`#[non_exhaustive]`，错误码通过 `ArkError::code()`（`ARK_E_*`）稳定暴露。

当前锁定 TS 基线：`arkanalyzer-master@a2655196`（2026-12-19 重锁，见
`oracle.lock.json`）；`cargo xtask parity --fail-on-diff` 为 38/38 逐字节一致。

MSRV 为 Rust 1.85（workspace 默认成员，即除 `arkanalyzer-napi` 之外的 crate）；
`arkanalyzer-napi` 依赖 napi 3，声明 MSRV 1.88，由 native CI 用 stable 构建。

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

本地检查说明见 `docs/rust/development/local-checks.md`；启用 Git hooks 后，`pre-commit` 检查 fmt，`pre-push` 执行 `cargo xtask check-all`。

## 发布与打包

- crates.io 由 `.github/workflows/crates-publish.yml` 按 `arkanalyzer-parser` → `arkanalyzer-core` → `arkanalyzer`
  顺序发布，每步等 index 可见后再发下一个（tag 为 `rust-v*`，并校验与 workspace 版本一致）。
- `0.1.0-beta.5` 本地 dry-run 现状：只有叶子 `arkanalyzer-parser` 通过（打包 30 文件、verify 编译通过）；
  `arkanalyzer-core` 因 crates.io 上没有 `arkanalyzer-parser = ^0.1.0-beta.5`（仅有 beta.1/beta.3）失败，
  `arkanalyzer` 因没有 `arkanalyzer-core = ^0.1.0-beta.5` 失败。它们只能在 parser/core 先发布并进入 index
  之后通过；当前没有 registry 凭证，未实际发布。
- `arkanalyzer-native` 采用单包分发：`.github/workflows/native-ci.yml` 在 `native-v*` tag 上构建 5 个平台的
  `.node`（darwin/linux 的 x64+arm64、win32-x64），合并进 `packages/arkanalyzer-native/bin/` 后发布；
  预发布版本使用 npm `beta` dist-tag，发布前校验 5 个产物齐全且 tag 与包版本一致。`package.json` 的
  `os`/`cpu` 允许 6 种组合，win32-arm64 无产物，运行时会报 `ARK_E_IO`。
- 版本现状：`packages/arkanalyzer-native/package.json`、根包 `optionalDependencies` 与 `package-lock.json`
  已统一 bump 到 `0.1.0-beta.5`，与 Rust workspace crates 一致；`native-v*` tag 需匹配该版本。

## 目录

- `crates/arkanalyzer` — Rust 公共门面
- `crates/arkanalyzer-core` — Scene/Model/IR/CFG/Inference/Save
- `crates/arkanalyzer-parser` — ArkTS/TS parser
- `crates/arkanalyzer-napi` — Node-API 适配器
- `crates/arkanalyzer-cli` — 纯 Rust CLI
- `crates/arkanalyzer-tests` — 集成测试
- `internal/` — 迁移记录与研究笔记，不发布
- `../docs/rust/` — Rust 侧设计文档（仓库根目录）

完整目录设计见仓库 `docs/rust/architecture/README.md`。
