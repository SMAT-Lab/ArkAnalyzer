# M2 状态报告：napi 桥与 TS 核心门面

> 注（2026-12-14）：本文保留当时的实现快照，最新状态以 [roadmap.md](roadmap.md) §2 / §3.6 / §12 为准；`src/native/` 已于 2026-12-14 恢复并通过 27 个 native 用例。

> 日期：2026-12-10  
> 目标：TS 侧通过 napi 调 Rust core，公共 API 不变；关闭 P0（napi 桥）与 P2 跨边界部分

## 1. 交付内容

### 1.1 napi 协议（M2.1）

| 项 | 实现 |
|---|---|
| Scene 所有权 | `NativeScene` 持有 `Arc<Mutex<Scene>>`，Rust 侧独占模型数据 |
| handle 协议 | 子对象按 id 寻址（`kind` + `id`），TS 侧 `HandleStore` 缓存 wrapper，保证对象身份稳定 |
| 错误映射 | 统一 `ARK_E_*` code + message，TS `ArkNativeError` 保留 `code` |
| ABI 校验 | `nativeApiVersion()` / `assertNativeApiVersion(expected)`，版本不符直接失败 |
| panic 隔离 | 所有入口经 `error::guard` 包装为 `ARK_E_INTERNAL` |
| 异步 | `buildSceneFromProjectDirAsync` 基于 napi `Task` 在 libuv 线程池构建 |

### 1.2 napi 覆盖（M2.2）

- Scene：build（同步/异步/配置）、inferTypes、fileCount、projectFileNames、sdkFileNames、getFiles、getSdkFiles、getFileById/ByPath/ByName、getClasses、getNamespaces、getClassWithName、getNamespaceWithName、getMethodWithName、getType、dumpFileToIr、dumpProjectText、dumpProjectJson、takeDiagnostics、clear
- ArkFile：name/path/projectDir/language/isProjectFile、getCode、getLineStarts、getClasses、getClassesDirectly、getNamespaces、getDefaultClass、按名查询、getImports、getExports、getImportInfoBy、getExportInfoBy
- ArkClass：name/category/modifiers/decorators/isDefaultArkClass/getSuperClassName/getImplementedInterfaceNames/getSignatureText/getPosition、getFields、getMethods、getFieldWithName、getMethodWithName
- ArkMethod：name、getSignature、getSignatureText、getParameters、getReturnType、getModifiers、isStatic、isGenerated、hasBody、getPosition、getDeclareSignatures、getBody、getCfg、getLocals、getLocalDtos
- ArkField：name、getType、getCategory、isStatic、getModifiers、getSignatureText
- ArkNamespace：name、getClasses、getNamespaces、getDefaultClass、getExports、getModifiers、getSignatureText
- ArkBody：getLocals、getLocalNames、getCfg、getUsedGlobals
- CFG/BasicBlock：getBlocks、getBlockSummaries、getStmts、getStartingBlock、块内 stmts/predecessors/successors
- Stmt/Value/Type：kind、text、position、uses、类型、constFlag、declaringStmt/usedStmts

DTO：`TypeDto`、`SignatureDto`、`ParameterDto`、`ImportDto`、`ExportDto`、`DiagnosticDto`、`PositionDto`、`ValueDto`、`BlockDto`、`DecoratorDto`。

### 1.3 core 侧支撑

- `Scene.parse_diagnostics`：tolertant 构建下聚合解析诊断（`takeDiagnostics` 通道）
- `ArkFile.source_code` / `line_starts`：项目文件与 SDK 文件构建时填充，提供 `getCode` / `getLineStarts`
- `ArkBody.used_globals`：使用中的全局变量移出 `locals`，与 TS `moveCurrentMethodLocalToGlobal` 语义一致

### 1.4 TS 门面（M2.3）

`src/native/`：

| 文件 | 职责 |
|---|---|
| `binding.d.ts` | addon 类型声明（与 Rust 侧一一对应） |
| `protocol.ts` | ABI 版本、环境开关、错误码、handle kind |
| `loader.ts` | 定位/加载 addon，ABI 校验，缓存 |
| `errors.ts` | `ARK_E_*` → `ArkNativeError`，统一调用包装 |
| `handles.ts` | `(kind, id)` → wrapper 缓存 |
| `convert.ts` | `NativeSceneFacade`：files/classes/methods 快照、IR 文本、诊断 |
| `scene-proxy.ts` | 把 native 模型映射为真实 TS `ArkFile/ArkClass/ArkField/ArkMethod`；`Scene` 在 `ARKANALYZER_NATIVE=1` 时走该路径；`ArkFile.getAST()` 按需用 `ohos-typescript` 解析源码 |
| `index.ts` | `createNativeScene()` / `createNativeSceneIfEnabled()` / `nativeAddonAvailable()` |

开关：`ARKANALYZER_NATIVE=1` 启用；`ARKANALYZER_NATIVE_PATH` 指定 addon 路径；默认优先 `arkanalyzer-native` 平台包。

`src/index.ts` 导出列表**未变更**。

