# HomeGraph × ArkAnalyzer Rust：ArkTS 抽取接入缺口

> **定位**：HomeGraph 的 ArkTS 抽取目前跑在 ArkAnalyzer（下称 AA）**TypeScript** 实现上，
> 通过 `src/extraction/languages/arkts/**`（12,337 行）把 AA 的 `Scene` 模型换算成
> HomeGraph 的 `ExtractionResult`。本文盘点"要把这条管线换成 AA Rust"所缺的能力，
> 按**阻塞程度**分层，并给出接口形态与验证口径。
>
> **读者**：AA Rust 维护者；HomeGraph 侧改 ArkTS 抽取的人。
> **状态**：2026-12-10，基于 `arkanalyzer` 仓库 `rust/` 当前 HEAD 与 HomeGraph
> `Spec 0140`（W1–W3 已落地）实读源码整理；估计值已标注。
> **维护约定**：AA Rust 补上一个能力、或 HomeGraph 改变对 AA 的依赖面，都要更新对应小节。
> **优先级口径**：本文记录逐 API 明细、影响分析与工作量估算；跨驱动（API 等价 vs HomeGraph 接入）的排序以 [roadmap.md](roadmap.md) 第 3 节为准。

---

## 1. 两侧现状

### 1.1 HomeGraph ArkTS 管线（TS）

```
scan → ArkTSAdapter
         ├─ Scene 构建（buildSceneFromProjectDir + inferTypes）        scene/scene-build.ts
         ├─ 多模块加载（ModuleBuilder / analyseByModule，BODIES + 依赖 SIGNATURES）
         ├─ 符号节点（class/method/field/namespace/import/export）      indexing/symbol-nodes.ts
         ├─ ViewTree（ArkUI build() 组件树、state values、arkuiId）      viewtree/**
         ├─ DummyMain + RTA（自实现，只用 AA 的 CFG/Stmt/Expr 原语）     indexing/dummy-main-creater.ts, rta.ts
         └─ 跨文件边（import/export 解析、调用边）                      indexing/import-symbol-edges.ts, call-graph-edges.ts
       → ExtractionResult（nodes/edges/unresolvedReferences）
```

实测基线（`scene_board_ext`，11,663 文件，139.0s / 峰值 3,067.6 MB）：

| 阶段 | 耗时 | 归属 |
| --- | ---: | --- |
| AA 内部 `analyseByModule` | 46.7s | AA |
| ArkTS adapter `indexModule` | 23.3s | HomeGraph |
| ArkTS persist | 20.7s | HomeGraph（Rust 写库已就绪，见 Spec 0140 U3.2） |

### 1.2 AA Rust 现状

| 面 | 现状 |
| --- | --- |
| 门面 crate | `Scene`、`SceneConfig`、`infer_types`、`dump_*`、模型/签名/CFG/IR/类型全部导出 |
| core 模型 getters | 相当完整：`get_methods/get_fields/get_decorators/has_component_decorator/get_category/get_super_class_name/get_implemented_interface_names/get_import_infos/get_export_infos/is_generated/get_impl_origin_full_position/get_body/get_cfg/get_locals/get_stmts/get_blocks` |
| Scene 查询 | `get_file/files/sdk_files/class/classes/namespace/namespaces/method/methods/fields`、`infer_types`、`clear` |
| IR / CFG 可构造 | `IrArena::add_stmt`、`Cfg::add_block/add_head/add_tail/insert_before/insert_after/remove`、`ArkBody::add_local` |
| **napi 桥** | **只有 6 个入口**：`native_api_version`、`NativeScene::{new, buildSceneFromProjectDir, buildSceneFromConfig, fileCount, projectFileNames, dumpFileToIr}`；`NATIVE_API_VERSION = 1` |
| **handle 协议** | 文档（`napi-protocol.md`）已定义 `(scene_id, kind, id)`，`handles.rs` 里有 `Handle` 结构体但标 `#[allow(dead_code)]`，**未实现** |

---

## 2. 逐能力对照

图例：✅ Rust 有（可直接暴露）｜🟡 Rust 有但要补 getter/字段｜❌ Rust 完全没有。

### 2.1 Scene / 模块加载

