# Scene → IR 调用链事实（explore 取证，2026-11-30）

来源：explore 子代理对 /home/redx/Projects/aa-rust-poc 的只读追踪。所有行号以当时工作树为准。
入口：tests/samples/AppTest.ts:30-31 `buildSceneFromProjectDir(config)` + `inferTypes(2)`。

## 1. 构建链（buildSceneFromProjectDir）

- Scene 在 `src/Scene.ts`（1439 行），SceneConfig 在 `src/Config.ts`（450 行）。不存在 src/core/Scene.ts 或 src/config/。
- `Scene.buildSceneFromProjectDir` (Scene.ts:287-298) → `config()` (:382-395, fs.realpathSync) → `buildBasicInfo` (:318-330) → `genArkFiles` (:332-336) → `releaseSceneBuilder`。
- `buildBasicInfo` → `getOrCreateSceneBuilder` → `SceneBuilder` (frontend/SceneBuilder.ts:101-106) → `parseProjectConfigs` (:115-132) → `buildSdkStage` (:554-606)。
- parseProjectConfigs：parseBuildProfile（build-profile.json5, :149-170）、parseOhPackage（oh-package.json5, :172-197）、tsconfig 递归解析 (:199-223)、buildOhPkgContentMap (:225-233)、ModuleUtils.generateModuleMap (:128)。
- buildSdkStage：enableBuiltIn 时 unshift 内置 SDK (:561-563)；遍历 sdks，moduleName 空走 buildSdk (:564-576)；collectSdkFiles (:639-649)；parseAndRegisterSdkFile (:651-678) → ArktsFrontend.buildArkFileFromSdkPath (arktsFrontend/ArktsFrontend.ts:49-51)；SDK 逐文件 InferenceManager.doInfer (:589) + SdkUtils.mergeGlobalAPI (:590) + postInferredSdk (:596)；标记 project/SDK FileSigID 边界 (:604)。
- genArkFiles → builder.buildProjectFiles (:243-250) + buildAllMethodBodies (:686-697)。
- 项目文件列表：SceneConfig.buildConfig (Config.ts:176-184) → getAllFiles (utils/getAllFiles.ts:30-68)。
- getDependencyFilesDeeply (SceneBuilder.ts:252-310)：扩展名过滤、项目目录守卫 (:260-263)、FileSignature、registry 去重/防环 (:265-277)、new ArkFile + setScene (:279-280)、FrontendBuilder.buildProjectFileIntoArkFile (:281)、%dflt body 立即构建 (:285-288)、addArkFile2ModuleScene (:290-295, ModuleScene frontend/ModuleScene.ts:69-81)、import/export 依赖 DFS (:296-301, findDependencyFiles :339-347, parseFrom :349-387)、依赖完成后 scene.setFile (:304) → builtFileOrder push (Scene.ts:610-615)。
- FrontendBuilder.buildProjectFileIntoArkFile (frontend/FrontendBuilder.ts:58-64)：Language.CXX → CppFrontend，否则 ArktsFrontend。
- ArktsFrontend.buildProjectFile (arktsFrontend/ArktsFrontend.ts:25-27) → buildArkFileFromFile (core/model/builder/ArkFileBuilder.ts:71-97)：fs.readFileSync (:80)、parseArkSourceFile (:90)、genDefaultArkClass (:95)、buildArkFile (:96)。
- buildArkFile (ArkFileBuilder.ts:109-130) 按 astRoot.statements 分派：ModuleDeclaration→ArkNamespaceBuilder (:42-83)；class/interface/enum/struct→ArkClassBuilder.buildNormalArkClassFromArkFile (:130-144)→buildNormalArkClass(:171-197)→buildClass2ArkClass(:249-272)→buildArkClassMembers(:410-487)；method/function→ArkMethodBuilder.buildArkMethodFromArkClass (:84-139)；import/export→ArkImportBuilder/ArkExportBuilder (:168-194)。默认类 genDefaultArkClass (ArkFileBuilder.ts:196-202)→buildDefaultArkClass(:158-169)→genDefaultArkMethod(:166-169)→ArkMethodBuilder.buildDefaultArkMethodFromArkClass(:72-82) 挂 BodyBuilder(:80-81)。
- 方法实现分支创建 BodyBuilder 并 setBodyBuilder (ArkMethodBuilder.ts:120-125)；字段 buildProperty2ArkField/buildIndexSignature2ArkField (ArkFieldBuilder.ts:32-107)。
- buildAllMethodBodies (SceneBuilder.ts:686-697)：enableMethodBodyBuild 默认 true → buildAllMethodBody (:760-792) + updateOrAddDefaultConstructors (:702-719)。C++ 方法单独 buildBody (:763-775)；ArkTS/TS 逐文件 buildFileBodies (:778-788)；ModelUtils.dispose + METHOD_DONE (:790-791)。
- buildFileBodies (arktsFrontend/FileBodyRemount.ts:44-86)：重新 parseArkSourceFile(setParentNodes=true, ETS_COMPILER_OPTIONS) (:52)、collectBuilderNodes 按 (line,col) 收集函数/方法/构造器/箭头/function expression/static block (:54, :107-147)、new BodyBuilder (:75)、setParamsPositions (:76)、setBodyBuilder (:77)、buildBody (:78)。
- ArkMethod.setBodyBuilder/buildBody (core/model/ArkMethod.ts:885-928)：buildClassDone 时立即 buildBody；bodyBuilder.build() → setBody + cfg.setDeclaringMethod。
- BodyBuilder.build (core/model/builder/BodyBuilder.ts:56-72)：cfgBuilder.buildCfgBuilder() → buildCfg() 返回 {cfg, locals, globals, aliasTypeMap, traps} → new ArkBody (core/model/ArkBody.ts:24-42)。
- CfgBuilder (core/graph/builder/CfgBuilder.ts, 1674 行)：构造 (:246-269)；buildCfgBuilder (:1051-1100) 取 body.statements、walkAST (:570-634, 按语句分派 StatementBuilder)、ArkUI builder 走 handleBuilder (:1086)、CfgBuilder2Array (:945-986)、buildBlocks (:778-810)、buildBlocksNextLast、addReturnStmt；buildCfg (:1118-1130)→buildNormalCfg(:1181)→initializeBuild(:1305-1314)→processBlocks(:1316-1366) 每块 arkIRTransformer.tsNodeToStmts (:1360-1362)；createCfg (:1422)。
- ArkIRTransformer (core/common/ArkIRTransformer.ts, 993 行)：构造创建 ArkValueTransformer (:93-101)；prebuildStmts 参数 ArkParameterRef + this 初始化 (:131-146)；tsNodeToStmts 语句分派 (:148-193)；嵌套函数/类即时建模 (:199-219)。
- ArkValueTransformer (core/common/ArkValueTransformer.ts, 2571 行)：tsNodeToValueAndStmts 表达式分派 (:113-180, :173-)，生成 ArkAssignStmt/ArkInvokeStmt/ArkIfStmt/ArkReturnStmt/ArkNewExpr/ArkInstanceInvokeExpr 等。
- 默认构造器补充 updateOrAddDefaultConstructors (SceneBuilder.ts:702-719)→buildDefaultConstructor (ArkMethodBuilder.ts:390-445)、addInitInConstructor(:473-504)、replaceSuper2Constructor(:573-621)。

