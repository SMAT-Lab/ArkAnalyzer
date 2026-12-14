# M1 状态报告

> 注（2026-12-14）：本文保留当时的实现快照，最新状态以 [roadmap.md](roadmap.md) §2 / §3.6 / §12 为准。

> 日期：2026-12-10  
> 目标：Rust Core MVP（Scene 查询、parser 诊断、DOT/JSON、inferTypes、错误模型、M1 exit gate）

## 已完成

| 子项 | 内容 | 主要文件 |
|---|---|---|
| M1.4 Scene 查询 | `get_file/files/sdk_files/class/classes/namespace/namespaces/method/methods/fields/clear` | `arkanalyzer-core/src/scene.rs` |
| M1.5 parser 诊断 | `ParseDiagnostic`、`ParseResult`、`parse_*_result` | `arkanalyzer-parser/src/parser.rs` |
| M1.3 输出面 | text / DOT / JSON 初版、`DumpFormat`、CLI `--format` | `save/mod.rs`、`save/json.rs`、`api/save.rs` |
| M1.1 错误模型 | `ArkError`/`Result` 下沉 core、`try_build_*` | `arkanalyzer-core/src/error.rs`、`scene.rs`、`config.rs` |
| M1.2 初版推理 | 局部/字段/参数/invoke/return/namespace 传播 | `arkanalyzer-core/src/inference.rs` |
| M1.6 文档/示例 | Rust API、DOT/JSON/infer 示例 | `docs/rust/rust-api.md`、`crates/arkanalyzer/examples` |

## 验证

```bash
cargo xtask check-all
```

当前结果：

- `cargo fmt --check` 通过
- `cargo clippy --workspace --all-targets -- -D warnings` 通过
- `cargo test --workspace --locked`：330 tests + 1 doctest 通过
- `cargo doc --workspace --no-deps` 通过

TS/Rust IR 对比：

```bash
npm run build
rust/scripts/compare-ts-ir.sh path/to/project 1
```

## TS/Rust IR 对比结果

当前 `tests/resources` 可对比资源：**27/36 通过，9 个仍有 diff**。

## M1 exit gate 状态

| 条件 | 状态 |
|---|---|
| Scene 查询 API | ✅ |
| parser 诊断 API | ✅ |
| text/DOT/JSON 输出 | 🟡 JSON 与 TS golden 对齐 **7/36** |
| `inferTypes` | 🟡 初版 pass，未达到 TS parity |
| 错误模型 | 🟡 `try_*` 已接入，解析诊断尚未聚合为构建错误 |
| `cargo test --workspace` | ✅ 330 tests + 1 doctest |
| TS `--infer 1` IR 对比 | 🟡 已建立 harness，资源集合仍存在差异 |
| 发布 `0.1.0-beta.2` | ❌ 未发布 |

## 已知差异

当前 TS/Rust IR 对比仍可能出现的差异：

- 函数类型字段调用：应降为 `ptrinvoke`，Rust 仍可能输出 `instanceinvoke`
- SDK 类方法/字段解析：部分 `Number.toString`、`Array.indexOf` 等仍可能回退 `%unk`
- 静态方法调用：部分 `Person.wooooof()` 仍可能输出为 `instanceinvoke`
- ETs `@Extend` / `@AnimatableExtend` 返回类型
- 部分 struct 合成构造参数/成员
- JSON 字段/顺序尚未全量与 TS 对齐

## 下一步

1. 继续补齐 `TypeInference`/`IRInference` 的字段、SDK、函数类型、静态调用语义。
2. 用 `compare-ts-ir.sh` 对 `tests/resources` 全量回归，逐项消除 IR diff。
3. 为 JSON printer 增加 TS golden 对比。
4. 将 parser diagnostics 聚合到严格构建错误。
5. 满足 exit gate 后发布 `0.1.0-beta.2`。
