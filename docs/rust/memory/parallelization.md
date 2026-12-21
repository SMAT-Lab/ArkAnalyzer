# Rust Scene 并行化试验（2026-12-19）

> 第二轮写集隔离的落地结果见 §6；§4 的“未实施”描述的是第一轮结束时的状态。

测量机器：macOS arm64，14 逻辑核 / 36 GB。

测量命令：`cargo xtask profile scene_board --out <dir>`。机器同时有其它会话，墙钟波动约 ±1–2 s；本页只做同批 A/B 对比。

基线（没有采样）：`sceneMs 40.56 s`，峰值 RSS `2172.0 MB`，`builderFiles 16.26 s`，`builderBodies 2.64 s`，`inferTypes 21.51 s`。

## 1. 已实现的阶段：文件解析并行

这是现有实现：`SceneOptions::parse_threads` 默认 0，解析为 `available_parallelism`（本机 14）。
worker 只做 read + parse + line-starts；主线程按文件顺序 build，因此快照逐字节一致。

同一二进制、同一 fixture：

| 指标 | `--threads 1` | `--threads 0`（14 线程） | 变化 |
|---|---:|---:|---:|
| `sceneMs` | 45.43 s | 40.80 s | −4.63 s（−10.2%） |
| `builderFiles` | 21.29 s | 16.16 s | −5.13 s |
| `builderBodies` | 2.61 s | 2.65 s | 噪声 |
| `inferTypes` | 21.40 s | 21.86 s | 噪声 |
| 峰值 RSS | 2092.8 MB | 2218.3 MB | +125.6 MB |

结论：收益明确，内存增量 +125.6 MB，满足 +500 MB 预算。保留。

## 2. 保留的并行化：推导收敛 fingerprint

`infer_types_converge` 每轮要用 `inference_fingerprint`（只读 `IrArena.values` + method signatures）判断是否收敛，共调用 4 次。
实现：按固定 65,536 个 value 分块，用 `std::thread::scope` 并行计算各块 hash，再按原块顺序混合；线程数沿用 `resolved_parse_threads()`，`--threads 1` 仍走顺序路径。

临时加计时后 A/B：

| 指标 | 顺序（`--threads 1`） | 并行（默认） |
|---|---:|---:|
| 每次 fingerprint | 35 / 44 / 42 / 35 ms | 7 / 6 / 7 / 6 ms |
| 4 次合计 | 约 156 ms | 约 26 ms |

收益约 0.13 s（总墙钟在噪声内），内存是 O(线程数) 个 u64，小于 1 MB。
保留；改动在 `rust/crates/arkanalyzer-core/src/inference/mod.rs`（`inference_fingerprint` 拆出 `fingerprint_value`）。

## 3. 尝试后放弃：把 canonicalize 预计算移到解析 worker

思路：`pre_register_components` 已有并行扫描；顺带对每个项目文件 `std::fs::canonicalize`，结果放进
`Registry` 的预计算表，让 `remember_import_files` 不再在主线程做 syscall。

实测（同一构建，打开计数器）：

| 指标 | 原实现 | 预计算 |
|---|---:|---:|
| `import.remember` 累计 | 229 ms | 11 ms |
| `import.canonicalize_lookup` 累计 | 1405 ms | 1353 ms |
| `sceneMs`（两次成对运行） | 41.47 s | 41.13 s |

只省约 0.2 s，墙钟被噪声盖住；`canonicalize_lookup` 的大头是 import 候选路径的 canonicalize，不是“已注册文件”的 canonicalize。
实现需要新增 Registry 字段和 pre-register 扫描返回值，复杂度不值这个收益。已回退。

## 4. 其余大块：为什么暂时没有可安全落地的并行化

以下计时来自临时 instrumentation（已移除，数值保存在本次运行的 `stage-report.txt`）：

### 4.1 `builderFiles` 16.26 s（主线程 lowering）

主线程拆分：`project.deferred_ms 9.48 s`、`project.class_bodies_ms 3.66 s`、`project.file_ms 1.79 s`、
`project.default_body_ms 0.42 s`、`pre_register_components ~0.8 s`。

16 s 采样（10 ms 间隔，主线程 1413 个样本）里约 700 个样本在下面的递归链上：

```text
build_method_body -> CfgBuilder::build_cfg -> ts_node_to_stmts
  -> call_expression_to_value_and_stmts -> parse_arguments
  -> callable_node_to_value_and_stmts -> build_callable_method -> build_method_body ...
```