## 2. ohos-typescript 使用（关键：仅 parser，无 checker）

- 唯一 SourceFile 解析入口 parseArkSourceFile (utils/parseArkSourceFile.ts:35-46)：DECLARATION_FILE_NAME 时 blankJsDocOpeners（createScanner :108）、ts.createSourceFile(fileName, text, ScriptTarget.Latest, false, undefined, options) (:37)、setParentNodes 时 fixupParentReferences（ts.forEachChild :77）。
- 使用的 API 仅：createSourceFile、createScanner、forEachChild、SyntaxKind/ts.isXxx 守卫、getLineAndCharacterOfPosition、node.getText(sourceFile)。
- **未发现** createProgram/createCompilerHost/getTypeChecker/getPreEmitDiagnostics。本流程是单文件语法 AST 遍历，不做 TS 语义类型检查。
- fork 扩展使用点：ts.isEtsComponentExpression (core/common/ArkIRTransformer.ts:405)。
- 25 个文件 import ohos-typescript（index.ts:149-150 对外 export { ts }）；无官方 typescript 包混用。
- AstTreeUtils.createSourceFile (utils/AstTreeUtils.ts:61-63) 不在默认链路。
- 内置 SDK 文件来自 ohos-typescript/lib 的 ES 版本目录（SdkUtils.fetchBuiltInFiles, core/common/SdkUtils.ts:103-112；getBuiltInSdk :83-101）——Rust 侧需嵌入/随附这些 lib.es*.d.ts 资产。

## 3. inferTypes(times)

