# Rust 实现架构

> 状态：2026-12-15，对照 `rust/crates` 与本目录设计稿整理。
> 一条分析引擎，两个门面。npm 用户继续 `import { Scene } from 'arkanalyzer'`，Rust 用户只依赖 `arkanalyzer` crate，两边落到同一个 `Scene`。
>
> 短图见 [architecture.md](architecture.md)。目录与发布策略见 [directory-structure.md](directory-structure.md)。ABI 见 [napi-protocol.md](napi-protocol.md)。布局决策见 [layout-decisions.md](layout-decisions.md)。

## 1. 一层：依赖方向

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

### 1.1 约束

- 分析语义在 Rust。TypeScript 负责公共 API、对象身份，以及 `ohos-typescript` 兼容（`export { ts }`、`ArkFile.getAST()`）。
- `arkanalyzer-parser` 不知道 Scene。`arkanalyzer-core` 不依赖 napi。
- 子对象不各自拥有数据。`NativeScene` 持有 `Arc<Mutex<Scene>>`，文件、类、方法、语句都是 `(scene_id, kind, id)`。
- 热路径一次过边界。跨到 JS 的是一整段列式 JSON 或 `ARKB` 二进制，而不是每个属性一次 napi。
- `NATIVE_API_VERSION` 当前为 `1`。主包与平台包加载时校验，不匹配直接失败。

### 1.2 和设计稿的偏差

[directory-structure.md](directory-structure.md) 要求 napi 只依赖门面，门面不把 core 模块公开出去。当前代码还没封上这条边界：

- `arkanalyzer-napi` 的 `Cargo.toml` 同时依赖 `arkanalyzer` 和 `arkanalyzer-core`。`api/scene.rs`、`convert/source.rs` 直接引用了 `arkanalyzer_core`。
- 门面 `lib.rs` 额外 `pub use` 了 core 的 `base`、`common`、`graph`、`model`、`save`，以及 `arkanalyzer_parser`（对外名 `parser`）。

C++ 前端不在这条 napi 链上。扩展名可以识别 `.c` / `.cpp` 等为 `CXX`，但 `Scene` 构建仍把文件交给 ArkTS parser。接入方案见 [cpp-frontend-integration.md](cpp-frontend-integration.md)：复用现有 Clang dumper，边界放在独立进程和 `.ast.flat`，Rust 只写解码与建模。

## 2. 二层：crate 内模块

### 2.1 `arkanalyzer`（门面）

薄封装。`api/` 下按领域再导出，分析逻辑留在 core。

| 模块 | 职责 |
|---|---|
| `api/scene` | `Scene` 构建、查询、按模块构建、统计报告 |
| `api/config` | `SceneConfig`、`SceneOptions`、`Sdk` |
| `api/model` | `ArkFile` / `ArkClass` / `ArkMethod` / `ArkField` / `ArkNamespace` / `ArkBody` |
| `api/ir` | `IrArena`、`Stmt`、`ValueData` |
| `api/cfg` | `Cfg`、`BasicBlock` |
| `api/types` | `TypeData`、`type_to_string` |
| `api/signature` | File / Class / Method / Field / Namespace 签名 |
| `api/save` | text、JSON、DOT、source 回写、列式快照、`ARKB` |
| `api/callgraph` | CHA / RTA，调用图 JSON 与 DOT |
| `error` / `prelude` | `ArkError`、`Result`，以及常用再导出 |

### 2.2 `arkanalyzer-core`（引擎）

不依赖 napi。`Scene` 是唯一根对象。

