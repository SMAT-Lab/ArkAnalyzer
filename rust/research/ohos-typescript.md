# ohos-typescript 依赖事实汇编（决策 D5 输入）

> 范围：只陈述可核验事实与引用，不给迁移建议、不做方案选择。
> 采集日期：2026-11-30。仓库：`/home/redx/Projects/aa-rust-poc`（ArkAnalyzer `2.0.0-beta.2`，`package.json:3`）。
> 说明：`node_modules/ohos-typescript/lib/typescript.d.ts` 的行号均指**本仓库安装副本**；公开仓库 master 的同名声明行号略有偏移（见 1.6、1.3 备注）。

---

## 0. 版本与来源核对

| 事实 | 值 | 引用 |
|---|---|---|
| 依赖声明 | `"ohos-typescript": "^4.9.5-r4"` | `package.json:37` |
| lockfile 解析版本 | `4.9.5-r9`，resolved 到 npm registry tarball `ohos-typescript-4.9.5-r9.tgz` | `package-lock.json:2019-2022` |
| 已安装包 `package.json` 版本 | `4.9.5-r4` | `node_modules/ohos-typescript/package.json:8` |
| 已安装包 marker 文件 | `.ohos-typescript-version` 内容为 `ohos-typescript-4.9.5-r4-OpenHarmony-6.0-Release` | `node_modules/ohos-typescript/.ohos-typescript-version:1` |
| 已安装 `lib/typescript.js` 行数 | 166,915 | `wc -l node_modules/ohos-typescript/lib/typescript.js` |
| 已安装 `lib/typescript.d.ts` 行数 | 9,717 | `wc -l node_modules/ohos-typescript/lib/typescript.d.ts` |
| 上游 TS 4.9.5 `lib/typescript.d.ts` 行数 | 8,151（作为 diff 基线，取自 npm `typescript@4.9.5` tarball） | `https://unpkg.com/typescript@4.9.5/lib/typescript.d.ts` |
| npm registry 版本谱系 | `4.2.3-r2..r12`、`4.9.5-r1..r11`；`latest = 4.9.5-r11`（2026-11-26 发布） | `npm view ohos-typescript --json`（registry metadata） |

**安装副本与已发布产物不一致（实测）：**

- 已安装 `lib/typescript.js` sha256 = `c21a4a56b7514878bbe32cfea72f29faf3066eb7d92f0557827907434d79d90a`；`lib/typescript.d.ts` sha256 = `be97c1dcd7035832e7af40f624821ceffc56f4de357a8907fe9b68fd87f1b15c`。
- 与 npm tarball 逐版对比（`npm pack ohos-typescript@<ver>` 解包后 md5），`lib/typescript.d.ts` 与安装副本的 diff 行数：r4 = 6,964 行；r9 = 522 行；r10 = 570 行；r11 = 231 行。
- 与 gitcode 公开仓库 `OpenHarmony-6.0-Release` 分支/标签的 `lib/typescript.d.ts`（9,717 行）diff 仅 15 行；该分支 `package.json` 版本同样是 `4.9.5-r4`。
- 结论（可核验部分）：安装副本内容最接近 gitcode `OpenHarmony-6.0-Release` 修订，**不是任何已发布 npm tarball（r4–r11）**；marker 自称 r4 只能说明版本标签，不能证明字节来源。确切来源无法从仓库内文件判定。

| 引用 | 位置 |
|---|---|
| vendoring 目标目录 | `script/vendorOhosTypescript.js:24-25` |
| marker 校验（非云构建时必需） | `script/vendorOhosTypescript.js:52-55` |
| 运行时文件清单收集 + `lib/typescript.js` 存在性检查 | `script/vendorOhosTypescript.js:57-61` |

---

## 1. fork 差异

### 1.1 仓库内两个脚本做什么（无 patch，只做 vendoring/筛选）

- `script/vendorOhosTypescript.js`：把 `node_modules/ohos-typescript` 整树复制到 `lib/node_modules/ohos-typescript`；先 `rmDirSafe(targetDir)`，再逐文件 `copyFileSync`；复制前用排除列表过滤（`collectRuntimeRelPaths` → `isOhosTypescriptExcludedFile`）。它**不修改任何源文件内容**，没有字符串替换或补丁逻辑。引用：`script/vendorOhosTypescript.js:28-45`、`63-69`。
- `script/ohosTypescriptVendorFiles.js`：定义“打包时跳过哪些文件”，默认复制，只排除：
  - 根文件：`README.md`、`README.OpenSource`、`SECURITY.md`、`ThirdPartyNoticeText.txt`（`18`）；
  - `lib/` 下：`tsserver.js`、`tsserverlibrary.js`、`tsserverlibrary.d.ts`、`tsc.js`、`typingsInstaller.js`、`cancellationToken.js`、`watchGuard.js`、`typesMap.json`、`README.md`、`lib.dom*.d.ts`、`lib.webworker*.d.ts`、`lib.scripthost.d.ts`（`20-36`）；
  - `bin/` 整个目录（`46-48`）；
  - `lib/` 下带子目录的项（= 本地化 diagnostics，如 `lib/zh-cn/...`）（`52-58`）。
  引用：`script/ohosTypescriptVendorFiles.js:18-60`。
- 行为由单测固定：`tests/unit/script/vendorOhosTypescript.test.ts:26-60`（断言 `lib/typescript.js`、`lib/typescript.d.ts`、`lib/lib.es*.d.ts` 不被排除；`tsc`/`tsserver`/`lib.dom.d.ts`/`lib/zh-cn/...`/`bin/*` 被排除）。
- 该 vendor 流程只在 `npm pack` 前执行：`package.json:17` 的 `prepack` 调 `script/prepackPack.js`，后者在构建后执行 `node script/vendorOhosTypescript.js`（`script/prepackPack.js:36`），使产物 `lib/node_modules` 自带编译器；不参与日常解析。

**与依赖的使用面（实测计数）：** `src/` 下 24 个文件、26 条 `from 'ohos-typescript'` 导入语句；`tests/` 下 5 个文件提及 `ohos-typescript`。引用：`grep -rn "from 'ohos-typescript'" src`（24 文件 / 26 条）、`grep -rln "ohos-typescript" tests`（5 文件：`tests/unit/InferArray.test.ts:1230`、`tests/unit/ModelRelationshipID.test.ts:32`、`tests/unit/script/vendorOhosTypescript.test.ts:26`、`tests/samples/NpmPackVerifyTest.ts:145`、`tests/samples/rule.ts:16`）。

### 1.2 `SyntaxKind` 增量（对 npm `typescript@4.9.5` 的 d.ts 做集合差分，按名字比对）

