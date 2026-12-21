# 架构

> 一层与二层总图都写在这里：crate 边界、依赖方向、二层文件结构、模块关系。关键三层见 [modules/core.md](../modules/core.md#关键三层)。
>
> 每个 crate 的正文见 [modules/README.md](../modules/README.md)。跨模块的 Scene 数据流见第 9 节。ABI 见 [napi-protocol.md](napi-protocol.md)。里程碑见 [roadmap.md](../roadmap/roadmap.md)。因 Rust 新增的 `src/native/` 与 `packages/arkanalyzer-native/` 以第 2 节为准。
>
> 状态：2026-12-15，对照 `rust/` 整理。

一条分析引擎，两个门面。npm 用户继续 `import { Scene } from 'arkanalyzer'`，Rust 用户只依赖 `arkanalyzer` crate，两边落到同一个 `Scene`。

## 1. 两个门面

| 门面 | 使用方 | 入口 | 实现 |
|---|---|---|---|
| Rust 门面 | Rust 用户 | `arkanalyzer` crate | 调用 `arkanalyzer-core` |
| TS 门面 | 现有 npm 用户 | `src/index.ts` 及原有类 | 经 `src/native` 与 `arkanalyzer-napi` 调用 `arkanalyzer` |

TS 公共 API 的类名、文件路径、方法签名、重载、getter、JSDoc、`@deprecated` 尽量保持不变。`src/index.ts` 的导出列表是兼容性基线。公共类手写，不把 napi 生成的 `Native*` 类型从这里导出。

## 2. 目录

一层列到 crate、workspace 根，以及因 Rust 新增的 `src/native/`、`packages/arkanalyzer-native/`。二层文件结构与模块总图在第 8 节。关键三层见 [modules/core.md](../modules/core.md#关键三层)。每个 crate 的正文见 [modules/README.md](../modules/README.md)。

```text
rust/
├── Cargo.toml                         # workspace：版本、edition、依赖、release profile
├── Cargo.lock
├── rust-toolchain.toml
├── rustfmt.toml
├── clippy.toml
├── LICENSE
├── NOTICE                             # ohos-typescript / SDK 资产归属
├── README.md
│
├── crates/
│   ├── arkanalyzer/                   # 对外唯一 Rust API 门面
│   ├── arkanalyzer-core/              # 引擎。SDK 声明在 assets/sdk/
│   ├── arkanalyzer-parser/            # ArkTS/TS parser
│   ├── arkanalyzer-napi/              # cdylib。不在 default-members
│   ├── arkanalyzer-cli/               # 纯 Rust CLI
│   ├── arkanalyzer-xtask/             # 检查、对拍、版本校验
│   └── arkanalyzer-tests/             # 跨 crate 集成与黄金测试，不发布
│
├── internal/                          # 迁移记录，不进入发布包
│   ├── MAP.md
│   ├── HANDOFF.md
│   ├── DECISIONS.md
│   ├── GLOSSARY.md
│   └── RULES.md
│
└── scripts/
    ├── build-napi.sh
    ├── sync-sdk-assets.sh
    ├── check-api-compat.sh
    ├── compare-ts-ir.sh
    └── compare-ts-json.sh
```

设计文档在仓库的 `docs/rust/`，不放进 `rust/`。

Rust 引擎还在仓库根增加了两处，不放进 `rust/`。`src/native/` 是 TS 公共类到 `.node` 的适配层，不从 `src/index.ts` 导出。`packages/arkanalyzer-native/` 是分发 cdylib 的 npm 包，包名 `arkanalyzer-native`，主包用 `optionalDependencies` 固定 `0.1.0-beta.3`。

```text
src/native/
├── index.ts                         # createNativeScene、createNativeSceneIfEnabled
├── loader.ts                        # 查找并加载 .node，核对 nativeApiVersion
├── binding.d.ts                     # napi 生成的 Native* 类型，只在本目录使用
├── protocol.ts                      # ABI 版本与运行开关
├── handles.ts                       # (kind, id) → TS wrapper
├── convert.ts                       # DTO、快照与 NativeSceneFacade
├── errors.ts                        # napi 错误码 → ArkNativeError
├── arkb.ts                          # 解码 ARKB 字节
└── scene-proxy.ts                   # 把 native Scene 灌回现有 TS Scene
```

```text
packages/arkanalyzer-native/
├── package.json                     # files 只含 index.js、index.d.ts、bin/
├── index.js                         # require bin/arkanalyzer-${platform}-${arch}.node
├── index.d.ts                       # 包对外的 NativeScene 声明
├── script/
│   └── build.js                     # cargo build -p arkanalyzer-napi，拷到 bin/
└── bin/                             # 构建产物，不入库
    └── arkanalyzer-<platform>-<arch>.node
```

`index.js` 只加载当前平台的 `bin/arkanalyzer-${platform}-${arch}.node`，找不到时抛 `ARK_E_IO`。`script/` 不进发布包。`bin/*.node` 被 gitignore。加载顺序与发布流程见 [modules/napi.md](../modules/napi.md)。

`rust/Cargo.toml` 统一管理 workspace。当前版本 `0.1.0-beta.3`，`edition = "2024"`，`rust-version = "1.85"`，`resolver = "3"`。`members = ["crates/*"]`，`default-members` 不含 `arkanalyzer-napi`。

- path 依赖同时带 `version`，否则 `cargo package` 会失败。
- `edition`、`rust-version`、`license` 由 workspace 统一。
- `mimalloc` 不放进库 crate，由 `arkanalyzer-cli` 或 feature 控制。
- `assets/sdk/` 放在 `arkanalyzer-core` 内，`include_str!` 和 `cargo package` 能带上这些声明文件。
- release profile：`lto = "thin"`，`codegen-units = 1`。

## 3. 依赖方向

依赖只允许向下。上面三层只服务现有 npm 包，Rust 用户从门面进入。

```text
TS 公共 API          src/index.ts 及原有类，签名保持不变
    ↓
src/native           加载 .node、校验 ABI、缓存 wrapper、转换 DTO
    ↓
arkanalyzer-napi     cdylib，只做锁、handle、参数和错误映射
    ↓
arkanalyzer          唯一承诺稳定的 Rust API          ← Rust 用户从这里进
    ↓
arkanalyzer-core     Scene、模型、IR、CFG、推导、图分析、输出
    ↓
arkanalyzer-parser   ArkTS/TS 词法与语法，向下没有依赖
```

旁路不在这条链上：

| crate | 依赖 | 职责 |
|---|---|---|
| `arkanalyzer-cli` | 只依赖 `arkanalyzer` | 纯 Rust 命令行：建 Scene、dump、调用图、PTA。不调用 Node |
| `arkanalyzer-xtask` | 开发工具 | `check-all`、`native-smoke`、`parity`、绑定与版本校验 |
| `arkanalyzer-tests` | 门面与 core | 跨 crate 集成与黄金测试，不发布 |

C++ 前端不进这条 napi 链。`frontend` 负责源码到 ArkIR：ArkTS 走 `frontend/arkts`，CXX 文件显式跳过。完整 C++ 建模尚未接入。接入方案见 [cpp-frontend.md](cpp-frontend.md)：复用现有 Clang dumper，独立进程批量解析，FlatBuffers 经共享内存交给 Rust，Rust 只写解码与建模。

## 4. 分层约束

- `arkanalyzer` 是唯一对外承诺稳定性的 Rust crate。
- `arkanalyzer-core`、`arkanalyzer-parser` 是引擎实现，可以发布，但不承诺稳定公共 API。二者不允许依赖 napi。parser 不知道 Scene。
- `arkanalyzer-napi` 只做适配：参数解析、锁、调用门面、结果转换。不承载分析逻辑，也不作为 Rust 库对外宣传。它只依赖 `arkanalyzer`，不绕过门面直接依赖 core，也不通过 `pub(crate)` 后门访问 core。
- TS 公共类只依赖 `src/native` 或纯 TS 工具，不直接链接 Rust 静态库。`src/native` 只依赖生成的 binding，不写分析逻辑。`Native*` 类型只存在于 `src/native/binding.d.ts`。
- 分析语义在 Rust。TS 负责公共 API、handle 包装、DTO 转换、对象身份，以及 `ohos-typescript` 兼容（`export { ts }`、`ArkFile.getAST()`）。
- 子对象不各自拥有数据。`NativeScene` 持有 `Arc<Mutex<Scene>>`，文件、类、方法、语句都是 `(scene_id, kind, id)`。热路径一次过边界，协议见 [napi-protocol.md](napi-protocol.md)。
- 未迁完的子系统留在 TS 实现里，公共 API 保持不变。各子系统的完成度以 [roadmap.md](../roadmap/roadmap.md) 为准。

## 5. 发布策略

| crate | 职责 | crates.io |
|---|---|---|
| `arkanalyzer` | 对外 Rust 门面，稳定 API | 发布 |
| `arkanalyzer-core` | Scene / 模型 / IR / CFG / 推导 / 输出 | 发布，文档标注 internal |
| `arkanalyzer-parser` | ArkTS/TS parser | 发布，文档标注 internal |
| `arkanalyzer-napi` | Node 原生适配器 | 不发布，随 npm 平台包分发 |
| `arkanalyzer-cli` | 纯 Rust CLI | 可选 |
| `arkanalyzer-xtask` | 开发工具 | 不发布 |
| `arkanalyzer-tests` | 集成与黄金测试 | 不发布 |

Cargo 的约束是：`arkanalyzer` 只要依赖 `arkanalyzer-core` / `arkanalyzer-parser`，后两者也必须发布到 crates.io，否则门面无法发布。因此采用工作区加门面发布：

- 用户只依赖 `arkanalyzer`。
- `arkanalyzer-core`、`arkanalyzer-parser` 作为发布依赖存在，README 写明不是稳定公共 API。
- `arkanalyzer-napi` 不发布到 crates.io。

另一条路是把 parser 与 core 合并进同一个 crate，crates.io 上只出现 `arkanalyzer`。那样 parser 不能单独复用，编译单元也更大。当前不走这条路。发布顺序见 [release.md](../development/release.md)。

## 6. 与目标约束的偏差

第 4 节要求 napi 只依赖门面，门面不把 core 模块公开出去。当前代码还没封上这条边界：

- `arkanalyzer-napi` 的 `Cargo.toml` 同时依赖 `arkanalyzer` 和 `arkanalyzer-core`。`api/scene.rs`、`convert/source.rs` 直接引用了 `arkanalyzer_core`。
- 门面 `lib.rs` 额外 `pub use` 了 core 的 `base`、`graph`、`model`、`save`，以及 `arkanalyzer_parser`（对外名 `parser`）。

这两处偏差是 2.1.0 冻结的硬前置（[roadmap.md](../roadmap/roadmap.md) 11.1 D5）：门面只保留 `api::*` + `prelude` 白名单，
napi 改走门面之后才能宣称 frozen；在此之前任何 core 内部重排都会变成 breaking。

## 7. 已定决策

1. `arkanalyzer` 是唯一对外承诺稳定性的 Rust crate。
2. TS 公共 API 保持手写门面，不直接暴露 napi 生成类型。
3. `arkanalyzer-core` / `arkanalyzer-parser` 可发布，但标注为 internal。
4. `arkanalyzer-napi` 不发布到 crates.io，只随 npm 原生包分发。
5. 未迁移子系统暂时保留 TS 实现，公共 API 不变。
6. `ohos-typescript` 继续保留，用于 `export { ts }` 和 `getAST()`。
7. 对外形态是工作区加门面发布，不把 parser 与 core 合并成单个 crate。
8. 公共 API 冻结范围 = 门面 `api::*` + `prelude` 白名单（2026-12-16，roadmap 11.1 D5）：core 的 `base` / `graph` / `model` / `save` / `utils` 通配 re-export 与 `arkanalyzer_parser as parser` 在 2.1.0 前收敛为显式白名单；`common` 兼容门面已在 M5 删除。

## 8. 二层总图

调用向下。蓝线是构建数据（AST、模型、IR、推导、输出），橙线是 napi 调用门面。框内第二行是该模块里要记住的三层。各 crate 正文见 [modules/README.md](../modules/README.md)。

![二层模块总图](../modules/architecture.svg)

### 8.1 关键设计

二层模块之间只保留下面这几条关系。

**门面不实现分析。** `arkanalyzer::api::*` 再导出 core 的类型和函数。Rust 用户与 napi 都从这里进。`prelude` 只是导入集合。

**`scene` 是唯一存储根。** 模型、语句、CFG 不各自持有一份数据。`Scene` 上有 `registry`、一个 `ir_arena`、一份 `cfgs`，其余模块用 id 指回来。类名、方法名、别名索引在 `infer_types` 开始时重建，删除模型后作废。

**core 内部按阶段分层。** `base` / `model` / `registry` 是内核，`frontend` 把源码转成 ArkIR，`inference` / `graph` / `dataflow` / `transform` 是分析层，`scene` 负责编排，`save` 负责输出，`config` / `sdk` / `module_builder` 负责项目准备，`dfx` 只保留诊断，`utils` 只保留通用底层容器。

**parser 不知道 Scene。** `scanner` 产 token，`parser` 产 `ParseResult`（arena、根节点、诊断），`ast` 是节点。core 的 builder 消费这棵 AST。诊断记不记成构建失败，由 `scene` 决定。

**构建沿一条链走。** `config` 与 `sdk` 给出文件和 SDK 声明，`frontend` 把源码转成 ArkIR（parser 给出 AST，`frontend/arkts/builder` 写成模型，`lowering` 写出方法体 IR，`cfg_builder` 把 CFG 挂进 `Scene.cfgs`），`inference` 做多轮推导，`pass` 可在 Scene 建完后遍历 IR 并跑校验，`save` 与 `graph` 在这之后读 Scene。`dataflow` 与 `transform` 是按需分析，不在每次构建里自动跑。

**napi 只做适配。** `handles` 用 `(scene_id, kind, id)` 指向 Scene 里的对象。`convert` 只拷贝位置、签名、类型这种小对象。`api/scene` 一次返回列式快照或 `ARKB`，不把每条语句拆成一次调用。

**旁路不进这条链。** `cli` 只依赖门面。`xtask` 与 `tests` 不发布。

---

## 9. Scene 数据流与布局

`Scene` 是 core 的根。模型、语句、控制流都不各自持有一份存储，全部用 id 指回这一份。

| 字段 | 内容 |
|---|---|
| `registry` | 类型、签名、模型表 |
| `ir_arena` | 全部 `Stmt` 与 `Value`。每个 Scene 一个 arena |
| `cfgs` | `Vec<Cfg>`，与 Scene 同寿命 |
| `modules` / `module_dep_graph` | 模块列表与依赖图 |
| `class_name_index` / `method_name_index` / `type_alias_index` | 推断期索引；前两者是 `HashMap<Box<str>, NameIds<Id>>`（`One(id) | Many(Box<[Id]>)`） |
| `cfg_stmt_pool`（crate 内） | 封存的 CFG 语句池：`BlockStmts` 指向它的切片 |
| `asts`（crate 内） | 每文件 AST（`FileAst { arena, root, text }`）；仅当 `SceneOptions.save_ast_by_default` 或 `set_ast` 时存在，默认空（`parse_ast` 按需重解析） |
| `parse_diagnostics` / `statistics` | 解析诊断、阶段耗时与 RSS |

构建收尾释放 `stmt_to_block`，只保留起始块。需要按语句查询时调用 `Cfg::rebuild_stmt_maps()`。类名、方法名、类型别名索引在 `infer_types` 开始时重建，`remove_*` 之后作废，不暴露成公共可变字段。

### 9.1 一次构建的顺序

```text
config + sdk
    项目文件列表、SDK 声明
        ↓
parser
    AST arena、ParseDiagnostic
        ↓
frontend/arkts
    解析、建模、方法体 IR、方法 CFG，挂到 Scene.cfgs
        ↓
inference::infer_types
    重建索引 → hydrate 调用签名 → 多轮 class / new-expr
        ↓
save / graph / napi
    查询、dump、调用图、PTA、列式快照
```

`infer_types` 的轮次夹在 1 到 5。统计打开时，`builder`、`builderSdk`、`builderFiles`、`builderBodies`、`inferTypes` 以及推断内部阶段会记入 `statistics`。

`builderFiles` 用 `SceneOptions.parse_threads` 个 worker（0 = 自动，`resolved_parse_threads()` 取生效值；CLI `--threads`、JSON `parseThreads`）并行 read+parse，结果队列容量 2；主线程仍按原文件顺序 build，快照与串行逐字节一致。`pre_register_components` 的组件扫描同样并行。

### 9.2 跨边界的数据

| 数据 | 过边界的方式 |
|---|---|
| Position、修饰符、简单结构 | DTO 拷贝 |
| File / Class / Method / Field / Body / CFG / Stmt / Value | `(scene_id, kind, id)` handle |
| Type | `type_id + kind`，TS 工厂恢复成 `ClassType` 等子类并缓存 |
| 模型枚举、调用图、PTA | 一次列式快照（JSON 或 `ARKB`） |
| dump | 整段字符串或字节 |

`ARKB` 布局：魔数 + 1 字节版本（当前 1）+ 自描述递归编码（null / bool / i64 / f64 / string / array / object，长度前缀 `u32`，整数与浮点小端）。Rust 侧 `save::binary::decode` 可还原为 JSON 值。

每个 worker 使用独立 Scene，不跨线程共享 handle。同步 API 保持现有 TS 签名；异步入口另行增加。

### 9.3 已锁定的布局

决策全文在 [layout-and-ids.md](../memory/layout-and-ids.md)。当前耗时在查表和解析，不在数据布局，因此 SoA、CSR 和全局字符串驻留先不做。

| 决策 | 结论 |
|---|---|
| D1 Arena | 每 Scene 一个 `IrArena` 加一份 `cfgs`。增量用模块驱逐（`dispose_module`），不拆 arena |
| D2 ID | 内部先用 `TypeId` / `StmtId` / `ValueId` / `BlockId` / `FileId` / `ClassId` / `MethodId` / `FieldId` / `NamespaceId`。公共签名等到 API 冻结再换。newtype 不实现 `Deref` |
| D3 TypeId | 正式 id 从 1 起，临时 id 在 `1 << 30` 之上。判断只走 `is_unclear` / `is_formal` / `is_temp` |
| D4 字符串 | 不做进程级全局 `Symbol`。per-Scene interner 已落地：`IrArena::strings`（`SharedStr`）驻留 import/export 字符串与全局名（2026-12-19 第 5–6 轮），公共 getter 仍返回 `&str` / `Option<&str>`。源码默认懒读 |
| D5 AoS | `values` / `stmts` 仍 AoS。2026-12-19 第 2–4 轮把 `BasicBlock.stmts` 收成 `BlockStmts`（指向 `Scene.cfg_stmt_pool` 的切片）、`block_order` 收成 `BlockOrder`（恒等序只存长度）；没有拆 SoA |
| D6 临时索引 | 构建期 `stmt_to_block`、`block_remap` 收尾释放。推断期索引不得进入公共可变字段。`cfg_stmt_pool`、`invoke_args`、`operand_positions` 等池随 Scene 存活 |
