# Rust 内存优化实践

> 目的：按已经测到的峰值下降，把同一手法收成一章。完整方案总表（已落地、待实施、退回）
> 见第 11 章；理论方案空间见 [optimization-rust-vs-ts.md](optimization-rust-vs-ts.md)（S1–S8），
> 已经否掉的布局在 [layout-and-ids.md](layout-and-ids.md)，历次数字在
> [baseline.md](baseline.md)。
>
> 章节按该手法自己那次测量的进程峰值下降排列。分次落地的手法取其中最大的一次，
> 不把不同基线上的差值相加。第 8 章还没有同量级的峰值账。第 9 章是记账、验收和测过退回的项。第 11 章汇总全部内存与性能优化方案。
>
> 口径：下文的 MB 与 `perf_scene` 报告一致，1 MB = 1,048,576 字节。
> 两套样本不要混读。`scene_board_ext` 在前几章指
> `/Users/sunbo/code/knowlegebase/scene_board_ext`（2026-12-16，11,663 个文件）。
> 那次结束时 RSS 4775 MB，进程高水位 4847 MB，分类对象 4173 MB；值 1067 万、语句 547 万、
> 方法 45.3 万、CFG 40.0 万，调用约 199 万。
> `scene_board` 是 `tests/samples/perf/fixtures/scene_board`（2026-12-17，10,421 个文件）。
> 窄槽那次峰值是 3516.2 MB（`20261217-102803`），分类合计 2027.1 MB。
> 操作数位置收成 arena 之后，`cargo xtask profile scene_board` 在第一百八十九轮是
> 3104.6 MB（50.33 s）。第一百九十一到第二百零四轮落在 3089–3153 MB，第二百零四轮是 3151.3 MB（50.63 s）。
> 第 217 轮（worktree `r6-wt-217`，baseline 第二百零六轮，`70bef261`）把 `scene_board` 峰值压到
> 2969.8 MB（58.94 s），首次低于旧 HomeGraph 预算 3067.6 MB。同窗口 3200.5 → 2995.3 MB（−205.2 MB，−6.4%）。
> 这是 fixture 上的 `scene_board`，和 2026-12-16 那次 `scene_board_ext` 的 4847 MB 高水位是两套样本。
>
> 当前宽度锁在 `value_layout.rs`（2026-12-19 第 1–6 轮后）：`ValueData` 16 B、`LocalData` 12 B、
> `FieldRefData` 8 B、`BinopExprData` 16 B（`ValueData` 中以 `Box` 持有）、`UnaryOperator` 1 B、
> `InvokeExprData` ≤ 72 B（实测 56 B）、`SharedStr` 8 B、`Stmt` 24 B、`StmtCommon` 12 B、
> `StmtKind` 12 B、`BasicBlock` 64 B、`EdgeList` 16 B、`Option<EdgeList>` 16 B、`Cfg` 112 B、
> `ArkBody` ≤ 64 B。`ArkMethod` < 624、`ArkClass` < 472。
>
> `baseline.md` 里的「第 N 节」指重排前的章节：1 记账、2 枚举装箱、3 冷字段、4 Vec 尾巴、
> 5 深拷贝、6 签名第二份、7 窄表示、8 侧表、9 `None` 洞、10 名字一份、11 `size_of`、
> 12 丢掉数据、13 验收、14 不做、15 `inferTypes` 临时分配。

| 章 | 手法 | 已测量的下降 | 状态 |
|---|---|---|---|
| 1 | 冷载荷装箱，热槽只留指针 | 峰值 7049 → 5801 MB（−1248 MB） | 已落地。普通边后来收成 `EdgeList`，峰值再 −18.7 MB |
| 2 | 长寿 `Vec` 按阶段收口 | 峰值 5430 → 4395 MB（−1035 MB） | 已落地 |
| 3 | 热路径不复制工作集 | 单次最大是方法体 `Arc`：5801 → 5102 MB（−699 MB） | 已落地。静态调用仍每轮克隆方法名 |
| 4 | 热槽改成对齐得上的窄表示 | 峰值 4106 → 3720 MB（−386 MB）；分类 −214 MB | 已落地。`ValueData` 仍是 24 B |
| 5 | 多次小分配收成一张表 | 峰值 3384.1 → 3032.5 MB（−351.6 MB） | 操作数位置已落地。调用侧表仍退回（−57 MB，多 43 s） |
| 6 | 签名共享一份快照 | 同窗口 3200.5 → 2995.3 MB（−205.2 MB）；`scene_board` 峰值 2969.8 MB | 第 217 轮已落地，首次低于 3067.6 MB 预算。直接删掉调用上的签名仍不做 |
| 7 | 归属盖在语句上，删掉第二张表 | 峰值 3230.5 → 3107.2 MB（−123.3 MB） | 已落地。两轮 profile 相减，不是同窗口对照 |
| 8 | 丢掉下一阶段不用的数据 | `dispose_module` 后 RSS 不回落 | 模块级 streaming/dispose/archive 已落地（10.2）；方法体级未落地（P1） |
| 9 | 记账、验收、测过不做 | — | 流程 |
| 10 | 结构收口后的 2.5G 内存收口 | 2,892.7 → 2,461.8 MB（−431 MB） | 已落地；含临时签名退休、retained-state 压缩、ArkBody/SharedStr 窄化和推断索引释放 |

## 1. 冷载荷装箱，热槽只留指针

枚举每个槽都是最宽变体的宽度。调用只占值数量的 18.6%（199 万 / 1067 万），三个调用变体却把内联的 `InvokeExprData`（当时 160 B）抬进每一个槽。空 `Vec`、空 `IndexMap`、空 `HashMap` 同样：多数对象不使用，槽里仍付整份头。

`Box` 的指针非空，`Option<Box<_>>` 用空指针表示没有。稀有或构建结束就空的大字段放进盒子，热槽只留一个指针。读的时候多一次解引用。getter 签名不变，从盒子里读。

调用装箱是这一章测到的峰值：`scene_board_ext` 从 7049 MB 降到 5801 MB（−1.25 GB），墙钟从 935 s 降到 886 s。当时 `ValueData` 从 168 B 收到 72 B，每个槽少 96 B。160 B 的载荷只在创建那 199 万次调用时分配一次。载荷后来收到 88 B，见第 6 章；槽仍是一个 `Box`。

```rust
// rust/crates/arkanalyzer-core/src/base/ir.rs
InstanceInvokeExpr { base: ValueId, invoke: Box<InvokeExprData> },
StaticInvokeExpr { invoke: Box<InvokeExprData> },
PtrInvokeExpr { ptr: ValueId, invoke: Box<InvokeExprData> },
PhiExpr {
    args: Box<Vec<ValueId>>,
    arg_to_block: Box<Vec<(ValueId, u32)>>,
},
```

`used_stmts` 从未被写入。空 `Vec` 的三个字是 24 B，内联在每个 `LocalData` 上时它决定枚举宽度。字段挪到 `IrArena::used_stmts` 之后，这张表现在是空的，NAPI 的 `getUsedStmts` 仍返回空列表。

方法上的冷表和构建期 CFG 映射用同一条规则。`captured_globals` 多数方法一直是空的。`ArkMetadata` 内部是 `IndexMap`，多数类、方法、字段没有注释。`Cfg` 上还留着两张构建期映射，构建结束是空的；`clear` 加 `shrink_to_fit` 只放掉桶，`HashMap` 表头仍留在每个 `Cfg` 里。`LazyHashMap` 包一层 `Option<Box<HashMap>>`，`release()` 把盒子丢掉。代码注释仍写每个 `Cfg` 少 120 B、40 万个 CFG 约 48 MB 的槽；那是三张表都在时的算法。`stmt_to_block` 后来整张删掉，见第 7 章。

```rust
// rust/crates/arkanalyzer-core/src/model/ark_method.rs
pub captured_globals: Option<Box<IndexMap<String, u32>>>,

// rust/crates/arkanalyzer-core/src/model/ark_base_model.rs
pub metadata: Option<Box<ArkMetadata>>,

// rust/crates/arkanalyzer-core/src/graph/cfg.rs
pub struct LazyHashMap<K, V>(Option<Box<HashMap<K, V>>>);
pub block_remap: LazyHashMap<BlockId, BlockId>,
pub for_of_spliced: LazyHashMap<BlockId, usize>,
```