总数：上游 391 个，fork 396 个。新增 **6 个**，删除 **1 个**：

| 项 | 值 | fork 行号 | 说明 |
|---|---:|---|---|
| `StructKeyword` | 85 | `typescript.d.ts:234` | 关键字；使 85 之后的 keyword 数值整体 +1（如 `ConstKeyword = 86`，`typescript.d.ts:235`；`InterfaceKeyword = 119`，`268`） |
| `LazyKeyword` | 156 | `typescript.d.ts:305` | `lazy` 关键字（`lazy import`） |
| `AnnotationPropertyDeclaration` | 172 | `typescript.d.ts:321` | `@interface` 注解体成员 |
| `EtsComponentExpression` | 220 | `typescript.d.ts:369` | ArkUI 组件调用 `Column() { ... }` |
| `StructDeclaration` | 265 | `typescript.d.ts:414` | `struct` 声明 |
| `AnnotationDeclaration` | 266 | `typescript.d.ts:415` | `@interface` 注解声明 |
| `LastJSDocTagNode`（删除） | 350（上游） | — | 上游 4.9.5 有、fork 无 |

引用方法：同一集合差分在 gitcode master 的 `lib/typescript.d.ts` 上复算，结果同为这 6 项新增（`https://raw.gitcode.com/openharmony/third_party_typescript/raw/master/lib/typescript.d.ts`）。

`StructKeyword`、`LazyKeyword` 被并入 `KeywordSyntaxKind` 联合：`typescript.d.ts:552`（该行同时包含 `SyntaxKind.StructKeyword` 与 `SyntaxKind.LazyKeyword`）。

### 1.3 新增节点/接口（d.ts，安装副本行号）

| 声明 | 行号 | 关键形状 |
|---|---|---|
| `StructDeclaration extends ClassLikeDeclarationBase, DeclarationStatement` | `1745-1750` | 仅补 `kind`/`modifiers`/`name`；`members`/`heritageClauses` 继承自 `ClassLikeDeclarationBase` |
| `AnnotationDeclaration extends DeclarationStatement` | `1751-1757` | `name: Identifier`，`members: NodeArray<AnnotationElement>` |
| `AnnotationElement extends NamedDeclaration` | `1766` | 注解体元素基类 |
| `AnnotationPropertyDeclaration extends AnnotationElement, JSDocContainer` | `893-899` | `parent: AnnotationDeclaration`，`name: PropertyName`，`type?`，`initializer?` |
| `EtsComponentExpression extends PrimaryExpression, Declaration` | `1328-1334` | `expression: LeftHandSideExpression`，`typeArguments?`，`arguments`，`body?: Block` |
| `ClassLikeDeclaration = ClassDeclaration \| ClassExpression \| StructDeclaration` | `1761` | 结构体被并入 class-like |
| `ClassLikeDeclarationBase.kind` 联合加入 `StructDeclaration \| AnnotationDeclaration` | `1733` | |
| `HasDecorators` 加入 `StructDeclaration` | `698` | |
| `HasModifiers` 加入 `StructDeclaration \| AnnotationDeclaration` | `700` | |
| `HasJSDoc` 加入 `AnnotationPropertyDeclaration \| AnnotationDeclaration` | `693` | |
| `Decorator.annotationDeclaration?: AnnotationDeclaration`；`type Annotation = Decorator` | `808-815` | 装饰器可选携带注解声明 |
| `ImportClause.isLazy?: boolean` | `1868` | `lazy import` 的 AST 标记 |
| `EtsFlags`（`StructContext=2` … `NoEtsComponentContext=4096`，含 `EtsBuildContext`/`EtsBuilderContext`/`EtsComponentsContext`/`UICallbackContext`/`SyntaxDataSourceContext`） | `590-604` | 解析上下文位 |
| `TypeFlags.Annotation = 268435456` | `2799` | 类型标记 |
| `ObjectFlags.Annotation = 134217728` | `3010` | |
| `ModifierFlags.Decorator = 131072` | `624` | |
| `EtsOptions`（`render`/`components`/`libs`/`extend`/`styles`/`concurrent`/`customComponent?`/`propertyDecorators`/`emitDecorators`/`syntaxComponents`） | `3398-3438` | `CompilerOptions.ets?: EtsOptions`（`3383`）、`etsLoaderPath?`（`3386`）、`etsAnnotationsEnable?`（`3393`） |
| `NodeFactory.createDecorator(expression, annotationDeclaration?)` | `3889` | |
| `NodeFactory.createEtsComponentExpression(...)` | `3997` | |
| `NodeFactory.createStructDeclaration(...)` | `4092` | |
| `NodeFactory.createAnnotationDeclaration(...)` | `4094` | |
| 谓词 `isStruct` / `isEtsComponentExpression` / `isStructDeclaration` / `isAnnotationDeclaration` | `5278` / `5494` / `5542` / `5543` | |
| `getAllDecorators(node)` | `5137` | **上游 4.9.5 d.ts 无此函数**（对 npm 4.9.5 d.ts grep 无结果）；fork 回填了 TS 5.0 的该 helper，ArkAnalyzer 正在使用：`src/core/model/builder/builderUtils.ts:95` |
| `createSourceFile(fileName, text, target, setParentNodes?, scriptKind?, options?, isArkguardInput?)` | `5646` | 比上游多 `options`、`isArkguardInput` 两个参数；上游签名见 `https://unpkg.com/typescript@4.9.5/lib/typescript.d.ts`（对应 4893 行） |
| `Program.getLinterTypeChecker()` | `2458` | 供 ArkTS linter 使用的 checker |

### 1.4 解析器对 ArkTS 语法的处理（`lib/typescript.js`，安装副本行号）

