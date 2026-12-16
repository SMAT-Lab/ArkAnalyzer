# ArkAnalyzer Rust 目录结构设计

> 目标：ArkAnalyzer 对外发布一个统一的 Rust lib，同时保持 TypeScript 对外 API 基本不变；TS 内部实现通过 napi 调用 Rust。
>
> 状态：设计稿，2026-12-09。本文描述目标结构，不代表当前 `rust/` 已全部迁移完成。

一层与二层总图见 [architecture.md](architecture.md)。crate 内部模块见 [modules/README.md](modules/README.md)，每个 crate 一篇。本文从 TS 侧目录写起。

## 1. Rust workspace 目录

workspace 根、`crates/` 下各 crate、`internal/` 与 `scripts/` 已写入 [architecture.md](architecture.md) 第 2 节。下面不再重复这棵一层目录树。

原「Rust workspace 目录」一节中展开到源文件的部分，按模块拆到 `modules/`。workspace 的 `Cargo.toml` 约定也在该节。

## 2. TS 侧目录

公共 API 的文件路径尽量不动，只把实现换成 native 代理：

```text
src/
├── index.ts                         # ★ 对外导出列表保持原样
├── Scene.ts                         # 变薄：持有 NativeScene，转发调用
├── Config.ts
│
├── native/                          # 新增，内部实现，不导出
│   ├── index.ts                     # 加载 .node，统一导出 Native API
│   ├── loader.ts                    # 平台包解析 / 本地开发 fallback
│   ├── binding.d.ts                 # napi 生成，内部类型
│   ├── protocol.ts                  # NATIVE_API_VERSION 校验
│   ├── handles.ts                   # handle -> TS wrapper 缓存
│   ├── convert.ts                   # DTO / Map / null / 数组转换
│   └── errors.ts                    # ArkError -> TS Error
│
├── core/
│   ├── base/                        # 原路径不变，内部改为 native 代理
│   ├── model/                       # 原路径不变，内部改为 native 代理
│   ├── graph/                       # 原路径不变
│   └── common/                      # 原路径不变；纯 TS 工具可保留
│
├── save/                            # 原路径不变，内部调用 native printer
│
├── callgraph/                       # 暂未迁移：保留 TS 实现
├── VFG/                             # 暂未迁移
├── pass/
├── transformer/
└── statistics/
```

配套的 npm 原生包：

```text
packages/
└── arkanalyzer-native/
    ├── package.json                 # @arkanalyzer/native
    ├── index.js                     # 平台 .node 加载
    ├── index.d.ts
    └── npm/
        ├── linux-x64/package.json
        ├── linux-arm64/package.json
        ├── darwin-arm64/package.json
        ├── darwin-x64/package.json
        └── win32-x64/package.json
```

可以复用现有 `packages/cxx-ast-parser` 的平台包/加载模式，但 `arkanalyzer-native` 必须是主包的依赖，而不是可选包。

## 3. napi 边界设计

### 3.1 手写 TS 门面，不直接导出 napi class

不要在 `src/index.ts` 里 `export` napi 生成的 `NativeScene`、`NativeArkFile`。napi 只生成内部 binding：

```text
src/native/binding.d.ts   # 内部
src/core/model/ArkFile.ts # 手写公共类，持有 native handle
```

这样能保留：

- 原有类名、继承关系、构造函数
- 方法重载、getter、JSDoc、`@deprecated`
- `instanceof ArkFile` / `instanceof ClassType`
- 用户已有的 `import { Scene, ArkFile } from 'arkanalyzer'`

### 3.2 handle 模型

Rust 侧：

- `NativeScene` 持有 `Arc<Mutex<Scene>>`。
- 子对象（File/Class/Method/Field/Stmt/Value/Type）不独立拥有数据，只持有 `Arc<Mutex<Scene>> + id`。
- handle 用 `(scene_id, kind, id)` 标识，不暴露裸指针。
- Scene dispose 后 handle 失效；所有方法返回明确错误。

TS 侧：

- `src/native/handles.ts` 维护 `Map<HandleKey, WeakRef<Wrapper>>`。
- 同一个 handle 多次返回时复用同一个 TS wrapper，保证 `===` 和 `Map` key 语义。
- `Scene.dispose()` 显式释放；`FinalizationRegistry` 作为兜底。

### 3.3 DTO 与 handle 的取舍

