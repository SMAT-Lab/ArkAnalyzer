# TS / Rust 测试：覆盖对照与 fixture

> 本文由「TS UT 与 Rust 集成测试对照」和「TS / Rust 共用测试 fixture 的结构调整」合并而成。

## A. TS UT 与 Rust 集成测试对照

> 位置：`rust/crates/arkanalyzer-tests/tests/`；fixture：`tests/fixtures/scene/`（`main.ts` + `helper.ts`）。
> 运行：`cargo test -p arkanalyzer-tests`。
> 口径：只通过 `arkanalyzer` 门面 API 断言，不依赖 core 内部实现；同一 fixture 覆盖多个 TS 用例的公共部分。

### 1. 已覆盖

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

### 2. 暂未覆盖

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

### 3. 补测试的约定

1. fixture 放 `tests/fixtures/<name>/`，只写 parser 已支持的子集语法（当前 fixture 用 `.ts` + 类/接口/命名空间/import）。
2. 断言走门面：`Scene`、`ArkFile/ArkClass/ArkMethod/ArkField/ArkNamespace`、`Cfg/BasicBlock`、`IrArena`、签名与类型渲染。
3. 优先断言**语义关系**（id 回链、边对称、去重命中），避免断言内部下标与固定计数，降低脆弱性。
4. 公共查找逻辑放 `tests/common/mod.rs`，新增用例直接复用，不要重复构建 Scene。

### 4. 全量清单（142 个 TS 用例文件）

> 统计口径：`tests/unit/**/*.test.ts` 共 142 个文件；状态按「该文件的主要能力在 Rust 是否可测」分类，**不代表逐条 it 已等价移植**。

| 状态 | 数量 | 含义 |
|---|---|---|
| 已覆盖 | 25 | Rust 有对应集成测试，覆盖该文件的主要行为 |
| 可补未覆盖 | 25 | 当前 Rust 能力可测，但尚未移植 |
| 受阻 | 92 | 依赖 Rust 尚未实现的能力（模块系统、调用图/PTA、VFG、数据流/SSA、ViewTree、C++、统计、AST、TS 工具类） |

#### 4.1 已覆盖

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

#### 4.2 CFG 块级用例对齐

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
- `case11` 的 finally 副本源码行断言（TS 的 `getOriginFullPosition()?.getFirstLine() == 21`）移到 `try_finally_copies_keep_their_source_line`；`case2` 的 `getOperandOriginalPosition()` 断言由 `operand_positions.rs` 的逐操作数位置用例覆盖（Rust 的逐操作数位置在 `IrArena.operand_positions` varint 池里，不是 `Stmt` 字段）。
- `core/graph/BasicBlock.test.ts` 的语句/前驱/后继/异常边用例已移植到 `basic_block.rs`；`validate()`、`toString()`、`setPredecessorBlock()/setSuccessorBlock()` 等 Rust 未移植的 API 不在此列（见 [ts-vs-rust-api.md](../api/ts-vs-rust-api.md) §3.9）。

#### 4.3 可补未覆盖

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

#### 4.4 受阻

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

---

## B. TS / Rust 共用测试 fixture 的结构调整

> 目标：输入语料一份、期望值一份，TS 与 Rust 各自只留一层薄适配。
> 现状结论：**输入已经在事实上共用了（靠手工复制），期望值完全没有共用（是两种语言各自的代码）**。
> 验收口径见 [roadmap.md](../roadmap/roadmap.md)；本文 A 部分是用例覆盖对照。

### 1. 结论

1. 现在 Rust 的 7 个 fixture 目录是 `tests/resources/` 的**逐字节副本**，靠人肉同步，属于漂移风险而不是复用。
2. 44 个语料目录里混着两种东西：**输入**（`XxxSample.ts`，语言中立）和**期望**（`XxxExpect.ts`，是 TS 模块，被 `tests/unit` 直接 import）。后者是共用的真正障碍。
3. 两侧路径定位有 5 套写法（TS 3 套、Rust 2 套），其中 Rust 还有跨 crate 取 fixture 的写法。
4. 一批"看起来是共享资产"的目录（`rust/internal/research/*-golden`、`rust/internal/app-cases`）**没有任何测试消费**，已在 2026-12-19 清理。
5. 语料落在 prettier 与 tsc 的作用域里：`npm run format` 会改写语料，`out/tests/resources/` 下有 46 个编译产物。