- **`.ets` 扩展名是一等公民**：`supportedTSExtensions` 包含 `.ets`、`.d.ets`（`typescript.js:20017`）；`extensionIsTS` 接受 `.ets`（`20114`）；`extensionFromPath` 对 `.ets` 特判（`20127`）；扩展名枚举 `Extension2["Ets"]=".ets"`、`Dets=".d.ets"`（`7660-7661`）。
- **`struct`**：`parseStructDeclaration`（`33858`）转调 `parseStructDeclarationOrExpression`（`33880`）；该函数 `parseExpected(85 /* StructKeyword */)`（`33883`）、`setStructContext(true)`（`33884`），并在 `compilerOptions.ets.customComponent` 存在且源码无 heritage 时**注入合成父类**（`33888-33891`），注入函数 `createVirtualHeritageClauses` 位于 `33907-33917`。
- **ArkUI 组件调用**：`isCurrentTokenAnEtsComponentExpression()` 仅在 `inEtsComponentsContext() && !inNoEtsComponentContext()` 且 **`compilerOptions.ets.components` 列表包含当前 token 文本**时返回 true（`typescript.js:32453-32460`）；`parseEtsComponentExpression()` 解析 `Name(args) { block }`（`32461-32469`）。上下文谓词 `inNoEtsComponentContext`（`29384-29386`）、`inBuildContext`/`inBuilderContext` 依赖 `EtsFlags`。
- **`@interface` 注解**：`parseAnnotationDeclaration` 解析 `@` + `interface`（`33112-33128`），仅在 `inAllowAnnotationContext()` 时进入（`33195-33197`）；`inAllowAnnotationContext()` 要求 `inEtsContext()` 或 arkguard 输入，且 `compilerOptions.etsAnnotationsEnable === true`（`29387-29389`）。
- **`lazy import`**：scanner 对标识符 `lazy` 做 lookahead，后接 `{`、`from`、`, {` 时按 lazy 处理（`typescript.js:34161`）；AST 侧落到 `ImportClause.isLazy`（`typescript.d.ts:1868`）。
- **`ets` 编译器选项的其它消费点**：`ets.render.method/decorator`（`16787-16788`）、`ets.libs`（`15391`）、`ets.syntaxComponents.attrUICallback`（`17559`）、`etsLoaderPath`（`41695-41698`、`70584-70587`）。
- **结构体相关上下文标志**：`SkipEtsComponentBody = 128`（`typescript.d.ts:5895`）。

`ETS_COMPILER_OPTIONS` 由 ArkAnalyzer 构造并**作为 `createSourceFile` 的第 6 个参数**传入：`src/core/common/EtsConst.ts:16`（`ets` 对象）、`src/utils/parseArkSourceFile.ts:37`、`src/core/model/builder/ArkFileBuilder.ts:90`、`src/utils/AstTreeUtils.ts:62`、`src/frontend/arktsFrontend/FileBodyRemount.ts:52`。其中 `customComponent: 'CustomComponent'`（`src/core/common/EtsConst.ts:787`）、`components` 初始为空数组并由 `addSystemComponent` 填充（`src/core/common/EtsConst.ts:174`、`1003-1008`；调用点 `src/core/common/SdkUtils.ts:498`、`523`）。

### 1.5 fork 自带 ArkTS linter（d.ts 与 js）

- d.ts 暴露两套 linter 命名空间：`ArkTSLinter_1_0`（`typescript.d.ts:8526`，`class TypeScriptLinter` 在 `8833`，`runArkTSLinter` 在 `8959`）与 `ArkTSLinter_1_1`（`8961`、`9457`、`9691`），另有 `ArkTSLinterTimePrinter`（`9705`）。
- js 实现位置：`var TypeScriptLinter = ...`（`typescript.js:158095`）、`runArkTSLinter`（`158195`）、第二套 `TypeScriptLinter2`（`163594`）、`runArkTSLinter2`（`164088`）、`ArkTSLinterTimePrinter`（`164241`），文件总长 166,915 行。
- linter 规则码共 81 个唯一 `arkts-no-*`（如 `arkts-no-any-unknown`、`arkts-no-decorators-except-arkui`、`arkts-no-ambient-decls`），`grep -o "arkts-no-[a-z-]*" typescript.js | sort -u`。
- **ArkAnalyzer 未使用 linter API**：`grep -rn "runArkTSLinter\|getLinterTypeChecker" src` 无结果。

### 1.6 公开仓库与版本对应

- 公开仓库：`https://gitcode.com/openharmony/third_party_typescript`（OpenHarmony `third_party_typescript`）。
- 该仓库 README 的 “Changes” 明列 fork 修改点：支持自定义组件 `struct` 语法并新增 `StructDeclaration` 与 `EtsComponentExpression` 节点类型、支持 eTS 语言 `ScriptKind` 与扩展名、`@Builder`/`@BuilderParam`/`@Styles`/`@Extend` 等。引用：`https://raw.gitcode.com/openharmony/third_party_typescript/raw/master/README.md`（第 53-80 行区间，条目 59、64、72）。
- 版本对应：
  - 仓库 master 的 `package.json` 版本是 `4.9.5-r4`（`https://raw.gitcode.com/openharmony/third_party_typescript/raw/master/package.json:8`）；
  - `OpenHarmony-6.0-Release` 分支/标签的 `package.json` 同样是 `4.9.5-r4`（`https://raw.gitcode.com/openharmony/third_party_typescript/raw/OpenHarmony-6.0-Release/package.json:8`）；
  - 安装副本 marker 字符串为 `ohos-typescript-4.9.5-r4-OpenHarmony-6.0-Release`（见 §0）；
  - 但安装副本 `lib/typescript.js` 与 master、`OpenHarmony-6.0-Release`、npm r4–r11 均不是字节一致（见 §0 的 hash/diff 数值）。
  - npm registry 的 `latest` 已是 `4.9.5-r11`（2026-11-26），说明公开仓库与 npm 发布线并非一一对应。
- 未找到 fork 的 GitHub 镜像官方声明；`https://github.com/Microsoft/TypeScript` 只是上游（`node_modules/ohos-typescript/package.json` 的 `repository` 字段，未改）。**未发现**独立的 GitHub `ohos-typescript` 官方仓库。

---

## 2. Rust 解析器现状（仅一手来源）

### 2.a `swc_ecma_parser`

**文档事实**

- crate 描述即 “EcmaScript/TypeScript parser for the rust programming language”；功能特性列出 `typescript`（启用 TS 解析）、`flow`（依赖 typescript）、`tsrx`（parser-only TSRX）；并具备错误恢复（“The parser can recover from some parsing errors”）。引用：`https://docs.rs/swc_ecma_parser/latest/swc_ecma_parser/`（crate 首页 Features / Cargo features 段）。
- TS 语法开关结构体 `TsSyntax { tsx: bool, tsrx: bool, decorators: bool, dts: bool, no_early_errors: bool, disallow_ambiguous_jsx_like: bool }`。引用：`https://docs.rs/swc_ecma_parser/latest/swc_ecma_parser/struct.TsSyntax.html`。
- TS 声明枚举只有 8 类：`Class / Fn / Var / Using / TsInterface / TsTypeAlias / TsEnum / TsModule`。引用：`https://raw.githubusercontent.com/swc-project/swc/main/crates/swc_ecma_ast/src/decl.rs:18-37`。
- 支持 `satisfies`：`TsSatisfiesExpr`（`.../crates/swc_ecma_ast/src/typescript.rs:1272-1276`）；类型参数有 `is_const` 字段（TS 5.0 const 类型参数，`.../typescript.rs:70-81`）。
- 注释不在 AST 内：由 `Comments` 接口按 `BytePos` 存 `leading`/`trailing`（`add_leading`/`get_leading` 等）。引用：`https://raw.githubusercontent.com/swc-project/swc/main/crates/swc_common/src/comments.rs:32-44`。
- `struct` 声明、`.ets`/ArkUI 组件块、`@interface` 注解在 `TsSyntax` 与 `Decl` 中均无对应项；GitHub issue 搜索 `repo:swc-project/swc arkts` 返回 0 条（2026-11-30 查询）。
- 已知装饰器行为差异（开放 issue）：#9661 “Incorrectly allowing parameter decorators in JavaScript when `decorators` parser option is set to true”（`https://github.com/swc-project/swc/issues/9661`，状态 open）。