| 模块 | 职责 |
|---|---|
| `scene` | 构建编排、查询、索引、删除、按模块释放 |
| `config` | 项目目录、SDK、语言与注释开关 |
| `module_builder` | 从 `build-profile.json5` / `oh-package.json5` 发现模块并连接依赖 |
| `model` | File / Class / Method / Field / Namespace / Module / Import / Export / Signature / Body / Metadata |
| `model/builder` | AST 到模型：file、class、method、field、namespace、import、export、body、signature、metadata、`ts_node2_type` |
| `base` | IR、类型、位置、常量、装饰器、陷阱、运算符、def-use、`Idx` newtype（`base/ids.rs`） |
| `common` | `Registry`、签名/类型规范化、`value_transformer`、`ir_transformer`、`type_inference`、`sdk_inference` |
| `graph` | CFG 与 `cfg_builder`、支配、调用图、RTA、PTA、VFG、ViewTree、模块依赖图、文件依赖图、ArkUI 组件 |
| `graph/pta` | PAG、构建器、points-to、上下文、插件、报告 |
| `inference` | `infer_types` 多轮编排（重建索引、hydrate、class、new-expr） |
| `dataflow` | 到达定义 |
| `transform` | SSA 的 phi 插入 |
| `save` | text IR、JSON、DOT、source、graph、ViewTree、列式快照、`ARKB` 编解码 |
| `sdk` / `sdk_assets` | SDK 发现，以及随 crate 打包的 `lib.es*.d.ts` |
| `statistics` / `json5` / `utils` | 阶段耗时与 RSS、JSON5、文件与类型工具 |
| `error` | `ArkError` / `Result`，门面原样转发 |

### 2.3 `arkanalyzer-parser`（语法前端）

不依赖 core，也不知道 Scene。产物是带 arena 的 AST 与诊断。

| 模块 | 职责 |
|---|---|
| `scanner` / `scanner_tables` | 词法，含 ArkTS 记号表 |
| `parser` | 语法分析。对外是 `ParseResult`、`ParseDiagnostic`、`parse_*` |
| `ast` / `factory` / `for_each_child` | 节点、工厂、子节点遍历 |
| `syntax_kind` 与各类 flags | 语法种类，token / node / modifier / ets 标志 |
| `text` / `serialize` | 源码切片与 AST 序列化 |
| `script_kind` / `script_target` / `language_variant` | 脚本种类与语言变体 |

### 2.4 `arkanalyzer-napi`（Node 适配器）

`crate-type = ["cdylib"]`。负责锁、handle、DTO 和错误映射。

| 模块 | 职责 |
|---|---|
| `handles` | `NativeScene = Arc<Mutex<Scene>>`；子对象是 `(scene_id, kind, id)` |
| `error` | `ArkError` → 带 `code` 的 `napi::Error`；入口 `catch_unwind` |
| `convert` | Position、签名、类型、源码、元数据 DTO |
| `api/scene` | 构建、推导、快照、调用图、PTA、ViewTree、模块驱逐、统计、模型编辑 |
| `api/file` `class` `method` `field` `namespace` | 按 id 的模型查询 |
| `api/body` `cfg` `ir` `types` | 方法体、基本块、语句、值、类型 |

TS 侧对应 `src/native/`：`loader` 加载平台包，`protocol` 校验 ABI，`handles` 用 `WeakRef` 保证同一 handle 得到同一 wrapper，`convert` / `errors` 做 DTO 与错误映射。公共类仍手写，不把 `Native*` 类型从 `src/index.ts` 导出。

### 2.5 旁路

| crate | 模块 | 职责 |
|---|---|---|
| `arkanalyzer-cli` | `main`、`cli`、`cg`、`pta` | 建 Scene、dump、调用图与指针分析命令 |
| `arkanalyzer-xtask` | `main` | 本地检查、native smoke、IR 对拍 |
| `arkanalyzer-tests` | `tests/`、`fixtures/` | 跨 crate 黄金用例 |

## 3. Scene 如何把模块串起来

`Scene` 是 core 的根。模型、语句、控制流都不各自持有一份存储，全部用 id 指回这一份。

| 字段 | 内容 |
|---|---|
| `registry` | 类型、签名、模型表 |
| `ir_arena` | 全部 `Stmt` 与 `Value`。每个 Scene 一个 arena |
| `cfgs` | `Vec<Cfg>`，与 Scene 同寿命 |
| `modules` / `module_dep_graph` | 模块列表与依赖图 |
| `class_name_index` / `method_name_index` / `type_alias_index` | 推断期索引 |
| `parse_diagnostics` / `statistics` | 解析诊断、阶段耗时与 RSS |

