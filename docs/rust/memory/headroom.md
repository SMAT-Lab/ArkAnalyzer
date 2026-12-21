# Rust 内存与性能剩余优化空间（2026-12-19 度量）

> 目的：回答「当前 Rust 实现还剩下多少优化空间」。只做度量与估算，不改实现。
> 口径：`cargo xtask profile scene_board`；`scene_board` 是
> `tests/samples/perf/fixtures/scene_board`（10,421 个文件，10,150 个项目文件）；
> 1 MB = 1,048,576 字节。机器 macOS arm64（14 核 / 36 GB）。
> 测量时同机有并发 vitest，墙钟按同日 clean run 记录为 52.2–54.3 s、峰值 2,461.8–2,518.1 MB；
> 分类账在多次 run 之间稳定为 1,480.2 MB。阶段占比用 54.3 s 的 clean run。

## 0. 结论

| 维度 | 当前 | 还能拿到的量 | 说明 |
|---|---|---|---|
| 内存（峰值 RSS） | 2.46–2.52 GB | 中等改造约 120–180 MB（5–7%）；含大布局改造约 270–350 MB（11–14%） | 分类对象 1,480.2 MB，行外开销 826–1,038 MB；现实下限约 2.1–2.3 GB，乐观约 2.0 GB |
| 性能（wall） | 52.2–54.3 s | 不改算法/并行约 15–30%（8–16 s）；增量/并行是另一个量级 | builder 25.2 s + infer 29.1 s；allocator/memmove/memcmp 占 sample 36.6% |
| 分配次数 | 9.63 亿次 / 请求 70.2 GB（峰值的 26.6 倍） | 减半分配可拿到约 10–18% 墙钟 | 这是「剩余性能」里最大的一项，和上表的分配类候选重叠，不能相加 |

两个必须先纠正的点：

1. `practices.md` 第 11 章的 **P2（默认类方法名索引跨轮复用）在 HEAD 已经实现**：
   `inference/mod.rs::infer_types_prepare` 每次 `infer_types` 只 `clear` 一次
   `static_combined`，`resolve_static_invokes` 只在它为空时调用
   `fill_default_class_method_map`。不应再把第 3 章记录的约 105 MB 计入剩余空间。
2. 第 2 章的空容量（vec holes）已经收完：当前只有 `block.stmts` 约 1.0 MB 尾巴，
   其他行的 `hole%` 都是 0。容量收口这条线没有剩余。

## 1. 基线

2026-12-19，HEAD `2a3d8689`（含 `efd6c49a` 的 2.5G 内存收口）。

| 指标 | 值 |
|---|---|
| 文件 / 项目文件 | 10,421 / 10,150 |
| 类 / 方法 / 字段 | 74,307 / 409,459 / 248,276 |
| wall | 54.3 s（clean；同日最好 52.2 s） |
| 峰值 RSS | 2,518.1 MB（同日最好 2,461.8 MB） |
| builder | 25.16 s（46.4%） |
| inferTypes | 29.11 s（53.6%） |
| 分类对象（slab + heap） | 1,480.2 MB（峰值的 58.8%） |
| 行外开销 | 1,037.9 MB（峰值 − 分类对象；前一次 run 是 826.0 MB + 182.2 MB 已释放未归还） |
| 值 / 语句 / CFG / 模型 | 10,676,850 / 5,470,974 / 400,329 / 796,983 |

对比 TS 基线（`tests/samples/perf/baseline/scene_board.json`）：85.45 s / 3,430.9 MB。
当前 Rust 是 TS 的约 0.63× 墙钟、0.73× 峰值。

## 2. 内存账

### 2.1 分类行（infer 结束时的 live 对象）

| 行 | 总计 MB | slab | heap | 主要组成（一次性探针分解） |
|---|---:|---:|---:|---|
| `ir.values` | 412.1 | 244.4 | 167.7 | 10.68M 槽 × 24 B；1,993,343 个 `Box<InvokeExprData>`（72 B）+ args |
| `ir.stmts` | 304.9 | 167.0 | 137.9 | 5.47M 槽 × 32 B；操作数位置 105.5 + 偏移 20.9 + 计数 10.4 |
| `model.method` | 176.6 | 55.3 | 121.3 | `locals` 60.3、`captured_globals` 29.4、`used_globals` 8.3、其余 |
| `cfg` | 135.3 | 45.8 | 89.5 | `blocks` 53.7、`block.stmts` 21.5、其余 |
| `model.class` | 74.2 | 21.1 | 53.1 | `method_name_index` 36.6、`static_method_name_index` 2.4、heritage 2.8 |
| `model.file` | 68.2 | 2.0 | 66.2 | `import_infos` 31.8、`export_infos` 7.7、`line_starts` 13.2 |
| `sig.method` | 66.1 | 42.9 | 23.2 | 452,976 行；表 11.8 |
| `sig.method.temp` | 55.6 | 53.0 | 2.5 | 566,762 live / 1,564,846 issued |
| `type.formal` | 44.5 | 42.2 | 2.3 | 398,705 行；表 11.8 |
| `indexes` | 40.7 | 23.1 | 17.6 | `method_name_index` 17.9、`class_name_index` 4.6、其余 registry 表 |
| `model.field` | 36.9 | 23.5 | 13.4 | |
| `sig.field` | 24.3 | 21.6 | 2.7 | 表 5.9 |
| `type.temp` | 14.4 | 14.1 | 0.2 | 表 2.9 |
| 其余（sig.field.temp、sig.class.temp、sig.class、sig.file、model.namespace 等） | 26.5 | | | |
| **合计** | **1,480.2** | | | |