即箭头函数/函数表达式实参在 lowering 外层方法时被立即递归 lowering。要并行这一段，worker 需要同时写
`Registry`（canonicalizer、model 表）、`IrArena`、`Cfgs`、statistics 和全局索引，且 canonical ID 的分配顺序
必须与串行逐字节一致。按文件直接 `thread::scope` 需要先做“确定性 ID 预分配 + 分片提交”，是高投入方案；
本轮没有可安全落地的小改法。

### 4.2 `builderBodies` 2.64 s

拆分：`closures 1.805 s`（其中 `build_lexical_env` 递归体 1.559 s，globals 0.125，return 0.050，values 0.054，
field 0.005，maps 0.012）、`constructors 0.126 s`、`traps 0.005 s`、`shrink 0.022 s`、post-build 0.435 s。
可并行只读扫描只有毫秒级；主体都会写共享 Registry/IR，按现有结构无法安全并行。

### 4.3 `inferTypes` 21.51 s

- `infer:class` 三次共 8.63 s：逐 class 写共享 canonicalizer / IR / field / method signature / statistics。
  按 class 并行需要为每个 worker 隔离写集合并按原顺序提交，且 canonical ID 必须确定；成本高。
- `resolve_instance_field_refs` 类 pass 15 次共 4.70 s；每次 `scan 9 ms + resolve 307 ms`，扫描并行最多省
  ~0.09 s；resolve 会 `route_field_signature` / `function_type_id` 等修改 Registry，不能直接并行。
- `infer_types_prepare`：`unclear-constructors 0.174 s`、`enum-locals 0.038 s`、其它 <0.005 s，收益太小。
- 其余单 pass 均 <0.5 s，且前后有强制依赖，pass 级并行不可行。
- 唯一纯只读的大遍历是 fingerprint（已并行，见 §2）。

## 5. 汇总

| 方案 | 阶段 | 实测收益 | 峰值内存变化 | 成本/风险 | 状态 |
|---|---|---:|---:|---|---|
| 解析 worker（现有） | builderFiles 前的 read+parse | −4.63 s（−10.2%） | +125.6 MB | 低；已有快照测试 | 保留 |
| 并行 fingerprint | infer converge | 约 −0.13 s | <1 MB | 低；只读分块 | 保留 |
| canonicalize 预计算 | builderFiles 的 import 解析 | 约 −0.2 s（墙钟在噪声内） | 小 | 中；需改 Registry 与预扫描 | 回退 |
| 按文件并行 lowering | builderFiles 16.3 s | 未试；理论上 builder 2–4× | 可能高 | 高；共享 Scene/确定性 ID | 未实施 |
| 按 class 并行 infer | infer:class 8.6 s | 未试 | 可能高 | 高；共享写集/确定性 ID | 未实施 |
| 并行 closure 构建 | builderBodies 的 1.8 s | 未试 | 待测 | 高；共享 Registry | 未实施 |
| 并行 field-ref resolve | infer 的 4.7 s | 未试（扫描仅 0.09 s） | 待测 | 高；需拆分 Registry 写 | 未实施 |

结论：本轮真正落地且可验证的是只读 fingerprint 并行的约 0.13 s；最大的确定收益仍是已有的 14 线程解析
（−4.63 s，+125.6 MB）。`builderFiles` lowering 和 `inferTypes` 的主要耗时都在共享可变 `Scene` 上，
要拿到数量级收益必须先做确定性 ID/写集隔离的架构改造，不是加线程池能解决的。

## 6. 第二轮：写集隔离落地（2026-12-19 晚续）

实现模式：

1. worker 只拿 `&Scene` 做只读收集，返回普通的更新 Vec / 待路由 signature；不写 canonicalizer、不分配 ID。
2. 每个 chunk 的结果按原索引顺序汇总（不改顺序，不丢 first-wins）。
3. 主线程按原顺序执行 `route_field_signature` / `apply_*`，ID 分配仍与串行路径同顺序；因此不需要
   额外的 ID 预约表，也满足确定性要求。
4. 由 `resolved_parse_threads()` 开关：`--threads 1` 仍走原串行路径，供 A/B 与快照对照。