构建收尾释放 `stmt_to_block`，只保留起始块。需要按语句查询时调用 `Cfg::rebuild_stmt_maps()`。类名、方法名、类型别名索引在 `infer_types` 开始时重建，`remove_*` 之后作废，不暴露成公共可变字段。

### 3.1 一次构建的顺序

```text
config + sdk
    项目文件列表、SDK 声明
        ↓
parser
    AST arena、ParseDiagnostic
        ↓
model/builder
    ArkFile / ArkClass / ArkMethod，方法体里的 IR
        ↓
graph/cfg_builder
    方法 CFG，挂到 Scene.cfgs
        ↓
inference::infer_types
    重建索引 → hydrate 调用签名 → 多轮 class / new-expr
        ↓
save / graph / napi
    查询、dump、调用图、PTA、列式快照
```

`infer_types` 的轮次夹在 1 到 5。统计打开时，`builder`、`builderSdk`、`builderFiles`、`builderBodies`、`inferTypes` 以及推断内部阶段会记入 `statistics`。

### 3.2 跨边界的数据

| 数据 | 过边界的方式 |
|---|---|
| Position、修饰符、简单结构 | DTO 拷贝 |
| File / Class / Method / Field / Body / CFG / Stmt / Value | `(scene_id, kind, id)` handle |
| Type | `type_id + kind`，TS 工厂恢复成 `ClassType` 等子类并缓存 |
| 模型枚举、调用图、PTA | 一次列式快照（JSON 或 `ARKB`） |
| dump | 整段字符串或字节 |

`ARKB` 布局：魔数 + 1 字节版本（当前 1）+ 自描述递归编码（null / bool / i64 / f64 / string / array / object，长度前缀 `u32`，整数与浮点小端）。Rust 侧 `save::binary::decode` 可还原为 JSON 值。

每个 worker 使用独立 Scene，不跨线程共享 handle。同步 API 保持现有 TS 签名；异步入口另行增加。

## 4. 已锁定的布局

决策全文在 [layout-decisions.md](layout-decisions.md)。当前耗时在查表和解析，不在数据布局，因此 SoA、CSR 和全局字符串驻留先不做。

| 决策 | 结论 |
|---|---|
| D1 Arena | 每 Scene 一个 `IrArena` 加一份 `cfgs`。增量用模块驱逐（`dispose_module`），不拆 arena |
| D2 ID | 内部先用 `TypeId` / `StmtId` / `ValueId` / `BlockId` / `FileId` / `ClassId` / `MethodId` / `FieldId` / `NamespaceId`。公共签名等到 API 冻结再换。newtype 不实现 `Deref` |
| D3 TypeId | 正式 id 从 1 起，临时 id 在 `1 << 30` 之上。判断只走 `is_unclear` / `is_formal` / `is_temp` |
| D4 字符串 | 不做全局 `Symbol`。源码默认懒读。分配占比超过 15% 再做 per-Scene interner，且不改变公共 API 的 `&str` / `String` |
| D5 AoS | 保持 AoS。顺序扫描被证明是热点，或万级 RSS 里布局本身超过 40%，再把 `stmts` 拆成 SoA |
| D6 临时索引 | 构建期 `stmt_to_block`、`block_remap` 收尾释放。推断期索引不得进入公共可变字段 |

## 5. 相关文档

| 文档 | 内容 |
|---|---|
| [architecture.md](architecture.md) | 一层依赖的短图 |
| [directory-structure.md](directory-structure.md) | 目标目录、发布策略、TS 侧目录 |
| [napi-protocol.md](napi-protocol.md) | handle、错误码、开关、列式与二进制快照 |
| [layout-decisions.md](layout-decisions.md) | M1.7 布局决策与迁移阶段 |
| [rust-api.md](rust-api.md) | 门面 API 概览 |
| [roadmap.md](roadmap.md) | 里程碑与缺口 |
| [cpp-frontend-integration.md](cpp-frontend-integration.md) | C++ 前端接入方案 |