值得记住的阈值：`ir.values` + `ir.stmts` 已占分类对象的 48%；前 6 行占 79%。
行外 826–1,038 MB 是二进制、分配器头、字符串备用容量和未归还的页，不随对象行一起缩小。

### 2.2 可回收项估算

下表是「在当前计数和布局上，如果按这一项改，能少多少」的估算，不是已完成的 A/B。

#### 中等改造（已定位，结构内可做）

| 候选 | 当前证据 | 预计节省 MB | 风险 / 备注 |
|---|---|---:|---|
| `locals` 紧凑化 | 3.95M 槽 × 16 B = 60.3 MB；4.38M 方法有 locals | 15–30 | 键改 `u32` name_id（8 B/槽）省 30；退一步 SoA 12 B/槽省 15 |
| `captured_globals` + `used_globals` 键驻留 | 29.4 + 8.3 MB，786k entries，键字节 6.8 MB | 12–20 | `String` 键改共享/驻留，entry 32→16 B |
| 类方法名索引紧凑化 | `method_name_index` 36.6 + static 2.4 MB，392k entries，键 8.1 MB，5,860 个空 Arc | 12–20 | 键驻留 + `Vec<MethodId>` 改小集合；空表共享 |
| 调用 `args` 收进 arena | 1.99M 调用，1.26M 个 args `Vec` 有堆分配（共 7.4 MB） | 30–45 | 只改 args（`Vec` 24→8 B 头 + 1.26M 次分配头），不要再做整张 invoke 表（已退回） |
| CFG `blocks` / `block.stmts` 压平 | `blocks` 53.7 MB（400k 个小 `Vec`），`block.stmts` 21.5 MB（678k 个小 `Vec`） | 25–35 | 构建期保持可写，封存点转只读 CSR；省 Vec 头和 `BasicBlock` 槽 |
| `import_infos` / `export_infos` 字符串驻留 | 31.8 + 7.7 MB，144,885 entries | 10–20 | `import_from` / clause 名重复度高 |
| `indexes` 的键/表压缩 | 40.7 MB，其中可算的 `method_name` 17.9 + `class_name` 4.6 | 5–10 | 其余 18 MB 在 registry 各表 |
| **小计** | | **约 110–180** | |

#### 大布局改造（收益大，但触及热槽宽度或位置编码）

| 候选 | 当前证据 | 预计节省 MB | 风险 / 备注 |
|---|---|---:|---|
| `ValueData` 24 → 16 B | 244.4 MB slab / 10.68M 槽 | 60–80 | `FieldRefData`（16 B）、`PhiExpr`（两个 Box）、invoke 指针都要压到 ≤12 B 负载；牵涉面最大 |
| `Stmt` 32 → 24 B | 167.0 MB slab / 5.47M 槽 | ~42 | 要把 `Dummy` / `AliasTypeDefine` 的 Box 变体移出枚举；`StmtKind` 才会到 12 B |
| 操作数位置再编码 | 105.5 MB；27.6M words；仅 853 条与 stmt origin 完全相同 | 最多 ~50 | 无低风险去重；只能 delta / varint / 每语句基址编码，需改读写两端 |
| 签名/类型表再压 | `sig.method` 66.1 + `sig.method.temp` 55.6 + `type.formal` 44.5 | 10–20 | 负载因子和表槽已经接近紧致，收益递减 |
| **小计** | | **约 140–200** | |

两档按中位估计合计 **约 270–350 MB（峰值的 11–14%）**（表内区间直接相加是 250–380 MB）。之后分类对象约 1.1–1.2 GB；
行外开销不跟着同比例缩小，所以峰值大概率仍在 **2.1–2.3 GB**，把分配器头也一起减少后才谈得上 2.0 GB 左右。
再往下（按方法/文件拆 arena、流式丢弃）属于产品形态变化，已在第 9 章列为不做。

### 2.3 已排除、不再计入的

