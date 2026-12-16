# N-API 协议

- `NATIVE_API_VERSION` 当前为 `1`。
- `NativeScene` 持有 `Arc<Mutex<Scene>>`。
- 子对象以 `(scene_id, kind, id)` handle 表示，TS 侧按 handle 缓存 wrapper。
- 所有 napi 入口返回 `napi::Result`；Rust panic 不得跨 FFI。
- 同步 API 保持现有 TS 签名；异步 API 另行增加。
- 调用图（附加能力，不改变 ABI 版本）：`NativeScene.buildCallGraph(algorithm?, wholeProject?, entries?)`
  返回 `dump_json()` 字符串（`{ entries, nodes, edges }`）；`buildCallGraphDot(...)` 返回 DOT；
  `getCallGraphSnapshot(algorithm?, wholeProject?, entries?, includeSdk?)` 返回列式调用图快照
  （`nodes`：id/signature/kind/is_sdk/name/class/file/is_project，`edges`：caller/callee/stmt/kind，
  `counts`：nodes/edges/entries/sdk_nodes/project_nodes）；`getCallGraphSnapshotBinary(...)` 返回同一内容的
  `ARKB` 二进制 buffer。
- 运行开关：`ARKANALYZER_NATIVE_MODE=off|auto|on`（默认 `on`，与 `protocol.nativeMode()` 一致）；未设置 mode 时兼容旧变量
  `ARKANALYZER_NATIVE=1`（等价 `on`）。`ARKANALYZER_LEGACY_TS=1` 强制回滚到纯 TS，
  且**优先于**所有 native 开关（两个入口 `protocol.nativeCoreEnabled` 与 `scene-proxy.nativeCoreEnabled` 行为一致）。
  `auto` 表示“能加载 native 就用，否则静默走 TS”；`on` 表示必须用 native（失败按下方回退/严格规则处理）。
- 失败回退：native 启用但加载/构建失败时，`Scene` 回退到纯 TS 并通过
  `process.emitWarning` 显式告警，原因可用 `scene.getNativeFallbackReason()` 读取；
  `ARKANALYZER_NATIVE_STRICT=1` 时改为直接抛错（便于测试/门禁）。
- 二进制列式快照：`NativeScene.getSceneSnapshotBinary(includeSdk?)` 返回 `Buffer/Uint8Array`，
  与 `getSceneSnapshot` 内容等价。格式：`ARKB` 魔数 + 1 字节版本（当前 1）+ 自描述递归编码
  （null/bool/i64/f64/string/array/object，长度前缀 u32，整数/浮点小端）；可用于跨进程/落盘传输，
  Rust 侧 `save::binary::decode` 可还原为 JSON 值。
- 文件 JSON IR：`NativeScene.getFileJson(fileId)` 返回与 TS `JsonPrinter` 一致的 JSON（或 `null`），
  用于镜像路线与序列化回归门禁。
- 类二进制快照：`NativeScene.getClassSnapshotBinary(classId)` 返回该类快照的 `ARKB` v1 编码
  （解码结果与 `getClassSnapshot` 的 JSON 一致）。
- 命名空间列式快照：`NativeScene.getNamespaceSnapshot(namespaceId)` 返回该命名空间类的列（类数 = 命名空间
  直属类数），二进制版为 `getNamespaceSnapshotBinary`（`ARKB` v1）；未知 id 返回 `null`。
- 方法列式快照：`NativeScene.getMethodSnapshot(methodId)` 返回该类快照中只保留该方法的列（`counts.methods=1`，
  其余列为同一行的值）；`getMethodSnapshotBinary` 为对应 `ARKB` 编码，未知方法返回 `null`。
- 类列式快照：`NativeScene.getClassSnapshot(classId)` 返回该类一行的同一列式布局（文件收窄到该类的文件、
  方法与字段限定在该类），未知类返回 `null`；TS facade 为 `classSceneSnapshot`。
- 模块二进制快照：`NativeScene.getModuleSnapshotBinary(moduleId, includeSdk?)` 返回模块快照的 `ARKB` v1
  编码（解码结果与 `getModuleSnapshot` 的 JSON 一致），未知模块返回 `null`。
- 模块列式快照：`NativeScene.getModuleSnapshot(moduleId, includeSdk?)` 返回该模块文件子集的同一列式布局
  （等价于 `getSceneSnapshot` 传入模块的 file ids），未知模块返回 `null`。
- 语句位置：`NativeScene.getFileStmtPositions(fileId)` 返回每个方法每条语句的
  `FullPosition`（类名/方法名/参数个数 + 块序号/语句序号），用于 hydrate 后回填位置。
