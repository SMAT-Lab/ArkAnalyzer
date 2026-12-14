# N-API 协议

- `NATIVE_API_VERSION` 当前为 `1`。
- `NativeScene` 持有 `Arc<Mutex<Scene>>`。
- 子对象以 `(scene_id, kind, id)` handle 表示，TS 侧按 handle 缓存 wrapper。
- 所有 napi 入口返回 `napi::Result`；Rust panic 不得跨 FFI。
- 同步 API 保持现有 TS 签名；异步 API 另行增加。
- 调用图（附加能力，不改变 ABI 版本）：`NativeScene.buildCallGraph(algorithm?, wholeProject?, entries?)`
  返回 `dump_json()` 字符串（`{ entries, nodes, edges }`）；`buildCallGraphDot(...)` 返回 DOT。
  `algorithm` 取 `cha` / `rta`，默认 `rta`；未知算法返回 `ARK_E_CONFIG`。
- 每个 worker 线程使用独立 Scene。