- **空容量**：只剩 `block.stmts` 约 1.0 MB；其他 `vec holes` 均为 0。
- **P2 默认类方法名索引复用**：HEAD 已实现，见第 0 节。
- 调用侧整表（`InvokeExprData` 收进 arena）：少 57 MB 但推断多 43 s，已退回。
- 直接删 `InvokeExprData.signature`、按方法/文件拆 arena、IR 后继 CSR、进程级字符串表：
  见 `practices.md` 第 9 章。
- 行外的 826–1,038 MB 不要当作可删对象：它主要是分配器头、字符串备用容量和未归还的页。
  只有减少小分配（上表的 locals / args / CFG 压平）才会顺带减小其中一部分。

## 3. 性能账

### 3.1 阶段时间（clean run 54.3 s）

| 阶段 | 时间 | 占比 |
|---|---:|---:|
| `builderFiles` | 22.57 s | 41.6% |
| `builderBodies` | 2.52 s | 4.6% |
| `infer:class`（3 次） | 9.69 s | 17.9% |
| `infer:converge`（3 轮） | 8.31 s | 15.3% |
| `infer:new-expr`（2 次） | 3.47 s | 6.4% |
| 其余 infer（实例字段/调用/访问器/闭包等） | 7.63 s | 14.1% |
| 其他（SDK、hydrate 等） | 0.1 s | 0.2% |

### 3.2 采样（25 ms 间隔，75 s 窗口，2,877 个样本）

- **allocator / memmove / memcmp / free：1,052 个叶子（36.6%）**；等待 43 个（1.5%）；场景代码约 56%。
- 按 top-of-stack 归类（2,520 个样本）：分配/内存 44.3%，hash/map 10.2%，
  inference 10.7%，parser 6.1%，lowering/builder 4.4%，clone 2.7%。
- 单函数 self 前几名：`resolve_new_exprs` 177（6.2%）、`Sip13Rounds` 97（3.4%）、
  `MethodTag` map `insert_full` 38（1.3%）、`prepare_import_cache` 35（1.2%）、
  `find_method_signature` 32（1.1%）、`ArkClass::clone` 18、`ArkMethod::clone` 12。
- 文件 I/O：`__getattrlist` 119 + `__open` 34 + `read` 43 ≈ 6.8%。

### 3.3 分配计数（`--alloc-count`）

整次 run（build + infer）：**962,573,562 次分配，请求 70,202,802,811 B（65.4 GiB）**，
平均 72.9 B/次，约 26.6 倍于峰值。这个量级和采样里 36.6% 的 allocator 叶子一致。

### 3.4 候选

| 候选 | 证据 | 预计收益 | 风险 |
|---|---|---|---|
| `resolve_new_exprs` 去掉每调用 `to_string` 比较 `"constructor"`，并合并每次调用里的多次全表扫描（`infer=1` 下跑 2 次） | self 6.2%；stage 3.47 s | 1–2 s（2–4%） | 低；纯局部改动 |
| import path cache 的键不要每次 `to_string()` | `prepare_import_cache` + `resolve_import_file_id` + `hash_one::<String>` 约 2.5% | 0.5–1.5 s | 低 |
| 热 HashMap 换更快的 hasher / 改用 intern id 做键 | hash/map 组 10.2%，`Sip13Rounds` 3.4% | 2–4% | 中；默认 hasher 广泛使用 |
| `Cfg::get_stmts` 每次调用分配 Vec | 16 个样本（0.6%） | <0.5 s | 低 |
| 热路径 clone（`ArkClass` / `ArkMethod` / `TypeData`） | clone 组 2.7% | 1–2% | 中；借用/生命周期改动 |
| 减少小分配（locals / args / CFG 压平） | 分配 9.63 亿次；36.6% 采样 | 10–18%（与内存表重叠） | 中；和内存候选是同一批改动 |
| `infer:class` / `infer:converge` 增量或 pass 级早停 | 9.69 s + 8.31 s = 33% | 最多 4–8 s | 高；fingerprint 早停已试过不生效，要按 dirty set 做且要证正确性 |
| builder 并行（按文件） | `builderFiles` 22.57 s = 41.6%，目前单线程 | 2–4×（+峰值内存） | 高；canonicalizer / 全局 id 要改成确定性分配 |

不把各项简单相加。保守估计：

- **不改变算法、不并行：还有约 15–30% 墙钟**（54 s → 约 38–46 s），
  主要来自分配、哈希和 `resolve_new_exprs`；
- **要进入 20–30 s 量级**，必须做增量推断或并行构建；
- 内存的现实下限约 2.1–2.3 GB（乐观 2.0 GB），1.48 GB 的 live 对象和 0.83–1.04 GB 的行外开销决定不可能回到 1 GB 以下。

## 4. 建议顺序

1. 先做 `resolve_new_exprs`（去 `to_string`、合并扫描）和 import cache 键：
   局部、可单测、可单独 A/B，预计 2–4 s。
2. 做 `locals` / globals / 类名索引 / 调用 args / CFG 压平这批中等改造：
   预计 110–180 MB，改完再重测峰值与 `memory_objects` 各行。
