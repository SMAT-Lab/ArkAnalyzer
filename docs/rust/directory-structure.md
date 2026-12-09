# ArkAnalyzer Rust 目录结构设计

> 目标：ArkAnalyzer 对外发布一个统一的 Rust lib，同时保持 TypeScript 对外 API 基本不变；TS 内部实现通过 napi 调用 Rust。
>
> 状态：设计稿，2026-12-09。本文描述目标结构，不代表当前 `rust/` 已全部迁移完成。

## 1. 目标与约束

### 1.1 两个公共门面

本设计同时保留两个公共 API：

| 门面 | 使用方 | 入口 | 实现 |
|---|---|---|---|
| Rust 门面 | Rust 用户 | `arkanalyzer` crate | 直接调用 `arkanalyzer-core` |
| TS 门面 | 现有 npm 用户 | `src/index.ts` 及原有类 | 通过 `arkanalyzer-napi` 调用 `arkanalyzer` |

TS 公共 API 的类名、文件路径、方法签名、重载、getter、JSDoc、`@deprecated` 标记尽量保持不变。`src/index.ts` 的导出列表是兼容性基线。

### 1.2 分层约束

- `arkanalyzer` 是唯一对外承诺稳定性的 Rust crate。
- `arkanalyzer-core`、`arkanalyzer-parser` 是引擎实现 crate，可以发布，但不承诺稳定公共 API。
- `arkanalyzer-napi` 只是适配器，不承载业务逻辑，不作为 Rust 库对外宣传。
- `arkanalyzer-core` / `arkanalyzer-parser` 不允许依赖 napi。
- `arkanalyzer-napi` 只依赖 `arkanalyzer` 门面，不绕过门面直接依赖 core。
- TS 侧不直接 import `Native*` 类型；napi 生成类型只存在于 `src/native/binding.d.ts`。
- 所有分析语义在 Rust；TS 只做 API 兼容、handle 包装、参数/返回值转换。

### 1.3 分阶段迁移

未迁移完成的子系统（callgraph、VFG、dataflow、SSA、C++ frontend 等）暂时保留 TS 实现，公共 API 不变。等 Rust 对应能力就绪后再逐个切换，避免一次性破坏对外契约。

## 2. 总体依赖方向

```text
TS 公共 API（src/index.ts 及原有类）
        │
        ▼
src/native/                      # TS 适配层：handle 缓存、DTO 转换、错误映射
        │
        ▼
arkanalyzer-napi (cdylib .node)  # Rust napi 适配器，不发布 Rust API
        │
        ▼
arkanalyzer (Rust 公共门面)       # ★ Rust 用户唯一入口
        │
        ▼
arkanalyzer-core                 # Scene/Model/IR/CFG/Inference/Save
        │
        ▼
arkanalyzer-parser               # ArkTS/TS parser
```

依赖规则：

- TS 公共类只能依赖 `src/native` 或纯 TS 工具，不能直接链接 Rust 静态库。
- `src/native` 只能依赖生成的 binding，不写分析逻辑。
- napi 层只做参数解析、锁、调用门面、结果转换。
- Rust 门面必须同时满足 Rust 用户和 napi 适配器的需要；napi 不得通过 `pub(crate)` 后门访问 core。

## 3. Rust workspace 目录

