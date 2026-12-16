# MAP.md — ArkAnalyzer Scene→IR Rust 迁移

## 目标
把 tests/samples/AppTest.ts:30-31 两个入口（Scene.buildSceneFromProjectDir + Scene.inferTypes）到 IR 生成的整个流程与数据结构，迁移为纯 Rust 库 crate（rust/app）+ 复刻 arkanalyzer ir 的 CLI 前门。原 TS 仅留作参考。决策见 DECISIONS.md。

## ADR 索引
- ADR-001 最终形态（纯 Rust 库+CLI 前门，scaffold→lift）— accepted
- ADR-002 范围（ArkTS 入口→IR→推导链；排除 C++/callgraph/statistics 等）— accepted
- ADR-003 等价性标准（单元 record/diff + app IR dump 逐字节）— accepted
- ADR-004 验证工作负载（photos+SDK6.1 / tests/unit / resources 小项目）— accepted
- ADR-005 目标/检查点/切换（linux x86_64，每 wave 停，lift，PoC）— accepted
- ADR-006 解析器策略（移植 fork parser 子集为 arkts-parser）— accepted
- ADR-007 第一单元 = arkts-parser，scaffold — accepted
- ADR-008 内置 SDK 资产嵌入 — accepted
- ADR-009 app record 语料与噪声 — accepted

## 研究文件（事实，非决策）
- rust/research/analyze-plan.md — analyze --whole-app 输出
- rust/research/callchain.md — explore 调用链取证（路径:行号）
- rust/research/ohos-typescript.md — fork 差异 / Rust 解析器现状 / 14 条陷阱
- rust/research/scope-waves.md — 范围与 wave 草稿（DRAFT）

## 单元与状态
wave 划分见 scope-waves.md §5。tangled core（Wave 2–6）按一块移植（一个 bridge crate，内部模块分层），wave 是内部里程碑而非独立桥接单元；每里程碑以 app replay 可跑子集 gating。Wave 1（parser）与 Wave 7（save）是独立单元。

