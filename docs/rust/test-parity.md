# TS UT 与 Rust 集成测试对照

> 位置：`rust/crates/arkanalyzer-tests/tests/`；fixture：`tests/fixtures/scene/`（`main.ts` + `helper.ts`）。
> 运行：`cargo test -p arkanalyzer-tests`。
> 口径：只通过 `arkanalyzer` 门面 API 断言，不依赖 core 内部实现；同一 fixture 覆盖多个 TS 用例的公共部分。

## 1. 已覆盖

| Rust 测试文件 | 对照的 TS UT | 断言要点 |
|---|---|---|
| `scene_build.rs` | `BuildScene.test.ts`、`SceneIntegration.test.ts`、`SceneValidator.test.ts` | 项目文件与 SDK 文件分离、类/接口/命名空间可见、顶层函数落在默认类、import/export 记录、继承关系与接口名 |
| `model_graph.rs` | `ModelRelationshipID.test.ts`、`SceneValidator.test.ts` | file/class/method 按 id 往返取回、声明者 id 回链、默认类 id、body → cfg 下标有效、签名可从模型 id 解析、类成员集合 |
| `signatures_types.rs` | `SignatureCanonicalizer.test.ts`、`SignatureModelCanonicalizer.test.ts`、`Type.test.ts`、`TypeCanonicalizer.test.ts` | 签名 canonicalize 去重、类/方法签名全限定渲染、子签名按值比较、返回值/字段类型渲染、unclear 判定 |
| `cfg_ir.rs` | `CfgStructualAnalysis.test.ts` | 每个方法体都有 CFG、分支语句双后继、块前后驱对称、语句操作数指向有效值、locals 与形参 |
| `save_output.rs` | TS `Printer`/`JsonPrinter` 相关用例 | text IR 关键结构、DOT 可解析、JSON 合法且带签名/命名空间、项目级 dump 覆盖多文件 |
| `config_errors.rs` | `Config.test.ts` | `SceneConfig::new(None)` 默认值、项目目录解析、JSON 配置构建、`Config`/`Io` 错误分类 |
| `config_options.rs` | `MethodBodyBuildConfig.test.ts`、`Sdk.test.ts`（部分） | 关闭 `enable_method_body_build` 只影响默认类方法体与 CFG 数量；关闭 `enable_built_in` 不加载 SDK 文件 |
| `inference.rs` | `InferArray.test.ts`、`ExprInfer.test.ts`（部分） | `infer_types(1)` 后返回类型保持、局部变量类型可读出 |
| `smoke.rs` | `BuildScene.test.ts`（最小冒烟） | 空项目可构建、文件注册成功 |

## 2. 暂未覆盖

全量逐文件状态见第 4 节：142 个 TS 用例文件中，**25 个已覆盖、25 个可补未覆盖、92 个受阻**。下表按受阻原因归类：

| TS UT | 原因 |
|---|---|
| `ModuleBuilder.test.ts`、`ModuleCache.test.ts`、`ModuleDepth.test.ts`、`AnalyseByModule.test.ts` | Rust 无模块系统，见 roadmap §3.2 P0 |
| `AnalysisAlgorithm.test.ts`、`CallGraphUtils*.test.ts`、`DummyMain.test.ts` | 无调用图/指针分析 |
| `StaticSingleAssignmentFormer.test.ts` | 无 SSA |
| `StageStatistics.test.ts`、`MemoryMonitor.test.ts` | 无统计与内存观测 |
| `ASTRansformer`/`AstTreeUtils.test.ts`、`FrontendBuilder.test.ts` | 不暴露 AST |
| `IntMap`/`PackedSparseMap`/`IntWorkList`/`Canonicalizer` 等工具单测 | 工具未从门面导出 |
| `Anonymous.test.ts`、`LocalClassResolution.test.ts`、`ImportCircularDependency.test.ts` | Rust 有对应能力，但缺 fixture；可后续补（第 4.2 节列了具体做法） |

## 3. 补测试的约定