**fit（相对“解析 TS 4.9 时代语法 + ArkUI struct/component/装饰器”）**：**partial** —— TS 语法与装饰器（需 `decorators: true`）、`satisfies` 可覆盖；ArkTS 扩展语法 **none**；AST 形状与 TS 完全不同（swc 自有 AST）。

### 2.b `oxc_parser`

**上游事实**

- 文档声明 Parser 完整支持：最新稳定 ECMAScript、TypeScript、JSX 与 TSX、[Stage 3 Decorators]。引用：`https://docs.rs/oxc_parser/latest/oxc_parser/`（“Oxc’s Parser has full support for” 列表）。
- AST 在 `oxc_ast`；示例展示可输出 ESTree / TS-ESTree JSON（`program.to_pretty_estree_json(...)`）。引用：同上，“Abstract Syntax Tree (AST)” 与 `--estree` 示例。
- 声明枚举 10 个变体，无 struct/ArkUI：`VariableDeclaration / FunctionDeclaration / ClassDeclaration / TSTypeAliasDeclaration / TSInterfaceDeclaration / TSEnumDeclaration / TSExternalModuleDeclaration / TSNamespaceDeclaration / TSGlobalDeclaration / TSImportEqualsDeclaration`。引用：`https://raw.githubusercontent.com/oxc-project/oxc/main/crates/oxc_ast/src/ast/js.rs:1210-1223`。
- 上游合法扩展名不含 `.ets`：`VALID_EXTENSIONS = ["js","mjs","cjs","jsx","ts","mts","cts","tsx"]`，`FileExtension` 解析分支无 `ets`。引用：`https://raw.githubusercontent.com/oxc-project/oxc/main/crates/oxc_span/src/source_type.rs:103`、`166-172`。
- 上游 `crates/oxc_ast/src/ast/` 只有 `comment.rs, js.rs, jsx.rs, literal.rs, mod.rs, ts.rs`，无 `arkui.rs`/`ets.rs`（GitHub contents API：`api.github.com/repos/oxc-project/oxc/contents/crates/oxc_ast/src/ast`）。
- `Decorator { span, expression }`（无 legacy/annotation 区分）：`.../crates/oxc_ast/src/ast/ts.rs:1817-1821`；`TSSatisfiesExpression` 在 `1693`；`TSTypeParameter` 含 `r#const`（`885`）。
- 注释为 program 级数组：`Program.comments: Vec<Comment>`（“Sorted comments”，`.../crates/oxc_ast/src/ast/js.rs:62-65`），`CommentPosition::{Leading,Trailing}` 与 `attached_to`（`.../ast/comment.rs`）。
- 上游 issue 搜索 `repo:oxc-project/oxc arkts` 返回 0 条（2026-11-30 查询）。

**第三方 fork 事实（ArkTS）**

- `ohos-rs/oxc`：`fork: true`，parent `oxc-project/oxc`，默认分支 `ohos`，描述继承上游，3 star，最后推送 2026-11-18。引用：`https://api.github.com/repos/ohos-rs/oxc`。
- fork 新增 `crates/oxc_ast/src/ast/arkui.rs`（303 行）：`StructStatement`（39）、`StructBody`（101）、`StructElement`（129）、`ArkUIComponentExpression`（168）、`ArkUIChild`（228）、`AnnotationDeclaration`（252）、`AnnotationBody`（276）、`AnnotationElement`（300）；文件头注释声明支持 `struct ComponentName { ... }` 与注解声明。引用：`https://raw.githubusercontent.com/ohos-rs/oxc/ohos/crates/oxc_ast/src/ast/arkui.rs:1-60,168-300`。
- fork 另有 `crates/oxc_ast/src/ast/ets.rs`（143 行），用于 ArkTS 1.2 / static ETS（如 `ETSPackageDeclaration`、`ETSInstanceOfExpression`、`ETSNewClassInstanceExpression`）。引用：`https://raw.githubusercontent.com/ohos-rs/oxc/ohos/crates/oxc_ast/src/ast/ets.rs:1-60`。
- fork 的 lexer 有 ArkUI 关键字：`Kind::Struct, // ArkUI struct keyword`（`.../crates/oxc_parser/src/lexer/kind.rs:71`），关键字映射 `"struct" => Struct`（`553`）。
- fork 的 TS 语句解析含 `parse_struct_declaration`（`.../crates/oxc_parser/src/ts/statement.rs:1076`）、`at_arkts_annotation_declaration` 分支（`1079`、`1306`）；测试 `allows_decorators_on_exported_arkui_struct_with_declare` 使用 `SourceType::default().with_typescript(true).with_arkui(true)`（`1377-1392`）。
- fork 的 `SourceType` 增加 `FileExtension::Ets = 8`（`.../crates/oxc_span/src/source_type.rs:208-209`），并把 `Ets` 映射到 `LanguageVariant::Arkui`（`282`），还为 ArkTS 1.2 增加独立语言模式 `Language::EtsStatic`（`93-100`、`111-119`；`.ets` 默认仍走 ArkUI/ArkTS 1.1 路径）。
- 使用方 `ohos-rs/oxc-ark`（OXK）：以 git rev 固定依赖该 fork（`rev = "1526b2c932d211c25d85dd172018889d0aeda776"`，`https://raw.githubusercontent.com/ohos-rs/oxc-ark/HEAD/Cargo.toml`），README 称 “Provide fast ArkTS/ArkUI parser, formatter, and lint tooling based on OXC and oxlint”，支持 `--lang ets-static`（`https://raw.githubusercontent.com/ohos-rs/oxc-ark/HEAD/README.md`）。
- 该 fork 的 ArkTS 能力**未发布到 crates.io**（依赖方式为 git rev）；docs.rs 的 `oxc_parser` 仍是上游版本。

