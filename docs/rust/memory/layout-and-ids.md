# 内存布局与统一 ID 设计

> 本文由「内存布局与 ID 决策（M1.7）」和「统一 ID 设计」两份设计稿合并而成。
>
> 注（2026-12-19）：本文是 2026-12-14 的决策稿，文中的尺寸/预算（如 `ValueData` 24 B、`Stmt` 32 B）是当时的数字。第 1–6 轮之后的最新宽度锁见 [practices.md](practices.md) 顶部，逐轮改动见 [headroom.md](headroom.md) 第 5–9 节。

## A. 内存布局与 ID 决策（M1.7）

> 状态：决策稿，2026-12-14。输入是 [baseline.md](baseline.md) 的 P0 profiling 结果与
> [optimization-rust-vs-ts.md](optimization-rust-vs-ts.md) 的 S1–S8 草案。
> 目的：先把**不可逆**的布局决策定下来，再决定 SoA/CSR、字符串驻留、ID newtype 的实施范围。

### 0. 实测事实

- `viewtree`（304 文件）端到端 1.76 s，其中 SDK 构建 ~0.82 s、项目构建 ~0.2 s、`inferTypes` ~0.62 s；
- 经过类名/方法名/别名索引后，推断时间主要花在 `infer:class`（每趟 ~180 ms）与少量解析 pass，
  已经看不到“布局”层面的热点；
- 峰值 RSS ~33 MB（SDK 占大头）；源码默认懒读后，`scene` 下降 13%、`viewtree` 下降 10%；
- 仓库内最大语料 49 个文件，3.5 的 `scene_board_ext`（11,663 文件）仍需 HomeGraph 侧数据才能验证。

结论：**当前瓶颈是查表与解析，不是数据布局**。布局改造的收益必须等推断/构建 profile 变化后再评估。

### 1. 决策

#### D1：Arena 边界

- 保持 **每个 `Scene` 一个 `IrArena` + 一个 `cfgs: Vec<Cfg>`**，不为方法级/文件级引入独立 Arena。
- Arena 生命周期与 `Scene` 绑定；`Scene::clear()` 重建全部存储。
- 理由：跨方法引用（`MethodSignature`、`ValueData`、`TypeData`）都按全局 id 寻址，拆分 Arena 只会把
  跨区引用变成“带所有者的 id”，收益不足以抵消复杂度。
- 若未来需要增量构建，先做**模块级驱逐**（M4.2 已落地 `dispose_module`），不拆 Arena。

#### D2：ID newtype

- 采用 `Idx` 风格 newtype，但**分两步**：
  1. 先在新 API 与内部热点结构中使用（`TypeId(u32)`、`StmtId(u32)`、`ValueId(u32)`、`BlockId(u32)`、
     `FileId(i32)`、`ClassId(i32)`、`MethodId(u32)`、`FieldId(i32)`、`NamespaceId(i32)`），由 `From/Into` 与
     现有 `u32/i32` 互转；
  2. 等公共 API 冻结（M5）后再把 `Scene`/模型签名切换为 newtype。
- **不做**全仓一次性替换：当前 `u32` id 出现在约 40 个公开方法上，机械替换会让 diff 淹没真实改动，
  且 Rust 的强类型收益在“同一函数内多个 id 并存”的场景才明显。
- 约定：newtype 只允许 `new`/`get`/`From`/`Into`，不实现 `Deref` 到裸 id，避免隐式互转。

#### D3：TypeId 两段式

- 现状：正式类型 id 从 1 开始，临时类型 id = `TEMP_TYPE_BASE + idx`（`TEMP_TYPE_BASE = 1 << 30`），
  `is_unclear(id)` 为 `id == 0 || (id & TEMP_TYPE_MASK) != 0`。
- 决定：**保持两段式**，并把 `is_unclear` 作为唯一判定入口，禁止在业务代码里手写位运算。
- newtype 落地时提供 `TypeId::is_formal()` / `TypeId::is_temp()`；temp 段内再区分方法与类的规则不变。

#### D4：字符串 / Symbol

- **暂不做字符串驻留**，也不引入全局 `Symbol`。理由：
  - 源码默认懒读后，长文本已不常驻；
  - 名字（类名/方法名/字段名）在索引里出现多次，但当前 RSS 只有 ~33 MB，收益无法测量；
  - 全局 interner 会引入跨 Scene 生命周期问题（`Scene::clear()` 无法回收）。