| 单元 | 状态 | 备注 |
|---|---|---|
| arkts-parser（ohos-typescript 子集） | claimed by main 2026-11-30 | Wave 1 进行中。子集已界定（parser-subset.md，≈15k 行/~9%）。**Stage 0 完成**：SyntaxKind 399 + NodeFlags 38 + EtsFlags 13 + ModifierFlags 27 + TokenFlags 16 + ScriptKind 9 + ScriptTarget 13 + LanguageVariant 2 + CharacterCodes 123，newtype+常量（保留 fork 数值），713 行，cargo check 通过。**AST-diff harness 就绪**：gen_ast.js + 18 文件语料黄金 AST（15933 节点，componentCount=146，StructDeclaration/EtsComponentExpression 各 4 文件覆盖）。下一步 Stage 1 scanner。 |
| core 数据模型 + registry | Wave 2 type/registry 基础 done 2026-12-01 | rust/arkts-core：HashUtils 636/636、IntMap+PackedSparseMap 3000/3000、Canonicalizer 6485/6485、**Type+Signature+Registry 46/46 + 集成测试 18/18**（tester 复验，重建二进制排除陈旧产物）。TypeData **19 变体（+Generic/Function，13/13 验证 + generic_function 7 用例）**、6 签名 struct、formal/temp 双空间 intern、sweepTemp。**全量回归 44/44**。**余**：IR arena Expr 18 类 + toString + AliasTypeDefineStmt + Local/Ref.inferType（TypeInference Wave5）+ replacers → Wave 4/5；Alias/Annotation/LexicalEnv/EnumValue 等 Type 类 + AliasClassSignature/LocalSignature + LRUCacheDecorator。已移 IR 基础件 Position 297/297 + Constant/Decorator/Trap/DefUseChain（ir_base 8/8）+ **IR arena getUses/getDef/toString 全链路 84/84**（Local/全 Refs/Invoke Instance+Static/Binop Condition+NormalBinop/New/NewArray/Delete/Await/Yield/TypeOf/InstanceOf/Cast/Phi/Unop/Stmts Assign/Invoke/If/Return/ReturnVoid/Throw）+ **type/signature toString 29/29**。 |
| model + 签名 builders + config/scan | claimed by main 2026-12-01 | Wave 3 model 核心层 + Config/扫描 done（41/28/5/27/18 全验证）；ArkSignatureBuilder 6；Stage4 utilities 7/7；builderUtils 核心 29/29；tsNode2Type 核心 49/49 + 9；泛型解析层 18/18 + 6；方法签名组件层 3/3 + 6；方法签名组装 5/5 + 4；**model 突变 wiring done（set_implementation_signature intern+参数名刷新+sibling 仲裁/set_declare_signatures/ArkClass.add_method 索引+declare 槽仲裁/get_method_with_name/get_anonymous_method_number/set_signature，model_management 5 用例；isLanguageOverloadSupport 仅 CXX→ArkTS 非 overload 路径）**；parser 修复 this/负字面量/绑定模式参数，corpus AST-diff 17/18 保持。**model builders 垂直切片打通（全量 169/169）：field 层（ArkField.set_signature 三态/is_static+ArkClass.add_field/get_field_with_name/get_static_field_with_name/get_fields+ark_field_builder.build_property_to_ark_field/build_index_signature_to_ark_field，ark_field_builder 2；**parser IndexSignature 补全 is_index_signature/parse_index_signature_declaration，AST-diff 17/18 保持**）→方法管理层（MethodSignature.is_match+ArkMethod.validate/get_declare_signature_index/get_declare_signatures/get_implementation_signature/declare positions+method_builder.check_and_update_method/update_method_signatures_and_line_cols，method_management_builder 3）→ark_method_builder.build_ark_method_from_class（build_method_signature→impl[setImplementationSignature+body 经 cfgs:&mut Vec<Cfg> arena，ArkBody.cfg=ID]/declare→checkAndUpdate→addMethod，ark_method_builder 2）→ark_class_builder.build_normal_ark_class（kind ClassDecl264/ClassExpr232/Struct265/Interface267/Enum269→category+setSignature+generics+modifiers/decorators）+build_ark_class_members（methods+fields+index，ark_class_builder 2）→ark_file_builder.build_ark_file（%dflt 默认类+顶层 class/function 编排+"use static"→ARKTS1_2，ark_file_builder 2；ArkFile.set_default_class_id/add_ark_class/get_default_class/set_language）。**余细化**：field initializer IR/init methods/heritage/enum 值/static blocks/namespace/import/export builders/typeAlias/default method body/customComponent；TypeLiteral/FunctionType/TypeOperator/TypeQuery 分支。**解锁：objectLiteral210/arrow219/functionExpr218 前置已具备**。 |
| CFG/IR 构建 | claimed by main 2026-12-01 | Wave 4 表达式常见路径+基础语句+**CfgBuilder 线性/if/while/for/break/continue/fall-through 已移（全量 138/138）**：**Cfg/BasicBlock arena（cfg 4，含 topological_sort_block_order）；operators（3）；ValueTransformer（value_transformer 31，含 condition_to_value_and_stmts+262 分派）；IrTransformer（ir_transformer 10，含 if/while/for transformer+DummyStmt）；graph/cfg_builder.rs CfgBuilder（cfg_builder 16）：StmtBuilder/BlockBuilder arena+walkAST（线性+if+while+for+break/continue）+ast_node_if/loop_statement+link_abrupt_completion+deleteExit+CfgBuilder2Array+buildBlocks+buildBlocksNextLast+addReturnStmt/addReturnBlock+build_cfg（稳定 block id+active 映射+prebuildStmts 首块+rebuild_loop_block+拓扑排序）**。**for**：for_statement_to_stmts（initializer/DummyStmt/condition/incrementor）+rebuild_loop_block（initializer→pre-condition 块+重连；incrementor→单回边块 append；空回边死代码跳过）；**多回边/多后继 incrementor 延后**。**余表达式（依赖分析）**：**arrayLiteral209 已移**（无 spread）；**objectLiteral210/arrow219/functionExpr218/destructuring 受阻于 model builders**（ArkClassBuilder/ArkFileBuilder/ArkMethodBuilder 未移）；template229 需 TO_STRING builtin；conditional228 需 DummyStmt+CFG；postfixUnary226 需 postfix assignment。**余主体**：do247（isDoWhile/hasDoWhileBody）+forOf251/forIn250（iterator stub 链）+switch255（SwitchBuilder）+try259/catch301（TrapBuilder）+复杂布尔&&/||（DummyStmt+IfBuilder/ConditionBuilder）+BodyBuilder658。**关键路径结论：余表达式与 Scene 管线共同前置 = model builders**。**body_builder 已移（build_method_body：extract_body_stmts 按 kind 提取方法体 + CfgBuilder→Cfg；3 用例）——CfgBuilder→方法体桥梁打通**。**新边界发现：ArkBody.cfg 是 Option<u32>（cfg ID，Scene 级 arena 存储）+ locals IndexMap<String,ValueId>；完整 build_ark_method_from_class 编排（build_method_signature 已移 + build_method_body + checkAndUpdateMethod + addMethod）需 Scene 级 Cfg 存储（Wave6）**。**assignment 类型 unify/return 类型回写延后 Wave5**。**CfgBuilder 常见控制流+arrayLiteral+body_builder+复杂布尔&&/||+do-while+switch（fork SwitchStatement=256）+try-catch no-finally 收尾（图+catch CaughtExceptionRef 绑定+deleteExitAfterTry+TrapBuilder 核心异常边 rebuild_try_blocks/bfs_region+**build_traps_if_no_finally：dummyFinally prune（Cfg.prune_basic_block/replace_in_predecessors/removed_blocks 集合→topological_sort 排除）+fall-through try/catch tail→after-finally**）+**for-of251/for-in250（range_for_statement_to_stmts：IterableIterator<T>/IteratorResult<T> builtin stub 链 Symbol.iterator/next/done/value+CastExpr+初始化器 needRightOp=false 内联；ast_node_for_of_in_statement 循环图；rebuild_range_for_loop_block：iteratorNext 前一次性初始化块+if 后语句并入 body 首块；invoke_method_name 经 temp/formal 三级查）**+review 修复（split_logical_block 1/2 后继守卫返回 Option；ast_is_case 真实标志）+**TrapBuilder finally 场景（build_traps_if_finally_exist：finally BFS→copy_finally_blocks 异常副本【IrArena.clone_stmt 新 StmtId 共享 ValueId+内部边重连+外部 successor link；副本头 add_head CaughtExceptionRef assign+unlink_predecessors；fall_through_copies 单 tail 无后继 append Throw 否则 join 块 Throw】→connect_exits【unlinkTryThrowFallThrough+catch tails→sharedFinally+try→catch 异常+catch→exceptionalFinally 异常；is_abort_tail 检测 return/throw inside try/catch→panic 延后 splice/return-slot】→prune_original_finally_if_unreachable【finally head 无前驱→unlink+removed+级联孤块】；try-finally 无 catch 时 tryHandler=exceptionalFinally）完成（全量 158/158，cfg_builder 30）；余 with255/TrapBuilder abort-tail splice/return-slot/嵌套 try buildTrapsRecursively/复杂 loop incrementor 多回边** |
| 类型推导 | open | Wave 5；TypeInference/IRInference+inference+arkts |
| Scene 编排 + SDK + modules | open | Wave 6 |
| save/printers | open | Wave 7；可与 Wave 4/5 并行 |
| rust/app 前门（CLI + lib API） | open | 形态已定（ADR-001）；待 Q6–Q9 后 scaffold |