**fit**：上游 **partial**（TS/TSX 完整，ArkTS 语法 none，`.ets` 不支持）；`ohos-rs/oxc` fork 在语法层面 **full**（struct / `@interface` 注解 / ArkUI 组件块 / `lazy import` 有 AST 与解析器），但属第三方 fork + git rev 固定、无发布版本、与本仓库 ohos-typescript 的语义一致性无一手验证材料。

### 2.c `tree-sitter-typescript`

- 官方 README：提供 **两个** 语法（TypeScript 与 TSX），`require("tree-sitter-typescript").typescript` / `.tsx`；引用 `https://github.com/tree-sitter/tree-sitter-typescript`（README 首段）。
- 语法含 `decorator` 规则（`https://raw.githubusercontent.com/tree-sitter/tree-sitter-typescript/master/common/define-grammar.js:394`）、`satisfies_expression`（`492`）、`abstract`（`142`、`362`）。
- 语法中无 `struct` 规则（对 grammar 文件 grep `struct` 仅命中 `construct_signature`/`constructor_type` 等）；无 ArkUI 组件块、无 `@interface`、无 `lazy import`。
- Rust 侧以 crate 形式发布：crates.io `tree-sitter-typescript` 0.23.2，repo 指向该仓库（`https://crates.io/api/v1/crates/tree-sitter-typescript`）；语法以生成的 C 解析器发布（`typescript/src/parser.c`、`scanner.c`、`node-types.json`，`https://api.github.com/repos/tree-sitter/tree-sitter-typescript/contents/typescript/src`）。
- 其节点由 grammar 规则命名生成（如 `satisfies_expression`、`decorator`），与 TypeScript 的 `SourceFile`/`SyntaxKind` 接口树没有对应关系（规则定义见 `.../common/define-grammar.js:394`、`492`）。

**fit**：**partial** —— TS/TSX 语法识别可用；ArkTS 扩展 **none**；节点形状与 ohos-typescript AST 无对应关系。

### 2.d 现成的 Rust ArkTS 解析器项目

| 项目 | 类型 | 一手事实 | 引用 |
|---|---|---|---|
| `tree-sitter-arkts`（harmony-contrib） | tree-sitter 语法（C），有 Rust crate | crates.io `tree-sitter-arkts` 0.3.0，repo 指向该仓库，累计下载 5,291；README 声明从 tree-sitter-typescript fork 并去掉 jsx/tsx/flow，支持 `struct` 声明、`@interface` 注解、`Column() { ... }`、`@Extend` 前导点链、`import lazy` | `https://crates.io/api/v1/crates/tree-sitter-arkts`；`https://raw.githubusercontent.com/harmony-contrib/tree-sitter-arkts/master/README.md:1-30` |
| 同上（语法规则） | — | `lazy_import_statement`（857）、`arkui_children`（912）、`arkui_component_expression`（918）、`annotation_property_definition`（933）、`annotation_declaration`（945）、`_annotation_marker = '@interface'`（955）、`struct_declaration`（1044）、`_arkui_struct_lifecycle_method_definition`（1084） | `https://raw.githubusercontent.com/harmony-contrib/tree-sitter-arkts/master/common/define-grammar.js` |
| `isfk/arkts-fmt` | Rust 格式化器 | Cargo.toml 依赖 `tree-sitter = "0.24"`、`tree-sitter-arkts = "0.3"`，描述 “ArkTS formatter based on native tree-sitter-arkts” | `https://raw.githubusercontent.com/isfk/arkts-fmt/HEAD/Cargo.toml:1-10` |
| `ohos-rs/oxc`（+ `ohos-rs/oxc-ark`/OXK） | Rust（oxc fork） | 见 2.b | `https://github.com/ohos-rs/oxc`、`https://github.com/ohos-rs/oxc-ark` |
| `weirdo-lyx/arkts2rust` | Rust 手写 lexer/parser | 仓库含 `src/lexer/`、`src/parser/`、`src/ast.rs`、`src/span.rs`，Cargo.toml 无第三方依赖；描述“小型编译器，实现 arkts 到 rust 的转换”；0 star、2026-03 后无推送 | `https://api.github.com/repos/weirdo-lyx/arkts2rust`、`https://raw.githubusercontent.com/weirdo-lyx/arkts2rust/HEAD/Cargo.toml` |
| `Million-mo/tree-sitter-arkts` | tree-sitter 语法（JS） | 另一份 ArkTS 语法，23 star；README/CHANGELOG 等自述覆盖范围 | `https://github.com/Million-mo/tree-sitter-arkts` |
| `ohosvscode/arkts-dap` | Rust，但**不是解析器** | DAP↔CDP 调试适配器（`README.md` 首段与背景段） | `https://raw.githubusercontent.com/ohosvscode/arkts-dap/HEAD/README.md:1-20` |

**是否已有“与 ohos-typescript AST 等价”的 Rust 解析器**：未发现。上述项目均为独立语法/CST 或自有 AST；没有任何项目的文档声明兼容 ohos-typescript 的 `SyntaxKind`/节点接口。

### 2.e fit 汇总（相对“TS 4.9 时代语法 + ArkUI struct/component/装饰器”）

| 方案 | TS 4.9 语法 | `struct` / ArkUI 组件块 | `@interface` 注解 | `lazy import` | 装饰器 | 整体 fit |
|---|---|---|---|---|---|---|
| swc_ecma_parser | 覆盖（TS 语法） | 无 | 无 | 无 | 有，需 `decorators: true` | **partial** |
| oxc_parser（上游） | 覆盖 | 无 | 无 | 无 | 支持 Stage 3 | **partial** |
| ohos-rs/oxc（fork） | 覆盖 | 有 AST+解析 | 有 | 有 | 有（`Decorator`） | **full（语法层面）/ 未验证语义一致** |
| tree-sitter-typescript | 覆盖（CST） | 无 | 无 | 无 | 有 `decorator` 规则 | **partial** |
| tree-sitter-arkts | 覆盖（CST） | 有 | 有（`@interface`） | 有 | 有 | **full（语法识别）/ CST，无 TS AST 形状** |
| arkts2rust | 未声明覆盖范围 | 未声明 | 未声明 | 未声明 | 未声明 | **none（无一手覆盖证据）** |

---

## 3. AST 序列化设施（`typescript.d.ts`）

### 3.1 文本输出 / 读取

