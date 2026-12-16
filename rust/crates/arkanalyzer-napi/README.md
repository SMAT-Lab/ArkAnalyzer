# arkanalyzer-napi

`arkanalyzer` 的 Node-API 适配器。该 crate 只负责：

- 把 TS/napi 参数转换为 `arkanalyzer` 门面调用
- 维护 `NativeScene` 与 handle
- 把 Rust 错误转换为 JS 异常

不包含分析逻辑，不发布到 crates.io。