1. fixture 放 `tests/fixtures/<name>/`，只写 parser 已支持的子集语法（当前 fixture 用 `.ts` + 类/接口/命名空间/import）。
2. 断言走门面：`Scene`、`ArkFile/ArkClass/ArkMethod/ArkField/ArkNamespace`、`Cfg/BasicBlock`、`IrArena`、签名与类型渲染。
3. 优先断言**语义关系**（id 回链、边对称、去重命中），避免断言内部下标与固定计数，降低脆弱性。
4. 公共查找逻辑放 `tests/common/mod.rs`，新增用例直接复用，不要重复构建 Scene。

## 4. 全量清单（142 个 TS 用例文件）

> 统计口径：`tests/unit/**/*.test.ts` 共 142 个文件；状态按「该文件的主要能力在 Rust 是否可测」分类，**不代表逐条 it 已等价移植**。

| 状态 | 数量 | 含义 |
|---|---|---|
| 已覆盖 | 25 | Rust 有对应集成测试，覆盖该文件的主要行为 |
| 可补未覆盖 | 25 | 当前 Rust 能力可测，但尚未移植 |
| 受阻 | 92 | 依赖 Rust 尚未实现的能力（模块系统、调用图/PTA、VFG、数据流/SSA、ViewTree、C++、统计、AST、TS 工具类） |

### 4.1 已覆盖

| TS 用例 | Rust 测试 |
|---|---|
| `BuildScene.test.ts` | `scene_build.rs` |
| `CfgStructualAnalysis.test.ts` | `cfg_ir.rs` |
| `Config.test.ts` | `config_errors.rs` |
| `ExprInfer.test.ts` | `inference.rs` |
| `InferArray.test.ts` | `inference.rs` |
| `MethodBodyBuildConfig.test.ts` | `config_options.rs` |
| `ModelRelationshipID.test.ts` | `model_graph.rs` |
| `SceneIntegration.test.ts` | `scene_build.rs` |
| `SceneValidator.test.ts` | `scene_build.rs / model_graph.rs` |
| `Sdk.test.ts` | `config_options.rs / scene_build.rs` |
| `SignatureCanonicalizer.test.ts` | `signatures_types.rs` |
| `SignatureModelCanonicalizer.test.ts` | `signatures_types.rs` |
| `Type.test.ts` | `signatures_types.rs` |
| `TypeCanonicalizer.test.ts` | `signatures_types.rs` |
| `core/graph/BasicBlock.test.ts` | `basic_block.rs` |
| `core/graph/Cfg.test.ts` | `cfg_blocks.rs` |
| `core/model/ArkBodyTest.test.ts` | `model_graph.rs / cfg_ir.rs` |
| `core/model/ArkClass.test.ts` | `model_graph.rs / scene_build.rs` |
| `core/model/ArkField.test.ts` | `model_graph.rs / signatures_types.rs` |
| `core/model/ArkFileTest.test.ts` | `model_graph.rs` |
| `core/model/ArkMethod.test.ts` | `model_graph.rs` |
| `core/model/ArkNamespace.test.ts` | `scene_build.rs / model_graph.rs` |
| `save/ArkIRPrinter.test.ts` | `save_output.rs` |
| `save/JsonPrinter.test.ts` | `save_output.rs` |
| `save/PrinterBuilder.test.ts` | `save_output.rs` |

### 4.2 CFG 块级用例对齐

`core/graph/Cfg.test.ts` 的 12 组 `testBlocks`（共 128 个方法）已整体移植到 Rust：

- 用例数据：`rust/crates/arkanalyzer-tests/tests/cfg_expect/blocks.json`，由 TS 的 `tests/resources/cfg/*/*Expect.ts` 生成（导出名 → 方法名的映射在这里固化）。
- 生成命令（Node ≥ 22.6，仓库脚本已按 Node 24 验证）：
  `node --experimental-strip-types rust/scripts/gen-cfg-blocks-expect.mjs`