| API | 行号 | 备注 |
|---|---|---|
| `SourceFile.text: string`（可写） | `2258` | 普通属性，非 readonly；ArkAnalyzer 会直接改写它（见 §5.5） |
| `Node.pos` / `Node.end` | `142-145`（`ReadonlyTextRange`） | `pos` 为 full start（含前导 trivia）；跳 trivia 的起点用 `getStart()` |
| `getStart(sourceFile?, includeJsDocComment?)` | `655` | 跳过 trivia 的起点 |
| `getFullStart()` / `getEnd()` / `getWidth()` / `getFullWidth()` / `getLeadingTriviaWidth()` | `656-660` | |
| `getFullText(sourceFile?)` / `getText(sourceFile?)` | `661` / `662` | 从源文本切片 |
| `createScanner(languageVersion, skipTrivia, languageVariant?, textInitial?, onError?, start?, length?)` | `5001` | 可用于自行扫描 token/trivia |
| `getLeadingCommentRanges(text, pos)` / `getTrailingCommentRanges(text, pos)` | `4995` / `4996` | 按文本 + 位置取注释区间 |
| `getLeadingCommentRangesOfNode(node, sourceFileOfNode)` | `5333` | |
| `getSyntheticLeadingComments(node)` | `5388` | 合成注释 |
| `forEachChild(node, cbNode, cbNodes?)` | `5645` | 子节点遍历（ArkAnalyzer 用于 parent fixup 与重挂载） |

### 3.2 AST → 文本（printer / text writer / factory）

| API | 行号 |
|---|---|
| `interface Printer`（`printNode(hint,node,sourceFile)` / `printList` / `printFile` / `printBundle`） | `4586`、`4600`、`4604`、`4608`、`4612` |
| `createPrinter(printerOptions?, handlers?): Printer` | `5990` |
| `interface PrintHandlers`（写 token/keyword/comment 的钩子） | `4615` |
| `enum EmitHint` | `3792` |
| `interface EmitTextWriter extends SymbolWriter` | `4719` |
| `createTextWriter(newLine: string): EmitTextWriter` | `5334` |
| `interface NodeFactory`（`createXxx` 全套） | `3832`（多处增量声明） |
| `const factory: NodeFactory` | `5354` |
| `transform<T>(source, transformers, compilerOptions?)` / `interface TransformationResult` | `7792` / `4533` |

`Printer.printNode` 文档明确：打印“as-is, without any emit transformations”，但会使用 `sourceFile` 的**原始源码文本**输出 literal/identifier（`typescript.d.ts:4587-4600`）。

### 3.3 JSON 序列化

- **fork 不自带 AST→JSON API**。d.ts 中 `toJSON` 只出现一次：`SourceMapGenerator.toJSON(): RawSourceMap`（`typescript.d.ts:4713`）。
- `convertToObject(sourceFile: JsonSourceFile, errors)`（`5702`）只把 **JSON 源文件**（如 tsconfig）转对象；`parseJsonText`（`5653`）同样面向 JSON 文本，与 TS AST 无关。
- 仓库内 JSON 输出是 **ArkAnalyzer 自有模型** 的 DTO：`src/save/json/JsonPrinter.ts:27`（`JSON.stringify(dto, null, 2)`）、`src/save/json/JsonSerialization.ts:176-201`（`ArkClass`/`ArkField`/`ArkMethod` 的 decorator 等字段）。
- 源码打印也不走 `ts.createPrinter`：`src/` 与 `tests/` 中 `createPrinter` grep 无结果；打印器是自实现的 `src/save/source/*`、`src/save/arkir/*`。
- 结论：AST 的唯一“序列化”途径是自行遍历节点 + printer/文本切片；要拿 JSON 需自己写 visitor。

---

## 4. 引用与未验证项

### 4.1 本地引用（按主题）

- vendoring：`script/vendorOhosTypescript.js:24-69`、`script/ohosTypescriptVendorFiles.js:18-60`、`tests/unit/script/vendorOhosTypescript.test.ts:26-60`。
- 解析入口与选项：`src/utils/parseArkSourceFile.ts:35-46`、`src/core/model/builder/ArkFileBuilder.ts:90`、`src/utils/AstTreeUtils.ts:62`、`src/core/common/EtsConst.ts:16`、`787`、`1003-1008`。
- 装饰器/注释/位置：`src/core/model/builder/builderUtils.ts:94-102`、`src/core/model/builder/ArkMetadataBuilder.ts:55`、`76-87`、`src/core/base/Position.ts:114-118`、`175-182`。
- body 重挂载：`src/frontend/arktsFrontend/FileBodyRemount.ts:44-66`、`88-89`、`123`。
- 输出侧：`src/save/json/JsonPrinter.ts:27`、`src/save/json/JsonSerialization.ts:176-201`。
- fork 声明：`node_modules/ohos-typescript/lib/typescript.d.ts`（行号见 §1、§3）；`node_modules/ohos-typescript/lib/typescript.js`（行号见 §1.4、§1.5）。

### 4.2 外部引用

- 公开仓库与 README/版本：`https://gitcode.com/openharmony/third_party_typescript`、`https://raw.gitcode.com/openharmony/third_party_typescript/raw/master/package.json`、`.../raw/OpenHarmony-6.0-Release/package.json`、`.../raw/master/README.md`。
- 上游 TS 4.9.5 d.ts 基线：`https://unpkg.com/typescript@4.9.5/lib/typescript.d.ts`。
- swc：`https://docs.rs/swc_ecma_parser/latest/swc_ecma_parser/`、`.../struct.TsSyntax.html`、`https://raw.githubusercontent.com/swc-project/swc/main/crates/swc_ecma_ast/src/decl.rs`、`.../src/typescript.rs`、`.../crates/swc_common/src/comments.rs`、`https://github.com/swc-project/swc/issues/9661`。
- oxc 上游：`https://docs.rs/oxc_parser/latest/oxc_parser/`、`https://raw.githubusercontent.com/oxc-project/oxc/main/crates/oxc_ast/src/ast/js.rs`、`.../ast/ts.rs`、`.../oxc_span/src/source_type.rs`、`https://api.github.com/repos/oxc-project/oxc/contents/crates/oxc_ast/src/ast`。
- oxc fork：`https://github.com/ohos-rs/oxc`（`ohos` 分支）、`.../raw/ohos/crates/oxc_ast/src/ast/arkui.rs`、`.../ast/ets.rs`、`.../crates/oxc_parser/src/lexer/kind.rs`、`.../crates/oxc_parser/src/ts/statement.rs`、`.../crates/oxc_span/src/source_type.rs`；`https://github.com/ohos-rs/oxc-ark`。
- tree-sitter：`https://github.com/tree-sitter/tree-sitter-typescript`、`https://raw.githubusercontent.com/tree-sitter/tree-sitter-typescript/master/common/define-grammar.js`；ArkTS 语法 `https://github.com/harmony-contrib/tree-sitter-arkts`、`https://crates.io/api/v1/crates/tree-sitter-arkts`、`https://raw.githubusercontent.com/harmony-contrib/tree-sitter-arkts/master/common/define-grammar.js`、`https://github.com/Million-mo/tree-sitter-arkts`。
- Rust 项目：`https://raw.githubusercontent.com/isfk/arkts-fmt/HEAD/Cargo.toml`、`https://api.github.com/repos/weirdo-lyx/arkts2rust`、`https://raw.githubusercontent.com/ohosvscode/arkts-dap/HEAD/README.md`。
- TS release notes：`https://devblogs.microsoft.com/typescript/announcing-typescript-4-9/`、`https://devblogs.microsoft.com/typescript/announcing-typescript-5-0/`。

