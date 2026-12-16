# arkts-parser 子集界定（explore 取证，2026-11-30）

来源：explore 对 node_modules/ohos-typescript/lib/typescript.js（166915 行，bundled 非压缩，保留 `// src/compiler/xxx.ts` 分节注释 ~240 条）的只读追踪。行号均指该文件。version=4.9.5（:2631-2632）。

## 必须移植（≈14.7k–16k 行，~9%）

| 块 | 行号区间 | 行数 |
|---|---|---:|
| scanner.ts（含位置工具/标识符表/utf16） | 11685–13727 | 2043 |
| parser.ts（Parser 递归下降 28814–34393 + JSDocParser 34394–35273 + pragma 35609–35821 + factory/forEachChild 28152–28749 + createSourceFile 28755–28813） | 28151–35822 | 7672 |
| nodeFactory.ts | 21201–25678 | 4478 |
| baseNodeFactory.ts | 20700–20730 | 31 |
| SyntaxKind 枚举 | 6298–6699 | 402 |
| NodeFlags 6700–6741 / EtsFlags 6742–6757 / ModifierFlags 6758–6787 / TokenFlags 6816–6834 | 6700–6834 | 107 |
| ScriptKind/ScriptTarget/LanguageVariant | 7481–7513 | 33 |
| CharacterCodes | 7519–7645 | 127 |
| Node4/Token/Identifier2 构造 + objectAllocator | 19325–19371 | 47 |
| services NodeObject/SourceFileObject/getServicesObjectAllocator（节点方法壳） | 123321–124002 | 682 |
| 零散 utilities/utilitiesPublic/ohApi | 散布 | 400–800 |

可裁剪：IncrementalParser 35275–35608（334，无增量需求；但 createSourceFile2 的 reparseTopLevelAwait 29080–29161 依赖 createSyntaxCursor，仅 !isDeclarationFile && isExternalModule && ContainsPossibleTopLevelAwait 触发——需核实语料是否命中）。JSDocParser（880）保留（ArkAnalyzer 读 node.jsDoc 内部字段，trap#5）。

## 可排除（≈151k–152k，~91%）

checker 45514–82169（36656）；transformers 84030–101199 + transformer 101200–101640（17611）；emitter 101641–106595（4955，入口 emitFiles/createPrinter，无 createEmitter）；program+builder+resolutionCache+watch+tsbuild 107043–116199（9157）；language services 116539–125425 扣 NodeObject 682（8205）；ArkTSLinter 154472–164304（9833）；commandLineParser+moduleNameResolver+binder+moduleSpecifiers+visitorPublic+sourcemap 35823–45513/82170–84029（≈12700）；deprecatedCompat+shims（2052）；jsTyping/server/shared（339）；导出尾表 164305–166915（2611）。

**反向依赖核查**：parser/scanner 区间内对 createTypeChecker/getTypeChecker/emitFiles/createProgram/bindSourceFile/runArkTSLinter/createLanguageService 命中全 0。parseSourceFileWorker 仅 sourceFile.bindDiagnostics=[]（29177），binder 未跑。

## 关键发现（影响边界）

1. **services 节点对象壳运行时必需**：typescript.js:125424 模块加载执行 setObjectAllocator(getServicesObjectAllocator())，把 AST 节点构造从 utilities Node4/Token/Identifier2 换成 services NodeObject/SourceFileObject（123327–123989）。ArkAnalyzer 实际用的 node.getText/getStart/getEnd/getFullText（NodeObject 123343–123377）与 sourceFile.getLineStarts/getLineAndCharacterOfPosition/getPositionOfLineAndCharacter（SourceFileObject 123837–123845）来自 language-services。→ Rust 侧以结构体+自由函数/方法复现这 ~680 行语义即可，不需要整个 services 模块。消费证据：Position.ts:115/176、ArkNamespaceBuilder.ts:50-51。
2. **@interface 注解路径在仓库配置下不可达**：EtsConst.ts 无 etsAnnotationsEnable、无 etsLoaderPath（grep 无命中）→ inAllowAnnotationContext() 恒 false（29386–29388）→ parseAnnotationDeclaration 路径死代码；getSdkPath() 返回 undefined → processKit 跳过、markedKitImportRange 不设。→ 可排除 @interface 注解解析（33112–33130/33522–33599/33805–33851/33956–33958）与 kit import 处理。
3. **lazy import 前瞻在 parser**（isSetLazy 34160–34162，调用 34137–34138，isLazy 设置 34147），非 scanner。scanner 仅关键字表 lazy:156（11764）。
4. **getAllDecorators 在 utilitiesPublic.ts**（14147–14161），依赖 getDecorators 14129/getIllegalDecorators 14162。
5. **struct 关键字降级**：scanner getIdentifierToken 12784–12800（非 ETS 上下文 StructKeyword→Identifier，12792–12794）；setEtsContext 12362–12364，parser 调用 29005/29011。
6. nodeFactory 词法引用 setEmitFlags（21356/21358）/getAllUnscopedEmitHelpers（25461/25539/25549），位于 parenthesizer/bundle/UnparsedSource 构造，parser 常规路径不触发，移植可裁剪。