共享的正确边界是：**字符串 / JSON 可表达的输出 + 两侧同名的「抽取器」**，不是"共享模型对象"。任意结构无法跨语言序列化，硬做会失控。

### 2. 现状实测

#### 2.1 TS 侧

| 项 | 实测 |
|---|---|
| `tests/resources/` | 44 个目录 / 489 文件 / 3.7 MB |
| `tests/cppResources/` | 1.1 MB（仅 C++ 前端用） |
| `tests/samples/` | 440 KB，手写脚本，不属 vitest |
| `tests/unit/**/*.test.ts` | 142 个，其中 **29 个**直接引用 `tests/resources` |
| 路径写法 | cwd 相对 `'./tests/resources/...'` **42** 处；`path.join(__dirname, '../../tests/resources/...')` **14** 处；`path.resolve('tests/resources/...')` **8** 处 |
| `tests/unit/**/*Expect*.ts` | **0** 个（`AGENTS.md` 里约定的位置实际没在用） |
| `tests/resources/**/*Expect*.ts` | **43** 个，被 `tests/unit` 以 `import ... from '../../../resources/cfg/loop/LoopExpect'` 方式引入 |
| 语料被编译 | `out/tests/resources/` 下有 **46** 个 `.js` 产物 |
| 格式约束 | 无 `.prettierignore`；`format` 脚本覆盖 `tests/`；`.prettierrc` 要求 4 空格，而语料里 **21+** 个文件是 2 空格缩进 |

三条硬约束（任何"挪语料"的方案都必须先解决）：

- `tsconfig.json` 的 `include` 只有 `src/**`、`tests/unit/**`、`tests/HeapDumpTest.ts`；语料靠 `import` 被 TS program 拉进来，所以**期望值必须留在 `tests/` 下才能被 `tsc --noEmit` 检查**。输入语料则不需要被编译。
- `vitest.config.ts` 的 `include` 是 `tests/unit/**/*.test.ts`，语料放哪儿都不会被当测试跑。
- `SignatureCanonicalizerRegistry` 是全局单例，`tests/unit/common.ts` 的 `buildScene()` 里 `dispose()` 是必需的；任何新建的 fixture 加载器必须复用它，不能另起一套构建入口。

#### 2.2 Rust 侧

| 位置 | 数量 | 与 TS 关系 |
|---|---|---|
| `crates/arkanalyzer-core/tests/fixtures/` | 9 目录 / 34 文件 | **7 个与 `tests/resources/<同名>` 逐字节相同**（sha256 manifest 比对通过）：`scene`、`nsAnonObject`、`nsAnonNumbering`、`moduleMainEntry`、`genericTypeLiteral`、`condExprTempBranch`、`emptyForLoop`；另 2 个 Rust 独有：`m1regressions`、`modules` |
| `crates/arkanalyzer-tests/tests/fixtures/scene/` | 2 文件 | 手写的第三个"scene"，与上面两个都不同 |
| `crates/arkanalyzer-parser/tests/` | 1 个测试文件 | `diagnostics.rs`；迁移期 AST dump 语料已不再接入测试 |
| `crates/arkanalyzer-core/tests/photos_equivalence.rs` | — | 输入以字符串字面量内联在 `.rs` 里，逃出了语料目录 |

路径定位：`CARGO_MANIFEST_DIR` 共 **21** 处 / **12** 个文件，最差的是跨 crate 相对路径：

```rust
// crates/arkanalyzer/tests/dump_format.rs:5
concat!(env!("CARGO_MANIFEST_DIR"), "/../arkanalyzer-core/tests/fixtures/scene/mainModule")
```

未被消费的"僵尸资产"（已于 2026-12-19 清理）：