- 若后续 profile 显示字符串分配占比 > 15%，按「per-Scene interner + `Symbol(u32)` + 名字表」方案实现，
  且只在 `IrArena`/`Cfg` 内部使用，不改变公共 API 的 `&str/String`。

#### D5：AoS vs SoA / CSR

- **暂不引入 SoA/CSR**。当前 `inferTypes` 的剩余成本是“字段/方法查找 + 少量签名克隆”，不是顺序扫描；
  在索引化之后，SoA 的缓存收益没有数据支撑。
- 触发条件（任一满足再做）：
  1. `infer:class` 或构建阶段被 profile 证明 > 50% 时间在顺序遍历 `ir_arena.values/stmts`；
  2. 万级工程 RSS 门禁逼近，且快照显示布局本身（而非字符串/模型）占 > 40% 峰值。
- 届时优先做 `stmts` 的 SoA（`kind`/`op1`/`op2`/`extra` 分列），`values` 保持 AoS。

#### D6：临时索引的生命周期

- 构建期 `stmt_to_block`、`block_remap` 在收尾释放（已实现），仅保留起始块缓存；
- 推断期索引（`class_name_index`、`method_name_index`、`type_alias_index`、`class_type_id_cache`）
  在 `infer_types` 开始时重建，模型增删时失效（`remove_*` 已清空对应索引）；
- 这些索引**不得**进入公共 API 的可变字段，后续若需要导出，改成 `pub fn` 只读查询。

### 2. 迁移阶段与验收

| 阶段 | 内容 | 验收 |
|---|---|---|
| M1.7-a | ✅ `base/ids.rs` 已落地（`TypeId/StmtId/ValueId/BlockId/MethodId/FileId/ClassId/FieldId/NamespaceId` + `From/Into`，`TypeId` 提供 `is_formal/is_temp/is_unclear`）；`Scene::get_type` 接受 `u32` 与 `TypeId` 两种形式 | 3 个单测通过；全量 797 通过 |
| M1.7-b | 🟡 已落地五片：①Cfg try/switch 区域；②Registry 缓存与别名索引；③`Cfg.stmt_to_block`；④`Cfg.block_remap`/`for_of_spliced`；⑤`ArkClass` 方法索引；⑥`Scene.class_name_index`（`Vec<ClassId>`）与 `Scene.method_name_index`（`Vec<MethodId>`），访问器与推断消费者在边界转换；剩余 `Cfg.starting_*`/`entry_block` 等公开字段 | 815 测试通过、`scene`/`cfg`/`typeInference` parity 不变 |
| M1.7-c | 公共 API 切换（M5 冻结之后） | API 基线 + 迁移指南更新 |

每阶段都必须复跑 `cargo xtask check-all` 与 `cargo xtask parity`；IR 输出不得变化。

### 3. 明确不做

- 全局字符串 interner / 跨 Scene 缓存；
- 方法级或文件级独立 Arena；
- 现在就把全部 `u32/i32` id 换成 newtype；
- 在没有 profiling 证据时引入 SoA/CSR 或 `#[repr(C)]` 热结构。

---

## B. 统一 ID 设计

> 状态：提案，2026-12-17，尚未实现。
>
> 范围：Rust 核心中 IR/arena 使用的 `ValueId`、`StmtId`、`BlockId`、`TypeId` 及其缺席表示，以及
> `FileId`、`ClassId`、`FieldId`、`NamespaceId`、`MethodId` 的统一。
> 签名临时 ID 仍不进入本次统一范围。
>
> 关联：[layout-and-ids.md](layout-and-ids.md) 的 D2/D3、[practices.md](practices.md)、
> [baseline.md](baseline.md)。

### 1. 结论

- `base/ids.rs` 是 ID 类型的唯一定义来源。`base/ir.rs` 和 `graph/cfg.rs` 不再定义 `ValueId`、`StmtId`、`BlockId` 的裸 `u32` alias。
- 稠密 arena ID 使用一个通用包装 `Id<T>`，通过零大小的 marker 区分 `ValueId`、`StmtId`、`BlockId` 等 ID 域。
- `TypeId` 不是 arena 下标，保留独立的 `#[repr(transparent)]` 类型和位域语义，不并入 `Id<T>`。
- 内部缺席统一使用 `Option<Id<T>>` / `Option<TypeId>`。通过 `NonZeroU32` 的 niche 保持 4 字节，不回到裸 `u32` sentinel。
- 原始 `u32` 只允许出现在序列化、FFI/NAPI、旧 API 适配层；内部字段和函数签名使用强类型 ID。
- 所有布局约束用 `size_of` 测试锁住，而不是只写在注释里。

