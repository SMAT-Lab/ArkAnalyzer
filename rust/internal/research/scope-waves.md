# 范围与 Wave 划分（DRAFT — 待 Q1–Q5 决策与 ohos-typescript 调研确认后生效）

状态：草稿。本文件是主 agent 的规划工作产物，不是已批准计划。批准后内容并入 rust/MAP.md 与 rust/DECISIONS.md。
事实依据：rust/research/callchain.md（explore 取证）、rust/research/analyze-plan.md（analyze --whole-app）、rust/research/ohos-typescript.md（调研，待返回）。

## 1. 入范围单元（analyze loc，约 44.2k 行）

| 单元 | loc | 角色 |
|---|---:|---|
| src/Config.ts | 327 | SceneConfig/SceneOptions/buildFromJson/buildFromProjectDir/buildSceneConfigFromProject |
| src/Scene.ts | 953 | 入口编排：buildSceneFromProjectDir/inferTypes/registry 查询/builtFileOrder |
| src/frontend/ | 886 | SceneBuilder/FrontendBuilder/ModuleScene/SceneBuildStage |
| src/frontend/arktsFrontend/ | 137 | ArktsFrontend/FileBodyRemount |
| src/frontend/common/ | 1305 | ModuleBuilder/ModuleCache/ModuleDepth/ModuleAnalysisConfig/MemoryMonitor |
| src/core/base/ | 4816 | Value/Local/Constant/Ref/Expr/Stmt/Type/Position/Trap/DefUseChain/TypeExpr/Decorator |
| src/core/common/ | 11019 | ArkIRTransformer/ArkValueTransformer/TypeInference/IRInference/SignatureCanonicalizer*/TypeCanonicalizer/ModelUtils/IRUtils/SdkUtils/Const/TSConst/EtsConst/Builtin/VisibleValue/ValueUtil/replacers/ArkError 等 |
| src/core/graph/ | 1511 | Cfg/BasicBlock/ViewTree/DependsGraph/GraphTraits 等 |
| src/core/graph/builder/ | 4595 | CfgBuilder/ConditionBuilder/IfBuilder/LoopBuilder/SwitchBuilder/TrapBuilder/ViewTreeBuilder |
| src/core/inference/ | 1198 | Inference/InferenceBuilder/ModelInference/ValueInference |
| src/core/inference/arkts/ | 338 | ArkTsInference（含 ArkTs2/Js builder 定义） |
| src/core/model/ | 4919 | ArkFile/ArkClass/ArkMethod/ArkField/ArkNamespace/ArkBody/ArkModule/ArkImport/ArkExport/ArkMetadata/ArkBaseModel/ArkSignature |
| src/core/model/builder/ | 3152 | ArkFileBuilder/ArkClassBuilder/ArkMethodBuilder/ArkFieldBuilder/ArkNamespaceBuilder/ArkImportBuilder/ArkExportBuilder/ArkMetadataBuilder/ArkSignatureBuilder/BodyBuilder/builderUtils |
| src/save/ + arkir/ + base/ + json/ + source/ | 4884 | 打印机（验证输出面）：ScenePrinter/ArkIR*/Source*/Json*/Dot/Graph/ViewTree/ArkStream |
| src/utils/ | 3762 | getAllFiles/FileUtils/ModuleUtils/json5parser/parseArkSourceFile/logger/IntMap/PackedSparseMap/HashUtils/LRUCacheDecorator/TypeUtils/ValueAsserts/SceneTypeUsageScanner/Canonicalizer/pathTransfer/CfgStructualAnalysis/VisitedSegment 等 |
| src/index.ts | 102 | 公共 API 面（Rust lib.rs 等价导出） |

合计 ≈ 44,174 行（analyze loc 口径；explore wc 口径略大，如 Scene.ts 1439 vs 953）。statistics 已按 ADR-002 移出范围。

**另需parser 单元**：ohos-typescript 4.9.5-r4 的 scanner+parser+AST+SyntaxKind+守卫+位置/getText/forEachChild 子集（无 checker）。估计 15–25k 行 TS（待调研精确化）。这是独立于 ArkAnalyzer 核心的基础件。

## 2. 出范围（默认路径不触发或 IR 之上分析）

