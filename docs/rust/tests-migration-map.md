# tests/unit 迁移映射（Rust 侧现状）

> 目标：把 `tests/unit`（142 个 `*.test.ts`，约 33.5k 行）逐步迁到 `rust/crates/arkanalyzer-tests`。
> 约束（已确认）：Rust 测试只测 Rust 代码、TS 测试原样保留、共享数据留在原位置不复制。
> 日期：2026-12-11

## 1. 规模与分组

| 分组 | 文件数 | 备注 |
|---|---|---|
| 顶层（模型 / IR / 工具） | 69 | 主体 |
| `core/` | 33 | 模型、canonicalizer、类型 |
| `save/` | 16 | 期望 IR / 源码文本比对 |
| `pta/` | 7 | 指针分析 |
| `cppCore/` | 7 | **不迁移**（需本机 C++ 构建，TS 侧亦跳过） |
| `cg/` | 4 | 调用图 |
| `concurrent/` | 3 | 并发构建 |
| `cli/` + `script/` | 3 | CLI 入口 |
| 合计（不含 cppCore） | 135 | |

## 2. 判定方法

脚本扫描每个测试文件的 `import { … } from '<相对路径>'`，取符号名，在 `rust/crates/**/*.rs` 中查找同名标识符：

- 全部命中 → **候选可迁移**
- 部分命中 → **部分可迁移**（需按 API 形态改写）
- 全部未命中 → **需先补产品代码**
- 无 API 导入（只测本地 helper） → 单独归类

**方法学缺陷（必须知悉）**：标识符存在性只是代理指标，会出现假阳性，例如 `SparseBitVector.test.ts` 唯一导入是本地 `tests/samples/SBVTest`，被误判为可迁移，实际 Rust 无 `SparseBitVector` 实现。因此下文"可迁移"列表逐条人工复核过。

## 3. 分层结论

| 层 | 文件数 | 说明 |
|---|---|---|
| 已迁移 | 7 | Rust 侧有等价 API，断言已落库（见第 4 节） |
| 明确不迁移 | 5 | 见 §4.1，逐条给出理由 |
| 部分可迁移 | 122 | Rust 有部分 API，需按形态改写断言 |
| 待产品实现 | 若干 | 见第 5 节缺失清单 |

## 4. 已复核可迁移（按建议顺序）

| TS 测试 | Rust 目标 | 状态 |
|---|---|---|
| `GetAllFiles.test.ts` | `utils::get_all_files::get_all_files` | ✅ 已迁移（`tests/get_all_files.rs`） |
| `TempSignatureCanonicalizer.test.ts` | `common::temp_signature_canonicalizer` | ✅ 已迁移（`tests/temp_signature_canonicalizer.rs`，7 例） |
| `Canonicalizer.test.ts` | `utils::canonicalizer::Canonicalizer` | ✅ 已迁移（`tests/canonicalizer.rs`，7 例） |
| `core/base/Decorator.test.ts` | `base::decorator::Decorator` | ✅ 已迁移（`tests/decorator.rs`，7 例） |
| `Json5Parser.test.ts` | `core::json5::parse_json5` | ✅ 已迁移（`tests/json5_parser.rs`，4 例；`fetchDependenciesFromFile` 用「读文件 + parse_json5」替代） |
| `core/common/StringUtils.test.ts` | `base::position::build_line_starts` | **不迁移**（见 §4.1） |
| `IntMap.test.ts` / `PackedSparseMap.test.ts` | Rust `utils` 内同名结构 | **不迁移**（见 §4.1） |
| `Anonymous.test.ts` / `BuildScene.test.ts` | `SceneConfig::build_scene_from_project_dir` | ✅ 已迁移（`tests/build_scene.rs`，2 例；单文件场景需显式给 `project_dir`） |
| `BuildSceneByFiles.test.ts` | 无直接对应入口 | **不迁移**（见 §4.1，API 差异已记录） |
| `ImportCircularDependency.test.ts` | `Scene` + 循环导入 | ✅ 已迁移（`tests/circular_import.rs`，4 例；整目录构建替代按文件集构建） |
| `Promise.test.ts` / `ViewTreeRecursion.test.ts` / `logger.test.ts` | 无直接对应（Promise/日志为 JS 语义） | **不迁移**，改由 Rust 侧等价能力单独覆盖 |