状态值：open / claimed by <session> <date> / done（附 gate+replay 结果）。

## 开放问题
无（Q1–Q9 全部 accepted，见 DECISIONS.md）。

## 下一步（执行顺序）
1. app record 基线【进行中】：统一录制面 = rust/app-cases/harness/dump_ir.js（plain node 自 lib/，--project≡CLI ir / --config=buildFromJson / 可配 --infer）。trial 已验证（fileCount=47、IR 214B ≡ CLI）。fresh=[tests/resources,config,node_modules/ohos-typescript]（built-in SDK 资产必需），sandbox:false。语料 inputs-corpus.jsonl（17 case：冒烟小项目/config 模式/错误路径/photos 双路径）。photos 重负载 tester 验证中。record 后删除出范围 cg auto-examples。
2. app replay 原工程 100%。
3. app front-door scaffold（rust/app，clap 复刻 harness CLI = arkanalyzer ir 超集）→ replay 100%（全 fallback）。
4. claim arkts-parser（Wave 1），bridge --end-state scaffold → record → port → build → diff → gate。
5. 每 wave 检查点停下汇报。

## 当前进度
- 决策 Q1–Q9 全 accepted（ADR-001..009）。研究固化：callchain.md / ohos-typescript.md / scope-waves.md / record-corpus.md。
- 【完成】原工程 prod build lib/（tester：tsc -p tsconfig.prod.json exit 0；CLI/harness 冒烟 exit 0；photos 双路径 exit 0、~14s、~1GB RSS、fileCount=2903、1778 .ir、无 OOM/EPERM）。
- 【完成】app record 基线：15 case（冒烟小项目×text/json/dot/noinfer、config 模式、错误路径×4、photos 双路径）。normalize=timestamps+logts+pid（全时间戳/pid 归一化，语义内容保留）。noisy/unstable/timed_out 均空。出范围 cg/ir auto-examples 已删。
- 【完成】app replay 原工程 15/15 PASS（IR dump 逐字节一致，含 photos 1778 文件）。
- 【完成】app front-door：rust/app（binary dump-ir，clap 单根命令）scaffold + build + replay 15/15 @ fallback 100%。报告 rust/app-cases/replay-report.md。
- 环境注意：MCP server PATH 无 cargo → cargo 相关步骤（front-door/build/gate/lift）用 CLI（shell PATH 有 cargo 1.100.1）；非 cargo 步骤（record/replay/diff/analyze）MCP 可用。
- 注意：fresh 快照 node_modules/ohos-typescript 约 39M + photos dump，app-cases 共 ~204M（PoC 可接受）；lift 时内置 SDK 资产按 ADR-008 嵌入 Rust crate。