### 4.3 未验证 / 边界（BLOCKED 项：无）

- tree-sitter-arkts、ohos-rs/oxc 的 ArkTS 支持仅为**文档/语法声明**，未运行解析器验证其对本仓库样本的覆盖（受“不运行构建/测试”约束）。其 `struct`/`@interface` 语法细节（如 `annotation X {}` 与 `@interface X {}` 两种写法）在两个项目文档中并存：oxc fork 的 `arkui.rs` 注释同时出现 `annotation MyAnnotation { ... }`（第 5 行）与 `@interface MyAnnotation`（第 243 行），未在源码中确认二者的实际入口差异。
- `OpenHarmony-6.0-Release` 与安装副本 d.ts 的 15 行差异未逐条归因（差异集中在 linter API 与 `MemoryUtils` 签名，见 `diff` 输出）。
- 未找到 ohos-typescript 的 GitHub 官方镜像或发布说明页；npm registry 仅提供 tarball 与时间戳。
- 未获取 ArkTS 1.1 的官方语法规范文档（华为开发者站点为唯一权威来源，未在本次检索中引用）；本文件对 ArkTS 语法的描述均来自 fork 解析器实现与第三方语法项目。

---

## 5. Semantic traps（对“忠实移植 AST→IR 流程”有影响的行为差异）

1. **ArkTS 语法不在 ES/TS 语法内，任何 Rust TS 解析器默认无法解析。**
   swc 的 `Decl` 只有 8 类（`.../swc_ecma_ast/src/decl.rs:18-37`）；oxc 上游 `Declaration` 10 类（`.../oxc_ast/src/ast/js.rs:1210-1223`）；上游 oxc `VALID_EXTENSIONS` 无 `ets`（`.../oxc_span/src/source_type.rs:103`）。而 fork 把 `struct`、`Column(){}`、`@interface`、`lazy import` 都做进解析器（`typescript.js:32453-32469`、`33112-33128`、`33880-33891`、`34161`；`typescript.d.ts:414-415`、`1868`）。

2. **同一段源码的解析结果取决于编译器选项，而非仅取决于文本。**
   - 组件调用只有在 `ets.components` 名单命中时才成为 `EtsComponentExpression`，否则按普通调用/错误解析（`typescript.js:32453-32460`）；名单由 `addSystemComponent` 动态追加（`src/core/common/EtsConst.ts:1003-1008`，调用点 `src/core/common/SdkUtils.ts:498`、`523`）。
   - `@interface` 只有在 `etsAnnotationsEnable === true` 且处于 ETS 上下文时才解析为 `AnnotationDeclaration`（`typescript.js:29387-29389`、`33195-33197`）。
   - 组件体内部由 `EtsFlags`（Build/Builder/Components/DataSource 等）切换语法（`typescript.d.ts:590-604`；`typescript.js:29384-29390`）。
   对移植的含义：解析器接口必须能接收等价选项，否则 AST 形状就变了（事实陈述，不是建议）。

3. **AST 含“源码里不存在”的合成节点。**
   `struct` 无显式 heritage 且配置了 `ets.customComponent` 时，解析器注入 `extends CustomComponent` 的 `HeritageClause`，位置取 `getNodePos()`（零宽 span），节点以 `finishNode(..., void 0, true)` 合成、不来自任何源码 token（`typescript.js:33888-33891`、`33907-33917`）。ArkAnalyzer 正好配置了 `customComponent: 'CustomComponent'`（`src/core/common/EtsConst.ts:787`）。合成节点的 span/`getText()` 与源码不对应，忠实移植必须同样合成或另建等价模型。

4. **装饰器模型差异。**
   - fork：`Decorator` 可携带 `annotationDeclaration`（`typescript.d.ts:808-815`），并提供 `getAllDecorators`（`typescript.d.ts:5137`，上游 4.9.5 无）。ArkAnalyzer 用 `ts.getAllDecorators(node)` + `decoratorNode.expression.getText(sourceFile)` 取装饰器名（`src/core/model/builder/builderUtils.ts:94-102`）。
   - swc：装饰器解析由 `TsSyntax.decorators` 布尔开关控制（`https://docs.rs/swc_ecma_parser/latest/swc_ecma_parser/struct.TsSyntax.html`），且开放 issue #9661 记录“JS 中参数装饰器被错误接受”（`https://github.com/swc-project/swc/issues/9661`）。
   - oxc：`Decorator { span, expression }`，无 legacy/annotation 字段（`.../oxc_ast/src/ast/ts.rs:1817-1821`）；文档只声明 Stage 3 decorators（`https://docs.rs/oxc_parser/latest/oxc_parser/`）。
   swc/oxc 对 `@Entry`/`@Component`/`@State` 这类标记装饰器只给表达式节点；`annotationDeclaration` 关联语义只有 fork 有（且仅当该装饰器对应到注解声明时非空，`typescript.d.ts:812-813`）。

5. **注释/JSDoc 的表示与获取方式不同。**
   - fork：`/**` 会生成节点上的 `jsDoc` 数组（`typescript.js:29065-29073`，`withJSDoc` 内 `node.jsDoc = jsDoc`；该字段未出现在 d.ts 的 `JSDocContainer` 中，`typescript.d.ts:691-692` 为空接口）；ArkAnalyzer 为性能在 `.d.ts` 解析前把 `/**` 改成 `/* `（`src/utils/parseArkSourceFile.ts:20-46`、`107-129`），随后把 `sourceFile.text` 还原并清空 `lineMap`（`38-41`），并直接按内部字段读取 `(node as { jsDoc?: readonly ts.JSDoc[] }).jsDoc`（`78-83`）；因此它**依赖 `SourceFile.text`/`lineMap` 的可写性与 parser 生成 `jsDoc` 的内部规则**；文档元数据靠 `getLeadingCommentRanges(sourceFile.text, node.pos)` + `substring`（`src/core/model/builder/ArkMetadataBuilder.ts:55`、`76-87`）。
   - swc：注释按 `BytePos` 存在独立的 `Comments` 表（leading/trailing），不在 AST 内（`.../swc_common/src/comments.rs:32-44`）。
   - oxc：注释在 `Program.comments` 数组，带 `CommentPosition::Leading/Trailing` 与 `attached_to`（`.../oxc_ast/src/ast/js.rs:62-65`、`.../ast/comment.rs`）。
   “注释属于哪个节点”的判定算法在三种实现里不同；ArkAnalyzer 的 `node.pos` 区间算法（`ArkMetadataBuilder.ts:55`）无法直接照搬到 swc/oxc。