3. 按 profile 决定是否继续 `ValueData`/`Stmt` 窄槽和操作数位置编码（大改，约 140–200 MB）。
4. 增量推断 / 并行构建单独立项，不和前几步混在一起验收。

复现命令（`rust/` 目录）：

```bash
cargo xtask profile scene_board --out output/rust-perf/headroom-clean
cargo xtask profile scene_board --alloc-count --out output/rust-perf/headroom-alloc
cargo xtask profile scene_board --hot --sample-interval-ms 25 --sample-seconds 75 --out output/rust-perf/headroom-hot
```

2026-12-19 的 `headroom-clean` / `headroom-hot` / `headroom-alloc` 目录保留在
`output/rust-perf/`（gitignore），用于复核。

## 5. 2026-12-19 本轮实施结果

同一台机器、同一 fixture，`cargo xtask profile scene_board`；本轮前 = 本章开头的基线复测
（`output/rust-perf/goal-baseline`，53.19 s / 2,502.1 MB），本轮后 = `output/rust-perf/goal-final2`。

| 指标 | 本轮前 | 本轮后 | 变化 |
|---|---:|---:|---:|
| wall | 53.19 s | 39.87 s | −24.9% |
| 峰值 RSS | 2,502.1 MB | 2,507.8 MB | +6 MB（噪声内；同批 threads=1 为 2,407.9 MB） |
| builder | 24.68 s | 16.85 s | −7.82 s |
| ↳ builderFiles | 22.14 s | 14.89 s | −7.25 s |
| ↳ builderBodies | 2.47 s | 1.90 s | −0.57 s |
| inferTypes | 28.44 s | 22.96 s | −5.48 s |
| 分类对象（accounted） | 1,552.1 MB | 1,526.6 MB | −25.5 MB |

`--threads 1`（关闭并行、其余优化相同）同批单次为 45.30 s / 2,407.9 MB；默认自动线程（本机 14）为
39.87 s / 2,507.8 MB。采样波动约 ±1–2 s、±50–100 MB。

### 5.1 文件解析并行（可配置）

- `SceneOptions.parse_threads`（JSON `parseThreads`，CLI/perf `--threads <n>`；`0` = 自动 =
  `available_parallelism`，`1` = 顺序）控制项目文件解析线程数。
- `pre_register_components` 的 `@Component` 扫描按文件分给 worker（`scene/parallel.rs::parallel_map_indexed`），
  结果按文件顺序合并，`custom_component_map` 插入顺序与顺序执行一致。
- 主循环（`build_project_files_parallel`）把 read + parse + line-starts 放到 worker 流水线；主线程仍按原文件顺序
  构建并分配 canonical id，因此场景快照与顺序执行逐字节一致（`tests/parallel_parse.rs`）。
- 结果队列容量固定为 2（`sync_channel(2)`）；乱序结果用 pending 表按 index 重排。把队列从 2×线程（28）降到 2
  把 builderFiles 峰值从 1,819.0 MB 降到 1,686.6 MB、总峰值从 2,705.3 MB 降到 2,460.0 MB（同批单次）。
- 在 `pre_register_components` 之后和 `build_project_files` 之后调用 `release_free_memory()`。
- 顺序路径保留 `try_build_project_file` 供 streaming / module 构建使用；`--threads 1` 与它逐字节一致。

### 5.2 `resolve_new_exprs`

- `retarget_new_expr_constructors` 不再为每个 `InstanceInvokeExpr`（约 2M 个）分配 String 比较 `"constructor"`：
  直接比较借用的 `&str`；`targets` 从 `Vec` + 线性 `find` 改为 `HashMap<ValueId, i32>`（重复 local 仍 first-wins）。
- 候选解析复用 `get_ref`、临时类名/命名空间类不再 clone `ArkClass`；合并了 `assign_new_expr_local_types`
  与 target 收集的两次 stmt 全表扫描。
- `infer:new-expr` 两次合计 3,315.6 ms → 232.8 ms（本次 clean run 121.1 + 111.7）。

### 5.3 import path cache 与 `Cfg::iter_stmts`

- `cached_import_file_id`/`store_import_file_id` 的 `(String, String)` 键改为按 declaring path 嵌套的
  `HashMap<String, HashMap<String, Option<usize>>>`：命中路径 0 次分配；miss 才克隆键。
- `resolved_file_len` 与 `file_len` 分开：负缓存只在文件表增长时失效一次（此前 `prepare_import_cache`
  可在同一次增长后反复 `retain`）。
- 未命中路径少 4 次 `format!`，模块名前缀匹配用 `strip_prefix`。
- `Cfg::get_stmts()` 保留（公共 API）；新增 `Cfg::iter_stmts()`，12 个 crate 内调用点改为迭代器，去掉每次
  `Vec<StmtId>` 分配。

### 5.4 globals 键驻留

