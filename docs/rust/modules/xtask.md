# `arkanalyzer-xtask`

路径：`rust/crates/arkanalyzer-xtask/src/main.rs`。

### 1. 特性

开发期命令，不发布，不进入用户的依赖图。它调度 `cargo`、Node 和仓库脚本，自己不做 Scene 分析。

`check` 是 `fmt --check` 加 `clippy -D warnings`。`check-all` 再加测试和文档。`parity` 对 `tests/resources` 做 TS / Rust IR 对比，可用 `--baseline` 只把变差的条目当失败。`native-on` 用 `ARKANALYZER_NATIVE_MODE=on` 跑 TS 套件。

### 2. 架构

```text
cargo xtask <command> [flags]
  check / check-all / fix  → cargo fmt、clippy、test、doc
  doc                      → cargo doc -p arkanalyzer，并核对 index.html 的链接
  native-smoke             → cargo build -p arkanalyzer-napi，再跑 script/native/smoke.js
  profile                  → cargo run -p arkanalyzer --example profile_scene
  parity / native-on       → 仓库脚本，可选 JSON 报告与 baseline
```

工作区根从 `CARGO_MANIFEST_DIR` 往上三级定位。Node 可执行文件读 `ARKANALYZER_NODE`，缺省是 `node`。

### 3. 关键接口

命令行。无库导出。

```text
cargo xtask <command>
```

| 命令 | 作用 |
|---|---|
| `check` | `fmt --check` + `clippy -D warnings` |
| `check-all` | `check` + `cargo test` + `cargo doc` |
| `fix` | `fmt` + `clippy --fix` |
| `doc` | 生成 `arkanalyzer` 文档。`--workspace`、`--open` |
| `native-smoke` | 构建 napi 并跑 `script/native/smoke.js` |
| `profile` | 把参数转给 `profile_scene` |
| `native-on` | TS 套件走原生模式。`--json`、`--baseline` |
| `parity` | IR 对拍。`<filter>`、`--fail-on-diff`、`--json`、`--max-diff`、`--baseline` |
| `version` | 打印 workspace 版本 |

未知命令打印这段用法并以成功退出。
