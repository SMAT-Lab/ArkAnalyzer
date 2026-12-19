# arkanalyzer

ArkAnalyzer 的 Rust 公共门面。

```rust
use arkanalyzer::{Scene, SceneConfig};

let mut config = SceneConfig::new(None);
config.build_from_project_dir("path/to/project", &[]);
let mut scene = Scene::new();
scene.build_scene_from_project_dir(&config);
```

当前提供 Scene 构建、SDK 声明加载、类型推导、模型/IR/CFG、CHA/RTA 调用图、
指针分析（PTA）、值流图（DVFG）、到达定义、SSA、模块系统，以及 text IR、
DOT、source、JSON 输出与二进制快照。

公开冻结面为 `arkanalyzer::api::*` 与 `arkanalyzer::prelude`。错误、格式与
调用图种类枚举为 `#[non_exhaustive]`；错误码通过 `ArkError::code()` 稳定暴露。
最低支持 Rust 1.85（edition 2024）。

设计见仓库 `docs/rust/architecture/README.md`。