## Wave 执行模型（精化）
ArkAnalyzer 类重 + 全局 registry 单例 → 逐单元 napi shadow 不可行（bridge 对取类实例/读模块状态的导出保留原语言）。故：
- parser + core 作为 Rust workspace（arkts-parser crate + arkts-core crate），内部按 wave 里程碑推进（parser→数据模型→builders→CFG/IR→推导→Scene→save）。
- 每里程碑验证 = 移植 vitest 黄金断言为 Rust 测试 + 针对性 AST/IR diff（对录制黄金输出），而非 app replay（部分 core 无法独立跑完整管线）。
- app replay（15 case）是最终门禁：整条 Rust 管线就绪后一次性 wire 进 front door，fallback 100%→0%，replay 15/15 → lift。
- Wave 1（arkts-parser）独立验证：AST visitor 序列化 diff 对原 createSourceFile（语料 SDK .d.ts + 项目 .ets/.ts），不依赖 front door。

## 下一步
- Wave 1：claim arkts-parser → 验证 gitcode fork parser 源码与安装副本一致（ADR-006）→ 界定 parser 子集 → 建 crate → AST diff 验证。

## 出范围
cppFrontend / packages/cxx-ast-parser / flatbuffers / script/cpp / callgraph / pointerAnalysis / VFG / dataflow / pass / transformer / statistics / 原 cli/scripts / abc·ArkTs2·Cxx 推导实现 / utils 中 callgraph·cpp 专用文件。

## 检查点
每 wave 完成后：更新本文件状态、跑 rust-anything map --write 生成 PORT_MAP.md 核对、写 rust/HANDOFF.md，停下等用户确认。