### 4.1 第二波及之后已迁移

| TS 测试 | Rust 测试 | 用例数 | 说明 |
|---|---|---|---|
| `core/model/ArkField.test.ts` | `tests/ark_field.rs` | 4 | 装饰器/修饰符增删、`is_static`、签名与类别，**位置与源码断言与 TS 期望一致**（`f` 字段 213:5-215:7，源码按位置切片） |
| `core/model/ArkImport.test.ts` | `tests/ark_import.rs` | 6 | 结构断言 + 位置断言：`get_origin_full_position`、`get_item_origin_full_position`、`get_origin_ts_position`（`cc` 的 16:1-16:29 / 16:10-16:12 与 TS 期望一致） |

| `core/model/ArkFileTest.test.ts` | `tests/ark_file.rs` | 5 | 未处理文件、工程文件顺序、模型语言继承、ArkTS1.1/1.2/TS 三种语言标签、文件源码首尾；差异见 §4.4 |

| `core/model/ModelGetId.test.ts` | `tests/model_get_id.rs` | 3 | 文件/类/字段/方法 id 即 canonicalizer 签名 id，且能反查回同一模型 |
| `core/base/DefUseChain.test.ts` | `tests/def_use_chain.rs` | 5 | 构造存储、def 与 use 可同一、链独立、字段可写、Clone |
| `core/base/Trap.test.ts` | `tests/trap.rs` | 4 | 尝试/捕获块列表按序返回、空列表、实例独立（TS 的对象同一性断言改为 id 值断言） |
| `core/graph/Cfg.test.ts` | `tests/cfg_blocks.rs` + `tests/cfg_expect/blocks.json` | 128 | `testBlocks` 的 12 组期望全部由 TS `*Expect.ts` 生成；逐块对拍 id/stmts/preds/succes/异常边。另含 `case1` 的 insert/remove 顺序断言 |
| `core/graph/BasicBlock.test.ts` | `tests/basic_block.rs` | 6 | 语句增删/插入、前驱后继顺序、异常边懒创建；`validate()`/`toString()`/按索引 set 未移植（API 缺口见 `ts-vs-rust-api.md` §3.9） |
| `core/dataflow/ReachingDefiniton.test.ts` | `tests/reaching_def.rs` | 1 | 等价语义断言（见 §4.6）；TS 的数值表未对齐 | 依赖 `tests/unit/common` 的 `testReachingDef` 与 `tests/resources/reachingDef/**` 期望结构；Rust 到达定义已实现但期望格式不同，需先定对照格式（见 §4.5） |

### 4.8 ReachingDefinition 数值对照的最终结论

实测把 `ConditionalOperatorExpect.ts` 的 `in` 表 12 条内联进 Rust 比对，只有 **3/12** 命中，偏差形如：

```text
4: 实际 [0, 1, 3, 5, 6, 7, 8, 9, 10, 11]  期望 [0, 1, 2]
7: 实际 [0, 2, 3, 5, 6]                   期望 [0, 1, 4, 6, 8, 10, 11]
```

原因不是编号规则（语句级编号已对齐），而是**CFG 结构与语句拆分不同**——该 fixture 属于 `tests/resources/cfg/*`，正是 `cfg` 资源 983 行的差异来源（含条件表达式/循环的块划分与语句拆分）。

结论：ReachingDefinition 的数值对照与目标 4 的 `save/` 波次**卡在同一个根因**——`cfg` 的结构对齐。两者应作为同一项工作推进。

### 4.7 save/ 波次分诊（目标 4）

16 个单元中：

