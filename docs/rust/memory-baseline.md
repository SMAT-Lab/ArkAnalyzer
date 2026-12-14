# 内存与耗时基线（P0 profiling）

> 目的：为 [memory-optimization-rust-vs-ts.md](memory-optimization-rust-vs-ts.md) 的 S1–S8 提供实测输入，
> 先回答“时间与内存在哪里”，再决定优化落地范围。
>
> 日期：2026-12-14；机器：macOS arm64（Apple Silicon）；工具链：Rust 1.100 / `0.1.0-beta.3`。
> 采集方式：`Scene` 打开 `enable_statistics`，报告 `builderSdk` / `builderFiles` / `builderBodies` / `inferTypes`
> 各阶段耗时与 RSS（Linux 读 `/proc/self/statm`，macOS 走 `mach_task_basic_info`）。

## 复现

```bash
cargo run -p arkanalyzer --example profile_scene -- tests/resources/scene 1
cargo run -p arkanalyzer --example profile_scene -- tests/resources/viewtree 1
cargo run -p arkanalyzer --example profile_scene -- tests/resources/callgraph 1
cargo run -p arkanalyzer --example profile_scene -- tests/resources/Sdk 1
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

`viewtree` 端到端从 16.9 s 降到 6.7 s；IR 输出与优化前逐字节一致（`scene` 0 diff，`viewtree`/`Sdk` 的 diff 行数不变：
214/170、320/320）。

剩余热点：`infer:class`（每次约 1.55 s）与 `infer:static-invokes`（约 850 ms）。按语句类型拆开后，
三次 sweep 合计 Assign 1553 ms、Invoke 1686 ms，其余语句类型可忽略；两者都落在 `infer_value` 的
`InstanceInvokeExpr` / `InstanceFieldRef` 分支上（`resolve_invoke` 与 `find_method_by_name` 仍会克隆签名、
按名字扫描方法）。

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

1. 继续拆 `infer:class`：`resolve_invoke` 去掉签名克隆、`find_method_by_name` 建索引，目标是把 Invoke 分支的 1.7 s 压下去。
2. 把 `profile_scene` 接入 `cargo xtask`（例如 `cargo xtask profile --project ...`），作为回归基线。
3. 定 `Idx<T>` / newtype ID、Arena 边界与 Symbol 策略（M1.7 的不可逆决策）。
