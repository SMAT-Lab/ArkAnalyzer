# `arkanalyzer-napi`

路径：`rust/crates/arkanalyzer-napi/src/`。

Node 适配器。参数、锁、调用、结果转换。不承载分析。`Native*` 类型只出现在生成的 binding 里，TS 公共类手写包装。

目标是只依赖 `arkanalyzer`。当前 `api/scene.rs`、`convert/source.rs` 仍直接引用 `arkanalyzer_core`，见 [architecture.md](../architecture.md)。

crate 根导出：

```rust
pub const NATIVE_API_VERSION: u32 = 1;
pub fn native_api_version() -> u32;
pub fn assert_native_api_version(expected: u32) -> napi::Result<()>; // JS 名 assertNativeApiVersion
```

<a id="handles"></a>

## 1. handles

路径：`handles.rs`。`shared.rs` 提供加锁和按 scene id 取 `Scene`。

### 1.1 特性

子对象不复制数据。文件、类、方法、字段、命名空间、语句、值、类型、块都是 `(scene, kind, id)`。`NativeScene` 持有 `Arc<Mutex<Scene>>`。Scene dispose 之后 handle 失效，方法返回明确错误。每个 worker 使用自己的 Scene。

TS 侧 `src/native/handles.ts` 用 `WeakRef` 保证同一个 handle 得到同一个 wrapper。

### 1.2 架构

```text
kind::FILE=1 CLASS=2 METHOD=3 FIELD=4 NAMESPACE=5
     STMT=6 VALUE=7 TYPE=8 BLOCK=9
HandleDto { scene, kind, id, message }
  → shared 加锁
  → Scene 上按 id 读取
```

### 1.3 关键接口

```rust
pub struct HandleDto { pub scene: u32, pub kind: u32, pub id: i32, pub message: String }
pub fn kind_name(kind: u32) -> &'static str;
```

协议见 [napi-protocol.md](../napi-protocol.md)。

<a id="error"></a>

## 2. error

路径：`error.rs`。

### 2.1 特性