| 类别 | 数量 | 例子 | 迁移前提 |
|---|---|---|---|
| 与 `tests/resources/save` 期望文本比对 | 14 | `SourceFor` / `SourceClasses` / `SourceTrap` / `SourceViewTree` / `ArkIRPrinter` / `JsonPrinter` | 需 IR 收敛到 27/36 之外的那 9 个资源（`cfg` 983、`Sdk` 606 …），或改为“与 TS 当前输出对照”的运行时比对 |
| 依赖 TS printer API | 2 | `PrinterBuilder.test.ts`、`PrinterUtils.test.ts` | Rust 无 `PrinterBuilder`/`PrinterUtils` 类，需先把打印入口抽成等价 API，或按 `save::*` 函数重写断言 |

结论：目标 4 不能整波推进，必须先选定策略——**收敛 IR** 或 **改对照基准**。

### 4.6 ReachingDefinition 的数值对照阻塞点

TS 的期望是 `{ in: {节点id: "定义id, ..."}, out: {...} }`，其中节点是 `ReachingDefProblem` 的**块序号**、定义是**方法内语句序号**，且其入口块的 `in` **包含自身定义**（表里 `'0': '0'`）。

Rust 侧 `dataflow::reaching_def` 用的是语义标准定义：入口块无前驱 ⇒ `in = ∅`，集合元素是 arena 的 `StmtId`。实测入口块 `in` 为空、TS 为 `'0': '0'`，说明两边**编号与入口约定都不同**，逐字对照需要先复刻 TS 的
「语句/块编号规则 + 入口 in 约定」。

因此本轮交付的是等价语义断言（入口 `in` 为空、`out` 非空、合并块 `in` 至少两个定义、集合元素都在方法语句集内），并在本节记录数值对照的前提。

### 4.5 暂缓单元

| 单元 | 暂缓原因 |
|---|---|
| `core/dataflow/ReachingDefiniton.test.ts` | TS 用 `*_EXPECT_CASE` 结构化期望（条件运算/循环/switch/try-catch 四组）逐语句比对；Rust `dataflow::reaching_def` 已能算 IN/OUT，但缺少同一套期望数据与比对器。需先把 TS 的期望结构翻译成 Rust fixture 才能对照，否则写出来的断言与 TS 无对应关系。 |

### 4.2 本轮补齐的产品 getter（A6 缺口）

| 类型 | 新增 |
|---|---|
| `ArkField` | `get_code()`、`set_source_code()`（`origin_full_position` 原已存在） |
| `ImportInfo` | `get_origin_full_position()`、`get_item_origin_full_position()`、`get_origin_ts_position()`（无 item 位置时回退到整体位置）、`get_source_code()` |

### 4.4 ArkFile 迁移中的行为差异

| 行为 | TS | Rust |
|---|---|---|
| 未处理文件 | `CompilationErrorFile.ts` 记为 unhandled | 宽容解析下能构建成功，`unhandled` 为空；已实现 `Scene::get_unhandled_file_paths()` 记录真正失败的文件 |
| 语言判定 | `.ets` 依次判 ARKTS1_1 / ARKTS1_2 | 一致（`.ets` 文件分别得到 1 和 2），`.ts` 得到 0 |
| 语言 getter 位置 | 文件/类/字段/方法/命名空间/导入/导出都有 | 已补文件、类、字段、方法；命名空间/导入/导出仍缺 |

### 4.5 本轮评估后暂缓的单元

