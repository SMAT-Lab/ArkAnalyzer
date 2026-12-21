# 二层模块

一层与二层总图见 [architecture/README.md](../architecture/README.md) 第 8 节，跨模块的 Scene 数据流与布局见同文第 9 节。每个 crate 一篇，篇内每个模块写特性、自身架构和关键暴露接口。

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