| 目录 | 体量 | 谁读它 |
|---|---|---|
| `rust/internal/research/*-golden/` | 19 目录 / 39 文件，**全部已入 git** | 无人。生成脚本是 `internal/app-cases/harness/gen_*.js`，`.rs`/`.toml`/`.sh` 中对 `ops.json`、`golden.json` 的引用为 **0** |
| `rust/internal/app-cases/` | 578 文件（23 case × stdout/stderr + `*.toml` + digest 清单 + 26 个 harness JS） | 无人。由外部 `rust-anything` replay 工具驱动，不在 `cargo test` 链路里 |

同一批清理还删除了无引用的 `rust/internal/examples/core/` 与 `rust/internal/app-fallback/`。`rust/internal/` 现在只保留迁移文档与研究笔记，共 17 个 Markdown 文件。

### 3. 五个结构性障碍

| # | 现象 | 后果 |
|---|---|---|
| P1 | Rust 靠复制 TS 语料 | 改 TS 语料后 Rust 静默变旧；同一个 fixture 有两个真相 |
| P2 | 期望值是 TS 模块（43 个 `*Expect.ts`）或 `.test.ts` 里的模板字符串 | Rust 无法读取；想共用只能重写成数据 |
| P3 | 5 套路径写法，含跨 crate 相对路径 | 换目录 = 全仓改字符串；且 `dump_format.rs` 依赖 crate 内部布局 |
| P4 | 39 个 golden + 578 个 app-case 没人消费（已清理） | 占 git 体积、看起来"有对照"实际没有门禁；真出问题不会被发现 |
| P5 | 语料在 prettier（`tests/`）与 tsc（靠 import 拉入）作用域内 | `npm run format` 会改写输入语料；挪语料会同时动 `out/` 布局与类型检查范围 |

### 4. 目标结构

把「输入」「期望」「用例声明」三类东西分开，且**输入语料整体移出 prettier / tsc 的作用域**：

```
repo/
├── fixtures/                          # 唯一语料根：纯数据，禁止被 formatter / tsc 处理
│   ├── README.md                      # 约定：只读、命名规则、如何新增
│   ├── projects/                      # 可被 Scene 直接构建的工程目录（原 tests/resources 的输入部分）
│   │   ├── scene/{mainModule/main.ts, mainModuleEts/sample.ets}
│   │   ├── nsAnonObject/mainModule/main.ts
│   │   ├── moduleMainEntry/...
│   │   └── ...
│   ├── sdk/                           # 原 tests/resources/Sdk（1.2 MB）
│   ├── cases/<case-id>/               # 用例声明 + 期望，一个 case 一个目录
│   │   ├── case.json                  # 怎么构建、断言什么
│   │   └── golden.json | golden.txt   # 语言中立期望
│   └── normalizers.json               # 归一化规则名 → 语义说明（两侧同名实现）
│
├── tests/unit/**/*.test.ts            # TS 测试代码与 TS 专属期望（保留，继续被 tsc 检查）
└── rust/crates/arkanalyzer-testkit/   # Rust 侧适配层（publish = false）
```

两个关键点：

- **`projects/` 与 `cases/` 分开**。一个工程可以服务多个 case（不同 `infer` / config / printer），这正是现在 Rust 需要复制语料的根因——它没有"用例维度"的表达能力，只能复制"输入维度"。例：`fixtures/projects/scene` 一个目录同时支撑 `scene_build`、`scene_json_config`、`scene_ets` 三个 case。
- **`*Expect.ts` 不进 `fixtures/`**。它们留在 `tests/unit/` 附近（或改写成 `golden.json`）。共用的是数据，TS 的期望模块是 TS 的实现细节。

`tests/resources` 的处置有两个选项，见 §8 决策 A。

### 5. case / golden 契约

#### 5.1 `case.json`

```jsonc
{
  "schema": "aa-fixture-case/1",
  "project": "../projects/scene",          // 相对 cases/ 的输入工程
  "build": { "kind": "dir" },              // 或 { "kind": "json", "path": "../projects/scene/SceneTestConfig.json" }
  "infer": 0,
  "normalize": ["timestamps", "abs-path"],
  "assertions": [
    { "extractor": "scene.files",  "args": {},                        "golden": "files" },
    { "extractor": "dump.fileIr",  "args": { "file": "main.ts" },     "golden": "ir.main" },
    { "extractor": "dump.cfgDot",  "args": { "file": "main.ts", "method": "compute" }, "golden": "dot.compute" }
  ]
}
```

