# GLOSSARY.md — 域术语 → Rust 命名

约定（ADR-001/003，忠实移植优先）：类型名保留原 CamelCase；函数/字段名 snake_case；crate 名 kebab-case。先按原结构/类型/错误路径忠实翻译，replay 通过后再 idiomatic 化。随单元移植增补。

## 核心模型
| 原术语 | 含义 | Rust 名（类型/模块/函数） |
|---|---|---|
| Scene | 分析会话，持有工程全量 IR/类型/模块（经 registry 查询） | `Scene`（struct） |
| SceneConfig | 扫描参数（targetProjectName/Directory/sdks/options） | `SceneConfig` |
| SceneOptions | 选项（supportFileExts/enableBuiltIn/enableMethodBodyBuild 等） | `SceneOptions` |
| ArkFile | 文件模型（fileSigID/topClassSigIDSet/importInfoMap/ast） | `ArkFile` |
| ArkClass | 类模型（classSigID/heritage/methodNameIndex/topFieldSigIDs） | `ArkClass` |
| ArkMethod | 方法模型（declaringClassID/body/bodyBuilder） | `ArkMethod` |
| ArkField | 字段模型（fieldSigID/initializer:Stmt[]） | `ArkField` |
| ArkNamespace | 命名空间模型 | `ArkNamespace` |
| ArkBody | 方法体（locals/cfg/aliasTypeMap/traps） | `ArkBody` |
| ArkModule | 模块（filesMap:Map<number,ArkFile>，少数直接持对象者） | `ArkModule` |
| Language | 语言枚举（ARKTS1_1/TYPESCRIPT/JAVASCRIPT/CXX/ABC/UNKNOWN） | `Language`（enum） |
| builtFileOrder | 项目文件构建完成序（DFS 后序=拓扑序） | `built_file_order: Vec<FileSigId>` |

## IR 基元
| 原术语 | 含义 | Rust 名 |
|---|---|---|
| Value | 值接口（getUses/getType/getTypeID） | `Value`（trait/enum） |
| Local | 局部变量 | `Local` |
| Constant | 常量（Boolean/Number/BigInt/String/Null/Undefined） | `Constant`（enum） |
| Stmt | 语句（ArkAssign/Invoke/If/Return/ReturnVoid/Throw/AliasTypeDefine） | `Stmt`（enum） |
| Expr | 表达式（Invoke/New/NewArray/Binop/Condition/Cast/Phi/Unop/Alias 等） | `Expr`（enum） |
| Ref | 引用（Array/InstanceField/StaticField/Parameter/This/CaughtException/Global/ClosureField） | `Ref`（enum） |
| Cfg | 控制流图（blocks:Set/stmtToBlock/startingStmt/defUseChains） | `Cfg` |
| BasicBlock | 基本块（stmts/predecessor/successor/exceptional 边） | `BasicBlock` |
| Trap | 异常处理表项 | `Trap` |
| DefUseChain | 定义-使用链 | `DefUseChain` |
| Position（LineColPosition/FullPosition） | 源码位置（UTF-16 行列） | `Position`/`LineColPosition`/`FullPosition` |

## 类型系统
| 原术语 | 含义 | Rust 名 |
|---|---|---|
| Type | 类型抽象（Any/Unknown/Primitive/Union/Intersection/Class/Array/Tuple/Alias/Generic/Function/Closure/Literal/Annotation/LexicalEnv/EnumValue 等） | `Type`（enum） |
| TypeID | 类型 intern 标识（number），模型字段存 ID 非实例 | `TypeId`（index/u32） |
| internChild/resolveChild | Type 注册/反查 | `intern_child`/`resolve_child` |
| TypeCanonicalizer | 类型规范化器（formal/temp 双 ID 空间，Structual 去重） | `TypeCanonicalizer` |
| SignatureCanonicalizerRegistry | 全局单例，持 file/class/namespace/field/method/type canonicalizer + project/SDK 边界 | `SignatureRegistry`（Scene 显式持有；保留 dispose 语义） |
| FileSignature/ClassSignature/MethodSignature/FieldSignature/MethodSubSignature/NamespaceSignature | 签名（declaring ID + 名/类型） | 同名 struct |