| 单元 | 暂缓原因（已实测） |
|---|---|
| `core/base/EmptyArrays.test.ts` | 断言 JS 冻结共享数组的**对象同一性**与 `TypeError`（`Object.isFrozen`、`toBe(EMPTY_VALUES)`）。Rust 用 `Vec`，无冻结/共享实例概念，该语义无法表达，归入“JS 运行时语义”类不迁移。 |
| `core/model/DummyStmtInitializer.test.ts` | 实测两处不满足：① `ArkField::get_initializer()` 恒为空——`set_initializer` 在整个 crate 内**没有任何调用点**（字段初始化表达式目前被展开进 `%instInit` 方法体，未回挂到字段）；② 部分含 `If` 的块 `successor_blocks` 为空（CFG 后继未回填）。**已补字段初始化器建模**（`tests/field_initializer.rs` 通过）：成员构建期按“语句数差集”收集，过滤 `Dummy` 语句后存入 `field_sig_id → stmt_ids`，在**类最终 `register_class` 之前**统一回填（同时更新 field 注册表模型），避免被旧克隆覆盖。剩余缺口：`If` 块后继链接——实测定位为**字段初始化器的 CFG 只有单个块**：`%instInit`/`%statInit` 把 `if true != false`、then 分支 `%0 = 1`、else 分支 `%0 = 2`、字段赋值、`return` 全部塞进 block0，且 `successor_blocks` 为空（该 fixture 的 7 个 If 中有 2 个如此，正对应 `x = true ? 1 : 2` 与 `static y = false ? 3 : 4`）。根因已定位到 `ark_class_builder::build_init_method`：它把 `init_stmts` 全部塞进同一个 `BasicBlock`，并在第 476 行**跳过了 `DUMMY_CONDITIONAL_OPERATOR*` 标记语句**——而这些标记正是分支边界（IF_TRUE / IF_FALSE / END）。**已修复**：`build_init_method` 现在识别 `DUMMY_CONDITIONAL_OPERATOR_*` 标记（不再丢弃），把初始化语句切成「前置+If」「then」「else」「后置+return」四块并连边（`head→then/else`、`then/else→tail`）；无条件分支时仍保持单块。`tests/dummy_stmt_initializer.rs` 三个断言（初始化器无 Dummy、If 块两后继、return 块可达）通过。 |
| `core/graph/DependsGraph.test.ts` | TS 的 `DependsGraph` 是通用依赖图（节点/边 API），Rust 只有 `ModuleDepGraph`（模块专用）。直接迁移会把通用图语义写成模块图断言，需先抽出通用 `DependsGraph`。 |
| `save/` 波次（16 个） | 这些测试把 Rust/TS 输出与 `tests/resources/**` 的期望 IR 逐字比对；当前文本 IR 基线为 27/36，直接迁移会让 9 个资源必然失败。需先收敛 IR 差异（`cfg` 983 行、`Sdk` 606 行等，见 `m1-parity-gaps.md`），或把期望改为“与 TS 当前输出一致”的运行时对照。 |

### 4.3 明确不迁移的单元与理由

| TS 测试 | 不迁移理由 |
|---|---|
| `core/common/StringUtils.test.ts` | 断言的是 TS 内部缓存的两种调用路径一致（`extractSourceTextByFullPosition(text, pos, buildLineStarts(text))` 等于不传行表的版本）。Rust 的行表在构建期一次生成并存在文件模型上（`ArkFile::get_line_starts`），**不存在该缓存分歧**；`build_line_starts` 已被 `method_builder.rs`、`method_signature.rs` 覆盖，文件行表也已由 `m1_regressions.rs`、`modules.rs` 断言。迁移只会重复已有断言。 |
| `BuildSceneByFiles.test.ts` | 测的是 TS 的 `buildFromProjectFiles` / `buildSceneFromFiles` 入口形态。Rust 用 `build_config(name, project_dir, sdks, Some(&files))` + `build_scene_from_project_dir` 覆盖同一语义（见 `tests/build_scene.rs`）。**Rust 缺“按相对文件清单构建”的入口是产品缺口**，等真实消费方（如 IDE 增量）出现再补，不应为迁测试而加 API。 |
| `IntMap.test.ts` / `PackedSparseMap.test.ts` | 两者都是 TS 侧 `utils` 的内部数据结构；Rust 对应结构未作为公共 API 暴露，断言其内部行为没有迁移价值。若将来 Rust 暴露等价容器，再补针对性测试。 |
| `Promise.test.ts` / `ViewTreeRecursion.test.ts` / `logger.test.ts` | JS 运行时语义（Promise 调度、日志器）；Rust 无对应运行时概念，改由 Rust 侧等价能力单独覆盖。 |

## 5. 缺失 API 清单（产品侧 backlog，按出现次数）

