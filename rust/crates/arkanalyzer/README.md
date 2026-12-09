# arkanalyzer

ArkAnalyzer 的 Rust 公共门面。

```rust
use arkanalyzer::{Scene, SceneConfig};

let mut config = SceneConfig::new(None);
config.build_from_project_dir("path/to/project", &[]);
let mut scene = Scene::new();
scene.build_scene_from_project_dir(&config);
```

当前提供 Scene 构建、模型、IR、CFG 和 text IR dump。类型推导与 JSON/DOT 输出仍在迁移中。

设计见仓库 `docs/rust/directory-structure.md`。