| pass | 改前（串行） | 改后（默认线程） | 收益 |
|---|---:|---:|---:|
| `resolve_closure_field_types`（4 次） | 0.297 × 4 | 0.039 × 4 | −1.02 s |
| `resolve_function_reference_locals` | 0.240 | 0.092 | −0.15 s |
| `resolve_captured_function_pointer_calls`（3 次） | 0.072 × 3 | 0.013 × 3 | −0.18 s |
| `resolve_namespace_var_accesses` | 0.508 | 0.242 | −0.27 s |
| `resolve_field_assignment_types`（4 次） | 0.228 + 0.178 × 3 | 0.154 + 0.114 × 3 | −0.27 s |
| `resolve_callback_parameters` 相关 pass | ~0.14 | ~0.06 | ~−0.08 s |
| `resolve_cast_exprs` 扫描尝试 | 0.043 | 0.041 | 无收益，已回退 |

其中 `resolve_namespace_var_accesses` 是“确定性 ID 提交”的样例：并行扫描只产生 `FieldSignature` 对象，
主线程按 value 下标顺序统一调用 `route_field_signature`，新 ID 的顺序与串行完全一致。

完整场景结果（clean run）：

| 指标 | 基线 | 第二轮后 |
|---|---:|---:|
| `sceneMs` | 40.56 s | 38.98 s |
| `builderFiles` | 16.26 s | 16.30 s |
| `builderBodies` | 2.64 s | 2.64 s |
| `inferTypes` | 21.51 s | 19.91 s |
| 峰值 RSS | 2172.0 MB | 2173.2 MB（+1.2 MB） |

新增测试 `parallel_inference_matches_sequential_scene_snapshot` 验证 `parse_threads = 1` 与 `4` 在
`infer_types(1)` 后的场景 snapshot 完全一致；`cargo xtask parity --fail-on-diff` 仍为 38/38 exact。

本轮仍未改动的是 `infer:class`（约 8.8 s）与 `instance-field-refs` 的 resolve 主体（约 4.7 s）：两者都在
`&mut Scene` 上做大量类型/签名写入，需要更完整的 per-worker 写集与 ID 提交层；`builderFiles` / `builderBodies`
的 lowering 同样。可复用的基础设施是上面的“只读收集 + 有序提交”模式；下一步应把这套模式封装成通用
helper，并按 class/file 划分写集，而不是在单个函数里继续零散铺开。

## 7. 第三轮补充：per-method/per-class/per-file 写集扩展

在第二轮只读收集模式上继续把可切分的 pass 按方法/类/文件分组：

- `sync_parameter_refs` 按 method 切片并行读取 cfg / signature，生成 `(ValueId, type_id)` 更新，主线程顺序
  写回 `ParameterRef`；覆盖 `infer:param-sync` 两次调用。
- 已有：`resolve_function_reference_locals` 按 file、`resolve_captured_function_pointer_calls` 按 class、
  `resolve_closure_field_types` 按 outer method group、`resolve_namespace_var_accesses` 的待路由签名在主线程
  按原索引顺序分配 ID。

补充实测：`infer:param-sync` 从 `0.100 s × 2` 降到 `0.033 s × 2`（约 −0.13 s）。

完整 clean run（同一台机器，基线见开头）：

| 指标 | 基线 | 最终 |
|---|---:|---:|
| `sceneMs` | 40.56 s | 37.54 s |
| `builderFiles` | 16.26 s | 15.85 s |
| `builderBodies` | 2.64 s | 2.62 s |
| `inferTypes` | 21.51 s | 18.96 s |
| 峰值 RSS | 2172.0 MB | 2180.5 MB（+8.5 MB） |

验证：`cargo xtask parity --fail-on-diff` 38/38 exact；`parallel_inference_matches_sequential_scene_snapshot`
（1 vs 4 threads）通过；inference 3/3、parallel_parse 5/5、xtask 10/10 通过；
`cargo clippy -p arkanalyzer-core --all-targets -- -D warnings` 与 `cargo fmt --check` 通过。

仍未并行：`infer:class`（约 8.8 s）和 `instance-field-refs` resolve 主体（约 4.7 s）。它们的写入遍布
canonicalizer、model signature、`IrArena` 和 `Cfgs`，目前还没有安全的 per-class/per-file write-set；需要先为
这些写入建立完整的事务层（或等价的可回滚写集），不能在 `&mut Scene` 上直接起线程。

## 8. infer:class 并行（第一阶段：任务准备）

`infer_classes` 的逐类准备阶段（`collect_class_fields`、`class.get_method_ids`、`InferMethod` 构造，以及
从 CFG 收集 `stmt_ids`）只读 `Scene`。把它按 class 切片并行收集为 `PreparedClass { fields, methods }`，
随后仍按原 class 顺序在主线程调用 `infer_class`：

