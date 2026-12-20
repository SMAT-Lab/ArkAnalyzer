# Rust 文档

ArkAnalyzer 的 Rust 引擎文档。先看 [architecture/README.md](architecture/README.md) 了解整体边界，再看 [modules/README.md](modules/README.md) 了解各 crate；使用 API 从 [api/api-reference.md](api/api-reference.md) 开始。

当前锁定基线：`arkanalyzer-master@a2655196`（2026-12-19 重锁，oracle 锁见 [rust/oracle.lock.json](../../rust/oracle.lock.json)）；
`cargo xtask parity --fail-on-diff` 为 38/38 逐字节一致。当前缺口与历史测量的边界见 [roadmap.md](roadmap/roadmap.md)。

## 架构

- [architecture/README.md](architecture/README.md) — 一层架构、目录、依赖方向、Scene 数据流与布局
- [architecture/napi-protocol.md](architecture/napi-protocol.md) — handle、错误、线程、版本与列式 / 二进制快照协议
- [architecture/ohos-typescript.md](architecture/ohos-typescript.md) — ohos-typescript fork 差异、依赖事实与 14 条语义陷阱
- [architecture/cpp-frontend.md](architecture/cpp-frontend.md) — Rust 接入 C++ 前端的方案分析（M4.9 输入）
- [modules/README.md](modules/README.md) — 二层模块文档：每个 crate 一篇

## API 与迁移

- [api/api-reference.md](api/api-reference.md) — 对外 API 参考与场景使用指南：字段、方法、语义与已知限制
- [api/supported-syntax.md](api/supported-syntax.md) — 当前支持范围
- [api/ts-vs-rust-api.md](api/ts-vs-rust-api.md) — TS API 与 Rust API 的领域对照与逐类方法对照
- [api/ts-migration-guide.md](api/ts-migration-guide.md) — TS 迁移到 Rust 的命名规则、形态模板、已知差异与公共 API 兼容基线

## 内存与性能

- [memory/optimization-rust-vs-ts.md](memory/optimization-rust-vs-ts.md) — 内存布局与 Rust/TS 双实现方案
- [memory/practices.md](memory/practices.md) — Rust 内存优化实践与全部内存、性能优化方案总表
- [memory/baseline.md](memory/baseline.md) — P0 profiling：各阶段耗时与 RSS 基线及逐轮实测记录
- [memory/headroom.md](memory/headroom.md) — 剩余优化空间度量：内存账、分配计数、采样热点与可回收量估算
- [memory/layout-and-ids.md](memory/layout-and-ids.md) — Arena 边界、ID newtype、TypeId 位域与统一 ID 设计

## 开发与发布

- [development/code-style.md](development/code-style.md) — Rust 代码规范：命名、类型建模、错误处理、注释 / Unsafe、测试与评审清单
- [development/local-checks.md](development/local-checks.md) — 本地 fmt / clippy / test 检查、对拍命令与 Git hooks
- [development/testing.md](development/testing.md) — TS UT 与 Rust 集成测试对照，以及 TS / Rust 共用 fixture 的结构方案
- [development/release.md](development/release.md) — 发布顺序、crates.io 内容与自动化流水线

## 路线图

- [roadmap/roadmap.md](roadmap/roadmap.md) — Rust 化路线图（以 `arkanalyzer-master` 主干为基线）、里程碑与缺口表
- [roadmap/roadmap-drift.md](roadmap/roadmap-drift.md) — 主干口径的 IR 差异报告