### 1.1 实现状态（2026-12-17）

已落地 A/B 阶段及 `FieldRefData` 的 optional 字段：

- `ids.rs` 已提供 `Id<T>`、`ValueId`/`StmtId`/`BlockId`、`TypeId`/`TypeKind`，以及 `FieldGenericId`、`TempFieldSigId`。
- `Id<T>` 与 `TypeId` 共享私有 `RawId(NonZeroU32)` 底层表示和通用 trait 实现，外层保留各自的类型语义。
- `FileId`、`ClassId`、`FieldId`、`NamespaceId`、`MethodId` 已切换为 `Id<T>`，不再使用独立的 `id_newtype!` 宏。
- `base/ir.rs`、`graph/cfg.rs` 的裸 `u32` alias 和 `ABSENT_*`/`opt_id`/`id_opt` 已移除。
- `LocalData`、`GlobalRef`、`FieldRefData` 的缺席字段已改为 `Option<Id<T>>`/`Option<TypeId>`。
- `ValueData` 24 B、`LocalData` 20 B、`FieldRefData` 16 B、`BinopExprData` 16 B 的宽度锁保持不变。
- `TypeId` 保持 32 位编码，formal/temp 分类互斥，`TypeKind` 已实现。

尚未落地 C 阶段：`TypeData`、`TypeCanonicalizer`、`Registry`、Scene、推断和输出中的大量 `type_id: u32` 仍是裸类型；签名临时 ID 仍保留原状。`cfg_builder` 等迁移期调用点暂时保留 `BlockIdArg`/`From<u32>` 兼容入口。

### 2. 现状

#### 2.1 同名两套定义

- [ids.rs](../../../rust/crates/arkanalyzer-core/src/base/ids.rs) 已定义带类型的 `ValueId`、`StmtId`、`BlockId`、`TypeId` 等 newtype，并明确不实现 `Deref`。
- [ir.rs](../../../rust/crates/arkanalyzer-core/src/base/ir/mod.rs) 同时定义：

```rust
pub type ValueId = u32;
pub type StmtId = u32;
pub const ABSENT_VALUE: ValueId = u32::MAX;
pub const ABSENT_STMT: StmtId = u32::MAX;
pub const ABSENT_ID: u32 = u32::MAX;
```