`build_scene_from_project_dir_finish` 在构建结束调用 `release()`。`build_scene_by_module` 仍是 `clear()` 加 `shrink_to_fit()`：槽里已经是指针，空表的盒子还在堆上。异常边用的是同一手法，`exceptional_successor_blocks` / `exceptional_predecessor_blocks` 已是 `Option<Box<Vec<BlockId>>>`。

普通前驱和后继用同一条规则的另一种切法。`EdgeList` 是 `Empty | One(BlockId) | Many(Box<Vec<BlockId>>)`，16 B。没有边和一条边留在枚举里，两条以上才分配。`Option<EdgeList>` 仍是 16 B。`BasicBlock` 从 96 B 收到 80 B。`scene_board`（第一百八十四轮 → 第一百八十五轮）峰值 3107.2 → 3088.5 MB（−18.7 MB），墙钟 49.97 → 48.69 s。这次远小于调用装箱，不单列一章。`Many` 仍付一个 `Box` 头；构建期要 `push` 和 `remove`，所以不改成 CSR，见第 9 章。

```rust
// rust/crates/arkanalyzer-core/src/graph/edge_list.rs
pub enum EdgeList {
    Empty,
    One(BlockId),
    Many(Box<Vec<BlockId>>),
}
```

语句上稀有的大变体同样装箱。`Dummy` 的标记是 `Box<SharedStr>`，`AliasTypeDefine` 的载荷是 `Box<AliasTypeDefineData>`，`StmtKind` 收到 16 B。这一步和操作数位置表一起量，峰值记在第 5 章。

规则：

- 数量少、结构大的变体装箱。数量最多的变体决定还要不要继续瘦槽。
- 空和一条可以放进枚举判别式的，不要为它们做堆分配。两条以上再装箱。
- 构建结束就空的表，收成 `Option<Box<_>>`，结束时写成 `None`，用到再分配。
- 改完用 `size_of` 断言锁住宽度。变宽就让测试失败。先拆字段的 `size_of` 和 `align_of`，填充不在任何字段的宽度里，先装箱会把填充当成表头去改。

## 2. 长寿 Vec 按阶段收口

`Vec` 在长度超过容量时把容量翻倍。停在刚过容量一半的时候，大约一半的 slab 是空的。`shrink_to_fit` 把容量收到 `len`，下一次 `push` 在 `len == capacity` 时再次翻倍。`reserve(n)` 需要增长时仍按翻倍取新容量；`reserve_exact(n)` 只补到 `len + n`。

收口时机改之前，`ir.values` 的空尾巴是 724 MB，`model.method` 268 MB，`sig.method.temp` 约 105 MB。`ir.values` 那一步把 `scene_board_ext` 的峰值从 5430 MB 收到 4395 MB：先让 post-build 里会 `add_value` 的几步跑完，再 `shrink_to_fit`，然后只多留八分之一。推断后来大约 6 万次 `add_value` 落在这八分之一里，不会把 1061 万翻成 2122 万。

```rust
// rust/crates/arkanalyzer-core/src/scene.rs
self.ir_arena.values.shrink_to_fit();
self.ir_arena.values.reserve_exact((self.ir_arena.values.len() / 8).max(1024));
```

按 `vec holes` 的 `bound` 分三种，代码里都已按这个分：

- `exact`：创建时长度已经在手里。实参列表和参数列表用 `Vec::with_capacity(len)`。`Vec::clone` 按 `len` 分配；从空 `Vec` 开始 `push` 时，翻倍出的空位留在这个向量上，放进签名之后会一直留到场景结束。
- `phase`：构建返回后不再 `push`。语句、场景级 `cfg` 和各张签名表在构建末尾 `shrink_to_fit`。推断里没有 `add_stmt`、`cfgs.push`、`set_model`。`ir.values` 不属于这一类，所以它的收口留八分之一余量。
- `open`：最终数量事先不知道，推断还会追加。临时签名的 `register` 在容量用尽时按当前长度的八分之一 `reserve_exact`，并且夹在 1,024 和 `TEMP_LIST_BATCH`（65,536）之间。空尾巴停在最后一批里。

### 这次还剩的空尾巴

`scene_board` 推断结束之后的 `vec holes`。空尾巴合计 44.3 MB。`hole%` 已经是 0 的行保持现状，包括全部 `phase`、全部 `exact`，以及 `sig.method.temp`、正式签名表和类型表。`cfg.blocks` 与 `cfg.block_order` 也已经贴着 `len`，记账上的 `open` 应改成 `phase`：构建末尾已经 `shrink_to_fit`，推断不再 `push`。

| Vec | 向量数 | 均长 | 均容 | 空尾巴 | hole% | 处理 |
|---|---:|---:|---:|---:|---:|---|
| `ir.values` | 1 | 1067 万 | 1194 万 | 28.8 MB | 10.6 | `infer_types` 返回前 `shrink_to_fit`。构建期的八分之一余量保留 |
| `block.stmts` | 69.1 万 | 7.8 | 11.3 | 9.3 MB | 31.3 | `build_cfg` 返回前和边一起收口，`bound` 为 `phase` |
| `block.preds` | 28.7 万 | 1.28 | 4.0 | 2.9 MB | 67.7 | 2026-12-17 的 `Vec` 尾巴。2026-12-18 改成 `EdgeList`，见第 1 章 |
| `block.succs` | 25.0 万 | 1.44 | 3.8 | 2.3 MB | 62.4 | 同上 |
| `sig.class.temp` | 1 | 14.0 万 | 15.8 万 | 0.7 MB | 11.1 | `infer_types` 返回前 `shrink_to_fit`。增长仍按最后一批 |
| `sig.field.temp` | 1 | 3.5 万 | 3.9 万 | 0.3 MB | 10.8 | 与类临时签名同一处 |

`ir.values` 的 10.6% 就是留下的那八分之一，再减去推断实际追加的大约 6.6 万个值。构建期不要把余量改小。`infer_types` 的最后一个 `add_value` 在函数返回前的那次 `shrink_to_fit` 之前。单独跑 SSA 时会再 `add_value`，下一次 `push` 会把值表翻倍。

`Cfg::shrink_block_vecs` 在 `build_cfg` 返回前收语句、前驱和后继。语句仍是 `Vec`：均长 7.8，是构建期从空 `Vec` `push` 留下的翻倍尾巴，推断不改这张向量。前驱均长 1.28、后继均长 1.44 的那两行是改 `EdgeList` 之前的账。长度为 0 和 1 的边现在留在枚举里。`Many` 上的 `shrink_to_fit` 仍会调用。

不要先分配一份紧凑副本再释放旧的。两份同时活着时，高水位会再抬高一份。原地缩小才不会先冲高水位。

哈希表按 2 的幂和装载因子分配，空桶不是这条尾巴。`vec holes` 不统计它们。`len` 里面的 `None`（退役的临时签名）也不是尾巴，见第 6 章。

## 3. 热路径不复制工作集

推断要多次扫全部类和方法。克隆把方法体、签名、方法名和候选向量再分配一遍；函数结束时对象没了，页还在 RSS 里，下一轮同样大小的分配不会把这些页用回去。这一章是三件事：能共享的用 `Arc`，只读的借引用或留下标，每轮都重建的缓冲留着容量。

单次测到的最大峰值下降是方法体改成 `Arc`：`scene_board_ext` 从 5801 MB 降到 5102 MB，`inferTypes` 从 332 s 降到 303 s。`Arc` 的克隆只增加引用计数。`get_body` 仍返回 `Option<&ArkBody>`。写入走 `Arc::make_mut`：引用计数为 1 时直接拿可变借用，大于 1 时才复制这一份。写时复制由 `ark_method::tests::cloned_method_shares_body_until_written` 守住。调用上的签名快照后来用同一条 `make_mut` 规则共享，峰值记在第 6 章，不和这一次相加。

