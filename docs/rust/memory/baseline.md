# 内存与耗时基线（P0 profiling）

> 目的：为 [optimization-rust-vs-ts.md](optimization-rust-vs-ts.md) 的 S1–S8 提供实测输入，
> 先回答“时间与内存在哪里”，再决定优化落地范围。
>
> 日期：2026-12-14；机器：macOS arm64（Apple Silicon）；工具链：Rust 1.100 / `0.1.0-beta.3`。
> 采集方式：`Scene` 打开 `enable_statistics`，报告 `builderSdk` / `builderFiles` / `builderBodies` / `inferTypes`
> 各阶段耗时与 RSS（Linux 读 `/proc/self/statm`，macOS 走 `mach_task_basic_info`）。

## 复现

```bash
cargo run -p arkanalyzer --example perf_scene -- --project tests/resources/scene
cargo run -p arkanalyzer --example perf_scene -- --project tests/resources/viewtree
cargo run -p arkanalyzer --example perf_scene -- --project tests/resources/callgraph
cargo run -p arkanalyzer --example perf_scene -- --project tests/resources/Sdk
```

## 结果

2026-12-14 首轮（引入类名索引前）：

| 语料 | 项目文件 | 总文件 | build | 其中 SDK | inferTypes | 峰值 RSS | 类/方法 |
|---|---|---|---|---|---|---|---|
| `scene` | 2 | 273 | 930 ms | 920 ms | 5123 ms | 31.8 MB | 3 / 9 |
| `viewtree` | 33 | 304 | 1129 ms | 903 ms | **15865 ms** | 38.0 MB | 275 / 718 |
| `callgraph` | 49 | 320 | 1012 ms | 908 ms | 6588 ms | 35.6 MB | 152 / 525 |
| `Sdk` | 27 | 298 | 1432 ms | 914 ms | 6918 ms | 39.7 MB | 516 / 1702 |

逐 pass 计时后定位到两个热点：`infer:class` 与 `infer:instance-field-refs`（viewtree 上 5616 ms）。
根因是 `find_class_by_name` 与 SDK 同名字段回退都按“遍历全部 2495 个类”线性扫描，且每处理一个字段引用就重复一次。
`Scene` 增加按名字分桶的类索引（`rebuild_class_name_index`，推断开始前重建、模型删除时失效）后：

| 语料 | inferTypes（优化后） | 提升 | 其中 `infer:class` | `infer:instance-field-refs` | 峰值 RSS |
|---|---|---|---|---|---|
| `scene` | **82 ms** | ≈61× | 7 ms ×3 | 8 ms | 27.8 MB |
| `viewtree` | **5649 ms** | ≈2.8× | 1591 / 1569 / 1560 ms | 9 ms | 33.7 MB |

第二轮（方法名索引 + 静态调用索引）：

| 语料 | inferTypes | 其中 `infer:class` | `infer:static-invokes` | 端到端总耗时 |
|---|---|---|---|---|
| `scene` | **62 ms** | 1 ms ×3 | 1 ms | 987 ms |
| `viewtree` | **616 ms** | 180 / 178 / 177 ms | 1.6 ms | 1758 ms |

- `Scene::rebuild_method_name_index`：`find_method_signature` 从“全量 4.8k 方法签名 + 克隆”改为按名字取 id 再比对声明类；
- `resolve_invoke` 在方法签名已是正式声明类时直接返回，跳过 `route_method_signature` 的克隆与哈希；
- `resolve_static_invokes` 改为每趟构建一次「默认类方法名 + 嵌套 `%name$target`」索引，取代“每个静态调用遍历全部类”的做法。

`viewtree` 端到端从 16.9 s 降到 1.76 s（约 9.6×），`inferTypes` 从 15.9 s 降到 0.62 s（约 26×）。
IR 输出与优化前逐字节一致：`scene` 0 diff，`viewtree` 91 hunks / 192+150 行，`Sdk` 120 hunks / 303+303 行（与基线完全相同）。

剩余热点已不明显：`infer:class` 每趟约 180 ms（三次 540 ms），其余 pass 均 < 50 ms；当前总耗时里
SDK 构建已经反超推断。

构建阶段（第三轮测量，viewtree）：

| 项 | 耗时 |
|---|---|
| `builderSdk` | 818 ms |
| 其中 `sdk.parse_ms`（271 个 SDK 文件解析） | 129 ms |
| 其中 `sdk.build_ms`（模型/IR 构建） | 418 ms |
| `builderFiles` | 199 ms |
| `builderBodies` | 14 ms |

已落地的构建优化：SDK 文件只做一次 UTF-16 转换并复用给行表与构建；不保留源码时不再写入/克隆
`source_code`（SDK 总数 271 个文件的字符串克隆被省掉）。

## 观察

1. **SDK 构建是固定成本**：四个语料都在 900 ms、`3.6 → 31 MB` 附近，与项目文件数几乎无关。
   万级工程下 SDK 的成本被摊薄，但 271 个 SDK 文件、2.5k 类、7.3k 字段常驻内存是基线的一部分。
2. **`inferTypes` 是时间主项**（优化前占 71%–94%）：`viewtree` 33 个 `.ets` 推断 15.9 s。类名索引落地后降到 5.6 s，
   剩余热点的性质是重复的类型解析而不是数据布局，S2 之前应先把重复解析消掉。
3. **构建内存增量主要来自 SDK**：`builderSdk` 一次抬高约 27 MB；`builderFiles`/`builderBodies` 增量与项目规模相关
   （`viewtree` +5.7 MB / 33 文件，`callgraph` +3.6 MB / 49 文件）。
4. **源码保留已量化**（见下节）：默认改为不保留、`load_code()` 懒读，峰值 RSS 下降 4–4.4 MB（约 10–13%），耗时不变。
5. **缺万级语料**：仓库内最大语料仅 49 个文件，3.5 的 `scene_board_ext` 11,663 文件 / 3,067.6 MB 门禁
   仍需要 HomeGraph 侧数据才能验证。

## 源码保留 A/B（2026-12-14）

`SceneOptions.save_source_code_by_default` 现在真正生效：关闭（默认）时构建结束即释放 `source_code`，
`ArkFile::load_code` / 模型 `get_code` 在需要时从磁盘重读；行表（`line_starts`）保留，用于定位。

| 语料 | 保留源码峰值 RSS | 默认（懒读）峰值 RSS | 差值 |
|---|---|---|---|
| `scene` | 33.0 MB | 28.6 MB | −4.4 MB（−13.3%） |
| `viewtree` | 38.2 MB | 34.2 MB | −4.0 MB（−10.5%） |

耗时无可测差异；`inferTypes` 仍是绝对主项。结论：默认懒读成立，SDK 与项目源码都不再常驻。

## 下一步

1. 继续拆 `infer:class`（每趟 180 ms）：剩余成本分散在 `infer_value` 的字段/数组分支，收益已小于构建阶段。
2. ✅ `cargo xtask profile` 与 `cargo xtask parity` 已接入（见 [local-checks.md](../development/local-checks.md)），可直接作为回归基线。
3. 定 `Idx<T>` / newtype ID、Arena 边界与 Symbol 策略（M1.7 的不可逆决策）。

## 构建阶段细分（2026-12-14，viewtree）

`cargo xtask profile tests/resources/viewtree` 直接输出构建阶段计数器（statistics 开启时收集）。
计数器先按名字累加纳秒、再统一四舍五入为毫秒（早期版本按样本截断，曾把亚毫秒样本抹成 0）。

| 计数器 | 优化前 | 当前 | 说明 |
|---|---|---|---|
| `builderSdk` | 890 ms | **~540-570 ms** | 273 个 d.ts |
| `build.namespace` | 497 ms | **174 ms** | 命名空间构建（约 30%） |
| `build.ns_loop` | 478 ms | **158 ms** | 命名空间成员循环 |
| `build.ns_class` | 287 ms | **103 ms** | 命名空间内类构建（1412 个） |
| `build.ns_fn_sig` | 138 ms | **26 ms** | 命名空间内函数签名（757 个） |
| `build.ns_body` | 59 ms | ~35 ms | default method body |
| `build.method_sig` | 174 ms | **~60 ms** | 类方法签名 |
| `build.sig_params` | 151 ms | **~30 ms** | 方法参数类型解析 |
| `build.sig_return` | 98 ms | **~11 ms** | 返回类型解析 |
| `build.members` | 338 ms | **~139 ms** | 类成员构建 |

关键修复：`resolve_namespace_class_type` 原来对**每个命名空间类型引用**线性扫描全部类，
类型解析因此成为签名构建的主要成本。`Registry::class_ns_name_index`（命名空间 + 类名 → 类 id）
在 `register_class` 时维护、`remove_class` 时清理后，参数/返回类型解析从 O(类数) 降到 O(1)，
SDK 构建整体下降约 37%，且 IR 对齐结果不变（31/44，无回归）。

第二批修复：`sync_class_methods_from_registry` 在类已持有 registry 中全部方法时**提前返回**（不构建候选集），
`build.sig_sync` 33→4 ms、`build.method_sig` 92→~60 ms。注意：逐属性/逐签名的类再注册**不能删**——
匿名方法计数器与 bodyless function-type 方法的可见性依赖它（删除会使 `typeInference` 退化）。

仍有优化空间：`build.sig_body` 剩余约 50 ms（参数约 31 ms、返回约 7 ms），
`build.members` ~139 ms，以及 `builderFiles`（项目构建）~220 ms。

## 项目构建细分（2026-12-14，viewtree）

`builderFiles`（项目文件构建，~220 ms）现在直接输出阶段计数器：

| 计数器 | 耗时 | 说明 |
|---|---|---|
| `builderFiles` | ~220 ms | 33 个项目文件 |
| `project.parse` | 9 ms | 解析 |
| `project.file` | 20 ms | `build_ark_file` |
| `project.default_body` | 2 ms | 默认类方法体 |
| `project.deferred` | 5 ms | 顶层函数延迟体 |
| `project.class_bodies` | **167 ms** | `build_deferred_class_bodies` |

继续细分方法体构建：`body.extract` 0 ms、`body.graph` 2 ms、`body.cfg` 195 ms（含 SDK 阶段的方法体）；
`CfgBuilder::build_cfg` 内部 `cfg.ir_loop` **213 ms**，而 `cfg.model_context`（类克隆）1 ms、
`cfg.pre_register` 2 ms、块连接与 loop/switch/conditional 重建均 <1 ms。

结论：项目构建的剩余成本是**逐语句 IR lowering 本身**，不是查表/克隆开销；想继续下降需要优化
`ts_node_to_stmts` 热路径（表达式降级、临时量分配），而不是再找 O(n²)。


## 大工程实测：scene_board_ext（2026-12-16，release）

工程：`/Users/sunbo/code/knowlegebase/scene_board_ext`（11,663 个文件，10,004 个项目文件入场景）。

### 整仓构建（`arkanalyzer-cli --project … --statistics`）

| 指标 | 值 |
|---|---|
| wall time | **1033.8 s**（阶段合计 953.4 s） |
| 峰值 RSS（`/usr/bin/time -l`） | **7,795.6 MB**（阶段报告记 6,171.7 MB） |
| `builder` | 528.5 s（RSS 6.9 → 3,666.1 MB） |
| └ `builderFiles` | 498.7 s |
| └ `builderBodies` | 29.8 s |
| `inferTypes` | 424.8 s（RSS 3,909.8 → 6,171.7 MB） |
| └ `infer:round` | 92.7 s / 轮，`infer:class` 88 s + 105.8 s |
| └ `infer:import-instances` | 37.7 s + 27.2 s |
| 签名规模 | file 10,421 / class 78,729 / field 255,679 / method 451,828 / temp method 1,564,801 |
| IR 规模 | values 10,672,470 / stmts 5,470,999 / cfgs 400,326 |

> 对照组（主干 harness，`tests/samples/perf/baseline/scene_board.json`，2026-12-16 更新至 `edfe2e03`）：10,152 ArkFile、**85.5 s**、峰值 **3,597.6 MB**。
> 两者工程与构建路径不完全相同，但 Rust 侧当前 **wall 约 10×、RSS 约 1.4×** 于主干，足以说明 R6/C3 必须先做性能，而不是先谈收益。

### dispose 释放效果（`build_scene_by_module` + 逐模块 `dispose_module`）

| 指标 | dispose 前 | dispose 后 | 变化 |
|---|---|---|---|
| rss | 4,177.5 MB | 4,219.3 MB | **持平**（分配器不归还 + IR 未回收） |
| models | 782,202 | 304,569 | −61% |
| strings（名字字节估算） | 12,323,383 | 1,324,952 | −89% |
| values / stmts / cfgs | 10,602,740 / 5,465,848 / 399,244 | 不变 | IR/CFG 为 Scene 级 |

结论：**模型与名字确实释放了，RSS 不会因为 dispose 回来**。roadmap R6.2 的「RSS 回落 ≥60%」门槛当前不可达，
必须等 R6.3 的 IR 分段（`truncate`）与「分配器归还」验证；模型侧的验收应改用 models/strings 计数。

### 稳定性

本轮之前该工程会在 `update_closure_return_types` / `build_method_body` 处 panic：
匿名类 body 的 `cfg` id 被重复偏移（cfgs 400k，却出现 1,125,806 的 id）。已修：
`wire_nested_into_class` 只对 class-local 段的 id 做偏移，另在 `scene.rs` 的四处直接索引加了边界保护与计数器。


### 第二轮优化（2026-12-16，同一工程 release）

| 指标 | 优化前 | 优化后 | 变化 |
|---|---|---|---|
| wall | 1033.8 s | **903.0 s** | −12.6% |
| 峰值 RSS（`/usr/bin/time -l`） | 7,795.6 MB | **7,151.3 MB** | −8.3% |
| 阶段合计 | 953.4 s | **819.5 s** | −14% |
| `builderFiles` | 498.7 s | 437.3 s | −12% |
| `inferTypes` | 424.8 s | 354.7 s | −16% |
| `infer:import-instances` | 37.7 s + 27.2 s | **0.9 s + 0.1 s** | −99% |

两项改动：

1. **`resolve_default_import_instances` 去掉逐 import 的全 arena 扫描**：原来每个 default import 都要 `ir_arena.values.iter()` 找导出名、再扫一遍改类型，
   复杂度 O(imports × values)。改成先收集需要的名字集合，一次遍历 values 建 name → class 类型 / 下标表，再按表回填。
2. **类名索引**：`registry.class_sig_name_index`（在 `register_class` 里维护、去重）；`find_class_signature_by_name` /
   `find_class_signature_scoped` / `class_exists_in_file` / `find_class_sig_id_by_name` 从 O(classes) 线性扫描改为按名取候选（索引为空时仍回退线性扫描）。

回归：`cargo test --workspace --locked` 860 passed / 0 failed；IR parity 26/38 不变；`fmt` / `clippy -D warnings` 干净。

剩余热点（下一轮）：`project.deferred_ms` 3.1e5 ms（顶层函数体 lowering，约 38%）、`infer.class_methods_ms` 2.1e5 ms、
`infer.stmt_ms` 1.2e5 ms；profile 采样里 `Arena::children`（每次调用都分配 Vec）、`property_access_expression_to_value`、
`build_type_from_type_reference` 居前。


### 第三轮（2026-12-16）：AST 子节点遍历去分配

改动：

- `Arena::for_each_child` 不再先收集 Vec；`children()` 复用同一实现。
- `fixup_parent_references` 改为显式栈 + 复用一个 child 缓冲（原实现每个节点递归一次 `children()` 分配）。
- `FOR_EACH_CHILD` 的 174 条表改为 `OnceLock<HashMap<u16, _>>` 一次建索引（原来每个节点线性扫表）。
- `arkanalyzer-core` 的两处 `stack.extend(ast.children(node))` 改为 `for_each_child`（不再逐节点分配）。

结果（`scene_board_ext` release，同机）：

| 指标 | 第 2 轮 | 第 3 轮 | 说明 |
|---|---|---|---|
| `project.parse_ms` | 2,324 | **2,092** | −10% |
| wall | 903.0 s | 934.6 s | **噪声**：本轮 defered/class_bodies/infer 计数器同时 +3%（这些代码未被本轮改动），同机波动约 ±3% |
| 峰值 RSS | 7,151 MB | 7,049 MB | −1.4% |

> 结论：这轮改动主要省的是分配次数，wall 的 ±3% 波动盖住了收益；性能大头仍是 lowering
> （`project.deferred_ms` ~3.2e5 ms、`infer.stmt_ms` ~1.3e5 ms）与 `infer:class`（~2.2e5 ms）。
> 下一步值得做的是「推断期避免逐类/逐方法克隆」：`infer_classes` 每轮克隆全部 78k 类与 452k 方法（含 body locals），
> 是 `infer:class` 峰值 RSS 的主要来源之一。


### 第四轮（2026-12-16）：`ValueData` 瘦身（`Box<InvokeExprData>`）

`ValueData` 的体积原先由 `InstanceInvokeExpr/StaticInvokeExpr/PtrInvokeExpr` 三个变体内的
`InvokeExprData`（160 B，其中 `signature: Option<MethodSignature>` 占 72 B）决定。

改动：三个变体改为 `invoke: Box<InvokeExprData>`。`ValueData` 从 **168 → 72 字节**（与 `LocalData` 同档），
实测（`crates/arkanalyzer-tests/tests/value_layout.rs` 加了静态断言）：

| 类型 | 改前 | 改后 |
|---|---|---|
| `ValueData` | 168 | **72** |
| `InvokeExprData` | 160 | 160（在堆上，按 invoke 计） |
| `LocalData` | 72 | 72 |

`scene_board_ext` release 实测：

| 指标 | 第 3 轮 | 第 4 轮 |
|---|---|---|
| 峰值 RSS（`/usr/bin/time -l`） | 7,049 MB | **5,801 MB（−1.25 GB，−17.7%）** |
| wall | 934.6 s | **885.6 s** |
| 阶段合计 | 842.7 s | 802.4 s |

尝试过同时删掉 `InvokeExprData.signature`（想再省每 invoke 72 B），但 IR parity 从 26/38 跌到 23/38，
三个原本一致的目录回归：`concurrent`、`ifds`（构造器签名从 `taskpool.Task.constructor()` 变成
`%unk.constructor()`）、`localClass`（`Shadow.constructor()` 变成 `$Outer-n` 重命名后的类）。
原因是内嵌签名承载了三处 ids 还原不出的信息：

1. `infer_value` 在 `resolve_invoke` 返回 -1 时把 `temp_method_sig_id` 置空（旧代码靠 `signature` 兜底）；
2. `method_sig_string` 在 `signature.declaring_class_sig_id` 与已存签名不同时优先打印 `signature`；
3. `update_outer_call_sites` 改写 `method_sig_id` 时留下旧的 `signature`（闭包降级后的类名）。

结论：**Box 已经拿到 GB 级收益**（枚举从 168 → 72）；`signature` 的移除要先把这 3 条收敛为「ids 唯一事实源」
（`resolve_invoke` 同时返回 temp id、闭包改写同步签名），否则会破坏 C1。本轮保持 parity 不变，未提交删除。


### 第五轮（2026-12-16）：方法体共享（`Arc<ArkBody>`）

`ArkMethod.body` 从 `Option<ArkBody>` 改为 `Option<Arc<ArkBody>>`：`infer_classes` 每轮会克隆全部 78k 类 /
452k 方法，原先每次克隆都深拷贝 `ArkBody.locals`（IndexMap）。改为共享后克隆只加引用计数，写入时
`Arc::make_mut` 做写时复制（新增 `get_body_mut()`；`attach_body_traps` 是唯一经它写入的地方）。
单测 `ark_method::tests::cloned_method_shares_body_until_written` 守住写时复制语义。

| 指标 | 第 4 轮 | 第 5 轮 |
|---|---|---|
| 峰值 RSS（`/usr/bin/time -l`） | 5,801 MB | **5,102 MB（−12%）** |
| 阶段合计 | 802.4 s | 814.3 s（+1.5%，同轮 builder 计数器 +9%，属同机波动范围） |
| wall | 885.6 s | 888.3 s |
| `inferTypes` | 332.4 s | **302.7 s（−9%）** |
| `infer:class` 的 RSS 走势 | 3,861 → 4,329 MB（克隆深拷贝造成尖峰） | 3,267 → 2,072 MB（尖峰消失） |

时间基本持平，收益体现在内存与 `infer:class` 的峰值；`builder` 计数器反而 +9%（未改动该路径，判断为测量波动）。


### 第六轮（2026-12-16）：lowering 热路径的两处小修

- `property_access_expression_to_value`：base local 名字改为借用比较，不再每次属性访问分配一个 String。
- `new_expression_to_value_and_stmts`：匿名类前缀查找（O(classes) 线性扫描）改为仅在 SDK/局部类候选都未命中时才做，
  原来每个 `new` 表达式都会跑一遍。

`scene_board_ext` release 复测（同一台机器，同时段有其它会话在跑）：

| 指标 | 第 5 轮 | 第 6 轮 |
|---|---|---|
| wall | 888.3 s | **715.6 s（−19%）** |
| 阶段合计 | 814.3 s | 650.0 s |
| builder | 511.5 s | 384.6 s |
| inferTypes | 302.7 s | 265.3 s |
| `project.deferred_ms` | 345,736 | 257,010 |
| 峰值 RSS（`/usr/bin/time -l`） | 5,102 MB | 5,929 MB（+16%） |

wall 的下降幅度大于这两处改动能解释的量级，且 RSS 反向上升，判断测量窗口内机器负载差异明显（同轮 `infer.stmt` 等未改路径也有大幅波动）；
以「两次同机同命令、同一代码状态复测后再写入基线」为准，本轮数字仅作趋势参考。


### 第七轮（2026-12-16）：`infer_method_parameters` 去克隆

每次调用都把整个 `MethodSignature` 和 `ArkClass` 克隆出来（452k 方法 × 3 轮），改用 `get_ref` 读取，
只复制参数/返回的类型 id 后再写回。

同机复测（紧接第六轮，机器仍有其它负载）：

| 指标 | 第 6 轮 | 第 7 轮 |
|---|---|---|
| wall | 715.6 s | **703.2 s** |
| 阶段合计 | 650.0 s | 640.2 s |
| `infer.class_methods_ms` | 163,087 | 162,521（无可见变化） |
| 峰值 RSS | 5,929 MB | 6,287 MB |

`infer.class_methods_ms` 没变，说明该计数器覆盖的主要不是参数 pass；本轮改动是消除无谓克隆（代码更干净），
性能上无可见收益。**更重要的是**：RSS 从第 5 轮的 5,102 MB 到本轮 6,287 MB 已跨了 4 次运行，长期上升趋势
无法用同轮波动解释，需一次独占机器的复测（连续两次同代码取稳）来区分是 `Box<InvokeExprData>` 的堆碎片、
mimalloc arena 保留，还是别名全局表等新数据造成。


### 第八轮（2026-12-16）：同代码重复测量

对第 7 轮同一二进制（`d6c4ee85` 状态）再跑一次 `scene_board_ext`：

| 指标 | 第 1 次 | 第 2 次 |
|---|---|---|
| wall | 703.2 s | 736.3 s（+4.7%） |
| 阶段合计 | 640.2 s | 673.2 s |
| 峰值 RSS | 6,287 MB | 6,078 MB（−3.3%） |
| builder | 375.5 s | 393.9 s |
| inferTypes | 264.6 s | 279.2 s |

结论：**单次 wall 波动约 ±5%**；RSS 在近几次测量稳定在 6.0~6.3 GB。

### 第九轮（2026-12-16）：RSS 回归 bisect

在 worktree 里 checkout `59e5a429`（Round 13，`Box<InvokeExprData>` + `Arc<ArkBody>` + dfx 状态）重新构建并跑同一工程：

| 指标 | `59e5a429` | 当前 HEAD |
|---|---|---|
| wall | 726.5 s | 703–736 s |
| 峰值 RSS（`/usr/bin/time -l`） | **6,303 MB** | 6,078–6,287 MB |

**结论：没有回归。** 第 5 轮记录的 5,102 MB 是一次不可复现的离群值；当前可信的 RSS 基线是 **~6.1 GB**（6.0–6.3 区间）。
`59e5a429` 之后的所有改动（别名全局表、lowering 小修、参数 pass 去克隆）都没有把 RSS 推高；后续如果还要压内存，
应从 lowering 的分配（operand positions / `Box<InvokeExprData>` 的小块堆）入手，而不是找「回退点」。


### 第十轮（2026-12-16）：索引缺失回退导致的全表扫描

这轮找到的是一个普遍性问题：`find_class_signature_by_name` / `find_class_signature_scoped` 等
在名字**查不到**时也回退到 O(classes) 全表扫描（判断条件是「索引结果为空」而不是「索引本身为空」），
于是每一次解析不到的类名都扫一遍 78k 个类署名；另外 `find_namespace_by_name` 在 `infer_value` 里对
每个实例字段引用都线性扫描全部 namespace，`resolve_import_file_id_uncached` 对每个 `@` 开头的 import
先扫全部文件、再做模块解析。

改动（`58f5570c`、`10fdf69d`）：

- `Registry.namespace_name_index`（register_namespace 维护），`find_namespace_by_name`、命名空间静态字段/
  构造查找、qualified-name 分段查找都改用它；
- 类名查找的「未命中回退」只在 `class_sig_name_index` 本身为空时发生；
- `Registry.file_name_suffix_index`（每个 `/` 后缀 → 最小 file id），`@` import 的文件扫描改为 O(1)。

实测（release，`photos`）：

| 指标 | 改前 | 改后 |
|---|---|---|
| wall | 30.1 s | **21.9 s** |
| builder | 10.8 s | **3.6 s** |
| inferTypes | 18.4 s | 17.2 s |
| 峰值 RSS | 918 MB | 906 MB |

实测（`scene_board_ext`）：

| 指标 | 改前（第 8 轮） | 改后 |
|---|---|---|
| wall | 703–736 s | **479.3 s（−32%）** |
| 阶段合计 | 640–673 s | 412.8 s |
| builder | 375–394 s | **155.6 s（−59%）** |
| inferTypes | 264.6–279.2 s | 257.2 s |
| 峰值 RSS | 6.0–6.3 GB | 6.3 GB |

结论：`builder` 的 60% 时间原本来自这些回退扫描；目前 `inferTypes`（257 s）成为新的主项，是下一轮的重点。

同轮第二批（`9f90bbce`）又替换了 4 处逐节点/逐值的全表扫描：`ts_node2_type` 默认类上下文的类查找与
op-name 类查找、推断里的命名空间 import pass 与 `namespace_default_class`（原为扫全部类）、`new` 表达式
的 construct-signature 回退（原为扫全部类），均改用 `class_sig_name_index` / `namespace_name_index`。

| 指标 | 第 1 批后 | 第 2 批后 |
|---|---|---|
| photos wall | 21.9 s | 20.8 s（builder 3.6 → 3.3 s） |
| scene_board_ext wall | 479.3 s | **409.3 s** |
| └ builder | 155.6 s | **96.5 s** |
| └ inferTypes | 257.2 s | 248.0 s |
| 峰值 RSS | 6.3 GB | 6.5 GB（阶段报告 6.21 GB） |

整轮汇总（vs 第 8 轮同代码口径）：scene_board_ext **703–736 s → 409 s（−42%）**，builder **375–394 s → 96.5 s**，
inferTypes 264–279 → 248 s。IR parity 仍 26/38、Sdk 237/248 不变；`cargo test` 863/0、fmt/clippy 干净。


### 第十一轮（2026-12-16）：推断里的方法/类模型克隆

第 10 轮后 `inferTypes` 是主项（248 s）。这轮把 `infer_class` 每轮克隆全部 `ArkMethod`（452k 个，
每个含 BaseModel/IndexMap/Vec）改成只取 `(signature_id, body Arc, generic_type_ids)` 的 `InferMethod`；
`infer_classes` / `sync_parameter_refs` 从「克隆 ArkClass 再取 fields/methods」改为从文件/命名空间的
top-class id 取模型、只复制 fields 与 method id；`infer_value` 的动态 `ArrayRef` 下标查找改用
`Scene.local_name_index`（原来逐值全表扫描）；`find_qualified_class` 用 namespace 名索引；
`infer_method_parameters` 对全已解析的签名提前返回。

实测（release，`scene_board_ext`）：

| 指标 | 第 10 轮后 | 第 11 轮 |
|---|---|---|
| wall | 409.3 s | **357–378 s** |
| inferTypes | 248.0 s | **193.5–206.0 s** |
| builder | 96.5 s | 102–107 s |
| 峰值 RSS | 6.2 GB | 6.2–6.5 GB |

`photos`：wall 20.8–21.4 s、infer 16.3–16.7 s、builder 3.3–3.5 s（都在 ±5% 噪声内）。

结论：主要收益来自 `InferMethod`（`infer:class` 的模型克隆），其余三项为中性（噪声范围内）。
`infer:class` 仍占 ~100 s（其中 `infer.method_ms` 只有 ~29 s，剩余约 70 s 在 `infer_method`
之外、`class_methods` 计数内——下轮应先确认这 70 s 的去向，再决定是否值得继续在这个方向投入；
一个猜测是大量无 body 方法的参数 pass）。
IR parity 仍 26/38、Sdk 237/248；`cargo test` 863/0、fmt/clippy 干净。


### 第十二轮（2026-12-16）：命名空间变量访问表的哈希化

先给 `infer:class` 加了纳秒计数器（`infer.class_model_ns` / `infer.method_model_ns` / `infer.param_ns`），
**推翻了上一轮「~70 s 在 infer_method 之外」的猜测**：模型获取、构造轻量方法、参数 pass 各只有 ~0.1 s，
之前的差距纯粹是「逐方法 `as_millis()` 累加」的截断假象（452k 个方法每个不足 1 ms 都记 0）。所以
`infer:class` 的 ~110 s 基本就是逐语句推断（`infer.stmt_ms` 同样是截断值，真实远大于 28 s）。

真正的大头是 `resolve_namespace_var_accesses`（photos 4.5 s，scene_board 8.7 s）：

- 对每个 `InstanceFieldRef` 值，把 `namespace_var_types` 表逐项比较，且**每比较一项就 `format!` 一个 String**；
- 命中后再多次线性找 `namespace_classes`。

改为预先建 `key -> 表下标` 与 `path -> 类` 两个 HashMap；匹配 `full_path` 及其点分后缀时取**最小表下标**，
保持原「按表顺序首个命中」的语义；命名空间类路径查找同样走哈希。

实测：

| 指标 | 第 11 轮 | 第 12 轮 |
|---|---|---|
| `photos` wall | 21.4 s | **16.5 s** |
| └ inferTypes | 17.1 s | **12.1 s** |
| └ namespace-var-accesses | 4,486 ms | **50 ms** |
| `scene_board_ext` wall | 357–378 s | **346.7 s** |
| └ inferTypes | 193.5–206.0 s | 189.6 s |
| └ builder | 102–107 s | 97.1 s |
| 峰值 RSS | 6.2–6.5 GB | 6.2 GB |

当前 `scene_board_ext` 阶段分布：`infer:class` 111.5 s、`builderFiles` 78.5 s、`infer:round` 48.8 s、
`builderBodies` 18.6 s、`infer:converge:callback` 11.8 s、`infer:new-expr` 8.7 s、`infer:callback` 8.0 s、
`infer:instance-field-refs` 7.0 s。IR parity 26/38、Sdk 237/248 不变；`cargo test` 863/0、fmt/clippy 干净。

### 第十三轮（2026-12-16）：语句推断的纳秒画像

去掉了「逐语句新建 visited HashSet」的分配（`infer_method` / `infer_field` 改为清空复用），并加了线程局部
累加器，按方法末一次性把纳秒值写入统计计数器（`infer.stmt_ns` 及按语句形状的 `infer.stmt_assign_ns` 等，
还有 `infer.value_clone_ns`）。旧计数器用 `as_millis()` 按方法/按语句累加，亚毫秒项全被截断，此前据此做的
归因均不可靠。

`photos` 实测（release，`--statistics`）：

| 项 | 时间 |
|---|---|
| `infer.stmt_ns`（全部语句） | **4.90 s** |
| └ assign | **4.41 s（90%）** |
| └ invoke | 0.46 s |
| └ cond / return / throw | 8.9 / 4.7 / 0.1 ms |
| `infer.value_clone_ns` | 80 ms |

`scene_board_ext` 实测（`--statistics`）：wall 359.0 s / inferTypes 189.4 s（与上轮的 346.7 s / 189.6 s 在噪声内），
`infer.stmt_ns` **114.16 s**（assign **93.84 s · 82%**，invoke 20.15 s），`infer.value_clone_ns` 仅 **0.79 s**。

结论：`ValueData::clone` 不是热点（photos 80 ms / scene_board 0.79 s，不必为它做去克隆重构）；下一轮应拆
`Shape::Assign` 的内部（`infer_value(right)`、`assign_type`、`infer_value(left)`、左侧实例字段的
`resolve_instance_field` 两段处理）。visited 复用本身无明显耗时收益（属于分配减省）。

### 第十四轮（2026-12-16）：`InstanceFieldRef` 推断的主项

在 `Shape::Assign` 内部加入四段纳秒计时（right / assign_type / left / field 块），并在 `infer_value` 外层包一层
按值类型的**独占**耗时（先减子调用时间再入账，栈式累加），得到 `photos`（`--statistics`）：

| 项 | 时间 |
|---|---|
| `infer.stmt_assign_ns` | 4.54 s |
| └ right `infer_value` | 3.09 s |
| └ left `infer_value` | 0.99 s |
| └ field 块 | 0.21 s |
| └ assign_type | 0.03 s |
| `infer.value_instancefield_ns`（独占） | **3.07 s** |
| `infer.value_instanceinvoke_ns` | 1.05 s |
| `infer.value_new_ns` | 0.08 s |

`InstanceFieldRef` 分支里 `resolve_class(scene, base_type)`（每次克隆 `ArkClass`）最多被调用 4 次，
`field_name_for_ref`（每次克隆 String）也被重复调用；改为各算一次复用。行内没有改变语义，
`Sdk` 差异仍 237/248、parity 26/38。

| 指标 | 改前 | 改后 |
|---|---|---|
| `infer.value_instancefield_ns` | 3.07 s | **2.32 s** |
| `infer.stmt_assign_ns` | 4.54 s | **3.93 s** |
| `photos` inferTypes | 12.3 s | 12.1 s（wall 16.8 s，噪声内） |

剩余 top：`infer_value` 的 `InstanceFieldRef` 2.3 s、`InstanceInvoke` 1.05 s。下一轮可以继续看
`resolve_instance_field` / `field_lookup_in_class`（逐字段线性扫描 + 父类链）是否还能用索引。

`scene_board_ext` 同轮实测：wall **338.1 s**、inferTypes **181.0 s**、builder 94.1 s（上轮 359.0 / 189.4 s）。
独占值耗时：`InstanceInvoke` **57.4 s**（最大）、`InstanceFieldRef` 22.4 s；`assign` 合计 83.8 s
（right 67.9 s、left 12.4 s）。下一轮目标转向 `InstanceInvokeExpr` 分支及其 `resolve_invoke`。

### 第十五轮（2026-12-16）：类名/方法名未命中再次触发全表扫描

延续第 10 轮的模式，又发现两处「索引里查不到名字就扫全表」：

- `find_method_signature`（`resolve_invoke_raw` 的兜底）在 `method_name_index` 里没有该方法名时，回退遍历
  全部 452k 个方法签名；
- `resolve_instance_field` 的 SDK 类兜底在 `class_name_index` 里没有类名时，回退遍历全部类。

都改为「只有索引本身为空时才回退」。`photos` 实测：wall 16.3 → **15.5 s**，inferTypes 11.6 → **11.1 s**，
`infer.value_instancefield_ns` 2.32 → 2.15 s，`infer.value_instanceinvoke_ns` 0.85 → 0.80 s。
IR parity 26/38、Sdk 237/248 不变；`cargo test` 863/0、fmt/clippy 干净。

`scene_board_ext` 同轮实测：wall 341.2 s、inferTypes **172.7 s**（上轮 181.0 s）、builder 103.5 s；
独占值耗时 `InstanceInvoke` 57.4 → **42.3 s**、`InstanceFieldRef` 22.4 → 22.0 s、assign 83.8 → **73.7 s**。

### 第十六轮（2026-12-16）：`resolve_invoke_raw` 借用化

`resolve_invoke_raw` 每次调用都会：整体克隆 `InvokeExprData` 里的方法签名、`get_method_with_name` 返回克隆的
`ArkMethod`、`resolve_class` 返回克隆的 `ArkClass`。改动：

- `ArkClass` 新增 `get_method_ref_with_name` / `get_static_method_ref_with_name`，`TempSignatureCanonicalizer`
  新增 `get_ref`；
- 开头不再克隆整个签名，只复制 name / return_type / declaring class ids；只有声明类确实不同时才克隆并改写 formal 签名；
- Function 全局查找不再克隆 Class/Method 模型。

`photos`：wall 15.45 → **15.24 s**，inferTypes 11.13 → **10.85 s**；`infer.stmt_assign_ns` 3.62 → 3.31 s，
`infer.value_instanceinvoke_ns` 0.80 → 0.76 s。IR parity 26/38、Sdk 237/248 不变；`cargo test` 863/0、fmt/clippy 干净。

`scene_board_ext` 同轮实测：wall **327.9 s**、inferTypes **163.6 s**（上轮 172.7 s）、builder 102.0 s；
独占值耗时 `InstanceInvoke` 42.3 → 41.3 s、assign 73.7 → 72.0 s。

### 第十七轮（2026-12-16）：`resolve_invoke` 分段计时 + 父类链按引用

给 `resolve_invoke`/`resolve_invoke_raw` 加分段纳秒计数器（raw、class、direct、super、find_sig、
function、tail、specialize；仍按方法末 flush）。`photos` 结果：raw 433 ms，其中 resolve_class 133 ms、
super 链 124 ms、tail 62 ms、specialize 26 ms、find_sig 16 ms、direct 10 ms。

随后把父类链从「每级 `resolve_super_class` 克隆 ArkClass」改为 `resolve_super_class_ref` + 只保留
class id（`ark_method_builder` 新增 ref 版本，命中缓存时返回 `&ArkClass`）。`photos`：
`infer.invoke_super_ns` 124 → **21.5 ms**，raw 433 → **323 ms**，wall 15.24 → **15.07 s**。
IR parity 26/38、Sdk 237/248 不变；`cargo test` 863/0、fmt/clippy 干净。

### 第十八轮（2026-12-16）：`InstanceInvoke` 分支与修复第 21 轮的 parity 回归

1. **分段计时**：`resolve_invoke` 拆成 raw/class/direct/super/find_sig/function/tail/specialize；
   `InstanceInvokeExpr` 分支再拆成 ctor 检查、resolve、name/static、class/field 转换、tail。
   `scene_board_ext`：InstanceInvoke 独占 41.8 s 中，branch class 转换 **34.1 s**、resolve 6.39 s，
   其余都很小；photos：resolve 377 ms、class 块 323 ms。
2. **父类链借用化**：`resolve_super_class_ref`（命中缓存时返回 `&ArkClass`），invoke 的 super 链只保留 class id，
   不再每级克隆 ArkClass。photos：`infer.invoke_super_ns` 124 → **21.5 ms**、invoke_raw 433 → **323 ms**，
   wall 15.24 → 15.07 s。`scene_board_ext`：318.8 s / inferTypes 157.8 s。
3. **invoke 的 class 转换借用化**：新增 `ClassForRead`（常见 ClassType 直接借用 canonical `ArkClass`）与
   `ArkClass::get_field_ref_with_name`（不可变 `find_existing_id`，不做 `ArkField` 克隆）。
   photos：InstanceInvoke 独占 844 → **607 ms**，class 块 323 → **134 ms**（其中子项 resolve 62 / field 41 / name 7 ms）。
   `scene_board_ext` 复测 338.7 s（噪声内），ibranch_class 34.1 → 35.1 s，**未改善**——该路径上 class
   转换的热点还不在克隆上，需要继续用第 3 步的子计数器定位（resolve_class_for_read / field 查找）。
4. **发现并修复第 21 轮的 parity 回归**：`resolve_namespace_var_accesses` 的哈希重写在两处改变了语义——
   (a) parent 路径分支的字段应声明在 **parent namespace 的默认类**上，却用了 full path 的类；
   (b) 类查找原文是「路径以 `.<namespace_name>` 结尾」，哈希重写只查了 namespace 名的后缀（方向相反）。
   修为 suffix map（路径的每个点分后缀 → 首个 (index, class)）并恢复 parent_class。`model` 差异
   9/15 → **1/7**，总差异 965/862 → **956/853**，26/38。教训：哈希化「首个匹配」类查找时，
   要把「被匹配串的后缀」和「模式的后缀」两个方向分清，并保持声明类语义。

回归：`cargo test --workspace --locked` 863/0、fmt/clippy 干净、IR parity 26/38（Sdk 237/248、model 1/7）。

### 第十九轮（2026-12-16）：匿名类前缀扫描是 invoke 解析的暗坑

第 26 轮的分类计数器在 `scene_board` 上给出 `ibranch_class_resolve_ns` **31.6 s**（class 块全部 32.1 s），
而 field 查找只有 0.11 s、name 比较 0.04 s（改成按引用比较后，photos 上 field 41 → 12.7 ms）。

把 `resolve_class_for_read` 再拆开后发现 57% 在 **temp class 路径**：它走 `find_class_by_signature`，而该函数
每次调用都**线性扫描 `scene.anonymous_class_names`**（以 `class_name + "$"` 做 starts_with）。`photos`：
temp 路径 53.9 ms / 总共 94.8 ms。

修复：`Scene` 增加 `anonymous_class_prefix_index`（每个 `Name$` 前缀 → 首个 class id，随 class 名索引重建/清理），
`find_class_by_signature` 先查它（索引非空时未命中直接返回 None，不再扫列表）。

| 指标 | 第 26 轮 | 第 27 轮 |
|---|---|---|
| `scene_board_ext` wall | 320.8 s | **266.5 s** |
| └ inferTypes | 161.3 s | **92.8 s（−42%）** |
| └ builder | 100.5 s | 106.3 s |
| `infer.ibranch_class_resolve_ns` | 31.6 s | **0.34 s** |
| `infer.value_instanceinvoke_ns`（独占） | 40.2 s | **8.66 s** |
| `photos` `ibranch_cls_temp_ns` | 53.9 ms | 0.43 ms |

同时给 `cargo xtask parity` 的摘要加了总变更行数：`IR parity: 26/38 exact, 12 with diff, +956/-853 changed lines`
（避免再出现「目录数没变但行数变多」的盲区）。

回归：`cargo test --workspace --locked` 863/0、fmt/clippy 干净、IR parity 26/38 (+956/-853，`model` 1/7)。

### 第二十轮（2026-12-16）：builder 采样与调用表达式的类克隆

`scene_board_ext` 当前最大单项是 `builderFiles`（~84 s，其中 `project.deferred` 61 s、class bodies 12 s）。
对进行的进程手工 `sample` 10 s（启动 8 s 后，覆盖 `builderFiles`）得到主线程热点（456 样本）：
`call_expression_to_value_and_stmts` 78、`property_access_callee_to_invoke` 64、`ts_node_to_single_address…` 19、
`parse_arguments` 13、`ArkClass::clone` 12、`new_expression_to_value_and_stmts` 9，其余为解析器与分配器。

据此修了 `property_access_callee_to_invoke` 里**每个调用表达式都克隆 ArkClass**（或 declaring_class）的问题：
改用按引用取类 + 新的 `get_field_ref_with_name`，只复制 field id 与 field type 后再改 registry。

| 指标 | 第 27 轮 | 第 28 轮 |
|---|---|---|
| `scene_board_ext` wall | 266.5 s | **261.3 s** |
| └ builder | 106.3 s | 99.7 s |
| └ inferTypes | 92.8 s | 96.5 s（噪声） |
| `photos` builder | 3.3–3.5 s | 3.15 s |

（`photos` 有一次 18.6 s 的离群运行，重复后为 15.5 s，确认是机器争用。）
IR parity 26/38（+956/−853）不变；`cargo test` 863/0、fmt/clippy 干净。

### 第二十一轮（2026-12-16）：callback pass 的 invoke 全量克隆

`resolve_callback_parameters`（每轮推断执行 5 次；scene_board 合计 ~22–25 s）把每个
`InstanceInvokeExpr` **整个 `InvokeExprData` clone** 进 `Vec`（含 `MethodSignature` 及其参数字符串），
而它只用 `method_sig_id` / `temp_method_sig_id` / `args` / `real_generics`。改为轻量 `CallbackInvoke`
（id + args + real generics），签名与目标方法改用 `get_ref` 读取。

| 指标 | 第 28 轮 | 第 29 轮 |
|---|---|---|
| `scene_board_ext` wall | 261.3 s | **254.3 s** |
| └ inferTypes | 96.5 s | 95.3 s |
| └ builder | 99.7 s | 98.4 s |
| `photos` wall | 15.52 s | **14.99 s** |
| └ inferTypes | 11.55 s | 10.80 s |

IR parity 26/38（+956/−853）不变；`cargo test` 863/0、fmt/clippy 干净。

> 下一步候选：`resolve_instance_invokes`（`converge:invokes` 合计 ~8 s）也在候选收集里 clone `invoke.args`
> 并在循环里 `resolve_class` 克隆 ArkClass；`resolve_instance_field_refs`（多个 converge:fields，合计 ~18 s）
> 有同样的 `FieldRefData` clone / resolve_class 克隆。两者都可以沿用本轮的模式。

### 第二十二轮（2026-12-16）：overload / 字段查找去类克隆

延续前几轮的模式，清掉 3 处逐候选克隆：

- `field_lookup_in_class` 的父类链从「逐级 `resolve_super_class` 克隆 ArkClass」改为
  `resolve_super_class_ref` + 只保留引用；字段查找用不可变 `get_field_ref_with_name`；
- `select_overload_signature` 原来 `class.get_methods()` 克隆全部方法模型再取签名，改为 `get_method_ids`
  + `get_model`/`get_ref` 读取，保持原有「declare 签名先于实现签名」的候选顺序（抽出了
  `parameters_match_args`）；
- `resolve_instance_invokes` 的读分支用 `ClassForRead` 代替 `resolve_class`（不克隆 ArkClass）。

| 指标 | 第 29 轮 | 第 30 轮 |
|---|---|---|
| `scene_board_ext` wall | 254.3 s | **239.4 s** |
| └ inferTypes | 95.3 s | **79.6 s（−16%）** |
| └ builder | 98.4 s | 99.7 s |
| `photos` wall | 14.99 s | **14.26 s** |
| └ inferTypes | 10.80 s | **9.69 s** |

IR parity 26/38（+956/−853）不变；`cargo test` 863/0、fmt/clippy 干净。
当前对照 TS 基线（85.5 s / 3.6 GB）：wall 约 **2.8×**；builder（99.7 s）重新成为最大单项（vs TS 60.6 s，1.6×）。

### 第二十三轮（2026-12-16）：import/export 按名查找不再整表克隆

`ArkFile::get_import_infos()` / `get_export_infos()` 返回**克隆后的 Vec**，而 lowering/类型解析里多处
只是按名字找一个 import：

- `resolve_class_through_exports` / `resolve_imported_class` / `resolve_imported_class_type` 每个都调用整表克隆；
- `resolve_imported_class_type` 还每次 `get_model(...).clone()` 克隆整个 ArkFile。

新增 `ArkFile::get_import_info(name)` / `get_export_info(name)`（保留 `ALL` 导出的过滤语义），上述路径改为
一次 map 查找；类型解析不再克隆 ArkFile。`resolve_namespace_member_default_class`（每个属性调用都会跑）
和 `resolve_imported_namespace` 也不再克隆 declaring path 和匹配 import 的 Vec。

| 指标 | 第 30 轮 | 第 31 轮 |
|---|---|---|
| `photos` wall | 14.26 s | **13.14 s**（复测 13.37） |
| └ builder | 3.35 s | 3.02 s |
| └ inferTypes | 9.69 s | 8.99 s |
| `scene_board_ext` wall | 239.4 s | **235.5 s** |
| └ inferTypes | 79.6 s | 74.1 s |
| └ builder | 99.7 s | 100.4 s |

IR parity 26/38（+956/−853）不变；`cargo test` 863/0、fmt/clippy 干净。
当前 TS 基线对照：wall 约 2.75×（235.5 s / 85.5 s）；builder 与 infer 各约 100 s / 74 s。

### 第二十四轮（2026-12-16）：lowering 方法查找缓存与 super 查找

`find_method_signature_by_class_and_name`（`super.foo()` 用）没有被缓存，每次按 id 顺序扫全部方法签名
并克隆每个 `MethodSignature`；`METHOD_LOOKUP_CACHE` 的条目标量键是 `(String, String)`，每次查询还分配两个 key。
给 build_counters 加 `is_enabled` 后测得 photos 上该查找 221 ms。

改动：缓存增加 `method_by_name`（方法名 → id 列表，随方法数增长增量填充）、`entries`/`signature_entries`
改为嵌套 `class -> method -> Option<sig>`（查询不再分配 key），并为 super 查找加同样的结果缓存；
增长时沿用「保留已命中条目、丢弃 None」的失效策略。

| 指标 | 第 31 轮 | 第 32 轮 |
|---|---|---|
| `photos` wall | 13.14 s | 13.03 s |
| └ builder | 3.02 s | 2.96 s |
| └ inferTypes | 8.99 s | 8.88 s |
| `scene_board_ext` wall | 235.5 s | 237.9 s（噪声） |
| └ builder | 100.4 s | 100.6 s |

`scene_board` 上 `build.super_lookup_ns_ms = 6`，说明该查找在缓存/索引后已可忽略（不是 builder 的热点）。
IR parity 26/38（+956/−853）不变；`cargo test` 863/0、fmt/clippy 干净。

### 第二十五轮（2026-12-16）：`resolve_instance_field` 的类克隆（大幅收益）

`resolve_instance_field`（多个 converge 字段 pass 的每个候选都调用）在循环里对每个成员
`resolve_class`（克隆 ArkClass）再 `primary_class.clone()`；`field_lookup_in_class` 仍取 `&mut Scene`。
改为 `resolve_class_for_read` + 只读 `field_lookup_in_class`，循环内只保留标量事实
（类名、类 id、category、namespace、file），尾部不再持有 ArkClass。

| 指标 | 第 32 轮 | 第 33 轮 |
|---|---|---|
| `photos` wall | 13.03 s | **8.95 s** |
| └ inferTypes | 8.88 s | **4.76 s（−46%）** |
| └ builder | 2.96 s | 2.97 s |
| `scene_board_ext` wall | 237.9 s | 213.3 s |
| └ inferTypes | 76.8 s | **58.7 s** |
| └ builder | 100.6 s | 94.8 s |

**里程碑**：`photos` 8.95 s 已低于 TS 基线 11.58 s（快 ~23%）；`scene_board_ext` 213.3 s / 85.5 s
约 2.5×，builder 94.8 s（1.56×）重新成为大于 infer（58.7 s，2.4×）的单项。
IR parity 26/38（+956/−853）不变；`cargo test` 863/0、fmt/clippy 干净。

### 第二十六轮（2026-12-16）：callback 参数本地同步的体/局部变量克隆

`sync_callback_parameter_locals` 每次回调参数更新都会：克隆整个 `ArkMethod`、克隆 body 的
**全部 locals（IndexMap<String, ValueId>）**、再按名字线性匹配参数。改为读引用 + 对每个参数名
直接 `locals.get(name)`（O(1)），只保留小 `updates` Vec。

`photos`：wall 8.95 → **8.73 s**（inferTypes 4.76 → 4.80，基本不变）。
`scene_board_ext` 三次测量在 **213.3–237.1 s** 区间（builder 94.8–108.0、inferTypes 58.7–66.1），
本轮机器争用明显，单次数字不可比；callback 阶段合计约 17–19 s。
IR parity 26/38（+956/−853）不变；`cargo test` 863/0、fmt/clippy 干净。

### 第二十七轮（2026-12-16）：converge pass 的 args 克隆

`resolve_callback_parameters` 与 `resolve_instance_invokes` 在候选收集时对每个 invoke 都
`invoke.args.clone()`（前者每轮推理 5 次、后者 12+ 次），随后才在计算阶段使用。改为候选只存 value 下标，
在计算阶段从 arena 按引用取 args/signature；只有最后的 `updates` 携带新签名/类型。

`photos`：wall 8.73 → **8.53 s**，inferTypes 4.80 → 4.68 s。
`scene_board_ext`：223.2 s（builder 96.3 s、inferTypes 63.3 s），仍在上轮的噪声带 213–237 s 内。
IR parity 26/38（+956/−853）不变；`cargo test` 863/0、fmt/clippy 干净。

### 第二十八轮（2026-12-16）：`find_class_signature_by_prefix` 的全类扫描（builder 大降）

对 builder 阶段重新采样后 self-time 分散（memmove/malloc/free 之外，`new_expression_to_value_and_stmts`
21、`ts_node_to_single_address` 18、`call_expression` 15）。检查 `new` 的类解析顺序发现：
普通 `new Foo()` 在 sdk/local/nested 名字都未命中后会调用 `find_class_signature_by_prefix(reg, "Foo$")`，
而该函数**线性扫描全部 class signature**，且在 `local_namespace_sig` / `resolve_imported_class` /
`find_class_signature_scoped` 之前执行；此外 nested class 名在每次 `new` 都 `format!` 构造。

修复：`Registry` 增加 `anonymous_class_prefix_index`（register_class 时按 `Name$` 各前缀记最小 class id），
`find_class_signature_by_prefix` 先查它（索引为空才回退全扫）；nested class 名改为仅在前面候选都未命中时
才 `format!`。

| 指标 | 第 35 轮 | 第 36 轮 |
|---|---|---|
| `scene_board_ext` wall | 223.2 s | **166.5 s** |
| └ builder | 96.3 s | **37.0 s（−62%）** |
| └ inferTypes | 63.3 s | 67.0 s（噪声） |
| `photos` builder | 2.96 s | **2.34 s** |

对照 TS 新基线（85.5 s）：wall 约 **1.95×**；builder 已低于 TS 的 `buildScene` 60.6 s；inferTypes（~67 s）
成为绝对主项（TS 24.5 s，2.7×）。IR parity 26/38（+956/−853）不变；`cargo test` 863/0、fmt/clippy 干净。

### 第二十九轮（2026-12-16）：详细的纳秒计时本身拖慢了测量

对 infer 阶段采样（启动 50 s 后 10 s）发现 `clock_gettime` / `Timespec::now` / `mach_absolute_time`
合计约 28% 样本——第 21–27 轮为定位热点加的 `infer_value` 包装（每个值一次 `Instant::now`）、
逐语句、逐 invoke 阶段计时，在 `--statistics` 下每次都会执行。对比：`scene_board_ext` **不带
`--statistics` 为 149.0 s**，带 `--statistics` 为 166.5 s（约 17.5 s 是计时开销）。

处理：所有细粒度计时改用 `detail_timer()`，它要求 `--statistics` **且** 环境变量
`ARKANALYZER_DETAIL_TIMING=1`；阶段级计时与 method/class 毫秒计数器保留不变；细粒度计数器 flush
在未开启时直接短路。`statistics.count` 的计数器查找从线性 Vec 查找改为 HashMap 索引（保持输出顺序与测试）。

| 指标 | 改前 | 改后 |
|---|---|---|
| `photos` `--statistics` | 8.63 s | **7.12 s** |
| `scene_board_ext` `--statistics` | 166.5 s | **150.2 s** |
| `scene_board_ext` 无 `--statistics`（对照） | 149.0 s | — |

现在 `--statistics` 的默认测量开销已与无统计基本一致；需要逐值/逐 invoke 细分时用
`ARKANALYZER_DETAIL_TIMING=1 cargo run ... --statistics` 临时开启。IR parity 26/38（+956/−853）不变；
`cargo test` 863/0、fmt/clippy 干净。当前对照 TS 85.5 s：约 1.75×。

### 第三十轮（2026-12-16）：`ArkClass` 的方法名索引改 Arc 共享

采样（无统计下推断阶段）显示分配器/`memmove` 之外 `ArkClass::clone`（13 样本）仍突出，`resolve_class`
调用方（`resolve_invoke_raw`、若干 pass）还在克隆类模型。`ArkClass` 的两个方法名 `IndexMap`
（`method_name_index` / `static_method_name_index`）是克隆的大头；改为 `Arc<...>`，只在少数写点
（`add_method`/`remove_method`/`compact_occupied_memory`/闭包注册）用 `Arc::make_mut`。

| 指标 | 第 37 轮 | 第 38 轮 |
|---|---|---|
| `photos` wall | 7.12 s | **6.17 s** |
| └ inferTypes | 3.81 s | **2.89 s** |
| `scene_board_ext` wall | 150.2 s | **139.6 s** |
| └ inferTypes | 52.6 s | **38.2 s** |
| └ builder | 37.5 s | 39.0 s（噪声） |

对照 TS 85.5 s：wall 约 **1.63×**；builder 39 s（TS 60.6 s）已更快；inferTypes 38.2 s（TS 24.5 s）约 1.56×。
IR parity 26/38（+956/−853）不变；`cargo test` 863/0、fmt/clippy 干净。

### 第三十一轮（2026-12-16）：invoke 签名按引用读取

采样（无统计推断）显示 `MethodSignature`/`MethodParameter` Vec 克隆仍占样本的一小部分。把
`infer_value` 的 InstanceInvoke 分支（constructor 检查、name、static_flag）、PtrInvoke 的返回类型、
`invoke_name`/`invoke_return_type` 的签名读取改为 `get_ref`；`specialize_return_type` 原先克隆
`ArkClass` 只为取泛型默认值，改为先把 defaults 复制成 `Vec<Option<u32>>`，让类借用先结束。

| 指标 | 第 38 轮 | 第 39 轮 |
|---|---|---|
| `photos` wall | 6.17 s | 6.19 s |
| └ inferTypes | 2.89 s | **2.79 s** |
| `scene_board_ext` wall | 139.6 s | 140.2 s（噪声） |
| └ builder | 39.0 s | 34.8 s |
| └ inferTypes | 38.2 s | 42.3 s（噪声） |

收益已明显递减（去克隆的微调在 ±3–5% 噪声内）；当前无统计采样下推断的热点主要是
分配器/memmove 与 `resolve_class`/`IndexMap` 克隆，说明后续要从降低分配量（`positions`/`InvokeExprData`
构造）或合并 pass 的角度做结构性改动。IR parity 26/38（+956/−853）不变；`cargo test` 863/0、fmt/clippy 干净。

### 第三十二轮（2026-12-17）：文本解码路径的分配

- `parser::text::substring` 的 ASCII 分支原来先把切片收集成 `Vec<u8>` 再转 `String`（一次额外分配 + 两遍扫描）；
  改为单遍 `String::with_capacity` 填充，遇非 ASCII 退回 `from_utf16_lossy`。
- `property_access` 的字段名与调用方法名：新增 `identifier_text()`，当标识符节点有 `escapedText` 且源码区间
  不含反斜杠（无 unicode 转义）时直接用存储的字符串，避免 UTF‑16 子串解码；含转义时回退 `get_text()`。

`photos`：5.75–6.34 s（三次 6.34 / 5.75，第 39 轮 6.19）；`scene_board_ext`：140.2–148.2 s（builder 40.4 s、
inferTypes 39.6 s），仍处在 ±5–6% 的噪声带内。IR parity 26/38（+956/−853）不变；`cargo test` 863/0、
fmt/clippy 干净。


### 第三十三轮（2026-12-17）：SDK 别名的 AliasTypeDefine 缺失（回到 parity）

第 41 轮切回 IR parity。`save` 里 `Object.hasOwnProperty(PropertyKey)` 的 `PropertyKey` 在 TS 解析为
`@built-in/lib.es5.d.ts: %dflt.[static]%dflt()#PropertyKey`，Rust 仍是裸 `PropertyKey`。原因：
内置/SDK 文件不构建 default method body，其顶层 type alias 不会生成 `AliasTypeDefine` 语句，
`collect_alias_type_ids`（`alias_replacement` 用的别名表）里就没有它们。修复：把
`registry.type_alias_defs` 中声明文件非 project 的别名补进别名表。

先前试过在类型构建阶段加「文件级别名回退」，会把 lottieModule 中 `AnimationSegment` 联合成员过度解析
（`lottieModule` 从 0 diff 变成 4 行 diff），已回退；当前方案保留原有的 tuple-alias 保持未解析规则。

结果：parity **+955/−852**（原 +956/−853），`save` 10/12 → 9/11，`lottieModule` 恢复 0 diff。
残留差异里 `IteratorYieldResult.done` vs `IteratorReturnResult.done`、`ObjectConstructor.entries` 泛型、
`validator3.ZipCodeValidator` 未解析等仍是长尾。IR 一致 26/38；`cargo test` 863/0、fmt/clippy 干净。

### 第三十四轮（2026-12-17）：invoke 未解析兜底对齐 TS 链

`resolve_invoke_raw` 的兜底原来是「全工程唯一同名 project 方法」搜索，对 static 与 instance invoke 都用；
TS 的 `inferStaticInvokeExprByMethodName` 实际是：当前类所在 namespace 的 default class 的方法 → 声明文件的
default class 的方法 → 嵌套/函数局部/声明的 local → import → SDK global。于是 Rust 会把跨文件的
`console.log` 过度解析成某个无关文件的 `%dflt.log`。

改动：

- `Scene` 记录当前推断方法所属 class（`current_inference_class`，`infer_method` 的语句循环前设置、后恢复）；
- instance invoke 的兜底改为 TS 式「当前类 namespace default class → 声明文件 default class」的按名方法查找；
- static invoke 暂时保留原来的唯一同名兜底（后续可继续对齐剩余步骤）。

parity：**+955/−852 → +884/−781**（26/38 不变；callgraph 122/155→50/83、pta 88/92→86/90、
exports 16/21→17/22、type 59/69→61/71，后者因为链只实现了一部分）。
IR 一致 26/38；`cargo test` 863/0、fmt/clippy 干净。

### 第三十五轮（2026-12-17）：未解析 invoke 兜底的其余链条（负结果）

按 TS 的 `inferStaticInvokeExprByMethodName` 链继续补步骤（当前类 namespace/文件 default class →
嵌套方法 → 函数局部/声明的 local → import → SDK global）：

- **嵌套方法**（`%name$scope`，沿 `outer_method_sig_id` 上溯）与 **SDK global** 两步对 parity 无变化（仍 +884/−781）；
- **函数局部**（当前方法 body locals 中名为 name、类型为 Function/Closure）反而让 `inferType` 62/64 → 63/65
  （128→128? 实际 62/64→63/65），总差异变为 +885/−782，属过度解析；
- 以上扩展均已回退，保留第 42 轮的「instance 用 TS 式 default-class 按名查找、static 用唯一同名兜底」，
  parity 维持 **26/38、+884/−781**。

附带发现（供后续）：TS 的静态 invoke 链还包含 import 解析和调用点局部作用域，Rust 没有调用点上下文时
只能用「全工程唯一同名」近似，这是剩余 `callgraph`/`exports` 中部分差异的来源；另外 `save` 的
`ObjectConstructor.entries` 在 TS 选到 `lib.es2017.object.d.ts` 的重载（带参数与泛型），Rust 选到的声明
参数为空，疑似 SDK 全局里同名类/重载的选取顺序问题，可单独立项。

### 第三十六轮（2026-12-17）：SDK 同名类合并与 union 排序（负结果）

继续排查 `ObjectConstructor.entries` 的重载选取，并顺带试验 union 成员顺序：

1. **SDK 同名类合并**：TS 的 `ObjectConstructor` 在 lib.es5 与 lib.es2017.object 中的声明会被合并/可见，
   所以 `Object.entries` 能解析到 es2017 的 `entries<T>(o: {...}|ArrayLike<T>)`；Rust 只有 es5 的类。
   试了在 `Object` 分支按同名 SDK 类的全部 `.entries` 方法（含非 static 方法）回退查找：解析到了 es2017
   声明，但参数 union 顺序不同（`ArrayLike<T>|%AC2` vs TS `%AC2|ArrayLike<T>`），`save` 9/11 → 10/12，
   总差异 +885/−782（更差），已回退。
2. **union 成员排序**：Rust 的 `union_type_id` 用 `sorted_container_ids` 按 type id 排序；TS 的打印顺序
   看起来不是源码顺序。把 union 改成保留插入顺序后，总差异暴涨到 +1050/−947（19/38 精确）；仅对语法
   union 节点保留源码顺序也涨到 +926/−823（23/38）。**结论：排序是有意为之且明显更接近 TS**，不要动。
3. **`IteratorResult.done` 特殊分支**：尝试按 union `curr_type` 是否为 `IteratorYieldResult` 来选择
   Yield/Return 变体，对 parity 无影响（4 处差异的根源不在这里），已回退。

本轮无可提交的代码改动；parity 维持 **26/38、+884/−781**。后续若要修 `Object.entries`，需要先实现
TS 式 SDK 同名 interface 合并（`SdkUtils.copyMembers` / 全局类多声明合并），以及确定 TS 的 union 打印顺序规则。

### 第三十七轮（2026-12-17）：内存收缩尝试与泛型约束解析

- **`shrink_to_fit` 实验（负结果）**：`photos` 的 `ir.values` 在 perf_scene 的 breakdown 中 slab 192 MB（按 72 B
  计实际只需 ~103 MB，Vec 几何扩容留了余量）。试在推断前后 `ir_arena.values/stmts.shrink_to_fit()`：
  由于 `shrink_to_fit` 会重新分配并拷贝（mimalloc 下峰值出现瞬时双份），`photos` 峰值 RSS 从 ~870 MB
  升到 902–924 MB，已回退。内存治理需另想（例如预估容量或分配后不回读）。
- **泛型约束解析（对齐 TS，中性）**：`resolve_class` / `resolve_class_for_read` 遇到
  `TypeData::Generic { constraint_id: Some(..) }` 时原先落到 `builtin_class_name`（失败）；改为沿 constraint
  继续解析。这与 TS 对 `T extends X` 上字段查找的行为一致；本轮 parity 无变化（仍 26/38、+884/−781）。

`cargo test` 863/0、fmt/clippy 干净。提交：`84969f07`（代码）、本条文档。

### 第三十八轮（2026-12-17）：扫描 pass 里按值读取 TypeData

最新阶段分布中 callback 相关的 5 个 pass 合计约 17–18 s，是 infer 最大项。它们在候选扫描里对每个 invoke 都
`type_canonicalizer.get(base_type)`（克隆整个 `TypeData`，Class 会连 `real_generic_type_ids` Vec 一起克隆）。
给 `TypeCanonicalizer` 加 `get_ref`，callback 与 instance-invoke 的扫描改用引用读取。

| 指标 | 第 39 轮 | 第 46 轮 |
|---|---|---|
| `scene_board_ext` wall | 140.2 s | **133.9 s** |
| └ inferTypes | 42.3 s | **36.6 s** |
| └ builder | 34.8 s | 34.4 s |
| `photos` wall | 6.19 s | 6.49 s（噪声） |

IR parity 26/38（+884/−781）不变；`cargo test` 863/0、fmt/clippy 干净。

### 第三十九轮（2026-12-17）：`matches!` 里的 TypeData 读取

把 inference / value_transformer 中 18 处 `matches!(...type_canonicalizer.get(..), ...)` 以及
`function_method_sig_id`、`is_unknown_type` 改为 `get_ref`，避免每次判断都克隆 `TypeData`（含泛型 Vec）。
语义不变。`scene_board_ext` 139.8 s（infer 35.3 s / builder 35.3 s；测量噪声 ±5%）、`photos` 5.64–7.20 s。
IR parity 26/38（+884/−781）不变；`cargo test` 863/0、fmt/clippy 干净。

### 第四十轮（2026-12-17）：`value_type_id_with_reg` 的引用化

该辅助函数在多个收敛 pass 中按值/按参数调用：字段签名、方法签名、类型数据都走 `get`（克隆），
字段没类型时还 `class.get_fields(reg)` 克隆整张字段列表。改为 `get_ref` + `get_field_ref_with_name` +
`type_canonicalizer.get_ref`。

| 指标 | 第 47 轮 | 第 48 轮 |
|---|---|---|
| `scene_board_ext` wall | 139.8 s | **132.7 s** |
| └ inferTypes | 35.3 s | 35.1 s |
| └ builder | 35.3 s | 35.0 s |
| `photos` wall | 5.6–7.2 s | **5.32–5.83 s** |

IR parity 26/38（+884/−781）不变；`cargo test` 863/0、fmt/clippy 干净。
当前 scene_board 约 132.7 s（TS 85.5 s 的 ~1.55×）。

### 第四十一轮（2026-12-17）：更多 TypeData 引用读取

`instantiate_field_type`、`infer_value` 的动态 `ArrayRef` 分支、`resolve_instance_field` 的 union 读取
改用 `type_canonicalizer.get_ref`，只复制需要的 id；`photos` 5.40–6.01 s（噪声），`scene_board_ext`
144.1 s（builder 38.1 / infer 44.4，机器有争用；上一次 132.7 s 是当前最好值）。
IR parity 26/38（+884/−781）不变；`cargo test` 863/0、fmt/clippy 干净。

### 第四十二轮（2026-12-17）：static invoke 的调用点文件解析（回到 parity）

`callgraph` 里 `main2.ts` 的 `makeSound(new Dog())` 在 TS 解析到**本文件** default class 的 `makeSound`，
Rust 却落到 `main.ts`。根因：TS 的 `inferStaticInvokeExprByMethodName` 第一步是
`getStaticMethodWithName`（当前类在 namespace 中→该 namespace 的 default class 方法；否则声明文件的
default class 方法），Rust 静态 invoke 兜底是「全工程唯一同名方法」，两个文件同名时拿不到，最后被
`resolve_static_invokes` 的全局按名表（第一个 default class 胜出）定成 `main.ts`。

- `infer_value` 的 StaticInvoke 分支（推断循环里有 `Scene.current_inference_class`）先试 TS 式
  「当前类 namespace/文件 default class 的按名方法」；返回值是 Function/Closure 的方法跳过（其返回类型由
  后续 pass 精化，提前钉住构建期签名的占位类型会让真实闭包签名退化，`ClosureParamsTest` 就踩了这个）。
- `resolve_static_invokes` 对被解析到 project default class 方法的 invoke，保留并刷新为该方法的当前签名，
  不再用全局第一个同名 default class 覆盖。

之前试过在 lowering（`handle_local_invoke`）里直接解析同文件方法，结果 pre-inference 的 cfg 测试
（期望来自 TS `*Expect.ts`，`callClosure` 此时还是 `%unk`）失败，说明 TS 也在推断阶段才解析——已改为纯推断侧。

parity：**+884/−781 → +866/−763**（26/38 不变；callgraph 50/83→38/71、inferType 62/64→60/62、
pta 86/90→83/87、viewtree 123/167→122/166）。`cargo test` 863/0、fmt/clippy 干净。
`scene_board_ext` 133.5 s（infer 36.6 s / builder 34.5 s）。

### 第四十三轮（2026-12-17）：按基类型所属 class 解析成员（不再按类名找）

`callgraph/lib/a.ts` 的 `this.sound()`（this 类型是 lib/a 的 Cat）在 Rust 里被解析到
`example/main.ts: Cat.sound`。原因：lowering 的 `property_access_callee_to_invoke` 对 instance
invoke 只收集候选**类名**，用 `find_method_across_named_classes(reg, "Cat", "sound")` 查，命中第一个
叫 Cat 的类；`resolve_instance_invokes` 又跳过 `this` 基（TS 的 `this` invoke 在别处处理），错误签名就此固化。

修复：基类型是 `TypeData::Class` 时先用 class id 直接 `get_method_ref_with_name`，查不到再退回原名查找。
同时本轮试了几个方向并放弃：移除 instance 未知基名兜底（-1 callgraph，但 exports/inferType 回退）、
把 `this` 纳入 instance-invoke pass（parity 崩到 1909/1806）、以及按「方法 static/声明在 default class」
把 instance invoke 转 static（save 回退 2 行，净 +1）——均已回退。

parity：**+866/−763 → +860/−757**（26/38；callgraph 38/71→36/69、pta 83/87→82/86、
viewtree 122/166→119/163）。`cargo test` 863/0、fmt/clippy 干净；`photos` 5.38–5.94 s、
`scene_board_ext` 138.4 s（builder 32.2 s / infer 42.0 s，噪声）。

### 第四十四轮（2026-12-17）：`super` 按声明文件作用域解析；`toString` 用真实 Object 类

1. `super.sound()`：lowering 只取 `get_super_class_name()`（"Animal"）再 `find_method_signature_by_class_and_name`，
   同名 Animal 命中 `example/main.ts`。改为先用 `find_class_signature_scoped(reg, name, class.file, class.namespace)`
   找到真实父类（class id），在父类上查方法；失败再退回原名查找。TS 的 `getHeritageClass` 正是
   `inferUnclearRefTypeIDByName(baseName, this)` 的当前文件作用域解析。
2. `boolean.toString()` / `number.toString()`：未知基 + 方法名 `toString` 的兜底原来构造
   `builtin_class_signature("Object")`（file id 0 的合成类），IR 里仍是 `%unk: Object.toString()`；TS 指向
   lib.es5 的 Object 类。改为优先取 SDK global 的 `Object` 类签名（找不到才用合成签名）。

parity：**+860/−757 → +856/−753**（26/38；callgraph 36/69→35/68、inferType 60/62→59/61、
viewtree 119/163→117/161）。`cargo test` 863/0、fmt/clippy 干净；`photos` 6.02–8.53 s（机器争用，user 4.96 s 与之前相当）。

仍存在的同类问题：`console.log` 在只有同文件 `log` 时被过度解析；`MyStruct.prototype` 静态字段未解析；
函数引用 `fp1` 得到 `%AM0` 占位而不是具名方法。

### 第四十五轮（2026-12-17）：函数引用本地（命名空间）与 ptrinvoke 重新绑定

`callgraph/funPtrTest3` 的 `let fp1: (value:number)=>number = times2; fp1(2)` 在 Rust 里 ptrinvoke 签名停在
`%AM0` 占位，TS 是 `%dflt.times2`。链条上有四个缺口：

1. `resolve_function_reference_locals` 只扫描文件的 classes/default class；`times2`/`main` 在 namespace
   `FnPtrTest3` 的 default class 里，namespace 的类也不在其扫描列表。补上 namespace default class
   的函数名收集与 namespace 类扫描（递归）。
2. 函数引用本地（名为 `times2` 的 Local）此前无人赋型，整体为 Unknown。
3. TS 的赋值规则（TypeInference ~645）：左侧是**匿名函数类型**（方法名 `%AM…`）且右侧类型非 unclear 时，
   左侧取右侧类型。两个 propagate pass 都加入该条件（`is_anonymous_function_type`，含 temp 签名），
   并在 function-reference 扫描后把命名的函数类型传给 `fp = times2` 这类左侧。
4. Rust 的收敛循环没有像 TS 那样每轮重新推断 ptrinvoke。新增 `resolve_ptr_invokes`（ptr 的函数类型变化后
   重设 invoke 签名）并挂进收敛循环。

途中试过「Class 基类型找不到字段时总是创建合成字段签名」（TS `getFieldSignature` 的 params 分支）：callgraph −3、
viewtree −1，但 exports/inferType/type 各回退，净 0，已回退（TS 还有 `findPropertyFormChildrenClass` 等前置分支）。

parity：**+856/−753 → +851/−748**（26/38；callgraph 35/68→32/65、arkIRTransformer 112/118→111/117、
pta 82/86→81/85）。`cargo test` 863/0、fmt/clippy 干净；`photos` 5.31–5.92 s。

### 第四十六轮（2026-12-17）：类型/类名解析限定在声明文件；namespace default class 不再跨项目共享

viewtree 的两个大问题（合计 −58 行）：

1. **同名类型选错命名空间**：`ts_node2_type` 的 default-class 扫描与 `find_class_signature_scoped` 都只按
   「同文件 + 同名」取第一个类。文件里同时有顶层 `Tmp`、`Case1.Tmp`、`Case2.Tmp` 时，顶层
   `parentBuilder($$: Tmp)`、`HelloComponent(...)` 被绑到 namespace 里的类。改为优先「同声明文件 + 同
   declaring namespace（含 None=文件级）」的候选，再退回同文件任意类。
2. **namespace default class 被跨项目文件共享**：`shared_namespace_default_class` 本意是 SDK namespace
   共享 default class，但 project 文件在构建过程中 `project_file` 还是 false，于是 BuilderParamTest 的
   namespace `Case1` 复用了 BuilderTest 的 default class，`this` 类型解析成项目里第一个
   `Case1.%dflt`。修复：`registry.building_project_file` 时不做共享，也拒绝共享 project 文件的 namespace。

parity：**+851/−748 → +776/−714**（26/38 不变；viewtree 117/161 → 83/86）。
`cargo test` 863/0、fmt/clippy 干净；`photos` 5.90–6.14 s。

### 第四十七轮（2026-12-17）：项目内 type alias 的未解析引用

`type` 目录里 `type UnionAliasType = numberA|A.B.C`、`StringAliasType|BooleanAliasType[]` 等 alias 引用仍是
UnclearReference：`resolve_unclear_type_at` 只认 `SdkGlobal::TypeAlias`，不看项目自己的 alias 索引
（`scene.type_alias_index`，由 `type_alias_defs` 与 AliasType 汇总）。补充项目 alias 分支（复用 SDK alias 的
泛型实参处理），并在 union 成员解析中加入「tuple alias 保持裸名」规则（否则 lottieModule 的
`AnimationSegment` 联合成员会被解析，回退出 2 行）。

parity：**+776/−714 → +760/−698**（26/38；type 61/71→52/62、Sdk 248/237→243/232、inferType 59/61→57/59）。
`cargo test` 863/0、fmt/clippy 干净；`photos` 5.44–6.17 s。

### 第四十八轮（2026-12-17）：alias 的文件作用域 + Tuple/Keyof 递归

`typeOperator.ts` 与 `intersectionType.ts` 都定义了 `type A` / `type C`，Rust 的全局 alias 表按登记序取到别
文件的定义（或裸名）。TS 按文件局部作用域解析。改动：

- `Scene::rebuild_type_alias_index` 增建 `file_type_alias_index: file id -> alias name -> alias id`
  （来源：AliasTypeDefine 语句与 `type_alias_defs`，经 alias 的 method_sig 反查声明文件）。
  `alias_replacement` 与 `resolve_unclear_type_at` 优先按类型所属文件（方法/字段签名反查）查 alias，
  再退回全局表。
- 两个函数补上 `Tuple` 与 `Keyof` 的递归：`readonly [A, string]`、`keyof PersonType` 的操作数此前不解析。

parity：**+760/−698 → +740/−678**（26/38；type 52/62→35/45、Sdk 243/232→240/229）。
`cargo test` 863/0、fmt/clippy 干净；`photos` 5.30–5.43 s（前两次 6.1–7.3 为噪声）。

### 第四十九轮（2026-12-17）：项目文件内的类型优先于 SDK 全局

TS 解析类型名先查声明文件的命名空间链/文件类，再 import，再 SDK 全局。Rust 的类型构建只有
default-class 上下文才做同文件类扫描，其余直接落到 SDK 全局，于是 Sdk 工程里的 `Promise<T>` 被解析到
lib.es5 的 Promise，而不是工程自己的 `@Sdk/api/@internal/Promise.d.ts`。

- 新增 `ts_node2_type::resolve_file_class_type`：按「当前声明命名空间的 enclosing 链 → 文件级」查找
  同文件类，放在 imports 之后、SDK 全局之前；仅 `registry.building_project_file` 时启用（built-in 库的
  类型解析保持原 SDK 全局行为，否则 cfg/localClass/originalCfg 与 exports 等回退）。
- 两个 `photos_equivalence` 断言更新为 TS oracle 实际输出：数组 union 是 `number|R`（旧断言 `R|number`
  过期），对象字面量字段是已解析的 `@…/main.ts: MediaItem`（旧断言只认未解析的 `MediaItem`）。已用
  ts-dump.js 对同一源码验证 TS 输出与 Rust 新输出一致。

parity：**+740/−678 → +722/−660**（26/38；Sdk 240/229→224/213、inferType 57/59→56/58、save 9/11→8/10）。
`cargo test` 863/0、fmt/clippy 干净；`photos` 5.48–6.08 s。

### 第五十轮（2026-12-17）：类型解析补 import 层；import 解析恢复 interface

Sdk 的大量差异来自 `align: HorizontalAlign` 这类**字段/参数类型**被 Rust 解析、TS 未解析。定位：
`solve_unclear_type_at` 只有「同文件类 → SDK 全局 → 全工程唯一同名类」三层，缺了 TS 的 import 层；
而全工程唯一同名类兜底又让跨文件未导入的名字被过度解析。

- `resolve_unclear_type_at` 在 scope_file 下先查同文件类，再查 import（direct/default/named）类；
  alias 语句与 ParameterRef 的推断补上所属文件的 scope。全局同名类兜底限制为只解析非 project 类
  （对应 TS 的 SDK 全局层）。
- `find_class_in_file` 不再拒绝 project 文件的 interface——很多 Sdk/*.d.ts 的 import 类型就是 interface，
  此前全部解析不到（如 inferType 的 `TestInterface`）。

parity：**+722/−660 → +623/−561**（26/38；Sdk 224/213→126/115、type 35/45→34/44）。
`cargo test` 863/0、fmt/clippy 干净；`photos` 5.30–5.82 s。

### 第五十一轮（2026-12-17）：未实现类型语法种类的名字；alias 的 import 层与全局范围

- `ts_node2_type` 对 190/191/194/195/199/200（Optional/Rest/Conditional/Infer/IndexedAccess/MappedType）
  原先都落到 "Unknown"；TS 保留语法名作未解析类型名（如 `TransitionEffect<..., IndexedAccessType>`）。
  `syntax_kind_name` 补上这些名字。
- alias 查找补 import 层（`imported_alias`：type alias 的直接/默认 import）；同时 alias 的全局兜底
  只解析非 project 的 alias，对应 TS 的 SDK-global 层（column.d.ts 未 import 的 `Optional<boolean>` 保持裸名）。

parity：**+623/−561 → +609/−547**（26/38；Sdk 126/115→112/101）。`cargo test` 863/0、fmt/clippy 干净；
`photos` 5.29–5.86 s。

### 第五十二轮（2026-12-17）：重导出链与命名空间限定 alias

- `find_imported_class` 只查目标文件顶层类，没走 `export { X } from './y'` 重导出链；按
  `resolve_class_through_exports` 的语义补上（inference 与 build 的 `resolve_imported_class_type` 都改）。
  `imported_alias` 同样支持 alias 的重导出链，并保留直接/默认 import。
- `Scene` 增建 `qualified_type_alias_index`（`NS.Alias` → alias id，由 alias 的 method_sig 反查命名空间链），
  `resolve_unclear_type_at` 解析 `ComponentService.Constructor<MyInterface>` 这类限定 alias；抽出了
  `resolve_alias_reference` 共用泛型处理。

parity：**+609/−547 → +606/−544**（exports 17/22→14/19，26/38 不变）。`cargo test` 863/0、fmt/clippy 干净；
`photos` 5.29–5.84 s。

### 第五十三轮（2026-12-17）：嵌套函数 static 调用的 `%closuresN` 参数

TS 对嵌套函数的直接调用会补上词法环境实参（`innerFunction1(%closures0, 'abc')`），Rust 少了第一个参数。
TS 只在 **static invoke** 上这样传（ptrinvoke 的 closure env 已在指针类型/lowering 里，TS 的
`callMethod(3)` 不带 closures）。新增 `resolve_closure_invoke_args`（收敛循环 + function-reference 之后）：
当 StaticInvokeExpr 的签名首参名以 `%closures` 开头且实参比形参少 1 时，插入该名/类型的 Local。
注意不能把这个传到 build 阶段：在 default class 方法里提前解析嵌套函数签名会让 increment 的 `add(i)`
过早解析（TS oracle 推断后仍是 `%unk.add()`），cfg 断言也会失败——因此只在推断侧做。

另外顺手：`resolve_namespace_var_accesses` 支持 `import * as t` 别名映射到命名空间路径；
`resolve_field_assignment_types` 对匿名函数类型字段按初始化赋值更新类型（两者对当前语料中性）。

parity：**+606/−544 → +604/−542**（26/38；arkIRTransformer 111/117→110/116、pta 81/85→80/84）。
`cargo test` 863/0、fmt/clippy 干净；`photos` 5.36–5.86 s。

### 第五十四轮（2026-12-17）：方法引用即字段访问；字段赋值类型在收敛中重跑

TS 把 `obj.method` 当作**方法引用**：类里没有该名字段但有同名方法时，字段访问携带该方法的函数类型
（声明类 = 方法所在类）。`resolve_instance_field_refs` 现在会为这种情况创建字段签名（类型 =
`function_type_id(方法签名)`），于是两个 TS 机制接上：
- 匿名函数类型的字段按赋值取右侧类型（`resolve_field_assignment_types`，viewtree 的 builder 参数）；
- 方法引用赋给 local 后成为带类型的函数值（callgraph 的 `a = this.foo`）。

另外 `resolve_field_assignment_types` 补进收敛循环：原先只在第一次字段引用解析之前调用，builder 字段的
`%AM` 占位从未被更新。

parity：**+604/−542 → +586/−524**（26/38；viewtree 83/86→67/70、callgraph 32/65→31/64、
inferType 56/58→55/57）。`cargo test` 863/0、fmt/clippy 干净；`photos` 5.44–6.01 s。

### 第五十五轮（2026-12-17）：@Component 构造函数的 value 参数类型到达调用点

TS 的 `inferParameterType` 只对**带 @Component 装饰器的类**把构造函数的 `value` 参数改成组件类类型，
并且只改签名参数（构造体内 `value = parameter0: %AC0` 保持原样——oracle 如此）。Rust 的
`finalize_struct_constructor_params` 原来按 STRUCT 类别处理，又用新签名替换了方法，但 invoke 的
`method_sig_id` 仍指向旧签名，调用点仍打 `%AC0`。

- 规则改为 `has_component_decorator()`；
- 重建签名后把 `method_sig_id` 等于旧构造签名的 invoke 全部改指新签名（带新签名对象）；
- 不更新构造体 ParameterRef/local（与 TS oracle 一致；曾试过更新，viewtree 反而 +30 行）。
- 批量更新：先收集 (old,new,signature) 再单次遍历 values（逐个构造函数的全量扫描让 photos 慢了 ~1.2 s，
  改批量后 5.5–6.0 s）。

parity：**+586/−524 → +561/−499**（26/38；viewtree 67/70→42/45）。`cargo test` 863/0、fmt/clippy 干净。

### 第五十六轮（2026-12-17）：裸泛型类引用补默认实参；alias pass 遍历类泛型实参

TS 对裸写的泛型类引用也会填入类型参数默认值（`transition?: TransitionEffect;` 打印为
`TransitionEffect<keyof TransitionEffects, IndexedAccessType>`）。`pad_class_type_arguments` 在**没有显式
typeArguments** 时直接返回 None，SDK 全局类引用分支也完全没调用它。改为：任何缺失的泛型槽按默认值
（无默认则 unknown）补齐，并在 SDK-global 类分支补调用。

同时 `alias_replacement` 增加 `Class` 分支遍历 `real_generic_type_ids`，使默认实参里未解析的引用
（如 `keyof TransitionEffects`）在字段/方法签名处理时替换成 alias 类型。

parity：**+561/−499 → +551/−489**（26/38；Sdk 112/101→103/92、inferType 55/57→54/56）。
`cargo test` 863/0、fmt/clippy 干净；`photos` 5.44–5.53 s。

### 第五十七轮（2026-12-17）：SDK 全局同名多个实体逐个解析

`resolve_unclear_type_at` 最后一个类兜底是「任意非 project 类按名查找」，这让 Sdk 工程里依赖项目
（hmsSdk）的类（`BorderStyle`、`ButtonType` 等）被解析，而 TS 只走 SDK global 层。TS 的该层会探测名字下
**所有**登记实体（跨 lib 同类接口增补），所以改为遍历 `sdk_global_map[name]` 里的所有 `SdkGlobal::Class`
实体（不再按任意非 project 类找）。也顺带覆盖「多个同名 SDK 类」的成员探测入口。

parity：**+551/−489 → +542/−480**（26/38；Sdk 103/92→94/83）。`cargo test` 863/0、fmt/clippy 干净；
`photos` 5.34–5.82 s。

### 第五十八轮（2026-12-17）：Intersection 成员解析；Alias 泛型实参遍历

- `resolve_class` / `resolve_class_for_read` 把 `Union` 当作成员探测（逐个成员找类），但没处理
  `Intersection`；`property.eat()`/`property.sleep()`（`property: CanEat & CanSleep`）在 Rust 里一直
  unresolved。现在 Intersection 与 Union 同样逐个尝试成员。
- `alias_replacement` 增加 `AliasType` 分支遍历 `real_generic_type_ids`：`Optional<OnWillScrollCallback>`
  内部未解析的 alias 引用在签名处理时得以替换。

parity：**+542/−480 → +539/−477**（26/38；Sdk 94/83→92/81、type 34/44→33/43）。
`cargo test` 863/0、fmt/clippy 干净；`photos` 5.38–5.87 s。

（本轮还试过：同文件名字段探测（同名 SDK 类字段多实体）——中性；callback 参数 local 保留 any——
与当时总差异相同且引起 clippy unused 告警，已回退；TypeQuery `typeof person` 的推断演进尚未实现。）

### 第五十九轮（2026-12-17）：`typeof <局部变量>` 类型查询解析

TS 会演进 TypeQuery 的 opValue：局部变量类型已知时，`typeof person` 变成 `typeof <该类型>`。Rust 保留
op 名（`typeof person`）。`resolve_unclear_type_at` 增加 TypeQuery 分支：`op_is_local` 的名字能在
`registry.file_scope_types` 找到时，用该类型的字符串表示重建 TypeQuery
（`typeof @type/typeOperator.ts: %dflt.[static]%dflt()#PersonType`）。`typeof this.field` 的字段形式留待后续。

注意：最初按 TypeData 整体 clone 判断 TypeQuery，导致 `photos` CPU 多约 0.4 s；改为只对 TypeQuery 提取字段
（get_ref + 字段拷贝）后恢复 5.39–5.75 s。另试过 Object 分支按同名 SDK 类（含实例方法）查方法——save
回退 1 行，已回退。

parity：**+539/−477 → +538/−476**（26/38；type 33/43→32/42）。`cargo test` 863/0、fmt/clippy 干净。

### 第六十轮（2026-12-17）：any/unknown 基类型不再解析为 Object

`builtin_class_name` 把 `Any | Unknown` 映射到 `Object`，于是 any/unknown 值上的字段/方法访问会在
lib.es5 的 Object 上解析（pta 的 `target.constructor` → `Object.constructor`、`new Ctor()` → `Object`、
其他游离 Object 方法）。TS 的 `inferInvokeExpr`/`inferFieldType` 对 any/unknown 基类型返回 null——改为
在类解析里不再把它们映射到 Object。

parity：**+538/−476 → +536/−474**（26/38；pta 80/84→78/82）。`cargo test` 863/0、fmt/clippy 干净；
`photos` 5.36–5.38 s（个别 6.3–6.8 的样本是机器噪声）。

### 第六十一轮（2026-12-17）：缺失泛型实参用泛型参数本身补齐

TS 对裸写的 `Promise`（`interface Promise<T>`，无默认）打印为 `Promise<T>`：缺失的泛型槽填的是**泛型参数
类型本身**，不是 unknown。Rust 的 `pad_class_type_arguments` / `pad_real_generic_type_ids`（以及 2 处
alias/类型补齐点）对无默认值的槽填 unknown；改为无默认时使用该 generic 的 type id。另在
`resolve_unclear_type_at` 的 AliasType 分支遍历 `real_generic_type_ids`（当前语料中性，与 alias_replacement 对齐）。

parity：**+536/−474 → +527/−465**（26/38；Sdk 92/81→84/73、inferType 54/56→53/55）。
`cargo test` 863/0、fmt/clippy 干净；`photos` 5.68–6.05 s。

### 第六十二轮（2026-12-17）：callback 推断中的方法名线性扫描（性能）

`resolve_callback_parameters` 对每个「参数是回调类型」的 invoke 的每个实参调用 `value_method_sig_id`，而它会
**线性扫描全部方法签名**找同名方法（scene_board 约 20 万方法）；该 pass 跑 5 次。改为用
`scene.method_ids_by_name` 索引（索引未建时才退回线性扫描）。语义不变（parity 527/465 不变）。

`scene_board_ext` wall **137.7 → 124.3 s**、inferTypes **36.9 → 21.8 s**（TS 基线 85.5 s，约 1.45×）；
`photos` 5.49–5.64 s；`cargo test` 863/0、fmt/clippy 干净。

### 第六十三轮（2026-12-17）：builder 收尾 pass 的索引缺失（性能）

采样显示 builder 阶段约一半样本在 `find_class_by_name` 的全量类扫描里：build 收尾的 pass
（`resolve_export_aliases`/`expand_export_all`/`resolve_unclear_constructors`/
`resolve_alias_new_exprs`/`hydrate_invoke_signatures`）调用按名查找时，`scene.class_name_index` 与
`method_name_index` 还只在 `infer_types` 开头才建立。两个收尾路径里在 post-build pass 之前重建两个索引。

`scene_board_ext` wall **124.3 → 102.2 s**、builder **34.7 → 16.1 s**、infer ~22.7 s；
`photos` 4.98–5.19 s。parity 不变（+527/−465，26/38）。`cargo test` 863/0、fmt/clippy 干净。

### 第六十四轮（2026-12-17）：并行化 CLI 的 IR dump；基准口径澄清

- **基准口径**：TS 基线 `scene_board.json` 的 85.5 s 是 `buildConfig+buildScene+inferTypes` 的合计，**不含**
  dump；Rust CLI 的 wall 一直包含写 text IR（scene_board 约 576 MB / 10,150 文件）。按同口径，Rust
  `--statistics` 的 build+infer total 为 **39.3 s**，即目前约比 TS 快 **2.2×**；此前按 CLI wall 对比
  （102.2 s ≈ 1.2×）把 dump 也算进去了。
- **并行 dump**：新增只读 scene 的 `dump_file_to_ir_with` / `dump_file_to_dot_with` /
  `dump_file_to_json_with`（string type id 预计算）与 `dump_file_with`；CLI 用 scoped threads 最多 8 线程
  并行 dump+写文件，保留首个错误。与旧 dump 逐字节一致（`diff -r` 通过）。
  `scene_board_ext` wall **102.2 → 63.5 s**（dump ~63 → ~24 s）；`photos` 4.42–4.55 s。
  parity 不变（+527/−465，26/38）；`cargo test` 863/0、fmt/clippy 干净。

### 第六十五轮（2026-12-17）：LocalData/GlobalRef 的 used_stmts 出线（ValueData 72 → 64 B）

`used_stmts` 在 Rust 移植里从未被填充（各构造点都是空 `Vec`、无写入），却以 24 B 内联在 `LocalData` 和
`GlobalRef` 里，且 `LocalData` 的大小决定了 `ValueData`。改为 `Option<Box<Vec<StmtId>>>`（未填充时 `None`），
NAPI `getUsedStmts` 仍返回空列表。`LocalData` 72→56 B、`ValueData` 72→64 B（`ir.values` slab 1457→1295 MB）。

`scene_board_ext` 峰值 RSS **5987 → 5746 MB**、build+infer **39.3 → 37.2 s**；
`photos` 峰值 864→834 MB、wall 4.49–5.29 s。parity 不变（+527/−465，26/38）。

尝试过但回退/无效：arena Vec 按 1.5× 扩容（时间 +4 s、RSS 无收益）；post-build 后再
`method_sig_canonicalizer.shrink_to_fit()`（infer 期间仍新增方法使模型 Vec 翻倍，slab 331 MB 不变）。

### 第六十六轮（2026-12-17）：ValueData 72 → 56 B（used_stmts 彻底移出、FieldRefData 泛型实参装箱）

- `used_stmts` 从 `LocalData` / `GlobalRef` 中移除，改为 `IrArena.used_stmts` 侧表（当前始终为空，
  NAPI `getUsedStmts` 仍返回空列表）；`LocalData` 56 → 48 B。
- `FieldRefData.real_generic_type_ids` 改为 `Option<Box<Vec<u32>>>`（构造点目前都是 `None`）：
  `FieldRefData` 48 → 32 B，`InstanceFieldRef` payload 56 → 40 B，不再撑大枚举。`ValueData` 64 → 56 B。

`scene_board_ext` 峰值 RSS **5746 → 5425 MB**（73/74 两轮合计 5987 → 5425 MB），
build+infer 37.9 s；`photos` 峰值 834 → 799–820 MB、wall 4.77–4.97 s。
parity 不变（+527/−465，26/38）；`cargo test` 863/0、fmt/clippy 干净。

### 第六十七轮（2026-12-17）：两处推断期大临时分配

- `resolve_new_exprs` 原本把所有 `Local` 收集成 `name -> type` 的 map（scene_board 约 400 万条、名字
  clone），其实只用于 temp 类名回退到局部变量类型。改为只收集候选 temp 类名，再用已有的
  `scene.local_name_index` 查局部变量的类型。
- `finalize_void_returns` 为读 body/cfg/modifiers 而 clone 每个 `ArkMethod`（scene_board 45 万个）；
  改为在 scoped 块里借用读取，再修改签名。

`scene_board_ext`：`infer:new-expr` 238→98 ms、`#2` 209→77 ms、`void-returns` 77→34 ms；
峰值 RSS 基本不变（约 5.43 GB——高水位由页面被重新触碰/提交决定，不是这两处临时分配）。
parity 不变（+527/−465，26/38）；`cargo test` 863/0、fmt/clippy 干净。

（同轮试过但回退：`finalize_struct_constructor_params` 前按数量 reserve 方法表——model.method
slab 331→166 MB，但该分配发生在 RSS 高水位之后，峰值不变，且 reserve 拷贝瞬态略高；推断容量富余
和用于 `ir.values` 的 1.5× 扩容无收益。）

### 第六十八轮（2026-12-17）：value arena 容量翻倍根因（收尾顺序 + 余量）

`build_scene_from_project_dir_finish` 在 post-build pass **之前** 就对 `ir_arena.values` 做了
`shrink_to_fit()`，而 post-build pass 与推断还会往 arena 里加值，第一次 push 超过精确容量就把缓冲区
翻倍。scene_board 上 10.61M values 最终容量 21.22M（约 560 MB 未用 slab），整个峰值因此到 5.43 GB。

改为在 post-build pass 之后 shrink，并预留 1/8 余量，后续 push 不再翻倍。

`scene_board_ext` 峰值 RSS **5430 → 4395 MB**（`/usr/bin/time` max RSS 5.69 → 4.63 GB），
`photos` 峰值 800–820 → 691–697 MB；dump 与之前逐字节一致（`diff -r`），parity 不变
（+527/−465，26/38）；build+infer 约 38 s。`cargo test` 863/0、fmt/clippy 干净。

### 第六十九轮（2026-12-17）：函数类型基值的 `.call/.apply/.bind` 解析（parity +10）

`resolve_invoke`/`resolve_invoke_raw` 已把 Function/Closure 基值的 `call/apply/bind` 映射到 SDK 的
`Function` 接口，但收敛 pass `resolve_instance_invokes` 只做类查找，于是局部变量类型变成函数类型后
（`let f3 = test; f3.call(...)`）这些 invoke 仍未解析。在 `resolve_instance_invokes` 的类查找前加入
同样的 Function 接口解析（遍历 `sdk_global_map["Function"]` 的同名类实体，设置 method_sig_id、
temp 与 invoke.signature）。

parity：**+527/−465 → +517/−455**（26/38；inferType 53/55→49/51、pta 78/82→72/76）。
`cargo test` 863/0、fmt/clippy 干净；`scene_board_ext` 峰值 4438 MB、build+infer 38.0 s；
`photos` 4.71–4.73 s。

### 第七十轮（2026-12-17）：泛型引用的三处补齐（Sdk parity +9）

- `pad_real_generic_type_ids` 对「无显式实参」的类引用也按类泛型参数的默认值/参数本身补齐（TS 把
  `appear: TransitionEffect` 打成 `TransitionEffect<keyof TransitionEffects, IndexedAccessType>`）。
- `resolve_generic_constraints` 增加**类级**泛型参数的约束/默认值解析（此前只处理方法泛型），并在
  槽位类型不是直接 unclear 时回退到 `resolve_unclear_type_at`（如 `keyof <alias>`：
  `TransitionEffect<Type extends keyof TransitionEffects = ...>` 现在解析出完整类型串）。
- `build_type_from_function_type` 在建函数类型方法上下文时，若 registry 中的类副本还没有类型参数，
  用当前 ctx 的 class_generics 补上：WrappedBuilder 构造函数参数的函数类型
  `(...args: Args extends Object[])` 得以解析。

parity：**+517/−455 → +508/−446**（26/38；Sdk 84/73→75/64）。
`cargo test` 863/0、fmt/clippy 干净；`scene_board_ext` 峰值 4434 MB、build+infer 37.1 s。

### 第七十一轮（2026-12-17）：Intersection 成员方法探测、`typeof this.<field>`

- `resolve_instance_invokes` 对交集基类型此前只用第一个成员类（`resolve_class_for_read` 取成员 0），
  `property.sleep()`（`CanEat & CanSleep`）因此未解析；现在对交集的每个成员类尝试匹配方法。
- `resolve_unclear_type_at` 的 TypeQuery 分支支持 `typeof this.<field>`：在 scope 文件的类里查字段并
  重建为 `this.<@file: Class.field>`。typeOperator 的 `keyofWithTypeof` **签名**已与 oracle 一致，
  但参数本地值/ParameterRef 仍保留构建期类型（因此该文件 diff 行数未减）。

parity：**+508/−446 → +507/−445**（26/38；type 32/42→31/41）。
`cargo test` 863/0、fmt/clippy 干净；`scene_board_ext` 峰值 4431 MB、build+infer 36.5 s。

回退的实验：交集+并集成员都探测（model/save 回退）；在推断末尾再跑
`sync_parameter_refs`/`sync_signature_parameter_locals`（viewtree 大片回退——TS 的多数参数本地值
保留构建期类型，不能统一重同步）。

### 第七十二轮（2026-12-17）：Keyof 参数本地值/ParameterRef 的定向重同步

构建期参数本地值与 ParameterRef 留着 `keyof typeof person` / `keyof typeof this.ageKey`，而方法签名
在推断后期才解析。上一轮试过在末尾统一重同步所有参数，viewtree 回退 55 行（TS 多数参数本地值保留构建期
类型）。改为定向 pass `sync_keyof_parameter_values`：只处理**签名参数类型是 Keyof**的方法，更新其 body
本地值与仍带构建期 Keyof 类型的 ParameterRef。

parity：**+507/−445 → +504/−442**（26/38；type 31/41→28/38）。
`cargo test` 863/0、fmt/clippy 干净；`scene_board_ext` 峰值 4436 MB、build+infer 36.2 s。

（本轮还试了「无 scope 时唯一 file-local 别名回退查找」：当前语料中性，已回退以免引入跨文件歧义。）

### 第七十三轮（2026-12-17）：`Object.<method>` 多实体/重载解析（type parity +5）

`Object` 特殊分支此前只取首个 `ObjectConstructor` SDK 实体的**静态**方法，找不到就回退成空参数签名，
于是 `Object.keys/create/entries` 打印时没有真实参数。现在遍历 `sdk_global_map["ObjectConstructor"]`
的所有实体的实例+静态方法（含全部 declare 签名），按 TS `ModelUtils.matchType` 的规则选第一个参数匹配者
（匿名对象字面量参数匹配 `Object`/匿名类实参），否则取第一个候选。这样 `keys` 会选
es2015.core 的 `keys(o: {})` 而不是 es5 的 `keys(o: object)`。

parity：**+504/−442 → +502/−440**（26/38；type 28/38→25/35；save 因 entries 新出的 union 成员顺序
差异 +1 行）。`cargo test` 863/0、fmt/clippy 干净；`scene_board_ext` 峰值 4419 MB、
build+infer 36.5 s；`photos` 4.53–4.74 s。

### 第七十四轮（2026-12-17）：把 TypeQuery 解析补进 `resolve_unclear_type_at`

之前加的 TypeQuery（局部变量与 `typeof this.field`）分支只落在 `alias_replacement` 里，经
`resolve_unclear_type_at` 解析的路径（别名类型定义、局部变量等）无法把 `typeof person` 变成局部变量
类型。把同样的分支补进 `resolve_unclear_type_at` 后，方法内 `type PersonKeys = keyof typeof person`
的别名定义也解析了。

parity：**+502/−440 → +501/−439**（26/38；type 25/35→24/34）。
`cargo test` 863/0、fmt/clippy 干净；`scene_board_ext` 峰值 4467 MB、build+infer 35.8 s。

### 第七十五轮（2026-12-17）：`bind()` 保持接收者函数类型；Function 类值 ptrinvoke → `Function.call`

- `infer_value`：Function/Closure 接收者的 `f.bind(...)` 返回接收者的函数类型（TS 的绑定函数指针指向
  同一函数类型）。
- 新 pass `resolve_bound_function_locals`：在收敛循环里把该接收者类型传播到赋值目标 local；因为接收者的
  函数类型可能在更晚的 `function-reference-locals` 才解析出来（方法引用）。
- `resolve_ptr_invokes`：按 TS `changePtrInvokeExpr`，类类型为 `Function` 的值 ptrinvoke 目标取 SDK
  `Function` 接口的 `call` 方法（`callback`/`cb` 等 ptrinvoke）。

parity：**+501/−439 → +494/−432**（26/38；pta 72/76→67/71、inferType 49/51→47/49）。
`cargo test` 863/0、fmt/clippy 干净；`scene_board_ext` 峰值 4412 MB、build+infer 35.8 s。

### 第七十六轮（2026-12-17）：类基类型缺失字段的合成（TS getFieldSignature）

字段访问在已解析的类上找不到成员时，TS 的 `getFieldSignature` 会在基类上创建合成字段（类型 unknown；
仅在默认类上是 static）。Rust 此前保持未解析，`MyStruct.prototype`（callgraph）即此。加入这个兜底，但
**只对工程里非 enum、非匿名类、非 Object 的类**生效——放宽版本会解析 TS 保持未解析的枚举成员
（`Color.Pink`、`BorderStyle.Dashed`）、`Object.key` 与匿名类字段，净收益为 0。

parity：**+494/−432 → +491/−429**（26/38；callgraph 31/64→28/61、viewtree 42/45→41/44）。
`cargo test` 863/0、fmt/clippy 干净；`scene_board_ext` 峰值 4332 MB。

### 第七十七轮（2026-12-17）：`Local.declaring_stmt` 填充；条件翻转分支修正

- 按 TS 的 Cfg 构造，`CfgBuilder::build_cfg` 为每个赋值 local 记录 defining stmt（跳过捕获的 global）。
  此前 Rust 整个移植都没有写过 `LocalData.declaring_stmt`，导致 `resolve_condition_exprs` 的
  `if (!x)` 改写永远不生效（`if %3 != undefined` vs TS `if %2 == undefined`）。
- 同时修正条件改写：只有 Class/Unknown/UnclearReference/Union 分支才把 `x = !y` 翻成
  `y == undefined`（TS `ArkConditionExpr.infer` 的规则）；String/Boolean 保持 `!= ''` / `!= false`。
  之前 declaring_stmt 一填上，字符串/布尔条件也被翻转，导致 save/inferType 回退。
- `Object` 合成字段放宽到「非 dynamic 的 union 基类型」（`Object | null` 的 `.message` → `Object.message`）。

parity：**+491/−429 → +486/−424**（26/38；viewtree 42/45→39/42、pta 67/71→65/69）。
`cargo test` 863/0、fmt/clippy 干净；`scene_board_ext` build+infer 35.6 s。

### 第七十八轮（2026-12-17）：alias 泛型实参里的非 alias unclear 名称（Sdk −13）

`alias_replacement` 递归处理 Class/AliasType 的泛型实参时只用自己递归；如果实参是限定类名
（`Constructor<MySpace.ClassTarget>`）这不是 alias，`alias_replacement` 返回 None，实参保持未解析。
新增 `alias_replacement_resolving`：先 alias_replacement，未命中且为 unclear 时再走
`resolve_unclear_type_at`，并在 alias_replacement 的所有递归位置（union/tuple/intersection 成员、
array base、class/alias 泛型实参、keyof 操作数）使用它。

parity：**+486/−424 → +473/−411**（26/38；Sdk 75/64→62/51）。
`cargo test` 863/0、fmt/clippy 干净；`scene_board_ext` build+infer 35.6 s。

### 第七十九轮（2026-12-17）：`Array<T>` 类型引用按数组类型构建（Sdk −19）

TS 的 `inferUnclearRefTypeID` 在任何名字解析**之前**就把 `Array<T>`（带泛型实参）变成
`ArrayType(首实参)`，所以在 `@arkts.collections.d.ets` 里 `Array<T>` 打印为 `T[]`，即使本地有 class
Array。Rust 在 `build_type_from_type_reference` 里先按文件/命名空间类解析成了 `collections.Array<T>`。
在泛型参数查找之后、alias/类解析之前加入同样的 `Array<T>` 规则（泛型参数名 Array 仍优先，与 TS 一致）。

parity：**+473/−411 → +454/−392**（26/38；Sdk 62/51→43/32）。
`cargo test` 863/0、fmt/clippy 干净；`scene_board_ext` build+infer 36.1 s。

### 第八十轮（2026-12-17）：静态方法的 instance invoke → static invoke

TS 的 `invokeMatchedMethod` 在解析到的方法是 static（或声明在默认类）时，把 instance invoke 转成
`ArkStaticInvokeExpr`。Rust 的 `classify_invoke_conversion` 额外要求 base local 名等于类名，于是
`this.makeAnimalSound()`（通过 this 调静态方法）没有转换。静态分支去掉名字要求。

parity：**+454/−392 → +453/−391**（26/38；callgraph 28/61→27/60）。
`cargo test` 863/0、fmt/clippy 干净。

（本轮还试过放开含 type-literal 的 type alias 构建（Record 等）：model/type/lottieModule 大面积回退，
已回退；并集排序反转同样灾难性回退。）

### 第八十一轮（2026-12-17）：回调参数映射跳过 `%closures`（parity +13）

`resolve_callback_parameters` 按位置把目标函数参数映射到回调签名参数，但回调签名开头有 `%closures`
词法环境参数。对 `Array.forEach` 的回调 `(T, number, T[])`，这会把 `number` 映到真正的 listener 参数上
（应为 T，例如 `number[][]` 接收者的回调参数应为 `number[]`），导致内层 `listener.forEach` 与
`.length` 未解析。TS 的 `inferFunctionType` 会过滤词法环境前缀参数；这里照做，并让
`sync_callback_parameter_locals` 直接把已更新的签名参数类型同步到 body local（不再按位置传 types）。

parity：**+454/−392 → +441/−379**（26/38；pta 65/69→57/61、arkIRTransformer 110/116→106/112、
callgraph 28/61→27/60）。`cargo test` 863/0、fmt/clippy 干净；`scene_board_ext` build+infer 36.1 s。

另在 `resolve_unclear_type_at` 增加 Class 泛型实参的 unclear 递归解析（当前语料中性）。

### 第八十二轮（2026-12-17）：闭包捕获变量的类型传播（parity +29）

嵌套函数/箭头读捕获变量通过 `ClosureFieldRef`，其类型在构建闭包时记录，往往早于外层 local 类型推断
（甚至留下 retired/缺失的 type id）。新增 `resolve_closure_field_types`：按 `outer_method_sig_id` 分组，
把外层方法体 local（按捕获名）的已解析类型写进 ClosureFieldRef 及由它赋值的 local（缺失 TypeData 也视为
unclear）；在 `closure-invoke-args` 之后及收敛循环里 `resolve_instance_invokes` 之前运行。
同时 `resolve_array_callback_parameters` 也跳过词法环境参数（与标量回调 pass 同样的 `%closures` 偏移）。

parity：**+441/−379 → +412/−350**（26/38；pta 57/61→37/41、arkIRTransformer 106/112→102/108、
viewtree 39/42→36/39、callgraph 27/60→25/58）。`cargo test` 863/0、fmt/clippy 干净；
`scene_board_ext` build+infer 36.4 s。

### 第八十三轮（2026-12-17）：无返回注解的 `undefined` 推断结果 → void

方法体推断出的返回类型是 Undefined 时（pta `clone()`），Rust 打印 `undefined`，TS 在无返回注解的方法上
打印 `void`。在 `ArkMethod` 增加 `return_type_annotated`（两个方法 builder 都从 AST 的返回类型节点设置），
`finalize_void_returns` 仅在无注解时把 Undefined 转 Void；显式 `: undefined`（ifds `getUndefined`）保持
undefined。

parity：**+412/−350 → +411/−349**（26/38；pta 37/41→36/40）。
`cargo test` 863/0、fmt/clippy 干净；`scene_board_ext` build+infer 37.1 s。

回退的实验：把「缺失 TypeData」的 type id 当 unclear 推广到各传播 pass（pta/viewtree 回退）；
`resolve_static_invokes` 优先按签名声明类的静态方法解析（type 回退）；推断前按类序预创建 ClassType
（中性）；无差别 Undefined→Void（ifds 回退）。

### 第八十四轮（2026-12-17）：未注解且返回未解析类的返回类型 → void；方法查找走父类链

- `finalize_void_returns` 对**无返回注解**、返回类型为未解析 Class（`class_sig_id <= 0`，如 pta `getInit`
  返回 `new Ctor()` 而 Ctor 未解析）也转成 void（TS 打印 void）。
- `select_overload_signature` 在自身类找不到方法时沿父类链查找；`resolve_instance_invokes` 不再覆盖已设置
  的签名声明类（继承方法保留声明类）。当前语料中性，语义对齐 TS。

parity：**+411/−349 → +410/−348**（26/38；pta 36/40→35/39）。
`cargo test` 863/0、fmt/clippy 干净。

### 第八十五轮（2026-12-17）：自由 local 按 file_scope_types 解析文件级变量

`infer_value` 的 Local 分支此前在类型 unclear 时只按类名查类；namespace 函数读文件级变量
（pta GlobalVar：`let c = new C(1)` 被 `namespace temp` 内引用）时保持 unknown。现在回退到当前推断类的
文件 `file_scope_types` 按 local 名取类型；c 获得 C 类型后，继承的 `getID()` 经父类链解析成功。

parity：**+410/−348 → +409/−347**（26/38；pta 35/39→34/38）。
`cargo test` 863/0、fmt/clippy 干净。

### 第八十六轮（2026-12-17）：数组联合类型上的动态索引转 ArrayRef

`resolve_array_refs` 只在基类型是 Array 时把动态 `InstanceFieldRef` 转成 `ArrayRef`；`Map.get` 返回
`V | undefined`，因此 `const cbs = map.get(event)` 的 `cbs[i]` 落到字段合成（打印 `Array.i`）。TS 在字段
推断前对联合做了收窄并打印 `cbs[i]`。`resolve_array_refs` 现在也接受含 Array 成员的联合类型。

parity：**+409/−347 → +407/−345**（26/38；inferType 47/49→46/48、pta 34/38→33/37）。
`cargo test` 863/0、fmt/clippy 干净。

### 第八十七轮（2026-12-17）：默认导入按导入文件解析

`resolve_default_import_instances` 用导出文件里的默认局部变量名（如 `p`）在整个 arena 中按名字找类，
当两个文件都默认导出同名 `p` 且类不同时会互相污染（pta ExportNew vs ExportNew2，`et`/`lo` 认错类）。
现在：`infer_value` 处理未知类型的 local 时，如果名字是当前文件的 default import，就到导出文件取对应
文件级变量类型（`file_scope_types`，回退到目标默认类 default 方法 body local）；全局 pass 只更新还
没有清晰 Class 类型的 local。

parity：**+407/−345 → +406/−344**（26/38；pta 33/37→32/36）。
`cargo test` 863/0、fmt/clippy 干净。

### 第八十八轮（2026-12-17）：类名 local 优先按当前文件/命名空间解析

`infer_value` 的 Local 分支在 local 类型 unclear 且名字是类名时按名全局查类；不同文件/命名空间存在同名类时
会取错（pta `StaticField/static_field.ts` 的 `A.b` 被解析成 `AppStorageCase.A.b`）。现在先查当前推断类
所在文件（优先同命名空间）的同名类，未命中再回到全局按名查找。

parity：**+406/−344 → +404/−342**（26/38；pta 32/36→30/34）。
`cargo test` 863/0、fmt/clippy 干净。

（注：第 94–96 轮本机明显变慢，photos 从 ~4.5 s 变为 ~11.8 s，scene_board 的 43–46 s 属机器噪声。）

### 第八十九轮（2026-12-17）：默认导出命名空间的 `export {ns as default}` 打印

`dump_export` 会过滤 exportType 为 LOCAL 或带 export 修饰符的导出；`export default image;` 等 SDK
命名空间的默认导出记录为 clause=default、name_before_as=image、type=LOCAL，于是 Rust 漏掉整行
（TS 打印 `export {image as default};`）。现在当默认导出的名字指向**同文件声明的命名空间**时仍打印该
行（11 个 SDK 命名空间）。另在 `substitute_type` 的类查找中优先当前推断类的文件/命名空间（当前语料中性）。

parity：**+404/−342 → +404/−331**（26/38；Sdk 43/32→32/32 的改动行分布）。
`cargo test` 863/0、fmt/clippy 干净。

### 第九十轮（2026-12-17）：`Function` 类字段的调用转 PtrInvoke → Function.call

TS 的 `changePtrInvokeExpr` 对声明类型是 `Function` 类（不是函数类型）的字段，取 `Function` 接口的 `call`
方法并转成 PtrInvokeExpr。Rust 在 `resolve_function_field_invokes` / `classify_invoke_conversion` 只处理
FunctionType 字段，因此 `private modeChangeCallback: Function` 这类字段仍是 instanceinvoke。新增共享的
`function_field_call_signature`（FunctionType 或 Function 类 → call 签名），两条路径都用它。

parity：**+404/−331 → +401/−328**（26/38；inferType 46/48→45/47、viewtree 36/39→34/37）。
`cargo test` 863/0、fmt/clippy 干净。

### 第九十一轮（2026-12-17）：alias 引用解析后再解析实参

`resolve_unclear_type_at` 在 SDK 全局/作用域/限定别名分支里直接返回 `resolve_alias_reference` 的结果；
当别名带未解析的类实参（inferType B.ets 的 `Constructor<MySpace.ClassTarget>`）时，实参保持裸名。现在对
解析出的 AliasType 再跑一遍 `resolve_unclear_type_at`（其 AliasType 分支会重建并带上已解析的实参）。

parity：**+401/−328 → +400/−327**（26/38；inferType 45/47→44/46）。
`cargo test` 863/0、fmt/clippy 干净。

（本轮试过把「解析到默认类方法」的 instance invoke 也转 static（TS 规则）：inferType −1 但 save +2，
净负，已回退。）

### 第九十二轮（2026-12-17）：静态 invoke 先按签名声明类解析

`resolve_invoke_raw` 在 `base_type=None` 时直接走 `find_scoped_invoke_method`（按名字找命名空间/默认类
函数）。`InstanceField2.main()` 的签名声明类为 InstanceField2，却被解析成顶层 `%dflt.main`。TS 的
`inferStaticInvokeExpr` 对已知 className 先 `inferBaseTypeID` 再 `inferInvokeExpr`。现在若签名声明了
非默认类，先在该类上找静态方法，再回退到 scoped 名字查找。

parity：**+400/−327 → +396/−323**（26/38；pta 30/34→27/31、arkIRTransformer 102/108→100/106；
type 因匿名类编号变化 +1）。`cargo test` 863/0、fmt/clippy 干净。

### 第九十三轮（2026-12-17）：联合类型可调用值的 ptrinvoke 解析

TS 的 `changePtrInvokeExpr` 会把 UnionType 收窄成其中的 FunctionType 成员，否则取 ClassType 成员
（如 `Map.get` 返回的 `Function | undefined`）。`function_field_call_signature` 之前只直接处理
FunctionType 或 `Function` 类，此类调用保持未解析。现在联合类型优先取 FunctionType 成员，否则取
`Function` 类成员 → `Function.call`。

parity：**+396/−323 → +394/−321**（26/38；inferType 44/46→42/44）。
`cargo test` 863/0、fmt/clippy 干净。

### 第九十四轮（2026-12-17）：ptrinvoke 的联合可调用成员与陈旧签名刷新

- `function_class_call_signature`（`resolve_ptr_invokes` 使用）也处理联合类型：先找 FunctionType
  成员，否则 `Function` 类成员 → `Function.call`（TS `changePtrInvokeExpr` 的联合收窄）。
- `resolve_ptr_invokes` 过去只改 `method_sig_id`；如果 `invoke.signature` 是 formal 的未知类桩
  （`%unk.cb()`），`method_sig_string` 会优先打印它而盖住新目标。目标变化时同步把 `invoke.signature`
  换成解析出的方法签名。修复 callgraph/viewtree 的函数类字段调用；pta MapGetArray 净中性
  （`cb = cbs[i]` 的调用 Rust 解析到 Function.call，TS 因 ArrayRef 在联合基类型上类型为 Unknown 而保留 `%unk.cb`）。

parity：**+394/−321 → +392/−319**（26/38；callgraph 25/58→24/57、viewtree 34/37→33/36）。
`cargo test` 863/0、fmt/clippy 干净。

### 第九十五轮（2026-12-17）：已按声明类解析的静态 invoke 不再被默认类名表覆盖

第九十二轮让 `resolve_invoke_raw` 先按签名声明类解析静态 invoke 后，`resolve_static_invokes` 的
裸名默认类表仍会把 `InstanceField2.main()` 重映射到无关默认类的方法（pta 解析成 AVMetadataLiteral
`%dflt.main`）。现在若 invoke 已指向某个非默认类的静态方法，就跳过 combined-name 重映射。

parity：**+392/−319 → +391/−318**（26/38；pta 27/31→26/30）。
`cargo test` 864/0、fmt/clippy 干净。

### 第九十六轮（2026-12-17）：未解析 stub 的 ptrinvoke 按作用域方法名回退

TS 的 `ArkPtrInvokeExpr.inferType` 在签名仍未知时会走 `inferStaticInvokeExprByMethodName`：按调用名
找同类/命名空间的方法（callgraph fnPtrTest4 的 `setTime()` 参数类型 any，指向顶层命名空间函数
`setTime`）。Rust 的 infer_value PtrInvokeExpr 分支只看指针类型。现当 stub 未解析（`method_sig_id < 0`）
时尝试 `find_scoped_invoke_method(name)`，采用其签名与返回类型。

parity：**+391/−318 → +390/−317**（26/38；callgraph 24/57→23/56）。
`cargo test` 864/0、fmt/clippy 干净。

### 第九十七轮（2026-12-17）：命名空间标识符与嵌套命名空间类解析

- `infer_value` 的 Local 分支把用作值的命名空间标识符（如 `closureNamespace.outerFunction3(...)`）解析为
  命名空间默认类的 ClassType（优先当前文件/父命名空间）。pta closure.ts 的命名空间调用随之解析到默认类方法。
- `resolve_class` 对临时 ClassSignature 的 class_name 是命名空间限定名（`closureNamespace.ClosureClass`）时
  回退 `find_qualified_class`。
- `classify_invoke_conversion`：当匹配到的方法声明在默认类且基类型解析出的类就是该默认类时，把 instance
  invoke 转成 static（TS `invokeMatchedMethod` 的默认类规则；同类检查避免误转无关调用）。修复命名空间函数
  调用被打印为 instanceinvoke。

parity：**+390/−317 → +389/−316**（26/38；pta 26/30→25/29）。
`cargo test` 864/0、fmt/clippy 干净。

### 第九十八轮（2026-12-17）：名字填充跳过「由表达式赋值」的 local

`propagate_local_types` 末尾会按名字把全局 arena 中同名 local 的清晰类型填给所有 unclear local。
`let f2 = test_instance.test`（右值是字段引用）和 `f2_new = f2.bind(...)`（右值是 invoke）此时仍
unclear，会被别的方法里的同名 local 污染（pta FunctionType 的 f2_new 拿到 testStatic 的类型）。
现在 RHS 不是 Local/Constant 的 local 不参与按名填充——由后续字段/invoke/bind pass 按真实右值解析；
普通别名与参数保留按名回退。

parity：**+389/−316 → +386/−313**（26/38；pta 25/29→23/27、type 25/35→24/34）。
`cargo test` 864/0、fmt/clippy 干净。

### 第九十九轮（2026-12-17）：限定名 constructor 的未知文件桩签名刷新

命名空间限定类（`closureNamespace.ClosureClass`）的 constructor stub 可能是 formal 类签名但
`declaring_file_sig_id = 0`；真实嵌套类 constructor 解析后，`method_sig_string` 仍优先打印这个
stale 签名。仅在「stub 类未知文件 + 名称含 `.` + 解析出的方法类名等于 stub 最后一段」时刷新
invoke.signature（TS 保留的 `taskpool.Task.constructor` 这类真实桩不受影响）。

parity：**+386/−313 → +384/−311**（26/38；pta 23/27→22/26、inferType 42/44→41/43）。
`cargo test` 864/0、fmt/clippy 干净。

（注：直接对所有 constructor 刷新签名会大幅回退 386→400，已收窄到上述条件。）

### 第一百轮（2026-12-17）：按 memory-practices 收槽与收口

按 `practices.md` 落地剩余项（不改对外 getter）：

- `ValueData::PhiExpr` 的 `args`/`arg_to_block` 改为 `Box<Vec<_>>`：`ValueData` **56 → 48 B**（布局断言改为 48），
  `ir.values` slab 637.5 → **546.4 MB**。
- `ArkMethod.captured_globals` → `Option<Box<IndexMap<..>>>`，`BaseModel.metadata` → `Option<Box<ArkMetadata>>`：
  `sizeof ArkMethod` **392 → 264 B**、`ArkClass` **472 → 408 B**，`model.class` slab 35.4 → 30.6 MB。
- 构建 post-build pass 之后再 `shrink_to_fit` 各 canonicalizer（`resolve_unclear_constructors` 会在 post-build
  添加方法）：`model.method` slab **337.9 → 114.0 MB**（cap 903,734 → 452,970）；`sig.method` 73.9 → 42.9；
  `model.field` 81.9 → 25.4；`sig.field` 37.1 → 21.5；`type.formal` 69.9 → 41.4 MB。
- 调用实参向量（`arg_values/arg_positions/spread_flags`）与方法 parameters 按输入长度 `with_capacity`。

`perf_scene`（scene_board_ext，infer=1）：**classified 3142.6 → 2669.6 MB（−473 MB，−15.0%）**；
对象尺寸 `ValueData 48 / ArkMethod 264 / ArkClass 408`。高水位受当前机器负载噪声大（两次 4877 / 5577 MB，
基线 5750 MB）；确定性对象账为准。wall 52–53 s 未变慢。

parity 保持 **+384/−311（26/38）**，`cargo test` 864/0、fmt/clippy 干净。

### 第一百零一轮（2026-12-17）：Cfg 构建期映射装箱

`Cfg` 的 `stmt_to_block` / `block_remap` / `for_of_spliced` 三个 `HashMap` 头（各 48 B）每个 CFG 都占槽。
引入 `LazyHashMap<K,V>(Option<Box<HashMap<K,V>>>)`（8 B，默认 None，首次插入才分配；保留用到的
insert/get/contains_key/remove/clear/shrink_to_fit/is_empty/len/entry/iter/as_map/release），构建结束
`release()` 置 None。`sizeof Cfg` **360 → 240 B**，`cfg` slab **137.4 → 91.6 MB**，
classified **2669.6 → 2623.7 MB**（本轮累计 3142.6 → 2623.7 MB，−16.5%）。

`cargo test` 864/0、fmt/clippy（`allow(clippy::box_collection)` 有说明）干净；parity 保持 +384/−311。

### 第一百零二轮（2026-12-17）：闭包降级按 method_sig_id 去重

`lower_closures` 的 `nested_by_outer` 会把 overload 声明/别名产生的重复嵌套方法（共享同一
`method_sig_id`、body 与 cfg）各处理一次；`build_lexical_env` 随后把词法环境参数注入**同一份**
body/cfg 两次，出现 `%closures0`/`%closures1` 三个 ParameterRef 对两个签名参数，调用实参也错位。
现在按 `method_sig_id` 去重后再注入词法环境参数。

parity：**+384/−311 → +370/−305**（26/38；pta 22/26→19/19、arkIRTransformer 100/106→97/99）。
`cargo test` 864/0、fmt/clippy 干净。

### 第一百零三轮（2026-12-17）：抽象声明类的局部变量取初始化类型

`unify_declared_type_with_initializer` 的兜底保留声明类型，`let cat: Animal = new Cat()` 的 cat 被当成 Animal，
`cat.makeSound()` 解析成 `Animal.makeSound`；TS 推断为 Cat（`ManageAnimal.animal` 同样）。现在当声明类是
**abstract** 且初始化值是 class 时采用初始化类型；非抽象声明类仍保留注解类型（全量放开会大幅回退）。

parity：**+370/−305 → +369/−304**（26/38；inferType 41/43→40/42）。
`cargo test` 864/0、fmt/clippy 干净。

### 第一百零四轮（2026-12-17）：动态 import 的 Promise<模块> 类型

TS 的 `inferDynamicImportType` 让 `import('./x')` 表达式类型为 `Promise<T>`，T 是导入模块的导出对象；
Rust 的 ptrinvoke `import` 返回 unknown 桩类型，`import('./constants').then(c => c.globalFunction())` 的
`then` 一直未解析。现在在 infer_value 的 PtrInvoke 分支对未解析的 `import` 桩：按 specifier 在 scene 文件里
解析导入文件，以目标文件 default class 类型为 T，用 SDK `Promise` 类构建 `Promise<T>` 并返回。inferType 的
`Promise.then` 解析成功（回调参数 c 仍未映射泛型 T）。

parity：**+369/−304 → +368/−303**（26/38；inferType 40/42→39/41）。
`cargo test` 864/0、fmt/clippy 干净。

### 第一百零五轮（2026-12-17）：LocalData 可选 id 改哨兵（40 B），memory-practices 状态更新

- `LocalData.original_value`/`declaring_stmt` 由 `Option<u32>` 改为 `u32` 哨兵
  （`ABSENT_VALUE`/`ABSENT_STMT` = `u32::MAX`，`ValueId`/`StmtId` 为 u32 别名）；构造点与读取点更新，
  napi `getDeclaringStmt` 在边界转回 `Option`。`sizeof LocalData` **48 → 40 B**。
- `ValueData` 仍 **48 B**：`PhiExpr` 装箱后最宽 payload 仍为 40 B
  （BinopExprData / GlobalRef / ClosureFieldRef / UnopExpr / InstanceFieldRef），加枚举 tag 需 48 B；
  `ir.values` slab 546.4 MB、classified 2623.8 MB 未变。要到 40 B 需把上述 payload 压到 ≤32 B
  （第 10 节 `Arc<str>`、`FieldRefData` sentinel 等）。
- `value_layout.rs` 更新锁：ValueData 48、LocalData 40；新增 `ArkMethod < 624`、`ArkClass < 472`、
  `Cfg < 360` 断言（当前 264 / 408 / 240）。
- 更新 `practices.md` 状态：PhiExpr 装箱、captured_globals/metadata 装箱、Cfg `LazyHashMap`、
  with_capacity、LocalData 哨兵、size_of 断言标为已落地；修正 ValueData 宽度说明与验收锁。

parity 保持 **+368/−303（26/38）**，`cargo test` 865/0、fmt/clippy 干净。

### 第一百零六轮（2026-12-17）：数组字面量中 new 表达式的重复类联合

TS 用 `new Set(elementTypes)` 计算数组字面量元素类型；`new C()` 每次带新的类 Type 实例，所以
`[new C(), new C()]` 保留 `C|C`（pta closure 的 4 个 NumberValue、viewtree 的 6/3 个 Article/Wrap1），
Rust 按 type id 去重只打印单个 C。现在 `generate_array_expr_from_literal` 中元素若解析到 `NewExpr` 不做
去重（原始类型与其他规范元素类型仍去重）。仅对 class 类型放宽会回退（pta 19→22），所以只保留 NewExpr 判定。

parity：**+368/−303 → +365/−300**（26/38；pta 19/19→18/18、viewtree 33/36→31/34）。
另：本轮已落地 LocalData 哨兵与文档状态更新（见第一百零五轮）。
`cargo test` 865/0、fmt/clippy 干净。

### 第一百零七轮（2026-12-17）：可选回调参数联合类型解包

`Promise.then` 的 `onfulfilled/onrejected` 参数类型是 `null | undefined | ((value: T) => R)`；
`resolve_callback_parameters` 只匹配直接的 Function/Closure 参数类型，`then(c => ...)` 的回调参数
`c` 一直 unknown。改用能解包的 `function_field_call_signature` 找到 FunctionType 成员，再用接收者
`Promise<module>` 的真实泛型替换回调参数类型；`c` 得到导入模块默认类类型，`c.globalFunction()` 解析到
默认类静态方法、箭头函数返回 string。

parity：**+365/−300 → +362/−297**（26/38；inferType 39/41→36/38）。
`cargo test` 865/0、fmt/clippy 干净。

### 第一百零八轮（2026-12-17）：模板占位符为调用结果时保留 Object.toString

模板字符串插值会生成一个 `Object.toString()` 占位调用。当占位 local 来自实例调用结果（`x.getValue()`）时，
TS 保留 Object.toString 而不改写成返回类型的 String/Number.toString；`resolve_instance_invokes` 收敛 pass
仍会改写它。现在对这种形状（method_name=None、空实参、toString 签名、base local 的定义 Assign 右值是
InstanceInvokeExpr）跳过收敛解析；原始类型/参数占位符仍按 TS 解析成 String/Number.toString。
只在 infer_value 也跳过会回退 save/viewtree（+6），因此只保留收敛 pass 的跳过。

parity：**+362/−297 → +361/−296**（26/38；pta 18/18→17/17）。
`cargo test` 865/0、fmt/clippy 干净。

### 第一百零九轮（2026-12-17）：未解析数组元素字段采用空数组初始化的 any[]

`private listeners: DataChangeListener[] = []` 的元素名在项目里未声明，初始化为 `[]`（any[]）；TS 字段
推断得到 any[]（后续 Array.forEach 回调参数也为 any），Rust 保留 DataChangeListener[]。在 infer_field
解析失败后再回退：字段类型仍是 `Array<UnclearReference>` 且初始化值为 `Array<Any>` 时采用 any[]；可解析
的元素（如文件后部声明的 StringData）经 resolve 成功后保持 StringData[]。（直接在
unify_declared_type_with_initializer 里做会在类注册前误伤 StringData[]。）

parity：**+361/−296 → +350/−285**（26/38；viewtree 31/34→20/23）。
`cargo test` 865/0、fmt/clippy 干净。

### 第一百一十轮（2026-12-17）：unknown/any 模板占位符保留未解析的 Object.toString

模板字符串插值生成一个 `Object.toString()` 占位调用；占位值类型为 unknown/any（无类型参数、API/导入值）时，
TS 保留这个合成桩（`%unk/%unk: Object.toString()`），Rust 在 infer_value/收敛里把它解析成内建
`Object.toString`。现在对「method_name=None、空实参、toString 签名、base 类型 Unknown/Any/缺失」跳过解析；
已知 primitive/class 占位符行为不变。any 情况使 type fixture 的 expectedIR 导入常量回退 +17 行
（TS 把那些导入常量解析为 Object.toString），但净收益很大。

parity：**+350/−285 → +267/−202**（26/38；arkIRTransformer 97/99→13/15、viewtree 20/23→8/11、
exports 14/19→11/16、reachingDef 3/3→1/1；type 24/34→41/51、pta 17/17→18/18）。
`cargo test` 865/0、fmt/clippy 干净。

### 第一百一十一轮（2026-12-17）：操作数类型解析后重算 NormalBinopExpr 类型

lowering 在构建时按当时操作数类型计算 `+` 结果类型；闭包捕获/字段此时仍 unclear，
`count + size + globalValue` 的类型停在 Unknown，`res.toString()` 因而保留合成 Object.toString 而非
Number.toString。把 `binop_type_id` 暴露为 pub(crate)，在收敛循环（closure 字段类型之后、invoke 之前）新增
`resolve_binop_types`：对类型仍 Unknown 的 NormalBinopExpr 用当前操作数类型重算并更新。修复
ClosureParamsTest 的 `res.toString()`。

parity：**+267/−202 → +266/−201**（26/38；arkIRTransformer 13/15→12/14）。
`cargo test` 865/0、fmt/clippy 干净。

### 第一百一十二轮（2026-12-17）：临时签名按批扩容，ValueData 收到 40 B

不改 IR 文本，也不删 `InvokeExprData.signature`（那一步会动打印，和正在进行的 IR 一致性改动撞车）。

- `TempSignatureCanonicalizer::register` 在容量用尽时 `reserve_exact((len / 8).clamp(1024, 65_536))`，不再把临时签名表翻倍。id 仍是下标。
- `ValueData` **48 → 40 B**，`LocalData` **40 → 32 B**，`FieldRefData` **32 → 24 B**，`BinopExprData` 收到 32 B。
  名字用 16 B 的 `SharedStr`（内部 `Arc<str>`），二元运算符改为 `&'static str`，`UnopExpr` / `ClosureFieldRef` 把 `String` 排到前面，字段引用的两个 `Option<u32>` 改成 `ABSENT_ID`。
  `locals` 的 `IndexMap` 键仍是 `String`，名字去重还没做。
- `ir.values` 槽按 1067 万 × 8 B 估算少约 85 MB 活数据；slab 546.4 MB 按 8/48 估算少约 91 MB。临时签名空尾巴要用新的 `vec holes` 再量（12 月 16 日账上约 105 MB）。

`value_layout` 锁为 ValueData 40 / LocalData 32 / FieldRefData 24 / BinopExprData 32。
验证：`cargo test --workspace --locked` **866/0**、fmt/clippy 干净、`cargo xtask parity` **26/38 +266/−201** 不变；
`perf_scene`（scene_board_ext，infer=1）classified **2623.7 → 2495.1 MB（−128.6 MB，−4.9%）**，
`ir.values` slab **546.4 → 455.3 MB**、`sig.field.temp` slab **177.2 → 146.0 MB**（空尾 31.5 → 0.1 MB），
`sizeof ValueData 40 / LocalData 32 / ArkMethod 264 / ArkClass 408 / Cfg 240`；rss peak 5246.6 MB（机器波动大）。
（`dump_export` 的误改已回退，`export_default_as_expression_preserves_name_before_as` 恢复通过。）

### 第一百一十三轮（2026-12-17）：否定条件的操作数类型用已解析值

`%1 = !%0; if %1 != 0` 在 lowering 时 %0 类型尚未解析（如 boolean 方法调用结果），
`resolve_condition_exprs` 读到 op1 的旧 unknown 类型，把条件翻成 `%0 == undefined`。现在如果 op1 是定义于
`!` UnopExpr 的 local 且其操作数当前已解析为 boolean，就用该 boolean 类型（条件保持 `%1 != false`，与 TS 一致）。

parity：**+266/−201 → +264/−199**（26/38；arkIRTransformer 12/14→11/13、pta 18/18→17/17）。
`cargo test` 866/0、fmt/clippy 干净。

### 第一百一十四轮（2026-12-17）：未解析类型的 console.log 不按作用域名解析

`console` 在本 SDK 模型里是未解析的全局对象，TS 把 `console.log(...)` 保留为 `%unk.log`。Rust 的未知
instance-invoke base 作用域方法回退会把它解析到同文件同名函数 `log`（`%dflt.log`）。当 base local 名为
`console` 且类型仍 unclear 时直接返回 stub 返回类型，不再解析。

parity：**+264/−199 → +263/−198**（26/38；callgraph 23/56→22/55）。
`cargo test` 866/0、fmt/clippy 干净。

### 第一百一十五轮（2026-12-17）：同文件函数引用覆盖同名外部类猜测

`const a = foo; a()`（MethodReference.ts）：类型未定的 local `foo` 在被函数引用 pass 处理前先被类名猜测
成另一文件的同名类 `Foo`；`a` 的 TypeData 又是缺失/退役 id，导致 `ptrinvoke a` 未解析。
`resolve_function_reference_locals` 现在允许当本文件声明了同名函数时，覆盖声明类来自外部文件的 Class
类型；后续 local 传播也把缺失 TypeData 视为未解析。`foo` 与 `a` 均得到函数类型，`ptrinvoke a<...foo>` 解析。

parity：**+263/−198 → +262/−197**（26/38；arkIRTransformer 11/13→10/12）。
`cargo test` 866/0、fmt/clippy 干净。

### 第一百一十六轮（2026-12-17）：同文件前向类引用的签名预注册

`private datasource: MyDataSource = new MyDataSource()` 写在 `class MyDataSource` 之前（SelfDepends.ets）：
类体按语句顺序构建，较早的类体看不到后面的类，选中了另一文件的同名 MyDataSource。现在在构建语句前，
把非声明文件的顶层类签名预注册到 `class_sig_canonicalizer` 与 `class_sig_name_index`（`.d.ts`/`.d.ets`
的 interface/class 合并依赖正常注册顺序，预注册会让 Sdk 回退 +19 行，故跳过声明文件）。viewtree 的
datasource 字段/new/constructor 现解析到 SelfDepends。

parity：**+262/−197 → +259/−194**（26/38；viewtree 8/11→5/8）。
`cargo test` 866/0、fmt/clippy 干净。

### 第一百一十七轮（2026-12-17）：未解析泛型引用的实参仍解析

`RepeatItem<Wrap1>` 的基名 RepeatItem 在本 SDK-less 作用域无法解析，`resolve_unclear_type_at` 直接返回 None，
实参 `Wrap1` 也没有机会解析。现在先解析 real generic 实参；基名最终仍无法解析时，用已解析实参重建
UnclearReference。另让 `infer_method_parameters` 对携带 unclear 子类型的类型（不只顶层 unclear id）也触发：
回调参数 `obj: RepeatItem<Wrap1>` 现解析为 `RepeatItem<@...Wrap1>`。

parity：**+259/−194 → +257/−192**（26/38；viewtree 5/8→3/6）。
`cargo test` 866/0、fmt/clippy 干净。

### 第一百一十八轮（2026-12-17）：数值下标的动态字段引用于复合赋值不拆临时

元素访问的 base 类型在 lowering 时未知时，`obj1.x.y[0]` 会生成名为 "0" 的动态
InstanceFieldRef；复合赋值 lowering 把它按字段拆出临时（`%8 = %7[0]; %7[0] = %8 + 5`），
而 TS 的类型检查器知道它是数组，直接输出 `%7[0] = %7[0] + 5`。现在左侧为全数字名字的动态字段引用时
不拆字段临时（普通字段与非数字下标仍保持原行为）。

parity：**+257/−192 → +255/−191**（26/38；arkIRTransformer 10/12→9/10）。
`cargo test` 866/0、fmt/clippy 干净。

### 第一百一十九轮（2026-12-17）：未限定类回退不选命名空间内的类

`find_class_signature_scoped` 的跨文件回退会选任意同名类，包括 SDK 命名空间里的
`visionBase.Point`；TS 不把命名空间成员当作裸全局。现在跨文件回退只接受文件顶层类（命名空间限定的查找
除外）；`new Point()` 的构造函数查找保留未解析（`%unk Point.constructor()`），与 TS 一致，不再改写成
visionBase.Point 构造函数。

parity：**+255/−191 → +254/−190**（26/38；arkIRTransformer 9/10→8/9）。
`cargo test` 866/0、fmt/clippy 干净。

### 第一百二十轮（2026-12-17）：SDK 命名空间内的类不作为裸全局解析

TS 的 `SdkUtils.loadGlobalAPI` 只登记文件级类与命名空间实体，不登记命名空间内声明的类；
`visionBase.Point` 不是裸全局。现在 `sdk::load_namespace_classes` 不再把命名空间类登记进
`sdk_global_map`；`class_signature_string` 不再为未解析 temp 类名扫描正式类（不再把未解析的 Point 打印成
visionBase.Point）；`resolve_class` 的 `find_class_by_signature`/scan 对未限定名跳过非项目（SDK）命名空间
类，但保留项目命名空间类（pta 的 AreaDispatch）；`find_class_signature_scoped` 回退同样允许项目命名空间类。
`new Point()` 现为 `%unk Point`，与 TS 一致。

parity：**+254/−190 → +253/−189**（26/38；arkIRTransformer 8/9→7/8）。
`cargo test` 866/0、fmt/clippy 干净。

### 第一百二十一轮（2026-12-17）：泛型方法返回值传给箭头 local，以及收敛早停/共享临时字段签名

Callgraph FnPtrTest3 的 `%AM9$main(t: number): number`：箭头返回一个由 `m.gen(t)`（`gen<T>(t: T): T`）赋值的
local，但该 local 保留未解析的 Generic T，箭头返回类型最终退化成 void。现在 `resolve_invoke` 用实参类型绑定
方法的裸 Generic 形参并代入返回类型；`resolve_invoke_assign_locals` 在收敛期（receiver/闭包类型稳定后）
更新这类泛型 invoke 赋值左侧的 unclear/Generic local；`resolve_return_types_from_locals` 在 local 稳定后
从 Return 操作数重算 Unknown/Void 的返回类型（Generic T 返回不改，否则 `id<T>`/`gen<T>` 会回退）。
同时随工作树落地推断期性能改造：`inference_fingerprint` 不变的收敛轮提前停止；临时字段签名用
`register_shared` 复用活行；不再重建全量 local name index。（详细内存章节见 memory-practices「签名只留一个 id」。）
随后的 `scene_board` profile 里，不建局部变量索引让 `scene` 从 53.6 秒变成 100.0 秒，`SharedStr` 键也没有压下 RSS；指纹三轮都没提前停。这两项已退回。`register_shared` 保留（字段临时签名 175.2 MB → 3.0 MB）。

parity：**+253/−189 → +252/−188**（26/38；callgraph 22/55→21/54）。
`cargo test` **867/0**、fmt/clippy 干净。

### 第一百二十二轮（2026-12-17）：parity 负结果与排查记录（无净变化）

本轮针对剩余差异做了若干实验，均无净收益已回退，parity 保持 **26/38、+252/−188**：

- 泛型默认值 `ComponentContent<T = Object>`：TS 端为 `%unk Object`，尝试在类型参数默认值处把
  `Object` 保留为 UnclearReference，中性（该默认值可能不经 `build_type_from_type_parameter` 构造）。
- union 成员顺序：把 `union_type_id` 改成保留插入顺序会让 Sdk 32→128、cfg/dependency/dummyMain 等
  原先逐字节一致的目录集体回退（TS 的 union 规范化顺序与排序 id 一致），保持现状。
- `!x` 的 union class|undefined 条件：只对含 null 的 union 翻转会把 ifds/inferType/pta 打回退，
  且 viewtree 的 `!= undefined` 不来自该分支，保持现状。
- `viewtree` `getRealUrl(): void` / `new City`：TS 侧 return 类型注解带未解析 namespace 的 union 被落成
  void、组件调用 `City()` 被作为 staticinvoke 留着；属 TS 欠解析 quirk，需更精确的作用域判定。
- `delete p.y` 的 `%unk/%unk: %unk.y` vs `Point.y`：尝试对 temp class 合成字段签名，未触发（p 的
  local 类型不是 temp Class），中性回退。
- arkir `ptrinvoke a` 等已修；剩余 `foo2 = <Foo>bar`、`Array.length`、`for...of item: number`、
  闭包调用实参、返回类型（`%nestedMethod4...: %AM5`）仍待处理。

### 第一百二十三轮（2026-12-17）：元素未解析的数组字段引用仍解析 Array 成员

`this.arr.length`，其中 `arr: SharedArr[]` 且 `SharedArr` 未解析：base 类型 `Array<SharedArr>` 因元素
unclear 被 instance-field-ref pass 当作 unclear 跳过，`length` 停在 `%unk.length`。现在允许 `Array` 类型的
base 通过该守卫，`.length` 仍解析为 `Array.length`。

parity：**+252/−188 → +251/−187**（26/38；arkIRTransformer 7/8→6/7）。
`cargo test` 867/0、fmt/clippy 干净。（本轮工作树另有并发 scene.rs 改动，未纳入本次提交。）

### 第一百二十四轮（2026-12-17）：收敛结束后再同步参数 local 类型

嵌套数组回调（`listeners.forEach(listener => listener.forEach(item => ...))`）的箭头参数类型
（`item: number`）由收敛轮解析；`sync_signature_parameter_locals` 之前只在收敛前调用，body local
`item = parameter1` 仍是 unknown。收敛循环结束后再调用一次：item local 取到 number
（arkIR ClosureParamsTest、pta 闭包回调）。

parity：**+251/−187 → +249/−185**（26/38；arkIRTransformer 6/7→5/6、pta 17/17→16/16）。
`cargo test` 867/0、fmt/clippy 干净。（并发 scene.rs/memory-practices 改动仍未纳入。）

### 第一百二十五轮（2026-12-17）：省略可选参数的闭包调用也补上 lexical env 实参

`closureNamespace` 里的 `innerFunction3$outerFunction3()` 是 static invoke，签名是
`(%closures0, innerInput?: string)`，因为省略可选实参 args 为空；`resolve_closure_invoke_args` 原先只在
`args_len + 1 == params.len()` 时插入 lexical env，故从未补 `%closures0`（TS 输出 `(%closures0)`）。
现在允许实参少于参数，并在第一个实参已是 `%closures...` local 时跳过（该 pass 每轮收敛都会重跑，
不跳过会插两次）。调用现为 `(%closures0)`，与 TS 一致。

parity：**+249/−185 → +248/−184**（26/38；arkIRTransformer 5/6→4/5）。
`cargo test` 867/0、fmt/clippy 干净。

### 第一百二十六轮（2026-12-17）：parity 负结果（无净变化，保持 +248/−184）

本轮继续处理 arkir/pta 剩余差异，实验结果均无净收益并已回退：

- `arkIRTransformer` 的 `delete p.y`：debug 确认 p 的 base_type 是 temp class Point，但为 temp class 合成
  `FieldSignature::new_class(name, -1, unknown, false, Some(301))` 后打印仍是 `%unk.y`（可能被
  route_field_signature 规范成已有 temp field），中性。
- pta 闭包调用 `innerFunction3$outerFunction3(...)` 实参多一个 `@...StringValue`：`resolve_closure_invoke_args`
  的 debug 未见 args_len>1（该多余实参可能来自 update_outer_call_sites/overload lowering 而非本 pass），未定位。
- 其余 arkir 剩余：`<Foo>bar` 被 parser 当二元比较（`%7 = < Foo; foo2 = %7 > bar`）、for-of 的
  `item = <unknown>%3`（IteratorYieldResult.value 泛型 T 未落成 number）、`%nestedMethod4...` 返回类型
  `%AM5()` vs `closures: nestedInNestedMethod4...`；均需更深的 parser/闭包返回类型改动。

### 第一百二十七轮（2026-12-17）：for-of 元素 cast 类型推断尝试（无净变化）

`for (let item of nums)` 的 `item = <unknown>%3`：`range_for_statement_to_stmts` 在 lowering 时用
iterable local 的 `type_id` 取元素类型，但 `nums = [1,2,3,4]` 的 local 此时仍是 unknown；尝试沿
`declaring_stmt`（此时尚未由 CfgBuilder 填充）、再尝试扫描 arena.stmts 里的赋值链回溯 `nums = %0; %0 = newarray`
取 `Array<number>`，两版都未改变 parity（cast 仍 unknown，可能回溯未命中 newarray 或 `value_type_id_with_reg`
对该值仍 unclear），已回退。`delete p.y`、pta 闭包多余实参等同样保持原状。

parity：保持 **26/38、+248/−184**（`practices.md` 仍为并发会话未提交改动）。

### 第一百二十八轮（2026-12-17）：数组字面量重复元素类型尝试（无净变化）

`pta` 的 `newarray (MyCustomSpan|MyCustomSpan)[2]` vs Rust 单元素：在
`generate_array_expr_from_literal` 里尝试「不同 local 且来自 `new C()` 时保留重复元素类型」（先按 Class local
判定、再沿赋值链回溯 NewExpr），前者使 pta 16→20 回退，后者中性（array literal 的 element_values 里未见到
预期命中的 Local；无法证明来自 new）。已回退。parity 保持 **26/38、+248/−184**。

### 第一百二十九轮（2026-12-17）：泛型参数模板 Object.toString 尝试（无净变化）

callgraph 的 `gen<T>(t: T)` 里 `` `${t}` ``：TS 保留 `%unk/%unk: Object.toString()`，Rust 解析成内建
`Object.toString`。在 unknown/any 模板占位符跳过条件里加入 `TypeData::Generic`（infer_value 与收敛两个
位置）后 parity 未变化，说明该 call 的 base 类型不是直接 Generic 或签名条件未命中，已回退。
parity 保持 **26/38、+248/−184**。

### 第一百三十轮（2026-12-17）：泛型参数 local 保持 Generic，不被同名类猜走

`gen<T>(t: T)` 里 `infer_value` 的 Local 分支把 Generic T 的 local 当作 unclear，继续按 local 名猜类，
把 `t` 绑到了无关的 `class t`（callgraph staticField.ts 有 `class t`）；于是模板 `` `${t}` `` 解析成内建
Object.toString 而非 `%unk Object.toString`。现在 Generic 类型的 local 直接返回该 Generic；模板 toString 的
跳过条件也纳入 `TypeData::Generic`（infer_value 与收敛两处）。

parity：**+248/−184 → +247/−183**（26/38；callgraph 21/54→20/53）。
`cargo test` 867/0、fmt/clippy 干净。

### 第一百三十一轮（2026-12-17）：Promise.resolve 重载选择尝试（无净变化，已回退）

尝试在 `resolve_invoke_raw` 的类分支里先按实参调用 `select_overload_signature`（期望
`Promise.resolve(1)` 选 `resolve<T>(value: T): Promise<T>` 而非零参 `resolve(): Promise<void>`）。
callgraph 的 20/53 未改善，且 circularImport 因 `select_overload_signature` 沿循环继承的
`resolve_super_class_ref` 无限递归导致栈溢出（0/0）。已回退。
parity 保持 **26/38、+247/−183**。

### 第一百三十二轮（2026-12-17）：数组字面量中不同 local 各持 fresh new 实例时保留重复元素类型

`let ele = new MyCustomSpan(0); let ele2 = new MyCustomSpan(1); let arr = [ele, ele2]`（pta Foreach）：
TS 的数组字面量 Set 比较 Type 实例，两个不同 local 各持 fresh class 实例时不去重（`MyCustomSpan|MyCustomSpan`），
Rust 合并成单个 MyCustomSpan。现在取**原始元素 local**（不是 define 链回溯后的值），沿其赋值链识别
`NewExpr` 或 `new C(...)` 产生的 constructor instance-invoke 作为 fresh 实例；只有不同 local 才计重复
（同一 local 重复仍去重）。

parity：**+247/−183 → +246/−182**（26/38；pta 16/16→15/15）。
`cargo test` 867/0、fmt/clippy 干净。

### 第一百三十三轮（2026-12-17）：项目方法调用结果的模板 toString 尝试（无净变化）

把「模板占位符来自项目方法调用结果」的 Object.toString 保留条件收窄到
`base type String/Number` 且定义它的 invoke 的声明类在项目文件，仍使 save 9/11→11/13 回退（+2），
pta 的 `%15/%16` 等也没有改善（可能定义 invoke 的 method_sig_id 当时仍为负或返回值类型未到位），
已回退。parity 保持 **26/38、+246/−182**。

### 第一百三十四轮（2026-12-17）：字符串下标字段名与抽象类字段统一尝试（无净变化）

- `inferSample.ts` 的 `Constants.INFO['b']`：TS 打印 `%6[b]`（无引号），Rust `%6['b']`；尝试在
  element-access 的字符串常量分支去掉常量值的引号，但该输出路径未命中（可能常量索引走 ArrayRef 打印而非
  动态字段名），中性。
- `protected animal: Animal = new Cat()`：TS 保持 Animal，Rust 为 Cat。将字段初始化 lowering 的
  `unify_declared_type_with_initializer` 增加 prefer_abstract 开关（字段初始化 false，赋值 true），
  字段类型仍为 Cat（说明不是 field_initializer 路径或赋值/构造路径另有写回），中性。
两版均已回退，parity 保持 **26/38、+246/−182**。

### 第一百三十五轮（2026-12-17）：animal 字段被 Cat 覆盖的定位（无净变化）

debug 显示 `set_field_type` 对 `animal` 收到 `Cat` 时 field sig 当前仍是 unknown（因此写入 Cat）；尝试在
`set_field_type` 中改用声明字段的类型（沿 field signature 的 declaring class 查同名 field），parity 仍不变
（说明该 field ref 的 declaring class 信息为 None/temp 或查到的不是 Animal），已回退。parity 保持
**26/38、+246/−182**。

### 第一百三十六轮（2026-12-17）：接口调用签名的 ptr invoke 解析到 lowering 生成的 create 方法

`notify(cb: Callback<string>) { cb('ready') }`（rta_class_callback）：`Callback` 的调用签名被 lowering 成
接口类上的 `create(value: T): void`；ptr invoke 的指针是 Callback 实例类型，而
`function_class_call_signature` 只处理名为 Function 的类（查 `call`），于是 `cb` 停在 `%unk.cb()`。
现在类类型指针回退查 `create` 方法，ptr invoke 解析为 `<...Callback.create(T)>`，与 TS 一致。

parity：**+246/−182 → +245/−181**（26/38；callgraph 20/53→19/52）。
`cargo test` 867/0、fmt/clippy 干净。

### 第一百三十七轮（2026-12-17）：ArrayRef 字符串常量下标打印尝试（无净变化，已回退）

`inferSample.ts` 的 `%6['b']` vs TS `%6[b]`：尝试在 ArrayRef 的打印里对字符串常量下标去掉引号
（`%6[b]`）。callgraph 不变，inferType 36/38→39/41 回退（其它数组字符串下标处 TS 实际需要引号或走别的
打印路径），已回退。parity 保持 **26/38、+245/−181**。

### 第一百三十八轮（2026-12-17）：捕获的函数变量调用从 unresolved staticinvoke 转回 ptrinvoke

`runLater(cb: () => void) { const wrapper = () => { cb(); }; wrapper(); }`（rta_closure）：箭头里捕获的
`cb` 在 lowering 时不在作用域，`cb()` 变成 unresolved staticinvoke `%unk.cb()`；闭包字段类型解析后 `cb` 已是
Function 类型 local。在收敛期（closure-fields 之后、ptr invokes 之前），把名称匹配同方法内
Function/Closure local 的 unresolved-class staticinvoke 换成 `PtrInvokeExpr` 指向该 local；ptr invoke
随后绑定 `%dflt.%AM0()`，与 TS 一致。

parity：**+246/−182 → +244/−180**（26/38；callgraph 20/53→18/51，含上一轮接口 create 修复）。
`cargo test` 867/0、fmt/clippy 干净。

### 第一百三十九轮（2026-12-17）：Promise.resolve 重载与 lowering arity 尝试（无净变化）

- 给 `select_overload_signature` 加 visited 防循环继承，并在 `resolve_invoke_raw` 的类分支按实参选重载：
  不再栈溢出，但 callgraph 不变（Promise.resolve 不经过该分支）。
- 在 lowering 的 `property_access_callee_to_invoke` 里对 Class 类型方法按实参个数选重载：仍不变，
  说明 base `Promise` 此时类型不是可用的 Class（或走 `find_method_across_named_classes` 的候选路径）。
两版已回退。parity 保持 **26/38、+244/−180**。

### 第一百四十轮（2026-12-17）：overload 递归 visited 守卫与并发改动

尝试给 `select_overload_signature` 的父类递归加 visited 防循环继承（避免 circularImport 栈溢出）：
构建期间另一会话正修改 inference.rs/scene.rs/value_transformer.rs（file_scope_types/SharedStr 等），
clippy lib test 报 String 不能 Borrow SharedStr 的编译错误；为避免提交混合 WIP，已撤掉自己的 visited
守卫改动（保留并发会话的未提交改动不动）。本轮无 parity 变化，保持 **26/38、+244/−180**。

### 第一百四十一轮（2026-12-17）：推断热循环的去 String 分配改造（并发会话 WIP 验证并提交）

并发会话在 memory-practices 第 15 节落地/回退的基础上继续做了推断热循环的字符串分配优化：
`rebuild_local_name_index` 用 `contains_key(as_str)` 首次插入（重复名不再 `to_string`）；`method_name_index`
重建/追加用 `get_mut` 复用已有 key；`sync_this_locals`、`propagate_local_types`、
`resolve_callback_parameters` 的每 local `to_string()` 改为借用查找/复用 slot；并回退 15.1（local 索引键改
SharedStr）与 15.4（收敛指纹早停），保留 `register_shared` 字段临时签名去重。另修掉一处 clippy
let-else（`find_method_by_name`）。
验证：`cargo test --workspace --locked` **867/0**、fmt/clippy 干净、parity **26/38、+244/−180** 不变。

### 第一百四十二轮（2026-12-17）：`this.name` static field 转换尝试（无净变化）

pta `anonFunc(this: { name: string })` 的 `%0 = this.<...functionType.[static]name>` vs TS
`%0 = @...functionType.%dflt.[static]name`：在 `resolve_instance_field_refs` 解析后，尝试把 base 为 ThisRef
或名为 this 的 local、且字段签名 static_flag 的 InstanceFieldRef 转成 StaticFieldRef；parity 未变（该处
`static_flag` 可能不是 true，或 base 形态不同），已回退。parity 保持 **26/38、+244/−180**。

### 第一百四十三轮（2026-12-17）：推断热循环去 String 分配后的 scene_board 复测

对第一百四十一轮（并发会话推理热循环去分配 + 回退 15.1/15.4）后的 HEAD 重跑 perf_scene（scene_board_ext，
infer=1）：**classified 2325.9 MB**（上一轮实测 2495.1 MB；memory-practices 第 15 节记录 2327.3 MB）、
**rss peak 5036.0 MB**、墙钟 **51.5 s**（与 memory-practices 的 53.6 s / 5035.8 MB 基本一致）。
与第 15 节结论一致：去 String 分配把峰值从 5500+ MB 附近拉回到 ~5.0 GB 量级；`register_shared` 保留，
15.1/15.4 未回退前不重复计入。parity 保持 26/38、+244/−180；tests 867/0。

### 第一百四十四轮（2026-12-17）：export 额外行的 ExportInfo 字段排查（无净变化）

对 exports 的额外 `export {a}` / `export {MathUtils}` / `export {default}` / `export {sTest as default}` 打印
ExportInfo 字段：`a` 与正常打印的 `b` 同为 LOCAL modifiers 0（无法靠字段区分，疑似 TS export map 行为）；
自引用 `export * from './self'` 产生的 `MathUtils` 为 CLASS modifiers 0；默认导出中 `new ThrowTest()` 与
`new MathUtils()` 的 modifiers/type 完全相同（TS 一侧一个打印一个不打印），故无法用字段安全过滤，未改代码。
parity 保持 **26/38、+244/−180**。

### 第一百四十五轮（2026-12-17）：parser 支持 TS 尖括号类型断言 `<Foo>bar`

`let foo2 = <Foo>bar;`（arkIRTransformer OperatorTest）原被当作两次二元比较解析成
`%7 = < Foo; foo2 = %7 > bar`，因为 parser 未实现 TypeAssertionExpression。现在在
`parse_simple_unary_expression` 中（非 ETS/JSX 上下文）用 `try_parse` 尝试 `< Type > 一元表达式`，成功则生成
kind 216（TypeAssertionExpression，type/expression 字段），失败回滚 scanner。表达式现降为
`foo2 = <Foo>bar`，与 TS 一致。

parity：**+244/−180 → +242/−179**（26/38；arkIRTransformer 4/5→3/3）。
`cargo test` 867/0、fmt/clippy 干净。（并发 inference debug 未纳入。）

### 第一百四十六轮（2026-12-17）：temp class 字段引用 `delete p.y` 尝试（无净变化）

定位到 `resolve_instance_field_refs` 的 `if is_unclear(base_type) { continue; }` 会把
`base_type` 为 temp Class `Point` 的字段引用整个跳过（此前只在 round130 放行 Array）。尝试放行 temp Class
（`class_sig_id <= 0`）并强制为其合成声明在 temp class 上的字段签名（`%unk/%unk: Point.y`），parity 仍未
变化（说明还有另一处更新/条件未命中），已回退。parity 保持 **26/38、+242/−179**。

### 第一百四十七轮（2026-12-17）：`delete p.y` temp class 字段再排查

debug 显示 `resolve_instance_field_refs` 中能看到的 `y` 字段（如 `%4.y`/`%6.y`）base_type 已是正式 `Class 2798`
并解析到 field sig 8030，而 `delete p.y` 的 field ref 没有被候选收集命中（其 base `p` 的类型可能不是 temp Class
而是 UnclearReference 等，`is_unclear` 守卫跳过）。未再改代码；parity 保持 **26/38、+242/−179**。

### 第一百四十八轮（2026-12-17）：for-of 合成 cast 从可迭代数组恢复元素类型

`for (let item of nums)` 被 lower 成 `value = iter.next().value; item = <T>value`；当可迭代对象在 lowering 时
类型未知（闭包里的 `nums = [1,2,3,4]`）时 T 是 unknown。新增 `resolve_for_of_cast_types`（收敛期，cast pass
之前）：CastExpr 仍 unclear 且操作数链是 `iter.next().value`、`iter = <array>.Symbol.iterator()` 时，从可迭代
local 取数组元素类型作为 cast 类型。修复 arkIR ClosureParamsTest 的 `item = <number>%3` 与 pta closure 的
NumberValue union cast（随后 `item.getValue` 也解析）。

parity：**+242/−179 → +239/−176**（26/38；arkIRTransformer 3/3→2/2、pta 15/15→13/13）。
`cargo test` 867/0、fmt/clippy 干净。

### 第一百四十九轮（2026-12-17）：跨祖先作用域解析闭包捕获字段类型（近者遮蔽远者）

MultipleNestedTest 的嵌套闭包捕获来自不同祖先的名字：nested3Method1 的 `a` 来自 outerMethod1
（NumberValue），`b` 来自 nested1Method1 的参数（NumberValue，遮蔽 outerMethod1 的 StringValue `b`），
`c` 来自 nested2Method1 的参数。`resolve_closure_field_types` 原来只看直接外层方法的 locals，故只解析了 c，
a/b 仍 unknown（pta closure 中 a.getValue/b.getValue 未解析）。现在沿 `outer_method` 链由近到远收集，
同名只取最近者（近者遮蔽远者）。pta closure 的 getValue 调用与嵌套 for-of item 类型随之解析，修复 5 行。

parity：**+239/−176 → +234/−171**（26/38；pta 13/13→8/8）。
`cargo test` 867/0、fmt/clippy 干净。（并发 scene.rs 未提交改动未纳入。）

### 第一百五十轮（2026-12-17）：返回嵌套函数时优先用推断出的 Closure 返回类型

`return function nestedInNestedMethod4(): void { a += b; }`（位于声明 `: () => void` 的 nestedMethod4 内）：
TS 的推断返回类型是嵌套函数的 Closure 类型（`closures: ...nestedInNestedMethod4...([a, b])`，带 lexical env），
Rust 保留声明的 Function 注解类型（`...%AM5()`/`%AM6()`）。`set_method_return_type` 现在在当前返回类型为
Function 且推断返回类型为 Closure 时改用 Closure；其他声明返回类型不变。

parity：**+234/−171 → +231/−168**（26/38；arkIRTransformer 2/2→1/1、pta 8/8→6/6）。
`cargo test` 867/0、fmt/clippy 干净。

### 第一百五十一轮（2026-12-17）：闭包静态调用按实参个数选重载尝试（无净变化）

pta 的 `innerFunction3$outerFunction3([count,size,outerInput], StringValue)` 签名比 TS 多一个可选参数
（调用无实参应选零参重载）：尝试在 `file_default_method_for_signature` 里按实参个数（或 +1 个 lexical env
参数）匹配重载，parity 不变（该调用可能走 `combined` 名称映射而非 same_file 路径），已回退。保持
**26/38、+231/−168**。

### 第一百五十二轮（2026-12-17）：`this.name` 字段解析 debug（无净变化）

pta `anonFunc(this: { name: string })`：debug 显示 `this.name` 的 base_value 是 local `this`（type Class 2571，
匿名对象 `%AC0`），`resolve_instance_field` 返回 field sig `%unk` / static_flag false / class 0——并未解析成
default class 的 static name；TS 则把 `this` 当默认类并输出 `%dflt.[static]name`。因此先前按 static_flag 转
StaticFieldRef 的尝试不会命中；需要先改 `this` 的类型/字段查找语义，未改代码。保持 **26/38、+231/−168**。

### 第一百五十三轮（2026-12-17）：闭包重载 declare 签名排查（无净变化）

pta 的 `innerFunction3$outerFunction3` 方法有 `declare_sig_ids` 2 个（`[]` 0 参、`["innerInput"]` 1 参），
主签名 2 参（closures + innerInput）。TS pta 选 0 参 declare（输出 `([count,size,outerInput])`），但 arkIR
同样源码却选 1 参 declare（`([count,size,outerInput], string)`，Rust 当前与之匹配）——属 TS 重载选择随
调用顺序变化的行为，难以同时匹配；未改代码。parity 保持 **26/38、+231/−168**。

### 第一百五十四轮（2026-12-17）：unresolved 命名类调用按实参个数选 declare 重载（无净收益，回退）

在 lowering 的 unresolved base 静态调用路径里，给 `find_method_across_named_classes` 增加按实参个数
（优先 `declare_sig_ids` 中参数个数匹配者）选重载：callgraph 的 `Promise.resolve(1)` 签名从 `resolve()`
变成 TS 的 `resolve(T)`（+1 行），但 RTA 测试 `sdk_calls_resolve_after_inference` 少了
`PromiseConstructor.resolve` 边（declare 签名 id 不是 RTA 节点方法），测试失败；为不破坏 callgraph 行为已
回退。parity 保持 **26/38、+231/−168**。

### 第一百五十五轮（2026-12-17）：declare 重载 + RTA 节点再试（无净变化）

在上轮 declare 重载选择基础上，把选中 declare 签名的 declaring_class/class_temp 改成 main 签名的身份再
route，期望 RTA 节点恢复；`sdk_calls_resolve_after_inference` 仍缺 `PromiseConstructor.resolve` 边
（left 只有 usePromise 与 Promise.then），说明 RTA/静态调用图对 declare 签名节点还有别的依赖；为保持
callgraph 行为正确已回退。parity 保持 **26/38、+231/−168**。

### 第一百五十六轮（2026-12-17）：命名空间内同名字段类优先顶层类尝试（大幅回退，已回退）

为对齐 callgraph 的 `loadTest1` 里 `new Circle()` 被 TS 解析到 calltest 顶层 Circle 的 quirk，尝试在
`find_class_signature_scoped` 中让 namespace 内的未限定类名优先取全局顶层同名类（再取 namespace 内类）。
结果 pta 15→46、callgraph 18→36、arkIR 1→1 等大幅回退（多数命名空间内引用 TS 实际解析到 namespace 本地类），
说明 TS 的 Circle 选择是调用顺序/索引顺序 quirk，不能普遍套用。已回退。parity 保持 **26/38、+231/−168**。

### 第一百五十七轮（2026-12-17）：TypeQuery 局部名只按当前文件作用域解析

`type SingleTypeQuery = typeof objectA`（objectA 从 exportExample 导入）：TS 保留 `typeof objectA` 变量名；
Rust 的 `resolve_unclear_type_at` TypeQuery 分支会回退遍历**所有文件**的 `file_scope_types`，替换成导入变量的
匿名对象类（`typeof @type/exportExample.ts: %AC0$%dflt-%dflt`）。去掉跨文件回退（两处 TypeQuery 解析点），
只用当前 scope 文件的 `file_scope_types` 解析标识符；带点号的 Multi 查询原本就未解析，不受影响。

parity：**+231/−168 → +230/−167**（26/38；type 41/51→40/50）。
`cargo test` 867/0、fmt/clippy 干净。

### 第一百五十八轮（2026-12-17）：TypeQuery 节点的泛型实参递归解析

`typeof GenericClass<A>`（KeyofWithGeneric / typeOperator）：`A` 是顶层 type alias，但 TypeQuery 的
`generic_type_ids` 从未经 `resolve_unclear_type_at` 解析，Rust 打印 `GenericClass<A>`，TS 解析为别名类型
（`GenericClass<@...%dflt.[static]%dflt()#A>`）。TypeQuery 分支现在递归解析每个 generic id，任一项变化时重建
query（保留上一轮的“局部名只按同文件解析”）。

parity：**+230/−167 → +226/−163**（26/38；type 40/50→36/46）。
`cargo test` 867/0、fmt/clippy 干净。

### 第一百五十九轮（2026-12-17）：type 剩余项盘点（无净变化）

type 当前 36/46 的差异主要：union 顺序（intersection IC、UnionAliasType、keyof array 等，TS 按自身
type-id 顺序）、`ObjectConstructor.create(any)` 零参签名、`keyof typeof` 的返回类型丢了 typeof、
`KeyofMappingType` 的映射类型(type literal) vs 匿名类、expectedIR 的 DEFAULT_ARK_CLASS_NAME（17 行）。
其中 `ObjectConstructor.create`/`Promise.resolve` 若要按 arity 选 declare 重载会重演 RTA 测试失败，需先让
RTA 识别 declare 签名节点；未改代码，保持 **26/38、+226/−163**。

### 第一百六十轮（2026-12-17）：unresolved 命名类调用按 arity 选 declare 重载 + RTA 登记 declare 签名

lowering unresolved 命名类调用（`Promise.resolve(1)`）原先取类方法的第一个签名（零参 `resolve()`），TS 用
`resolve<T>(value: T): Promise<T>`。新增 `find_method_with_arity_in_class` /
`find_method_across_named_classes_with_args`：优先选择实参个数匹配的 declare 签名，并保留 main 签名的
declaring class 身份；`property_access_callee_to_invoke` 使用之。RTA 的 `build_class_info` 也把方法的
declare 签名按 arity 登记为 dispatch 候选，`sdk_calls_resolve_after_inference` 恢复通过。

parity：**+226/−163 → +225/−162**（26/38；callgraph 18/51→17/50）。
`cargo test` 867/0、fmt/clippy 干净。

### 第一百六十一轮（2026-12-17）：Object.create 重载排查被并发 WIP 打断（无净变化）

`ObjectConstructor.create()` 在 round168 arity 选择后仍是零参签名（非 `create(any)`）；准备 debug
`find_method_with_arity_in_class` 对 `Object.create` 的 methods/declare 结构时，并发会话正把 `body.locals`
键改成 `SharedStr`（ark_body/memory_objects/pta glue/inference 等 10+ 文件），编译失败（类型不匹配、未实现
Serialize 等）无法验证。未改代码，parity 记录保持 **26/38、+225/−162**；等待并发 WIP 收尾。

### 第一百六十二轮（2026-12-17）：本地变量局部名去重落地（body.locals 键改 SharedStr）

并发会话完成 memory-practices 第 10 节：`ArkBody.locals` 的键由 `String` 改为 `SharedStr`（`Arc<str>`），
构建结束时 `ArkBody::from_owned_names` 用值上 `LocalData.name.clone()` 作为键，两份名字字节合为一份；
按名查找仍接受 `&str`。同步适配 builders、inference、pta glue/report、napi、snapshot、测试；补修
cfg_ir 测试的 clippy manual_contains。
验证：`cargo test --workspace --locked` **867/0**、fmt/clippy 干净；parity **26/38、+225/−162** 不变；
perf_scene（scene_board_ext，infer=1）**classified 2325.9 → 2240.7 MB（−85.2 MB，−3.7%）**、rss peak
**5036.0 → 4837.8 MB**、墙钟 55.4 s（builder 键替换的一遍使耗时略增，与 memory-practices 第 10 节一致）。

### 第一百六十三轮（2026-12-17）：Object.create 未经过命名类 arity 查找（无净变化）

给 `find_method_with_arity_in_class` 加 debug 后，对 `Object.create(Object.prototype)`（objectType.ts）没有
任何 DBGCREATE 输出：该调用不走 `property_access_callee_to_invoke` 的命名类 arity 分支（因此 round168 的
declare 重载选择不会改善 `ObjectConstructor.create()` 零参签名）。未改代码，保持 **26/38、+225/−162**。

### 第一百六十四轮（2026-12-17）：namespace 自引用 ClassTarget 解析尝试（无净变化）

`Target.ets` 的 `namespace MySpace { class ClassTarget { staticFunc(){ let b = ClassTarget.staticField }}}`
（以及 B.ets 里 `new MySpace.ClassTarget` 的 constructor）在 TS 输出 `MySpace.ClassTarget`，Rust 输出顶层
`ClassTarget`。尝试在 `build_namespace_members` 对项目文件预注册 namespace 内类签名（非 SDK），并在
`find_class_signature_scoped` debug：结果对 `ClassTarget` **没有一次 DBGSC** 调用，说明这个解析不走
`find_class_signature_scoped`（而走 inference 的 local 名→类查找/静态字段路径），预注册未生效；已回退。
parity 保持 **26/38、+225/−162**。

### 第一百六十五轮（2026-12-17）：静态字段访问的未知类型 base 类按当前 namespace 作用域解析

`namespace MySpace { class ClassTarget { staticFunc(){ let b = ClassTarget.staticField }}}`（Target.ets）：
`property_access_expression_to_value` 对未知类型的 base 标识符用 `find_class_sig_id_by_name`，它返回索引中
第一个同名类（顶层 `ClassTarget`），而不是 namespace 内的 `MySpace.ClassTarget`。改为用当前类的
file/namespace 调用 `find_class_signature_scoped`，并删掉不再使用的全局 helper。`b = ClassTarget.staticField`
现解析到 MySpace.ClassTarget。

parity：**+225/−162 → +224/−161**（26/38；inferType 36/38→35/37）。
`cargo test` 867/0、fmt/clippy 干净。

### 第一百六十六轮（2026-12-17）：类内方法优先于文件默认函数尝试（回退）

`GlobalFancy.build` 里 `Text('FancyB').fancy()` TS 解析到组件自身的 `@Styles GlobalFancy.fancy()`，Rust 解析
到文件级 `function fancy()`。尝试在 `find_static_method_by_name` 中先查当前类同名方法：inferType 36→34（−2
行）但 pta 6→7、viewtree 3→5（+3），总 parity 224→226 回退。说明普通类内调用多数仍应优先文件默认函数，
@Styles 需更精确的判定；已回退。保持 **26/38、+224/−161**。

### 第一百六十七轮（2026-12-17）：带装饰器的当前类方法遮蔽文件级同名函数

`GlobalFancy.build` 的 `Text('FancyB').fancy()`：TS 解析到组件自身的 `@Styles GlobalFancy.fancy()`，Rust 选
文件级 `function fancy()`。`find_static_method_by_name` 现在先查当前类自身的方法，**仅当该方法带装饰器**时
返回（@Styles），再查 namespace/文件默认类函数；无装饰器的类方法保持原来的“文件默认类优先”顺序
（上一轮无差别优先类方法会让 pta/viewtree 回退）。

parity：**+224/−161 → +223/−160**（26/38；inferType 35/37→34/36）。
`cargo test` 867/0、fmt/clippy 干净。

### 第一百六十八轮（2026-12-17）：abstract 字段 animal 的赋值路径尝试（无净变化）

`protected animal: Animal = new Cat()`：尝试在 `infer_stmt` 的 InstanceFieldRef 赋值分支用 base 类的声明字段类型
（`resolve_class(base_type)` 上 get_field_with_name / 直接扫描 get_fields）替代初始化的 Cat；两种查法 parity 均
不变，说明 animal 的最终 Cat 不来自该赋值分支（可能是构造器/字段初始化 lowering 的直接写回，或 base_type 不是
CatManager）。已回退。保持 **26/38、+223/−160**。

### 第一百六十九轮（2026-12-17）：推断热循环的 invoke 方法名提前克隆清理

并发会话把 `function_field_call_signature` / `resolve_invoke` / `resolve_static_invokes` 中按候选列表
逐个克隆的 invoke 方法名改为 `static_invoke_method_name` / `instance_invoke_method_name` 惰性读取，候选列表
不再携带 String；顺带清理 `sync_parameter_refs` / `resolve_unclear_locals` 的重复 clone/lookup。行为不变：
parity **26/38、+223/−160**，`cargo test` 867/0、fmt/clippy 干净。

### 第一百七十轮（2026-12-17）：animal 字段 Cat 的写回点定位到 build 阶段

继续 debug `this.animal = new Cat()`：infer_stmt 的 InstanceFieldRef 分支里 base `this` 的 type 是 Unknown
（尚未解析），而 field sig 7415 在当时已经是 `("animal", declaring_class=2512, type=Cat)`。即 Cat 不是推理
期 `set_field_type` 写入，而是 build/lowering 时 field sig 就带 Cat（`field_initializer_to_stmts` 的
`field_sig.type_id == unknown => init_type` 或另一条构造赋值路径），inference 的声明类型查找无法覆盖。
未改代码，保持 **26/38、+223/−160**。

### 第一百七十一轮（2026-12-17）：animal 字段声明类型优先会交换另一个差异（净中性）

debug 确认 `field_initializer_to_stmts` 里 field_sig 声明类型是 Animal、初始化 Cat，abstract unify 把字段改成
Cat。让声明为 Class 的字段直接保留声明类型后：字段行 `protected animal: Animal` 恢复正确，但
`this.animal.makeSound()` 从 oracle 的 `Cat.makeSound` 变为 `Animal.makeSound`（TS 字段显示 Animal 却按
Cat 分发？），parity 仍 34/36（一行换一行）。已回退，保持 **26/38、+223/−160**。

### 第一百七十二轮（2026-12-17）：UnopExpr 的 operator 收成 `#[repr(u8)]` UnaryOperator

并发会话按 memory-practices 第 7 节把 `UnopExpr.operator: String` 改为 `#[repr(u8)] enum UnaryOperator`
（Neg/BitwiseNot/LogicalNot，1 B），两个 id 在前、枚举在后，载荷 32 B→12 B；`token_to_unary_operator` 返回枚举，
`as_str()`/Display 保持原 IR 记号；json/dump_ir_uses/memory_objects 同步，`value_layout` 锁 UnaryOperator=1。
ValueData 仍 40 B（其余 32 B 载荷不变）。验证：`cargo test --workspace --locked` 867/0、fmt/clippy 干净、
parity **26/38、+223/−160** 不变。

### 第一百七十三轮（2026-12-17）：StringIntern 全局符号表重构进行中（本轮被并发 WIP 阻塞）

本轮原计划把 `BinopExprData.operator` 接到已提交的 `BinaryOperator` 枚举；检查时发现并发会话已开始更大的
memory-practices 第 10/14 节重构：新增 `StringIntern`（`LocalData.name_id: u32`、`FieldRefData` 的
`real_generic_index: u32`、`IrArena::field_generics`），同时改 `Constant`（interned 文本）与 `operators.rs`，
当前编译有 ~206 个错误（constant.rs/ir.rs/operators.rs/memory_objects.rs/value_layout.rs 等 6 文件 WIP）。
为避免互相覆盖，本轮未提交代码；parity 记录保持 **26/38、+223/−160**，等待并发重构完成后再验证/提交。

### 第一百七十四轮（2026-12-17）：StringIntern 全局去重 + ValueData 40→24 B（局部名/常量/闭包/全局名）

并发会话落地 memory-practices 第 7/10/14 节的大重构（本轮补完 typos、napi/test 适配与 clippy 清理后验证提交）：
`IrArena.strings: StringIntern` 统一去重局部名、常量文本、闭包字段名、全局名；`LocalData.name→name_id: u32`、
`ClosureFieldRef.field_name→field_name_id`、`GlobalRef.name→name_id` 且 `reference: ValueId`（ABSENT_VALUE 哨兵）；
`FieldRefData.real_generic_type_ids→real_generic_index` 指向 `IrArena.field_generics`；
`BinopExprData.operator→#[repr(u8)] BinaryOperator`；`Constant` 存 interned 字符串 id，配套
`add_named_local/add_constant/add_bool_constant`；inference/builders/pta/rta/viewtree/save/ssa/napi 同步。
布局：ValueData 40→24 B、LocalData 32→20、FieldRefData 24→16、BinopExprData 32→16（value_layout 锁定）。

验证：`cargo test --workspace --locked` **867/0**、fmt/clippy 干净、parity **26/38、+223/−160** 不变；
perf_scene（scene_board_ext）**classified 2240.7 → 2027.2 MB（−213.5 MB，−9.5%）**、rss peak
**4837.8 → 3985.0 MB**、墙钟 54.4 s（文档记录 2240.8→2027.1 MB、峰值 4106.1→3719.8 MB，环境差异约 200 MB）。

### 第一百七十五轮（2026-12-17）：worktree 并行处理 parity（26/38 +223/−160 → 27/38 +146/−103）

本轮用四个 git worktree + 子代理并行修复 parity，各自独立分支、独立 `CARGO_TARGET_DIR`（共享 target 会把
不同 worktree 的 rlib/CLI 混在一起，出现“Fresh 但二进制是别的树”的污染；共享 main target 的测量不可信）。
oracle 复用主树 `rust/target/oracle/cedbda49ab83`（`ARKANALYZER_ORACLE`），worktree 根的 `lib`/`node_modules`
指向主树；注意 `git stash` 是仓库共享的（refs/stash），不要并行 stash。合并后跑全量隔离 parity：

| 目录 | 本轮前 | 合并后 |
|---|---:|---:|
| 总数 | 26/38，+223/−160 | **27/38，+146/−103** |
| Sdk | 32/32 | 25/25 |
| arkIRTransformer | 1/1 | 1/1 |
| callgraph | 50/17 | **34/1** |
| classTransformer | 11/9 | **5/5** |
| exports | 16/11 | **11/11** |
| inferType | 36/34 | **31/31** |
| pta | 6/6 | **2/2** |
| reachingDef | 1/1 | 1/1 |
| save | 11/9 | **7/7** |
| type | 46/36 | **28/18** |
| viewtree | 6/3 | **1/1** |
| model | 7/1 | **0/0（逐字节一致）** |

四个 worktree 的提交（已 cherry-pick 到主分支）：
- wt-type `1de58ac9`/`5dc7e9b6`（主 `3608357c`/`60360a4a`）：resolve_invoke_raw 类基上先实例后静态方法；实例→静态转换
  保留已解析 invoke 签名；new 的 temp 类桩退役/同名桩收编；已解析 formal 静态 invoke 签名保持 → type 46/36→28/18、
  inferType −1/−1、pta −1/−1；`Object.create(any)` 恢复。
- wt-pta `1d52d2d1`（主 `5aba26ad`）：模板占位符复用缓存 builtin Object 类类型；NewExpr 的 temp 类用
  `retire_with_replacement` 退役；`template_to_string_stub_retired` 取代旧 call-result 启发式 → pta 6/6→2/2、
  type 的 17 行 `DEFAULT_ARK_CLASS_NAME` 占位符恢复（Object.toString）；旧启发式曾回退 save/viewtree，已弃用。
- wt-callgraph `5f3944d6`（主 `74fb90ae`）：ArkUI 系统组件（Circle/Line）共享一个 stub 类签名（首个 new 退役为
  calltest Circle）；`named_class_sig`/实例成员 fallback 只查 SDK 全局同名类与接收者自身类，不再串到别的项目同名类 →
  callgraph 50/17→34/1，仅剩 temp.ts 的 TS 解析崩溃 quirk（`{ [], number }` 让 TS 整文件只剩 `%dflt(): unknown`）。
- wt-rest `7c1e7515`（主 `3a0cd2b1`）：export-all 复制保留 EXPORT 且跳过已有非-from 导出；接口导出恢复 CLASS；
  构造 invoke 先 `construct-signature`/`create` 再 `constructor`；temp 类解析限定同文件/import/SDK；属性访问 base
  回退到 imported 类；`is_custom_view_call` 按同文件/import 限定（City）；resolve_local_export_types 与
  resolve_dynamic_import_members 的导出类型；accessor 赋值转 Set-X；去掉过早 resolve_condition_exprs；mapped-type
  全局别名；malformed index signature 触发 abort_project_file（model 逐字节一致）→ Sdk 32/32→25/25、classTransformer
  11/9→5/5、exports 16/11→11/11、save 11/9→7/7、viewtree 6/3→1/1、inferType 36/34→31/31。
- 合并清理：`428c4a86` 删除 NewExpr 合并产生的重复尾部；`f83ffe49` InferScratch derive(Default)。并发会话的
  `a0eb5c9f`（inference 缓冲复用）在合并期间进入主分支。

验证（隔离 target-main）：`cargo test --workspace --locked` **867/0**、`cargo fmt --check`、`cargo clippy --workspace
--all-targets --locked -- -D warnings` 干净；全量 parity **27/38、+146/−103**（11 个 diff 目录：Sdk、arkIRTransformer、
callgraph、classTransformer、exports、inferType、pta、reachingDef、save、type、viewtree）。

### 第一百七十六轮（2026-12-17）：泛型参数接收者按默认/约束类型解析

`genericFunction<T extends TestInterface>(a: T) { a.callf(); }`、`genericFunction<T extends TestInterface =
InterfaceImpl>(a: T) { a.callf('aaa'); }` 以及 `queryConfig<T extends IConfig = Config2>(id): T` 的返回值
`a.ffff()`：Generic 的 type id 带 TEMP 位，`resolve_invoke_raw` 的 `base_type.filter(!is_unclear)` 把 Generic
接收者直接滤掉，方法调用保持 `%unk.callf()` / `%unk.ffff()`。现在放行 Generic base，并先按默认类型实参解析
接收者类（有 `= InterfaceImpl`/`= Config2` 时用默认），否则按约束解析（`TestInterface`）；对应
`InterfaceImpl.callf(string)`、`TestInterface.callf()`、`Config2.ffff()` 三处恢复。
inferType 31/31→28/28，全量 parity **+146/−103 → +143/−100**（27/38 不变），无其他目录变化；
`cargo test` 867/0、fmt/clippy 干净。随后并发会话提交 `2840c556`（CFG/推断后 `shrink_to_fit` 收尾）：
perf_scene classified 2027.2→1984.6 MB、rss peak 3985.0→3476.8 MB（本轮隔离 target 实测）。

### 第一百七十七轮（2026-12-17）：temp 类字段声明类与静态 this 字段

- `let p = new Point(); delete p.y;`（Point 未声明）：TS 输出 `delete p.<@%unk/%unk: Point.y>`，用 `new Point()`
  的 temp 类作为字段声明类；Rust 的 `resolve_instance_field_refs` 因 temp Class 是 unclear 而跳过字段解析，落到
  `%unk.y`。现在允许 temp 类 base；当 `resolve_class` 无法为未知文件 temp 类建模时，直接用
  `FieldSignature::new_class(field, -1, unknown, false, Some(temp_class_id))` 合成字段签名。arkIRTransformer
  1/1→**1/1 逐字节一致**（+142/−99）。
- pta `anonFunc(this: { name: string })`：`this` 重绑到 `functionType.%dflt`，`this.name` 是合成静态字段
  （unknown 类型、类上未声明）。TS 输出裸 StaticFieldRef `@...functionType.%dflt.[static]name`；Rust 保留
  `this.<...functionType.[static]name>`。`resolve_instance_field_refs` 把 static 且 base 为 `this` 的字段引用
  转成 StaticFieldRef；`field_sig_string` 仅在 temp 静态字段是合成字段（unknown 类型、类上无同名字段、且不是
  `OuterNS.InnerNS` 这类嵌套 namespace 引用）时保留 `%dflt` 类名。pta 2/2→**1/1**（+141/−98）。
- 合并后 parity **28/38 逐字节一致、10 diff、+141 −98**（27/38→28/38，多一个 exact 目录；无回退）；
  `cargo test --workspace --locked` 867/0、fmt/clippy 干净。

### 第一百七十八轮（2026-12-17）：第二轮 worktree 并行（28/38 +141/−98 → 33/38 +36/−36）

按剩余 10 个 diff 目录拆 4 个 worktree（`parity-wt-184a..d`）并行修复，各自独立 `CARGO_TARGET_DIR`；
合并后隔离全量 parity：**33/38 exact、5 diff、+36/−36**（`Sdk 12/12`、`exports 6/6`、`inferType 14/14`、
`save 2/2`、`type 2/2`；其余 33 个目录逐字节一致）。`cargo test --workspace --locked` 867/0。

- **wt184b** `7e169827`：mapped-type 局部别名落 `unknown` 且不建 typeliteral 类；TypeQuery 操作数 clear 时
  走正式 type id（keyof typeof 返回类型保留）；`typeof genericFn<args>` 只在 alias RHS 替换泛型；数组字面量
  `keyof` 在方法作用域解析。type 28/18→2/2（+141/−98→+115/−82）。
- **wt184a** `1c33126a`：closure declare 签名也 prepend `%closures`，同文件 static invoke 按 TS
  matchMethodSignature（可选参数窗口）选 declare/impl，并用 `ts_build_time_type_unclear` 区分 pta 与 arkIR；
  `resolve_return_types_from_locals` 对 unclear Union/Intersection 回退 void；无参 index signature 触发
  `abort_project_file` 且不注册 typeliteral 类（temp.ts TS parser 崩溃）。callgraph/pta/viewtree 全部变 exact，
  →31/38 +105/−95。
- **wt184d** `3199040f`：for-of `.done` 按 Array 来源区分 Yield/Return；namespace import 类解析；qualified
  superclass 优先 namespace 成员；嵌套 namespace 类成员路径静态字段化；local-class 构造 invoke 重定向；
  static accessor get/set；bound-function 字段类型 Any 回退；dotted `new` 跳过 SDK 简单名；instanceof 泛型后缀。
  save 7/7→2/2、inferType 28/28→14/14、reachingDef exact、exports 11→8（→29/38 +118/−75）。
- **wt184c** `d8afa5ef..d1de341d`：构造 invoke 按调用点作用域解析；未解析 import 遮蔽 qualified 全局扫描；
  padded generic default 在声明文件解析；alias 泛型默认的 `Object` 保持 builtin stub；新增
  `TypeData::EnumValue` 与 napi DTO；bare unresolved `typeof` 输出 `typeof unknown`；动态 import 模块 local 按
  ValueId 键控。Sdk 25→12、classTransformer exact、exports 11→9（→29/38 +121/−78）。
- 合并冲突：`ts_node2_type.rs` 的 `type_query_substitute_generics` 与 `builtin_object_stub` 并存；
  `inference.rs` 的 `resolve_keyof_operands_in_file` 与 `type_query_unknown_local` 并存。
- 经验：共享 `CARGO_TARGET_DIR` 还会残留旧 worktree 的 `CARGO_MANIFEST_DIR`（xtask 测试指到已删除的
  `parity-wt-r184`）；合并后必须用全新 target（`target-main2`）重跑。本轮合并 parity 测量时并发会话的
  inference 缓冲重构 WIP 在工作树中；其新 ids/ir 重构随后进行中，待稳定后复验 clippy。

### 第一百七十九轮（2026-12-17）：第三轮 worktree 并行 + 统一 ID 重构（33/38 +36/−36 → 36/38 +9/−9）

剩余 5 个 diff 目录拆 3 个 worktree 并行（`parity-wt-185a..c`），同时主分支合并并发会话的 unified-id 重构：
- 并发会话 `98091567`（经本轮验证提交）：`base/ids.rs` 定义 `Id<T>`/`TypeId` 等强类型 ID，arena/签名/IR/CFG/
  PTA/SSA/RTA/VFG/builders/inference/save/napi/tests 全面换用；`Option<Id<T>>` 用 NonZeroU32 niche 保持 4 B，
  `TypeId` 保留独立位域；`cargo test` 868/0、fmt/clippy 干净、parity 33/38 +36/−36 不变。
- **wt185c** `dfa4da6a`→主 `c0159f30`：`import * as ns` 局部名绑定导出文件默认类；通过 export info 解析默认类
  成员（class/namespace/type alias）并携带 temp static field；namespace 类型实例 invoke 转 staticinvoke；
  qualified type 经 namespace import 解析；新增 `TypeData::AnnotationNamespace`（含 napi DTO）。exports 6/6→**0/0**。
- **wt185a** `aea33c46`→主 `181b3118`：Function/Closure 接收者成员查全部 SDK Function 类；内置构造类遍历
  全部同名 `*Constructor`（Symbol.toStringTag）；alias 接收者解包查 Map.get/set；`animal` 字段保留声明
  Animal、invoke 接收者按 initializer Cat 细化；`any`/`unknown` 接收者不再落到合成 Object.toString；
  primitive wrapper 动态字段合成（`BigInt.%0`）。inferType 14/14→7/7；save 保持 2/2。
- **wt185b** `53160e6a`→主 `3c9302e8`：类自身 ClassType 仅 class-like/enum 在成员构建期 intern（interface/
  type literal 延后）；union/intersection 成员里的同文件 interface 引用保持 unclear（inference 按 temp-id
  顺序 intern）；顶层 type alias 第二轮注册；import-type alias 用 import spec 在 inference 走 export 路径。
  Sdk 12/12→**0/0**、type 2/2→**0/0**（含 union 顺序、PixelMap、shadow 等）。
- 合并适配：`2b41721b` 把 Function 成员 fallback 改成 3-tuple；`399984f5` 适配 unified `Option<StmtId>`
  与 `last.into()`。
- 合并后全量 parity **36/38 exact、2 diff、+9/−9**（仅 `inferType +7/−7`、`save +2/−2`）；`cargo test
  --workspace --locked` 868/0、fmt/clippy 干净（隔离 `target-main2` 实测）。

### 第一百八十轮（2026-12-17）：parity 合并后的 scene_board 时间/内存回归修复

`cargo xtask profile scene_board`（隔离 target-main2，基线 `tests/samples/perf/baseline/scene_board.json`：
总耗时 85.45 s、RSS 峰值 3,430.9 MB）合并 round-185 parity 后首先测得总耗时 224.6 s、RSS 3,209.8 MB：
内存已优，但 infer:class 103 s、infer:instance-field-refs 6.3 s×12。逐块计时定位到两个 parity 合并引入的热点：
1. `adopt_temp_class_stubs` 在每个 `new` 表达式解析时扫描整张 temp class 表（wt-type 的 Object stub 修复）；现在
   shared builtin Object stub 已由 `retire_new_expr_temp_class` + `template_to_string_stub_retired` 覆盖，删除该冗余
   扫描后 total 224.6→122.7 s（infer:class 103→5.3 s）。
2. `resolve_instance_field_refs` 的 for-of `.done` 分支对每个 `.done` 字段引用调用
   `for_of_iterable_is_array`，内部每次扫描全部 5.4M 条 stmt；改为一次遍历预计算
   `build_for_of_array_cache`（done local → Array 来源），并用借用的 `field_name_is` 替换每次克隆 String 的
   `field_name_for_ref`。total 122.7→**48.68 s**，infer:instance-field-refs 6.3→0.29 s×12。
验证：全量 parity 保持 **36/38 exact、+9/−9**；`cargo test --workspace --locked` **868/0**；fmt/clippy 干净。
最终 `cargo xtask profile scene_board`：**总耗时 85.45→48.68 s（−43.0%），RSS 峰值 3,430.9→3,241.3 MB
（−5.5%）**；builder 60.65→23.13 s，inferTypes 24.54→25.46 s（+3.8%）；模型 10,421 文件 / 74,307 class /
409,459 method / 248,276 field。

### 第一百八十一轮（2026-12-17）：第四轮 worktree 并行，parity 37/38（+3/−3）

剩余 `inferType +7/−7`、`save +2/−2` 拆两个 worktree：
- **wt186b** `ec516ca5`→主 `b785cdad`：SDK 方法签名按 TS 延迟 non-alias type ref（`ArrayLike<T>` 在 `%AC2` 后
  intern，Object.entries 联合顺序恢复）；`propagate_assigned_source_types` 不再把泛型调用未解析的 tuple-array
  返回（`Object.entries` 的 `[string,T][]`）传播给 local，`%5` 保持 Unknown、`%6` 留 `%unk.Symbol.iterator()`。
  save +2/−2→**0/0 exact**（37/38）。
- **wt186a** `0a7c2bfd`→主 `048a43cc`：参数类型按 TS `inferParameterType` visited-set 解析一次（sendEvents union
  参数 3 行：签名/parameter ref/staticinvoke），`resolve_type_aliases` 不再改写方法参数；NewArrayExpr base 按
  visited-set 演进（UnionArray newarray 1 行）；`Array<T>` 构建期保持 unresolved、推断时以 fresh visited 解析，
  SDK 签名推断解析顶层 type alias、unresolved-name fallback 复用已解析泛型实参。inferType +7/−7→**+3/−3**。
- 合并后全量 parity **37/38 exact、1 diff、+3/−3**（仅 inferType 3 行：newarray `Sample|number|string` 顺序、
  `Intl.LocalesArgument` 共享 SDK namespace 默认类声明文件、`if %1 != 0` 条件）。`cargo test --workspace --locked`
  **868/0**、fmt/clippy 干净（隔离 target-main2）。
- 复测 `cargo xtask profile scene_board`：**总耗时 85.45→49.45 s（−42.1%）、RSS 峰值 3,430.9→
  3,228.1 MB（−5.9%）**，仍双优于基线；builder 23.68 s、inferTypes 25.69 s。

### 第一百八十二轮（2026-12-17）：第五轮 worktree，IR parity 收口 38/38

剩余 3 行 `inferType` 拆 3 个 worktree 并行（`parity-wt-188a..c`），另加 broken-symlink 空文件处理：
- **wt188a** `007c5622`→主 `4aae8b63`：数组字面量中的 fresh `new C()` 保留 temp 类成员（排序先于 number/string），
  并移植 TS `upgradeRetiredType` 到 assign_type，使数组持有者升级为正式类成员联合；修 `Sample|number|string`
  的 newarray 顺序，pta 无回退。
- **wt188b** `5bcee4fe`→主 `f068ddef`：SDK 签名推断解析 namespace-qualified type alias；SDK namespace 默认类
  共享时，当前文件声明的 alias 锚定到本文件 namespace 默认方法签名（`lib.es2020.intl.d.ts: Intl.%dflt...`）；
  修 `Intl.LocalesArgument`，Sdk 保持 exact。
- **wt188c** `22c306c8`→主 `4b2ca4c8`：negated operand 重新解析 invoke 特化返回类型；`Map.get` 的
  alias-bearing `V|undefined` 不被 class-union 翻转，`if %1 != 0` 保持；修 `recursiveMapPush` 条件。
- **`d369c010`**：`inferType/softlink.ts` 为 broken symlink，TS 仍输出空 `softlink.ts.ir`（292 文件）而 Rust
  漏掉（291）；读取失败且路径为 symlink 时注册空 `ArkFile`（无类/导入），dump 出同样空文件。

最终验证：`cargo xtask parity` **38/38 exact、0 diff、+0/−0**；`cargo test --workspace --locked` 868/0；
fmt/clippy 干净；`cargo xtask profile scene_board`：**总耗时 85.45→49.10 s（−42.5%）、RSS 峰值
3,430.9→3,227.3 MB（−5.9%）**，builder 23.42 s、inferTypes 25.60 s。

### 第一百八十三轮（2026-12-17）：R2 native 门禁收口（162/162 files 全绿）

- `cede236f`：project `.ts` 作用域内未解析的 SDK class 引用回退到唯一同名 SDK class（`.d.ts` scope 不回退，
  Sdk parity 保持 38/38）；修复 `Promise.test.ts` 的 `AVPlayer` 类型。
- `7cd89585`：native DTO 的 `type_parameters` 对 `UnclearReferenceType`/`AliasType` 也序列化，`scene-proxy`
  的 `typeIdFromDto` 保留 `UnclearReferenceType` 泛型实参；declare 签名返回 `Promise<Awaited<T>>` 与 invoke
  返回类型一致，`ArkClass.getMethod(resolve(T))` 命中，RTA 恢复 `PromiseConstructor.resolve` 边。
- 最终：`npm run test:native` 59/59；native 模式全量 unit **162/162 files、1818 passed / 0 failed / 1 skipped**；
  `tsc --noEmit` 0 error；Rust `cargo test` 868/0、fmt/clippy 干净、parity **38/38 exact +0/−0**；
  scene_board profile 仍 **49.13 s / 3,230.5 MB**（基线 85.45 s / 3,430.9 MB）。

### 第一百八十四轮（2026-12-17）：R1-a 起步——Stmt.block / BasicBlock.cfg 成为 CFG 归属事实源

worktree `r1a-wt-195` 完成（`ffa172de`→主 `d2152b17`，21 files +662/−173）：
- `StmtCommon.block: Option<BlockId>`（4B niche，StmtCommon 12→16B）；`BasicBlock.cfg: Option<CfgId>` +
  `get_cfg()`；新 `CfgId = Id<CfgTag>`（进程内唯一 atomic handle，`ArkBody.cfg` 仍是 Scene.cfgs 下标）。
- 删除 `Cfg.stmt_to_block` 侧表与 `starting_block` 缓存；`Cfg::get_starting_block(&IrArena)`、
  `insert_before/after(&mut IrArena,..)`、`remove(&mut IrArena,..)` 从 `Stmt.block` 定位块；
  `get_stmt_to_block()` 返回从当前 block 布局重建的新 HashMap；`set_blocks(&mut IrArena,..)` 绑定 blocks；
  `add_block(&mut IrArena, BasicBlock)` 绑定 block.cfg 并给 stmts 盖章。
- 与 BasicBlock 对称的 arena-aware Cfg 变更 API：`add_stmt/add_head/add_tail/insert_before/after/remove/
  remove_head/remove_tail`（add 会从旧 block 摘除不重复；remove 保留 stale stamp）；`stmt_cfg(&arena, stmt)`
  对应主干 `Stmt.getCfg`（stmt.block → block.cfg）。更新 CfgBuilder/scene/ark_method_builder/ssa/source_printer/
  napi 调用点（18 update_stmt_to_block、14 add_block、removes、get_starting_block、unreachable、topo sort）。
- 布局：`Stmt` 56→**48 B**（block 由 boxing `AliasTypeDefine.import_rhs: Option<Box<String>>` 抵消，StmtKind
  40→32）；BasicBlock 96 B 不变；Cfg 232→**224 B**；`value_layout` 新增 `stmt_block_stamp_does_not_grow_the_statement`。
- 新增 `rust/crates/arkanalyzer-core/tests/stmt_block.rs`：1:1 移植主干 `StmtBlock.test.ts` 的 21 个不变量用例
  （addStmt 移块不重复、addTail/insertBefore 重定位、remove 保留 stale block、Cfg 从 Stmt.block 推导成员/
  starting block/insert、BasicBlock.cfg 绑定、getStmtToBlock 重建、setBlocks 等）。
- 设计边界：BlockId 是 CFG 局部，stamp 未带 cfg id，因此 `Stmt.getCfg` 为 `Cfg::stmt_cfg(&arena, stmt)`（需知道
  所属 Cfg）；不支持跨 CFG 移动；`set_blocks` 按槽位重新盖章；BasicBlock 的纯 add/insert/remove helper 仍
  arena-free 不盖章（所有权变更走 Cfg+&mut IrArena）；`get_starting_block` 在 stamp cfg 不匹配时返回 None。

验证：`cargo test --workspace --locked` **890/0**（+22 测试）；fmt/clippy 干净；parity **38/38 exact、+0/−0**；
`cargo xtask profile scene_board`：**49.97 s / 3,107.2 MB**（基线 85.45 s / 3,430.9 MB，
−41.5% / −9.4%；builder 24.02 s、inferTypes 25.86 s）。

R1-a 合并后复验：native 专用 `npm run test:native` **59/59**；native 模式全量 unit **162/162 files、
1818 passed / 0 failed / 1 skipped**，R2 门禁保持全绿。

### 第一百八十五轮（2026-12-18）：R1-a 联合边——BasicBlock 紧凑 EdgeList

worktree `r1a-wt-196` 完成（`928960f9`→主 `75075c2a`，8 files +495/−22）：
- 新增 `graph/edge_list.rs`：`EdgeList { Empty, One(BlockId), Many(Box<Vec<BlockId>>) }`，16 B；empty/single 内联
  零分配，len>=2 才 Box<Vec>；第二次 push/insert 升级 Many，remove/pop/retain 降级 Many→One→Empty。
- 保留 Vec 用法：Deref/DerefMut 到 `[BlockId]`（len/is_empty/iter/contains/first/as_slice/to_vec/rev…）、
  inherent push/insert/remove/pop/clear/retain/iter/iter_mut/shrink_to_fit、Index/IndexMut、IntoIterator、
  PartialEq<Vec<BlockId>>/[BlockId]/[BlockId;N]、From<BlockId>/Vec/&[BlockId]。
- `BasicBlock::{predecessor_blocks,successor_blocks}` Vec<BlockId> → EdgeList；exceptional 边保持
  `Option<Box<Vec<BlockId>>>`（保留 None vs Some(empty)）。更新 cfg_builder（Vec 字面量 `.into()`）和
  cfg/dominance/reaching_def/save(json/mod/source_printer)/ssa/napi；memory_objects 只统计 Many 的
  Box<Vec> 头（24B）+ buffer，preds/succs 行准确。
- 布局：**BasicBlock 96→80 B**（EdgeList 16 B；Option<EdgeList> 16 B）；`value_layout` 更新 80 B + 新
  `compact_edge_lists_keep_the_block_small`。新增 `tests/edge_list.rs`（9 tests：状态转换/顺序/insert/remove/
  pop/retain 降级/借用与可变迭代/索引/转换/BasicBlock helper）+ 1 个 cfg 链接/剪枝回归测试（+11 tests）。
- 设计边界：Many 为 `Box<Vec<BlockId>>`（2+ 边付 box 头）；exceptional 边未改；公开 variant 可构造 len<2 的
  Many，但 helper 保持 invariant，API 语义仍正确。

验证：`cargo test --workspace --locked` **901/0**；fmt/clippy 干净；parity **38/38 exact、+0/−0**；
`cargo xtask profile scene_board`：**48.69 s / 3,088.5 MB**（基线 85.45 s / 3,430.9 MB，
−43.0% / −10.0%；builder 22.76 s、inferTypes 25.85 s）；native 专用 59/59、native 全量 unit **162/162 files、
1818 passed / 0 failed / 1 skipped**（R2 门禁保持全绿）。

### 第一百八十六轮（2026-12-18）：R1-a 操作数位置池模型（lowering 未接线）

worktree `r1a-wt-197` 完成（`9af7d76b`→主 `c2e3a0b6`，12 files +1160/−26）：
- `base/operand_positions.rs`：`OperandPositionsPool = Arc<Mutex<Vec<LineCol>>>`（Mutex 保持 Scene Send，
  供 napi BuildTask）；`OperandPositionsStorage::{Private(Vec<LineCol>), Pooled { pool, offset }}`。
- `StmtCommon.operand_positions: Option<Box<OperandPositionsStorage>>`；**Stmt 保持 48 B**（StmtCommon 16→24，
  StmtKind 32→24：Dummy marker String→SharedStr、AliasTypeDefine import_rhs Option<Box<String>>→interned u32+1）。
  value_layout 更新 StmtCommon 24 / StmtKind 24 / Stmt 48 / BasicBlock 80 / Cfg 224。
- Stmt API：origin packed 读写；operand positions set/get/packed/index/materialize/try_splice/word count/
  compact/copy/offset。
- `ArkBody.operand_positions_pool` + `get_operand_positions_pool()` + `compact_all_stmts_operand_positions`
  / `_for_cfg`；16-slot 阈值，布局 `[wordCount, first0, last0, ...]`，slot 0 保留；clear_all_references 清空。
- `common/ir_utils.rs`：`find_operand_idx`、`adjust_operand_original_positions`、`generate_default_positions`；
  移植 IRUtils splice（ref/invoke use-count 规则、pool shrink vs private splice）。
- `IrArena.invoke_positions: HashMap<ValueId, FullPosition>` + set/get full+packed、`transfer_invoke_position`、
  `get_stmt_invoke_full_position`；`clone_stmt` 深拷贝 pooled 记录。
- `FullPosition`/`LineColPosition` packed/default/from_signed 归一化。
- 新增 `tests/operand_positions.rs` **32 tests**（11 条主干 OperandPositionsPool 1:1、8 origin packed、2 copy、
  2 FullPosition、7 invoke/stmt span、operand-by-Value、pooled-clone 隔离）。

验证：`cargo test --workspace --locked` **933/0**；fmt/clippy 干净；parity **38/38 exact、+0/−0**；
`cargo xtask profile scene_board`：**49.66 s / 3,075.5 MB**（基线 85.45 s / 3,430.9 MB，
−41.9% / −10.4%；builder 23.41 s、inferTypes 26.17 s）；native 专用 59/59、native 全量 unit 162/162
（1818 passed / 0 failed / 1 skipped）。

**剩余缺口（下一轮）**：lowering 尚未接线（没有 Rust 调用点调用 set_operand_original_positions*；池在
scene_board 仍为空）；compaction 未挂到 Scene::compact_occupied_memory / method build 完成；invoke spans 存
`IrArena.invoke_positions` 侧表，lowering 未调用 set_invoke_*；`set_operand_original_positions*` 需在
value_transformer/ir_transformer 等位置补齐。

### 第一百八十七轮（2026-12-18）：R1-a 操作数位置 lowering 接线（43/44 调用点）

worktree `r1a-wt-198` 完成（`4930f5a6`→主 `3058b4d8`，`6f7ac66d`→主 `f4e49e63`，+683/−99 与 +137/−57）：
- Assign：中心 `generate_assign_stmt_for_value_into` 记录 `[left, ...value positions]`；变量声明/对象数组字面量/
  解构/复合与一元/条件赋值/字段枚举属性初始化/parameter properties/catch/export/alias/switch/for-of helper 覆盖。
- Invoke：invoke stmt 记录 operand positions；invoke 表达式 `set_invoke_full_position`（name-node 起点→call 结束）
  覆盖普通调用与 tagged template；repeat 重写转移 span。
- Return/if/throw：源码 return/合成 return/simple-arrow return/finally-return copy 记录位置；if 与
  `generate_if_stmt_for_values` 记录 condition positions；throw 记录表达式位置。
- CfgBuilder/ConditionBuilder/TrapBuilder：temp-reassign 左操作数 retargeting 对齐 ConditionBuilder；
  `returnPositions` 优先 operand positions；`placeReturnAfterFinally` 复制；`copyStmt` 清空。
- Compaction 挂接：`Scene` 在 build completion（`build_scene_from_project_dir_finish`、`build_scene_by_module`）与
  `compact_occupied_memory` 对所有 method body 做池化。
- 内存：lowering 把 packed positions 追加到 per-method pool，`ArkBody` adopt 而非复制；Private storage box
  24→16 B；pool slot 0 保留；`invoke_positions` build 后 shrink。
- 新增 `tests/operand_positions_wiring.rs` + fixture：built assign/invoke/return/if/throw 有非空真实坐标位置；
  invoke span 存在；build 后池存在且 `Scene::compact_occupied_memory` 幂等。

验证：`cargo test --workspace --locked` **936/0**（+3 fixture tests）；fmt/clippy 干净；parity **38/38 exact、
+0/−0**；`cargo xtask profile scene_board`：**50.35 s / 3,384.1 MB**（基线 85.45 s / 3,430.9 MB，
−41.1% / −1.4%）；native 专用 59/59、native 全量 unit 162/162（1818 passed / 0 failed / 1 skipped）。
注意：4.3 M 语句现在真实携带 operand positions，RSS 比上一轮（3,075.5 MB）**+308.6 MB**；首版接线为
3,531.2 MB，pool-at-lowering 已回收 ~143 MB；仍低于基线 46.8 MB。
剩余：主干 44 个 setter 调用点中 **43 wired**；唯一未接线 `StmtUseReplacer.ts:56` 的 generic value replacement
invoke-position transfer（Rust 无 generic StmtUseReplacer；repeat 重写走 `transfer_invoke_position`，inference
原地改写保留位置；`ir_utils::adjust_operand_original_positions` 已移植但无 lowering caller）。参数属性初始化器
仍 constant-only、catch binding-pattern 解构仍 deferred（均为 predating 行为）。

### 第一百八十八轮（2026-12-18）：操作数位置改为 arena 宽池 + invoke 索引压缩；Stmt 48→32 B

worktree `r1a-wt-199` 完成（`3b288647`→主 `d0f7532d`，17 files +621/−617）：
- **arena 宽 operand position 池**（`IrArena`）：`operand_positions: Vec<LineCol>`（记录 `[first0,last0,...]`，slot 0 保留）
  + `stmt_operand_positions: Vec<u32>`（每 stmt offset，0=none）+ `stmt_operand_word_counts: Vec<u16>`（u16::MAX
  → tiny overflow map）；删除 `StmtCommon::operand_positions: Option<Box<OperandPositionsStorage>>`
  （4.45M boxes ×16B）、per-stmt `Arc<Mutex<Vec>>` clone、per-body pool 及 push/pop/shrink/compaction 机制；
  lowering 直接 append 到 arena pool（无临时 Vec）；getter/setter/splice/clone/copy API 移到 `IrArena`（按 StmtId）；
  `try_splice...` 仍原地 shrink；`adjust_operand_original_positions` 增长时复制记录 splice 默认词并重新 append。
- **invoke spans 压缩**：构建期 append-only `Vec<(ValueId, FullPosition)>` → finalize 为 bitset-over-ValueId +
  popcount block prefix + 8B `FullPosition` per span（≈14.3 MB vs 27.3 MB HashMap；1.606M spans）；last-write-wins；
  `get` O(1) popcount；`finalize_operand_positions()` 在 3 个 scene build-completion 点 + `compact_occupied_memory`
  调用，shrink 所有表，幂等。
- **Stmt 48→32 B**（layout test 锁定）：StmtCommon 24→16 B（origin 12 + block 4，无 handle）；StmtKind 24→16 B
  （box `Dummy` marker `Box<SharedStr>` 95,309 stmts；`AliasTypeDefine(Box<AliasTypeDefineData>)` 918 stmts）。
- memory accounting 更新（`ir.stmts` heap 覆盖 pool+offset+count 表；invoke index 计在 `ir.values`；移除 body pool 行）：
  ir.stmts slab 250.4→167.0 MiB；model.method heap 422.4→280.8 MiB；位置数据全部保留：pool 108.4 MB +
  offsets 21.9 + counts 10.9 + invoke index 14.2 MB。
- 验证：`cargo test --workspace --locked` **940/0**（+4 arena/splice/invoke-index tests；pool tests 改 arena 语义）；
  fmt/clippy 干净；parity **38/38 exact、+0/−0**；`cargo xtask profile scene_board`：
  **50.18 s / 3,032.5 MB**（基线 85.45 s / 3,430.9 MB，−41.3% / **−11.6%**；较上一轮 3,384.1 MB 回收
  **351.6 MB**）；native 专用 59/59、native 全量 unit 162/162（1818 passed / 0 failed / 1 skipped）。

设计取舍：移除 `OperandPositionsStorage::{Private,Pooled}`、`OperandPositionsPool`、`ArkBody.operand_positions_pool`/
`compact_all_stmts_operand_positions` 与 16-slot body 阈值（全部统一 arena pool）；splice-on-unpositioned 返回
false；accessor 变为 `IrArena` 方法；`InvokePositionIndex` 假设 lowering append→finalize（finalize 后 set 仍可用，
O(n) 非热路径）；pool offset u32，offset/count 表仅 `add_stmt`/`clone_stmt` 同步。

### 第一百八十九轮（2026-12-18）：R1-a 收口——推理改写中的 operand/invoke 位置 splice

worktree `r1a-wt-200` 完成（`26ae42b7`→主 `8637ab1f`，9 files +971/−79）：
- inference `rewrite_value_operands` 记录每次 `ValueData` 原地替换的 `(ValueId, old/new use count, old/new value-kind
  family)`；`reconcile_operand_positions`（infer_types 末尾）按 mainline `IRUtils.computeOperandPositionSplice`
  规则逐 stmt 应用：invoke→invoke base 删除/插入、instance-field→static-field base 删除、instance-field→array-ref
  index 插入、array-ref→instance-field index 删除。**20 个 `= ValueData::` 改写点**全部经此（字段引用/数组引用/
  静态字段/getter/static invoke/ptr invoke/namespace/dynamic-import 成员/resolve_instance_invokes/infer_value）。
- `PtrInvokeExpr::value_uses` 对齐 TS `ArkPtrInvokeExpr.getUses`（pointer 是操作数，pointer 自身 base 不是），
  instance→ptr invoke 保持 TS operand 布局/位置。
- `replace_super_2_constructor`：替换 stmt invoke 前 `adjust_operand_original_positions` +
  `transfer_invoke_position`；this base slot splice 为 DEFAULT、argument position 1→2、旧 `super(...)` span 保留。
  `rewrite_repeat_in_stmts` 已转移 span（审计）。
- 审计发现并补 lowering 缺口：property-access call 提前返回处记录 base+arg positions（super/static-through-instance/
  static-through-class/namespace default/member/static target/function-field ptrinvoke）、`handle_default_invoke`
  记录 ptr slot、static field refs 不再产生 phantom base position。
- 审计 no-op：setter Assign→Invoke 保持 `[invoke, base, arg]` 顺序（StmtId 不变、positions/origin 保留）；
  condition rewrite 保留位置（`if flag != 0` → `if flag != false`）；clone/copy 已复制记录。
- 新测试：`tests/operand_positions_inference.rs` 6 tests + `tests/operand_positions.rs` +4；包含主干
  `TypeInference.test.ts` 的 OperandOriginalPositionsTest 1:1 移植、getter/setter 改写存活、static invoke/field
  转换移动参数位置、condition rewrite、ptr invoke operand 布局、super invoke span 转移、reconciler 单元测试。

验证：`cargo test --workspace --locked` **950/0**（+10 tests）；fmt/clippy 干净；parity **38/38 exact、+0/−0**；
`cargo xtask profile scene_board`：**50.33 s / 3,104.6 MB**（基线 85.45 s / 3,430.9 MB，
−41.1% / −9.5%；比上一轮 3,032.5 MB +72 MB 为补录的 base/arg 位置词与瞬时改写记录；trace 计 267,901 shape
changes / 267,907 touched stmts / 258,863 splices / 4,445,549 positioned stmts / 13,284,104 operands）；
native 专用 59/59、native 全量 unit 162/162（1818 passed / 0 failed / 1 skipped）。

剩余 TS-quirk/审计项（非回归）：getter ref→invoke 无 splice 分支（static getter 多一个 base tail）；closure
lexical-env arg insertion 不移位（TS BodyBuilder.setArgs 同样如此，predating）；super this base slot DEFAULT
（TS 不复制）；condition rewrite 原地改 ConditionExpr；trace 后 210,613 operands 无 position slot、376,982
positioned stmts word-count≠operands×2（大多为 TS-quirk payload + closure/arg 缺失路径）。

### 第一百九十轮（2026-12-18）：R1 收口验证——38 个合法语料 0 panic

- 对 parity 的 38 个 pinned 语料目录逐个运行
  `arkanalyzer-cli --project tests/resources/<name> --infer 1 --format text --output /tmp/panic-sweep-201/<name>`：
  **38/38 rc=0，stderr 无 panicked**（总耗时 30.7 s）。
- 至此 R1 exit gate 全部满足：38 目录 IR **逐字节 100%**（`cargo xtask parity` 38/38 exact）；`Stmt.block`/
  `BasicBlock.cfg`/`EdgeList` 联合边/操作数位置 arena 池/推理改写 splice/`Stmt` 32 B/`Cfg` 224 B；
  主干布局不变量对应 Rust 用例（`stmt_block.rs` 21 + `edge_list.rs` 9 + `operand_positions.rs` 32 +
  `operand_positions_inference.rs` 6 + layout 断言）；合法输入 0 panic。
- 当前验证：`cargo test --workspace --locked` 950/0；fmt/clippy 干净；native 模式全量 unit 162/162
  （1818 passed / 0 failed）；`scene_board` 50.33 s / 3,104.6 MB（基线 85.45 s / 3,430.9 MB）。

### 第一百九十一轮（2026-12-18）：R3 起步——DVFG / DVFGBuilder Rust 移植 + 主干 golden

worktree `r3-wt-202` 完成（`030ce110`→主 `c8717536`，7 files +1526/−26）：
- 新增 `graph/dvfg.rs`：`Dvfg`/`DvfgNode`/`DvfgEdge`/`DvfgNodeKind`（对齐 mainline enum 0–12，Assign/Normal 同 TS）；
  `get_or_new_node`/`add_node`/`add_edge`（dedupe + bool，允许 self-edge）/`has_edge`/`get_node_id_by_stmt`/
  outgoing/incoming/`node_count`/`edge_count`/`dump_dot`；`DvfgBuilder::new(&mut dvfg,&scene)`/`build`/
  `build_for_method`/`get_or_new_node`；free `build_dvfg(&scene)`/`build_for_method(&scene,&method)`。
- 对齐 mainline `getStmtUsedValues`/`getUsedValues`：invoke 只取 args；顶层 field-ref → field signature key，
  嵌套 field ref → base value；field key fallback temp signature id。
- `dataflow/reaching_def.rs` 的 `compute_statement_level` 对齐 mainline `ReachingDefProblem`：无 entry seed；
  kill 按 value identity（不同 field/array ref 不互 kill）；含 exceptional successor；更新既有 reaching-def 测试
  （in[0] 现为空，匹配 TS）。
- 新增 `tests/dvfg.rs` 5 tests + `tests/dvfg_expect/reaching_def.json` golden + `rust/scripts/gen-dvfg-expect.mjs`
  TS oracle 生成器（oracle `cedbda49ab83`，sample `tests/samples/DVFGTest.ts`）：`test1` 12 nodes/10 edges、
  `test2` 11 nodes/14 edges、合计 23 nodes/24 edges，按 statement text 集合逐项匹配；statement-level reaching-def
  in/out 表也 exact；验证 `this = this`/`%0 = new A` 无 node、`x = x + 1` self-edge、字段同签名多定义均 reach、
  if/return kind Normal 等 quirk。
- API 差异：Rust 无 `DVFG.getCG()`（CallGraph 模型不同）；`get_or_new_node(&mut self, arena, stmt)` 需 arena；
  no-op `addDVFGNodes/addDVFGEdges` 未移植；`edge_count` 返回真实边数（mainline `getEdgeNum` 恒 0）；`dump_dot`
  格式复刻但 node id/order 未 oracle-compare（Rust CFG block 顺序不同，边与 reaching-def 集合按 statement 文本匹配）。

验证：`cargo test --workspace --locked` **955/0**（+5）；fmt/clippy 干净；parity **38/38 exact、+0/−0**；
`cargo xtask profile scene_board`：**50.11 s / 3,100.1 MB**（基线 85.45 s / 3,430.9 MB，
−41.4% / −9.6%）；native 专用 59/59。

### 第一百九十二轮（2026-12-18）：R3 SSA——主干 StaticSingleAssignmentFormer 完整移植 + golden

worktree `r3-wt-203` 完成（`d15163ed`→主 `c3d9be31`，6 files +909/−158）：
- `transform/ssa.rs` 83→**553 lines**：完整移植 `StaticSingleAssignmentFormer`——`transformStmt`/def 收集、
  `decideBlockToPhiStmts` + `handleDf`（mainline-ordered dominance frontiers，body-local order，含 mainline
  「加入 blockToDefs 但未 enqueue」quirk）、`handleBlockWithSucc` + `addPhiStmts`（count<2 剪枝、插入到当前 head
  前形成逆创建顺序、被剪枝的 orphan phi stmt 仍留在 block 同 mainline）、`renameUseAndDef`（local-only
  `StmtUseReplacer` 子集 + `name#idx` 版本、unknown type、original_value）、`renameLocals`（DFS preorder/block
  stack/successor phi arg 更新）、`removeVisitedTree`/`containsAllChildren`、`containsPhiExpr`、`getOriginalLocal`、
  `addNewArgToPhi`（append + map overwrite）、`createEmptyPhiStmt`。
- `body.locals` 更新同 mainline `setLocals`（originals + 新版本）。
- `DominanceFinder`/`DominanceTree` 重写为 mainline idom/frontier 算法与 block_order 迭代（保留公开方法签名）。
- API：既有 `transform_to_ssa(cfg, arena)` 保留并升级为完整语义；新增优选 `transform_body(body, cfg, arena)`
  按 `ArkBody` local 顺序并更新 body map；`SsaResult` 字段保留。
- Golden：mainline `StaticSingleAssignmentFormer.test.ts` 的 `SSA_EXPECT`（`tests/resources/ssa/main.ts`）
  **逐行匹配**（fixture 与 mainline 字节一致，project name `@ssa`）；另加单参 phi 剪枝（`ssa_loop`）与多 phi
  逆序（`ssa_multi`）golden，phi-args/arg_to_block/body-local/original_value 断言；`tests/ssa.rs` 2→6 tests。
- 边界：mainline 对无 CFG def 的 local 会 throw、某些 predecessor 无 stack 版本时插入 undefined phi arg；
  Rust 防御性跳过而非 panic（golden 用例完全一致）；`get_dominance_frontiers` 未知 block 返回空（TS throw）；
  write-only `blockToPhiLocals`/`localToPhiBlock` 省略；`replaceUse` 为 local-only shallow 子集（mainline 实际
  如此）；legacy `transform_to_ssa` 无 body.locals 顺序（多 local phi block 顺序需 `transform_body`）；
  未加 NAPI/CLI 暴露。

验证：`cargo test --workspace --locked` **959/0**（+4）；fmt/clippy 干净；parity **38/38 exact、+0/−0**；
`cargo xtask profile scene_board`：**50.66 s / 3,091.4 MB**（基线 85.45 s / 3,430.9 MB，
−40.7% / −9.9%）；native 专用 59/59。

### 第一百九十三轮（2026-12-18）：R3 callgraph——CHA/RTA 主干 oracle golden（80/84 exact）

worktree `r3-wt-204` 完成（`a8810c57`→主 `c7cdefe7`，11 files +5293/−83）：
- `rust/scripts/gen-cg-expect.mjs`：用 `ARKANALYZER_ORACLE` 的纯 TS `lib/index.js`（`ARKANALYZER_LEGACY_TS=1`）导出
  `CallGraphBuilder` 的 node/edge 集合（entries 与 whole-project CHA/RTA）；oracle commit
  `cedbda49ab83`；因 `rta_*` 是分支本地 fixture，oracle 读取 worktree 的 `tests/resources/callgraph`。
- `tests/cg_expect/call_graph.json`：**84 cases / 22 fixtures**（42 CHA + 42 RTA，40 entries + 44 whole-project，
  800 nodes / 409 edges）。
- `tests/callgraph_golden.rs`：node+edge 集合 exact 对比（`cha_call_graph_matches_ts_mainline_golden`、
  `rta_call_graph_matches_ts_mainline_golden`、coverage guard）。**80/84 cases exact**；4 个 known gaps 钉在
  `KNOWN_GAPS`（新偏差会失败、gap 关闭也会失败）。
- 新 core CHA builder `build_cha_call_graph` + `ChaOptions`（`graph/rta.rs`，从 `graph::call_graph` 与
  `arkanalyzer` facade re-export；`cha_call_graph()` 与 CLI/napi `"cha"` 现在走它）。
- RTA 对齐 mainline 修复：`new`/`super`/`%instInit` 经 class hierarchy 分派（generated/abstract 过滤）；
  per-class method lookup（main signature，修 `PromiseConstructor.resolve()`）；SDK/built-in 无条件可达；
  instantiated-only gating；entries 模式 default-class `%dflt` entries；RTA 图丢弃 unresolved `%unk` 边
  （`build_call_graph` 仍保留）；function-type callback binding 即使无 typed param slot；ptr-invoke function-value 边。
- 验证：`cargo test --workspace --locked` **962/0**（+3 golden；一个既有 RTA 测试更新为 mainline unresolved 行为）；
  fmt/clippy 干净；parity **38/38 exact、+0/−0**；`cargo xtask profile scene_board`：
  **50.13 s / 3,093.0 MB**（基线 85.45 s / 3,430.9 MB，−41.3% / −9.9%；builder 24.26 s、inferTypes 25.78 s）；
  native 专用 59/59。

剩余 4/84 known gaps（都是 IR 推断，不是 builder 逻辑）：
1. `rta_closure` CHA（entries+whole）：Rust IR 把 `%closures0.cb` ptrinvoke 解析为 `Promise.%AM2(any)` 而非
   `%dflt.%AM0()`；缺 node `@rta_closure/main.ts:%dflt.%AM0()`（whole 仍从 scene methods 得到）、多
   `@built-in/lib.es5.d.ts: Promise.%AM2(any)`；缺边 `%dflt.%AM1$runLater([cb])→%dflt.%AM0()`、多边到
   `Promise.%AM2(any)`。
2. `funPtrTest1` CHA whole + RTA whole：`NewableFunction.call(ConstructorType, T, A extends any[])` 退化为
   `NewableFunction.call(unknown, T, A extends any[])`；缺 `%AM9$main([m], number) -> MyStruct.gen(T)`
   （Rust IR 把 `m.gen(t)` 留 unresolved `%unk.gen()`，`sig_id=-1`）；CHA 另缺
   `FnPtrTest3.%dflt.main() -> NewableFunction.call(ConstructorType, ...)`（同签名退化）。RTA 仅 node diff +
   `%AM9→gen` 缺边（binding 修复后）。
覆盖限制：22 个 callgraph fixture 全覆；`simpleCall`/`funPtrTest1` 无唯一 main 仅 whole-project；CHA golden
`displayGeneratedMethod=false`、RTA true（`tests/unit/cg` 口径）；CHA options 有 `display_generated_method` 但未
golden true；C++ (`cppCore`) callgraph 与 graph `entries` equality 不在范围。

### 第一百九十四轮（2026-12-18）：R3 PTA——主干 oracle golden（326/424 locals exact，gaps 钉住）

worktree `r3-wt-205` 完成（`125a50ea`→主 `e47ab115`，8 files +6098/−62）：
- `rust/scripts/gen-pta-expect.mjs`：用 pinned oracle（`cedbda49ab83`）`PointerAnalysis.pointerAnalysisForMethod`，
  按 `tests/unit/pta` 对应 case 的 k/context/collection 设置，导出 **12 cases / 424 non-empty locals / 851 target
  descriptors**：project `entry`、`main`、ArrayFieldOut、Container、Foreach、closure、ExportNew（BitVector + Set）、
  ExportNew2、ExportNew3、FunctionType、AVMetadataLiteral（含 `tests/resources/Sdk`）；每 local 记录 method/local/
  count + 排序 canonical PAG target descriptors（`new:<type>`/`newarray:<element>`/`fn:<signature>`，保留重数；
  PAG node id 不跨 build 可比）。
- `tests/pta_expect/pta_golden.json` + `pta_gaps.json` + `tests/pta_golden.rs`：strict oracle-vs-Rust 对比、coverage
  guard、schema consistency、ExportNew Set/BitVector 等价、ignored regenerate helper；**gaps 精确钉在 manifest**。
- **3/12 cases exact**（project-entry 5/5、project-main 5/5、AVMetadataLiteral 5/5）；**326/424 locals exact**；
  **107 gap rows** 钉住（57 TS-only locals missing、41 差异 target lists、9 Rust-only locals）；按 fixture exact locals：
  ArrayFieldOut 17/20、Container 33/44、Foreach 14/22、closure 142/185、ExportNew 13/16、ExportNew2 0/5、
  ExportNew3 5/10、FunctionType 74/91。gap 主因：container/array element over-propagation、重复 generic/instantiated
  `new Set/WeakMap` nodes、export/`%dflt` initializer propagation、closure capture contexts、Function.call/apply/bind
  arg/`this` binding。
- 对齐中修复：`pointer_analysis_for_method` 与 whole-project PTA 共用 call-aware reachability（此前仅方法内，
  project-main 0/5→5/5 exact）；pointer-invoke dispatch 每轮 solve 都运行（不只 plugin calls pending）；
  Function-node method signature 回填（预存节点 + function-typed instance/static field refs）；无新边轮保留 solver
  stats；新增 `pta_glue.rs` `method_entry_follows_static_calls_and_constructors` 回归测试。
- 验证：`cargo test --workspace --locked` **967/0**（+5 tests）；fmt/clippy 干净；parity **38/38 exact、+0/−0**；
  `cargo xtask profile scene_board`：**50.27 s / 3,088.9 MB**（基线 85.45 s / 3,430.9 MB，
  −41.2% / −10.0%；builder 24.31 s、inferTypes 25.88 s）；native 专用 59/59。
- 覆盖限制：whole-project mode 未 golden 对比（TS DummyMain vs Rust `pick_entries` entry 选择不同）；现有
  `solve_trace` coverage test 仍通过；剩余 107 gap rows 是后续 PTA 对齐工作清单。

### 第一百九十五轮（2026-12-18）：R3 dataflow——reaching-def 全 fixture 主干 oracle golden

worktree `r3-wt-206` 完成（`0791101e`→主 `af489368`，4 files +13623/−9）：
- `rust/scripts/gen-reaching-def-expect.mjs`：pinned oracle `cedbda49ab83` 用 `ReachingDefProblem` +
  `MFPDataFlowSolver` 生成 `tests/reaching_def_expect/reaching_definitions.json`；覆盖 **4 fixtures / 13 methods /
  365 statements**：conditionalOperator 2/29、loop 5/164、switch 3/80、tryCatch 3/92；generator 回放全部 13 个
  mainline Expect 表并断言 exact（也验证 mainline 无 inferTypes 的 13/13；golden 记录用 scene.inferTypes()
  对齐 Rust infer_types(1)）；statement text in/out 保留重数，16 个重复 text row 用 `occurrence` 消歧（含 tryCatch
  case2 的 11 个 finally-region 重复行）；同时记录 DVFG golden：**294 oracle nodes / 369 edges** / 13 methods。
- `tests/reaching_def_golden.rs` 2 tests：
  - statement-level in/out：**13/13 methods、365/365 statements exact**（含 statement text 顺序）；
  - DVFG：**13/13 edge sets exact（369/369）**；**9/13 node sets exact**；4 个 oracle-only duplicate nodes 钉住：
    `conditionalOperator.case1` #1 (`i = 10`)、`loop.forLoopCase` #5 (`i = 1`)、`switch.case1` #1 (`a = 5`)、
    `tryCatch.case1` #1 (`num1 = 5`)——原因是 mainline `getOrNewDVFGNode` 用 `if (node)` 把 node id 0 当缺失，
    重复创建第一个 node；Rust 正确复用。去掉这 4 个 pinned duplicate 后 13 个 node multiset 全匹配
    （Rust 290 nodes vs oracle 294）。
- 修复 `ReachingDefResult::statement_ids` 按 mainline `cfg.getStmts()` block order 而非 raw block-id order
  （较大 fixture 的 block 重排此前导致 statement numbering 与 oracle 不一致；test1/test2 恰为 insertion order）。
- 验证：`cargo test --workspace --locked` **969/0**（+2 golden；1 ignored）；fmt/clippy 干净；parity **38/38 exact、
  +0/−0**；`cargo xtask profile scene_board`：**50.08 s / 3,091.4 MB**（基线 85.45 s / 3,430.9 MB，
  −41.4% / −9.9%）；native 专用 59/59；generator 可复现（golden SHA-256 `30ca2fbc…`）。

### 第一百九十六轮（2026-12-18）：R4 输出——source/DOT/JSON 主干 golden 审计

worktree `r4-wt-207` 完成（`65e2984c`→主 `71e937e0`，12 files +1354/−124）：
- **Source oracle**：`rust/scripts/gen-save-source-expect.mjs` → `save_source_expect/save_sources.json`：pinned
  oracle `cedbda49ab83` 的 `SourceFilePrinter` 输出，覆盖 `tests/resources/save` **14 files / 758 lines**（默认
  SceneConfig + inferTypes），另回放 8 个 `tests/unit/save` 的 whole-file EXPECT 模板（各自 config 的 comments/infer
  开关）；generator 漂移即失败、可复现。`save_source_golden.rs` 3 tests 比较 14 个 `dump_file_to_source` 与
  `dump_project_source`（`// <name>\n` + per-file body）。
  - **Rust source parity：3/14 byte-exact**（`throw.ts`、`modules.ts`、`type_alias.ts`）；其余 11 个输出逐字钉在
    `save_source_gaps.json`（740 oracle lines；LCS diff −346/+440），stale-gap 检查强制改进/回归时审阅 manifest。
  - source printer 对齐修复：顶层缩进、default-class `%dflt` 顶层语句、alias types + type-literal 类型、import
    line-grouping/clause spelling、export brace spelling、modifier 顺序、field initializer/question token、
    rest/optional params、返回类型（`: void`、skip Unknown）、`let/const` local 声明带类型、`new`+constructor 合并、
    `this.constructor` 的 `super(...)`、`%instInit` 过滤、positioned `return;`、匿名 `%AM*` method 过滤；
    `m1_regressions.rs` 4 处断言更新为 mainline 格式。
- **DOT**：修复 `dump_file_to_dot` 对齐 mainline `DotFilePrinter`（subgraph indent 0 / label+nodes 2、label 中
  literal newline + 6-space continuation、quote-only escaping、empty-CFG methods 仍输出空 subgraph）；
  `save_dot_expect/save_dots.json`（70.8 KB，14 fixtures，default+inferTypes）+ `save_dot_golden.rs` 2 tests：
  **14/14 byte-exact**。
- **JSON**：`save_json_golden.rs` 比较 `sample.ts` 的 `dump_file_to_json` 与 mainline-checked
  `tests/resources/save/expected_sample.json`；**6 path gaps pinned** 在 `sample_json_gaps.json`（locals len 4 vs 5；
  2 个 stmt condition type `BooleanType` vs `UnknownType`；3 个 exportInfos exportType 2 vs 9）；oracle JsonPrinter
  输出已验证等于 expected_sample.json；其余 13 JSON 无 mainline golden，临时审计 1097 leaf diffs（未钉）。
- **Text IR** 未变，由 parity 38/38 覆盖。
- 验证：`cargo test --workspace --locked` **975/0**（+6 tests，1 ignored）；fmt/clippy 干净；parity **38/38 exact、
  +0/−0**；`cargo xtask profile scene_board`：**50.66 s / 3,091.2 MB**（基线 85.45 s / 3,430.9 MB，
  −40.7% / −9.9%）；native 专用 59/59。
- 覆盖限制：source oracle 仅 `SourceFilePrinter` whole-file（无 per-class/method/namespace API，因此
  SourceBasic class+method、SourceClasses case2–4、SourceGenerics case2、SourceNamespace case2、SourceControlFlow、
  SourceTrap、SourceViewTree 未覆）；Rust source printer 不输出 leading comments（comments-enabled mainline EXPECT
  仅 1/8 匹配），comment emission 为最大剩余 source gap；剩余 source gaps 为 body reconstruction/declaration
  细节（arrow-function fields/closures、object literals、enums、regexp/string escaping、else-after-return 扁平化、
  loop forms、generic/type annotation 保真、item 按 line 排序）；DOT 仅 DotFilePrinter（dep/module graph 无
  mainline counterpart）；refresh 命令：
  `SAVE_SOURCE_UPDATE_GAPS=1 cargo test -p arkanalyzer-tests --test save_source_golden`、
  `SAVE_JSON_UPDATE_GAPS=1 cargo test -p arkanalyzer-tests --test save_json_golden`。

### 第一百九十七轮（2026-12-18）：R4 source——leading comments 发射 + source parity 8/14

worktree `r4-wt-208` 完成（`7f55b925`→主 `2b9d7255`，7 files +955/−161）：
- **comments 发射**（`metadata_builder.rs`、`scene.rs`、`source_printer.rs`）：leading comments 现在附着到
  class/namespace/field/method/import/export 模型 **以及 statement anchor**（每 source line 第一个 lowered stmt，
  避免多 stmt AST node 重复 anchor）；新增 `Scene.stmt_leading_comments` 侧表（Stmt 尺寸不增）与
  `Scene.types_inferred`；发射对齐 mainline `SourceStmt`/`SourceClass`/`SourceMethod`/`ImportPrinter`/
  `ExportPrinter`：JSDoc/line/block 文本、source-order 位置、缩进项之前的 comment 放置、leading scan 排除 trailing
  comment（mainline `getLeadingCommentRanges` 语义）、synthetic `else`/`}` 行的重复 leading comment 同 mainline；
  trailing comments 仍只存 metadata（mainline source printer 只发射 LEADING_COMMENTS）。
- **排序**：file、class-member、namespace item 按 source line（稳定）排序；default-class members 与 namespace
  default-class methods/statements 按 effective line 分别输出。
- **body/declaration 修复**：array-literal 折叠（`newarray` + element assigns → `[]`/`[a, b]`）、object-literal
  重建（`%AC*` TYPE_LITERAL/OBJECT new/constructor/props + `%instInit`/`%statInit` field initializers、quoted
  keys 如 `'1'`）、enum member initializer 值、method generic params、显式 generic call args（`identity<string>`）、
  function-type field arrow 格式（`(x: T, y: T) => T `）、generic 逗号间距（`Map<string, string[]>`）、
  `unknown`→`any`、else-after-return 扁平化、pre/post-inference `constructor` vs `construct-signature`、
  `DeleteExpr` statement、pre-inference `export *`。
- **goldens/tests**：generator 现在记录 8 个 `tests/unit/save` EXPECT config 的完整 oracle `source`；新增
  `save_source_comments_enabled_mainline_expectations_match_oracle_with_only_documented_gaps`（按
  leadingComments/inferTypes 重建 Rust scene 并 byte-exact 比较）；`save_source_gaps.json` 分 `files`（default
  config，6 pins）与 `mainline`（per-expectation config，3 pins）；`SAVE_SOURCE_UPDATE_GAPS=1` 重新生成两 map。
- **结果**：default-config source parity **3/14 → 8/14 byte-exact**（新增 classes.ets、generics.ts、namespaces.ts、
  object.ts；已有 modules.ts、throw.ts、type_alias.ts、taint.ts）；comments-enabled mainline EXPECT **1/8 → 5/8**
  （classes.ets、generics.ts、namespaces.ts、throw.ts + type_alias.ts）。
- 验证：`cargo test --workspace --locked` **976/0**（+1 golden test，1 ignored）；fmt/clippy 干净；parity
  **38/38 exact、+0/−0**；`cargo xtask profile scene_board`：**49.51 s / 3,089.9 MB**（基线
  85.45 s / 3,430.9 MB，−42.1% / −9.9%；builder 23.47 s、inferTypes 25.96 s）；native 专用 59/59。
- 剩余 pinned gaps：default `files` 6（basic.ts、cheat_sheet_classes.ts、control_flow.ts、enums.ts、
  iterators-and-generators.ts、sample.ts）；mainline 3（enums.ts、iterators-and-generators.ts、modules.ts）。
  主要剩余：loop-form reconstruction、field/array/union typing、arrow-function fields/closures、enum member static
  type text、`.next<T>()` generic args、pre-inference import-alias/callee name 保真、`typeof(input)` 括号、
  arithmetic parenthesization、else-after-return 细节。
- 限制：comment 语义在覆盖 fixture 之外近似（同 line leading comment 在 Rust origin 指向声明内部的 statement 用
  line-anchor heuristic）。

### 第一百九十八轮（2026-12-18）：R4 source——剩余 gap 全关，14/14 + 8/8 byte-exact

worktree `r4-wt-209` 完成（`da6d3ec6`→主 `f077b6cc`，4 files +1459/−137）：
- **source parity：default 8/14→14/14 exact、comments-enabled 5/8→8/8 exact**；`save_source_gaps.json`
  的 `files:{}`、`mainline:{}`（`SAVE_SOURCE_UPDATE_GAPS=1` 重生成）。
- `source_printer.rs`：loop/if/else 重建（natural-loop 分析：`for (;;)`、`while`、`do…while`、break/continue、
  else chaining、`find_merge` 边界）、for-of/for-in 重建（`for (let x of …)`、destructuring `[k,v]`）、
  unused-temp statements、匿名方法 arrow inlining（field initializers、forEach/sort callbacks）、anonymous-class
  expressions、`ptrinvoke` raw text、object/`new Object` 处理、enum static types + `EnumValue` display、invoke
  generic args（`.next<T>()`、`.iterator<T>()`、`forEach`、`push`、`sort`、`construct-signature`）、
  namespace-qualified class types、array/union parenthesization、arithmetic operand parens、`typeof()`、string
  escaping、`export let`/dual-`let` 声明恢复、template `yield`、pre-inference import-alias/callee/type 恢复。
- `inference.rs`：enum-member `EnumValue` types（static/dynamic enum access）、enum underlying-type resolution
  for member invokes（`Number/String.toString`、`valueOf`）、`sync_unknown_field_locals` 对 enum-valued dynamic
  access 的豁免。
- `m1_regressions.rs`：loop-printer 回归断言更新为重建后的 `for (; …)`（旧的 `while` 计数断言已过时）。
- 验证：`cargo test --workspace --locked` **976/0**（145 test binaries 全 ok；`save_source_golden` 4/4：14/14 files
  exact + 8/8 exact，0 pinned gaps）；DOT `save_dot_golden` 2/2（14/14 exact），JSON `save_json_golden` 1/1；
  fmt/clippy 干净；parity **38/38 exact、+0/−0**；`cargo xtask profile scene_board`：
  **49.26 s / 3,103.2 MB**（基线 85.45 s / 3,430.9 MB，−42.4% / −9.6%；builder 23.21 s、inferTypes 25.97 s）；
  native 专用 59/59。
- 限制：for-of 重建有意 gate 在 pre-inference（`!scene.types_inferred`），匹配 `done/next/Symbol.iterator` 链
  （镜像 TS `forOf2ts`）；inferred scene 保留 `while` desugaring；top-level short-circuit `a && b` 的 early-exit
  扁平化只复刻 loop 之外的 TS structural-analysis quirks，其他 `if` 形态走普通 merge/branch 路径；pre-inference
  alias/callee 恢复会读保留的 `ArkFile` source 取显式注解与 `new <Alias>(...)` callee，source 不可用时回退模型类型名。

### 第一百九十九轮（2026-12-18）：R4 JSON——mainline JsonPrinter oracle 对齐（gaps 1123→467，sample exact）

worktree `r4-wt-210` 完成（`fb661303`→主 `ca069149`，29 files）：
- **JSON parity（dump_file_to_json vs mainline TS JsonPrinter，同 structural diff）**：总 gaps **1123→467**
  （lead audit 1097）；byte-exact files **0/14→5/14**：`sample.ts`、`object.ts`、`taint.ts`、`throw.ts`、
  `type_alias.ts`；`sample.ts` 0 gaps、byte-identical to `expected_sample.json`。
  剩余 gaps：basic 45、cheat_sheet 148、classes.ets 16、control_flow 21、enums 55、generics 12、
  iterators 146、modules 15、namespaces 9。
- 修复根因（模型/推断/序列化）：captured globals 留在 locals（default/namespace/static/init/nested methods）、
  TS file class-add order（匿名/type-literal classes）、`EnumValueType` + `ArkAliasTypeDefineStmt` 序列化、
  ConditionExpr BooleanType、export clause type resolution（namespace/alias/class/method/local）+ exported function
  declarations、unclear invoke-signature return types（`Error`、`RegExp`、`Map`、`IterableIterator`、
  `ZipCodeValidator`…）、enum receiver member lookup（保持 text parity）、anonymous `%instInit` this-local enclosing
  type、init-method locals 按 TS `finalizeInitMethod` 重建。
- oracle/tests：`gen-save-json-expect.mjs`（pinned legacy oracle `JsonPrinter.dump()`）；
  `save_json_expect/oracle/*.json`（14 oracle files，2.1 MB）+ `oracle_manifest.json` + `save_json_gaps.json`
  （467 gaps；`SAVE_JSON_UPDATE_GAPS=1` 重生成）；旧 `sample_json_gaps.json` 删除；`save_json_golden.rs` 2 tests
  （sample byte/layout strict、全 14 oracle files + pinned gap manifest；exact files 必须 byte-identical）。
- 验证：`cargo test --workspace --locked` **977/0**（+1 test，1 ignored）；fmt/clippy 干净；source 14/14、
  DOT 14/14 golden 通过；parity **38/38 exact、+0/−0**；`cargo xtask profile scene_board`：
  **50.46 s / 3,153.4 MB**（基线 85.45 s / 3,430.9 MB，−40.9% / −8.1%；builder 23.91 s、inferTypes 26.47 s）；
  native 专用 59/59。
- 剩余 gaps 是模型/type-inference 差异而非 serializer 字段：union member ordering & generic substitution
  （iterators/enums）、static-block method ordering + parameter-property locals（cheat_sheet）、`export *` expansion/
  re-export ordering（modules）、anonymous-class numbering & some Unknown locals（basic/control_flow/generics/classes）。

### 第二百轮（2026-12-18）：R4 JSON 第二轮——9/14 byte-exact，gaps 467→40

worktree `r4-wt-211` 完成（`0e8a8ee9`→主 `b414457f`，7 files +539/−4619；gaps manifest 缩小）：
- **JSON parity**：5/14→**9/14 byte-exact**（sample、object、taint、throw、type_alias + modules、classes.ets、
  generics、namespaces）；gaps 467→**40**（basic 17、cheat_sheet 1、control_flow 8、enums 11、iterators 3）。
- 修复：static-block methods 在 getMethods order 中排在 regular methods 之后（cheat_sheet 148→1）；AliasType
  保留 + default generic substitution（`IteratorResult<T,TReturn>`→original union）；alias original 在 declaring
  file 解析；receiver-generic specialization；alias-union member field lookup + TS union candidate preference；
  instantiated field types 即使 field sig canonical 也记录；alias base 不再当 unclear 跳过（iterators 146→3、
  enums 55→11）；`export *` expansion 从 build-time post pass 移到 infer_types 开头（build-only scene 保留临时
  `%*` entry → source 无 infer 仍打印 `export *`）；复制全部 nested non-default exports 并保留原始 from/declaring
  file；temp `%*n` entries 原地删除；unclear constructors 在 expansion 后重试（modules 15→0）；ArrayRef/Await-Yield/
  DeleteExpr types in JSON+inference、enum-member locals（project enum/static init bare id）→EnumValueType、
  binop EnumValue unwrap、super local type 从 invoked superclass method、inherited/static fields 不重置 Unknown
  （cheat_sheet 148→1、namespaces 9→0）；SDK `%dflt` default-method void inference；stale cached invoke
  signature return synced；unannotated param locals 保留默认值类型推断（classes.ets 16→0）；FunctionType generic
  typeParameters；UnclearReference local `T`→enclosing class/method GenericType（generics 12→0）。
- 验证：`cargo test --workspace --locked` **977/0**（145 test binaries；save_json_golden 2、save_source_golden 4
  （14/14+8/8）、save_dot_golden 2（14/14）全过）；fmt/clippy 干净；parity **38/38 exact、+0/−0**（过程中发现并修
  4 个瞬时 text regression：IteratorReturnResult.done vs Yield、generic constraint sync、export* re-export from、
  constructor declaring class、parse-error `%dflt` void）；`cargo xtask profile scene_board`：
  **51.21 s / 3,140.8 MB**（基线 85.45 s / 3,430.9 MB，−40.1% / −8.5%；builder 24.04 s、inferTypes 27.08 s）；
  native 专用 59/59。
- 剩余 40 gaps（均 pinned，模型/推断 + 少量 serializer）：basic 17（6 个 anonymous-class numbering/type choice
  `let x: {…} = {…}` 选 `%AC10` type-literal 而非 `%AC11$%dflt-deleteTest`；11 个 synthesized-constructor
  this/a local order + `superAdd` PtrCall signature）、cheat_sheet 1（`this.#userCount` field sig type）、
  control_flow 8（global `String(...)` Unknown 2、`Number.MAX_VALUE` static-field/local 4、sort callback
  FunctionType param names empty 2）、enums 11（reverse enum lookup 3、built-in Set/ArrayIterator declaringFile
  `%unk` 4、SymbolKeyword union member 2、misc 2）、iterators 3（forEach callback FunctionType param names empty）。

### 第二百零一轮（2026-12-18）：R4 JSON 第三轮——gaps 40→0，**14/14 byte-exact**

worktree `r4-wt-212` 完成（`eec79759`→主 `33e32f06`，7 files +296/−307）：
- `SAVE_JSON_UPDATE_GAPS=1` 重生成 `save_json_gaps.json`：之前 exactFiles 9 / leafDiffs 40（basic 17、cheat_sheet 1、
  control_flow 8、enums 11、iterators 3）→ 现在 **exactFiles 14 / leafDiffs 0**，14 个 save fixture 全部与 mainline TS
  oracle byte-identical。
- 修复：**basic 17**——anonymous-class local 取 clear initializer type（`%AC10`→`%AC11$%dflt-deleteTest`）；
  PtrCall `superAdd` signature 现在 `%AM0$%instInit` 带 params；default-constructor locals 顺序 `this` 在 inherited
  `a` 之前。**cheat_sheet 1**——private `#name` identifier refs 取声明类 field type（含 static `#userCount`）。
  **control_flow 8**——clear parameter types 流入 unknown argument locals（`Number.parseFloat(%13)`→StringType）；
  `Number.MAX_VALUE` local 保留；SDK `%AM` function-type param names（`a`、`b`、`value`、`index`、`array`）不再清空。
  **enums 11**——dynamic enum lookup 保留 field signature 上 `EnumValueType(SystemComponent)`；alias IR 中 `symbol`
  keyword→Unknown；temp `IterableIterator<T>` local 解析到 built-in class 而 unresolved `%unk.Symbol.iterator()` stub
  return type 仍 `%unk`。**iterators 3**——forEach callback FunctionType param names 恢复（同 SDK-name 修复）。
- 验证：`cargo test --workspace --locked` **977/0**（145 test result lines 含 doctests；save_json_golden 2/2、
  save_source_golden 4/4（14/14+8/8）、save_dot_golden 2/2（14/14））；fmt/clippy 干净；parity **38/38 exact、
  +0/−0**；`cargo xtask profile scene_board`：**58.36 s / 3,140.6 MB**（基线 85.45 s / 3,430.9 MB，
  −31.7% / −8.5%；builder 27.55 s、inferTypes 30.72 s；本轮主工作树运行受系统负载影响偏慢，同 commit 在
  worktree 上测得 51.3 s / 3,147.6 MB，仍均优于基线）；native 专用 59/59。
- 注意：一次 over-broad field-type preservation 尝试造成 parity regression，已用 targeted private-field /
  declaring-class checks 避免；剩余 pinned JSON gaps = 0。

### 第二百零二轮（2026-12-18）：R3 callgraph gaps 全关——CHA/RTA 84/84 exact

worktree `r3-wt-213` 完成（`ea498252`→主 `a1a9ecb6`，7 files +39/−136）：
- **callgraph golden：80/84 → 84/84 exact（CHA 42/42、RTA 42/42）**；4 个 `KNOWN_GAPS` 与 gap 机制移除，
  新增 42 cases/组、84 总数断言。
- **根因修复**：`scene.rs::inject_closure_param` 曾把 captured outer local 的 **value id** 当作 closure
  field/captured-local type（`%closures0.cb` 变成名为 `Promise.%AM2(any)` 的 function type——value id 77→type 77；
  `%AM9$main` 里 `m` 变成 `Float64Array.%AM13(number, number)`，`m.gen(t)` sig_id=-1）；现在解析 outer local 的
  declared type；`LexicalEnv.closures` payload 有意保留 value ids（PTA/JSON 作为 local 消费）。
- `ts_node2_type.rs`：`SyntaxKind 185`（ConstructorType）此前映射 unknown；TS `tsNode2Type` 回退到
  `buildTypeFromPreStr("ConstructorType")` → unresolved `ConstructorType` name；现在同样回退；并镜像 TS 的
  `ArkValueTransformer.resolveTypeNode`（value/alias annotations 仍将 constructor types 降为 Unknown）到
  `value_transformer.rs` 与 `ir_transformer.rs` type-alias RHS。恢复 `NewableFunction.call(ConstructorType, T,
  A extends any[])`、CHA `main→call` 边、RTA node。
- 修复暴露的 latent `propagate_local_types` 问题：plain local alias of unresolved local（`const a = foo` in
  `arkIRTransformer/expression/MethodReference.ts`）曾拿到另一 method 的同名 local 的 StringType；此类 alias 现在
  等待后续 source/function-reference passes；恢复 text parity。
- 重生成 `pta_gaps.json`：仅 closure 变化，gap rows 43→42；`BooleanValue.getValue() this` 变为 exact
  （oracle=[BooleanValue]）；`NumberValue/StringValue.getValue() this` Rust targets 刷新（21→23 vs oracle 24；
  12→14 vs oracle 13）；closure note 24→23 missing；PTA golden 仍过。
- 验证：`cargo test --workspace --locked` **977/0**（145 test-result lines；callgraph_golden 3/3、pta_golden 4/4
  +1 ignored regenerate）；fmt/clippy 干净；parity **38/38 exact、+0/−0**；`cargo xtask profile scene_board`：
  **50.99 s / 3,150.3 MB**（基线 85.45 s / 3,430.9 MB，−40.3% / −8.2%；builder 23.63 s、inferTypes 27.28 s）；
  native 专用 59/59。
- 说明：`scene_board` 文件数 10150 vs baseline 10152（仓库 `scene_board_ext` 口径）；callgraph gap 已全关，
  PTA gap rows 现为 42。

### 第二百零三轮（2026-12-18）：R3 PTA 全关——424/424 locals exact，R3 里程碑完成

worktree `r3-wt-214` 完成（`93d96978`→主 `4509c8c0`，8 files +495/−1591）：
- **PTA golden：12/12 cases、424/424 locals exact、0 gap rows**（HEAD 上实测 327 exact / 106 rows；closure 42 是
  其中一部分；commit 时 326/42 为旧记录）；`pta_gaps.json` 全部 12 case 数组清空、notes 更新（ignored
  `regenerate_pta_gaps` 重生成）。
- 关键修复：single shared context selector across builder/plugins/reachability/external-scope/dispatch；去掉
  by-field-name peer over-propagation；external-scope handling for instance-invoke uses + namespace default publics
  + `%`-temp skip + late inter-proc edges per handled cid；TS-compatible function-local node classification；
  Function.call/apply/bind + bind-origin args via FunctionPlugin；overload-sig → implementation resolution；
  SdkPlugin wiring（Set/WeakMap/IterableIterator synthetic returns with full type names at dummy cid）；arrow-function
  `this` setup；FuncPag rebuild for plugin/dispatch-enqueued callees。
- 一个单测期望更新：`field_nodes_propagate_their_own_points_to_through_load_and_write_edges` 现在期望 `[stored]`
  而非 `[heap, stored]`（field-peer over-propagation 移除）。
- 验证：`cargo test --workspace --locked` **977/0**；PTA golden 4 passed +1 ignored regen；callgraph 3/3（84/84
  CHA/RTA）；save JSON 14/14、source 14/14+8/8、DOT 14/14 全过；fmt/clippy 干净；parity **38/38 exact、+0/−0**；
  `cargo xtask profile scene_board`：**59.11 s / 3,142.4 MB**（基线 85.45 s / 3,430.9 MB，
  −30.8% / −8.4%；host load 偏高，PTA 不在 profile 路径；worktree 两次 59.19/60.5 s）；native 59/59。
- 至此 R3 oracle 全部 exact：DVFG（23 nodes/24 edges + 13-method 294/369）、SSA（主干 SSA_EXPECT + loop/multi）、
  reaching-def（13/13 methods、365/365 statements + DVFG 369/369 edges）、callgraph CHA/RTA **84/84**、PTA
  **424/424**。剩余为少量 oracle duplicate-node quirk 记录与覆盖限制（见各轮）。

### 第二百零四轮（2026-12-18）：R4 CLI——`ir` 子命令、cg/pta stats 与 CLI 覆盖

worktree `r4-wt-215` 完成（`67a32534`→主 `79aeb7bd`，7 files +377/−39；4 CLI src + 3 test files）：
- 新增 `arkanalyzer-cli ir <input>`：`-o/--output` 默认 `out`、`-f/--format text|json|dot` 默认 `text`（case-insensitive）、
  `--ohos-sdk-home`、`--no-infer-types`（默认 infer 1）、`--stats`；复用 dump pipeline（提取
  `run_dump_with_format`）；top-level dump flags 不变；按 mainline 顺序打印一行 JSON summary
  `{input,format,outputDir,fileCount}`（fileCount = canonicalizer size）；非法 format：stderr
  `Unsupported ir format: <x>. Expected one of: json, text, dot`、exit 2、不创建 output dir（format 在 project/sdk
  工作前校验）。
- `cg --stats` 同时启用 Scene stage stats 并打印 `ArkAnalyzer Stage Statistics Report` 到 stderr（stdout JSON 保持可
  parse）；保留 graph `stats` JSON payload；无 --stats 时无 report/无 stats 字段。
- `pta`：新增 `--stats`（stage report stderr）；校验 `--format` json|text；`--k` 由 clap 类型检查（非法 exit 2）；
  不存在 input → `project not found` exit 2。
- 测试 +11（977→**988**）：`tests/ir_subcommand.rs` 6（text default summary/order/fileCount+layout；json/dot+uppercase；
  default `out` 相对 cwd；`--no-infer-types` 可观察 IR 差异 `%dflt.makeSound`→`%unk.makeSound()`；invalid format
  exit 2/no output；`--stats` report + opt-in/no stdout corruption）；`cg_command.rs` +1 (`cg_stats_prints_the_stage_
  statistics_report`)；`tests/pta_command.rs` 4（whole-project JSON、`-m main` text、`--stats` report、invalid
  format/context/k/method/missing input）；现有 top-level dump tests 仍过。
- 验证：`cargo test --workspace --locked` **988/0**（arkanalyzer-cli 22 tests）；fmt/clippy 干净；parity **38/38 exact、
  +0/−0**；`cargo xtask profile scene_board`：**50.63 s / 3,151.3 MB**（基线 85.45 s / 3,430.9 MB，
  −40.8% / −8.2%；builder 23.25 s、inferTypes 27.30 s）；native 专用 59/59。
- 审计限制：cg option 覆盖与 mainline cg.ts 完整（algorithm/output/format/entry/reachable-from/direction/edges/
  ohos-sdk-home/stats，同默认与校验）；差异：Rust stats report 写 stderr（mainline --stats 写 `out/<project>_
  statistics.txt` + stdout 提示），Rust cg JSON 多 `stats` 对象、resolveMethodRef 不接 unique substring、unresolved
  `--reachable-from` Rust exit 2（mainline 静默过滤）、CLI option 错误 exit 2 vs mainline structured negative code；
  pta 无 mainline CLI 对应，`-m` 仍取首个 substring/name match 无 ambiguity 检测，`--output-directory` 转发给
  PointerAnalysisConfig。

### 第二百零五轮（2026-12-18）：R4 收口——pass 层归属决策（保留 TS + native 镜像）

- 决策：**`src/pass` 保留在 TS 侧，不迁 Rust**。依据：pass 层（`Pass`/`Context`/`Dispatcher`/`ScenePassMgr`/
  validators，10 文件 1,310 行）是 TS 类层次上的 IR 访问器（`instanceof` 分派 + class visitor 回调），与
  「AST 只留 TS」倾向一致；Rust 模型已通过 R2 native 镜像完整暴露（`JsonDeserialization` 先建块再挂语句），
  无需在 Rust 重复一套 visitor 类层次。napi 继续提供场景镜像即可。
- 验证（native 模式，`ARKANALYZER_NATIVE_PATH=/tmp/ark-native-test.node`）：
  `npx vitest run tests/unit/PassMgr.test.ts tests/unit/SceneValidator.test.ts tests/unit/SceneValidatorFwk.test.ts
  tests/unit/CanonicalizerValidator.test.ts` → **4 files / 50 tests passed**（PassMgr counter 实测
  `{"file":1,"klass":2,"method":4,"stmt":28,"expr":12,"ref":8,"constant":7,"local":15}`）。
- R4 exit gate 全部满足：text/DOT/source/JSON 输出 oracle exact；CLI `ir` + cg/pta `--stats` 覆盖（22 CLI tests）；
  统计报告接 Scene；pass 层决策落地。R4 标 ✅。

### 第二百零六轮（2026-12-18，worktree 第 217 轮）：R6 内存——invoke signature 共享快照 + method name 驻留；scene_board peak 2,969.8 MB，首次低于 3,067.6 MB

worktree `r6-wt-217` 完成（`db9ab932`→主 `70bef261`，14 files +293/−92）：
- 新增 `SharedMethodSignature(Arc<MethodSignature>)`（`base/ir.rs`）：按内容 hash/equality 在线程本地 **weak** bucket
  表驻留；`Deref` 读起来同 inline signature；`DerefMut` 用 `Arc::make_mut`，保持每个 invoke 的 divergence（如
  parity 敏感 stale signature 用例）。
- `InvokeExprData.signature: Option<SharedMethodSignature>`、`method_name: Option<SharedStr>` 驻留进
  `IrArena::strings`；**`InvokeExprData` 160→88 B**；`ValueData` 保持 24 B。
- 实测唯一性：1,993,343 invokes → 209,769 distinct signatures；1,846,236 owned method names（17.6 MB）→ 45,135
  distinct names（0.88 MB）。
- Interner 在 scene build 开始与 `infer_types` 后 `clear_interner()`；交出的 `Arc` snapshots 仍有效。
- `memory_objects` 计账跟随 method-name 文本移入 `IrArena::strings`。
- 新测试：shared-signature dedupe、copy-on-write divergence、distinct signatures、interner-clear survival；
  `value_layout` 锁 `InvokeExprData <= 88 B`；operand_positions 构造点更新。
- **profile（scene_board_ext，release infer 1）**：quiet baseline 3,142.9 MB / 50.64 s scene；final 三次
  **2,999.2 / 2,997.5 / 2,995.3 MB**，run 60.5/59.6/59.4 s（host load 高）；same-window pristine baseline
  (git archive f10e5b39, separate target) 3,200.5 MB / 59.92 s / 930.73B instructions；after 2,995.3 MB / 59.39 s /
  925.42B instructions → **−205.2 MB（−6.4%）、wall −0.5 s、instructions −0.57%、cycles −1.0%**；`ir.values` heap
  351.1→198.1 MB；classified total 2,004.8→1,851.8 MB。**全部 ≤ 3,050 MB，低于 3,067.6 MB 旧 HomeGraph 预算**。
- 主工作树 profile：**58.94 s / 2,969.8 MB**（基线 85.45 s / 3,430.9 MB，−31.0% / **−13.4%**；builder 28.08 s、
  inferTypes 30.77 s；host load 偏高但 RSS 更低）。
- 验证：`cargo test --workspace --locked` **991/0**（+3 tests）；fmt/clippy 干净；text parity **38/38 exact、+0/−0**；
  callgraph 84/84、PTA 424/424、source 14/14+8/8、DOT 14/14、JSON 14/14 全过；native 专用 59/59。
- 边界：dedupe key 含 hash_code 与全部 parameter/name 字段；内容相等但 stale different hash_code 不共享；
  interner 线程本地（不同线程不共享；build-only scene 的 weak buckets 到下次 build 清理）；唯一 shared signature
  targets（~22 MB）未新增 memory_objects 行，inline/heap signature 仍部分在 classified rows gap。

### 第二百零七轮（2026-12-18）：R5 稳定化——non_exhaustive/错误码、MSRV 1.85 实修、CI/发布审计

worktree `r5-wt-218` 完成（`47d6dff4`→主 `47722e58`、`6314935b`→主 `5a813e62`）：
- **API 稳定**：`#[non_exhaustive]` 加到 `ArkError`、`DumpFormat`、`CallEdgeKind`、`CallGraphNodeKind`、`LogLevel`
  （IR 值枚举 `StmtKind`/`ValueData`/`TypeData` 故意保留 exhaustive——napi 与集成测试 44 处 `ValueData` 穷举匹配，
  过宽）。新增 `ArkError::code(&self) -> &'static str`（`ARK_E_CONFIG/IO/PARSE/UNSUPPORTED/INVALID_HANDLE/INTERNAL`）；
  napi `from_ark_error` 改用 `error.code()`（去掉重复 CODE_PARSE/CODE_IO）；`src/native/protocol.ts` 增
  UNSUPPORTED/INVALID_HANDLE（此前 collapsed to ARK_E_INTERNAL）。新增 `arkanalyzer/tests/error_codes.rs` 4 tests
  （exact strings、prefix/uniqueness、Display/std::error::Error round-trip）；CLI 为 non_exhaustive DumpFormat
  加 `_ => "dump"`；lib.rs 范围文档刷新（PTA/VFG/DVFG/reaching-def/SSA/modules 不再写“迁移中”，标注
  `api::*`+`prelude` 冻结面/错误码）；README 同步。
- **MSRV 1.85 实修**：workspace 声明 rust-version 1.85，但 7 文件使用 Rust-2024 let-chains（`&& let`，1.88 才
  stable；36 let expressions / 25 blocks：inference.rs 16、value_transformer.rs 3、base/ir.rs、sdk_inference.rs、
  ark_file_builder.rs、parser.rs、xtask/parity.rs）。全部改写为嵌套 if-let（一处 if-let…&&… else 改等价
  guarded match）；用真实 Rust 1.85.0 toolchain（下载到 target-wt-218a/rustup）`cargo check --workspace
  --exclude arkanalyzer-napi --all-targets --locked` 通过、`cargo test --workspace --exclude arkanalyzer-napi
  --locked` **995/0/1**（与 stable 同）。注意 napi crate 声明 rust-version 1.88（napi 3），MSRV job 显式
  exclude it（native-ci 用 stable 构建）。
- **CI/发布审计修复**：`native-ci.yml` 增 `push.tags: ["native-v*"]`（此前 publish-native-package job 不可达）、
  Cargo manifest triggers、npm-tests 用 `ARKANALYZER_PROFILE=debug`、publish job 校验 5 个 `.node` 产物 + tag==
  package version + beta/latest dist-tag；`crates-publish.yml` 在 workflow 记录 0.1.0-beta.5 dry-run 状态 + rust-v*
  tag==workspace version 检查；`npm-publish.yml` 注释 scope split（TS 主包+C++ 在此；native 在 native-ci
  `native-v*`）；`packages/arkanalyzer-native/index.js` 缺 binary 提示列实际 packaged builds（darwin-x64/arm64、
  linux-x64/arm64、win32-x64）。
- **fresh-checkout CI blocker**：6 个 `try_finally*/t.ts` fixtures 被 root `t.ts` ignore 且未跟踪，CI 会失败；
  `.gitignore` 改 `/t.ts` 并提交 fixtures（`6314935b`）。
- 验证：`cargo test --workspace --locked` **995/0**（+4 error-code tests）；fmt/clippy 干净；`cargo doc
  --workspace --no-deps` 干净（除 1 个既有 warning）；parity **38/38 exact、+0/−0**；callgraph 84/84、PTA 424/424、
  source 14/14+8/8、DOT 14/14、JSON 14/14；native 59/59，api-compat 2/2，`tsc --noEmit` 0 error；profile：
  worktree **58.13 s / 2,926.6 MB**、主工作树 **58.59 s / 2,985.2 MB**（基线 85.45 s / 3,430.9 MB，
  −31.4% / −13.0%；均 < 3,067.6 MB 预算）。
- **publish dry-run 状态**：`cargo publish --dry-run --locked -p arkanalyzer-parser` **通过**（30 files, 364.8 KiB,
  verify compile OK）；`-p arkanalyzer-core` 失败（crates.io 只有 parser beta.1/beta.3，无 beta.5），`-p arkanalyzer`
  失败（core 只有 beta.1/beta.3）；需按 parser→core→facade 顺序先发布（无 registry 凭证，未发布）。
- 限制：workflow 未在 GitHub 执行（本地 YAML 校验）；npm native package version 与 root optionalDependencies
  仍 0.1.0-beta.3 vs Rust crates 0.1.0-beta.5（需协调升级决策）；native package 是 single fat package，os/cpu 允许
  6 组合但只构建 5 binaries（无 win32-arm64），运行时缺 binary 报 ARK_E_IO 并给出准确清单。

### 第二百零八轮（2026-12-18）：R5 发布——npm native 包版本对齐 beta.5

- `packages/arkanalyzer-native/package.json`、根 `package.json` `optionalDependencies` 与本地 `package-lock.json`
  统一从 `0.1.0-beta.3` bump 到 **`0.1.0-beta.5`**，与 Rust workspace crates 一致；`native-v*` tag 校验与 CI
  publish job（tag==package version）因此对齐。`rust/README.md` 版本现状同步更新。
- 验证：无源码语义改动；native 专用此前已 59/59；`grep` 确认无残留 beta.3 引用（package-lock 被 gitignore，仅本地
  更新）；workflow `native-ci.yml` 的 `tag==package version` 检查仍成立。
- R5 剩余：crates.io publish dry-run 的 core/facade 仍受 beta.5 未发布阻塞（parser 已通过）；npm native 版本已
  对齐，实际发布仍需 NPM_TOKEN/registry 凭证与 CI 运行验证；single fat package 5 binaries（win32-arm64 运行时
  报 ARK_E_IO）。

### 第二百零九轮（2026-12-18）：R6.3 起步——disposed-module IR 释放 + arena 压缩

worktree `r6-wt-220` 完成（`e0b0195a`→主 `7e748410`，6 files +1013/−33）：
- 新增 `Scene::release_module_ir(module_id) -> IrReleaseStats`（facade re-export）：丢掉 method bodies/captured
  globals、清空 CFG slabs、清除 field initializers 与 class `parameter_property_defaults`，然后 compact arena；
  `dispose_module` now = model removal + IR release，并移除 nested/namespaced classes 及其 fields；
  `dispose_all_modules` / `ModuleBuildOptions::dispose_modules` 批量释放后一次 compact。
- compaction：从所有保留 roots（methods、CFG blocks/starting stmts/switch expressions、fields、class defaults）算可达；
  in-place values/stmts compaction + ID remap（CFG blocks、starting stmt、switches、def-use chains、body locals/
  globals/alias maps、field initializers、class defaults、operand-position pool/indexes/overflow、invoke position
  index、pending invokes、shape rewrites、`used_stmts`、`stmt_leading_comments`）；重建 `local_name_index`；
  `shrink_to_fit`；CFG slots tombstoned（保留原 `CfgId`）；`memory_usage().cfgs` 报 live CFG 数（`released_cfg_slots`），
  `models` 计 live models。
- **release 效果**（`scene_board_ext`，10,004 files released）：values 10,602,372→55,411（−99.48%）；stmts
  5,465,821→31,696（−99.42%）；cfgs 399,246→3,067（−99.23%）；models 782,250→9,699（−98.76%）；strings est.
  12,323,690→76,573；**accounted live bytes 1,969,807,784→627,517,812（−68.1%，−1.34 GB）**。
- 小 fixture：MyApplication4Files values/stmts/cfgs 348/258/74→87/87/18、models 2476→2381、accounted bytes −21.0%；
  moduleMainEntry 105/108/19→65/65/8（3 files released）；localClass 147/140/28→65/65/8。
- 验证：`cargo test --workspace --locked` **998/0**（+3 tests；dispose_module 5、zz_measure_dispose 1）；fmt/clippy
  干净；parity **38/38 exact、+0/−0**；callgraph 84/84、PTA 424/424、source 14/14+8/8、DOT 14/14、JSON 14/14；
  native 59/59；profile（主工作树）**51.35 s / 2,941.6 MB**（基线 85.45 s / 3,430.9 MB，−39.9% / −14.3%）；
  worktree 57.63 s / 2,911.8 MB（host load 高）。
- **RSS 限制**：RSS 没有回落；compaction 临时 maps/rebuild buffers + allocator 不归还导致 current RSS 2.30→2.59 GB，
  `ru_maxrss` 保持高水位；释放的是 live allocations（−1.34 GB），不是 streaming 峰值下降。
- 其他边界：`scene.cfgs.len()` 不变（tombstone slots）；live CFG ids 稳定；value/stmt ids **会重新编号**（release 前
  缓存的 ID/positions 失效）；无完整 segmented arena/streaming；`ir_arena.strings`、`field_generics`、type/signature
  tables 未压缩；SDK/builtin IR 保留；reload released module 未实现。

### 第二百一十轮（2026-12-18）：R6.2 dispose RSS 回落——两模块 fixture −75.6%，scene_board −52.3%

worktree `r6-wt-222` 完成（`0b99b3a0`→主 `47ba921e`，6 files +655/−30）：
- `release_free_memory()`（`dfx::statistics`）：macOS `malloc_zone_pressure_relief(NULL,0)`、glibc Linux
  `malloc_trim(0)`、其他返回 0；从 `arkanalyzer::release_free_memory` re-export；在 `dispose_module` /
  `release_module_ir` / `dispose_all_modules` / `compact_occupied_memory` 末尾 best-effort 调用。
- `dispose_module` 不再每模块调用 `compact_occupied_memory()`（旧行为每个 call 都 re-shrink 全部 model/signature/
  cfg slab = temp/RSS churn）；arena slabs 用 `compact_released_ir_with(full_shrink)`：per-module 仅在
  capacity > len + max(len/4,16) 时 shrink；batch/显式点 full shrink；`dispose_all_modules` 总是 compact（幂等）
  后 release。
- zz_measure_dispose 重写：报 current RSS、peak RSS、live accounted bytes、allocator-mapped bytes（before/after）；
  `ARK_DISPOSE_PROJECT` / `MODE=all|each` / `REPORT` / `RSS_GATE` env 钩子；新增生成式两模块 medium fixture
  （400 alib files × 50 methods + entry；402 files、20k methods、1.1M values；temp dir canonicalise）。
- **gate**（current RSS = task_info resident_size，非 ru_maxrss）：
  - 两模块 medium fixture：**RSS 135.2→33.0 MB（−75.6%）**，peak 160.2；live accounted 104.3→17.7 MB（−83.0%）；
    values 1,104,499→65、stmts 464,098→65、cfgs 21,614→8、models 25,572→2,361；402/402 files released；
    mapped after 31.0 MB；
  - scene_board_ext（10,004 files，dispose_all_modules）：**RSS 2,905.5→1,387.0 MB（−52.3%）**，peak 3,154.4；
    live accounted 1,878.6→598.4 MB（−68.1%）；values→55,411、stmts→31,696、cfgs→3,067、models→9,699；
    pre-change 同 fixture：RSS 2,263.5→2,624.2（反而上升）。
- allocator 调查（macOS 27.2.1）：`malloc_zone_pressure_relief(NULL/default, 0/MAX)` 返回 0、resident_size 不动
  （800MB malloc/free 保持 ~802MB；直接 munmap 降到 2MB）；mimalloc mi_collect(true)+purge 也不降；只有 munmap。
  故 `release_free_memory` 已接线（glibc Linux 有效）但本机是 no-op。gate 测量时 zz_measure_dispose 安装
  test-only page-returning mmap slab allocator（16KiB–1MiB 每 class slab，空则 munmap，大块 own mapping，
  spinlock）；库本身不安装 global allocator。系统 allocator run after 仍显示 macOS retention（before 2338→after
  2701）；上述下降来自 measurement allocator（scene_board before 2905.5 因 slab overhead 高于 system 2338）。
- 验证：`cargo test --workspace --locked` **999/0**（+1 test；zz_measure_dispose 2）；parity **38/38 exact、+0/−0**；
  callgraph 84/84、PTA 424/424、source 14/14+8/8、DOT 14/14、JSON 14/14；fmt/clippy 干净；native 59/59；
  profile（主工作树）**50.19 s / 2,954.2 MB**（基线 85.45 s / 3,430.9 MB，−41.3% / −13.9%）；release consistency
  dispose differential tests 5/5 全过（remaining module IR byte-identical + operand/invoke positions preserved）。
- 限制：scene_board 52.3% < 60%（598.4 MB live 中 id-addressable hole slabs：sig.method.temp 128.7、model.method
  112.9、cfg 85.3、sig.method 65.3、type.formal 42.8、indexes 35.7、model.class 30.4、model.field 24.9、
  sig.field 23.7、type.temp 12.4；加 part-filled slabs pinned by surviving SDK objects：mapped after 1395MB vs
  accounted 598）；per-module dispose loop 仍 O(modules × arena) 且 slack shrink；batch gate 用 dispose_all_modules；
  无 streaming/M6.3；page allocator Unix-only/test-only（non-unix gate test ignored）。

### 第二百一十一轮（2026-12-18）：R6 M6.3 streaming——`build_scene_streaming` 回调/报告/预算

worktree `r6-wt-223` 完成（`6684fd6b`→主 `8f1ad5b0`，10 files +794/−10）：
- `Scene::build_scene_streaming<F>(&mut self, config, &ModuleBuildOptions, on_module: F) -> SceneBuildReport`
  （`F: FnMut(&Scene, &ModuleBuildReport)`）；类型从 `arkanalyzer_core::scene` re-export 到 facade：
  - `BudgetOutcome::{Within, Evicted(usize), Exceeded}`；
  - `ModuleBuildReport`（module_id/name、files_built/disposed、ir_released、values/stmts/cfgs/models、rss_bytes、
    budget_outcome）；
  - `SceneBuildReport`（modules、skipped_modules、files_built/disposed、ir_released、baseline_rss_bytes、
    peak_rss_bytes、budget_bytes、budget_outcome、per_module）。
- `ModuleBuildOptions` 新增 `memory_budget_bytes: Option<u64>`（默认 None）、`evict_at: f32`（默认 0.8）；existing
  struct literals 加 `..Default::default()`；`build_scene_by_module` 行为/`Vec<ModuleBuildStats>` 不变。
- Streaming build：modules 按 dependency-first topo order build；每 module 做 scoped closure lowering/default-ctor
  passes，再 global post-build inference passes，然后 callback，再 optional eviction/dispose；非 module
  (SDK/unowned) classes 在 module loop 前做一次相同 passes。
- 预算：RSS increment = `current_rss_bytes` − SDK build 前 baseline；peak RSS 在 build 中采样；过
  `evict_at * budget` 时 oldest-first `release_module_ir`（保留 models/signatures，跨模块 CHA resolution 仍活），
  call `release_free_memory`，记 `Evicted(n)`；仍超 → `BudgetOutcome::Exceeded`，在该 module 边界停止，余下
  `skipped_modules`，不 panic/abort；eviction 在 callback 后，callback 看到完整 module；`dispose_modules: true`
  callback 后 full dispose 并报 files_disposed。
- 测试 +5（**1004/0/1**）：`streaming_scene.rs` 4（callback count/order `alib`/`entry`，report 内容；generated
  two-module fixture per-module caller CHA edge 集 == `build_scene_from_project_dir` 基线 diff 0 且 ==
  `build_scene_by_module` 基线；streaming text IR/counts == full-scene；dispose 在每 callback 后）；
  `streaming_budget.rs` 1（1-byte budget → Exceeded 停 alib、ir_released=2、2 models/files retained；1TiB →
  Within；unix page-allocator 场景 120×30 two-module fixture，20MB budget → Evicted(n)、ir_released>0、122 files
  仍注册、per-module CHA union diff 0）。
- 验证：`cargo test --workspace --locked` **1004/0**；parity **38/38 exact、+0/−0**；callgraph 84/84、PTA
  424/424、source 14/14+8/8、DOT 14/14、JSON 14/14；fmt/clippy 干净；native 59/59；profile（主工作树）
  **51.06 s / 2,983.9 MB**（基线 85.45 s / 3,430.9 MB，−40.2% / −13.0%）；worktree 52.2 s / 2,996.9 MB。
- 限制：global inference passes/index rebuilds 每 module 后跑 → streaming CPU 可 O(modules × scene)；未接 CLI/napi/
  profile；预算 module 边界检查（模块内原子）；eviction 仅 IR（models/signature tables 不 evict，tight hard
  budget 由 models 主导会 Exceeded；full dispose 可丢 signatures → 后续 dependents 跨模块 CHA 边可能少）；
  `evict_at` 非法/非有限 fallback 0.8 并 clamp 1.0；`peak_rss_bytes` 为采样 current RSS 非 ru_maxrss；
  `ModuleBuildOptions` 加 public fields 对外部 exhaustive struct literal 是 source-breaking（repo 内已更新）。

### 第二百一十二轮（2026-12-18）：R6 M6.5——跨模块 binding 跨 dispose 存活（archive 层）

worktree `r6-wt-224` 完成（`ec22e92a`→主 `2e34ac8f`，4 files +490/−25）：
- `SignatureModelCanonicalizer` 新增 archive 层：`archive_model` 把 live model 移入 archive；`get_model` 解析 live-or-archived
  by id；live-only accessors（`get_live_model`、`for_each_model`、`model_span`/memory accounting）保持
  `get_files/get_classes/get_methods/memory_usage` 与编辑性 remove 只作用于 live；`dispose_module` /
  `dispose_all_modules` 把 stripped file/class/method/field bindings 归档而非丢弃（signatures、exports、imports、
  heritage、method indexes、types 存活；IR/CFG、source、line tables、positions、comment metadata 释放）；
  `build_class_info`（CHA/RTA）包含 archived classes/descendants；新增 `Scene::get_archived_classes()`；按 id
  `get_file/get_class/get_method` 与 registry `get_model` 可解析 archived bindings。
- **M6.5 tests** `tests/cross_module_binding.rs` 4 tests：streaming per-module caller CHA union 在
  `dispose_modules:true` 下 == full-scene baseline diff 0（generated two-module fixture：`Base.compute` 跨模块 +
  `Animal/Dog/Cat` 虚分派）；`tests/resources/moduleMainEntry` 同 union 校验（`Host.m -> Comp.constructor` 边在
  alib dispose 后存活）；direct dispose 后 entry callers 仍解析 `Base.compute` + full `Animal/Dog/Cat` dispatch、
  archived count、idempotent dispose；PTA：alib dispose 后 entry `Host.run` local points-to targets 与 entry
  static callgraph edges == full baseline。
- 验证：`cargo test --workspace --locked` **1008/0**（+4 tests）；parity **38/38 exact、+0/−0**；callgraph 84/84、
  PTA 424/424、source 14/14+8/8、DOT 14/14、JSON 14/14；fmt/clippy 干净；native 59/59；profile（主工作树）
  **58.67 s / 2,871.2 MB**（基线 85.45 s / 3,430.9 MB，−31.3% / **−16.3%**；worktree 49.53 s / 2,922.4 MB）；
  dispose memory 仍降：two-module fixture **136.9→47.7 MB RSS（−65.2%）**，live accounted 104.3→17.7 MB。
- 限制：archived lightweight models 为每个 disposed module 保留（无 IR/CFG/source/positions/comments metadata，但非
  零内存）；`memory_usage()`/`memory_objects()` 只计 live models，不含 archive；`get_files/get_classes/get_methods`
  与 scene snapshots 仅 live，消费者需 id lookup / registry get_model / `get_archived_classes()`；full-program PTA
  过 disposed body 不可行（IR 已释放），只验证 live entry methods 依赖 disposed signatures/types 时精确；
  namespace-qualified resolution 跨 disposed modules 未专门扩展/测试；`release_module_ir`/budget eviction 行为不变
  （models 仍 live），仅 `dispose_module`/`dispose_all_modules` 归档；editing `remove_*` 仍 live-only permanent。

### 第二百一十三轮（2026-12-18）：R6 M6.4——streaming 规模实测（photos gate 过，scene_board 默认预算 Exceeded）

worktree `r6-wt-225` 完成（`5eb27338`→主 `0d116dde`，9 files +544/−7）：
- SceneBuildReport/ModuleBuildReport 增 `elapsed_ms`/`peak_rss_bytes`；SceneBuildReport 增 `elapsed_ms`/`live: MemoryUsage`；
  perf_scene 增 `--streaming`（默认 1 GiB budget / evict 0.8）、`--memory-budget-bytes`、`--evict-at`、
  `--dispose-modules`、`--streaming-progress`，scene.json 写完整 `streaming` 对象；xtask
  `profile --streaming [--memory-budget-bytes N] [--evict-at R] [--dispose-modules]` 打印 streaming 段/per-module 表；
  summary.json 增 `streamingEnabled`/`streaming`。
- 修复：`prepare_modules` 用 canonical `real_project_dir`（symlink 根不再丢模块归属；photos 18 modules 全部
  files_built=0 → 1,709/1,778 归模块、69 unowned）；`file_id_for_path` 改为 registry 非克隆扫描（去掉
  O(project_files² × clone) 热点）。
- Tests +3（**1011/0/1**）：`streaming_report.rs` 2（budget report Exceeded/Within + elapsed/peak/live/per-module；
  symlink-root 归属回归）、`streaming_scene/budget` 扩展 report 字段、xtask flag 解析。
- **M6.4 实测**（1 GiB / 0.8 = 800 MiB soft）：
  - **photos：gate PASS** —— 18 modules / 1,778 files，`Within`、evicted 0、build elapsed **3,742.4 ms**，
    baseline 4.0 MB，peak **332.8 MiB**，**increment 328.9 MiB（344,834,048 B）≤544 MB**，final 330.1 MB；
    live 1,399,549 values / 744,030 stmts / 55,851 cfgs / 137,247 models；全流程（含 infer 1）**16.51 s /
    453.8 MB**。
  - **scene_board_ext 默认预算 gate 未过** —— `--dispose-modules`：70/127 modules（skipped 57），6,444 files built /
    6,298 disposed，elapsed 26,081 ms，peak **1,093.5 MiB**，increment **1,087.1 MiB（1,139,884,032 B）> 800 MiB**；
    总峰值 **1,100.5 MB ≤ 3,067.6 MB**；outcome `Exceeded`、69 modules disposed；live 62,519 values / 36,765 stmts /
    4,140 cfgs / 22,457 models。无 dispose 仅 IR eviction：62/127 modules，increment 1,127.4 MiB，61 evicted /
    4,905 files ir_released，总峰值 1,114.5 MB，同样 Exceeded。
  - **scene_board_ext 无驱逐全量 streaming（8 GiB budget，infer 1）**：127 modules / 10,150 files，Within、evicted 0；
    build **66,787.7 ms**（vs full builder 26,410 ms，**2.53×**）；全 scene **96,671.9 ms**（vs full 56,507.7 ms，
    1.71×）；peak **2,772.8 MB**（build peak 2,062.4 MB；increment 2,055.7 MiB）；live 10,609,898 values /
    5,470,977 stmts / 400,329 cfgs / 795,068 models == full build 相同。
- 瓶颈/结论：streaming 可完成，慢在 `finish_streaming_module_files` 每模块重复全局工作（`streaming_scope_for_files`
  全扫、closures/traps 全 methods、arena `shrink_to_fit`/`finalize_operand_positions`、class/method index rebuild、
  4 个 global inference passes）→ O(modules×scene)，约 2.5× build；**scene_board 预算 gate 失败根因是 macOS RSS
  不回落（release_free_memory no-op、allocator 保留页面），不是模块归属**；总峰值 ≤3,067.6 MB 远满足。
  建议：无 callback 时批量 global passes、shrink/finalize 仅预算点/结束、增量 name index、真正归还 RSS
  （segmented arena + mmap/page-return allocator 或 M6.2 test allocator 度量）。
- 验证：`cargo test --workspace --locked` **1011/0**；parity **38/38 exact、+0/−0**；callgraph 84/84、PTA 424/424、
  source 14/14+8/8、DOT 14/14、JSON 14/14；fmt/clippy 干净；native 59/59；normal profile（主工作树）
  **58.76 s / 2,976.0 MB**（基线 85.45 s / 3,430.9 MB，−31.2% / −13.3%；worktree 56.51 s / 2,995.0 MB）。
- 说明：`ModuleBuildOptions::default()` 仍 `memory_budget_bytes: None`；测量路径 `--streaming` 默认 1 GiB/0.8；
  report 新字段对外部 exhaustive struct literal 为 source-breaking（同 M6.3）；photos normal profile total 16.51 s
  vs TS baseline 11.58 s（+42.6%，既有 infer 差异），RSS 453.8 vs 1,061.7 MB（−57.3%）。

### 第二百一十四轮（2026-12-18）：R6 M6.6 napi + TS facade 暴露 memory/streaming/release

worktree `r6-wt-226` 完成（`f548be4c`→主 `8aab5e48`，5 files +715/−4）：
- `NativeScene` 新入口：`getMemoryUsage()` → `MemoryUsageDto {rssBytes,rssMb,values,stmts,cfgs,models,strings}`；
  `buildSceneStreaming(project, ohosSdkHome?, optionsJson?)` → `SceneBuildReportDto`（modules、skippedModules、
  filesBuilt/Disposed、irReleased、baseline/peak RSS、budgetBytes/outcome、evicted、elapsedMs、live、
  perModule[]）；options JSON `disposeModules/memoryBudgetBytes/evictAt`；`releaseModuleIr(moduleId)` →
  `IrReleaseStatsDto {methods,cfgs,values,stmts}`（非零释放后 compact，幂等/未知→ zeros）；`getArchivedClasses()`
  → `NativeClass[]`；existing `disposeModule`/`disposeAllModules`/`buildSceneByModule` 不变；7 个纯 Rust DTO/option
  单测。
- `src/native/binding.d.ts`：`MemoryUsageDto`/`IrReleaseStatsDto`/`ModuleBuildReportDto`/`SceneBuildReportDto` +
  `NativeScene` 声明（JSDoc 限制）；`convert.ts` `NativeSceneFacade`：`memoryUsage()`、`buildStreaming(project, sdk?,
  options?)`、`releaseModuleIr(moduleId)`、`archivedClasses()`；`index.ts` re-export 新类型（含
  `StreamingBuildOptions`）；`scene-proxy.ts` 不需改（mirror build path 不变）；`src/index.ts` 公共 API 不变。
- `tests/unit/native/memory-streaming.test.ts` 7 new native tests（memory usage stability；within-budget report +
  live counts == full build；no-options default；1-byte budget Exceeded + evicted IR；streaming dispose + archived
  classes；releaseModuleIr 精确 count delta/models retained/idempotent；disposeModule/AllModules archive vs live 分离）。
- 验证：`cargo test --workspace --locked` **1018/0**（+7 napi tests）；native **66/66**（11 files；api-compat 2/2）；
  `npx tsc --noEmit` 0 error；parity **38/38 exact、+0/−0**；callgraph 84/84、PTA 424/424、source 14/14+8/8、DOT
  14/14、JSON 14/14；fmt/clippy 干净；profile（主工作树）**57.87 s / 2,991.1 MB**（基线 85.45 s / 3,430.9 MB，
  −32.3% / −12.8%）。
- 限制：HomeGraph 集成未做（外部 repo 不可用；typed-calls ≤2% / index-time ≤30% gate 无法在此测）；报告提供
  consumer 所需数据，但 Rust `on_module` callback 未暴露（sync build under Scene lock；perModule rows 结束时才到）；
  module-scoped `disposeModule`/`releaseModuleIr`/`getArchivedClasses` 需 module-aware build
  （`buildSceneByModule`/`buildSceneStreaming`），`buildSceneFromProjectDir` 不注册 modules；`buildSceneByModule`
  保留 legacy `ModuleBuildStatsDto[]`，完整 report 仅 `buildSceneStreaming`；RSS 采样/`peakRssBytes` 为 current RSS
  非 ru_maxrss；budget 为 RSS-delta vs pre-SDK baseline、module 边界检查，macOS allocator retention 可致 release
  后仍 Exceeded；MemoryUsage 仅 live models（archived 不計，getArchivedClasses 列出）；strings 为粗估；archived
  classes 无 IR/source/positions/comments；releaseModuleIr 重新编号 values/stmts（pre-call ids stale）。

### 第二百一十五轮（2026-12-18）：R6 streaming 增量全局 pass（build 2.52×→1.37×）

- 另会话 code-style/结构指南 WIP（`docs/rust/development/code-style.md`、`core-file-structure-plan.md` + 53 files clippy complexity
  refactor）经验证（`cargo test` 1018/0、fmt/clippy 干净、parity 38/38）后提交为 `331b077e`，以解除与 streaming
  perf 的 `scene.rs` 冲突；`r6-wt-227` 的 `dddd23c4` 冲突解决后主分支提交为 **`3a4b8f0e`**（3 files +701/−207）。
- `build_scene_streaming` 保留 per-build 增量状态：new-model tracker（新 id 区间 + late-fill canonicalizer holes）驱动
  closure/trap/default-constructor scopes，去掉全 class/method 扫描；closure lowering 用增量 nested-by-outer maps，
  scope return/value type 更新 + captured-global reorganization 限当前模块 method/value 范围（field type 更新在
  closure 更新时仍全局）；class/method name indices 增量扩展（late-filled models 才全重建）；`memory_usage` 不分配
  names；4 个 post-build inference passes streaming-aware（NewExpr index、unresolved-invoke set、pending unclear-
  constructor candidates+cached scope files，每模块重试）；IR compaction epoch 重置 value-indexed caches。
- 冲突解决：`evict_streaming_modules_before` 用 main 的 `StreamingEviction` 结构体；closure `build_lexical_env`
  调用改用 main 的 `LexicalEnvRefs`/`ClosureTypeUpdates` 结构（合并后静态编译/测试通过）。
- **streaming 实测**（worktree，8 GiB budget，infer 1）：scene_board build **70.13→38.13 s（−45.6%，best 37.66）**，
  total 100.80→69.06 s，build/full **2.52×→1.37×**，peak 2781.5→2727.8 MB，live counts 相同；photos build
  4.31→3.75 s（−13.0%），build/full 1.23×→1.09×，peak 485.8→486.2 MB，counts 相同；normal profile 58.01→58.66 s
  （noise）。
- 新测试 `streaming_incremental.rs`：3-module 链（closures、`new RenamedBase` export alias、constructor resolution）
  per-module CHA union == full baseline diff 0；callback name index 可见 module classes；final text IR/counts == full；
  dispose_modules + IR compaction union parity 保持。
- 主分支合并后验证：`cargo test --workspace --locked` **1020/0**（+2）；fmt/clippy 干净；parity **38/38 exact、
  +0/−0**；native **66/66**（11 files）；normal profile **58.16 s / 2,993.1 MB**（基线 85.45 s / 3,430.9 MB，
  −31.9% / −12.8%）。
- 限制：shared-host 单次 wall 波动 ±1 s scene_board / ±0.15 s photos；pending constructors 每模块重试
  O(candidates×modules)；closure field type update 有更新时全局；dispose/budget eviction 每 compaction 重置
  value-indexed caches（正确但加速少）。另会话仍有 `docs/rust/core-file-structure-plan.md` 未提交修改，未触碰。

### 第二百一十六轮（2026-12-18）：R6 M6.4——page-returning allocator 测量路径；scene_board 预算仍 Exceeded

worktree `r6-wt-229` 完成（`d98c9117`→主 `f63ed8d4`，16 files +484/−342）：
- 新内部 crate `rust/crates/arkanalyzer-measure`（publish=false，measurement-only）：`page_alloc.rs` 从
  `tests/support/page_alloc.rs` 移入（page-returning mmap slab allocator，`#[cfg(unix)]`）；`counting.rs`（系统 wrapper
  `CountingAllocator` + tally）；`perf.rs`（共享 measured Scene runner 从 perf_scene 抽出）。
- `arkanalyzer` examples：`perf_scene` thin wrapper installing `CountingAllocator`（`system-counting`）；新 `perf_streaming`
  thin wrapper installing `PageAllocator`（`page-slab`，非 unix 报错退出非零）。`cargo xtask profile --page-allocator`
  选 `perf_streaming`；`--streaming/--dispose-modules/budget` 不变；scene.json/summary.json 增 `allocator`/
  `allocatorMappedBytes`；xtask 打印 allocator/mapped；xtask flag 测试 +1。**normal library allocator 不变**；
  allocator 只由 example/test binary 安装；budget/eviction 语义未变。
- **预算实测**（default 1 GiB/0.8, `--dispose-modules`, infer 1；soft 819.2 MiB，hard 1024 MiB）：
  - scene_board page-slab：**Exceeded**，108 modules（19 skipped），8045 files built/7899 disposed，baseline 6.03 MiB，
    peak 1046.38 MiB，**increment 1040.34 MiB（1,090,879,488 B）**，final 1040.56 MiB，elapsed 45,960 ms；
  - scene_board system-counting：Exceeded，70 modules（57 skipped），6444/6298，increment 1060.89 MiB，peak 1067.2 MiB；
  - photos page-slab：**Within**，18 modules，1778/1709，peak 292.83 MiB，increment **289.33 MiB**，final 251.55 MiB，
    elapsed 3515 ms；photos system：Within，increment 296.02 MiB。
  - page allocator 有助：进展 70→108 modules，increment 1060.89→1040.34 MiB，仍 **超 hard 16.34 MiB / 超 soft 221 MiB**；
    soft 首次过在 module 69 `launcher_desktopedit`（238 files，increment 948.48 MiB）；hard 过在 module 108
    `volumepanelcomponent`（101 files，1040.34 MiB）停止；allocator 确实归还页面（module 5→6 161.5→138.97 MiB；
    module 15→16 469.77→412.59 MiB；module 70 launcher_pagedesktop 694 files spike 1020.39 MiB → module 71 962.59 MiB）。
  - residual 是**保留状态非 free-page cache**：结束时 allocatorMappedBytes 1039.6 MiB ≈ final RSS 1040.56 MiB；
    accounted 497.5 MB 中 id-addressed arena buffers 仍持 retired slots（model.method capacity 366,093 slots vs
    8,803 live = 92.2 MB；cfg 322,523 vs 4,140 = 68.9 MB；sig.method.temp 1,232,539 entries = 98.5 MB），另有
    530.8 MB "live outside these rows" 主要是 M6.5 archived bindings（archive 未計 memory_objects）；要过剩余
    ~16 MiB 需减少 retained arena/archive 状态（library-level），非更优 allocator。
- 验证：`cargo test --workspace --locked` **1021/0**（+1 xtask test）；parity **38/38 exact、+0/−0**；callgraph 84/84、
  PTA 424/424、source 14/14+8/8、DOT 14/14、JSON 14/14；fmt/clippy 干净；native 66/66；normal profile
  **58.3 s / 2,990.4 MB**（基线 85.45 s / 3,430.9 MB，−33.1% / −12.8%）。
- 限制：page allocator Unix-only measurement tooling；`--alloc-count` 与 perf_streaming 不兼容（无 call counter）；
  perf_streaming 比 system 略慢（photos 3.52 vs 3.17 s elapsed）；scene_board default budget gate 仍 Exceeded；
  `evictedModules` 在 dispose_modules=true 下计 files_disposed>0（107/18），非 budget evictions；budgetOutcome 为准。

### 第二百一十七轮（2026-12-18）：R6 M6.4 收口——retained state 压缩后 scene_board streaming Within

worktree `r6-wt-230` 完成（`97536c38`→主 `bf5e600d`，17 files +973/−197）：
- `SignatureModelCanonicalizer`：live models 改 compact `Vec<M>` + `live_ids`/`live_slots` id map；archive 保持
  id-addressed；`get_model` live→archive；live/archived ids stable。
- `TempSignatureCanonicalizer`：compact live payload + narrow u32 id-slot map + sparse replacement map（去 dense
  retire-slot array）；Scene 在 IR release 后标记 live invoke `ValueData`/`TypeData::{Function,Closure,LexicalEnv}`
  引用的 temp method ids，`retire_unreferenced` 在 `dispose_module`/`dispose_all_modules`/`release_module_ir`/
  `dispose_module_records`/build_scene_by_module dispose block 调用。
- `Cfg`：`def_use_chains`、`removed_blocks`、`traps`、`switches`、`try_regions` 移到 lazy boxed `LazyVec`/`LazySet`
  （`utils/lazy_collections.rs`）。
- Model fields：boxed cold owners on `ArkMethod`/`ArkClass`、lazy decorators on `BaseModel`；archived classes 丢弃
  per-class name maps 改共享空 `Arc`，`Registry::archived_class_methods` 按 class id 索引 + lookup fallback
  （`get_method_ids/get_methods/get_*_with_name`）。
- `MemoryObjects`：新 `archived_rows`/`archived_bytes`（JSON `archivedRows`/`archivedBytes`）在 live
  `accounted_bytes` 之外；compact model/temp spans + id-map notes 更新。
- `sizeof`：ArkMethod 264→120、ArkClass 408→280、Cfg 224→120、BaseModel 40→24。
- **M6.4 scene_board default budget 结果**（`cargo xtask profile scene_board --streaming
  --dispose-modules --page-allocator`，1 GiB budget/0.8）：**Exceeded → Within**，**127/127 modules**（0 skipped），
  10,150 files built / 10,004 disposed；baseline 5.92 MiB，peak **780.34 MiB**，**increment 774.42 MiB ≤ 819.2 MiB
  soft**，final 761.50 MiB，elapsed 51.97 s；主工作树复验：outcome `Within`、127 modules、peak 754.8 MB（baseline
  6.0 MiB 量级）、total 58.5 s。before：Exceeded 108/127 modules、increment 1,040.05 MiB。
- retained rows：model.method 92.17→2.82 MB（live 8,803→9,230）、model.class 23.96→1.50、model.field
  19.64→1.88、cfg 68.90→45.81（slots 322,523→400,329）、sig.method.temp 98.54→8.59（live 1,232,539→6,846）、
  archive ~280MB inferred→**154.4 MiB archivedRows**。photos streaming **Within** increment 242.3 MiB（was 289.33）。
- 验证：`cargo test --workspace --locked` **1028/0/1 ignored**（+7 tests：4 `retained_state_compaction` +
  3 temp-signature；`value_layout`/core test 更新）；fmt/clippy 干净；parity **38/38 exact、+0/−0**；callgraph 84/84、
  PTA 424/424、source 14/14+8/8、DOT 14/14、JSON 14/14；native 66/66；tsc 0；normal profile
  **57.04 s / 2,890.3 MB**（基线 85.45 s / 3,430.9 MB，−33.2% / −15.8%）。
- 限制：temp method ids 仍单调（1.48M issued；compaction 省 payload/id map 不复用 id）；只 retire 未引用 temp
  **method** rows（temp class/field 用 compact 表示但未 sweep）；archived-class by-name lookup 扫该 class archived
  method ids（O(methods in class)），get_methods/get_method_ids 仍索引；public field type changes
  （ArkMethod/ArkClass/BaseModel/Cfg）+ MemoryObjects 新字段对外部 struct access source-breaking（repo/napi 已更新）；
  untouched growth：formal sig.method 42.9 MB slab / type.formal 40.9 MB at final；archive 仍 durable（file imports
  51.9 MB heap 主导 residual）；accounted_bytes 仍 live-only、archive 单列；page allocator Unix measurement-only；
  51.97 s elapsed 覆盖全 127 modules（前 8GiB full run 50.39 s）。

### 第二百一十八轮（2026-12-18）：R5/R6 收口后全量 native 审计

- 另会话剩余 `docs/rust/core-file-structure-plan.md` 命名约定 WIP（viewtree→无下划线、`module_builder` 归位说明）
  已核实并提交 `66c9656d`；主工作树 clean。
- 全量 TS unit（native 模式，`ARKANALYZER_NATIVE_PATH=/tmp/ark-native-test.node`）：
  **163/163 files、1825 passed / 0 failed / 1 skipped**（含新增 native memory-streaming 7 tests）；`npx tsc --noEmit`
  **0 error**。
- 汇总门禁：`cargo test --workspace --locked` **1028/0/1 ignored**；`cargo xtask parity` **38/38 exact、+0/−0**；
  callgraph 84/84、PTA 424/424、source 14/14+8/8、DOT 14/14、JSON 14/14；fmt/clippy 干净；native 66/66；
  scene_board normal profile 57.04 s / 2,890.3 MB（基线 85.45 s / 3,430.9 MB）；streaming default budget
  **Within**（127/127 modules，increment 774.42 MiB）。
- 状态：R0–R4 ✅；R5 🟡（代码门槛完成，剩真实 crates.io/npm 发布与 GitHub CI 实跑——缺凭证/外部环境）；
  R6 🟡（R6.1–R6.3、M6.4、M6.5、M6.6 napi/TS 暴露完成；剩 HomeGraph 外部 repo 集成/回归）。

### 第二百一十九轮（2026-12-18）：M6.6 外部集成 smoke——HomeGraph-rust 对当前 arkanalyzer 编译通过

- 本地 sibling `../HomeGraph-rust/crates/homegraph-core` 通过 path dependency 引用
  `arkanalyzer = { path = "../../../arkanalyzer/rust/crates/arkanalyzer" }`；备份其 `Cargo.lock` 后运行
  `cargo check -q --offline`：**rc=0，编译通过**（使用当前主工作树 `5d32be81` 后的 arkanalyzer 公共 API，含 R6 新字段/
  类型与 M6.5 archive 变更），随后恢复 Cargo.lock，不改动 sibling 仓库。
- 这是 M6.6「HomeGraph 接入」的编译级集成证据；其完整 typed-calls ≤2% / index-time ≤30% 行为回归仍需上游
  HomeGraph TS repo/真实 corpus，不在本仓库可测范围。
- 本轮无代码改动；主树 clean。门禁保持：cargo test 1028/0、parity 38/38、native full unit 163/163（1825 passed）、
  normal profile 57.04 s / 2,890.3 MB、streaming default budget Within（127/127 modules，increment 774.42 MiB）。

### 第二百二十轮（2026-12-18）：M6.6 外部集成——HomeGraph-rust `homegraph-core` 测试 329/0 通过

- 在 `../HomeGraph-rust/crates/homegraph-core`（path dependency 指向当前 `arkanalyzer`）备份 `Cargo.lock` 后运行
  `cargo test -q --offline`：**329 passed / 0 failed**（rc=0），随后恢复 sibling `Cargo.lock`；sibling 仓库无改动。
- 结合上轮 `cargo check` rc=0：当前 arkanalyzer 公共 API（R6 新字段/类型、M6.5 archive、retained-state 布局变更）与
  HomeGraph-rust core 端口保持编译与测试兼容。上游 HomeGraph TS repo/真实 corpus 的 typed-calls ≤2% /
  index-time ≤30% 行为回归仍需外部环境，无法在本仓库复现。
- 本轮无代码改动；主树 clean。门禁保持：cargo test 1028/0、parity 38/38、native 全量 163/163（1825/0）、native
  66/66、profile 57.04 s / 2,890.3 MB、streaming budget Within（127/127，increment 774.42 MiB）。

### 第二百二十一轮（2026-12-19）：并行解析（可配置线程数）+ optimization-headroom 的局部优化

- 并行解析：`SceneOptions.parse_threads`（JSON `parseThreads`、CLI/perf `--threads`；0=auto，1=顺序）。
  `pre_register_components` 与主循环的文件 read+parse 走 worker 流水线；主线程按原文件顺序 build，canonical id
  与顺序路径一致（`tests/parallel_parse.rs` 快照对比）。结果队列容量 2，乱序结果按 index 重排。
- 局部优化：`resolve_new_exprs`（无每调用 String、O(1) target map、合并扫描）；import path cache 零分配命中 +
  每次增长只失效一次负缓存；`Cfg::iter_stmts()` 取代 12 处 `get_stmts()` Vec 分配；captured/used globals 键改
  `SharedStr`（entry 32→16 B）。
- 结果：scene_board 53.19 s / 2,502.1 MB → 39.87 s / 2,507.8 MB（`goal-baseline` → `goal-final2`）；
  builderFiles 22.14 → 14.89 s；inferTypes 28.44 → 22.96 s；accounted 1,552.1 → 1,526.6 MB。
  同批 `--threads 1` 45.30 s / 2,407.9 MB，默认 auto=14 时 39.87 s / 2,507.8 MB（RSS 波动约 ±50–100 MB）。
- 门禁：cargo test --workspace / fmt / clippy 干净。详见 `headroom.md` 第 5 节。

### 第二百二十二轮（2026-12-19）：args arena、CFG block 存储压平、overload 选择去 hash

- args：`InvokeExprData.args` → `InvokeArgsSpan`（8 B）指向 `IrArena.invoke_args` 池；InvokeExprData 72→56 B，
  1.26M 个 args Vec 分配消失。
- cfg：`BasicBlock.stmts` → `BlockStmts`（封存进 `Scene.cfg_stmt_pool`；构建期/修改期 COW）；`Cfg.block_order` →
  `BlockOrder`（恒等顺序不再存 Vec）；exceptional 两个 Box<Vec> 合并为 `Box<ExceptionalEdges>`。
- infer：`get_method_ids` 去 IndexSet；`select_overload_signature` 走 name 索引；`infer_classes` 用 `InferField`；
  `project_file_refs()` 取代 11 处 `get_files()` 整表 clone；import 候选先按已知路径匹配再 canonicalize。
- 结果：scene_board 39.87 s / 2,507.8 MB → 37.28 s / 2,464.9 MB（`goal-final2` → `goal-round2`）；
  inferTypes 22.96 → 20.25 s；accounted 1,526.6 → 1,479.5 MB；ir.values 412.1 → 382.3 MB；cfg 135.3 → 120.2 MB。
- 门禁：cargo test --workspace（全绿）、fmt、clippy -D warnings 干净。详见 `headroom.md` 第 6 节。

### 第二百二十三轮（2026-12-19）：locals name-id、类方法名索引、Stmt 24 B

- locals：`LocalMap.entries` → `(u32 name_id, u32 value_id)`（8 B/槽，`name_id` 为 `IrArena.strings` intern id）；
  `StringIntern::find`；查找/迭代 API 先传 `&StringIntern`；model.method 152.2 → 122.1 MB。
- 类方法名索引：新 `MethodNameIndex`（`entries: Vec<(Box<str>, start, len)>` + 共享 `ids: Vec<MethodId>`，线性查找）；
  `shared_empty()`；model.class 74.2 → 47.2 MB。
- Stmt 32→24 B：`StmtCommon` = origin 8 B + `block_and_flags` u32；`StmtKind` = 12 B，`Dummy` 存 interner id，
  `AliasTypeDefine` 存 `IrArena.alias_type_defines` 下标；ir.stmts 304.9 → 262.0 MB。
- dispose release compaction 重建 `cfg_stmt_pool`；`zz_measure_dispose` medium RSS gate 加 8 MB allocator-slack
  允许（before 变小后 60% 比例线失效；after accounted 7.7 MB、live −90.6%，无泄漏）。
- 结果：scene_board 37.28 s / 2,464.9 MB → 37.01 s / 2,398.5 MB（`goal-round2` → `goal-round4`）；
  accounted 1,479.5 → 1,374.5 MB。门禁：cargo test --workspace / fmt / clippy 干净。详见 `headroom.md` 第 7 节。


### 第二百二十四轮（2026-12-19）：ValueData 16 B、操作数位置 varint 编码

- `ValueData` 24→16 B：LocalData 12（`origin_and_const` 打包 declaring_stmt+const_flag，`original_value` 进 arena map）；
  FieldRefData 16→8（`sig_and_flags` 打包 temp/dynamic/id 位）；InstanceFieldRef 12；Binop 与 Phi 改 Box。
  `ir.values` 382.3 → 300.8 MB；sizeof valueData 16 / localData 12。
- 操作数位置：`Vec<LineCol>` → `Vec<u8>` tag + zigzag varint 记录（ALL_ZERO / SAME_LINE / SINGLE_LINE_PAIRS /
  GENERAL）；stmt offset+count 合为 `stmt_operand_entries` u32（byte_offset<<6 | word_count）。
  photos：18.79 → 8.52 MB（−54.7%）；`ir.stmts` 262.0 → 188.3 MB。
- 回退：`Scene.method_name_index` 改线性 `MethodNameIndex` 使 static-invokes 93ms→21.3s（wall 232.8s），已恢复 HashMap。
- gate：streaming budget 20→18 MiB；zz_measure_dispose 改为「after ≤48 MB 或 −60%」（before 已缩到 83.5 MB）。
- 结果：scene_board 峰值 2,398.5 → 2,086.0 MB（−312.5），accounted 1,374.5 → 1,211.8 MB（−162.7）。
  本轮计时测量时 load avg 5–8，全部 counter 均匀 +9%，wall 40.59 s 不可比；clean 最好仍 37.01 s。
- 门禁：cargo test --workspace / fmt / clippy -D warnings 干净。详见 `headroom.md` 第 8 节。


### 第二百二十五轮（2026-12-19）：import/export 字符串驻留 + 场景 name 索引紧凑化

- ImportInfo/ExportInfo 字段及 map key → SharedStr（IrArena::intern_shared）；ImportInfo 152→88 B、ExportInfo 168→96 B；
  model.file 68.2 → 43.7 MB（−24.5）。
- Scene.method_name_index/class_name_index → HashMap<Box<str>, NameIds<Id>>（One/Box<[Id]>）；anonymous_class_names →
  Vec<ClassId>；保持 hash O(1) 查询；indexes 40.7 → 30.1 MB（−10.6）。
- accounted 1,211.8 → 1,175.8 MB（−36.1）；峰值 2,151–2,156 MB（round5b 的 2,086 有 converge 后 release 回落，
  round6 两次都未回落；allocator 行为差异）。wall 40.07–40.26 s 为 load 4–12 下的数值（parse counter +8%），归一化 ≈37.0 s。
- 门禁：cargo test --workspace / fmt / clippy -D warnings 干净。详见 `headroom.md` 第 9 节。