```text
rust/
├── Cargo.toml                         # workspace 根，统一版本/lints/profile
├── Cargo.lock
├── rust-toolchain.toml
├── rustfmt.toml
├── clippy.toml
├── LICENSE
├── NOTICE                             # ohos-typescript / SDK 资产归属
├── README.md                          # Rust lib 使用说明
│
├── crates/
│   ├── arkanalyzer/                   # ★ 对外唯一 Rust API 门面
│   │   ├── Cargo.toml
│   │   ├── README.md
│   │   ├── src/
│   │   │   ├── lib.rs                 # pub use 稳定 API
│   │   │   ├── prelude.rs
│   │   │   ├── error.rs               # ArkError / Result
│   │   │   └── api/
│   │   │       ├── mod.rs
│   │   │       ├── scene.rs           # build / infer / dump / query
│   │   │       ├── config.rs
│   │   │       ├── model.rs           # ArkFile/Class/Method/Field 视图
│   │   │       ├── ir.rs
│   │   │       ├── cfg.rs
│   │   │       ├── types.rs
│   │   │       └── signature.rs
│   │   ├── examples/
│   │   │   ├── build_scene.rs
│   │   │   ├── infer_types.rs
│   │   │   └── dump_ir.rs
│   │   └── tests/
│   │       └── public_api.rs
│   │
│   ├── arkanalyzer-core/              # 引擎实现（内部 crate）
│   │   ├── Cargo.toml
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── error.rs
│   │   │   ├── scene/                 # 构建编排、查询、dispose
│   │   │   ├── model/                 # ArkFile/Class/Method/Field/Namespace + builders
│   │   │   ├── base/                  # IR、Type、Position、Constant、Decorator、Trap
│   │   │   ├── common/                # registry/canonicalizer/transformers
│   │   │   ├── graph/                 # Cfg/CfgBuilder，后续 ViewTree/dominance 等
│   │   │   ├── inference/             # TypeInference/IRInference/ModelInference/ValueInference
│   │   │   ├── save/                  # text/json/dot/source printers
│   │   │   ├── config/
│   │   │   ├── sdk/                   # SDK 发现与全局声明加载
│   │   │   └── utils/
│   │   ├── assets/
│   │   │   └── sdk/                   # 45 个 lib.es*.d.ts，随 core 打包
│   │   └── tests/
│   │
│   ├── arkanalyzer-parser/            # parser（内部 crate）
│   │   ├── Cargo.toml
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── ast.rs
│   │   │   ├── parser.rs
│   │   │   ├── scanner.rs
│   │   │   ├── syntax_kind.rs
│   │   │   ├── flags.rs
│   │   │   ├── diagnostics.rs         # 对外 ParseResult 的诊断
│   │   │   ├── serialize.rs
│   │   │   └── text.rs
│   │   └── tests/
│   │       ├── fixtures/
│   │       └── ast_diff.rs            # AST 黄金对比进 crate，不再依赖 JS harness
│   │
│   ├── arkanalyzer-napi/              # napi 适配层，crate-type = ["cdylib"]
│   │   ├── Cargo.toml
│   │   ├── build.rs
│   │   ├── README.md
│   │   └── src/
│   │       ├── lib.rs                 # #[napi] 模块聚合
│   │       ├── handles.rs             # NativeScene / handle 表
│   │       ├── error.rs               # ArkError -> napi::Error，catch_unwind
│   │       ├── convert/
│   │       │   ├── mod.rs
│   │       │   ├── position.rs
│   │       │   ├── signature.rs
│   │       │   ├── type.rs
│   │       │   └── source.rs
│   │       └── api/
│   │           ├── scene.rs
│   │           ├── file.rs
│   │           ├── class.rs
│   │           ├── method.rs
│   │           ├── field.rs
│   │           ├── namespace.rs
│   │           ├── body.rs
│   │           ├── ir.rs
│   │           ├── cfg.rs
│   │           └── types.rs
│   │
│   ├── arkanalyzer-cli/               # 纯 Rust CLI / dump 工具
│   │   ├── Cargo.toml
│   │   └── src/main.rs
│   │
│   ├── arkanalyzer-xtask/             # 构建/生成/校验工具
│   │   ├── Cargo.toml
│   │   └── src/main.rs                # gen binding / sync sdk / api diff / version
│   │
│   └── arkanalyzer-tests/             # 跨 crate 集成/黄金测试（不发布）
│       ├── Cargo.toml
│       ├── tests/
│       └── fixtures/
│
├── internal/                          # 迁移记录，不进入发布包
│   ├── MAP.md
│   ├── HANDOFF.md
│   ├── DECISIONS.md
│   ├── GLOSSARY.md
│   ├── RULES.md
│   ├── research/
│   └── app-cases/
│
└── scripts/
    ├── build-napi.sh
    ├── sync-sdk-assets.sh
    └── check-api-compat.sh
```

Rust 设计文档位于仓库根目录 `docs/rust/`，不放在 `rust/` 内。

### 3.1 workspace 根 `Cargo.toml`

建议在 `rust/Cargo.toml` 统一管理：