```rust
// rust/crates/arkanalyzer-core/src/model/ark_method.rs
pub body: Option<std::sync::Arc<ArkBody>>,

pub fn get_body(&self) -> Option<&ArkBody> {
    self.body.as_deref()
}
pub fn get_body_mut(&mut self) -> Option<&mut ArkBody> {
    self.body.as_mut().map(std::sync::Arc::make_mut)
}
```

`finalize_void_returns` 曾经为了读 body、CFG 和修饰符把每个方法 `cloned()` 出来。判断结果是一个 `bool`，共享借用结束之后再 `get_mut` 改签名。`void-returns` 从 77 ms 降到 34 ms。这次克隆发生在峰值已经形成之后，进程高水位基本停在当时的 5.43 GB。

后面几次是在 `scene_board` 上、名字共享之后接着量的。候选和下标这一刀：峰值 4648.9 → 4343.2 MB（−306 MB），分类合计不变。`finalize_void_returns` 改读 `get_ref`：峰值 4343.2 → 4106.1 MB（−237 MB）。文档当时记过，这一刀的阶段 RSS 仍是 +127 MB，结束 RSS 的下降里有一轮中途归还了页面，不能全部算到借用上；阶段时间从 44.7 ms 降到 13.3 ms。Cast 的接收表：峰值 3597.0 → 3516.2 MB（−81 MB），`infer:cast-expr` 从大约 +141 MB 收到 0。

热循环里已经落地的形状：

- 只读名字、参数、返回类型用 `Canonicalizer::get_ref`。`get` 的 `cloned()` 会把方法名和参数 `Vec` 再分配一次。
- 实例字段、实例调用、静态调用、函数字段、数组回调、unclear 的候选是下标。处理这一条时再读值。类型已经清楚的局部变量不进 unclear。
- `sync_signature_parameter_locals` 按引用遍历 `locals`，只拷贝要对上的 `value_id`。
- callback 只留下签名参数里已经有函数类型的下标。参数类型先拷进栈上的数组，`get_ref` 的借用结束后再调用 `function_method_sig_id`。
- `resolve_cast_exprs` 先记下要更新的 Cast 下标。扫语句时右值不在这张集合里就跳过。语句仍然全扫。
- `resolve_accessor_refs` 的候选是 `(index, base_type)`，字段名在处理这一条时再读。
- `propagate_local_types` 的键是 `name_id`。后写仍覆盖先写。
- `resolve_captured_function_pointer_calls` 克隆类上的 `method_name_index` 这个 `Arc`，局部变量键用已经共享的 `SharedStr`。

`scene_board`（`20261217-101053` → `20261217-102428`）上，后三处的阶段增量是 `accessor-refs` +44.2 → +13.2 MB，`propagate-locals` +28.9 → +23.5 MB。`captured-fn-calls` 第一轮仍约 +41 MB：函数还是把每个方法体和 CFG 读回驻留集，省掉的是克隆。这三处没有单独把进程峰值拉下来。

每轮都重建的大向量放在线程内的 `InferScratch` 里。函数结束时 `clear()` 丢掉元素、留下 `capacity`，下一次取走同一块。字段引用、实例调用下标、数组回调、unclear、调用赋值的 `InvokeExprData` 向量、字段赋值的两张表、静态调用的 `combined` / `direct` / `nested` 都走这里。

```rust
// rust/crates/arkanalyzer-core/src/inference.rs
// Drop 时 retain_alloc()：clear 留着容量，写回 InferScratch。
candidates.clear();
```

`scene_board`（`20261217-095421` → `20261217-101053`）：进程峰值 3950.1 → 3568.4 MB（−382 MB）。分类合计仍是 2027.1 MB。字段引用、收敛调用、unclear、数组回调、调用赋值都只在第一次留下那一块缓冲区。`inferTypes` 的墙钟差不记到这次复用上：没改过的 builder 也变慢了。

静态调用还在涨。缓冲复用之后四轮仍是第一次大约 +25 MB、之后各 +26 MB，合计约 +105 MB。涨的是 `method_name_index` 的键被 `clone` / `to_string` 进新 `String`。`fill_default_class_method_map` 仍把名字写进 `HashMap<String, _>`。整次 `infer_types` 只建一张表的话，默认类的方法索引条数没变就不要清空重填。查找顺序保持现在的：同一个类里直接名字盖过 `%…$` 嵌套名，多个默认类之间先出现的留下。第 6 章驻留的是调用上的 `method_name`，不覆盖这张每轮重建的表。

`void-returns` 的 +127 MB 与 `struct-ctor-params` 还回去的大约 127 MB 成对出现，是方法临时签名表重新驻留。`infer:class` 的大起大落是模型表进出驻留集。这两处留着。

## 4. 热槽改成对齐得上的窄表示

第 1 章之后枚举仍由槽里的 `String`、`Option<u32>` 和内联 `Vec` 头撑着。`Option<u32>` 没有空位可借，`None` 也占 8 B。`String` 是 24 B，`&'static str` 是 16 B 并且把对齐抬到 8。少改一项，空出来的字节变成填充，`ValueData` 的宽度不变。这一章把哨兵、闭集枚举、字符串 id 和字段泛型侧表一次改完。

`ValueId` 和 `StmtId` 都是从 0 开始的 `u32`，0 是合法 id，所以不能用 `NonZeroU32`。`u32::MAX`（`ABSENT_VALUE` / `ABSENT_STMT` / `ABSENT_ID`）表示没有。getter 在边界把哨兵转回 `Option`。值的数量还远不到 `u32::MAX`。

单目和双目运算符是闭集，收成 `#[repr(u8)]`。`as_str()` 仍给出原来的记号，IR 文本和 JSON 不变。`token_to_unary_operator`、`token_to_binary_operator` 直接返回枚举。`inference` 里对 `"!="` / `"=="` 的比较改成枚举比较。`unary_operator::ADDR`（`&`）和 `DEREF`（`*`）没有写入路径，不进枚举。

局部名、常量文本、闭包字段名、全局名进 `IrArena::strings`。槽里是 `u32`。表挂在这块 arena 上，场景清掉就一起走。这和进程级名字表是两回事，后者仍不做，见第 9 章。调用上的方法名后来也进这张表，见第 6 章。

```rust
// rust/crates/arkanalyzer-core/src/base/ir.rs
pub struct LocalData {
    pub name_id: u32,          // LocalData = 20 B，对齐 4
    pub type_id: u32,
    pub original_value: ValueId, // ABSENT_VALUE 表示没有
    pub declaring_stmt: StmtId,  // ABSENT_STMT 表示没有
    pub const_flag: bool,
}

pub struct FieldRefData {
    pub field_sig_id: i32,
    pub temp_field_sig_id: u32,      // ABSENT_ID
    pub instantiated_type_id: u32,   // ABSENT_ID
    pub real_generic_index: u32,     // IrArena::field_generics
}

pub struct BinopExprData {
    pub op1: ValueId,
    pub op2: ValueId,
    pub type_id: u32,
    pub operator: BinaryOperator, // 1 B，结构体 16 B
}

UnopExpr { op: ValueId, type_id: u32, operator: UnaryOperator } // 载荷 12 B
Constant { value_id: u32, type_id: u32 }
```

枚举标签放进 24 B 载荷的尾部填充，`ValueData` 从 40 B 收到 24 B。`LocalData` 不再含指针。

方法体的 `locals` 键和值槽共用这一张表。`share_local_names` 按值 id 取 `strings.get_shared(name_id)`，按名查找仍接受 `&str`。

```rust
// rust/crates/arkanalyzer-core/src/model/ark_body.rs
pub locals: IndexMap<SharedStr, u32>,
```

`scene_board` 上这两步分开量过，不要加在一起当成一次：