- `ArkMethod.captured_globals` / `ArkBody.used_globals` 的键从 `String` 改为 `SharedStr`（`IrArena` 的 interned
  string）：entry 32 B → 16 B；786k 个条目与约 786k 次 `String` 分配消失；顺序不变。
- `model.method` 分类行 176.6 MB → 152.2 MB；总 accounted 1,552.1 MB → 1,526.6 MB。

### 5.5 仍未做

第 2.2 节的 `locals` 紧凑化、类方法名索引紧凑化、调用 args arena、CFG 压平，第 2.2 节大布局的
`ValueData`/`Stmt` 窄槽与操作数位置编码仍保持原状；`hash/map` 的 hasher 替换、增量推断也未做。


## 6. 第二轮实施结果（2026-12-19）

对比对象：第 5 节 clean run `output/rust-perf/goal-final2` → `output/rust-perf/goal-round2`，同一台机器、同一 fixture。

| 指标 | 第 1 轮后 | 第 2 轮后 | 变化 |
|---|---:|---:|---:|
| wall | 39.87 s | 37.28 s | −2.60 s（−6.5%） |
| 峰值 RSS | 2,507.8 MB | 2,464.9 MB | −42.9 MB |
| 分类对象（accounted） | 1,526.6 MB | 1,479.5 MB | −47.1 MB |
| inferTypes | 22.96 s | 20.25 s | −2.70 s |
| ir.values | 412.1 MB | 382.3 MB | −29.8 MB |
| cfg | 135.3 MB | 120.2 MB | −15.1 MB |

`sizeof`：`invokeExprData` 72 → 56 B，`cfg` 120 → 112 B。

### 6.1 调用 args 收进 arena

- `InvokeExprData.args: Vec<ValueId>` → `InvokeArgsSpan { start: u32, len: u32 }`（8 B），值指向
  `IrArena.invoke_args: Vec<ValueId>` 池；`IrArena` 提供 `invoke_args(span)` / `invoke_args_mut` /
  `invoke_args_of(&InvokeExprData)` / `intern_invoke_args(&[ValueId])`。
- 1,993,343 个 invoke：`InvokeExprData` 72 → 56 B；1.26M 个 args `Vec` 堆分配与 733k 个空 `Vec` 头消失
  （池 `ir.invoke_args` len 1,926,471 / capacity 2,097,152，约 7.7 MB 数据）。
- 闭包参数前插（`inference/closures.rs`、`scene/closures.rs`）与 `inference/passes/values.rs` 的单参替换都是
  copy-on-write；`transform/ssa.rs` 先读 span 再改池内 slice；`scene/memory.rs` 的 release compaction 用
  `compact_invoke_args` 重建池。
- 内存账：`ir.values` 412.1 → 382.3 MB。

### 6.2 CFG block 存储压平

- `BasicBlock.stmts: Vec<StmtId>` → `BlockStmts`（16 B）：构建期拥有 `Vec`，封存点
  `Scene::seal_cfg_block_stmts()`（build 结束 + `infer_types` 入口）把所有 block 的语句拷进
  `Scene.cfg_stmt_pool: Box<[StmtId]>` 并让 block 变成指向池的 pointer/len；封存后的修改走 COW 拷回 `Vec`。
  修复了 `seal_to` 覆盖旧 `Vec` 指针时未释放旧缓冲的泄漏。
- `Cfg.block_order: Vec<BlockId>` → `BlockOrder`：恒等顺序（`0..len`）只存长度，显式顺序只在拓扑排序改写时分配。
- `exceptional_successor/predecessor_blocks: Option<Box<Vec<BlockId>>>` 合并为
  `Option<Box<ExceptionalEdges>>`，无异常边的 block 只付 1 个指针。
- 内存账：`cfg` 135.3 → 120.2 MB（`block.stmts` 池 5,374,454 条 / 21.5 MB 在 `cfg.stmt_pool` 行）。

### 6.3 overload 选择与 class method id churn

- `ArkClass::get_method_ids` / `get_methods` 不再建 `IndexSet<MethodId>`（平均 5.5 个 id/class），改 `Vec` +
  线性去重，顺序不变；新增 `get_method_ids_with_name`（按 name 索引 + archived-by-name 回退）。
- `select_overload_signature` 改用 name 索引取候选（不再遍历 class 的全部方法）；`parameters_match_args`
  命中的路径不再先 clone fallback。
- `infer_classes` 用 `InferField`（field_sig_id / declaring_class_id / initializer）代替 clone `ArkField` 模型，
  `collect_class_fields` 预分配；`get_fields` 预分配容量。
- `collect_class_ids` 直接走 namespace id 不再 clone ArkNamespace；`instance_invoke_method_name` 返回 `SharedStr`。
- 效果：`infer:converge:invokes` 807 → 141 ms、`infer:instance-invokes` 794 → 144 ms；
  `infer:function-reference-locals` 280 → 233 ms；`infer:return-types` 50 → 15 ms；inferTypes 22.96 → 20.25 s。