```toml
[workspace]
members = ["crates/*"]
resolver = "3"

[workspace.package]
version = "0.1.0-beta.1"
edition = "2024"
rust-version = "1.85"
license = "Apache-2.0"
repository = "<repo-url>"
homepage = "<repo-url>"
documentation = "https://docs.rs/arkanalyzer"
readme = "README.md"
keywords = ["arkts", "harmonyos", "static-analysis", "ir"]
categories = ["development-tools", "parsing"]

[workspace.dependencies]
arkanalyzer = { version = "0.1.0-beta.1", path = "crates/arkanalyzer" }
arkanalyzer-core = { version = "0.1.0-beta.1", path = "crates/arkanalyzer-core" }
arkanalyzer-parser = { version = "0.1.0-beta.1", path = "crates/arkanalyzer-parser" }
indexmap = "2"
serde_json = "1"

[profile.release]
lto = "thin"
codegen-units = 1
```

要点：

- path 依赖必须同时带 `version`，否则 `cargo package` 会失败。
- workspace 统一 `edition`、`rust-version`、`license`。
- `mimalloc` 不放在库 crate；由 `arkanalyzer-cli` 或 feature 控制。
- `assets/sdk/` 放在 `arkanalyzer-core` 内，保证 `include_str!` 和 `cargo package` 能携带。

## 4. crate 职责与发布策略

| crate | 职责 | 是否 crates.io 发布 |
|---|---|---|
| `arkanalyzer` | 对外 Rust 门面，稳定 API | **是** |
| `arkanalyzer-core` | Scene/Model/IR/CFG/Inference/Save | 是，但文档标注 internal |
| `arkanalyzer-parser` | ArkTS/TS parser | 是，但文档标注 internal |
| `arkanalyzer-napi` | Node 原生适配器 | 否，随 npm 包分发 |
| `arkanalyzer-cli` | 纯 Rust CLI | 可选 |
| `arkanalyzer-xtask` | 开发工具 | 否 |
| `arkanalyzer-tests` | 集成/黄金测试 | 否 |

### 4.1 “统一 lib”的两种实现方式

Cargo 有一个约束：只要 `arkanalyzer` 依赖 `arkanalyzer-core` / `arkanalyzer-parser`，后两者也必须发布到 crates.io，否则 `arkanalyzer` 无法发布。

因此有两种方案：

1. **推荐：工作区 + 门面发布**
   - 用户只依赖 `arkanalyzer`。
   - `arkanalyzer-core`、`arkanalyzer-parser` 作为发布依赖存在，但 README 明确“不是稳定公共 API”。
   - `arkanalyzer-napi` 不发布到 crates.io。

2. **严格单 crate**
   - 把 parser/core 合并进 `arkanalyzer/src/parser/`、`arkanalyzer/src/core/`。
   - crates.io 上只出现一个 crate。
   - 代价：parser 不能独立复用，编译单元更大。

如果“统一 rust lib”要求字面上只有一个 crate，选方案 2；否则方案 1 更利于分层、测试和后续维护。

## 5. TS 侧目录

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

## 6. napi 边界设计

### 6.1 手写 TS 门面，不直接导出 napi class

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

### 6.2 handle 模型

Rust 侧：

- `NativeScene` 持有 `Arc<Mutex<Scene>>`。
- 子对象（File/Class/Method/Field/Stmt/Value/Type）不独立拥有数据，只持有 `Arc<Mutex<Scene>> + id`。
- handle 用 `(scene_id, kind, id)` 标识，不暴露裸指针。
- Scene dispose 后 handle 失效；所有方法返回明确错误。

TS 侧：

- `src/native/handles.ts` 维护 `Map<HandleKey, WeakRef<Wrapper>>`。
- 同一个 handle 多次返回时复用同一个 TS wrapper，保证 `===` 和 `Map` key 语义。
- `Scene.dispose()` 显式释放；`FinalizationRegistry` 作为兜底。

### 6.3 DTO 与 handle 的取舍

| 数据 | 方式 |
|---|---|
| Position、Modifier、简单结构 | DTO 拷贝 |
| Signature（小对象） | DTO 或按 key 缓存 |
| Type | `type_id + kind` handle，TS 工厂恢复成 `AnyType`/`ClassType` 等 |
| File/Class/Method/Field/Body/CFG/Stmt/Value | handle |
| 数组查询结果 | `Vec<Handle>`，TS 包装 |
| dump 结果 | 大字符串/字节，直接返回，避免逐节点跨边界 |