- 键改成 `SharedStr`（`20261217-075745` → `20261217-085543`）：`model.method` 堆 366.2 → 281.0 MB（−85.2 MB），分类合计 2325.9 → 2240.6 MB。`ir.values` 的堆没有变。进程峰值 4917.3 → 4648.9 MB，墙钟 51.8 → 55.1 秒。峰值和墙钟还叠了同一段时间里的类型解析改动；方法堆这 85.2 MB 只来自这张表。之后槽里的名字改成 `name_id`，键仍是同一份 `Arc`。这 85.2 MB 已经在 2240.6 MB 里。
- 槽 40 B → 24 B（`20261217-092409` → `20261217-094744`）：分类合计 2240.8 → 2027.1 MB（−214 MB），全部来自 `ir.values`。槽 455.3 → 273.2 MB（−182 MB），堆 368.6 → 337.1 MB（−32 MB，重复字面量收成一份）。进程峰值 4106.1 → 3719.8 MB（−386 MB）。builder 结束 RSS 2702.7 → 2562.9 MB。`scene` 55.8 → 54.5 秒。读值数组重新驻留的那一步从大约 +416 MB 收到 +256 MB。文件、类、方法、字段和值种类计数不变。

类名和方法名仍约 12 MB，留在各自的 `String` 上。语句槽后来从 48 B 收到 32 B，峰值记在第 5 章。`InvokeExprData` 从 160 B 收到 88 B，峰值记在第 6 章。`ValueData` 仍是 24 B。

## 5. 多次小分配收成一张表

同一类小对象各做一次堆分配时，分配器头和碎片比载荷本身更显眼。收成 arena 上的连续表之后，分配次数变成表增长的几次，读的时候按下标取。整张 `Vec` 翻倍时新旧两块会同时活着，高水位会先抬一截；按块增长，或在构建期只追加、结束时再 `shrink_to_fit`，才不会先冲高水位。

### 操作数位置

接线之后每条语句一个 `Option<Box<OperandPositionsStorage>>`，方法体上再挂一份池。`scene_board` 从 3075.5 MB 涨到 3384.1 MB（+308.6 MB）：约 430 万条语句开始真的带着位置。首版接线是 3531.2 MB，lowering 时直接写入方法体池，收回约 143 MB。

第一百八十八轮（`d0f7532d`）把这些盒子收成 `IrArena` 上的一张表。lowering 直接追加，带位置的语句不再单独做堆分配。增长时的 splice 把记录重新追加到表尾，原地能缩小的仍在原记录上改。`finalize_operand_positions` 在构建结束和 `compact_occupied_memory` 里把容量收到长度，并且幂等。

```rust
// rust/crates/arkanalyzer-core/src/base/ir.rs
pub operand_positions: Vec<LineCol>,          // slot 0 保留，offset 0 表示没有
pub stmt_operand_positions: Vec<u32>,         // 按下标，一条语句一个起点
pub stmt_operand_word_counts: Vec<u16>,       // u16::MAX 进 overflow map
pub operand_positions_count_overflow: HashMap<StmtId, u32>,
```

调用点的源码跨度用同一章的压缩。构建期是追加的 `Vec<(ValueId, FullPosition)>`，结束时收成 `InvokePositionIndex`：值 id 上的位图、每 512 个 id 一段的 popcount 前缀、每个置位一条 8 B 的 `FullPosition`。后写覆盖先写，查找是 O(1) 的 popcount。约 160.6 万条跨度，从大约 27.3 MB 的 `HashMap` 收到大约 14.3 MB。

同一轮把 `Dummy` 标记和 `AliasTypeDefine` 载荷装箱，`StmtKind` 24 → 16 B，`StmtCommon` 去掉位置句柄后 24 → 16 B，`Stmt` 48 → 32 B。位置数据还在：池 108.4 MB、偏移 21.9 MB、计数 10.9 MB、调用跨度索引 14.2 MB。`ir.stmts` slab 250.4 → 167.0 MiB，`model.method` 堆 422.4 → 280.8 MiB。

`scene_board` 峰值 3384.1 → 3032.5 MB（−351.6 MB），墙钟 50.35 → 50.18 s。parity 38/38。

第一百八十九轮把推理改写漏记的 base / 参数位置补上。trace 计 4,445,549 条带位置的语句、13,284,104 个操作数、258,863 次 splice。峰值 3032.5 → 3104.6 MB（+72 MB），墙钟 50.18 → 50.33 s。这 72 MB 是多出来的位置词，表没有拆回每条语句一个盒子。

### 调用侧表退回

第 1 章已经让枚举槽只留一个指针。199 万次调用仍是 199 万次 `Box::new`，每次分配都带分配器头，记在第 9 章那张表外差额里。`ValueData` 现在是 24 B，换成下标不会把槽再变窄：标签已经填进 24 B 载荷的填充。省的是 199 万个堆块的头和碎片。读一条调用会从解引用盒子变成按下标取 `invokes[i]`。下面这次测量退回了，槽里仍是 `Box`。

```rust
pub struct IrArena {
    pub values: Vec<ValueData>,
    pub stmts: Vec<Stmt>,
    pub invokes: Vec<InvokeExprData>,
}

InstanceInvokeExpr { base: ValueId, invoke: u32 },
StaticInvokeExpr { invoke: u32 },
PtrInvokeExpr { ptr: ValueId, invoke: u32 },
```

`20261217-114313` → `20261217-121209` 在 `scene_board` 上试过把 `InvokeExprData` 收进按 4096 分块的表。分类合计停在 1985.1 MB：`ir.values` 堆 337.1 MB 挪进 `ir.invokes`（slab 303.8 + 堆 25.0）。进程峰值 3250.4 → 3193.5 MB，少掉的 57 MB 全在表外差额（1265.3 → 1208.4），是 199 万个 `Box` 的分配器头。`scene` 179.7 → 223.1 秒，`inferTypes` 153.0 → 190.2 秒，`infer.assign_ms` 107.7 → 145.7 秒。模型数、值数、语句数、CFG 数不变；`InstanceInvoke` 1,257,075 → 1,257,071，`InstanceFieldRef` 975,218 → 975,222。峰值下降盖不住推断变慢，这一步退回。

块的语句在 `build_cfg` 返回前收到 `len`，见第 2 章。构建期要 `push` 和 `remove`，所以不改成 CSR。异常边已经是 `Option<Box<Vec<_>>>`，普通边是 `EdgeList`，见第 1 章。

## 6. 签名共享一份快照

第 217 轮（`70bef261`，worktree `r6-wt-217`）把调用上各自拥有的签名收成按内容共享的快照。`scene_board` 峰值 RSS 到 2969.8 MB（58.94 s），首次低于旧 HomeGraph 预算 3067.6 MB。同窗口 A/B（改动前是 `f10e5b39` 的归档，单独的 target）是 3200.5 → 2995.3 MB（−205.2 MB，−6.4%），墙钟 59.92 → 59.39 s。

签名表里已经有一份 `MethodSignature`。调用上再嵌一份，就是第二份，外加方法名和参数 `Vec` 的堆副本。临时表的 id 是下标：同一份内容再 `register` 一次就多一行；把后面的元素挪上来填 `None`，已经发出的 id 会指到别的签名上。

字段临时签名已经按内容去重。`register` 仍每次发新 id。`register_shared` 在活行上按 `share_eq`（含 `type_id`）返回已有 id，退役行不复用。`Registry` 里给字段签名走 `register_shared` 的两处已经接上。写回前若 `field_sig_id`、临时 id、实例化类型都没变，直接跳过。已经写在 `temp_field_sig_id` 上的下标继续指向原来那一行。

`baseline.md` 第一百二十一轮记下的账：字段临时签名 175.2 MB → 3.0 MB。方法签名和类签名的 `register` 仍是每次新 id，避免 `get_mut` 改到别人的行。

直接删掉调用上的 `signature` 会让当时的 parity 从 26/38 掉到 23/38。打印和解析在声明类与 id 上的签名不一致时，走的是调用上这份快照的类名。变体名保持不变。第 217 轮没有删字段，把这份快照改成按内容共享的 `Arc`。