- 场景增量快照：`getSceneSnapshotDelta(includeSdk?, knownFileIds?, knownClassIds?)` 只返回调用方
  尚未持有的文件与类（已知文件里的类也被排除），用于把首次全量 + 后续增量拼成完整场景。
- 增量二进制快照：`NativeScene.getSceneSnapshotDeltaBinary(...)` 把增量快照按 `ARKB` v1 编码，
  解码结果与 `getSceneSnapshotDelta` 的 JSON 一致。
- 场景二进制快照：`getSceneSnapshotBinary(includeSdk?, fileIds?, classIds?)` 与文本版共用过滤语义，
  返回 `ARKB` v1 编码（Rust 测试校验解码结果等于过滤后的 JSON）。
- 单文件二进制快照：`NativeScene.getFileSnapshotBinary(fileId)` 返回同一文件快照的 `ARKB` v1 编码
  （解码结果与 `getFileSnapshot` 的 JSON 完全一致），用于零解析/低开销传输。
- 单文件列式快照：`NativeScene.getFileSnapshot(fileId)` 返回与 `getSceneSnapshot` 相同列式布局的
  单文件切片（classes/methods/fields/imports/exports 均限定在该文件），不存在时返回 `null`；
  适合增量消费与按文件缓存。
- 指针分析（附加能力，不改变 ABI 版本）：`NativeScene.getPtaSnapshot(methodId?, k?, context?, includeSdk?)`
  返回列式 PTA 快照（`methods`、`locals`，以及 CSR 形式的 `points_to.offsets/nodes`；
  `counts` 含 methods/locals/points_to/pag_nodes/pag_edges/iterations）；`getPtaSnapshotBinary(...)`
  返回同一内容的 `ARKB` 二进制 buffer。
  `algorithm` 取 `cha` / `rta`，默认 `rta`；未知算法返回 `ARK_E_CONFIG`。
- 输出与模块（附加能力，不改变 ABI 版本）：
  - `dumpFileToSource(id)` / `dumpProjectSource()`：源码回写文本。
  - `buildViewTree(classId)`：返回 ViewTree JSON（`root` / `stateValues` / `containsBuilderParam`）；
    `dumpViewTreeDot(classId)` 返回 DOT。
  - `getModules()`：模块 DTO 列表（path/name/package/loadState/moduleType/fileCount）。
  - `dumpModuleDepGraphDot()`、`disposeModule(id)`、`disposeAllModules()`。
  - `buildSceneByModule(project, ohosSdkHome?, disposeModules?)`：按模块构建，返回每个模块的构建/释放计数。
  - `pointerAnalysis(methodId?, k?, context?, format?, outputDirectory?)`：一次调用返回整份指针分析报告
    （`format=text` 或默认 JSON）；`methodId` 缺省为 whole-project，未知 `context` 返回 `ARK_E_CONFIG`。
  - `setStatisticsEnabled(enabled)` / `getStatisticsReport()`：开启后 build 会记录阶段耗时、RSS 与签名快照，
    报告为文本；未开启返回 `null`。
  - `removeFile` / `removeClass` / `removeMethod` / `removeField` / `compactOccupiedMemory`：模型编辑入口，
    删除返回 `boolean`（不存在时为 `false`）。
  - `getSceneSnapshot(includeSdk?, fileIds?, classIds?)`：列式模型快照，一次调用返回一个 JSON buffer；传入
    `fileIds` 时只保留这些文件及其类/方法/字段/导入导出（结果与对每个文件调用 `getFileSnapshot` 合并一致；
    空数组表示不过滤）；`classIds` 进一步只保留这些类（文件收窄到它们所属的文件）。
    列式模型快照（files / classes /
    methods / fields / imports / exports 平行数组，列与 `counts` 对齐）。
  - `setCommentOptions(leading, trailing, jsdoc)`：构建前开启注释采集；模型的 `getComments()` 与方法的
    `getJsDoc()` 返回 DTO（position / description / params / returns / throws）。
- 每个 worker 线程使用独立 Scene。
- 并发与取消（2026-12-16 决策 D3）：只有 `buildSceneFromProjectDirAsync` 走 napi `AsyncTask`（libuv 线程池），
  其余入口同步；异步构建期间持有 `Arc<Mutex<Scene>>`，同一 scene 的其它调用排队等待。
  **没有** mid-build 取消 / abort 语义；中断只发生在文件边界，由 M6 预算返回 `BudgetOutcome::Exceeded`，
  由调用方降级。