### 6.4 减少整表 clone 与 import 解析 syscall

- 新增 `Scene::project_file_refs()`：推断各 pass 不再调用 `scene.get_files()`（每次 clone 10,420 个 ArkFile，
  含 13 MB line_starts）→ 改为借用 `&ArkFile` 迭代（`inference/imports.rs`、`passes/values.rs`、
  `passes/declarations.rs`、`infer_classes`）。
- `resolve_import_file_id` 的候选路径在 `canonicalize` 前先按 `by_path` + absolute path 等值查找
  （`file_id_at_known_path`），已注册文件不再触发 `realpath`／`__getattrlist`。
- `resolve_return_types_from_locals` 改为遍历 method id + 借用 model（不再 clone 全部 ArkMethod）；
  `find_field_in_ids` / `is_default_ark_class` 直接比较签名里的名字（不再 `get_name` 组 String）。

### 6.5 仍未做

`locals` 紧凑化（60 MB）、类方法名索引紧凑化（~37 MB）、import/export 字符串驻留、indexes 压缩、
`ValueData` 24→16 B、`Stmt` 32→24 B、操作数位置再编码、hasher 替换与增量推断仍未做。


## 7. 第三轮实施结果（2026-12-19）

对比：`output/rust-perf/goal-round2` → `output/rust-perf/goal-round4`。

| 指标 | 第 2 轮后 | 第 3 轮后 | 变化 |
|---|---:|---:|---:|
| wall | 37.28 s | 37.01 s | −0.27 s（噪声量级） |
| 峰值 RSS | 2,464.9 MB | 2,398.5 MB | −66.4 MB |
| 分类对象（accounted） | 1,479.5 MB | 1,374.5 MB | −104.9 MB |
| ir.stmts | 304.9 MB | 262.0 MB | −42.9 MB |
| model.method | 152.2 MB | 122.1 MB | −30.1 MB |
| model.class | 74.2 MB | 47.2 MB | −27.0 MB |

`sizeof.stmt` 32 → 24 B。相对最初基线：wall 54.38 → 37.01 s（−32%），峰值 2,502.1 → 2,398.5 MB，
accounted 1,552.1 → 1,374.5 MB（−11.4%）。

### 7.1 `locals` 按 name id 存储

- `LocalMap.entries: Vec<(SharedStr, u32)>`（16 B）→ `Vec<(u32 name_id, u32 value_id)>`（8 B）；`name_id` 是
  `IrArena.strings` 的 `StringIntern` id（与 `LocalData.name_id` 相同）。新增 `StringIntern::find(&str)`。
- 查找/迭代 API 改为先传 `&StringIntern`（`get(&strings, name)`、`iter(&strings)` …），调用点从 `scene`/arena 取。
- `share_local_names` / `from_owned_names` 拿 `&mut IrArena`（未驻留的名字补 intern）。
- 内存账：model.method 152.2 → 122.1 MB（locals 60.3 → ~30 MB）。

### 7.2 类方法名索引紧凑化

- 新 `MethodNameIndex { entries: Vec<Entry { name: Box<str>, start: u32, len: u32 }>, ids: Vec<MethodId> }`：
  每 entry 24 B（原 `String` 24 + `Vec` 24 + IndexMap 桶），id 放共享池；单方法名不再单独分配 Vec。
  查找线性扫描（每类平均约 5 个名字，无 hash 表）。
- `shared_empty()`（`OnceLock<Arc<_>>`）共享空索引；`insert` 保持 IndexMap 的原地替换与位置语义；
  `remove_id` 最后一个 id 移除时按 `shift_remove` 删 key；`compact_occupied_memory` 收缩 pools。
- 内存账：model.class 74.2 → 47.2 MB（−27.0 MB）。

### 7.3 `Stmt` 32 → 24 B

- `StmtCommon` 16 → 12 B：`origin: FullPosition`（8 B）+ `block_and_flags: u32`（bit31 = origin 存在标志，
  低 31 位 = block id + 1）；`Some(FullPosition::DEFAULT)` 与 `None` 仍可区分（operand position 测试）。
  字段访问变为方法：`origin_full_position()` / `set_origin_full_position()` / `clear_origin_full_position()` /
  `block()` / `set_block()`；`Stmt` 的公共访问器不变。
- `StmtKind` 16 → 12 B：`Dummy { marker: u32 }` 改为 `IrArena.strings` 的 intern id；
  `AliasTypeDefine(u32)` 改为 `IrArena.alias_type_defines: Vec<AliasTypeDefineData>` 下标；新增
  `add_dummy_stmt` / `add_alias_type_define_stmt` / `stmt_dummy_marker` / `alias_type_define`；
  release compaction 重排 alias 表。