- Rust 用例：`rust/crates/arkanalyzer-tests/tests/cfg_blocks.rs`，逐块比较 `id` / `stmts` / `preds` / `succes` / `exceptionalPreds` / `exceptionalSucces`，并校验块数量。
- 构建方式对齐 TS UT：**关闭 builtin SDK 且不做类型推导**（TS 的 `buildFromProjectDir` 不加载 SDK）。TS 期望里的 `@%unk` 与 Rust 打开 SDK 后的正式签名因此不同，测试必须在同一配置下比较。
- 已知的 4 处「构建期 vs 推导期」差异按等价形式归一（仅影响 `loop/case1`、`loop/case2`、`labeledStatement/labelForOf`）：
  - for-of 的 `next` 签名：TS UT 为 `%unk.next()`，Rust 构建期直接解析为 `Iterator.next(...)`；
  - for-of 元素的 cast：TS UT 为 `<unknown>`，Rust 构建期直接细化到 `<number>` 等原始类型。
  - 二者在 `--infer 1` 门禁下与 TS 完全一致（Rust 把 TS 的推导期工作提前到了构建期），因此测试对这两类字符串做归一后比较其余部分。
- TS `testBlocks` 里的 `getStmts().length === getStmtToBlock().size` 断言未移植：Rust 在场景构建完成后清空 `stmt_to_block`（内存优化），不影响块级比较。
- `case11` 的 finally 副本源码行断言（TS 的 `getOriginFullPosition()?.getFirstLine() == 21`）移到 `try_finally_copies_keep_their_source_line`；`case2` 的 `getOperandOriginalPosition()` 断言暂不可移植——Rust 语句只保存 `origin_full_position`，没有逐操作数位置。
- `core/graph/BasicBlock.test.ts` 的语句/前驱/后继/异常边用例已移植到 `basic_block.rs`；`validate()`、`toString()`、`setPredecessorBlock()/setSuccessorBlock()` 等 Rust 未移植的 API 不在此列（见 [ts-vs-rust-api.md](ts-vs-rust-api.md) §3.9）。

### 4.3 可补未覆盖

| TS 用例 | 备注 |
|---|---|
| `Anonymous.test.ts` | 缺匿名类 fixture |
| `ArkIRTransformer.test.ts` | 表达式降级，IR 侧可测 |
| `BuildSceneByFiles.test.ts` | 需用 SceneConfig::build_config 追加文件列表 |
| `ExportInfo.test.ts` | 待评估 |
| `ImportCircularDependency.test.ts` | 缺循环依赖 fixture |
| `LocalClassResolution.test.ts` | 缺局部类 fixture |
| `ReverseTopoInvariant.test.ts` | 需断言 built_file_order 拓扑序 |
| `TypeIsUnclear.test.ts` | TypeData::is_unclear 可测 |
| `TypeToStringCircular.test.ts` | type_to_string 循环引用 |
| `core/base/Constant.test.ts` | 经 ValueData::Constant 断言 |
| `core/base/Decorator.test.ts` | 待评估 |
| `core/base/DefUseChain.test.ts` | 待评估 |
| `core/base/EmptyArrays.test.ts` | 边界用例 |
| `core/base/Local.test.ts` | 经 body.locals 与 ValueData::Local 断言 |
| `core/base/Position.test.ts` | FullPosition 字段可读 |
| `core/base/Ref.test.ts` | 经 ValueData 的 ref 变体断言 |
| `core/base/Stmt.test.ts` | 经 IrArena::stmt 断言 |
| `core/base/Trap.test.ts` | ArkBody::get_traps |
| `core/model/ArkExport.test.ts` | 经 ArkFile::get_export_infos 断言 |
| `core/model/ArkImport.test.ts` | 经 ArkFile::get_import_infos 断言 |
| `core/model/MergeIdempotency.test.ts` | 待评估 |
| `core/model/OriginNameRemoval.test.ts` | 待评估 |
| `core/model/ShortNameResolution.test.ts` | 待评估 |
| `reproduce_issues.test.ts` | 历史 bug 回归，需逐条确认 Rust 是否复现 |
| `save/PrinterUtils.test.ts` | 待评估 |