```rust
// rust/crates/arkanalyzer-core/src/base/ir.rs
pub struct SharedMethodSignature(Arc<MethodSignature>);

pub struct InvokeExprData {
    pub signature: Option<SharedMethodSignature>,
    pub method_sig_id: i32,
    pub temp_method_sig_id: Option<u32>,
    pub method_name: Option<SharedStr>,
    pub args: Vec<ValueId>,
    pub real_generic_type_ids: Option<Box<Vec<u32>>>,
    pub instantiated_type_id: Option<u32>,
    pub spread_flags: Option<Box<Vec<bool>>>,
}
```

`SharedMethodSignature::new` 按内容哈希，在线程本地的 weak 桶里找已有的 `Arc`。读通过 `Deref`。写通过 `DerefMut` 走 `Arc::make_mut`：这一次调用改自己的快照时才复制，别的调用继续指原来那份。相等比较带上 `hash_code`；内容一样、`hash_code` 不同的两份不共享，parity 里会过期的签名靠这个分开。`hydrate_invoke_signatures` 仍用 `Canonicalizer::get` 拿出一份拥有的 `MethodSignature`，再交给 `SharedMethodSignature::new`。同一内容第二次只增加引用计数。

`method_name` 进 `IrArena::strings`，槽里是 `SharedStr`。这和局部名、常量文本是同一张表，场景清掉就一起走。

`clear_interner` 在场景构建开始和 `infer_types` 返回前清掉 weak 桶并 `shrink_to_fit`。已经交出去的 `Arc` 还在。桶是线程本地的，别的线程看不到。

这一轮的唯一性：1,993,343 次调用里 209,769 份不同的签名；1,846,236 个各自拥有的方法名（17.6 MB）收到 45,135 个不同的名字（0.88 MB）。`InvokeExprData` 160 → 88 B。`ValueData` 仍是 24 B。`ir.values` 堆 351.1 → 198.1 MB，分类合计 2004.8 → 1851.8 MB。

同窗口退休指令 930.73B → 925.42B。安静基线 3142.9 MB / 50.64 s；收尾三次是 2999.2 / 2997.5 / 2995.3 MB，都低于 3067.6 MB。主工作树 58.94 s / 2969.8 MB。对照的主干基线是 fixture 的 85.45 s / 3430.9 MB（−31.0% / −13.4%）。parity 38/38，callgraph 84/84，PTA 424/424，source / DOT / JSON 14/14。测试加了共享去重、写时复制、不同签名不合并、清表后已交出的 `Arc` 仍有效；`value_layout` 锁 `InvokeExprData` ≤ 88 B。

大约 22 MB 的共享签名本体没有单独的 `memory_objects` 行，分类合计和堆账之间仍有这一截。

`retire` 把临时签名置成 `None`，下标保留。`shrink_to_fit` 看不见长度里面的洞。压紧整张表、改写已有 `temp_method_sig_id` 仍然不做。`retire_with_replacement` 已经把正式 id 记在 `retire_slots` 里，以后若要压紧，调用方先走这条替换，再在同一次遍历里改表和全部临时 id。

## 7. 归属盖在语句上，删掉第二张表

`Cfg.stmt_to_block` 曾经把「这条语句在哪一块」再存一份。块上的语句列表已经有这份关系。侧表在构建过程中是满的，不是第 1 章那种结束即空的 `LazyHashMap`。查询可以顺着语句上的戳找回块，就不必留着会和块列表分叉的第二份。

第一百八十四轮（`d2152b17`）把归属盖到对象上，删掉侧表和 `starting_block` 缓存。`get_stmt_to_block` 按当前块里的语句重建一张新 `HashMap`，用完即弃。`remove` 留下过期的戳，和主干 `Stmt.block` 一样。

```rust
// rust/crates/arkanalyzer-core/src/base/ir.rs
pub struct StmtCommon {
    pub origin_full_position: Option<FullPosition>,
    pub block: Option<BlockId>, // 4 B，和 StmtId 一样有空位
}

// rust/crates/arkanalyzer-core/src/graph/cfg.rs
pub struct BasicBlock {
    pub cfg: Option<CfgId>,
    pub stmts: Vec<StmtId>,
    // ...
}
```

`CfgId` 是进程内唯一的句柄，和 `Scene.cfgs` 的下标不是同一个数。`Stmt.getCfg` 走 `stmt.block` 再读 `block.cfg`。戳上没有 CFG id，不支持把语句从一个 CFG 搬到另一个。`set_blocks` 按槽位重新盖章。

这一轮为了放进 4 B 的戳，把 `AliasTypeDefine.import_rhs` 装箱，`Stmt` 56 → 48 B。`BasicBlock` 仍是 96 B，第 1 章的 `EdgeList` 才把它收到 80 B。`Cfg` 232 → 224 B，等式锁在 `value_layout.rs`。

`scene_board`：上一轮 49.13 s / 3230.5 MB，这一轮 49.97 s / 3107.2 MB（−123.3 MB）。这是两轮 profile 相减，不是同窗口对照。40 万个 CFG 上少 8 B 大约 3 MB，其余是删掉的那张已经填过的 `HashMap`。parity 38/38。

规则：关系已经在主对象上，就不要再留一张会过期的索引。要全表查询时按主对象重建，不要为了查询把第二份留到场景结束。

## 8. 丢掉下一阶段不用的数据

前面各章让场景里的对象继续活着，只把槽和空容量收紧，或把第二份收成共享指针。这一章改变的是对象还活不活。`dispose_module` 已经把模型数和名字字节降下来，RSS 不回落，因为值和 CFG 仍挂在场景上。`remove_model` 把那一格写成 `None`，不碰 `ir_arena` 和 `cfgs`。第 7 章删掉的是语句归属的第二份索引，值和语句都还在。

丢掉方法体的形状还没落地，这次也不拿来凑「接口不变」的压缩：

```rust
pub fn dispose_method_body(&mut self, method: &mut ArkMethod) {
    let Some(body) = method.body.take() else {
        return;
    };
    if let Some(cfg_id) = body.get_cfg() {
        // 留着这一槽，后面的 cfg id 不错位；旧 Cfg 在这里 drop
        self.cfgs[cfg_id as usize] = Cfg::default();
    }
    // locals 随 body drop。值和语句在场景级 ir_arena 里，这次调用不释放它们
}
```

`dispose_method_body` 丢掉的是 `locals` 和这一槽 CFG 里的块、边。值和语句仍在场景级 `ir_arena` 里，因为别的方法的 id 也指向同一张表。跨方法的调用和签名仍留在场景级 id 上。按方法拆 arena 会把每个 id 加宽，第 9 章仍不做。换出到磁盘再读回，高水位仍会计下写出之前的峰值。要压高水位，就得在峰值形成之前不要把全部方法体同时建出来。

并行构建、NAPI 批量化、更换分配器不收进这些规则。并行省墙钟，同时活着的缓冲区会把峰值抬高。批量化省的是边界往返。换分配器能改变碎片和页是否归还，不改变对象账。`ru_maxrss` 仍是进程活着期间的高水位。

## 9. 记账、验收，以及测过不做的

改之前先回答三件事：字节在哪、是活数据还是空容量、高水位会不会在释放之后还留着。

`Scene::memory_objects()` 打两张表。对象行的 `slab` 按容量计，空尾巴算在里面。`vec holes` 只算 `capacity - len`。`hole% = tail / capacity`。`None` 槽和哈希表空桶不算。`bound` 标这块 `Vec` 在创建时能不能知道最终长度。`EdgeList` 的 `Empty` / `One` 没有堆容量；`memory_objects` 只统计 `Many` 的盒子头和缓冲区。

`scene_board_ext` 那次表外差额约 601 MB，是二进制、分配器头、字符串的备用容量、以及没有归还的页。不要把它当成下一块可以删的对象。报告里的 `strings ~N B` 只加了类名和方法名，大约 12 MB，不能当成全部字符串。调用方法名的文本在第 6 章之后记在 `IrArena::strings` 上。共享签名本体大约 22 MB，还没有单独的一行。