| HomeGraph 使用 | AA Rust | 说明 |
| --- | --- | --- |
| `new Scene()` / `scene.buildSceneFromProjectDir(config)` | ✅ | 已有 napi 入口 |
| `scene.inferTypes()` | 🟡 | `Scene::infer_types` 有初版；AA 自评 M1.2 仍与 TS 有 SDK/static/ptrinvoke 差异 |
| `scene.getFiles()/getFile()` | ✅ | 已导出（napi 未暴露） |
| `scene.getMethod(id)` | ✅ | 同上 |
| `scene.getModules()` / `getModuleCache()` | ❌ | 无模块模型 |
| `scene.getProjectName()` | 🟡 | `ArkFile::get_project_name`（文件级）已有；Scene 级 getter 需补 |
| `scene.setFile()` | ✅ | `ArkFile::set_file` |
| `scene.dispose()` | ❌ | 只有 `Scene::clear()`（整仓清空）；**没有按模块驱逐** |
| `ModuleBuilder` / `ModuleAnalysisConfig` / `ModuleDepthLevel{BODIES,SIGNATURES}` / `analyseByModule` | ❌ | **完全没有**（全仓 grep 0 命中）。TS 侧：`ModuleBuilder.ts` 1,730 行 + `ModuleDepGraph.ts` 473 行 + `ModuleCache.ts` 245 行 + `ModuleScene.ts` 132 行 |

> **这是最大的一块**：HomeGraph 靠"按 Harmony 模块加载到 BODIES、依赖只到 SIGNATURES、`memoryLimitMB` 驱逐"才能在 11,663 文件上跑完。AA Rust 没有这条路径，直接搬会 OOM。

### 2.2 ArkFile

| HomeGraph 使用 | AA Rust |
| --- | --- |
| `getFilePath()` | ✅ |
| `getClasses()` / `getDefaultClass()` / `getNamespaces()` | ✅ |
| `getImportInfos()` / `getExportInfos()` | ✅ |
| `getImportInfoBy(name)` | ❌（只有全量） |
| `getFileSigID()` | ✅ |
| `getCode()` | 🟡 字段 `source_code` 在，**无 getter** |
| `getLineStarts()` | 🟡 字段 `line_starts` 在，**无 getter** |
| （按路径找文件） | ❌ 无 `get_file_by_path` |

### 2.3 ArkClass

| HomeGraph 使用 | AA Rust |
| --- | --- |
| `getName()/getSignature()/getCategory()/getSuperClassName()/getSuperClass()` | ✅ |
| `getMethods()/getFields()/getMethodWithName()` | ✅ |
| `hasDecorator()/hasComponentDecorator()/getDecorators()` | ✅ |
| `isDefaultArkClass()/isAnonymousClass()` | ✅（`is_default_ark_class`） |
| `getDeclaringArkFile()/getDeclaringArkNamespace()` | ✅（id → 查 registry） |
| `getViewTree()/hasViewTree()` | ❌ 见 2.6 |

### 2.4 ArkMethod

| HomeGraph 使用 | AA Rust |
| --- | --- |
| `getName()/getSignature()/getParameters()/getReturnType()` | ✅ |
| `getDeclaringArkClass()/getDeclaringArkFile()` | ✅ |
| `getCfg()/getBody()/getStmts()/getLocals()/getBlocks()` | ✅ |
| `isGenerated()/getId()` | ✅ |
| `getImplOriginFullPosition()/getOriginFullPosition()` | ✅ |
| `getMethodSubSignature()` | 🟡 字段 `method_sub_signature` 公开，无便捷 getter |
| `getDeclaringClassSignature()` | 🟡 需经 `MethodSignature::declaring_class_sig_id` 查 registry |
| `getMethodName()` | ✅（`MethodSubSignature::method_name`） |
| `isStatic()` | ✅ |
| `getComments()` / `getConstFlag()` | ❌ 无（HomeGraph 用 leading comments 做 docstring） |

### 2.5 Import / Export 解析

| HomeGraph 使用 | AA Rust |
| --- | --- |
| `ImportInfo.getImportClauseName()/getFrom()/getOriginName()` | ✅ |
| `ExportInfo.getExportClauseName()/getFrom()/getOriginName()/isDefault()` | ✅ |
| `ExportInfo.getSrcID()/getDstID()/getKind()/getModulePath()/getModuleName()` | ❌ |
| 按名查 import/export | ❌ |
| 解析后的跨文件目标（`getExportInfoBy` 链） | ❌ |

### 2.6 ViewTree（ArkUI）

| HomeGraph 使用 | AA Rust |
| --- | --- |
| `ArkClass.getViewTree()` / `hasViewTree()` | ❌ |
| `ViewTree.getRoot()/getStateValues()` | ❌ |
| `ViewTreeNode` 遍历（attributes、children、type、arkuiId） | ❌ |
| `viewTreeLineFromStmt`（节点起始行） | ❌（依赖 ViewTree 的 stmt 绑定） |

