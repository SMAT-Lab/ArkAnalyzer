# Rust 实现架构

> 状态：2026-12-15，对照 `rust/crates` 整理。
> 一层架构与目录见 [architecture.md](architecture.md)。每个 crate 的说明见 [modules/README.md](modules/README.md)。本文只保留跨模块的 Scene 数据流。
>
> ABI 见 [napi-protocol.md](napi-protocol.md)。布局决策见 [layout-decisions.md](layout-decisions.md)。

## 1. Scene 如何把模块串起来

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

### 1.1 一次构建的顺序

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

### 1.2 跨边界的数据

| 数据 | 过边界的方式 |
|---|---|
| Position、修饰符、简单结构 | DTO 拷贝 |
| File / Class / Method / Field / Body / CFG / Stmt / Value | `(scene_id, kind, id)` handle |
| Type | `type_id + kind`，TS 工厂恢复成 `ClassType` 等子类并缓存 |
| 模型枚举、调用图、PTA | 一次列式快照（JSON 或 `ARKB`） |
| dump | 整段字符串或字节 |

`ARKB` 布局：魔数 + 1 字节版本（当前 1）+ 自描述递归编码（null / bool / i64 / f64 / string / array / object，长度前缀 `u32`，整数与浮点小端）。Rust 侧 `save::binary::decode` 可还原为 JSON 值。

每个 worker 使用独立 Scene，不跨线程共享 handle。同步 API 保持现有 TS 签名；异步入口另行增加。

## 2. 已锁定的布局

决策全文在 [layout-decisions.md](layout-decisions.md)。当前耗时在查表和解析，不在数据布局，因此 SoA、CSR 和全局字符串驻留先不做。

| 决策 | 结论 |
|---|---|
| D1 Arena | 每 Scene 一个 `IrArena` 加一份 `cfgs`。增量用模块驱逐（`dispose_module`），不拆 arena |
| D2 ID | 内部先用 `TypeId` / `StmtId` / `ValueId` / `BlockId` / `FileId` / `ClassId` / `MethodId` / `FieldId` / `NamespaceId`。公共签名等到 API 冻结再换。newtype 不实现 `Deref` |
| D3 TypeId | 正式 id 从 1 起，临时 id 在 `1 << 30` 之上。判断只走 `is_unclear` / `is_formal` / `is_temp` |
| D4 字符串 | 不做全局 `Symbol`。源码默认懒读。分配占比超过 15% 再做 per-Scene interner，且不改变公共 API 的 `&str` / `String` |
| D5 AoS | 保持 AoS。顺序扫描被证明是热点，或万级 RSS 里布局本身超过 40%，再把 `stmts` 拆成 SoA |
| D6 临时索引 | 构建期 `stmt_to_block`、`block_remap` 收尾释放。推断期索引不得进入公共可变字段 |

## 3. 相关文档

| 文档 | 内容 |
|---|---|
| [architecture.md](architecture.md) | 一层架构与二层总图 |
| [modules/README.md](modules/README.md) | 二层：每个 crate 一篇 |
| [directory-structure.md](directory-structure.md) | TS 侧目录与 napi 边界细节 |
| [napi-protocol.md](napi-protocol.md) | handle、错误码、开关、列式与二进制快照 |
| [layout-decisions.md](layout-decisions.md) | M1.7 布局决策与迁移阶段 |
| [rust-api.md](rust-api.md) | 门面 API 概览 |
| [roadmap.md](roadmap.md) | 里程碑与缺口 |
| [cpp-frontend-integration.md](cpp-frontend-integration.md) | C++ 前端接入方案 |