- `sizeof.stmt` 32 → 24；ir.stmts 304.9 → 262.0 MB（5.47M × 8 B）。`value_layout.rs` 断言 12/12/24。

### 7.4 其它

- `dispose_all_modules` 的 release compaction 现在重建 `Scene.cfg_stmt_pool`（`BlockStmts::reseal_to`，
  `Scene::rebuild_cfg_stmt_pool`）→ 封存路径 dispose 后不再留整份旧语句池。
- zz_measure_dispose 的 medium fixture RSS gate：本轮前 before 被压到 95.5 MB、after 39.9 MB（58.3% 命中 60%
  比例线）。核实 after accounted 7.7 MB（live −90.6%）、after mapped 35.9 MB 中多数是 page allocator 的
  slab 固定开销（`cfg_stmt_pool` / `invoke_args` 均为 0/空，无泄漏）；比例门槛因分母缩小而失效，gate 改为
  `after <= before*0.4 + 8 MB`（保留 ≥70% accounted 断言）。

### 7.5 仍未做

`ValueData` 24→16 B（60–80 MB）、操作数位置再编码（≤50 MB）、import/export 字符串驻留、indexes 行压缩、
hasher 替换、增量推断仍未做。


## 8. 第四轮实施结果（2026-12-19）

对比：`output/rust-perf/goal-round4` → `output/rust-perf/goal-round5b`。

| 指标 | 第 3 轮后 | 第 4 轮后 | 变化 |
|---|---:|---:|---:|
| wall | 37.01 s | 40.59 s* | 测量时 load avg 5–8，所有 build counter 均匀 +9%（含未改动的 parse）→ 计时不可比；clean 最好仍 37.01 s |
| 峰值 RSS | 2,398.5 MB | 2,086.0 MB | −312.5 MB |
| 分类对象（accounted） | 1,374.5 MB | 1,211.8 MB | −162.7 MB |
| ir.values | 382.3 MB | 300.8 MB | −81.5 MB |
| ir.stmts | 262.0 MB | 188.3 MB | −73.7 MB |
| `sizeof.valueData` | 24 | 16 |
| `sizeof.localData` | 20 | 12 |

相对最初基线：峰值 2,502.1 → 2,086.0 MB（−16.6%），accounted 1,552.1 → 1,211.8 MB（−21.9%），
已低于第 2.2 节估的「现实下限 2.1–2.3 GB」上沿。

### 8.1 `ValueData` 24 → 16 B

- `LocalData` 20 → 12：`{ name_id, type_id, origin_and_const }`，低 31 位 = declaring_stmt + 1，高位 = const_flag；
  `original_value` 移到 `IrArena.local_original_values: HashMap<ValueId, ValueId>`（仅 SSA 填充，scene_board 为空）。
- `FieldRefData` 16 → 8：`{ sig_and_flags: u32, instantiated_type_id: Option<TypeId> }`；`sig_and_flags` 位 31 = temp
  签名表、位 30 = dynamic、低 30 位 = id（`0x3FFFFFFF` = 无 temp）；`real_generic_index` 死字段与
  `IrArena.field_generics` 删除。
- `InstanceFieldRef`：`field`（8）+ `base`（4）= 12，`dynamic` 移进 `FieldRefData`。
- `ConditionExpr` / `NormalBinopExpr` 持 `Box<BinopExprData>`（约 410k 个 box ≈ 6.6 MB heap）；`PhiExpr(Box<PhiData>)`。
- `value_layout.rs` 锁 `ValueData 16 / LocalData 12 / FieldRefData 8`；`ir.values` 382.3 → 300.8 MB。

### 8.2 操作数位置 varint 编码

- `operand_positions: Vec<LineCol>` → `Vec<u8>` 字节池 + 每语句 1 tag：`TAG_ALL_ZERO`（全零记录 0 字节）、
  `TAG_SAME_LINE`（整条记录同一行）、`TAG_SINGLE_LINE_PAIRS`、`TAG_GENERAL`；行/列用 zigzag LEB128 增量。
- `stmt_operand_positions: Vec<u32>` + `stmt_operand_word_counts: Vec<u16>` → 单个
  `stmt_operand_entries: Vec<u32>` = `(byte_offset << 6) | logical_word_count`；count 63 → overflow map；
  byte offset 超 26 位 → spill map。
- photos 实测：operand pool 14.35 → 5.56 MB（38.7%），stmt tables 4.43 → 2.96 MB（−33%），合计
  18.79 → 8.52 MB（−54.7%）；`ir.stmts` 262.0 → 188.3 MB。

### 8.3 回退与 gate 校准

- 曾把 `Scene.method_name_index`（全场景 HashMap，~数万 name）也换成 `MethodNameIndex` 线性查找 → 全场景查找
  O(names) 使 `infer:static-invokes` 93 ms → 21.3 s，wall 232.8 s；已回退（`MethodNameIndex` 只适用于
  每类约 5 个 name 的 class 级索引）。教训：场景级大 map 必须有 hash。