原则：**热路径批量过边界，不要每个 Stmt 都调一次 napi**。例如 `dumpFileToIr`、`getClasses` 一次返回完整结果。

### 6.4 错误与 panic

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

### 6.5 线程与异步

- 现有 TS API 是同步的，napi 先全部提供同步方法，保持签名不变。
- `Scene` 用 `Mutex` 保护，确保 napi 同步调用和未来 worker 调用安全。
- 后续可新增 `buildSceneAsync` / `inferTypesAsync`，但不要改现有同步 API。
- 每个 worker 线程使用独立 Scene，不要跨线程共享 handle。

### 6.6 版本协议

- `src/native/protocol.ts` 与 Rust napi 导出 `NATIVE_API_VERSION`。
- TS 加载 addon 时校验；不匹配时直接报错，避免 npm 主包与平台包版本漂移。
- `arkanalyzer` crate 版本、npm 主包版本、平台包版本通过 `xtask` 同步。

## 7. TS API 兼容的硬点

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

## 8. 命名与 crates.io

截至 2026-12-09 查询 crates.io API：

| crate | 状态 |
|---|---|
| `arkanalyzer` | 未占用 |
| `arkanalyzer-core` | 未占用 |
| `arkanalyzer-parser` | 未占用 |

crates.io 不提供名称预留，最终以发布时为准。确定命名后应尽快发布 `0.1.0-beta.1` 占名，并同步检查 npm 的 `arkanalyzer`、`@arkanalyzer/*` 是否可用。

## 9. 现有目录迁移映射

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

## 10. 实施顺序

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

## 11. 验收标准

满足以下条件，才算这个目录结构真正支撑“统一 Rust lib + TS API 不变”：

- `cargo test --workspace` 通过，且 parser/core 测试不依赖 crate 外 fixture。
- `cargo package --workspace` / `cargo publish --dry-run -p arkanalyzer` 通过。
- `npm run build` 后 `lib/index.d.ts` 与基线无差异，或差异仅限明确批准的弃用项。
- `src/index.ts` 没有 `Native*` 类型泄漏。
- `arkanalyzer-core` 的 `Cargo.toml` 中没有任何 napi 依赖。
- 同一个 handle 在 TS 侧始终返回同一个 wrapper，`instanceof` / `Map` key 正常。
- `Scene.buildSceneFromProjectDir` + `Scene.inferTypes` + `getFiles` 在纯 Rust 路径和 TS+napi 路径结果一致。
- napi 入口 panic 全部被捕获并转成 `ArkError`，不会导致 Node 进程崩溃。

## 12. 决策记录

本设计默认以下决策，后续如有变化应更新本文：

1. `arkanalyzer` 是唯一对外承诺稳定性的 Rust crate。
2. TS 公共 API 保持手写门面，不直接暴露 napi 生成类型。
3. `arkanalyzer-core` / `arkanalyzer-parser` 可发布，但标注为 internal。
4. `arkanalyzer-napi` 不发布到 crates.io，只随 npm 原生包分发。
5. 未迁移子系统暂时保留 TS 实现，公共 API 不变。
6. `ohos-typescript` 继续保留，用于 `export { ts }` 和 `getAST()` 的兼容。
7. SDK 声明资产放在 `arkanalyzer-core/assets/sdk`，随 core crate 打包。

## 13. 落地状态（2026-12-09）

- `rust/` 已调整为 workspace + `crates/*` 结构。
- `arkts-parser` / `arkts-core` 已迁移为 `arkanalyzer-parser` / `arkanalyzer-core`。
- 已新增 `arkanalyzer` 门面、`arkanalyzer-napi` 适配器、`arkanalyzer-cli`、`arkanalyzer-xtask`、`arkanalyzer-tests`。
- `rust/app-cases`、`rust/research`、迁移记录已移入 `rust/internal/`；核心测试 fixture 已移入 `arkanalyzer-core/tests/fixtures/`。
- `cargo test --workspace` 通过（318 个测试）。
- `cargo package -p arkanalyzer-parser` 通过；`arkanalyzer-core` / `arkanalyzer` 的发布需先发布 parser，属于发布顺序问题。