高水位（`ru_maxrss`）在进程活着的时候不下降。释放之后峰值仍停在高水位，行合计变小只说明对象已经不在了。验收用新进程看两件事：`rss now`，以及该进程自己的高水位。只看结束时的 RSS，会漏掉中途翻倍。同窗口对照优先于两轮 profile 相减；第 7 章的 −123.3 MB 是后者。

同一条 scene 命令、新进程：

- `vec holes` 里 `phase` 行的 `hole%` 应接近 0。`open` 行的空尾巴应停在最后一批的大小。`EdgeList` 的长度为 0 和 1 不应再出现在 `Vec` 尾巴里。
- 宽度锁见文首。宽度只许变小。调用载荷留在 `Box` 里，不要再内联回枚举，也不要换成第 5 章退回的那张调用侧表。操作数位置留在 arena 的三张表里。
- `cargo xtask parity` 的目录通过数不回退，IR 文本不变。

对外函数签名、NAPI 方法名和 DTO 不动。允许动的是存储字段；读取仍走现有 getter。

下面这些用这次的账复核过，仍然不做。

语句拆成列。语句 slab 在操作数位置挪走之后是 167.0 MiB。推断的时间花在字段和方法查找上。触发条件仍是顺序扫描占阶段时间一半以上，或语句布局本身超过峰值的 40%。

进程级字符串表。值上的名字、常量文本和调用方法名已经进 `IrArena::strings`，为的是把 24 B 的 `String` 挪出槽。类名加方法名仍约 12 MB，继续留在各自的 `String` 上。不要再挂一张 `Scene::clear()` 之后还活着的全局表。

按方法或按文件拆 Arena。值和签名都是场景级下标。拆开之后一个方法结束就可以丢掉它的 arena，调用、phi、def-use 都跨方法，id 要从 4 B 变成「哪一块 + 下标」。`dispose_module` 已经证明只释放模型名字时 RSS 不回落。

把 IR 的后继改成 CSR。构建期后继要 `push` 和 `remove`，CSR 的插入会挪动尾部。快照在分析结束时写一次、之后只读，所以 `points_to` 用 `offsets` 加 `nodes`。普通边保持 `EdgeList`，异常边保持 `Option<Box<Vec<_>>>`。改之前边堆记过 110 MB；空边和一条边的分配已经用第 1 章收过。

局部变量全量索引的两次试验都退回了。不建 `local_name_index` 时（`20261217-064422`），动态数组下标对 10,676,378 个值做线性扫描，`scene` 从 53.6 秒变成 100.0 秒。分类合计少掉的 172 MB 是第 6 章的字段签名去重。把键改成 `SharedStr`、用已有名字代替 `to_string()` 之后（`20261217-065716`），墙钟回到 53.1 秒，分类合计仍是 2327.3 MB，峰值 5035.8 MB，高于字符串索引那次的 4996.1 MB。建表前后 RSS 仍是 3105 → 3510 MB。索引保持 `HashMap<String, u32>`，`infer_types` 开头仍调用 `rebuild_local_name_index()`。

收敛早停退回了。`inference_fingerprint` 在 `scene_board` 上没有提前结束。`20261217-064422`、`20261217-065716`、`20261217-092155`、`20261217-092409`、`20261217-094744` 都跑满三轮。指纹本身还要再扫一遍值表和方法签名。

调用侧表退回了。见第 5 章：`scene_board` 峰值少 57 MB，`scene` 多 43 秒，调用和下标的种类计数差 4。

直接删掉 `InvokeExprData.signature` 退回了。见第 6 章：parity 从 26/38 掉到 23/38。留下的是共享快照，不是再内联一份 72 B 的 `MethodSignature`。


## 10. 2026-12-19：结构收口后的 2.5G 内存收口

结构重构收口后，`cargo xtask profile scene_board` 为 2,892.7 MB / 53.3 s。最终 clean run 的顶层 `peak rss` 为 **2,461.8 MB**（`memory objects` 的 RSS peak 为 2,488.4 MB；前一次为 2,471.7 / 2,498.3 MB），wall 约 52.0 s；`cargo xtask check-all` 通过，IR parity **38/38 exact、+0/−0**。

本轮落地的存储改动：

- `TempSignatureCanonicalizer` 在 build、inference initial/middle/converge 后 `retire_unreferenced`；method 从 1,564,846 行降到 566,762 行，class 126,739 → 110,796 行、field 73,906 → 50,206 行。每次 retirement 后调用 `release_free_memory()`，避免已释放页留成高水位。
- `ArkBody` 的冷暖字段分开：`used_globals`/`alias_type_map`/`traps` 用 `Option<Box<...>>`；`locals` 改为保序的紧凑 `LocalMap`（`Vec<(SharedStr,u32)>`，平均 9 项线性查找）；closure 重排后的 locals/captured map `shrink_to_fit`。
- `SharedStr` 从 16 B 的 `Arc<str>` 改为 8 B 的 `Arc<Box<str>>`；`InvokeExprData.instantiated_type_id` 改为 `Option<TypeId>`，结构体 88 → 80 → **72 B**（`value_layout` 锁 ≤72）。
- `ArkBody` 从 248 B 降到 56 B 左右；`model.method` 堆 333.1 → 121.3 MB，`ir.values` 442.5 → 412.1 MB。
- inference 结束后释放只服务本轮推断的 `local_name_index`、`file_type_alias_index` 和 `qualified_type_alias_index`，再调用 `release_free_memory()`；重复调用 `infer_types` 时这些索引会在开头重建。

这些优化未改变 IR 文本、模型字段语义或公开子路径；`value_layout.rs` 更新并锁住新的宽度（`SharedStr` 8 B、`InvokeExprData` ≤72 B、`ArkBody` ≤64 B）。

### 10.1 retained-state 压缩（第 217 轮）

在最终 2.5G 收口前，先压掉 live/retained 状态，才能把 streaming 的默认预算从 `Exceeded` 拉到 `Within`。这一轮不是改槽宽，而是把“已经不在用、但仍留在密集数组里”的行和空表释放掉：

- `SignatureModelCanonicalizer` 的 live models 改为 compact `Vec<M>` 加 `live_ids` / `live_slots` id map；archive 保持 id-addressed，`get_model` 先查 live 再查 archive，live/archived id 都稳定。
- `TempSignatureCanonicalizer` 改为 compact live payload、窄 `u32` id-slot map 和 sparse replacement map，去掉 dense retire-slot array。Scene 在 IR release 后标记 live invoke / `TypeData` 引用的 temp method id；`retire_unreferenced` 在 `dispose_module`、`dispose_all_modules`、`release_module_ir`、`dispose_module_records` 和 `build_scene_by_module` 的 dispose 点调用。
- `Cfg` 的 `def_use_chains`、`removed_blocks`、`traps`、`switches`、`try_regions` 移到 lazy boxed 的 `LazyVec` / `LazySet`；`ArkMethod` / `ArkClass` 的冷字段装箱，`BaseModel` 的 decorators 改为 lazy；archived classes 丢弃 per-class name map，改用共享空 `Arc`，archived class methods 按 class id 索引并保留按名回退。
- `MemoryObjects` 新增 `archived_rows` / `archived_bytes`（JSON 的 `archivedRows` / `archivedBytes`），在 live `accounted_bytes` 之外单独记账，避免把 archive 误算成 live。

这一轮的 retained rows：`model.method` 92.17 → 2.82 MB（live 8,803 → 9,230）、`model.class` 23.96 → 1.50 MB、`model.field` 19.64 → 1.88 MB、`cfg` 68.90 → 45.81 MB、`sig.method.temp` 98.54 → 8.59 MB（live 1,232,539 → 6,846）；archive 约 280 MB inferred → 154.4 MiB archivedRows。尺寸锁：`ArkMethod` 264 → 120 B、`ArkClass` 408 → 280 B、`Cfg` 224 → 120 B、`BaseModel` 40 → 24 B。`scene_board` streaming 默认预算从 Exceeded（108/127 modules、increment 1,040.05 MiB）变为 Within（127/127 modules、increment 774.42 MiB ≤ 819.2 MiB soft、peak 780.34 MiB）；normal profile 为 57.04 s / 2,890.3 MB（基线 85.45 s / 3,430.9 MB）。