6. **`pos` 与 `getStart()` 的 trivia 语义被用于不同目的。**
   ArkAnalyzer 同时使用：`node.getStart(sourceFile)`（`src/core/base/Position.ts:116`、`177`）、`node.getEnd()`（`179`）、`node.pos`/`node.end`（`src/core/model/builder/ArkMetadataBuilder.ts:55`）、`sourceFile.getLineStarts()`（`Position.ts:115`、`176`）。TS 中 `pos` 含前导 trivia、`getStart` 不含（`typescript.d.ts:142-145`、`655`）。替换解析器必须复现这四个位置的差异，否则行列号、注释归属、body 匹配都会漂移。

7. **按位置重挂载 body：要求两次解析的节点位置完全一致。**
   `FileBodyRemount` 先做签名轮、再重新解析同一文件，用 `(line+1, character+1)` 作为 key 把 `BodyBuilder` 挂到新树节点上（`src/frontend/arktsFrontend/FileBodyRemount.ts:44-66`、`88-89`）；key 由 `getLineAndCharacterOfPosition(sourceFile, node.getStart(sourceFile))` 生成（`123`）。任何 span 语义差异（是否含 trivia、UTF-16 vs UTF-8 偏移、CRLF 处理）都会让匹配失败（代码内已有 “Body build missed a method” 告警，`66-73`）。

8. **解析错误被完全忽略。**
   `parseArkSourceFile` 只调用 `ts.createSourceFile` 并返回 `SourceFile`，从不读取 `sourceFile.parseDiagnostics`（`src/utils/parseArkSourceFile.ts:35-46`）；全仓库 `grep -rn "parseDiagnostics" src` 无结果。即原流程对“语法错误但可恢复”的文件仍继续建模。换成“遇错即失败”的解析器会改变可分析文件集合；换成“静默纠正”的解析器会改变 IR。

9. **fork 的 `SyntaxKind` 数值与上游 4.9.5 不同。**
   `StructKeyword=85` 插在 `ClassKeyword=84` 与 `ConstKeyword=86` 之间（`typescript.d.ts:234-235`），其后所有 kind 值整体 +1（`InterfaceKeyword`: 上游 118 → fork 119，`typescript.d.ts:268`），并删除了 `LastJSDocTagNode`。任何以数值 kind 建表、序列化或做兼容判断的代码都不能假设与上游 TS 4.9 相同。

10. **fork 回填了 TS 5.0 的 API/语法能力，版本边界不是纯 4.9.5。**
    `getAllDecorators` 在 fork 中存在（`typescript.d.ts:5137`）而上游 4.9.5 没有；`createSourceFile` 多两个参数（`5646`）；同时 fork 自带两套 ArkTS linter（`typescript.d.ts:8526-9691`），js 中 81 个 `arkts-no-*` 规则码。若以“上游 TS 4.9.5 API”为移植基线，会缺 ArkAnalyzer 实际调用的入口（`builderUtils.ts:95`）。

11. **`satisfies` 可移植，`const` 类型参数是 4.9 之后才有的语法。**
    `satisfies` 在 TS 4.9 引入（`https://devblogs.microsoft.com/typescript/announcing-typescript-4-9/`，目录含 “satisfies Operator”），fork 有 `SatisfiesKeyword=151` 与 `SatisfiesExpression=239`（`typescript.d.ts:300`、`388`），swc 有 `TsSatisfiesExpr`（`.../typescript.rs:1272-1276`），oxc 有 `TSSatisfiesExpression`（`.../ast/ts.rs:1693`），tree-sitter 有 `satisfies_expression`（`.../define-grammar.js:492`）。
    `const` 类型参数是 TS 5.0 特性（`https://devblogs.microsoft.com/typescript/announcing-typescript-5-0/`，“const Type Parameters”）；fork 的 `versionMajorMinor` 仍为 `"4.9"`（`typescript.d.ts:17`），其 `TypeParameterDeclaration` 只有通用 `modifiers?: NodeArray<Modifier>`（`typescript.d.ts:816-819`），没有专门字段；swc 的 `TsTypeParam.is_const`（`.../typescript.rs:70-81`）与 oxc 的 `TSTypeParameter.r#const`（`.../ast/ts.rs:885`）显式建模该修饰符。解析器“多接受语法”会让原流程本应报错的输入变成可分析。

12. **ArkUI 组件块不是 JSX/TSX，启用 TSX 不能替代 ArkTS 语法。**
    fork 的 `EtsComponentExpression` 是独立节点（`typescript.d.ts:1328-1334`），解析入口独立于 JSX（`typescript.js:32461-32469`）；`EtsComponentExpression` 被并入 `CallLikeExpression`（`typescript.d.ts:1493`）。swc 的 TSX 开关与 `disallow_ambiguous_jsx_like` 只处理 JSX 歧义（`https://docs.rs/swc_ecma_parser/latest/swc_ecma_parser/struct.TsSyntax.html`），不会产生组件块节点。

13. **`.ets` 与 static ETS（ArkTS 1.2）是两种语言模式，混用会改变语法。**
    oxc fork 明确把 static ETS 独立为 `Language::EtsStatic`，并说明 `.ets` 默认仍走 ArkUI/ArkTS 1.1（`.../oxc_span/src/source_type.rs:93-119`）；其 AST 也有独立的 `ets.rs` 节点（`.../ast/ets.rs:1-20`）。而 ohos-typescript 只有一种 `.ets` 处理（`typescript.js:20017`、`20127`）。

14. **AST 形状/序列化能力差异。**
    ohos-typescript 的 AST 是 TS 接口（`typescript.d.ts:2253-...`），可用 `factory`/`transform` 重建（`5354`、`7792`），但没有 AST→JSON API（仅 `SourceMapGenerator.toJSON`，`4713`）。oxc 可输出 ESTree/TS-ESTree JSON（`https://docs.rs/oxc_parser/latest/oxc_parser/` 示例 `to_pretty_estree_json`），节点命名与 TS 不同（如 `TSSatisfiesExpression`、`StructStatement`）；swc 是自有 AST（`Decl` 枚举见 `.../decl.rs:18-37`）且注释分离。任何“先序列化再比对”的移植验证都要先定义节点映射。