- Scene.inferTypes (Scene.ts:931-974)：times 默认 1，<1 返回，>5 截 5；每轮按 builtFileOrder（DFS 后序=拓扑序，Scene.ts:130-136, :610-615）遍历项目文件，InferenceManager.getInstance().getInference(lang).doInfer(file) (:944)。SDK 文件不在此循环（已在 buildSdkStage 推断）。
- 最终化 (:950-973)：TYPE_INFERRED、collectTypeUsage（utils/SceneTypeUsageScanner.ts:44-）、typeCanonicalizer.sweepTemp (:958)、checkTempSignatureCompleteness (:961)、可选 CanonicalizerValidator.validateAll (:962-965)、SdkUtils/ModuleUtils/ModelUtils/ValueUtil.dispose + clearCxxTypeStringCache (:966-970)。
- 分发 InferenceManager (core/inference/Inference.ts:72-107)：ArkTS1.1/TypeScript→ArkTsInferenceBuilder；ABC→AbcInferenceBuilder；JavaScript→JsInferenceBuilder；ArkTS1.2→ArkTs2InferenceBuilder；CXX→CxxInferenceBuilder。
- 语言检测 FileUtils.getFileLanguage (utils/FileUtils.ts:55-73)：.ts→TYPESCRIPT、.ets→ARKTS1_1、.js→JAVASCRIPT、CXX 扩展→CXX、其余 UNKNOWN。ABC/ArkTS1.2 不由扩展名触发（默认路径不涉及）。
- 推导器：ModelInference.ts（ImportInfoInference:173/FileInference:232/ClassInference:273/MethodInference:331/StmtInference:466）；ValueInference.ts（ValueInference:99 + 15 个 Ref/Expr/Local 推导器，@Bind 注册 valueCtors :85-95）；arkts/ArkTsInference.ts（ArkTsImport/Class/Method/StmtInference + ArkTsInferenceBuilder:190/ArkTs2:210/Js:212 + ArkTSFieldRef:228/ArkTsInstanceInvoke:261/AliasTypeExpr:300/ArkTSLocal:355）；abc/AbcInference.ts（默认路径不触发）；辅助 IRInference (core/common/IRInference.ts, 1423 行)、TypeInference (core/common/TypeInference.ts, 1669 行)。
- **推导回写 IR**：ImportInfo.exportInfo (ModelInference.ts:250-254)；类泛型/字段签名类型 (ArkTsInference.ts:53-68)；方法泛型/参数/返回类型 (:73-91)；Local/FieldSignature/ArkParameterRef.setTypeID (:126-171, :354-413)；AliasTypeExpr.setOriginalTypeID (:299-351)；MethodInference.postInfer 替换/插入/删除 CFG 语句 (ModelInference.ts:442-462)；StmtInference.postInfer 构造新 ArkInvokeStmt 替换 (:504-539)；ValueInference.postInfer replaceDef/replaceUse (ValueInference.ts:149-154)；updateValueType (ModelInference.ts:728-743)。

## 4. 数据结构与引用关系（ID-registry 架构）