## fork 特有路径行号（移植对照）

struct：parseDeclarationWorker 分派 33190–33194（case 85）；parseStatement 33050–33052；parseStructDeclaration 33858–33860；parseStructDeclarationOrExpression 33880–33906（parseExpected(85)/setStructContext/createStructDeclaration）；createVirtualHeritageClauses 33907–33917（合成 extends CustomComponent）；parseStructMembers 33959–34004；finishVirtualNode 34005–34007。
EtsComponentExpression：判定 32453–32460（inEtsComponentsContext && !inNoEtsComponentContext && options.ets.components.includes(tokenText)）；parseEtsComponentExpression 32461–32468；parsePrimaryExpression 挂钩 32510–32512；build/builder 改写 31503–31512（makeEtsComponentExpression）。
decorator 上下文：doInDecoratorContext 29299–29310；parseDeclaration ETS 分支 33136–33156（@Extend/@Styles，ets.extend.components 33140/ets.styles.component 33150）；parseDecorators 33682–33689/tryParseDecorator 33671–33681。
EtsFlags：设置器 setEtsFlag 29195–29201/setStructContext 29214/各 context 29217–29247；谓词 inEtsFlagsContext 29326/inEtsContext 29347/inStructContext 29350/inEtsComponentsContext 29353/inBuildContext 29365/inBuilderContext 29368/inAllowAnnotationContext 29386；枚举 6742–6757（StructContext=2…NoEtsComponentContext=4096）；NodeFlags fork 位 KitImportFlags=536870912（6731）/EtsContext=1073741824（6732）。
ArkUI 辅助：parseEtsTypeArguments 30648；isValidVirtualTypeArgumentsContext 32415–32417；isValidExtendOrStylesContext 31462–31464；getRootComponent 32350/getVirtualEtsComponent 32381。
ohApi（parser 直接调用）：hasEtsExtendDecoratorNames 40984/hasEtsStylesDecoratorNames 40998/hasEtsBuilderDecoratorNames 41026/hasEtsConcurrentDecoratorNames 41039/isTokenInsideBuilder 41058/getSdkPath 41671/processKit 41859。

## createSourceFile 签名与 ets 选项消费

签名（28755）：createSourceFile(fileName, sourceText, languageVersionOrOptions, setParentNodes=false, scriptKind, options, isArkguardInput)。sourceFileCompilerOptions=options??default（28761）；scanner.setEtsContext(inEtsContext())（29005）。
ets 消费：extend.decorator 29301/styles.decorator 29305/etsAnnotationsEnable 29387/components 32458–32459/styles.property 32359,32385,32409/styles.component 33150,33477/syntaxComponents.attrUICallback 32366–32369/paramsUICallback 32394/render.method 33445,33456,33468/extend.components 33140/customComponent 33890。顶层 noTransformedKitInParser 29040/etsLoaderPath 41671。
仓库 EtsConst.ts ets 下有 emitDecorators/render/components/extend/styles/customComponent/syntaxComponents，**无 etsAnnotationsEnable/etsLoaderPath**。

## SourceFile 字段创建/赋值