| 数据 | 方式 |
|---|---|
| Position、Modifier、简单结构 | DTO 拷贝 |
| Signature（小对象） | DTO 或按 key 缓存 |
| Type | `type_id + kind` handle，TS 工厂恢复成 `AnyType`/`ClassType` 等 |
| File/Class/Method/Field/Body/CFG/Stmt/Value | handle |
| 数组查询结果 | `Vec<Handle>`，TS 包装 |
| dump 结果 | 大字符串/字节，直接返回，避免逐节点跨边界 |

原则：**热路径批量过边界，不要每个 Stmt 都调一次 napi**。例如 `dumpFileToIr`、`getClasses` 一次返回完整结果。

### 3.4 错误与 panic

- Rust 门面统一 `Result<T, ArkError>`。
- napi 入口统一 `catch_unwind`，把 panic 转成 `napi::Error`，绝不让 panic 跨 FFI。
- TS 抛出带 `code` 的 `ArkError`：
  - `CONFIG`
  - `IO`
  - `PARSE`
  - `UNSUPPORTED`
  - `INVALID_HANDLE`
  - `INTERNAL`
- 构建期 `Scene::build_scene_from_project_dir` 不再静默跳过错误；TS 层保持原有“尽量继续”的行为时，由 TS 决定是否忽略。

### 3.5 线程与异步

- 现有 TS API 是同步的，napi 先全部提供同步方法，保持签名不变。
- `Scene` 用 `Mutex` 保护，确保 napi 同步调用和未来 worker 调用安全。
- 后续可新增 `buildSceneAsync` / `inferTypesAsync`，但不要改现有同步 API。
- 每个 worker 线程使用独立 Scene，不要跨线程共享 handle。

### 3.6 版本协议

- `src/native/protocol.ts` 与 Rust napi 导出 `NATIVE_API_VERSION`。
- TS 加载 addon 时校验；不匹配时直接报错，避免 npm 主包与平台包版本漂移。
- `arkanalyzer` crate 版本、npm 主包版本、平台包版本通过 `xtask` 同步。

## 4. TS API 兼容的硬点

这些必须在目录/分层里预留位置，否则“API 基本不变”做不到：

| TS 公共面 | 风险 | 方案 |
|---|---|---|
| `export { ts }` | Rust parser 不是 `ohos-typescript` | 保留 `ohos-typescript` 依赖；Rust parser 只服务内部 IR |
| `ArkFile.getAST()` | 返回 `ts.SourceFile` | TS 侧按需用 `ohos-typescript` 解析；不要用 Rust AST 冒充 |
| `SignatureCanonicalizerRegistry.getInstance()` | Rust 是 per-Scene Registry | napi 暴露单例 handle 或 TS 侧保留门面；需单独设计 |
| `ClassType`/`AnyType` 等 `instanceof` | Rust 是 `TypeData` enum | napi 返回 `typeKind + typeId`，TS 工厂创建正确子类并缓存 |
| `Map`/`Set` 对象身份 | wrapper 重复创建会破坏 key | handle 缓存，保证同一 handle 同一 wrapper |
| 96 个 `Scene` 方法 | 不能只暴露 3 个 | napi API 按 TS 方法逐个映射，未实现的方法先返回 `UNSUPPORTED` 或保留 TS 实现 |
| callgraph/VFG/dataflow/SSA/C++ | Rust 还没有 | 这些目录暂时保留 TS 实现，后续再迁；不要为了目录整齐提前删 |
| 回调 API | JS 函数跨边界 | 同步回调用 napi `Function`；跨线程用 `ThreadsafeFunction` |

尤其注意：**`export { ts }` 和 `getAST()` 决定了 TS 侧不能完全摆脱 `ohos-typescript`**。如果目标是把 `ohos-typescript` 也替换掉，那就是 breaking change，不属于“API 基本不变”。

## 5. 命名与 crates.io

截至 2026-12-09 查询 crates.io API：

| crate | 状态 |
|---|---|
| `arkanalyzer` | 未占用 |
| `arkanalyzer-core` | 未占用 |
| `arkanalyzer-parser` | 未占用 |

crates.io 不提供名称预留，最终以发布时为准。确定命名后应尽快发布 `0.1.0-beta.1` 占名，并同步检查 npm 的 `arkanalyzer`、`@arkanalyzer/*` 是否可用。

## 6. 现有目录迁移映射