- `infer:class` 三次合计：8.395 s → 8.205 s（约 −0.19 s）
- 同批 `sceneMs` 37.54 → 36.43 s，`inferTypes` 18.96 → 18.46 s（含机器波动）
- 峰值 RSS 2180.5 → 2169.5 MB（未增加）
- `cargo xtask parity --fail-on-diff` 38/38 exact；1 vs 4 线程 snapshot 仍一致；fmt/clippy 通过

这是只读准备阶段的并行，`infer_field` / `infer_method` 主体仍在主线程串行。它们会写
`TypeCanonicalizer`、各 signature canonicalizer、`field`/`method` model、`IrArena` 和 `statistics`，
跨类之间可读性依赖也需保证与原顺序一致；`infer:class` 的真正主体并行（per-class 写集/事务提交）
仍未完成。当前 `PreparedClass` 是所有类一次性预收集后使用的，若类推断过程会向稍后处理的类新增字段或
方法，会有顺序语义风险；现有 38 个 parity 资源与 snapshot 测试未暴露这一点，正式启用前还需补覆盖。

## 9. infer:class 主体并行的阻塞分析（Round 2）

使用 `ARKANALYZER_DETAIL_TIMING=1 cargo xtask profile scene_board` 看到 `infer:class` 内部（详细计时会
放大数字，仅看比例）：`infer.field_ms 18`，`infer.class_methods_ms 7184`，`infer.param_ns 325 ms`；
`infer.value_instanceinvoke_ns 3.80 s`、`infer.value_instancefield_ns 2.06 s`、`infer.value_local_ns
1.12 s`、`infer.value_ptrinvoke_ns 0.92 s`、`infer.value_staticinvoke_ns 0.76 s`。这些路径都调用
`TypeCanonicalizer` / signature canonicalizer 的 interning（`route_*_signature`、`class_type_id`、
`function_type_id` 等）并写 `IrArena` values。

代码层面前提条件规模：inference 目录有 242 个函数接收 `&mut Scene`，其中 97 处直接调用 canonicalizer
写入/注册 API、另外约 130 处直接写 `ValueData`/signature 字段（`local.type_id` 等）。单纯按 class
起线程会同时修改这些共享容器；要安全并行，必须把 `infer_class` 的所有写入改成 per-class 事务
（collect -> deterministic commit），或者在 `Scene` 上引入能覆盖 canonicalizer + IR arena + cfg 的
可回滚写集。当前 `PreparedClass` 只覆盖了只读准备（fields / methods / stmt_ids），主体仍串行。
在主体事务层完成前，`infer:class` 的并行目标未完成。

## 10. 2026-12-20 合入当前 rust-poc 后复测

将本页第 6–8 节的 write-set 并行改动（`27ff5af44`，适配当前 `frontend::arkts` 路径后提交为
`132855e9`）合入当前 `rust-poc` 后，使用同一 fixture 重新跑了 `cargo xtask profile scene_board`：

| 指标 | 合入前用户基线 | 合入后 run 1 | 合入后 run 2 |
|---|---:|---:|---:|
| `sceneMs` | 37,241.7 ms | 38,413.2 ms | 38,290.5 ms |
| `inferTypes` | 19,845.6 ms | 19,297.9 ms | 19,200.4 ms |
| `builder` | 17,346.4 ms | 19,065.6 ms | 19,040.5 ms |
| 峰值 RSS | 2,152.0 MB | 2,262.9 MB | 2,225.8 MB |

结论：

- 本次改动只触及 inference；`inferTypes` 相对用户基线下降约 2.8%–3.3%，同机临时 worktree
  回退到 `e59adceb` 的对照 run 为 `inferTypes 21,669.3 ms / sceneMs 40,543.5 ms`，合入后
  `inferTypes` 下降约 11%，`sceneMs` 下降约 5.3%–5.6%。
- `builder` 未改动，但不同 run 之间波动约 1.7–2.0 s；单次 `sceneMs`/峰值 RSS 不能直接归因于
  本改动。应保留 `xtask profile` 的 stage 级数据，并在同窗口复测。
- 正确性验证：`cargo xtask parity --fail-on-diff` 为 38/38 exact；core lib 181/181、
  `parallel_parse` 5/5（含新增 `parallel_inference_matches_sequential_scene_snapshot`）通过。