factory 24593–24603（statements/endOfFileToken/flags/fileName/text/languageVersion/languageVariant/scriptKind/isDeclarationFile/hasNoDefaultLib/transformFlags）；parser 赋值 text 29176/fileName 29180/languageVersion 29179/languageVariant 29181/isDeclarationFile 29182/scriptKind 29183/sourceFlags 29035；parseDiagnostics 29053/jsDocDiagnostics 29055/commentDirectives 29049/nodeCount,identifierCount,identifiers 29050–29052；referencedFiles 35647,35668/typeReferenceDirectives 35648,35664/libReferenceDirectives 35649,35666/amdDependencies 35650,35676–35679/moduleName 35685–35692/pragmas 35631–35643/externalModuleIndicator 28750–28752/markedKitImportRange 29044–29046/bindDiagnostics=[] 29177–29178；lineMap 懒算 11942（getLineStarts，parser 不赋）。

## 底层 utilities 行号

CharacterCodes 7519–7645；tokenIsIdentifierOrKeyword 11686；textToKeywordObj/textToKeyword/textToToken 11692–11842（lazy 11764/struct 11755）；Unicode 标识符表 11843–11850 + lookupInUnicodeMap/isUnicodeIdentifierStart/Part 11851–11877；makeReverseMap/tokenStrings/tokenToString/stringToToken 11878–11891；位置工具 11892–11972（computeLineStarts 11892/getPositionOfLineAndCharacter 11919/getLineStarts 11941/computeLineAndCharacterOfPosition 11944/getLineAndCharacterOfPosition 11970）；isWhiteSpaceLike 11973/isWhiteSpaceSingleLine 11976/isLineBreak 11979；isDigit/isHexDigit/isCodePoint/isOctalDigit 11982–11993；couldStartTrivia 11994/skipTrivia 12015–12101；冲突标记/shebang/注释范围 12102–12275（getLeadingCommentRanges 12264/getTrailingCommentRanges 12267）；isIdentifierStart/Part/Text 12276–12293；utf16 13694–13727（codePointAt 13694/charSize 13708/utf16EncodeAsString 13724）；isNodeKind 14416/isToken 14422/isModifierKind 14490/isIdentifierName 17432/isKeyword 17578；setTextRangePosEnd 20311/setParentRecursive 20676；getLanguageVariant 19572/ensureScriptKind 19991；canHaveModifiers 28142–28150；createDetachedDiagnostic 19390/attachFileToDiagnostics 19439。

## 澄清（explore 纠正）

- 无 isWhiteSpace（仅 isWhiteSpaceLike/isWhiteSpaceSingleLine）；无小写 characterCodes（是 CharacterCodes 枚举）；无 createEmitter/emitFile（4.9 是 emitFiles/createPrinter）。
- lazy 前瞻在 parser 非 scanner；getAllDecorators 在 utilitiesPublic 非 parser。
- parser 不依赖 checker/emitter/binder/program/linter；但运行时经 125424 setObjectAllocator 依赖 services 节点壳。

## 移植顺序（建议）

Stage 0：crate 骨架 + SyntaxKind/NodeFlags/EtsFlags/ModifierFlags/TokenFlags/CharacterCodes/ScriptKind/ScriptTarget/LanguageVariant 枚举常量（验证：值对 fork）。
Stage 1：scanner（tokenizer + 位置工具 + utf16 + 标识符表 + 关键字表 + struct 降级/setEtsContext）（验证：token 流 diff）。
Stage 2：AST 结构（Rust enum/struct）+ nodeFactory + baseNodeFactory + forEachChild + 节点方法壳（getText/getStart/getEnd/getFullText/getLineStarts 语义）。
Stage 3：parser 递归下降 + fork 路径（struct/component/lazy/decorator 上下文/EtsFlags）+ createSourceFile + pragma（验证：AST visitor 序列化 diff）。
Stage 4：JSDocParser + getAllDecorators/getDecorators + 零散 utilities + SourceFile 字段（libReferenceDirectives 等）。
排除：@interface 注解路径（配置不可达）、kit import/processKit（getSdkPath undefined）、IncrementalParser（核实 top-level-await 后）、checker/emitter/transformer/program/services/linter。