#### 5.2 抽取器表才是真正的共享契约

只允许**返回 `string` 或 JSON 值**的抽取器，两侧同名实现，未知抽取器一律**测试失败**（不静默跳过）。

| extractor | args | 返回 | TS 对应 |
|---|---|---|---|
| `scene.files` | — | `string[]` | `scene.getFiles().map(f => f.getName())` |
| `scene.classes` | — | `string[]` | 同名能力 |
| `scene.methods` | `{ class }` | `string[]` | 同名能力 |
| `dump.fileIr` | `{ file }` | `string` | `ScenePrinter.dumpToIR()` 单文件 |
| `dump.fileJson` | `{ file }` | JSON | `JsonPrinter` |
| `dump.fileSource` | `{ file }` | `string` | `SourceFilePrinter`（M4.1-a 后可用） |
| `dump.cfgDot` | `{ file, method }` | `string` | `PrinterBuilder` DOT |
| `sig.render` | `{ class, method }` | `string` | `Signature.toString()` |
| `type.render` | `{ ... }` | `string` | `Type.toString()` |

这张表是**唯一需要两侧同步维护的清单**，也是可被 review 的东西；它把"共用 fixture"从"共用对象模型"降级成"共用字符串"，工程量可控。

#### 5.3 归一化

`normalize` 里的名字必须在 `fixtures/normalizers.json` 有定义，两侧实现同名函数。已知需要的三个：`timestamps`（日志时间戳）、`abs-path`（绝对路径 → `<root>`）、`crlf`。不要试图用正则字符串跨语言共享，共享**名字 + 语义说明**，实现各写一份并各自单测。

### 6. 两侧适配层

#### 6.1 TS：`tests/unit/support/`

```ts
// paths.ts
export function fixtureRoot(): string;                 // 基于 import.meta.url 定位仓库根，与 cwd 无关
export function project(name: string): string;         // fixtures/projects/<name>
export function loadCase(id: string): CaseDef;

// case.ts —— 必须复用 tests/unit/common.ts 的 buildScene（含 dispose 单例）
export function buildFromCase(def: CaseDef): Scene;
export function runExtractor(scene: Scene, name: string, args: unknown): string | unknown;

// golden.ts
export function readGolden(caseId: string, key: string): string | unknown;
export function expectGolden(actual: unknown, caseId: string, key: string): void;
```

同时把散落的 64 处路径字符串收敛成 `project('cfg/closure')` 这类调用，并在 `vitest.config.ts` 的 `setupFiles` 里加一条"fixtureRoot 存在且可读"的断言，避免路径写错时表现为莫名其妙的空场景。

#### 6.2 Rust：`rust/crates/arkanalyzer-testkit/`

```rust
// build.rs —— 编译期把仓库根钉死，替代散落的 "../../../"
// println!("cargo:rustc-env=AA_FIXTURES_ROOT={}", fixtures_dir.display());

pub fn fixtures_root() -> &'static Path;
pub fn project(name: &str) -> PathBuf;          // 替代 21 处 concat!(CARGO_MANIFEST_DIR, ...)
pub fn load_case(id: &str) -> CaseDef;
pub fn golden(case_id: &str, key: &str) -> serde_json::Value;
pub fn assert_extractor(scene: &Scene, case: &CaseDef);   // 与 TS 同名的抽取器表
pub fn normalize(name: &str, text: &str) -> String;
```

`arkanalyzer-tests/tests/common/mod.rs` 整体上移到 testkit（现在是"只有 integration crate 能用的私有 copy"，`arkanalyzer-core` 的 8 个测试文件各自手写路径）。testkit 设为 `publish = false`、不进 `default-members`。

### 7. 迁移步骤

#### P0 —— 去复制，最小可用共用（不动 TS，约 1–2 小时）