- Scene 不直接持有 ArkFile[]/ArkClass[]；查询走 SignatureCanonicalizerRegistry（getFiles Scene.ts:648-662、getClasses :751-769、getMethods :818-826）。Scene 持有 moduleScenesMap、visibleValue、buildStage、options、builtFileOrder:number[] 等 (Scene.ts:71-136)。
- ArkFile (core/model/ArkFile.ts:67-110)：fileSigID、defaultClassID、topClassSigIDSet:Set<number>、topNamespaceSigIDs:Int32Array、importInfoMap/exportInfoMap、scene、ast:ts.SourceFile|null。getClasses 经 registry 查 (:500-514)。
- ArkClass (ArkClass.ts:100-172)：declaringFileID、classSigID、defaultMethodSigID/instanceInit/staticInit、heritageClasses:Map、genericTypeIDs/realTypeIDs、methodNameIndex/staticMethodNameIndex、extendedClassSigIDs、topFieldSigIDs/topStaticFieldSigIDs、viewTree。getFields/getMethods 经 registry (:637-663, :759-778)。
- ArkMethod (ArkMethod.ts:59-94)：declaringClassID、outerMethodSigID、implementSigID/declareSigIDs、localClassSigIDs、genericTypeIDs、body?:ArkBody、viewTree、bodyBuilder。getDeclaringArkClass/File 经 ID 查 (:368-399)。
- ArkField (ArkField.ts:56-67)：declaringClassID、fieldSigID、initializer:Stmt[]。
- ArkBody (ArkBody.ts:24-42)：locals:Map<string,Local>、usedGlobals、cfg、aliasTypeMap、traps。
- Cfg (core/graph/Cfg.ts:35-41)：blocks:Set<BasicBlock>、stmtToBlock:Map<Stmt,BasicBlock>、startingStmt、defUseChains、declaringMethod。BasicBlock (BasicBlock.ts:33-39)：id、stmts:Stmt[]、predecessor/successorBlocks、exceptional 边。
- Stmt (core/base/Stmt.ts:35-45)：text/originalText/sourceCode、originFullPosition、cfg!:Cfg、operandPositionsPacked、metadata；子类 ArkAssignStmt:459/ArkInvokeStmt:520/ArkIfStmt:548/ArkReturnStmt:597/ArkReturnVoidStmt:629/ArkThrowStmt:644/ArkAliasTypeDefineStmt:685；DummyStmt (ArkIRTransformer.ts:63)。
- Value 接口 (core/base/Value.ts:35-74)：getUses/getType/getTypeID/forEachHeldTypeID。实现：Local、Constant 子类（Boolean/Number/BigInt/String/Null/Undefined）、Expr 层次（AbstractExpr:81→AbstractInvokeExpr:98→ArkInstanceInvoke:368/ArkStaticInvoke:423/ArkPtrInvoke:460；ArkNew:560/ArkNewArray:668/ArkDelete:752/ArkAwait:787/ArkYield:828；AbstractBinop:906→ArkCondition:1093/ArkNormalBinop:1169；ArkTypeOf:1175/ArkInstanceOf:1217/ArkCast:1293/ArkPhi:1360/ArkUnop:1427/AliasTypeExpr:1491）、Ref 层次（AbstractRef:47→ArkArrayRef:62/AbstractFieldRef:151→ArkInstanceFieldRef:443/ArkStaticFieldRef:502；ArkParameterRef:516/ArkThisRef:574/ArkCaughtExceptionRef:610/GlobalRef:654/ClosureFieldRef:720）。
- Type (core/base/Type.ts, 2560 行)：Type 抽象:164 + AnyType:249/UnknownType:285/UnclearReferenceType:321/PrimitiveType:458(Boolean:481/Number:505/BigInt:533/String:561/Null:589/Undefined:622)/LiteralType:655/UnionType:738/IntersectionType:905/VoidType:1016/NeverType:1052/FunctionType:1088/ClosureType:1313/ClassType:1368/ArrayType:1644/TupleType:1815/AliasType:1956/GenericType:2181/AnnotationType:2305(Namespace:2335/TypeQuery:2366)/LexicalEnvType:2372/EnumValueType:2469。
- **类型以 TypeID(number) 存储**，internChild/resolveChild (Type.ts:109-130) 走 typeCanonicalizer；formal/temp 两个 ID 空间 (TypeCanonicalizer.ts:43-96, getOrCreateId :81-90)；Structual 等值去重 getHashCode+equals (:46-60)。
- Signature (core/model/ArkSignature.ts, 1338 行)：FileSignature:41/NamespaceSignature:104/ClassSignature:275/FieldSignature:620/MethodSubSignature:941/MethodSignature:1061/LocalSignature:1260/AliasTypeSignature:1282。
- ArkModule (ArkModule.ts:74-109) 是少数直接持有 ArkFile 对象的结构（filesMap:Map<number,ArkFile>）。

## 5. 全局单例/静态状态（Rust 侧需显式化）

- SignatureCanonicalizerRegistry (core/common/SignatureCanonicalizerRegistry.ts:68, getInstance:162-170, dispose:175-193)：file/class/namespace/field/methodSigCanonicalizer、temp class/method/field、typeCanonicalizer:96、sdkGlobalMap:113、project/SDK FileSigID 边界:118-153。Scene 构造时 dispose (Scene.ts:174-176)。
- InferenceManager 单例 (core/inference/Inference.ts:72-85)。
- valueCtors 模块级注册表 + @Bind 装饰器 (ValueInference.ts:85-95)；InferenceBuilder.getValueInferences 按语言实例化 (InferenceBuilder.ts:39-45)。
- SdkUtils 静态：sdkImportMap:57、esVersion/esVersionMap:51-52、builtIn 路径:58-59、dispose:127-129。
- ModuleUtils 静态：MODULES:Map:67、generateModuleMap:135、dispose:73-77。
- ModelUtils 静态缓存：implicitArkUIBuilderMethods/popMethodSignatureCache/componentMethodSigCache:71-73、dispose:97-102、若干 WeakMap (:764,779,985,1015)。
- ValueUtil LRU 常量缓存:46-47、dispose:37-40。
- ArkImportBuilder.ts:25 / ArkExportBuilder.ts:31 `let tempIndex=0` 进程级自增（顺序敏感，不可重置）。
- ArkClassBuilder.ts:333 WeakMap<ts.TypeLiteralNode, ts.TypeAliasDeclaration>。

