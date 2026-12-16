# 二层模块

一层与二层总图见 [../architecture.md](../architecture.md) 第 8 节。每个 crate 一篇，篇内每个模块写特性、自身架构和关键暴露接口。跨模块的数据流细节见 [../implementation-architecture.md](../implementation-architecture.md)。

门面模块大多是再导出，语义在 [core.md](core.md)。关键三层也在该文末节。

| crate | 文档 |
|---|---|
| `arkanalyzer` | [arkanalyzer.md](arkanalyzer.md) |
| `arkanalyzer-core` | [core.md](core.md) |
| `arkanalyzer-parser` | [parser.md](parser.md) |
| `arkanalyzer-napi` | [napi.md](napi.md) |
| `arkanalyzer-cli` | [cli.md](cli.md) |
| `arkanalyzer-xtask` | [xtask.md](xtask.md) |
| `arkanalyzer-tests` | [tests.md](tests.md) |