- src/frontend/cppFrontend/（全部，~13.5k）、packages/cxx-ast-parser/（~1k）、flatbuffers 依赖、script/cpp/：C++ 前端。languages.cpp.enabled=false，supportFileExts 不含 .cpp/.h；FrontendBuilder 仅 Language.CXX 分发。Scene.ts 静态 import 的 C++ 清理函数在 Rust 侧直接去除。
- src/callgraph/（algorithm/common/model/pointerAnalysis，~6.3k）、src/VFG/、src/core/dataflow/、src/pass/、src/transformer/：IR 之上的分析特性，两个入口不触发。
- src/cli/、src/cli/commands/、script/：原 commander 胶水由 Rust clap 前门重写，不桥接（cli/commands 被 analyze 标 blocked：动态 import）。
- src/statistics/（561）：opt-in 默认关（ADR-002）。Rust Scene 的 enableStatistics 钩子置空；录制负载默认关故无行为差异。若未来用例启用统计，属出范围差异需用户决策。
- src/core/inference/abc/（270）：ABC 语言不由扩展名触发（FileUtils.getFileLanguage 无 .abc 映射）；InferenceManager 分发表保留 arm 但不移植实现。ArkTs2InferenceBuilder（ArkTS1.2）同理：.ets 恒映射 ARKTS1_1。**JsInferenceBuilder 在范围内**（.js→JAVASCRIPT，supportFileExts 含 .js）。
- utils 中 callgraph/cpp 专用文件（callGraphUtils.ts、CxxSceneUtils.ts、entryMethodUtils.ts 等）：移植时逐一核实引用后排除。
- src/save/json/serializeArkIR.ts（248，独立 CLI，import commander）：非 ScenePrinter 路径，排除或仅作 Rust 测试工具。

## 3. 关键架构事实（影响移植策略）

1. **仅 parser，无 checker**：ohos-typescript 使用面 = createSourceFile/createScanner/forEachChild/SyntaxKind 守卫/getLineAndCharacterOfPosition/node.getText。无 createProgram/getTypeChecker。→ Rust 侧只需忠实解析器，不需要 167k 行编译器全量。
2. **ID-registry 架构**：模型间以 number sigID 互查（SignatureCanonicalizerRegistry 单例），Type 以 TypeID intern（formal/temp 双空间）。→ 天然适合 Rust arena/indexmap，无 Rc 循环引用。registry 在 Rust 侧变为 Scene 显式持有的结构（或等价线程局部），dispose 语义保留。
3. **全局/静态状态**：InferenceManager 单例、valueCtors @Bind 注册表、SdkUtils/ModuleUtils/ModelUtils/ValueUtil 静态缓存、ArkImport/ExportBuilder 进程级 tempIndex 自增（顺序敏感）、WeakMap 缓存。→ Rust 侧显式化；tempIndex 不可重置，保持调用序。
4. **tangled core**：core/common 横跨 IR 变换（ArkIRTransformer/ArkValueTransformer）与类型推导（TypeInference/IRInference）与 ModelUtils（builders/inference 共用）；graph/builder 依赖 common，common 依赖 base/model。analyze D10 建议作为一大块移植，内部再分阶段。
5. **推导回写 IR**：inferTypes 修改 Local/Ref/FieldSignature/MethodSubSignature/泛型/CFG 语句集合。非只读。
6. **内置 SDK 资产**：enableBuiltIn=true 时从 ohos-typescript/lib 扫描 lib.es*.d.ts（SdkUtils.fetchBuiltInFiles）。→ Rust app 必须嵌入/随附这些声明文件（lift checklist 资产项）。
7. **同步单线程**：无 worker/并行。Rust 侧可后续并行化，但首版保持序等价。
8. **验证面**：两个入口纯内存态；可观察输出需显式 printer。CLI `arkanalyzer ir`（dumpProjectToReadableIR）= buildSceneFromProjectDir + inferTypes + ScenePrinter(text/json/dot) + stdout JSON 摘要。save 测试有黄金 IR 字符串。72 个测试文件直接调用入口。

## 4. 工具约束（rust-anything）

- bridge 对「取类实例/读模块状态/回调」的导出保留在原语言（不做无意义桥接）。ArkAnalyzer 类重 + 全局单例 → 单元级 record/diff 只能覆盖纯函数（utils/canonicalizer/type helpers/json5parser 等）。
- 因此**等价性证明主力 = app 级 replay**（CLI ir 命令的 IR dump 逐字节比对）+ **移植 vitest 黄金断言为 Rust 测试**（save/ArkIRPrinter、TypeInference、Cfg、ReverseTopoInvariant 等）。单元级 record 作辅助。
- tangled core 按一块移植（scaffold end-state），内部阶段以 app replay 子集 gating；不写层间 napi 胶水。
- 语言陷阱（languages/typescript.md）：UTF-16 偏移（Position/getText/lineStarts 全部涉及）、number→f64、Map/Set 插入序→indexmap、js::number_to_string、Math.round、正则 (?i-u)、lone surrogate。Position/源码文本处理是重灾区。

## 5. 建议 Wave（DRAFT，待批）

前置：Q1–Q5 批准 + 调研返回 → 写 DECISIONS.md/MAP.md/GLOSSARY.md → app record 基线（原 CLI ir 在 tests/resources 小项目 + applications_photos + 错误路径上的 text/json/dot dump，双跑归一化噪声）→ front door scaffold + replay 100%。

