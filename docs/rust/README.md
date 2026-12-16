# Rust 文档

一层与二层总图见 [architecture.md](architecture.md)。

- [architecture.md](architecture.md) — 一层架构，以及二层总图、文件结构与关键三层
- [modules/README.md](modules/README.md) — 二层：每个 crate 一篇
- [implementation-architecture.md](implementation-architecture.md) — 跨模块的 Scene 数据流与布局
- [directory-structure.md](directory-structure.md) — TS 侧目录、napi 边界与迁移映射
- [napi-protocol.md](napi-protocol.md) — handle、错误、线程和版本协议
- [ts-compat.md](ts-compat.md) — TS 公共 API 兼容约束
- [supported-syntax.md](supported-syntax.md) — 当前支持范围
- [release.md](release.md) — 发布顺序
- [roadmap.md](roadmap.md) — Rust 化路线图（以 `arkanalyzer-master` 主干为基线）、里程碑与缺口表
- [roadmap-drift.md](roadmap-drift.md) — 主干口径的 IR 差异报告：逐目录数字与六类差异样例
- [mainline-port.md](mainline-port.md) — 把 `rust/` + `src/native` 前向移植到 pinned 主干的验证与差异清单
- [memory-optimization-rust-vs-ts.md](memory-optimization-rust-vs-ts.md) — 内存布局与 Rust/TS 双实现方案
- [memory-baseline.md](memory-baseline.md) — P0 profiling：各阶段耗时与 RSS 基线
- [layout-decisions.md](layout-decisions.md) — M1.7：Arena 边界、ID newtype、TypeId 两段、Symbol/SoA 决策
- [rust-api.md](rust-api.md) — Rust 公共 API 概览与示例
- [api-reference.md](api-reference.md) — 对外 API 参考：逐类型的字段、方法签名、语义与已知限制
- [ts-vs-rust-api.md](ts-vs-rust-api.md) — TS API 与 Rust API 的领域对照、逐类方法对照与形态差异
- [ts-migration-guide.md](ts-migration-guide.md) — TS 迁移到 Rust 的命名规则、形态模板、已知不一致与低成本机制
- [test-parity.md](test-parity.md) — TS UT 与 Rust 集成测试的覆盖对照与补测约定
- [local-checks.md](local-checks.md) — 本地 fmt/clippy/test 检查与 Git hooks
- [m1-parity-gaps.md](m1-parity-gaps.md) — M1 剩余差距分类与优先顺序
- [tests-migration-map.md](tests-migration-map.md) — tests/unit 迁移到 Rust 的三分类清单与推进策略
- [m4-plan.md](m4-plan.md) — M4 执行顺序、验收口径与本轮已落地项
- [homegraph-integration-gaps.md](homegraph-integration-gaps.md) — HomeGraph 的 ArkTS 抽取接入 Rust 所缺能力（逐 API 对照 + 优先级）
- [cpp-frontend-integration.md](cpp-frontend-integration.md) — Rust 引擎接入 C++ 前端的方案分析：边界契约、候选架构对比、移植面与 gate（M4.9 输入）