## 6. 默认路径排除项

- C++ 前端：languages.cpp.enabled=false（config/arkanalyzer.json），supportFileExts=[.ets,.ts,.js,.d.ets,.d.ts] 不含 .cpp/.h；FrontendBuilder 仅在 Language.CXX 时分发；SDK 阶段跳过 C++ (SceneBuilder.ts:623-625)。Scene.ts:36-41 静态 import C++ 清理函数（加载期，不执行解析）。
- 无 worker_threads/child_process/并行（ArkTS 路径同步单线程）。CppLanguageOptions.maxParallelProcesses 仅 C++ 用。
- IR printer/JSON/dot 不被两个入口默认触发（grep 无引用）；仅显式调用（CLI ir 命令、SaveTest、PrinterBuilder.dump）。
- statistics 仅 enableStatistics=true 时启用（默认 false）；报告 out/<projectName>_statistics.txt (Scene.ts:1428-1434)，exit hook stdout (:1421)。
- AppTest 可观察输出仅 out/apptest.log（log4js fileSync，logger.ts:52-65；use_console=false）。
- commander 仅 CLI/serializeArkIR 使用；AppTest 经 index.ts 不加载 commander。

## 7. 验证面与测试

- CLI `arkanalyzer ir` (src/cli/commands/ir.ts:32-59 dumpProjectToReadableIR)：buildSceneConfigFromProject → Scene.buildSceneFromProjectDir → inferTypes() → ScenePrinter.dumpToIR/dumpToJson/dumpToDot；stdout JSON 摘要 {input,format,outputDir,fileCount}。fileCount 取 registry.fileSigCanonicalizer.size() (:41)。注意：CLI 用 buildSceneConfigFromProject（自动探测），AppTest 用 buildFromJson（显式 SDK）；CLI inferTypes() 无参（1 轮），AppTest 传 2。
- tests/unit/common.ts:34-44 buildScene：SignatureCanonicalizerRegistry.dispose() → config.buildFromProjectDir → new Scene → buildSceneFromProjectDir → inferTypes()（默认 1 轮）。
- 72 个测试文件直接调用两个入口（清单见 explore 原始报告）；典型 IR 断言：save/ArkIRPrinter.test.ts:827-840（dump 与期望 IR 字符串比对）、TypeInference.test.ts:176-190、core/graph/Cfg.test.ts:448-454、ReverseTopoInvariant.test.ts:48-80（builtFileOrder 拓扑序）、MethodBodyBuildConfig.test.ts。
- save/ 打印机行数：SourceStmt 1057、JsonSerialization 789、JsonDto 629、SourceTransformer 555、SourceBody 395、serializeArkIR 248（独立 CLI，import commander）、PrinterUtils 223、SourceMethod 220、SourceClass 211、DotPrinter 203、ArkIRMethodPrinter 169、PrinterBuilder 163、ViewTreePrinter 154、GraphPrinter 149、ArkIRClassPrinter 112 等。

## 8. 配置

- SceneConfig.buildFromJson (Config.ts:271-304)：targetProjectName/targetProjectDirectory/sdks/options（可选合并）→ buildConfig (:176-184)：getAllFiles 扫描 + sdksObj + 额外文件。
- options 默认来自 config/arkanalyzer.json（构造时合并 Config.ts:156-162, :385-396）：supportFileExts、enableBuiltIn=true、enableMethodBodyBuild=true、saveSourceCodeByDefault=false、languages.cpp.enabled=false、tsconfig="tsconfig.json"、ignoreFileNames=[node_modules,build-tools,...]。
- AppTestConfig.local.json：targetProjectName=AppTest（FileSignature project 前缀）、targetProjectDirectory=/home/redx/Tests/hm/applications_photos（存在，含 build-profile.json5/oh-package.json5）、sdks=[ohosSdk→/home/redx/OH_SDK/6.1/default/openharmony/ets/, hmsSdk→/home/redx/OH_SDK/6.1/default/hms/ets]（均存在，moduleName 空→buildSdk 全量解析）。无 options→全默认。