- **Wave 1 — parser 单元**（ohos-typescript 子集 → Rust crate，策略待 Q6/调研）：scanner/parser/AST/SyntaxKind/守卫/位置/getText/forEachChild/parent fixup/blankJsDocOpeners。验证：语料（SDK .d.ts + 项目 .ets/.ts）AST 序列化 diff；parseArkSourceFile 纯函数 record。此件独立，可先行。
- **Wave 2 — core 数据模型 + registry**（core/base + ArkSignature + SignatureCanonicalizer*/TypeCanonicalizer + Canonicalizer/IntMap/PackedSparseMap/HashUtils/LRUCacheDecorator）：一块。验证：Type.test/ModelGetId/signature 黄金断言移植 + 纯函数 record。
- **Wave 3 — model + 签名阶段 builders + config/scan**（core/model + builder 除 BodyBuilder + arktsFrontend + Config + getAllFiles/FileUtils/ModuleUtils/json5parser）：验证：BuildScene/ExportInfo/ImportCircularDependency/Sdk 签名阶段断言。
- **Wave 4 — CFG/IR 构建**（core/graph + builder + BodyBuilder + ArkIRTransformer/ArkValueTransformer + IRUtils/ModelUtils/Const/TSConst/EtsConst/Builtin/VisibleValue/ValueUtil/replacers/ArkError）：验证：Cfg/ArkIRPrinter 黄金 IR + Source* 测试。
- **Wave 5 — 类型推导**（TypeInference/IRInference + core/inference + arkts/ArkTsInference + TypeUtils/SceneTypeUsageScanner/CanonicalizerValidator/TempSignatureCanonicalizer/SignatureModelCanonicalizer）：验证：TypeInference/InferArray/ReverseTopoInvariant + 全量 IR dump diff。
- **Wave 6 — Scene 编排 + SDK + modules**（Scene.ts + SceneBuilder/FrontendBuilder/ModuleScene/SceneBuildStage + frontend/common + SdkUtils）：验证：app replay 全量（photos + 小项目 + 错误路径）。statistics 出范围（ADR-002），enableStatistics 钩子置空。
- **Wave 7 — save/printers**（save/* 除 serializeArkIR）：可与 Wave 4/5 并行（只读消费 model+IR，Wave 2/3 完成后即可）。验证：save 黄金测试 + app replay dump 比对。
- **Wave 8 — lift**：fallback rate 0 + 全 gate 通过 → app lift → 纯 Rust lib+CLI；内置 SDK 资产嵌入；原 TS 留作参考。

注：Wave 2–6 同属 tangled core 一块（一个 bridge crate，内部模块分层），wave 是内部里程碑而非独立桥接单元；每个里程碑以 app replay 可跑子集 gating。Wave 1（parser）与 Wave 7（save）是独立单元。并行子代理仅用于同 wave 内独立文件/模块，tangled 部分不拆给多代理互写。

## 6. 第二轮待决（调研已返回，事实见 rust/research/ohos-typescript.md）

### Q6 parser 策略（假设 Q1=A 纯 Rust）

调研结论：**未发现与 ohos-typescript AST 等价的 Rust 解析器**。
- swc_ecma_parser：TS partial，ArkTS none，自有 AST（Decl 8 类），注释分离 BytePos 表。
- oxc_parser 上游：TS partial，无 struct/.ets，自有 AST（Declaration 10 类）。
- ohos-rs/oxc fork：ArkTS 语法 full（struct/@interface/组件块/lazy import 有 AST+解析器），但 **oxc 自有 AST 形状**（StructStatement/ArkUIComponentExpression，非 TS SyntaxKind/节点接口），git rev 固定、未发布、语义一致性无一手验证。
- tree-sitter-arkts 0.3.0：CST 级，无 TS AST 形状。

选项：
- (a) **移植 fork parser 子集为 Rust crate**（scanner+parser+AST+SyntaxKind+守卫+位置/getText/forEachChild+EtsOptions/EtsFlags+合成 heritage+getAllDecorators+blankJsDocOpeners/parent fixup）。忠实 by construction。有界（~15–25k 行 TS，无 checker）、自包含。
- (b) swc/oxc + ArkTS 扩展：需异构 AST→TS 节点映射层 + 14 条陷阱语义等价证明。等于在别的 AST 上重实现 fork 语义再加映射风险。
- (c) 保留 ohos-typescript 为 Node 子进程/边界：混合，非纯 Rust，PoC 过渡。

➡️ 推荐 (a)。若 PoC 要先快速跑通核心可 (c) 过渡再 (a)，但违背 Q1=A。

### Q7 第一个单元与 end-state
➡️ 推荐 parser crate（arkts-parser）先行，scaffold。独立基础件、关键路径、最大未知。验证：自定义 AST visitor 序列化 diff（fork 无 AST→JSON API）on 语料 + parseArkSourceFile 纯函数 record。备选：core 数据模型+registry 先行（更 bounded），parser 并行。

### Q8 内置 SDK 资产
➡️ 推荐嵌入（include_dir!/rust-embed）fork lib 的 lib.es*.d.ts + 内置 SDK 声明到 Rust crate，纯 Rust 无运行时 node_modules 依赖。备选：随附目录/运行时指向 fork lib。

### Q9 app record 语料与噪声
➡️ 推荐：原 CLI `arkanalyzer ir` 在 (i) tests/resources 小项目、(ii) applications_photos+SDK 6.1、(iii) 错误路径（坏配置/缺文件/语法错误文件）录 text/json/dot dump + stdout 摘要；双跑归一化噪声（时间戳/绝对路径/日志/顺序）；两条配置路径（buildFromJson vs buildSceneConfigFromProject）+ inferTypes(1)/(2) 都录。72 个 vitest 入口测试 + save 黄金 IR 作单元级补充。symlink EPERM 按基线噪声。

## 7. 调研揭示的风险（移植时必须处理）

1. **版本异常**：安装副本 sha256 不匹配任何已发布 npm tarball（r4–r11）；最接近 gitcode OpenHarmony-6.0-Release（d.ts 仅差 15 行，集中在 linter API + MemoryUtils 签名，非 parser）；package-lock 固定 r9 但安装自称 r4。→ 以**安装副本行为**为 record 基准；若从 gitcode TS 源码移植，须先验证 parser 源码与安装副本一致。确切字节来源无法判定。
2. **无 AST→JSON API**：fork 只有文本输出（getText/createPrinter/factory）。AST 级 diff 需自写 visitor 序列化。ArkAnalyzer 的 JSON 输出是自有 ArkFile DTO，非 ts AST。
3. **解析依赖 compiler options**：组件识别靠 ets.components 名单（addSystemComponent 动态填充）+ EtsFlags 上下文；@interface 靠 etsAnnotationsEnable；struct 合成 heritage 靠 ets.customComponent。ArkAnalyzer 传 ETS_COMPILER_OPTIONS（EtsConst.ts:16,787）。Rust parser 接口必须接收等价选项，否则 AST 形状变。
4. **合成节点**：struct 无显式 heritage 时注入 extends CustomComponent（零宽 span，finishNode 合成，不来自源码 token）。忠实移植必须同样合成。
5. **JSDoc/文本可写性**：ArkAnalyzer 为性能把 .d.ts 的 /** 改 /*（blankJsDocOpeners），解析后还原 sourceFile.text 并清空 lineMap（parseArkSourceFile.ts:38-41），直接读内部 node.jsDoc 字段（:78-83）。Rust parser 须暴露可写 text/lineMap 并内部生成 jsDoc，或适配 ArkAnalyzer 侧逻辑。
6. **pos vs getStart trivia 语义**：ArkAnalyzer 同时用 node.pos（含前导 trivia）、getStart（不含）、getEnd、getLineStarts。替换解析器须复现四者差异，否则行列号/注释归属/body 匹配漂移。UTF-16 偏移。
7. **按位置重挂载 body**：FileBodyRemount 两次解析同一文件，用 (line+1,char+1) 作 key 挂 BodyBuilder。要求两次解析 span 完全一致（trivia/UTF-16/CRLF）。任何 span 语义差异→匹配失败（已有 "Body build missed a method" 告警）。
8. **解析错误被完全忽略**：parseArkSourceFile 从不读 parseDiagnostics。语法错误但可恢复的文件仍建模。Rust parser 不能遇错即失败，也不能静默纠正。
9. **SyntaxKind 数值位移**：StructKeyword=85 插入使其后 kind 整体 +1（InterfaceKeyword 118→119），删 LastJSDocTagNode。用 fork 数值，不能假设上游 4.9.5。
10. **fork 回填 TS 5.0 API**：getAllDecorators（上游 4.9.5 无，builderUtils.ts:95 在用）、createSourceFile 多 options/isArkguardInput 参数。移植基线是 fork 实际 API，非纯上游 4.9.5。
11. **装饰器模型**：fork Decorator 可携带 annotationDeclaration；swc/oxc 只给表达式节点。getAllDecorators + decoratorNode.expression.getText 取装饰器名。
12. **satisfies 可移植，const 类型参数是 TS 5.0**：fork versionMajorMinor 仍 4.9，TypeParameterDeclaration 无 const 字段。Rust parser 多接受语法会改变可分析文件集合。
13. **ArkUI 组件块 ≠ JSX**：EtsComponentExpression 独立节点，启用 TSX 不能替代。
14. **.ets vs static ETS（ArkTS1.2）两种模式**：ohos-typescript 只有一种 .ets 处理；oxc fork 分 Language::EtsStatic。默认路径 .ets→ARKTS1_1。