限制：temp method id 仍单调分配，compaction 只省 payload/id map、不复用 id；只 sweep 未引用的 temp method rows，temp class/field 用 compact 表示但未 sweep；archived class 按名查找仍扫该 class 的 archived method ids；archive 仍 durable，`accounted_bytes` 只计 live；page allocator 仅用于 Unix 测量二进制，不是库的默认分配器。

### 10.2 streaming 预算、归档与页归还

模块级内存方案走 `build_scene_streaming` / `ModuleBuildOptions`：默认预算口径是相对 pre-SDK baseline 的 RSS 增量（默认 1 GiB、`evict_at = 0.8`），在模块边界检查；超预算返回 `BudgetOutcome::Exceeded`，由调用方降级，不 panic、不 abort。`dispose_modules`、`release_module_ir`、`dispose_module` / `dispose_all_modules` 与 `get_archived_classes` 组成“释放 live IR、保留跨模块绑定所需轻量模型”的路径；`SceneBuildReport` / `ModuleBuildReport` 提供 per-module elapsed、peak RSS、live counts 与 budget outcome。

streaming 的全局 pass 已改为增量状态（new-model tracker、late-fill canonicalizer holes、streaming-aware 的 closure/trap/constructor/invoke passes），`scene_board` 的 build/full 比从 2.52× 降到 1.37×，normal 的计数不变。page-returning allocator（`perf_streaming` / `--page-allocator`）只在测量路径安装，用于验证 mmap slab 页可以归还；normal library 仍用系统分配器。归档、`dispose_module` 和 streaming 的边界与限制见 [roadmap.md](../roadmap/roadmap.md) 的 R6/M6.4–M6.6。

## 11. 内存与性能优化方案总表

本章是方案总入口：第 1–10 章记录已经落地并测量过的手法，第 9 章记录退回或明确不做的方向；本节把 `optimization-rust-vs-ts.md` 的 S1–S8 和仍待落地的方案统一编号，给出状态、触发条件和下一步。实现时以对应章节的测量口径和验收方法为准。

### 11.1 方案状态

| 编号 | 方案 | 状态 | 入口与备注 |
|---|---|---|---|
| M1 | 冷载荷装箱，热槽只留指针 | 已落地 | 第 1 章 |
| M2 | 长寿 `Vec` 按阶段收口 | 已落地 | 第 2 章 |
| M3 | 热路径不复制工作集 | 已落地 | 第 3 章 |
| M4 | 热槽改成窄表示 | 已落地 | 第 4 章 |
| M5 | 多次小分配收成一张表 | 部分落地 | 操作数位置表已落地；调用侧表已退回，见第 5、9 章 |
| M6 | 签名共享一份快照 | 已落地 | 第 6 章 |
| M7 | 归属盖在语句上，删掉第二张表 | 已落地 | 第 7 章 |
| M8 | 丢掉下一阶段不用的数据 | 未落地 | 第 8 章；下一步见 P1 |
| M9 | 临时签名退休与释放 | 已落地 | 第 10 章 |
| M10 | 推断结束释放本轮索引 | 已落地 | 第 10 章 |
| S1 | Arena + 句柄 | 已落地 | 场景级 `IrArena` 与 typed id；按方法/文件拆 Arena 不做，见第 9 章 |
| S2 | 数组结构化（SoA） | 部分落地 | 值、语句、CFG、签名已使用索引表；语句拆列见 P5 |
| S3 | 变长邻接的 CSR 布局 | 部分落地 | PTA `points_to` 已使用 `offsets` + `nodes`；CFG 使用 `EdgeList`；IR 后继见 P6 |
| S4 | 字符串驻留与压缩 | 部分落地 | `IrArena::strings`、`SharedStr` 已落地；类名/方法名仍各自持有，见 P7；进程级字符串表不做，见第 9 章 |
| S5 | 两段式 Canonical 表 | 部分落地 | formal/temp 两段和临时签名退休已落地；压紧临时签名表并改写已有 id 不做，见第 6、9 章 |
| S6 | 精确内存核算与分代驱逐 | 部分落地 | `memory_objects`、`vec holes`、阶段报告、streaming 预算、`dispose_module` 已落地；方法体按代丢弃见 P1 |
| S7 | 并行构建与确定性编号 | 未落地 | 场景构建/推断主路径仍为单线程；CLI 的 dump 并行不算，见 P3 |
| S8 | 边界批量化 | 未落地 | NAPI 仍以对象级接口为主，见 P4 |

### 11.2 待实施与条件触发方案

#### P1 方法体按代丢弃（S6 / 第 8 章）

目标：让 Gen1 的方法体 IR 可以被丢弃，同时保持场景级 id 不失效。`dispose_module` 已经能释放模型和模块级 IR；`dispose_method_body` 只释放 `locals` 和这一槽 CFG 的块、边，值和语句仍留在场景级 `ir_arena`，不能假装释放了它们。先按第 8 章的草稿做实验，保留 `cfg` 槽以避免后续 cfg id 错位，不引入按方法拆 Arena 或磁盘换出。

验收：新进程的峰值 RSS 和 `memory_objects` 行同时变化；重复 `infer_types`、跨模块引用和 IR/parity 不回归。触发条件：模块级 dispose 后仍有明确的方法体预算压力，且不破坏现有 API。

#### P2 默认类方法名索引跨轮复用（性能）

现状见第 3 章：静态调用仍在每轮重建 `method_name_index`，键会被 `clone` / `to_string` 成新的 `String`，四轮累计约 +105 MB。下一步是在整次 `infer_types` 内只保留一张默认类方法索引；默认类方法条数没有变化时不要清空重填。查找顺序保持不变：同一类里直接名字盖过 `%…$` 嵌套名，多个默认类之间先出现的留下。

验收：`scene_board` 的 `infer:static-invokes` / `infer:round` wall 与峰值 RSS 同窗口 A/B 不劣化，IR 与模型计数不变。触发条件：默认类索引仍占每轮明显内存或墙钟。

#### P3 并行构建与确定性编号（S7）

现状：Scene 构建和推断主路径是单线程；`arkanalyzer-cli` 的 dump 线程化只影响输出阶段。方案是按文件并行解析/构建，线程内使用局部 canonicalizer，封存时按 `(FileId, 声明路径)` 或内容 hash 排序后分配全局 id，再做只读分析并行。并行会同时抬高缓冲区峰值，不能只看墙钟。

验收：同一输入在 1/4/16 线程下 IR 逐字节一致；`scene_board` 同窗口 wall 下降且峰值 RSS 不超过预算；`cargo xtask check-all` 与 parity 通过。触发条件：构建/推断墙钟成为主瓶颈，且内存预算有余量。

#### P4 NAPI 边界批量化（S8）

现状：NAPI 以对象/方法查询为主，逐节点回调会把每次 JS↔Native 往返的成本叠加到百万节点。方案是增加批量查询（如按多个签名查调用点）和扁平快照/typed-array 视图；已有对象 API 保持兼容，新增接口只做 additive 变更。不要用逐节点回调替代批量查询。

验收：JS 侧遍历的墙钟、GC 和内存下降；公共 API 兼容性检查通过。触发条件：真实消费者按节点遍历成为性能热点。

#### P5 语句拆成列（S2，条件触发）

当前语句 slab 在操作数位置移走后约 167 MiB，`ValueData` 槽为 24 B；推断时间主要花在字段和方法查找，而不是语句布局。只有顺序扫描占阶段时间一半以上，或语句布局本身超过峰值的 40% 时，才把 `StmtKind`、def/use、操作数拆成平行数组。保持 `StmtId` 和公开 API 不变。

验收：推断墙钟和峰值 RSS 有同窗口收益，IR/parity 不变。当前不触发，不预做。

#### P6 IR 后继改为只读 CSR（S3，条件触发）

构建期 CFG 后继需要 `push` 和 `remove`，因此普通边保持 `EdgeList`，异常边保持 `Option<Box<Vec<_>>>`。只对封存后的只读图使用 `offsets` + `nodes` 的 CSR；PTA `points_to` 已有这种形式。若未来消费者需要批量遍历不可变快照，再在封存点压平，不把 CSR 引入可变构建阶段。