把 [core 的 ArkError](core.md#error) 收成带稳定 `code` 的 `napi::Error`。入口捕获 panic，不让 panic 越过 FFI。ABI 不一致用 `ARK_E_VERSION_MISMATCH`。

运行开关 `ARKANALYZER_NATIVE_MODE`、`ARKANALYZER_LEGACY_TS`、`ARKANALYZER_NATIVE_STRICT` 在 TS 的 `src/native/protocol.ts`，不在这个文件解析。

### 2.2 架构

`coded_error(code, message)` 是唯一构造点。各 `api` 文件把 `ArkError` 变体映射到下面的 code，不在 JS 侧再分类。

### 2.3 关键接口

```rust
pub const CODE_NOT_FOUND: &str = "ARK_E_NOT_FOUND";
pub const CODE_LOCK_POISONED: &str = "ARK_E_LOCK_POISONED";
pub const CODE_PARSE: &str = "ARK_E_PARSE";
pub const CODE_CONFIG: &str = "ARK_E_CONFIG";
pub const CODE_IO: &str = "ARK_E_IO";
pub const CODE_INTERNAL: &str = "ARK_E_INTERNAL";
pub const CODE_VERSION_MISMATCH: &str = "ARK_E_VERSION_MISMATCH";
pub fn coded_error(code: &str, message: impl Into<String>) -> napi::Error;
```

<a id="convert"></a>

## 3. convert

路径：`convert/`。

### 3.1 特性

小对象过边界时拷成 DTO。模型对象仍走 handle。类型过边界是 `type_id + kind`，TS 工厂再恢复成 `ClassType` 等。大结果（IR dump、列式快照、`ARKB`）不经过这些 DTO，由 [api-scene](#api-scene) 一次返回字符串或字节。

`source.rs` 目前直接引用 `arkanalyzer_core`。

### 3.2 架构

| 文件 | DTO |
|---|---|
| `position.rs` | 位置 |
| `signature.rs` | `SignatureDto` |
| `type.rs` | `TypeDto` |
| `source.rs` | `ImportDto`、`ExportDto`、`DiagnosticDto` |
| `metadata.rs` | 注释与 JSDoc |

### 3.3 关键接口

```rust
pub struct TypeDto;
pub struct PositionDto;
pub struct SignatureDto;
pub struct ParameterDto;
pub struct ImportDto;
pub struct ExportDto;
pub struct DiagnosticDto;

pub fn type_dto(scene: &Scene, type_id: u32) -> TypeDto;
pub fn diagnostics_dto(scene: &Scene) -> Vec<DiagnosticDto>;
```

<a id="api-scene"></a>

## 4. api-scene

路径：`api/scene.rs`。

### 4.1 特性

`NativeScene` 上的构建、推导、查询、快照、调用图、PTA、ViewTree、模块驱逐、统计和模型编辑。分析在 core 完成。一次返回整段结果的入口包括场景 / 文件 / 类 / 方法 / 命名空间 / 模块 / 调用图 / PTA 的 JSON 与 `ARKB`，以及增量快照。

此文件有直接调用 `arkanalyzer_core` 的地方（JSON IR、模块构建选项）。

### 4.2 架构

```text
JS NativeScene
  → Mutex<Scene>
  → 门面或 core 的一次调用
  → String 或 Buffer
BuildTask 只服务 buildSceneFromProjectDirAsync
```

字段说明见 [napi-protocol.md](../napi-protocol.md)。

### 4.3 关键接口

JS 名如下。Rust 方法是同名的 snake_case。

| JS | 作用 |
|---|---|
| `buildSceneFromProjectDir(project, ohosSdkHome?, sdks?, optionsJson?)` | 同步构建 |
| `buildSceneFromProjectDirAsync(project, ohosSdkHome?)` | `AsyncTask<BuildTask>` |
| `buildSceneFromConfig(configPath)` | 从 JSON 构建 |
| `buildSceneByModule(project, ohosSdkHome?, disposeModules?)` | 按模块构建，返回 `ModuleBuildStatsDto[]` |
| `inferTypes(times?)` | 类型推导 |
| `getSceneSnapshot` / `getSceneSnapshotBinary` | 列式快照，可按 file / class id 过滤 |
| `getSceneSnapshotDelta` / `getSceneSnapshotDeltaBinary` | 相对已知 id 的增量 |
| `getFileSnapshot` / `getClassSnapshot` / `getMethodSnapshot` / `getNamespaceSnapshot` / `getModuleSnapshot` | 及对应 `*Binary` |
| `buildCallGraph` / `getCallGraphSnapshot` / `buildCallGraphDot` | 调用图 |
| `pointerAnalysis` / `getPtaSnapshot` / `getPtaSnapshotBinary` | PTA |
| `buildViewTree` / `dumpViewTreeDot` | ViewTree |
| `removeFile` / `removeClass` / `removeMethod` / `removeField` | 返回是否存在 |
| `disposeModule` / `disposeAllModules` | 返回释放的文件数 |
| `getFileJson` / `dumpFileToIr` / `dumpFileToSource` / `dumpProjectText` / `dumpProjectJson` / `dumpProjectSource` | 整段输出 |

还有 `fileCount`、`projectFileNames`、`getFiles`、`getFileByPath`、`getClassWithName`、`getType`、`takeDiagnostics`、`setStatisticsEnabled`、`setCommentOptions`、`getStatisticsReport`、`clear`。

<a id="api-file"></a>

## 5. api-file

路径：`api/file.rs`。

### 5.1 特性

按 file id 读 `NativeFile`：类、命名空间、导入导出、源码与行表。默认类与项目文件的过滤跟 Scene 查询一致。不伪造 AST，`getAST()` 仍由 TS 用 `ohos-typescript` 懒解析。

### 5.2 架构

handle 加锁后读 `ArkFile`，子对象再包成新的 `Native*`。导入导出走 `convert` 的 DTO。

### 5.3 关键接口

`id`、`name`、`path`、`projectDir`、`language`、`isProjectFile`、`getCode`、`getLineStarts`、`getProjectName`、`getFileJsDoc`、`getClasses`、`getClassesDirectly`、`getDefaultClass`、`getNamespaces`、`getClassWithName`、`getNamespaceWithName`、`getMethodWithName`、`getImports`、`getExports`、`getImportInfoBy`、`getExportInfoBy`。

<a id="api-class"></a>

## 6. api-class

路径：`api/class.rs`。

### 6.1 特性

按 class id 读 `NativeClass`：字段、方法、继承、类别、装饰器、注释。装饰器以 DTO 返回。列式快照在 [api-scene](#api-scene) 的 `getClassSnapshot`，不在逐属性接口里拼。

### 6.2 架构

读 `ArkClass`，方法与字段再包 handle。装饰器是 `DecoratorDto`，不把类展开成 JS 对象树。

### 6.3 关键接口

`id`、`name`、`getFields`、`getMethods`、`getFieldWithName`、`getMethodWithName`、`getSuperClassName`、`getImplementedInterfaceNames`、`getCategory`、`getModifiers`、`getDecorators`、`getComments`、`getSignatureText`、`getPosition`、`isDefaultArkClass`。

<a id="api-method"></a>

## 7. api-method

路径：`api/method.rs`。

### 7.1 特性

按 method id 读 `NativeMethod`：签名、参数、局部变量、方法体、CFG、JSDoc。CFG 用方法上记下的 id 进 `Scene.cfgs`，不在 napi 里重建控制流。

### 7.2 架构

`getCfg` 返回 `NativeCfg`，其 id 等于 `ArkMethod::get_cfg_id`。参数走 `ParameterDto`。

### 7.3 关键接口

`id`、`name`、`getSignature`、`getSignatureText`、`getParameters`、`getReturnType`、`getBody`、`getCfg`、`getLocals`、`getLocalDtos`、`hasBody`、`isStatic`、`isGenerated`、`getModifiers`、`getJsDoc`、`getComments`、`getPosition`、`getDeclareSignatures`。

<a id="api-field"></a>

## 8. api-field

路径：`api/field.rs`。

### 8.1 特性

按 field id 读 `NativeField`：名字、类型、修饰符、类别、问号与叹号标记、装饰器、注释。初始化语句不在这里逐条展开，`getInitializerJson` 一次返回 JSON。

### 8.2 架构

类型走 `TypeDto`。初始化 JSON 调用 core 的 `field_initializer_json`。

### 8.3 关键接口

`id`、`name`、`getType`、`getCategory`、`isStatic`、`getModifiers`、`getSignatureText`、`getComments`、`getInitializerJson`。

<a id="api-namespace"></a>

## 9. api-namespace

路径：`api/namespace.rs`。

### 9.1 特性

按 namespace id 读 `NativeNamespace`：嵌套命名空间、直属类、导出、源码。列式快照是 `getNamespaceSnapshot`，在 [api-scene](#api-scene)。

### 9.2 架构

与 file / class 相同：加锁、按 id 读模型、子对象再包 handle。

### 9.3 关键接口

`id`、`name`、`getNamespaces`、`getClasses`、`getDefaultClass`、`getExports`、`getComments`、`getModifiers`、`getSignatureText`。

<a id="api-body"></a>

## 10. api-body

路径：`api/body.rs`。

### 10.1 特性

`NativeBody` 只暴露方法体上的 CFG id、局部变量和语句范围。语句文本与 JSON 不在这里逐条拼接，整文件 IR 走 Scene 的 dump。

### 10.2 架构

`ArkBody` 持有 CFG id 和 local 名到 value id 的表。napi 不复制 IR。

### 10.3 关键接口

`getLocals`、`getLocalNames`、`getCfg`、`getUsedGlobals`。整文件输出用 `dumpFileToIr` / `getFileJson`。

<a id="api-cfg"></a>

## 11. api-cfg

路径：`api/cfg.rs`。

### 11.1 特性

`NativeCfg` 与 `NativeBlock`。块 DTO 带 id、语句 id 和后继。起始块使用构建收尾留下的缓存。按语句反查块时，core 侧需要 `Cfg::rebuild_stmt_maps()`。

### 11.2 架构

```text
NativeCfg → Scene.cfgs[id]
NativeBlock → BasicBlock
BlockDto { id, stmts, successors }
```

### 11.3 关键接口

`NativeCfg`：`getBlocks`、`getBlockSummaries`、`getStmts`、`getStartingBlock`。`NativeBlock`：`getStmts`、`getPredecessors`、`getSuccessors`。块摘要是 `BlockDto`。

<a id="api-ir"></a>

## 12. api-ir

路径：`api/ir.rs`。

### 12.1 特性

`NativeStmt`、`NativeValue`、`NativeType` 按 id 读单条。整文件输出用 `getFileJson` 或 text dump，避免每条语句一次往返。`ValueDto` 是值的拷贝，不是 handle 上的第二份 arena。

### 12.2 架构

```rust
pub fn value_dto(...) -> ValueDto;
pub struct NativeStmt;
pub struct NativeValue;
pub struct NativeType;
pub struct ValueDto;
```

id 指回 `Scene.ir_arena`。

### 12.3 关键接口

`NativeStmt`：`getText`、`getPosition`、`getValues`。`NativeValue`：`getText`、`getName`、`getType`、`getTypeText`、`isLocal`、`isConstant`、`getDeclaringStmt`、`getUsedStmts`。`NativeType`：`getText`、`toDto`。

<a id="api-types"></a>

## 13. api-types

路径：`api/types.rs`。

### 13.1 特性

这个文件目前没有导出函数，只把模块树留在和 TS 类型类对齐的位置。按 type id 读类型发生在 `NativeScene.getType` 和 [api-ir](#api-ir) 的 `NativeType`。返回 kind 与 id，TS 工厂恢复成 `AnyType`、`ClassType` 等并按 handle 缓存，这样 `instanceof` 仍然成立。类型数据在 core 的 `Registry`。

### 13.2 架构

napi 不保存 `TypeData`。`getType` 读 `Scene::get_type`，再交给 `convert::type_dto`。DTO 定义在 `convert/type.rs`，不在这个文件。

### 13.3 关键接口

本文件无公开函数。调用面是 `NativeScene.getType(typeId) -> TypeDto`，以及 `NativeType.toDto`。`TypeDto` 带 `type_id` 与 `kind`。

<a id="构建测试与发布"></a>

## 14. 构建、测试与发布

`arkanalyzer-napi` 的 `crate-type` 是 `cdylib`。它不在 workspace 的 `default-members` 里，也不发布到 crates.io。`.node` 只随 npm 包 `arkanalyzer-native` 分发。当前版本 `0.1.0-beta.3`，要求 Node `>= 18`。

### 14.1 构建

本地一条命令只编译，不改名：

```bash
# rust/scripts/build-napi.sh
cargo build -p arkanalyzer-napi --release
```

暂存成 Node 能 `require` 的文件用 `packages/arkanalyzer-native/script/build.js`。它在 `rust/` 下执行 `cargo build -p arkanalyzer-napi`，再把 cdylib 复制到包内 `bin/`。

| 平台 | cargo 产物 | 暂存名 |
|---|---|---|
| darwin | `libarkanalyzer_napi.dylib` | `bin/arkanalyzer-darwin-<arch>.node` |
| linux | `libarkanalyzer_napi.so` | `bin/arkanalyzer-linux-<arch>.node` |
| win32 | `arkanalyzer_napi.dll` | `bin/arkanalyzer-win32-<arch>.node` |

`ARKANALYZER_PROFILE=release`（默认）走 `--release`；设成别的值则编 debug。`CARGO_TARGET_DIR` 默认 `rust/target`，`CARGO_HOME` 默认仓库根的 `.cargo-home`。

`src/native/loader.ts` 按这个顺序找文件：`ARKANALYZER_NATIVE_PATH`、`require.resolve('arkanalyzer-native')`、仓库里的 `packages/arkanalyzer-native/bin`、`node_modules/arkanalyzer-native/bin`、`rust/target/release`、`rust/target/debug`。加载后核对 `nativeApiVersion()` 与 `assertNativeApiVersion`，当前 ABI 是 1。对不上就失败，避免主包和平台包各跑各的。

平台包自己的 `index.js` 只认 `bin/arkanalyzer-${platform}-${arch}.node`。没有对应文件时抛 `ARK_E_IO`。

### 14.2 测试

| 入口 | 做什么 |
|---|---|
| `cargo xtask native-smoke` | `cargo build -p arkanalyzer-napi`，再跑 `script/native/smoke.js`。Node 可用 `ARKANALYZER_NODE` 指定 |
| `script/native/smoke.js` | 同步和异步构建、文件与类查询、方法签名、CFG、IR、诊断 |
| `tests/unit/native` | TS 与 native 的文件、类、文本 IR 对拍。addon 缺失时跳过 |
| `.github/workflows/native-ci.yml` | 五平台矩阵：linux x64、linux arm64、darwin arm64、darwin x64、win32 x64 |

CI 的 `build-addon` 在每个 runner 上 `cargo build -p arkanalyzer-napi --release`，再跑 `build.js` 和 `smoke.js`，把 `bin/*.node` 上传为 `arkanalyzer-native-<platform>-<arch>`。`npm-tests` 在 Ubuntu 上编 debug 版，然后 `tsc` 和 `vitest`（排除 `tests/unit/cppCore`）。

启用 TS 门面走 `ARKANALYZER_NATIVE=1`。指定某个 `.node` 用 `ARKANALYZER_NATIVE_PATH`。

### 14.3 测评方案

`tests/unit` 不用改测试代码。`Scene.buildSceneFromProjectDir` 读 `ARKANALYZER_NATIVE_MODE`：不是 `off` 就先加载 `.node` 走 napi，失败再退回 TypeScript。`tests/unit/cppCore` 不参加这套测评。缺口分类见 [m3-native-gaps.md](../m3-native-gaps.md)，命令说明见 [local-checks.md](../local-checks.md)。

先编 debug addon，再强制整套单测走 native。darwin 拷 `libarkanalyzer_napi.dylib`，linux 拷 `libarkanalyzer_napi.so`，win32 拷 `arkanalyzer_napi.dll`。

```bash
cd rust && cargo build -p arkanalyzer-napi
cp target/debug/libarkanalyzer_napi.dylib /tmp/ark-native-test.node

ARKANALYZER_NATIVE_PATH=/tmp/ark-native-test.node \
ARKANALYZER_NATIVE_MODE=on \
npx vitest run --exclude tests/unit/cppCore
```

不想手拷时，用 `node packages/arkanalyzer-native/script/build.js` 把二进制放进 `packages/arkanalyzer-native/bin/`，加载器能自己找到，此时可以不设 `ARKANALYZER_NATIVE_PATH`。

只跑一组文件：

```bash
cargo xtask native-on --filter tests/unit/cg/rta
```

`native-on` 自己设置 `ARKANALYZER_NATIVE_MODE=on`，默认加载 `/tmp/ark-native-test.node`，并排除 `tests/unit/cppCore`。它不编译 addon。加 `--json <path>` 写出失败数与 `failures` 列表；加 `--baseline <json>` 时，失败数比基线多就退出非 0。

| `ARKANALYZER_NATIVE_MODE` | 测评时的行为 |
|---|---|
| `auto`（默认） | 能加载 `.node` 就用 napi，失败则静默退回 TypeScript。不能用来判断缺口 |
| `on` | 先试 napi。失败打警告再退回。加上 `ARKANALYZER_NATIVE_STRICT=1` 则直接抛错，用来卡门禁 |
| `off` | 纯 TypeScript。`ARKANALYZER_LEGACY_TS=1` 也等价于 `off`，且优先于其它开关 |

未设置 mode 时，`ARKANALYZER_NATIVE=1` 等价于 `on`。

`tests/unit/native` 是另一条路径：用例直接 `createNativeScene()`，不经过 `Scene` 的模式开关。addon 缺失时整组跳过。

```bash
ARKANALYZER_NATIVE_PATH=/tmp/ark-native-test.node npm run test:native
```

这组里需要对照纯 TS 结果时，由用例自己设 `ARKANALYZER_LEGACY_TS=1`，不要和上面的 `on` 全量套件混在同一次进程里。

### 14.4 发布

不进 crates.io。npm 包名 `arkanalyzer-native`，`files` 只含 `index.js`、`index.d.ts`、`bin/`。`os` 声明 darwin / linux / win32，`cpu` 声明 x64 / arm64。CI 实际打出的是上面五个组合，没有 win32-arm64。

打 tag `native-v*` 时，`publish-native-package` 等五平台构建和 `npm-tests` 都过，把各 artifact 合并进 `packages/arkanalyzer-native/bin`，然后：

```bash
npm publish packages/arkanalyzer-native --access public --provenance
```

凭证是仓库 Secret `NPM_TOKEN`。主包 `package.json` 用 `optionalDependencies` 固定 `arkanalyzer-native@0.1.0-beta.3`。目录设计稿曾要求它成为主包的普通依赖；当前发布关系就是这条 optionalDependency。Rust crate 的发布顺序见 [release.md](../release.md)，`.node` 排在三个 crate 之后、npm 主包之前。