| 当前 | 目标 |
|---|---|
| `rust/arkts-parser` | `rust/crates/arkanalyzer-parser` |
| `rust/arkts-core` | `rust/crates/arkanalyzer-core` |
| `rust/arkts-core/sdk` | `rust/crates/arkanalyzer-core/assets/sdk` |
| `rust/app` | `rust/crates/arkanalyzer-cli`，删除 Node fallback |
| `rust/app-cases` | `rust/crates/arkanalyzer-tests/fixtures` 或 `rust/internal/app-cases` |
| `rust/research` | `rust/internal/research` |
| `rust/MAP.md` / `HANDOFF.md` / `DECISIONS.md` | `rust/internal/` |
| `rust/arkts-core/examples/debug_*` | `rust/internal/examples` 或删除 |
| `rust/arkts-parser/examples/dump_*` | `rust/crates/arkanalyzer-parser/examples`（开发用） |
| 新增 | `arkanalyzer`、`arkanalyzer-napi`、`arkanalyzer-xtask`、`arkanalyzer-tests` |

迁移时保持现有 crate 名也可以，但建议统一成 `arkanalyzer-*`，避免 crates.io 上出现 `arkts-core`、`arkts-parser`、`dump-ir` 这种内部命名。

## 7. 实施顺序

1. **只做结构迁移，不改行为**
   - 建 workspace。
   - 移动 crate。
   - 统一版本/license/metadata。
   - 让 `cargo test --workspace` 和 `cargo package` 先通过。

2. **建立 `arkanalyzer` 门面**
   - 把 core/parser 的公共类型收敛到 `arkanalyzer::api`。
   - 内部模块逐步 `pub(crate)`。
   - 补 `Scene` 查询 API 和 `Result` 错误模型。

3. **建立 napi 最小闭环**
   - 只实现 `NativeScene`：
     - `buildSceneFromProjectDir`
     - `inferTypes`
     - `getFiles/getClasses`
     - `dumpFileToIr`
   - TS 侧先用 feature flag/实验入口验证，不替换默认路径。

4. **TS 公共类逐个改为 native 代理**
   - 从 `Scene`、`ArkFile`、`ArkClass`、`ArkMethod` 开始。
   - 每改一个，跑 API Extractor 和现有 vitest。

5. **保留未迁移子系统**
   - callgraph/VFG/dataflow/SSA/C++ 继续走 TS。
   - 等 Rust 对应 crate 就绪后再切换，避免一次性破坏公共 API。

6. **加 API 兼容门禁**
   - `api-extractor` 对比 `lib/index.d.ts`。
   - `cargo public-api` 对比 Rust 门面。
   - `tests/native/api-compat.test.ts`。
   - `cargo package --workspace` + `cargo publish --dry-run`。

## 8. 验收标准

满足以下条件，才算这个目录结构真正支撑“统一 Rust lib + TS API 不变”：

- `cargo test --workspace` 通过，且 parser/core 测试不依赖 crate 外 fixture。
- `cargo package --workspace` / `cargo publish --dry-run -p arkanalyzer` 通过。
- `npm run build` 后 `lib/index.d.ts` 与基线无差异，或差异仅限明确批准的弃用项。
- `src/index.ts` 没有 `Native*` 类型泄漏。
- `arkanalyzer-core` 的 `Cargo.toml` 中没有任何 napi 依赖。
- 同一个 handle 在 TS 侧始终返回同一个 wrapper，`instanceof` / `Map` key 正常。
- `Scene.buildSceneFromProjectDir` + `Scene.inferTypes` + `getFiles` 在纯 Rust 路径和 TS+napi 路径结果一致。
- napi 入口 panic 全部被捕获并转成 `ArkError`，不会导致 Node 进程崩溃。

## 9. 决策记录

分层与发布决策见 [architecture.md](architecture.md)。与目录相关的决定：

1. SDK 声明资产放在 `arkanalyzer-core/assets/sdk`，随 core crate 打包。

## 10. 落地状态（2026-12-09）

- `rust/` 已调整为 workspace + `crates/*` 结构。
- `arkts-parser` / `arkts-core` 已迁移为 `arkanalyzer-parser` / `arkanalyzer-core`。
- 已新增 `arkanalyzer` 门面、`arkanalyzer-napi` 适配器、`arkanalyzer-cli`、`arkanalyzer-xtask`、`arkanalyzer-tests`。
- `rust/app-cases`、`rust/research`、迁移记录已移入 `rust/internal/`；核心测试 fixture 已移入 `arkanalyzer-core/tests/fixtures/`。
- `cargo test --workspace` 通过（318 个测试）。
- `cargo package -p arkanalyzer-parser` 通过；`arkanalyzer-core` / `arkanalyzer` 的发布需先发布 parser，属于发布顺序问题。