1. 删 `crates/arkanalyzer-core/tests/fixtures/{scene,nsAnonObject,nsAnonNumbering,moduleMainEntry,genericTypeLiteral,condExprTempBranch,emptyForLoop}`。
2. 新建 `arkanalyzer-testkit`，`build.rs` 算出仓库根，提供 `fixtures_root()` / `project()`；`fixtures_root` 先指向 `tests/resources`（语料原地不动）。
3. 21 处 `CARGO_MANIFEST_DIR` 改走 testkit，重点消灭 `../arkanalyzer-core/tests/fixtures/...` 这种跨 crate 路径。
4. 验收：`cargo test --workspace` 全绿；`grep -r "tests/fixtures" crates` 为 0。

这一步就消除了 P1 与 P3，且完全不碰 TS 侧。

#### P1 —— 契约化（约 1–2 天）

5. `tests/unit/support/paths.ts` 落地，替换 64 处路径字符串。
6. 加 `.prettierignore`（`tests/resources/`，迁完改 `fixtures/`），`format` 范围收窄到 `src tests/unit packages`——现状下 `npm run format` 会改写语料，这是必须先堵的洞。
7. 引入 `fixtures/cases` + `normalizers.json`，先只做 3 个 case 打通闭环：`scene_build`（等价 `scene_build.rs`）、`cfg`（`CfgStructualAnalysis`）、`save_ir`（`save_output`）。
8. 期望值由 TS 生成、Rust 只读。**Rust 永不写 golden**——TS 是参考实现。

#### P2 —— 收敛僵尸资产（按需）

9. `internal/research/*-golden/`：无消费者，已于 2026-12-19 删除。
10. `internal/app-cases/`：无消费者，已于 2026-12-19 删除（replay 产物、harness 与清单一并移出；当前没有 front door 使用这些定义）。

### 8. 风险与坑

| 风险 | 说明 | 缓解 |
|---|---|---|
| `cargo package` 边界 | crate 外的 `fixtures/` 不会被 `cargo package` 打包；dev-dependency 的 path 依赖在发布时仍需版本号 | testkit `publish = false`；发布的 crate 若需在包内可跑的测试，`package.exclude = ["tests"]` 或保留一份最小自包含 fixture |
| symlink | 本仓已有 `ModuleBuilder` symlink EPERM 记录（见 `AGENTS.md` 基线说明） | **不要用 symlink 做共用**，用路径函数 |
| prettier 改写语料 | 当前 21+ 个语料文件是 2 空格缩进，`.prettierrc` 要 4 | 先加 `.prettierignore` 再谈迁移 |
| tsc / `out/` 布局 | 43 个 `*Expect.ts` 被 import，已产出 46 个 `.js` 到 `out/tests/resources/` | 输入语料与 TS 期望模块必须分家，否则挪语料会连带改构建产物路径 |
| golden 僵化 | 单个万行 JSON diff 不可读，一旦更新就"全接受" | 一个 case 一个文件；文本类用 `golden.txt`；为每个 golden 记 `inputDigest`，输入变了但 golden 没变要报错 |
| 单例污染 | `SignatureCanonicalizerRegistry` 全局单例 | case 构建统一走 `tests/unit/common.ts` 的 `buildScene()`（含 `dispose()`），不要另写入口 |

### 9. 待决策

| 编号 | 问题 | 选项 |
|---|---|---|
| A | 语料根放哪 | A1 原地共用（`tests/resources` 不动，Rust 通过 testkit 读）：改动小，但 prettier/tsc 纠缠仍在；A2 提升到根 `fixtures/`：干净，代价是移动 489 文件 + 改 64 处路径 + 调整 `out/` 产物布局 |
| B | 期望值格式 | B1 维持 TS 代码（不共用，接受 Rust 另写）；B2 JSON golden + 抽取器表（真共用，需两侧维护同一张表）；B3 纯文本快照（最省事，只能比整段输出，粒度粗） |
| C | `rust/internal/*` 去留 | C1 删除（已执行：仅保留迁移文档与研究笔记）；C2 提升为一等公民并接入门禁；C3 移出版本库 |