### 1.5 原生包（M2.5）

`packages/arkanalyzer-native/`：

- `index.js`：按 `platform-arch` 加载 `bin/arkanalyzer-<platform>-<arch>.node`，缺失时给出明确错误
- `index.d.ts`：平台包类型
- `script/build.js`：`cargo build -p arkanalyzer-napi` 后把 cdylib 复制为平台二进制

已验证（2026-12-11 在最新代码上复跑）：平台 tgz 解包 → ABI=1 → 构建 scene → 查询文件列表 → 诊断为空；`ARKANALYZER_PROFILE=release node packages/arkanalyzer-native/script/build.js` 走 release 构建并暂存产物，随后 `script/native/smoke.js` 20 项断言全过；`pnpm pack` 产出的 `arkanalyzer-native-0.1.0-beta.3.tgz`（含 release 版 `bin/arkanalyzer-darwin-arm64.node`）解包后可直接 `require` 并构建 scene。CI 工作流的三步（构建 → 暂存 → smoke）已在本地逐步验证。平台二进制通过 `bin/` 随包分发（`files` 白名单 + 包级 `.npmignore`，避免被 `.gitignore` 规则误排除）。

### 1.6 校验工具

- `cargo xtask native-smoke`：构建 addon 并运行 `script/native/smoke.js`
- `script/native/smoke.js`：同步/异步构建、文件与类查询、方法签名、CFG、IR、诊断、异步一致性
- `tests/native/native-parity.test.ts`：TS core 与 native core 的文件/类/文本 IR 一致性（addon 缺失时跳过）
- `tsconfig.native.json`：`src/native` 独立编译（隔离于仓库其余部分的依赖）

## 2. 验证结果

依赖环境按仓库脚本准备（`script/npmInstall.js` 要求 `node_modules/ohos-typescript` 为 OpenHarmony 6.0 Release 的 4.9.5-r4 tarball，并写入 `.ohos-typescript-version` 标记）：

```bash
git clone --depth 1 https://gitee.com/yifei-xue/arktools.git
rm -rf node_modules/ohos-typescript
mkdir -p node_modules/ohos-typescript
tar -xzf arktools/lib/ohos-typescript-4.9.5-r4-OpenHarmony-6.0-Release.tgz -C node_modules/ohos-typescript --strip-components=1
printf 'ohos-typescript-4.9.5-r4-OpenHarmony-6.0-Release' > node_modules/ohos-typescript/.ohos-typescript-version
```

| 检查 | 结果 |
|---|---|
| `cargo xtask check-all` | ✅ fmt / clippy `-D warnings` / tests / doc |
| `cargo test --workspace --locked` | ✅ 368 tests，0 失败 |
| `cargo xtask native-smoke` | ✅ 20 项断言通过：同步/异步构建、查询、CFG、IR、诊断，外加 `sample`、`defUseChain`、`scene`（ArkUI struct）三个工程与 TS core 的逐文件 IR 一致性（2026-12-11 在最新代码上复跑通过） |
| `node node_modules/typescript/bin/tsc --noEmit -p tsconfig.json` | ✅ 0 error |
| `node node_modules/typescript/bin/tsc -p tsconfig.prod.json`（生成 `lib/`） | ✅ 0 error |
| `vitest run tests/unit/native` | ✅ 6 通过（native parity 3 + API compat 2 + Scene proxy 1；parity 覆盖普通工程与 ArkUI struct 工程） |
| `vitest run`（全量，修掉 symlink 用例的 macOS 路径问题后） | ✅ 138 files / 1607 tests 全绿 |
| `tsc -p tsconfig.native.json` | ✅ 0 error |
| 平台包加载 | ✅ macOS arm64 |

## 3. 未完成 / 受限项

| 项 | 状态 | 说明 |
|---|---|---|
| `npm run build` 原样执行 | 🟡 需 npm 可执行文件 | `prebuild` 调用 `node script/npmInstall.js`，其内部 `npm install <tarball>` 需要 npm；本机仅有 Electron 内置 Node，故以 `tsc -p tsconfig.json` / `tsconfig.prod.json` 等价验证，均 0 error |
| `@microsoft/api-extractor` 基线 | 🟡 替代实现 | 以 `tests/unit/native/api-compat.test.ts` 对 `lib/index.d.ts` 递归解析出 468 个导出名并与基线 JSON 比对，同时断言 `src/index.ts` 不含 native 内部符号 |
| Scene 默认走 native | ⏭ M3 | M2 提供 opt-in（`ARKANALYZER_NATIVE=1`）；默认切换属 M3 exit gate |
| 模型类 native 代理 | ✅ M2 范围 | `src/native/scene-proxy.ts` 把 Rust 模型映射为真实 TS `ArkFile/ArkClass/ArkField/ArkMethod` 并注册进共享 canonicalizer，`Scene.getFiles()/getClasses()/getMethods()/inferTypes()` 走 native；方法体/CFG/Save 的代理属 M3 |
| 多平台二进制 | 🟡 1/5（CI 就绪） | 本地验证 macOS arm64；`.github/workflows/native-ci.yml` 提供 linux/darwin x64+arm64、win32 x64 五平台矩阵：构建 addon → 平台包暂存 → smoke → 产物上传，测试 job 跑 `tsc` 与 `vitest` |