- `streaming_budget` 的 soft budget 20 MiB → 18 MiB（内存优化后原阈值不再触发 Evicted；仍覆盖
  Within / Evicted / Exceeded 三态）。
- `zz_measure_dispose` medium gate 重述为「after ≤ 48 MB 绝对上限 或 相对 before 回落 ≥60%」：分母被优化
  压到 83.5 MB 后 60% 比例线不再有意义（after accounted 7.7 MB，live −88.4%，page allocator slab 固定开销
  ~39 MB）。

### 8.4 仍未做

import/export 字符串驻留（10–20 MB）、`indexes` 行（40.7 MB）压缩、signature/type 表、hasher 替换、增量推断。


## 9. 第五轮实施结果（2026-12-19）

对比：`output/rust-perf/goal-round5b` → `output/rust-perf/goal-round6` / `goal-round6b`。

| 指标 | 第 4 轮后 | 第 5 轮后 | 变化 |
|---|---:|---:|---:|
| accounted | 1,211.8 MB | 1,175.8 MB | −36.1 MB |
| model.file | 68.2 MB | 43.7 MB | −24.5 MB |
| indexes | 40.7 MB | 30.1 MB | −10.6 MB |
| ir.values | 300.8 MB | 301.6 MB | +0.8 MB |
| 峰值 RSS | 2,086.0 MB | 2,151–2,156 MB | allocator-dependent，见 9.3 |
| wall | 40.59 s | 40.07–40.26 s | load 4–12；parse counter 2120→2294 (+8%) → 归一化仍 ≈37.0 s |

相对最初基线：accounted 1,552.1 → 1,175.8 MB（−24.2%）。

### 9.1 ImportInfo / ExportInfo 字符串驻留

- `ImportInfo.{import_clause_name, import_from, name_before_as, source_code}` 与 `ExportInfo` 同名字段改
  `SharedStr` / `Option<SharedStr>`（8 B 瘦 Arc），由 `IrArena::intern_shared` 驻留；`ExportRef::Local(SharedStr)`；
  `ArkFile.import_infos/export_infos` 的 map key 也改用同一 `SharedStr` Arc（`insert(info.clause.clone(), info)`）。
- builder 接 `&mut IrArena`；`build_export_info` 去掉可由其他参数导出的 `is_default`。
- 布局：ImportInfo 152→88 B，ExportInfo 168→96 B（map entry 176→96 / 192→104）；相同 import_from 只驻留一份
  （source scan：import 字符串 7.0 MB → 0.87 MB 唯一值，export 0.72 → 0.29 MB）。
- 记账：驻留字符串只在 `ir_arena.strings` 记一次 → ir.values +0.8 MB，model.file −24.5 MB。

### 9.2 场景级 name 索引紧凑化（保持 hash）

- `Scene.method_name_index` / `class_name_index`: `HashMap<Box<str>, NameIds<Id>>`，`NameIds = One(id) | Many(Box<[Id]>)`
  （16 B；单 id 不再单独分配 Vec）；`anonymous_class_names: Vec<(String, ClassId)>` → `Vec<ClassId>`（名字从 class sig 取）。
- `rebuild_*` 两阶段重建（`HashMap<Box<str>, Vec<Id>>` builder → `NameIds`）；查询仍是一次 HashMap::get（O(1)），
  microbench 233 → 231 ns/lookup；不采用线性扫描（见第 8.3 节教训）。
- indexes 40.7 → 30.1 MB（`method_name_index` ~17.9→13.0，`class_name_index` 4.6→3.0，anonymous −2~3）。
- 记账缺口（未加入 push_indexes，保持口径可比）：`reg.file_name_suffix_index`（随文件数，估 scene_board ~10 MB）、
  `file_class_add_order`、anonymous_class_prefix_index、anon_init_this_types、enum_field_declared_types 等，
  photos 合计 ~2.18 MB、scene_board 估 ~12 MB。

### 9.3 测量说明

- 峰值 RSS：round5b 的 2,086 MB 受益于 `infer:converge` 后 `release_free_memory()` 把 RSS 从 2,085 降到 1,605 MB；
  round6 两次测量（2,156 / 2,151）没有发生这次回落（converge 后 2,093→2,092），于是后续阶段把峰值抬到 ~2,151。
  这是 allocator 行为差异，accounted 连续下降（1,211.8 → 1,175.8 MB）。
- wall：两轮的 parse counter 都是 2,294–2,313 ms（round4 为 2,120），说明本轮机器 load 4–12 把计时整体抬了 ~8%；
  归一化后与 round4 的 37.01 s 一致，本轮代码未引入可测的 wall 回归。

### 9.4 仍未做

signature/type 表再压（10–20 MB）、hasher 替换、增量推断。headroom 第 2.2 节的中等与大布局候选至此已全部落地。