> TS 侧 `ViewTree.ts` + `ViewTreeBuilder.ts` ≈ 1,940 行，AA Rust 里 **0 行**。
> 缺它 → ArkUI 组件节点、`arkuiId`、state values、passages、组件→方法边全部消失。
> **按 HomeGraph `AGENTS.md` 的原则："半桥比不桥更糟"**——这种状态不能让 ArkTS 走 Rust。

### 2.7 Body / CFG / IR（DummyMain 与 RTA 的原语）

HomeGraph **自己实现**了 DummyMain（566 行）与 RTA（527 行），所以不需要 AA 提供 CallGraph 成品，
但需要可构造/可改写的 IR：

| HomeGraph 使用 | AA Rust |
| --- | --- |
| `body.addLocal(name, local)` | ✅ `ArkBody::add_local` |
| `arena.addStmt(...)` | ✅ `IrArena::add_stmt` |
| `cfg.addBlock()/setStartingStmt()/addStmt()` | ✅ `Cfg::{add_block, add_head, add_tail, insert_before, insert_after}`（无 `starting_stmt` 概念，语义需对齐） |
| `stmt.getInvokeExpr()/getExprs()/getDef()/getUses()` | 🟡 IR 结构在，需确认表达式级访问器完整度 |
| `Local` / `Value` 构造与比较 | 🟡 `ValueData` 有，构造函数面需核对 |
| `setDeclaringStmt/setCfg/setBody/setSignature` | ✅ |

### 2.8 签名 / 类型 / 位置

| HomeGraph 使用 | AA Rust |
| --- | --- |
| 6 种 Signature 的 `toString()` | ✅ `to_string_repr` |
| `Type` 比较/还原（`getType()`、`getOriginalType()`、`isArray()`） | 🟡 `TypeData` 有，`is_array` 一类谓词需核对 |
| `getFirstLine()/getFirstCol()/getLastLine()` | ✅ `position.rs` |
| `FullPosition` | ✅ |

---

## 3. 缺口分层与优先级

> 本节给的是 HomeGraph 视角的分层；合并后的全局优先级（含 API 等价驱动）见 [roadmap.md](roadmap.md) 3.3。

### P0 — napi 桥（当前唯一硬阻塞）

AA Rust 的引擎面已经够用，但 **napi 只暴露了 6 个函数**，HomeGraph 一行都搬不了。

1. **handle 化**：按 `napi-protocol.md` 的 `(scene_id, kind, id)` 实现
   `ArkFile/ArkClass/ArkMethod/ArkField/ArkNamespace/Cfg/BasicBlock/Stmt`，TS 侧缓存 wrapper；
2. **枚举 API**：`classes(file)`、`methods(class)`、`fields`、`imports/exports`、`decorators`、
   `cfg`、`stmts`、`locals`、`parameters`、`blocks`；
3. **按名查询**：`getImportInfoBy`、`getExportInfoBy`、`getMethodWithName`、`getFileByPath`；
4. **诊断通道**：解析诊断聚合为构建错误（AA 自评 M1.1 🟡）；
5. **异步 / 线程**：现在全部同步 `#[napi]` + `Arc<Mutex<Scene>>`，一次 Scene 构建会阻塞 JS 线程；
   至少要提供 `AsyncTask` 或分块调用；
6. **源码/行表 getter**：`getCode()`、`getLineStarts()`。

### P0 — ModuleBuilder

见 2.1。没有它，大工程（>2k 文件）内存与时间都不可控。

### P1 — ViewTree

见 2.6。缺它不能切 ArkTS。

### P1 — dispose / 按模块驱逐

`scene.dispose()` 在 adapter 里出现 16 次，是"索引完一个模块就释放"的关键。

### P2 — IR 表达式级访问器 + `getComments` / `getConstFlag`

DummyMain/RTA 与 docstring 依赖；需要逐个核对 AA Rust 的 `StmtKind`/`ValueData` 是否覆盖
TS 的 `Expr` 家族（`ArkInstanceInvokeExpr`、`ArkStaticInvokeExpr`、`ArkNewExpr`、`ArkPtrInvokeExpr` 等）。

### P3 — 可以不做

`callgraph/`（TS 8,950 行）、`VFG`（254 行）、`dataflow/SSA`（443 行）：
HomeGraph 自建 RTA，AA 侧暂不需要成品。