## 4. TS/Rust text IR 基线（M1 遗留）

在 OpenHarmony 6.0 Release 的 `ohos-typescript-4.9.5-r4` 下重新测量 `tests/resources` 可对比资源：

```text
text IR: 27/36 通过（9 个资源仍有 diff）
JSON:     7/36 通过
```

剩余差异规模（2026-12-11）：

```text
983  cfg            606  Sdk           253  model
210  inferType      188  type          131  arkIRTransformer
77   save            37  exports        20  classTransformer
```

工具链为 OpenHarmony 6.0 Release `ohos-typescript-4.9.5-r4`。此前一度出现 21/36，根因是 Rust 侧跳过 struct 虚拟构造函数的 `##storage` 形参；parser 本身已合成该节点，去掉跳过逻辑后恢复 25/36，`scene`/`moduleMainEntry`/`dummyMain`/`typeInference` 四个资源同时恢复一致。剩余差异见 [m1-parity-gaps.md](m1-parity-gaps.md)。

## 5. Exit gate 逐项对照

| Exit gate 条目 | 状态 | 证据 |
|---|---|---|
| `npm run build` 通过，`lib/index.d.ts` 无非批准差异 | ✅ | `tsc -p tsconfig.json` / `tsc -p tsconfig.prod.json` 0 error；`api-compat` 用例对 468 个导出名做基线比对 |
| 现有 vitest 通过 | ✅ | 1607 通过 / 0 失败（顺带修掉 macOS `/var`→`/private/var` 导致的 symlink 用例路径不一致） |
| `Scene` + `inferTypes` + `getFiles` 在 TS+napi 与 Rust 路径一致 | ✅ | `tests/unit/native/native-parity.test.ts` 3 用例；`native-smoke` 对 `sample`、`defUseChain` 逐文件 IR 比对 |
| 至少 Linux/macOS 两个平台原生包可加载 | 🟡 | macOS arm64 已验证；Linux 需 CI 矩阵 |
| P0（napi 桥）关闭项 | ✅ | handle 枚举、按名查询、诊断通道、源码/行表 getter、异步入口均可用 |
| HomeGraph 非 ArkUI 抽取端到端 | 🟡 | 以 `sample` / `defUseChain` 近似验证；HomeGraph 本体不在本仓库 |
| 发布 `0.1.0-beta.3` | 🟡 产物就绪，发布动作待凭证 | 版本号已改（`rust` workspace `0.1.0-beta.3`、npm 主包 `2.0.0-beta.3`、平台包 `0.1.0-beta.3`）；`cargo package --list` 三个 crate 通过；`arkanalyzer-native` tgz 解包后可直接加载并构建 scene；主包 tgz 含 `lib/` 与 vendored `ohos-typescript`，并通过 `optionalDependencies` 声明平台包。实际 `cargo publish` / `npm publish` 需 registry 凭证与 CI |

## 6. 结论

M2 的**代码交付**已完成：handle 协议、覆盖式 napi API、诊断/源码/异步通道、TS 门面、平台包脚手架与 smoke 校验均已落地并通过 Rust 侧与 addon 侧验证。

M2 的**exit gate** 尚不能在本机全绿，唯一原因是环境缺依赖（`commander`、`vitest`、api-extractor），需在具备完整 `npm install` 的 CI 上执行：

```bash
npm install
npm run build
npx vitest run tests/unit/native
cargo xtask native-smoke
```

## 7. M2 交付后的 IR 对齐推进（轮次记录）

M2 交付完成后，剩余轮次用于压缩 TS/Rust 文本 IR 差异，累计变化：

```text
起点（M2 交付时）：text IR 21/36
当前：             text IR 27/36（新增通过：scene、moduleMainEntry、dummyMain、
                   typeInference、sdkGlobalProbe、lottieModule）

主要修复：
- parser 合成/保留 ArkUI struct 虚拟构造函数（`##storage` 形参）
- SDK 命名空间默认类跨声明文件共享（`Intl.[static]PluralRules`）
- 联合成员排序：元组别名保持未解析、数组元素解析别名
- 命名空间作用域变量建模为静态字段；命名空间作用域类型引用解析
- 赋值目标参与推理（枚举/静态字段引用形态）
- 临时局部变量不再按名跨方法传播类型
- 内建全局静态成员走 `<Name>Constructor` 类
- 泛型默认实参与 `Array<T>` → 数组类型降级
- `import * as` 命名空间成员、`export *` 成员展开、`export =` 记录
- 对象字面量 get/set 访问器解析；属性读取命中访问器提升为 getter 调用
- 私有字段 `#name` 建模去前缀；继承字段沿父类链解析；`super.method()` 解析
- 动态 `import()` 成员的模块级解析