验收：只读遍历的墙钟和内存改善，构建期行为不变。触发条件：只读图遍历成为热点或需要跨边界传扁平快照。

#### P7 场景级类名/方法名驻留（S4，低优先级评估）

`IrArena::strings` 已经承载值名、常量文本和调用方法名；类名加方法名仍约 12 MB，留在各自的 `String` 上。只有在 profiling 显示名字占用成为可回收的主要部分时，才评估绑定到 `Scene` 生命周期的场景级名字池（可用 `SharedStr`）；不要引入跨 `Scene` 存活的进程级字符串表。

验收：名字相关堆占用下降，`Scene::clear()` 后没有全局残留，IR/API 不变。当前不做。

#### P8 增量查询与常驻 daemon（S8 / 长期）

这是 `optimization-rust-vs-ts.md` 的最后阶段：在稳定 id、封存只读 Scene 和边界批量化都成立后，再考虑增量查询或常驻 daemon。它依赖 S7/S8 和稳定的查询边界，当前不进入实施队列。

#### P9 推断热循环继续去克隆（性能审计）

第 3 章已经覆盖主要的每轮克隆和候选下标化；后续仍以 profiling 为准，审计 `infer:class` 及 per-candidate `invoke.args.clone()` 等残留复制，能用下标或共享引用表达的就不要克隆，不用 blanket 重构替代测量。

验收：`scene_board` 同窗口 wall/RSS 不劣化，IR parity 不变。触发条件：某个 pass 的独占时间或分配热点排在前列。

### 11.3 实施顺序与统一门禁

推荐顺序：先做低风险、可单独测量的 P2；再做 P1；P5、P6、P7 只在触发条件满足时立项；P3 和 P4 需要更大的改动与同窗口验证；P8 放在最后。S1–S8 的理论依据和语言对比见 [optimization-rust-vs-ts.md](optimization-rust-vs-ts.md)；第 9 章已经退回的方案不重新列入待办。

每个方案都必须通过：

- `cargo xtask check-all`；
- `cargo xtask parity` 不回退，IR 文本不变；
- `value_layout.rs` 的宽度锁不放松；
- `cargo xtask profile scene_board` 的同窗口 A/B 数据，同时记录峰值 RSS、wall 和阶段计数；不以不同基线的两轮数字相加代替；
- 公共 API、错误码、模型字段语义和输出顺序不变；新增优化必须能用 `memory_objects` / `vec holes` / 阶段报告解释收益。


## 12. 性能侧已落地的主要收益

前面的章节按内存峰值排序，主要记录存储布局；下面这些是耗时优化，不直接改变峰值，但属于同一批性能工作。更完整的逐轮数字见 [baseline.md](baseline.md)。

| 方案 | 已测效果 | 证据 |
|---|---|---|
| 类名索引（`class_sig_name_index`）与作用域查找 | `viewtree` 的 `inferTypes` 从约 15.9 s 降到约 5.6 s；`scene` 从约 5.1 s 降到约 82 ms | memory-baseline「结果」 |
| 方法名索引与静态调用索引 | `viewtree` 的 `inferTypes` 再降到约 0.62 s，端到端约 16.9 s → 1.76 s | memory-baseline「第二轮（方法名索引 + 静态调用索引）」 |
| `import-instances` 去掉逐 import 全 arena 扫描 | `scene_board_ext` 的 `infer:import-instances` 从约 37.7 s + 27.2 s 降到约 0.9 s + 0.1 s；同轮 wall 约 1033.8 s → 903.0 s | memory-baseline 第二轮优化 |
| 命名空间类名索引与签名同步早退 | SDK 构建整体约下降 37%；`build.sig_sync` 约 33 → 4 ms | memory-baseline「构建阶段细分」 |
| 候选下标化、借用与共享快照 | 避免每候选克隆；`finalize_void_returns` 约 77 → 34 ms；多个推断 pass 的临时向量改为复用 | 第 3 章、memory-baseline |
| 流式构建的增量全局 pass | `scene_board` build 约 70.13 → 38.13 s，build/full 约 2.52× → 1.37× | 第 10.2 节 |
| 源码默认懒读 | 默认不保留源码、按需回读；`scene` 约 −4.4 MB、`viewtree` 约 −4.0 MB | memory-baseline「源码保留 A/B」 |

这些方案不改变第 11 章的门禁：仍需 IR/parity 不变、同窗口 profile 记录 RSS 与 wall，并优先使用现有索引和共享快照，不再引入进程级字符串表或逐候选克隆。

## 13. 2026-12-19：并行解析与窄槽改造（第 1–6 轮）

第 1–6 轮把「解析并行」与剩余的大/中布局一次做完；逐轮数字与完整清单见 [headroom.md](headroom.md) 第 5–9 节、[baseline.md](baseline.md) 第 221–225 轮。

- **可配置并行解析**：`SceneOptions.parse_threads`（JSON `parseThreads` / `--threads`；0 = auto = available_parallelism，1 = 顺序）。`pre_register_components` 的 `@Component` 扫描与主循环的 read+parse 走 worker 流水线，主线程仍按原文件顺序 build（快照逐字节一致）。结果队列容量 2（`sync_channel(2)`）把 lookahead 峰值从 2,705 压到 2,460 MB。`tests/parallel_parse.rs` 对比 1 vs 4 线程的快照。
- **调用 args 收进 arena**：`InvokeExprData.args` → `InvokeArgsSpan { start, len }` 指向 `IrArena::invoke_args`；`InvokeExprData` 72→56 B，1.26M 个 args `Vec` 分配消失。用 `invoke.get_args(&arena)` / `invoke_args_of` / `intern_invoke_args`。
- **CFG 存储**：`BasicBlock.stmts` → `BlockStmts`（16 B，封存后指向 `Scene::cfg_stmt_pool`，修改走 COW）；`Cfg.block_order` → `BlockOrder`（恒等顺序只存 length）；exceptional 边合并进 `Option<Box<ExceptionalEdges>>`；`BasicBlock` 80→64 B、`Cfg` 120→112 B。
- **窄槽**：`LocalData` 20→12（`origin_and_const` 打包 declaring_stmt+const_flag，`original_value` 进 `IrArena.local_original_values`）、`FieldRefData` 16→8（`sig_and_flags` 打包 temp/dynamic/id）、`ValueData` 24→16（Binop/Phi 改 Box）；`StmtCommon` 16→12 + `StmtKind` 16→12 → `Stmt` 32→24；`LocalMap` 16→8 B/槽（name id）；`MethodNameIndex` 存档名索引；import/export 字符串驻留（SharedStr）；`Scene` 级 name 索引 `HashMap<Box<str>, NameIds<Id>>`；操作数位置 varint 字节池（`operand_positions: Vec<u8>`）。
- **热点**：`resolve_new_exprs`（infer:new-expr 3.3 s → 0.23 s）、import path cache 零分配命中、`Cfg::iter_stmts`、overload 走 name 索引、`get_method_ids` 去 IndexSet、`get_files()` → `project_file_refs()`、import 候选 canonicalize 前快路径。
- **结果**：scene_board 54.38 s → 37.01 s（−31.9%）、峰值 2,502.1 → 2,086–2,156 MB、accounted 1,552.1 → 1,175.8 MB（−24.2%）。
- **AST 访问（默认零成本）**：`Scene::get_ast/parse_ast/set_ast/clear_ast` + `FileAst { arena, root, text }`。常驻 AST 需 `SceneOptions.save_ast_by_default`（默认 false；photos 1801 文件约 2.4M 个 `Node`，`size_of::<Node>() == 56`，未计字段 Vec），默认走 `parse_ast` 按需重解析。
- **注意**：`Scene.method_name_index` 曾改为线性 `MethodNameIndex` 导致 `infer:static-invokes` 93 ms→21.3 s（全场景查找退化为 O(names)），已回退 —— 线性紧凑索引只用于 class 级小索引，场景级必须保留 hash。