---

## 4. 接口形态建议（重要）

**不要做成"每个属性一次 napi 往返"。** 12k 文件 × 数十次属性访问会把 Rust 的收益全部吃掉
（HomeGraph `Spec 0140 §4.2` 已就同一问题论证过）。

推荐形态——复用 HomeGraph 已在 Rust 侧落地的列式 ABI：

```
AA Rust：buildScene(project)
        → analyseByModule(module, BODIES|SIGNATURES)      // 内部加载 + 驱逐
        → extractBatch(module)                             // 一次返回列式结果
                 ↓
        ExtractionBatch（字符串表 + nodes/edges/refs 定宽列）
                 ↓
HomeGraph：storeExtractionBatch（Rust，Spec 0140 U3.2，已实现）
```

即 **ArkTS 的"读模型 → 产节点/边"整段留在 Rust**，跨边界的只有**一个 buffer**。
这需要 AA Rust 提供一个"抽取回调"或"列式导出"入口——具体形状建议与 HomeGraph
`native/src/extract/batch.rs` 的 ABI 对齐（`HOMEGRAPH_EXTRACT_WRITER=rust` 已能直接消费）。

---

## 5. 工作量估算（粗）

| 项 | 估计 |
| --- | --- |
| napi handle + 枚举 + 诊断 + 异步 + 源码 getter | 2–3 周 |
| ModuleBuilder / analyseByModule（含驱逐） | 3–4 周 |
| ViewTree（1,940 行 TS） | 2–3 周 |
| dispose / 驱逐 + import/export by name + 杂项 getter | 1 周 |
| IR 表达式级原语（DummyMain/RTA 用） | 2 周 |
| `infer_types` 与 TS 逐 IR 对齐（M1.2） | 3–6 周 |
| **合计** | **约 3–4 个月** |

顺序建议：**P0（napi + ModuleBuilder）→ P1（ViewTree + dispose）→ P2（IR 原语）**；
`infer_types` 对齐可与主线并行，但它决定 ArkTS 节点/边的精度，切换前必须有对拍数据。

---

## 6. 最小可用路径

如果只想先让 ArkTS 的**非 ArkUI 部分**走 Rust：

1. napi handle + 枚举 + `getCode/getLineStarts` + `dispose`（2–3 周）
2. ModuleBuilder（3–4 周）
3. IR 表达式级原语（2 周）
4. → 类/方法/导入导出/调用图可以产 `ExtractionBatch`；
5. ViewTree（2–3 周）补上后才是完整收益。

**在 1–3 落地之前，`.ets` 继续留在 TS 路径**（HomeGraph `Spec 0140 §4.2` 的现行决定）。

---

## 7. 验证口径

切换前必须证明"同一工程、同一输入，ArkTS 图逐行一致"。可直接复用 HomeGraph 已入库的门禁：

| 门禁 | 做法 |
| --- | --- |
| 节点/边/引用逐字段 | 同一工程分别用 TS AA 与 Rust AA 抽取，逐字段 diff（HomeGraph 的 `test/native/extract/extraction-parity.mjs` 就是这套） |
| 落库行级 | 两个库同样 schema，比较 `nodes`/`edges`/`unresolved_refs`/`name_segment_vocab`/`files`（`test/native/extract/store.test.ts` 的做法） |
| 端到端 | HomeGraph `scripts/real-project-validate.mjs`：同一棵树两条管线各索引一次，比行 + wall + RSS |
| 规模 | `scene_board_ext`（11,663 文件）必须跑完且不 OOM；峰值 RSS 不得高于当前 3,067.6 MB |

已知可接受的差异（必须写成残差而不是放宽门禁）：native/WASM 语法漂移一类
（HomeGraph `Spec 0140` 已记录 rust range、swift 优先级、scala `given…with`、TS `as import()`）。

---

## 8. 相关文档

- HomeGraph `docs/specs/0140-extraction-rust-pipeline.md`（W1–W3 已落地；§4.2 说明 ArkTS 为何不在本批）
- HomeGraph `docs/design/arkts-data-mapping.md`（AA → HomeGraph 的字段契约）
- `docs/rust/napi-protocol.md`（handle/错误/线程/版本协议）
- `docs/rust/roadmap.md`（里程碑、当前完成度与合并后的缺口优先级，见第 3 节）
- `docs/rust/m1-parity-gaps.md`（类型推导与 JSON 输出的已知差异）
- `docs/rust/ts-vs-rust-api.md`（TS/Rust API 逐类对照）
