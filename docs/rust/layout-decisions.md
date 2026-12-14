# 内存布局与 ID 决策（M1.7）

> 状态：决策稿，2026-12-14。输入是 [memory-baseline.md](memory-baseline.md) 的 P0 profiling 结果与
> [memory-optimization-rust-vs-ts.md](memory-optimization-rust-vs-ts.md) 的 S1–S8 草案。
> 目的：先把**不可逆**的布局决策定下来，再决定 SoA/CSR、字符串驻留、ID newtype 的实施范围。

## 0. 实测事实

- `viewtree`（304 文件）端到端 1.76 s，其中 SDK 构建 ~0.82 s、项目构建 ~0.2 s、`inferTypes` ~0.62 s；
- 经过类名/方法名/别名索引后，推断时间主要花在 `infer:class`（每趟 ~180 ms）与少量解析 pass，
  已经看不到“布局”层面的热点；
- 峰值 RSS ~33 MB（SDK 占大头）；源码默认懒读后，`scene` 下降 13%、`viewtree` 下降 10%；
- 仓库内最大语料 49 个文件，3.5 的 `scene_board_ext`（11,663 文件）仍需 HomeGraph 侧数据才能验证。

结论：**当前瓶颈是查表与解析，不是数据布局**。布局改造的收益必须等推断/构建 profile 变化后再评估。

## 1. 决策

### D1：Arena 边界

- 保持 **每个 `Scene` 一个 `IrArena` + 一个 `cfgs: Vec<Cfg>`**，不为方法级/文件级引入独立 Arena。
- Arena 生命周期与 `Scene` 绑定；`Scene::clear()` 重建全部存储。
- 理由：跨方法引用（`MethodSignature`、`ValueData`、`TypeData`）都按全局 id 寻址，拆分 Arena 只会把
  跨区引用变成“带所有者的 id”，收益不足以抵消复杂度。
- 若未来需要增量构建，先做**模块级驱逐**（M4.2 已落地 `dispose_module`），不拆 Arena。

### D2：ID newtype

- 采用 `Idx` 风格 newtype，但**分两步**：
  1. 先在新 API 与内部热点结构中使用（`TypeId(u32)`、`StmtId(u32)`、`ValueId(u32)`、`BlockId(u32)`、
     `FileId(i32)`、`ClassId(i32)`、`MethodId(u32)`、`FieldId(i32)`、`NamespaceId(i32)`），由 `From/Into` 与
     现有 `u32/i32` 互转；
  2. 等公共 API 冻结（M5）后再把 `Scene`/模型签名切换为 newtype。
- **不做**全仓一次性替换：当前 `u32` id 出现在约 40 个公开方法上，机械替换会让 diff 淹没真实改动，
  且 Rust 的强类型收益在“同一函数内多个 id 并存”的场景才明显。
- 约定：newtype 只允许 `new`/`get`/`From`/`Into`，不实现 `Deref` 到裸 id，避免隐式互转。

### D3：TypeId 两段式

- 现状：正式类型 id 从 1 开始，临时类型 id = `TEMP_TYPE_BASE + idx`（`TEMP_TYPE_BASE = 1 << 30`），
  `is_unclear(id)` 为 `id == 0 || (id & TEMP_TYPE_MASK) != 0`。
- 决定：**保持两段式**，并把 `is_unclear` 作为唯一判定入口，禁止在业务代码里手写位运算。
- newtype 落地时提供 `TypeId::is_formal()` / `TypeId::is_temp()`；temp 段内再区分方法与类的规则不变。

### D4：字符串 / Symbol

- **暂不做字符串驻留**，也不引入全局 `Symbol`。理由：
  - 源码默认懒读后，长文本已不常驻；
  - 名字（类名/方法名/字段名）在索引里出现多次，但当前 RSS 只有 ~33 MB，收益无法测量；
  - 全局 interner 会引入跨 Scene 生命周期问题（`Scene::clear()` 无法回收）。
- 若后续 profile 显示字符串分配占比 > 15%，按「per-Scene interner + `Symbol(u32)` + 名字表」方案实现，
  且只在 `IrArena`/`Cfg` 内部使用，不改变公共 API 的 `&str/String`。

### D5：AoS vs SoA / CSR

- **暂不引入 SoA/CSR**。当前 `inferTypes` 的剩余成本是“字段/方法查找 + 少量签名克隆”，不是顺序扫描；
  在索引化之后，SoA 的缓存收益没有数据支撑。
- 触发条件（任一满足再做）：
  1. `infer:class` 或构建阶段被 profile 证明 > 50% 时间在顺序遍历 `ir_arena.values/stmts`；
  2. 万级工程 RSS 门禁逼近，且快照显示布局本身（而非字符串/模型）占 > 40% 峰值。
- 届时优先做 `stmts` 的 SoA（`kind`/`op1`/`op2`/`extra` 分列），`values` 保持 AoS。

### D6：临时索引的生命周期

- 构建期 `stmt_to_block`、`block_remap` 在收尾释放（已实现），仅保留起始块缓存；
- 推断期索引（`class_name_index`、`method_name_index`、`type_alias_index`、`class_type_id_cache`）
  在 `infer_types` 开始时重建，模型增删时失效（`remove_*` 已清空对应索引）；
- 这些索引**不得**进入公共 API 的可变字段，后续若需要导出，改成 `pub fn` 只读查询。

## 2. 迁移阶段与验收

| 阶段 | 内容 | 验收 |
|---|---|---|
| M1.7-a | ✅ `base/ids.rs` 已落地（`TypeId/StmtId/ValueId/BlockId/MethodId/FileId/ClassId/FieldId/NamespaceId` + `From/Into`，`TypeId` 提供 `is_formal/is_temp/is_unclear`）；`Scene::get_type` 接受 `u32` 与 `TypeId` 两种形式 | 3 个单测通过；全量 797 通过 |
| M1.7-b | 🟡 已落地四片：①`Cfg` 的 `TryRegion`/`SwitchRegion`（`BlockId`/`ValueId`）；②`Registry` 三张缓存表与 `Scene::type_alias_id`；③`Cfg.stmt_to_block`（`StmtId→BlockId`）；④`Cfg.block_remap`（`BlockId→BlockId`）与 `for_of_spliced`（`BlockId→usize`）；转换集中在容器边界，热路径仍用 `u32` 索引；剩余 `IrArena` 的 `starting_*`/`entry_block` 与 name→id 索引值类型 | 807 测试通过、`scene`/`cfg`/`typeInference` parity 不变 |
| M1.7-c | 公共 API 切换（M5 冻结之后） | API 基线 + 迁移指南更新 |

每阶段都必须复跑 `cargo xtask check-all` 与 `cargo xtask parity`；IR 输出不得变化。

## 3. 明确不做

- 全局字符串 interner / 跨 Scene 缓存；
- 方法级或文件级独立 Arena；
- 现在就把全部 `u32/i32` id 换成 newtype；
- 在没有 profiling 证据时引入 SoA/CSR 或 `#[repr(C)]` 热结构。