- [cfg.rs](../../../rust/crates/arkanalyzer-core/src/graph/cfg.rs#L5) 又定义了 `pub type BlockId = u32`，但同文件后续字段使用的是 `base::ids::BlockId`。
- 结果：`base::ir::ValueId` 是 `u32`，`base::ids::ValueId` 是 newtype；同一个概念在不同模块下不是同一个类型。`Cfg` 等结构还混用了两种 `BlockId`。

#### 2.2 缺席约定分散

- arena 字段用 `u32::MAX` sentinel。
- 部分字段用 `Option<u32>`。
- [ir.rs](../../../rust/crates/arkanalyzer-core/src/base/ir/mod.rs) 的 `opt_id` / `id_opt` 只接收裸 `u32`，不携带 ID 域信息。
- [ids.rs](../../../rust/crates/arkanalyzer-core/src/base/ids.rs#L8) 的宏统一 `#[derive(Default)]`：`ValueId::default()` 和 `StmtId::default()` 都是 0，而缺席值是 `u32::MAX`。0 对 arena ID 是合法下标，`TypeId` 的 0 则代表 `Unclear`。
- 签名字段还有 `i32` 的 `> 0`、`>= 0` 等不同判断。

#### 2.3 `TypeId` 分类不是互斥划分

[ids.rs](../../../rust/crates/arkanalyzer-core/src/base/ids.rs#L46-L57) 当前实现：

- `is_formal`：非零且 bit 30 为 0。
- `is_temp`：`>= TEMP_TYPE_BASE`。
- `is_unclear`：等于 0 或 bit 30 为 1。

因此 `0x8000_0000` 同时满足 `is_formal` 和 `is_temp`；`u32::MAX` 同时被判定为 temp 和 unclear。`is_temp` 的范围判断把保留值和 sentinel 都算进去了。

[type_canonicalizer.rs](../../../rust/crates/arkanalyzer-core/src/registry/canonicalize/type_canonicalizer.rs) 中，`TypeId` 的 0 映射到 temp 默认类型，`1..TEMP_TYPE_BASE` 映射到 formal 表，`>= TEMP_TYPE_BASE` 映射到 temp 表。它本质上是带 tag 的两段式句柄，不是 `ValueId` 那样的稠密下标。

#### 2.4 内存约束已经存在

[value_layout.rs](../../../rust/crates/arkanalyzer-tests/tests/value_layout.rs) 当前锁定：

- `ValueData` 24 B
- `LocalData` 20 B
- `FieldRefData` 16 B
- `BinopExprData` 16 B
- `InvokeExprData` 至少 72 B

[ir.rs](../../../rust/crates/arkanalyzer-core/src/base/ir/mod.rs) 的 sentinel 注释也明确说明了避免 `Option` 额外空间的意图。统一方案必须保持这些宽度，不能只做类型替换。

### 3. 目标设计

#### 3.1 单一来源

`base/ids.rs` 提供全部 ID 定义。`base/ir.rs` 只做导入或兼容期 re-export：

```rust
pub use crate::base::ids::{BlockId, StmtId, ValueId};
```

`base/ir.rs` 和 `graph/cfg.rs` 中的 `pub type ... = u32` 全部删除。`graph/cfg.rs` 的 `BlockId` 也来自 `base::ids`。

#### 3.2 `Id<T>`：同一套构造，不同 ID 域

```rust
#[repr(transparent)]
pub struct Id<T> {
    raw: NonZeroU32,
    _kind: PhantomData<fn() -> T>,
}

pub enum ValueTag {}
pub enum StmtTag {}
pub enum BlockTag {}

pub type ValueId = Id<ValueTag>;
pub type StmtId = Id<StmtTag>;
pub type BlockId = Id<BlockTag>;
```

- `raw` 保存 `index + 1`，`Id::get()` 返回 0-based 的原始 index。
- `PhantomData` 和 marker 类型都是零大小，`Id<T>` 与 `u32` 同为 4 B，alignment 同为 4。
- `Option<Id<T>>` 使用 `NonZeroU32` 的 niche，大小仍为 4 B；`None` 不占用额外 tag。
- `Id<T>` 不实现 `Deref`、算术运算或隐式跨域转换。
- `Id<T>` 不实现 `Default`。`Option<Id<T>>::default()` 是 `None`；需要“未初始化”的字段必须显式使用 `Option`。
- 对外构造首选 `Id::new(index) -> Option<Self>`。`u32::MAX` 不是合法 index，不能静默回绕。
- 迁移期保留 `From<u32> for Id<T>` 作为兼容入口，但非法 index 会 panic；新代码不应依赖这个入口。
- `From<Id<T>> for u32` 可以保留为读取原始下标的显式出口。

`IrArena::add_value` / `add_stmt` 等分配入口要把长度转换为 `u32` 时做 checked 转换。实际语料不可能接近 `u32::MAX`，但该不变量必须由构造入口保证，不能让 `as u32` 截断后产生一个“看起来合法”的 ID。

#### 3.3 缺席统一为 `Option`

内部字段统一从 sentinel 改为 `Option`：

```rust
original_value: Option<ValueId>,
declaring_stmt: Option<StmtId>,
instantiated_type: Option<TypeId>,
```

需要同步处理的还包括当前用 `ABSENT_ID` 表示缺席的非 ID 索引，例如 `IrArena::field_generics` 的索引。它们应使用对应 ID 域（如 `FieldGenericId`）的 `Option`，而不是继续保留裸 `u32` sentinel。

`ABSENT_VALUE`、`ABSENT_STMT`、`ABSENT_ID`、`opt_id`、`id_opt` 从内部 API 移除。若旧 JSON/NAPI 必须继续接受 `u32::MAX`，只在边界模块保留一个 raw sentinel 常量，并在进入内部时转换为 `None`。

当前已经是 `Option<u32>` 的 ID 字段可以直接迁移为 `Option<Id<T>>`；当前是 sentinel `u32` 的字段迁移为 `Option<Id<T>>` 后仍然保持 4 B，不会因为使用 `Option` 而变宽。

`ValueData::PhiExpr::arg_to_block` 这类 tuple 内的 block 下标也要使用 `BlockId`，不再以裸 `u32` 混在值结构里。

#### 3.4 `TypeId` 保持独立

`TypeId` 不是 `Id<TypeTag>`。它仍然是一个打包的 32 位句柄，但内部使用共享的 `RawId` 保存 `raw + 1`，从而让 `Option<TypeId>` 也占 4 B：

```rust
#[repr(transparent)]
pub struct TypeId(RawId);
```

对外 `TypeId::get()` 仍返回未加一的 raw `u32`。合法 raw 值域固定为：

| raw 范围 | 含义 |
|---|---|
| `0` | `Unclear`（默认/未定类型） |
| `1..TEMP_TYPE_BASE` | `Formal` |
| `TEMP_TYPE_BASE..2 * TEMP_TYPE_BASE` | `Temp` |
| `2 * TEMP_TYPE_BASE..=u32::MAX` | 保留或 wire 缺席值，不能构造为 `TypeId` |

`u32::MAX` 明确不是合法 `TypeId`。旧接口中的缺席值由 `Option<TypeId>` 或边界 raw 转换表达。

分类接口改为一个完整、互斥的 `TypeKind`：

```rust
pub enum TypeKind {
    Unclear,
    Formal,
    Temp,
}

impl TypeId {
    pub const fn kind(self) -> TypeKind;
    pub const fn is_formal(self) -> bool;
    pub const fn is_temp(self) -> bool;
    pub const fn is_unclear(self) -> bool;
}
```

- `is_formal` 只匹配 `Formal`。
- `is_temp` 只匹配 `Temp`，使用范围判断，不使用 `>= TEMP_TYPE_BASE` 把保留区也算进去。
- 对合法的 `TypeId`，`is_unclear` 保持原有语义，匹配 `Unclear | Temp`。
- `TypeKind` 只作为返回值计算，不存入 `TypeId` 或 `TypeData`。
- `TypeId::new(raw) -> Option<Self>` 拒绝保留区和 `u32::MAX`。迁移期保留的 `From<u32>` 对非法值 panic。`TypeId::default()` 手工实现为 raw 0 的 `Unclear`，不再 derive。
- `TypeId` 只验证位域，不验证该类型是否真的存在于当前 `TypeCanonicalizer`；存在性仍由 canonicalizer/Scene 的查询返回 `Option`。
- `TypeCanonicalizer` 仍负责 formal/temp 两段表到原始类型数据的映射，位运算集中在 canonicalizer 和 `TypeId::kind` 内部。
- 调用方不得对 `TypeId::get()` 的结果手写 `& TEMP_TYPE_MASK`、`>= TEMP_TYPE_BASE` 等位运算；分类只能走 `kind()`、`is_formal()`、`is_temp()`、`is_unclear()`。

**决策（2026-12-17）**：保留 32 位 TypeId 编码，不改为两个 `u16`。`TypeKind` 只在返回时计算；这样既保留每段约 `2^30` 个 ID 的容量，也不让调用方重新承担位域判断。

#### 3.5 共享 `RawId` 底层

`Id<T>` 和 `TypeId` 的 `NonZeroU32` 存储、`raw + 1` 编码、比较、排序、哈希和 `Option` niche 是同一套实现，抽成私有 `RawId`：

```rust
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct RawId(NonZeroU32);

impl RawId {
    const fn new(index: u32) -> Option<Self>;
    const fn get(self) -> u32;
}
```

- `Id<T>` 和 `TypeId` 都包装 `RawId`，都保持 4 B；`Option<Id<T>>` 和 `Option<TypeId>` 都保持 4 B。
- `Id<T>::new` 只负责 `index + 1` 的溢出检查；`TypeId::new` 先拒绝保留区，再使用 `RawId`。
- `TypeId::kind()`、`is_formal()`、`is_temp()`、`is_unclear()` 和 `TypeKind` 留在 `TypeId` 上。
- `TypeId` 的公共 trait 可以直接 derive；`Id<T>` 手写转发，因为对泛型 newtype 直接 derive 会引入不必要的 `T: Clone` 等约束。
- `RawId` 是私有实现细节，不进入公共 API，也不允许调用方通过它混用 ID 域。

因此 `TypeId` 和 `Id<T>` 共享底层表示与通用代码，但不会把 `TypeId` 变成 arena 下标，也不会绕过 `TypeId` 的保留区校验。

#### 3.6 边界规则

- `save/json.rs`、NAPI、FFI 的 wire format 不因内部 newtype 改变；raw ID 和缺席 sentinel 的映射留在这些模块。
- 边界转换使用 `id.get()` 和 `Option`，不能直接读取或转写 `NonZeroU32` 的内部编码。
- `Scene::get_type` 通过 `IntoTypeId` 同时接受 `TypeId` 和 raw `u32`；raw 非法值返回 `None`，不会触发 panic。新 API 使用 `TypeId`/`TypeId::new`。
- 所有内部 `.get()` 只用于索引 Vec/Map 或构造 wire value，不用于重新把 ID 变回裸 `u32` 存进业务字段。

### 4. 内存与布局影响

按当前 Rust 工具链，包装类型的尺寸预期如下：

| 类型 | 表示 | 大小 |
|---|---|---:|
| `u32` | 原始下标 | 4 B |
| `Id<T>` | `NonZeroU32` 保存 `index + 1` | 4 B |
| `Option<Id<T>>` | niche | 4 B |
| `TypeId` | `NonZeroU32` 保存 `raw + 1` | 4 B |
| `Option<TypeId>` | niche | 4 B |
| `TypeKind` | 只在栈上返回 | 1 B，不进入结构体 |

因此：

- 现有 `ValueData` 24 B、`LocalData` 20 B、`FieldRefData` 16 B、`BinopExprData` 16 B 的预算不变。
- 现有的 ID 类 `Option<u32>` 字段从 8 B 变为 4 B，可能带来小幅下降，但不能依赖这个收益来抵消其他字段增长。
- `InvokeExprData` 仍是重载荷并保持装箱；不会新增堆分配。
- `Vec<ValueId>`、`HashMap<ValueId, _>` 的元素大小和 hash 输入宽度不变。
- `TypeId` 仍然是一个 4 B 的打包句柄，不引入 enum discriminant。

必须在测试中新增：

```rust
const _: () = assert!(std::mem::size_of::<ValueId>() == 4);
const _: () = assert!(std::mem::size_of::<Option<ValueId>>() == 4);
const _: () = assert!(std::mem::size_of::<TypeId>() == 4);
const _: () = assert!(std::mem::size_of::<Option<TypeId>>() == 4);
const _: () = assert!(std::mem::size_of::<LocalData>() == 20);
const _: () = assert!(std::mem::size_of::<FieldRefData>() == 16);
const _: () = assert!(std::mem::size_of::<BinopExprData>() == 16);
```

若某个平台或编译器版本不满足 niche 断言，应立即停止迁移，而不是退回普通 `Option<Id<T>>` 导致结构体膨胀。

### 5. 影响

#### 5.1 正确性

- 编译期阻止 `ValueId` 传给 `StmtId` 参数，也阻止裸 `u32` 直接进入内部 API。
- 删除同名两套定义，消除 `base::ir::ValueId` 与 `base::ids::ValueId` 的选择歧义。
- `TypeId` 的 formal/temp 判定变为互斥（`is_unclear` 按原语义覆盖 `Unclear | Temp`），修复 `0x8000_0000` 和 `u32::MAX` 被错误分类的问题。
- 缺席值不再与合法的 0 号 ID 混淆；`Default` 不再悄悄产生一个合法 ID。

#### 5.2 内存

- 设计目标是零增长；在 niche 断言成立时，`Id<T>` 和 `Option<Id<T>>` 都不比当前 sentinel 字段宽。
- 不使用 niche 的普通 `Option<Id<T>>` 是 8 B，会把 `LocalData`、`FieldRefData` 等撑大，方案明确禁止。
- `Option<TypeId>` 只有在新 `TypeId` 的 `NonZeroU32` 表示下才是 4 B；直接包装普通 `u32` 会变成 8 B。
- `TypeKind` 不进入存储，不增加 `TypeData` 或 `ValueData` 的宽度。

#### 5.3 性能

- newtype、`PhantomData`、`#[repr(transparent)]` 都不产生运行时存储开销。
- 读写时增加 `index + 1` / `raw - 1` 的加减，通常被内联和优化；不引入额外分支或堆分配。
- 删除 `StmtId::new(stmt)`、`.get()` 等边界转换后，`cfg` 和 builder 的代码路径可能更短。
- 不把此改造当作性能优化；验收以布局不变和 parity 为准。

#### 5.4 源码与 API 影响

按核心 crate 源码粗略统计（包含定义和调用，非精确改动行数）：

- `ValueId` 约 172 处，`StmtId` 约 173 处，分布在 16 个源文件。
- `ABSENT_ID` / `ABSENT_VALUE` / `ABSENT_STMT` 约 67 处，分布在 11 个源文件。
- `base::ids::` 约 86 处。

具体影响：

- `base/ir.rs` 的所有 IR 结构字段、`IrArena` 方法签名、`StmtKind`、`ValueData` 相关方法都要从裸 `u32` 改为对应 ID 类型。
- `base/ir.rs` 的 `ABSENT_*`、`opt_id`、`id_opt` 从内部 API 删除。
- `graph/cfg.rs` 的裸 `BlockId` alias 删除，字段统一为 `base::ids::BlockId`；`stmt_to_block`、`block_remap`、switch/for-of/try 等结构中的 ID 也要统一。
- builder、CFG builder、`value_transformer`、`inference`、`view_tree_builder`、PTA adapter 等当前大量显式 `StmtId::new` / `BlockId::new` 的位置，会变成直接传值或只保留一次边界转换。
- `ids.rs` 的 arena ID `new` 已改为返回 `Option`；`From<u32>` 仅作为会 panic 的迁移兼容入口保留。`Default` 已从 `ValueId`/`StmtId` 移除。
- `Scene::get_type` 已改为 `impl IntoTypeId`，raw `u32` 非法值返回 `None`，不会触发 `From<u32>` 的 panic。
- `TypeId`/`TypeData`/`TypeCanonicalizer` 内部的裸 `type_id: u32` 数量远多于显式 `TypeId` 调用；这是比 `ValueId`/`StmtId` 更大的一批迁移，不能混在第一批里机械替换。
- `base::ir`、`base::type` 中的相关字段大多是 `pub`，B/C 的字段切换本身就是 Rust 公共 API 破坏。现有 [layout-and-ids.md](layout-and-ids.md) 的 D2 要求公共 API 冻结后再切换：本方案需要项目明确提前解冻这些 IR/类型字段，或者把字段切换后移到 M5 之后；不能把它描述成“纯内部改造”。若不能接受公开字段变化，只能先落 A 和边界适配。

#### 5.5 序列化、NAPI 与 FFI

- wire format 保持 raw 数字，不暴露内部 `+1` 编码。
- `None` 与 `u32::MAX`（或现有格式中的 `null`）的对应关系在边界显式实现；内部不再用 sentinel 判断。
- `save/json.rs` 中 `reference == ABSENT_VALUE` 一类判断改为 `Option` 模式匹配。
- 需要增加 raw ↔ typed 的 round-trip 测试，尤其是 `None`、0 号 ID、最大合法 ID 和 `TypeId` 的保留区。

#### 5.6 测试与构建

- 增加 ID 尺寸、alignment、`Option` niche、TypeId 分类边界和 compile-fail/API 使用约束测试。
- 复用 [value_layout.rs](../../../rust/crates/arkanalyzer-tests/tests/value_layout.rs) 的宽度锁，并补充 `Id`/`TypeId` 自身断言。
- 每阶段运行 `cargo test -p arkanalyzer-core --test ids`、`cargo test -p arkanalyzer-tests --test value_layout`，以及 `cargo xtask check-all`、`cargo xtask parity`。
- IR 文本、JSON、NAPI 输出必须保持不变；parity 差异不能以“类型更安全”为理由接受。

#### 5.7 不在本方案内

- `FileId`、`ClassId`、`FieldId`、`NamespaceId`、`MethodId` 已从独立的 `i32`/`u32` newtype 切换为 `Id<T>`；对应的公开 raw 适配仍需兼容评审。
- 不改变签名临时 ID 的 `i32`/`u32` 表示。
- 不引入 SoA/CSR、全局 interner 或 `#[repr(C)]` 热结构。
- 不为了统一 ID 而改变 arena 生命周期或跨方法引用模型。

### 6. 迁移阶段

| 阶段 | 内容 | 主要影响 | 验收 |
|---|---|---|---|
| A 基础设施 | ✅ 已引入 `Id<T>`、`NonZeroU32` 表示和新的 `TypeId`；增加尺寸/分类测试 | `ids.rs`、`tests/ids.rs`、layout 测试；TypeId 的直接调用点 | 编译通过；size/niche/分类断言通过；不改变 IR |
| B IR arena ID | ✅ 已将 `ValueData`、`StmtKind`、`LocalData`、`FieldRefData`、`InvokeExprData`、`IrArena`、`Cfg` 的 Value/Stmt/Block ID 和已识别缺席字段切换为 typed `Id`/`Option`；删除 `ir.rs`/`cfg.rs` 裸 alias 和内部 sentinel | 16 个核心源文件、约 345 处 Value/Stmt 引用、约 67 处 sentinel；builder/CFG/inference 边界转换；**公开 IR 字段变化需公共 API 评审** | `check-all`、`parity`、size 断言、JSON 快照不变 |
| C TypeId 全量 | ⏳ 将 `TypeData`、`TypeCanonicalizer`、`Registry`、Scene/推断/输出中的裸 `type_id` 改为 `TypeId`；启用严格校验和 `TypeKind` | 类型/推断/输出面大于 B；公开 API 和 raw 入口需适配 | TypeId 边界测试、JSON/NAPI round-trip、`parity` |
| D 其余公共 API | 模型 ID 已统一为 `Id<T>`；`Scene`/模型签名等剩余公开入口待 M5 冻结后切换，必要时保留 deprecated raw 适配 | 外部 Rust 调用方、文档、示例 | API 基线、迁移指南、全量回归 |

阶段 B 和 C 不应混在一个提交里。阶段 B 先完成 arena ID，阶段 C 再处理 TypeId，否则 diff 很难审查，`ValueData` 的布局变化也会被误归因。

### 7. 备选与风险

#### 7.1 备选：保留 sentinel 的 `MaybeId<T>`

如果必须保留无校验的 `From<u32>`，或者现有 wire 代码要求 sentinel 作为可直接存储的值，可以退回：

- `Id<T>` 仍为 4 B 的普通 newtype；
- optional 字段用 4 B 的 `MaybeId<T>`，内部仍存 `u32::MAX`；
- `Option<Id<T>>` 只出现在 API 边界，禁止进入紧凑结构；
- `TypeId` 使用 `MaybeTypeId` 表达缺席。

该备选兼容性更好，但 `Option` 不再统一，且调用方仍可能绕过 `MaybeId` 使用 8 B 的 `Option<Id<T>>`。因此首选 niche 方案；若采用备选，size 测试必须覆盖 `MaybeId`，并明确禁止普通 `Option<Id>` 字段。

#### 7.2 主要风险

- **结构体变宽**：普通 `Option<Id<T>>` 或普通 `Option<TypeId>` 会把 4 B 变成 8 B。缓解方式是静态断言和 CI。
- **构造 API 变严格**：`new`/`From<u32>` 改为 fallible 会影响现有调用和外部 API。可在兼容期保留 raw 入口，但不能在内部重新引入裸 `u32` 字段。
- **TypeId 保留区数据**：严格拒绝 `>= 0x8000_0000` 后，旧数据中若有异常 TypeId 会从“默默得到 None”变成显式错误。先审计快照和 JSON 语料，再启用拒绝。
- **wire 编码误用**：内部 `NonZeroU32` 的 `+1` 编码不能直接序列化；所有适配器必须调用 `get()` 或 `Option` 转换。
- **迁移范围过大**：TypeId 的裸 `u32` 渗透在 TypeData、Registry、推断和输出中，完整迁移的审查成本远高于 ValueId/StmtId。按阶段拆分，避免一次性替换。

#### 7.3 已否决：两个 `u16` 表示 TypeId

已评估用一个 `u16` 作 tag、另一个 `u16` 作 index 的 4 B 表示，结论是不采用：

- 每段索引最多 16 位，formal/temp 各约 65,535 个有效值，远小于当前每段约 `2^30` 的容量；现有 `scene_board_ext` 的 `type.formal` 已占 41.4 MB，65,536 上限很可能不够。
- `struct { tag: u16, index: u16 }` 本身是 4 B，但 `Option` 会变成 6 B；只有改成带 `NonZeroU16` payload 的枚举才可能保持 `Option` 为 4 B，而且 alignment 会从 4 变为 2，可能改变外围结构布局。
- 32 位 TypeId 已经是 4 B，改成两个 `u16` 没有内存收益，只增加容量风险。

只有先在最大语料上统计并证明 formal/temp 各自长期低于 65,535，才考虑重新评估该方案；届时也必须使用带 niche 的枚举表示并补充布局断言。

### 8. 验收标准

- `base/ir.rs`、`graph/cfg.rs` 不再定义 ID 的裸 `u32` alias。
- 内部字段不再以 `ABSENT_*`、`opt_id`、`id_opt` 或裸 `u32` sentinel 表示 ID 缺席。
- `ValueId`、`StmtId`、`BlockId`、`TypeId` 的尺寸和 `Option` 尺寸断言全部通过。
- `ValueData` 24 B、`LocalData` 20 B、`FieldRefData` 16 B、`BinopExprData` 16 B 及现有模型宽度锁不变。
- `TypeId` 的 0、formal 边界、temp 边界、保留区和 `u32::MAX` 分类测试全部通过，`is_formal` 与 `is_temp` 不再重叠。
- `TypeId` 保持 32 位编码；调用方不直接做 TypeId 位运算；两个 `u16` 方案不进入实现。
- JSON/NAPI raw 格式 round-trip 不变，IR 文本和快照 parity 不变。
- 全量测试、`cargo xtask check-all` 和 `cargo xtask parity` 通过。
