# 架构

分层、模块和 Scene 数据流见 [implementation-architecture.md](implementation-architecture.md)。

```text
TS 公共 API
    -> src/native
    -> arkanalyzer-napi
    -> arkanalyzer
    -> arkanalyzer-core
    -> arkanalyzer-parser

Rust 用户
    -> arkanalyzer
    -> arkanalyzer-core
    -> arkanalyzer-parser
```

- `arkanalyzer`：唯一对外承诺稳定性的 Rust API。
- `arkanalyzer-core`：分析引擎，不依赖 napi。
- `arkanalyzer-parser`：parser，不依赖 core。
- `arkanalyzer-napi`：只做适配，不承载业务逻辑。
- `arkanalyzer-cli`：纯 Rust CLI，不调用 Node。