```text
beforeAll/afterEach 等为测试框架符号，已排除
SignatureCanonicalizerRegistry   21
buildScene（tests/unit/common 的辅助函数，非产品 API）17
ArkAssignStmt / ArkReturnVoidStmt / ArkIfStmt / ArkInvokeStmt  15/8/5/5
CallGraphBuilder   14
Language   9        Pag（PTA 的 pag）9        SourceFilePrinter 9
PointerAnalysis / PointerAnalysisConfig   8/8
ModuleDepthLevel   6        ClassCategory   6        ModelUtils 5
ModuleBuilder   5          ArkInstanceFieldRef 5      NumberConstant 5
SourceClassPrinter 5       ArkIRFilePrinter 4         ArkStaticFieldRef 4
PrinterBuilder 4           ContextType 4
```

解读：缺失集中在 **TS 侧具体类名**（`ArkXxxStmt` 家族、`SourceXxxPrinter`、`PrinterBuilder`）与 **尚未移植的子系统**（PTA 的 `Pag`/`PointerAnalysis`、`CallGraphBuilder`、`ModuleDepthLevel`）。Rust 侧对应实现是不同形态（`StmtKind` 枚举、`save::*` 函数、`graph::call_graph`），因此这些测试**不能逐字迁移**，只能按 Rust API 重写断言。

## 5.1 已迁移单元的行为差异记录

`TempSignatureCanonicalizer` 迁移时确认的差异（Rust 与 TS 语义不同，测试按 Rust 语义断言）：

| 行为 | TS | Rust |
|---|---|---|
| 同值不同实例 `register` | 不同 ID | 不同 ID（一致） |
| **同一实例重复** `register` | 幂等，返回同一 ID | **每次分配新 ID**（临时空间只做实例索引，不做值去重） |
| 查询既有 ID | `getExistingTempId`（-1 表示没有） | 无此方法，只有 `get` / `get_replacement` |
| 统计 | `getStats()` 返回五元组 | 分散为 `live_count` / `total_registered` / `retired_count` |
| 越界查询 | `get(-1)` 返回 undefined | `usize` 参数，无负值；越界返回 `None` |

## 6. 推进策略

1. 先迁第 4 节中"可迁移"的 8–10 个单元，每个单元一个 `tests/<name>.rs`，断言条数不少于 TS 侧
2. 对"部分可迁移"，先看 Rust API 形态，再决定改写或标注暂缓
3. PTA / ModuleDepth / SourcePrinter 家族等需要产品实现后再补测，记入 M4/M5 待办
4. 共享数据：Rust 测试通过 `CARGO_MANIFEST_DIR` 上溯到仓库根，直接读 `tests/resources`、`tests/samples`、`.vscode.sample`，不复制

## 7. 目标 1–4 的推进台账（2026-12-12）

| 轮次 | 产出 | 验证 |
|---|---|---|
| 1–2 | 盘点 `tests/unit` 135 文件并三分类；迁 `GetAllFiles` | cargo test 全绿 |
| 3–6 | 迁 `TempSignatureCanonicalizer`、`Canonicalizer`、`Decorator`、`Json5Parser`、`BuildScene`+`Anonymous`、`ImportCircularDependency`；记录 TS/Rust 行为差异 | 同上 |
| 7–9 | 迁 `ArkField`、`ArkImport`、`ArkFile`；补 `get_code`/位置 getter、`Scene::get_unhandled_file_paths`、模型语言 getter | 同上 |
| 10–13 | 迁 `ModelGetId`、`DefUseChain`、`Trap`；建 27 资源 TS IR 基线 + 覆盖度校验 | 同上 |
| 14–16 | 抽 `DependsGraph`（DOT 逐字一致）；语句级到达定义（编号对齐 TS） | 同上 |
| 17–20 | `cfg` 逐文件分诊；修复标签语句降级与 `labelExit` 登记 → labeledStatement 差异归零，`cfg` 983→940 | 同上 |
| 21–24 | `cfg` 小项分诊：`increment`（for 增量/条件同块，11 行，落点在循环体语句生成）、`mixOfStatements`（try/catch 10 行）、`closure`（推理 4 行） | 同上 |

