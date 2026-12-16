# 内存与耗时基线（P0 profiling）

> 目的：为 [memory-optimization-rust-vs-ts.md](memory-optimization-rust-vs-ts.md) 的 S1–S8 提供实测输入，
> 先回答“时间与内存在哪里”，再决定优化落地范围。
>
> 日期：2026-12-14；机器：macOS arm64（Apple Silicon）；工具链：Rust 1.100 / `0.1.0-beta.3`。
> 采集方式：`Scene` 打开 `enable_statistics`，报告 `builderSdk` / `builderFiles` / `builderBodies` / `inferTypes`
> 各阶段耗时与 RSS（Linux 读 `/proc/self/statm`，macOS 走 `mach_task_basic_info`）。

## 复现

```bash
cargo run -p arkanalyzer --example perf_scene -- --project tests/resources/scene --infer 1
cargo run -p arkanalyzer --example perf_scene -- --project tests/resources/viewtree --infer 1
cargo run -p arkanalyzer --example perf_scene -- --project tests/resources/callgraph --infer 1
cargo run -p arkanalyzer --example perf_scene -- --project tests/resources/Sdk --infer 1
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
2. ✅ `cargo xtask profile` 与 `cargo xtask parity` 已接入（见 [local-checks.md](local-checks.md)），可直接作为回归基线。
3. 定 `Idx<T>` / newtype ID、Arena 边界与 Symbol 策略（M1.7 的不可逆决策）。

## 构建阶段细分（2026-12-14，viewtree）

`cargo xtask profile tests/resources/viewtree 1` 直接输出构建阶段计数器（statistics 开启时收集）。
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