### 4.4 受阻

| 分组 | 数量 | 文件 |
|---|---|---|
| cg/ | 4 | `aliasDuplication.test.ts`、`cha.test.ts`、`recursive.test.ts`、`rta.test.ts` |
| cli/ | 2 | `callReachability.test.ts`、`irCommand.test.ts` |
| concurrent/ | 3 | `pta/taskpool.test.ts`、`pta/worker.test.ts`、`sdk/sdk.test.ts` |
| core/ | 11 | `common/ExpressionLowering.test.ts`、`common/StringUtils.test.ts`、`dataflow/ReachingDefiniton.test.ts`、`graph/DependsGraph.test.ts`、`graph/ModuleDepGraph.test.ts`、`graph/SCC.test.ts`、`model/ArkMetadata.test.ts`、`model/DummyStmtInitializer.test.ts`、`model/ModelGetId.test.ts`、`model/SdkGlobalProbing.test.ts`、`model/TagsBitfield.test.ts` |
| cppCore/ | 7 | `basicFeatures/signature.test.ts`、`checker/FuncParam.test.ts`、`export/ExportInfo.test.ts`、`graph/Cfg.test.ts`、`graph/LocalClassResolution.test.ts`、`graph/RangeForBeginEndType.test.ts`、`graph/SCC.test.ts` |
| pta/ | 7 | `AVMetadataLiteral.test.ts`、`ArrayFieldOut.test.ts`、`DataDS.test.ts`、`Export.test.ts`、`FunctionBuiltin.test.ts`、`closure.test.ts`、`container.test.ts` |
| root | 45 | `AnalyseByModule.test.ts`、`AnalysisAlgorithm.test.ts`、`ArkModule.test.ts`、`AstTreeUtils.test.ts`、`CallGraphUtils.test.ts`、`CallGraphUtilsManager.test.ts`、`Canonicalizer.test.ts`、`CanonicalizerValidator.test.ts`、`CanonicalizerValidatorSmoke.test.ts`、`DummyMain.test.ts`、`FieldSignatureToMapKey.test.ts`、`FileUtils.test.ts`、`FrontendBuilder.test.ts`、`GetAllFiles.test.ts`、`IntMap.test.ts`、`IntWorkList.test.ts`、`Json5Parser.test.ts`、`LRUCacheDecorator.test.ts`、`MemoryMonitor.test.ts`、`ModelUtils.test.ts`、`ModuleAnalysisConfig.test.ts`、`ModuleBuilder.test.ts`、`ModuleCache.test.ts`、`ModuleDepth.test.ts`、`ModuleUtils.test.ts`、`PackedSparseMap.test.ts`、`PassMgr.test.ts`、`PathTransfer.test.ts`、`Promise.test.ts`、`SceneCanonicalizerIntegration.test.ts`、`SceneValidatorFwk.test.ts`、`SignatureCanonicalizerRegistry.test.ts`、`SparseBitVector.test.ts`、`StageStatistics.test.ts`、`StaticSingleAssignmentFormer.test.ts`、`StringUtils.test.ts`、`TempIDMechanism.test.ts`、`TempSignatureCanonicalizer.test.ts`、`TypeCanonicalizerIntegration.test.ts`、`TypeInference.test.ts`、`ValueAsserts.test.ts`、`ValueUtil.test.ts`、`ViewTree.test.ts`、`ViewTreeRecursion.test.ts`、`logger.test.ts` |
| save/ | 12 | `SourceBasic.test.ts`、`SourceClasses.test.ts`、`SourceControlFlow.test.ts`、`SourceEnums.test.ts`、`SourceFor.test.ts`、`SourceGenerics.test.ts`、`SourceModules.test.ts`、`SourceNamespace.test.ts`、`SourceThrow.test.ts`、`SourceTrap.test.ts`、`SourceTypeAlias.test.ts`、`SourceViewTree.test.ts` |
| script/ | 1 | `vendorOhosTypescript.test.ts` |