### 仍未完成（四项的剩余部分）

| 目标 | 剩余 | 性质 |
|---|---|---|
| 3 ReachingDefinition | 数值逐字对照 | 依赖 `cfg` 结构（条件表达式/循环块划分） |
| 4 save/ 波次 | 14 个依赖 `tests/resources/save` 的单元 + 2 个 printer API 单元 | 前者依赖 IR 收敛，后者需 `PrinterBuilder`/`PrinterUtils` 等价 API |
| cfg | 940 行（话 897 try/finally） | 结构性：try/finally 块划分与 return 快照 |
| 其他 | `increment` 11 行、`closure` 4 行、`mixOfStatements` 10 行 | 分别为块合并、闭包参数推理、try/catch |

## 8. 交接状态（2026-12-12，本轮复核）

```text
cargo xtask check-all            ✅ 0 error
cargo test --workspace --locked  ✅ 506 passed / 0 failed
text IR parity                   ✅ 27/36
工作区                           ✅ 干净
```

### 已完成（目标 1、2 及其连带）

| 项 | 结果 |
|---|---|
| 目标 1 `DummyStmtInitializer` | ✅ 字段初始化器回挂 + 条件初始化器分支 CFG |
| 目标 2 `DependsGraph` | ✅ 通用依赖图，DOT 与 TS 逐字一致 |
| 迁移单元 | 19 个（含纯逻辑单元与 2 个 CLI 行为单元） |
| Rust 用例 | 368 → 521 |

### 阻塞（目标 3、4 的共同前置 = IR 收敛）

| 项 | 现状 | 前置 |
|---|---|---|
| 目标 3 数值对照 | 语句级实现与编号约定已就位，12 条期望中 3 条吻合 | `cfg` 结构收敛 |
| 目标 4 的 14 个 save 单元 | 基线机制与覆盖度校验就位 | `tests/resources` 期望文本需与 Rust 输出一致 |
| `cfg` 940 行 | try/finally 897（4 次改动尝试零变化/变差）、其余 43 | 需完整读 `rebuild_try_blocks` 再改 |
| `closure` 4 行 | 写入行(4801) 与打印行(7002) 错位，4 种修法无效 | 需定位 7002 的注册时机 |

### 下一步（按性价比）

1. 用充足上下文读 `rebuild_try_blocks` + `is_abort_tail` 全链路，产出一次正确改动（预期 `cfg` −800 量级）
2. 修 `script/diag/parity-one.sh` 之外的全量脚本（`/tmp/parity.sh` 未入库），把基线生成脚本纳入仓库，避免基线漂移再次误导
3. 再回头处理 `closure`（依赖 1 完成后易定位）

### 本轮会话的 IR 收敛（第 77–97 轮）

| 修复 | 效果 |
|---|---|
| 嵌套 finally 副本重复复制 | cfg 940 → 756 |
| no-finally 路径的多余后继 | cfg 756 → 754，tc2 归零 |
| finally 路径的重复连边 | model 246 → 245，tc3 归零 |
| 外层 pending finally（延迟 prune + 映射重定向） | cfg 754 → 312，model 245 → 219 |
| TS 式区域集合 + 副本穿透 + 同级源序 | cfg 312 → 132，model 219 → 158 |
| 原始块 source 集合（退出循环的 finally 路径） | cfg 132 → 51 |
| break/continue 包一层 abrupt 语句 | cfg 51 → 33 |
| abort 尾重定向到 finally 副本（外层 finally 接续） | cfg 33 → 33，TryFinallySample 归零 |

```text
cfg 差异   983 → 33（累计 −950）      model 265 → 158
text_pass  27/36（不变）              Rust 用例 521 → 526
TryFinallySample  426 行 diff → 0（逐字节一致）
最小 fixture  tf · tc2 · tc3 · tr · c5/c10/c34/c37/c41/c47（全部与 TS 逐字节对照）
剩余 cfg 差异  loop 18 · increment 11 · closure 4（均非 try/finally）
```