## 构建器 / 变换器
| 原术语 | 含义 | Rust 名 |
|---|---|---|
| SceneBuilder | 工程构建编排（parseProjectConfigs/buildSdkStage/buildProjectFiles/buildAllMethodBodies） | `SceneBuilder` |
| FrontendBuilder | 语言分发（CXX→CppFrontend，否则 ArktsFrontend） | `FrontendBuilder` |
| ArktsFrontend | ArkTS 前端入口 | `ArktsFrontend` |
| FileBodyRemount | 二次解析按 (line,char) 重挂 BodyBuilder | `FileBodyRemount` / `file_body_remount` |
| ArkFileBuilder/ArkClassBuilder/ArkMethodBuilder/ArkFieldBuilder/ArkNamespaceBuilder/ArkImportBuilder/ArkExportBuilder/ArkMetadataBuilder/ArkSignatureBuilder | 签名阶段模型构建 | 同名 |
| BodyBuilder | 方法体构建（cfgBuilder.buildCfg→ArkBody） | `BodyBuilder` |
| CfgBuilder | AST→CFG（walkAST/buildBlocks/processBlocks） | `CfgBuilder` |
| ArkIRTransformer | AST 语句→Stmt（tsNodeToStmts/prebuildStmts） | `ArkIRTransformer` |
| ArkValueTransformer | AST 表达式→Value+Stmts（tsNodeToValueAndStmts） | `ArkValueTransformer` |
| builderUtils | 构建辅助（getAllDecorators 取装饰器名等） | `builder_utils` |

## 推导
| 原术语 | 含义 | Rust 名 |
|---|---|---|
| inferTypes(times) | 多轮类型推导（回写 IR），按 builtFileOrder | `infer_types(times)` |
| InferenceManager | 推导器单例（按 Language 分发） | `InferenceManager` |
| ModelInference | 模型级（ImportInfo/File/Class/Method/Stmt） | `ModelInference` |
| ValueInference | 值级（Ref/Expr/Local 推导器，@Bind→valueCtors） | `ValueInference` |
| ArkTsInference | ArkTS 专用推导 + ArkTs/ArkTs2/Js builder | `ArkTsInference` |
| TypeInference/IRInference | 辅助推断器（core/common） | `TypeInference`/`IRInference` |

## 解析器（ohos-typescript 子集 → arkts-parser crate）
| 原术语 | 含义 | Rust 名 |
|---|---|---|
| parseArkSourceFile | 唯一解析入口（blankJsDocOpeners+createSourceFile+parent fixup） | `parse_ark_source_file` |
| createSourceFile | fork parser 入口（多 options/isArkguardInput 参数） | `create_source_file` |
| SyntaxKind | 节点类型枚举（fork 数值，StructKeyword=85 等，位移；399 成员含别名） | `SyntaxKind(pub u16)` newtype + UPPER_SNAKE 关联常量（别名共値，故不用 enum；保留 fork 数值与数值比较语义） |
| EtsFlags/EtsOptions | ArkTS 解析上下文位/编译器选项（components/customComponent/etsAnnotationsEnable） | `EtsFlags`/`EtsOptions` |
| ETS_COMPILER_OPTIONS | ArkAnalyzer 构造的解析选项（EtsConst.ts） | `ETS_COMPILER_OPTIONS` |
| getAllDecorators | fork 回填 TS5.0 helper（取含 annotation 的装饰器） | `get_all_decorators` |
| blankJsDocOpeners | .d.ts 的 /**→/* 性能改写 | `blank_js_doc_openers` |
| fixupParentReferences | parent 回填 | `fixup_parent_references` |
| StructDeclaration/EtsComponentExpression/AnnotationDeclaration | fork 新增 AST 节点 | 同名 |
| 合成 heritage | struct 无 heritage 时注入 extends CustomComponent（零宽 span） | `create_virtual_heritage_clauses` |

## 工具 / 静态状态
| 原术语 | 含义 | Rust 名 |
|---|---|---|
| SdkUtils | SDK 静态状态（sdkImportMap/esVersion/builtIn 路径/mergeGlobalAPI） | `SdkUtils` |
| ModuleUtils | 模块映射静态状态（MODULES/generateModuleMap） | `ModuleUtils` |
| ModelUtils | 模型静态缓存（implicitArkUIBuilderMethods/popMethodSignatureCache 等） | `ModelUtils` |
| ValueUtil | LRU 常量缓存 | `ValueUtil` |
| tempIndex | ArkImport/ExportBuilder 进程级自增（顺序敏感，不可重置） | `temp_index`（显式计数器，保持调用序） |
| getAllFiles | 项目文件扫描 | `get_all_files` |
| json5parser | build-profile/oh-package json5 解析 | `json5parser` |

## 输出 / 验证面
| 原术语 | 含义 | Rust 名 |
|---|---|---|
| ScenePrinter/PrinterBuilder | IR dump（dumpToIR/dumpToJson/dumpToDot/dumpToTs） | `ScenePrinter`/`PrinterBuilder` |
| dumpProjectToReadableIR | CLI ir 命令核心（build+infer+print+stdout 摘要） | `dump_project_to_readable_ir` |
| ArkIRFilePrinter/ArkIRMethodPrinter | 三地址码 IR 打印 | 同名 |
| SourceFilePrinter/SourceBody/SourceStmt | 源码回打印 | 同名 |
| JsonPrinter/JsonSerialization/JsonDto | ArkFile DTO JSON 输出 | 同名 |