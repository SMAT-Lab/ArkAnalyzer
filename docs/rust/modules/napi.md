# `arkanalyzer-napi`

路径：`rust/crates/arkanalyzer-napi/src/`。

Node 适配器。参数、锁、调用、结果转换。不承载分析。`Native*` 类型只出现在 `src/native/binding.d.ts` 里，TS 公共类手写包装。仓库根上接到 `.node` 的两处是 [src/native](#src-native) 和 [packages/arkanalyzer-native](#native-package)。

目标是只依赖 `arkanalyzer`。当前 `api/scene.rs`、`convert/source.rs` 仍直接引用 `arkanalyzer_core`，见 [architecture/README.md](../architecture/README.md)。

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

TS 侧 `src/native/handles.ts` 的 `HandleStore` 用 `Map` 按 `kind:id` 复用 wrapper。公共 `Scene` 不走这张表，见 [src/native](#src-native)。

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

协议见 [napi-protocol.md](../architecture/napi-protocol.md)。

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

字段说明见 [napi-protocol.md](../architecture/napi-protocol.md)。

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

查找顺序、ABI 核对和两条调用路径见 [src/native](#src-native)。平台包 `index.js` 的加载规则见 [packages/arkanalyzer-native](#native-package)。

### 14.2 测试

| 入口 | 做什么 |
|---|---|
| `cargo xtask native-smoke` | `cargo build -p arkanalyzer-napi`，再跑 `script/native/smoke.js`。Node 可用 `ARKANALYZER_NODE` 指定 |
| `script/native/smoke.js` | 同步和异步构建、文件与类查询、方法签名、CFG、IR、诊断 |
| `tests/unit/native` | TS 与 native 的文件、类、文本 IR 对拍。addon 缺失时跳过 |
| `.github/workflows/native-ci.yml` | 五平台矩阵：linux x64、linux arm64、darwin arm64、darwin x64、win32 x64 |

CI 的 `build-addon` 在每个 runner 上 `cargo build -p arkanalyzer-napi --release`，再跑 `build.js` 和 `smoke.js`，把 `bin/*.node` 上传为 `arkanalyzer-native-<platform>-<arch>`。`npm-tests` 在 Ubuntu 上编 debug 版，然后 `tsc` 和 `vitest`（排除 `tests/unit/cppCore`）。

公共 `Scene` 的切换见 [切换 TypeScript 与 native](#ts-native-switch)。指定某个 `.node` 用 `ARKANALYZER_NATIVE_PATH`。

### 14.3 测评方案

`tests/unit` 不用改测试代码。`Scene.buildSceneFromProjectDir` 读 `ARKANALYZER_NATIVE_MODE`：不是 `off` 就先加载 `.node` 走 napi，失败再退回 TypeScript。取值优先级、哪些 API 会跟着切、哪些仍走 TypeScript，见 [切换 TypeScript 与 native](#ts-native-switch)。`tests/unit/cppCore` 不参加这套测评。命令说明见 [local-checks.md](../development/local-checks.md)。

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

凭证是仓库 Secret `NPM_TOKEN`。主包 `package.json` 用 `optionalDependencies` 固定 `arkanalyzer-native@0.1.0-beta.3`。目录设计稿曾要求它成为主包的普通依赖；当前发布关系就是这条 optionalDependency。包内各文件的运行时职责见 [packages/arkanalyzer-native](#native-package)。Rust crate 的发布顺序见 [release.md](../development/release.md)，`.node` 排在三个 crate 之后、npm 主包之前。

<a id="src-native"></a>

## 15. src/native

路径：仓库根 `src/native/`。不从 `src/index.ts` 导出。

这里是 TypeScript 接到 `.node` 的全部代码。分析在 Rust 里完成。本目录负责找到二进制、核对 ABI、把 napi 错误收成带 `code` 的异常，并把 native 结果变成现有的 `Scene` / `ArkFile`，或变成给单测和 smoke 用的 `NativeSceneFacade`。

有两条入口，共用同一个加载器。

公共 `Scene` 仍是 `src/Scene.ts` 的主干实现，文件本身不改。`src/native/scene-hook.ts` 在加载后替换 `Scene.prototype` 上的 `buildSceneFromProjectDir`、`inferTypes` 和 `dispose`：native 构建成功则直接返回，失败或 `off` 再调用原来的 TypeScript 方法。模式判断、回退、告警和会话都在 `src/native/scene-session.ts`。失败原因用 `getNativeFallbackReason(scene)` 读取。vitest 的 `setupFiles` 在测试文件完成导入后再安装 hook，避免提前拉起 `Scene` 破坏 `index.ts` 的循环导出。现有 TS 单测不用改就能跑 native。CLI 入口也会加载这个 hook。

直接门面走 `index.ts` 的 `createNativeScene()`。它加载 addon，`new NativeScene()`，再包成 `NativeSceneFacade`。`tests/unit/native` 和 `script/native/smoke.js` 用这条，不经过 `Scene` 的模式开关。addon 缺失时调用方看到 `NativeLoadError`。

### 15.1 特性

| 文件 | 作用 |
|---|---|
| `protocol.ts` | ABI 常量、错误码、运行开关。`NATIVE_API_VERSION = 1` |
| `loader.ts` | 解析 `.node` 路径、进程内缓存、加载后核对 ABI |
| `binding.d.ts` | addon 的 TypeScript 形状：`NativeScene`、`NativeFile` 等接口和 DTO。仓库内 `require` 的结果按这里标注 |
| `errors.ts` | `NativeLoadError` 表示加载失败；`ArkNativeError` 表示调用失败。`callNative` 把抛出的异常收成后者 |
| `handles.ts` | `HandleStore`：`Map`，键是 `` `${kind}:${id}` ``，同一 handle 返回同一个 wrapper |
| `convert.ts` | `NativeSceneFacade`。JSON 快照在这里 `JSON.parse`；二进制快照原样返回 `Uint8Array` |
| `arkb.ts` | 把 `*Binary` 返回的字节解成与 JSON 快照相同的对象 |
| `scene-proxy.ts` | 调 `NativeScene.buildSceneFromProjectDir`，再建成现有的 `ArkFile` / `ArkClass` / `ArkMethod` |
| `scene-session.ts` | 按 `Scene` 实例保存 native 会话、模式切换、失败回退和 `inferTypes` 接手 |
| `scene-hook.ts` | 在不改 `Scene.ts` 的前提下，把公共 `Scene` 的构建和推导接到 native 会话 |
| `index.ts` | 上面这些导出，以及 `createNativeScene` / `createNativeSceneIfEnabled` |

`binding.d.ts` 比 npm 包的 `index.d.ts` 宽。快照、PTA、模块、编辑都在这份仓库内声明里。npm 包那份声明见 [第 16 节](#native-package)。

`HandleKind` 与 Rust `kind` 对齐：`FILE=1`、`CLASS=2`、`METHOD=3`、`FIELD=4`、`NAMESPACE=5`、`STMT=6`、`VALUE=7`、`TYPE=8`、`BLOCK=9`。`Handle` 只有 `kind` 和 `id`，键里没有 scene id。一张 `HandleStore` 服务一个调用方；公共 `Scene` 不使用它，对象身份就是建出来的 `Ark*` 实例。

### 15.2 架构

加载在 `loadNativeAddon`，结果缓存在模块级变量里。`resetNativeAddonCache()` 清掉缓存。`ARKANALYZER_NATIVE_PATH` 有值时只认这个路径，文件不存在就抛 `NativeLoadError`（`ARK_E_IO`），不再做后面的查找。未设置时先 `require.resolve('arkanalyzer-native')`，解析到的是包的 `index.js`。再按目录和文件名搜索，命中即停：

| 顺序 | 目录 |
|---|---|
| 1 | `packages/arkanalyzer-native/bin` |
| 2 | `node_modules/arkanalyzer-native/bin` |
| 3 | `packages/arkanalyzer-native` |
| 4 | `native` |
| 5 | `rust/target/release` |
| 6 | `rust/target/debug` |

每个目录里依次找 `arkanalyzer-${platform}-${arch}.node`、`arkanalyzer.${platform}-${arch}.node`、`libarkanalyzer_napi.node`、`arkanalyzer.node`。`require` 失败是 `ARK_E_INTERNAL`。加载后读 `nativeApiVersion()`，必须等于 `NATIVE_API_VERSION`，再调用 `assertNativeApiVersion`。版本不一致是 `ARK_E_VERSION_MISMATCH`，不写入缓存。

`callNative` 看异常消息。已经是 `ArkNativeError` 就原样抛出。消息以 `ARK_E_` 开头并且含 `": "` 时，冒号前是 `code`、后面是正文。其余收成 `ARK_E_INTERNAL`。

运行开关都在 `protocol.ts`，Rust 不读这些环境变量。

| 条件 | `nativeMode()` |
|---|---|
| `ARKANALYZER_LEGACY_TS=1` | `off`，优先于其它开关 |
| `ARKANALYZER_NATIVE_MODE` 为 `off` / `auto` / `on` | 该值 |
| 未设置 mode，且 `ARKANALYZER_NATIVE=1` | `on` |
| 都未设置 | `auto` |

`protocol.nativeCoreEnabled()` 为真表示 mode 不是 `off`。`createNativeSceneIfEnabled` 用它：mode 为 `off` 返回 `undefined`；`auto` 下加载失败也返回 `undefined`；`on` 下加载失败向外抛。

`scene-proxy.ts` 里另有一个同名的 `nativeCoreEnabled`。它为真的条件是未设置 `ARKANALYZER_LEGACY_TS=1`，且 `ARKANALYZER_NATIVE=1`。`Scene.buildSceneFromProjectDir` 不调用这个函数，它读的是 `protocol.nativeMode()`。

公共构建在 `buildSceneFromNative`：

```text
loadNativeAddon → new NativeScene
  → buildSceneFromProjectDir(projectDir, ohosSdkHome, sdks, optionsJson)
  → SDK 文件建成 ArkFile，交给 SdkUtils
  → 项目文件建成 ArkFile，用 getFileJson 灌方法体，用 getFileStmtPositions 填位置
  → ohos-typescript 检查源码是否有语法错误，有则记入 unhandled
  → 按相对 import 排文件顺序
  → 连接继承，给带 build() 的组件类挂 ViewTree
```

`optionsJson` 带上 `sdkGlobalFolders`、`enableJSDoc`、`enableLeadingComments`、`enableTrailingComments`，以及 `blockOrder: true`。SDK 列表来自 `SceneConfig`。文件类是本文件私有的 `NativeArkFile`：源码来自 `getCode()`，`getAST()` 仍用 `ohos-typescript` 按源码懒解析，不用 Rust AST 冒充 `ts.SourceFile`。方法体走现有的 JSON 反序列化（`save/json/JsonDeserialization`）。`TypeDto.kind` 在这里映回 `AnyType`、`ClassType` 等现有类型和签名表。

hook 后的 `Scene.inferTypes` 向 `scene-session` 询问当前实例是否仍持有 native 会话。有会话时调用 native 的 `inferTypes`，然后 `refreshMirrorSignatures` 按文件 JSON 更新方法签名，`refreshHydratedBodies` 按同一份 JSON 和语句位置重灌方法体，并把无法按签名命中的 SDK 调用点改写到同名同参方法上。

`NativeSceneFacade` 是直接门面用的薄包装。构建、推导、查询、调用图、PTA、ViewTree、模块驱逐和删除都转发到 `NativeScene`，异常经过 `callNative`。字符串快照在门面里 `JSON.parse`。`*Binary` 方法把字节交回调用方，由 `decodeArkb` 解码。

`decodeArkb` 要求前 4 字节是 `ARKB`（`0x41 0x52 0x4b 0x42`），第 5 字节版本为 1。其后是小端标记值：null、bool、i64、f64、带长度的 UTF-8、数组、对象。截断、magic 不对、版本不是 1、标记未知或末尾还有剩余字节，都抛 `ArkbDecodeError`。

### 15.3 关键接口

```typescript
function nativeMode(): 'off' | 'auto' | 'on';
function nativeCoreEnabled(): boolean; // protocol.ts：mode !== 'off'
function nativeStrictEnabled(): boolean; // ARKANALYZER_NATIVE_STRICT=1
function legacyTsForced(): boolean;

function loadNativeAddon(): NativeAddon;
function resetNativeAddonCache(): void;

function createNativeScene(): NativeSceneFacade;
function createNativeSceneIfEnabled(): NativeSceneFacade | undefined;
function nativeAddonAvailable(): boolean;

function callNative<T>(action: () => T): T;
function toArkNativeError(error: unknown): ArkNativeError;
function decodeArkb<T = unknown>(bytes: Uint8Array): T;

class HandleStore<W extends HandleOwner> {
    wrap(handle: Handle, factory: (handle: Handle) => W): W;
    get(handle: Handle): W | undefined;
    clear(): void;
}

function buildSceneFromNative(scene: Scene, projectName: string, projectDir: string, ohosSdkHome?: string, sdks?: Array<{ name: string; path: string; moduleName?: string }>, options?: { sdkGlobalFolders?: string[] }): NativeScene;
function refreshMirrorSignatures(scene: Scene, nativeScene: NativeScene): number;
function refreshHydratedBodies(scene: Scene, nativeScene: NativeScene): number;
```

`NativeSceneFacade` 上与测评、对拍直接相关的方法：`build`、`buildAsync`、`inferTypes`、`projectFiles`、`fileIr`、`sceneSnapshot`、`sceneSnapshotBinary`、`callGraphSnapshot`、`ptaSnapshot`、`viewTree`、`buildByModule`、`disposeModule`、`removeFile`。二进制快照还有 file / class / method / namespace / module / delta 和调用图的 `*Binary`。JSON 与二进制的字段约定在 [napi-protocol.md](../architecture/napi-protocol.md)。

<a id="ts-native-switch"></a>

### 15.4 切换 TypeScript 与 native

`ARKANALYZER_NATIVE_MODE` 只在 `src/native/protocol.ts` 的 `nativeMode()` 里读取。Rust、`loader.ts`、`scene-proxy.ts` 都不解析这个变量。每次调用都读当前的 `process.env`，导入模块时不缓存模式。

读到模式之后，真正用来分支的生产代码有两处：

| 调用点 | 做什么 |
|---|---|
| `src/native/scene-hook.ts` 替换后的 `Scene.prototype.buildSceneFromProjectDir` | 公共 API 的切换。单测通过 vitest setup 安装 hook 后，`import { Scene } from 'arkanalyzer'` 或 `src/Scene` 都走这里 |
| `src/native/index.ts` 的 `createNativeSceneIfEnabled` | `protocol.nativeCoreEnabled()` 为假时直接返回 `undefined`；为真时再按 `auto` / `on` 决定加载失败是吞掉还是抛出 |

`cargo xtask native-on` 不解释这个变量。它给 vitest 子进程写入 `ARKANALYZER_NATIVE_MODE=on`，以及 `ARKANALYZER_NATIVE_PATH`（默认 `/tmp/ark-native-test.node`）。单测 `tests/unit/native/protocol.test.ts` 和 `scene-fallback.test.ts` 会改这个环境变量来覆盖上面的分支。

优先级在 `nativeMode()` 里是固定的：

1. `ARKANALYZER_LEGACY_TS=1` 得到 `off`。此时 `ARKANALYZER_NATIVE_MODE=on` 和 `ARKANALYZER_NATIVE=1` 都不生效。
2. `ARKANALYZER_NATIVE_MODE` 的值恰好是 `off`、`auto` 或 `on` 时，用这个值。其它字符串忽略，继续往下看。
3. 未命中上一步，且 `ARKANALYZER_NATIVE=1`，得到 `on`。
4. 都没有，得到 `auto`。

`ARKANALYZER_NATIVE_STRICT` 不改变模式。它只在模式已经是 `on`、并且 native 构建抛错时，让 `Scene` 把异常抛出去。

`buildSceneFromProjectDir` 的结果：

| 模式 | native 构建成功 | 加载或构建抛错 |
|---|---|---|
| `off` | 不尝试加载。`getNativeFallbackReason(scene)` 保持 `undefined` | 同左，直接走 TypeScript |
| `auto` | 留下 `nativeScene`，fallback reason 为 `undefined` | 静默退回 TypeScript。reason 写成错误消息，不 `emitWarning` |
| `on` | 留下 `nativeScene` | `emitWarning` 后走 TypeScript，reason 写成错误消息 |
| `on` 且 `ARKANALYZER_NATIVE_STRICT=1` | 留下 `nativeScene` | 抛出原错误，不建 TypeScript Scene |

退回时会丢掉这次的 `nativeScene`，调用 `SignatureCanonicalizerRegistry.dispose()`，并清空 `builtFileOrder`，然后执行原来的 `buildBasicInfo` 和 `genArkFiles`。成功时 `Scene` 上的文件、类、方法已经是 `scene-proxy` 建好的对象；之后 `getFiles`、`getClasses` 等查询不再读环境变量。

同一条 `Scene` 上，环境变量还会再影响一次的是 `inferTypes`：`nativeScene` 还在就调用 native 的 `inferTypes`，接着 `refreshMirrorSignatures` 和 `refreshHydratedBodies`。构建已经退回 TypeScript 时，`inferTypes` 走 `InferenceManager`。`inferTypes` 本身不再读 `ARKANALYZER_NATIVE_MODE`。

下面这些入口不看这个变量：

- `Scene.buildSceneFromFiles` 始终是 TypeScript 构建。
- `createNativeScene()` 始终加载 addon 并返回 `NativeSceneFacade`。`tests/unit/native` 和 `script/native/smoke.js` 用它。对拍用的纯 TypeScript `Scene` 由用例自己设 `ARKANALYZER_LEGACY_TS=1`，这样同进程里的 `buildSceneFromProjectDir` 走 TypeScript，而 `createNativeScene()` 仍加载 `.node`。
- `scene-proxy.ts` 里同名的 `nativeCoreEnabled` 只看 `ARKANALYZER_NATIVE=1`，并且要求没有 `ARKANALYZER_LEGACY_TS=1`。`Scene` 不调用它。

本地切到 native，先让加载器能找到 `.node`（`ARKANALYZER_NATIVE_PATH`，或 `packages/arkanalyzer-native/bin` 里已有暂存文件），再设模式：

```bash
# 公共 Scene：能加载就用 native，失败退回 TypeScript，不告警
ARKANALYZER_NATIVE_MODE=auto npx vitest run tests/unit/native/scene-fallback.test.ts

# 公共 Scene：强制先走 native。失败告警并退回。用来看缺口
ARKANALYZER_NATIVE_PATH=/tmp/ark-native-test.node \
ARKANALYZER_NATIVE_MODE=on \
npx vitest run --exclude tests/unit/cppCore

# 同一条路径，失败即抛错，不退回
ARKANALYZER_NATIVE_MODE=on ARKANALYZER_NATIVE_STRICT=1 \
npx vitest run tests/unit/native/scene-fallback.test.ts

# 强制 TypeScript。同时设 MODE=on 也仍然走 TypeScript
ARKANALYZER_LEGACY_TS=1 ARKANALYZER_NATIVE_MODE=on \
npx vitest run tests/unit/native/scene-fallback.test.ts
```

`auto` 在 addon 缺失时也会得到一份完整的 TypeScript Scene，所以它不能用来判断 native 缺口。测缺口用 `on`，卡门禁用 `on` 加 `STRICT=1`。全量命令和 `cargo xtask native-on` 的 `--json` / `--baseline` 见 [14.3](#构建测试与发布)。

加载器有进程内缓存。同一次进程里换 `ARKANALYZER_NATIVE_PATH` 之前要调用 `resetNativeAddonCache()`，否则仍用上一次 `require` 的 addon。只改 `ARKANALYZER_NATIVE_MODE` 时，下一次 `buildSceneFromProjectDir` 会读到新值；`off` 不会去碰缓存里的 addon。

<a id="native-package"></a>

## 16. packages/arkanalyzer-native

路径：仓库根 `packages/arkanalyzer-native/`。npm 包名 `arkanalyzer-native`。

这个包只负责把 `arkanalyzer-napi` 的 cdylib 放成 Node 能 `require` 的文件。它没有分析代码，也没有 `Scene` 包装。主包把它列为 `optionalDependencies` 的 `0.1.0-beta.3`。未安装或当前平台没有二进制时，`src/native/loader.ts` 在 `auto` 下失败并退回 TypeScript；包自己的 `index.js` 在被直接 `require` 且找不到文件时抛 `ARK_E_IO`。

### 16.1 特性

| 文件 | 作用 |
|---|---|
| `package.json` | `main` 是 `index.js`，`types` 是 `index.d.ts`。`files` 只发布这三项和 `bin/`。`engines.node` 为 `>=18`。`os` 为 darwin / linux / win32，`cpu` 为 x64 / arm64 |
| `index.js` | 按当前 `process.platform` 和 `process.arch` 加载一个 `.node`，并把 addon 的导出原样交出 |
| `index.d.ts` | 发布给 `import 'arkanalyzer-native'` 的声明。当前是一份较短的 `NativeScene`：构建、推导、文件与类查询、文本 / JSON dump、诊断 |
| `script/build.js` | 在仓库里编译并拷贝 cdylib。`.npmignore` 排除 `script/`，发布包里没有它 |
| `bin/` | `arkanalyzer-<platform>-<arch>.node`。`bin/*.node` 被 gitignore，由构建或 CI 放进来 |

仓库里的调用方不读这份 `index.d.ts`。`src/native/binding.d.ts` 才是主包加载 addon 时用的类型。两份声明目前不一致：binding 含快照、PTA、模块和编辑，发布用的 `index.d.ts` 还停在查询和 dump。

一个包携带多个平台的 `.node`。`index.js` 在运行时按 `process.platform` 和 `process.arch` 选文件。CI 把五个平台的产物合并进同一个 `bin/` 再发布，见 [14.4](#构建测试与发布)。

### 16.2 架构

```text
require('arkanalyzer-native')
  → index.js
  → bin/arkanalyzer-${platform}-${arch}.node
  → addon.nativeApiVersion / addon.NativeScene
```

`src/native/loader.ts` 在未设置 `ARKANALYZER_NATIVE_PATH` 时，`require.resolve('arkanalyzer-native')` 会先落到这个 `index.js`，再由它加载 `bin/` 里的文件。设置了路径，或解析包名失败时，加载器改为直接搜索 `bin/` 和 `rust/target` 下的 `.node`，不再经过 `index.js`。

`index.js` 不做 ABI 检查。版本核对在加载器 `require` 成功之后。因此直接 `require('arkanalyzer-native')` 的脚本要自己调用 `nativeApiVersion()`。

`script/build.js` 的步骤：

1. 在 `rust/` 下执行 `cargo build -p arkanalyzer-napi`。`ARKANALYZER_PROFILE=release`（默认）带 `--release`，其它值编 debug。
2. `CARGO_TARGET_DIR` 默认 `rust/target`，`CARGO_HOME` 默认仓库根 `.cargo-home`。
3. 从 `target/<profile>/` 取当前平台的库：darwin 为 `libarkanalyzer_napi.dylib`，linux 为 `libarkanalyzer_napi.so`，win32 为 `arkanalyzer_napi.dll`。
4. 复制到 `bin/arkanalyzer-${platform}-${arch}.node`。

本地测评可以只跑这个脚本，让加载器从 `packages/arkanalyzer-native/bin` 找到文件，不必再设 `ARKANALYZER_NATIVE_PATH`。命令见 [14.3](#构建测试与发布)。

### 16.3 关键接口

`index.js` 的导出就是 addon 本身：

```javascript
module.exports = require(`bin/arkanalyzer-${platform}-${arch}.node`);
```

找不到该文件时抛出的 `Error` 带 `code = 'ARK_E_IO'`，消息里写明平台、期望路径和原始原因。

`index.d.ts` 当前导出：

```typescript
declare class NativeScene {
    constructor();
    buildSceneFromProjectDir(project: string, ohosSdkHome?: string | null): void;
    buildSceneFromProjectDirAsync(project: string, ohosSdkHome?: string | null): Promise<void>;
    buildSceneFromConfig(configPath: string): void;
    inferTypes(times?: number): void;
    readonly fileCount: number;
    projectFileNames(): string[];
    sdkFileNames(): string[];
    getFiles(): unknown[];
    getSdkFiles(): unknown[];
    getFileById(id: number): unknown | null;
    getFileByPath(path: string): unknown | null;
    getFileByName(name: string): unknown | null;
    getClasses(): unknown[];
    getNamespaces(): unknown[];
    getClassWithName(name: string): unknown | null;
    getNamespaceWithName(name: string): unknown | null;
    getMethodWithName(name: string): unknown | null;
    getType(typeId: number): TypeDto;
    dumpFileToIr(id: number): string;
    dumpProjectText(): string;
    dumpProjectJson(): string;
    takeDiagnostics(): DiagnosticDto[];
    clear(): void;
}

declare function nativeApiVersion(): number;
declare function assertNativeApiVersion(expected: number): void;
```

构建脚本没有单独的编程接口，入口是 `node packages/arkanalyzer-native/script/build.js`，或该包的 `npm run build`。
