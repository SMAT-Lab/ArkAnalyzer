# ArkAnalyzer Rust 化路线图

> 状态：v2，2026-12-09 创建，2026-12-10 合并 API 与 HomeGraph 缺口清单，2026-12-14 按实测重算 §2 / §3 / §6 / §12
> 目标：ArkAnalyzer（AA）以 Rust 为唯一分析内核，对外发布统一 Rust lib，同时保持 TypeScript npm API 基本不变，TS 内部通过 napi 调用 Rust。
> 基线：Rust 迁移工作在 `rust-poc` 分支（`master` 不包含 `rust/`）；设计与目录结构见 [directory-structure.md](directory-structure.md)。
>
> 配套技术文档：[memory-optimization-rust-vs-ts.md](memory-optimization-rust-vs-ts.md)（内存布局与 Rust/TS 双实现方案）、[api-reference.md](api-reference.md)（Rust 对外 API）、[ts-vs-rust-api.md](ts-vs-rust-api.md)（TS/Rust API 对照）、[homegraph-integration-gaps.md](homegraph-integration-gaps.md)（HomeGraph 接入缺口逐项清单）。

## 1. 目标

### 1.1 最终形态

一层依赖、两个门面与发布策略见 [architecture.md](architecture.md)。

同时保留两条交付线：

- **Rust 用户**：依赖 `arkanalyzer` crate。
- **现有 npm 用户**：继续 `import { Scene, ArkFile, ... } from 'arkanalyzer'`，行为、类型和主要 API 不变。

### 1.2 范围

**MVP 范围**

- ArkTS/TS 项目扫描与 Scene 构建
- ArkFile/ArkClass/ArkMethod/ArkField/ArkNamespace/ArkBody
- IR、CFG
- `Scene.inferTypes` 及 IR/类型推导
- text/JSON/DOT 输出
- Scene 查询 API
- napi 适配与 TS 核心门面
- 错误模型、诊断、文档、发布工程

**后续范围**

- ViewTree、Dominance、SCC、ModuleDepGraph、FileDepGraph
- ArkModule、ModuleBuilder、模块分析
- callgraph / pointer analysis
- VFG
- dataflow
- SSA transformer
- statistics
- C++ frontend / ABC / ArkTS 1.2
- 原 CLI/scripts 的完整等价

**明确不在 MVP 范围**

- 与 TS 内部实现逐行等价
- 预编译二进制通过 crates.io 分发
- 浏览器/wasm 运行时
- C++ 前端完整替代

## 2. 当前基线

截至 2026-12-16（本节数字为本轮实测，命令见行内说明）：

| 项 | 状态 |
|---|---|
| Rust workspace | 7 个 crate，版本 `0.1.0-beta.3` |
| 测试与构建 | `cargo test --workspace --locked`：849 passed / 0 failed；`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过；强制 native 门禁 `cargo xtask native-on`：0 failed / 1684 passed（146 个文件） |
| Rust 公共门面 | Scene / 模型 / IR / CFG / 类型 / 签名 / 错误 / dump，另加 callgraph、模块构建选项、source / graph / ViewTree printer |
| 类型推导 | `tests/resources` 44 个资源目录中 **31 个** text IR 逐字节一致（`cargo xtask parity`），13 个有 diff：Sdk、arkIRTransformer、callgraph、cfg、classTransformer、exports、inferType、model、pta、reachingDef、save、type、viewtree；逐目录数字见 [ir-parity-baseline.md](ir-parity-baseline.md) 与 [implementation-report.md](implementation-report.md) |
| 输出 | text / DOT / JSON；source printer（声明层 + if/else）、Graph printer、ViewTree printer（DOT + JSON）已有；阶段统计报告可从 `Scene::statistics_report`、napi 与 CLI `--statistics` 获取 |
| napi 适配器 | 193 个 `#[napi]` 项：handle、枚举、按名/路径/签名查询、诊断、异步、源码与行表、ViewTree、模块、PTA、调用图、统计、模型编辑与列式快照；`cargo xtask native-smoke` 全绿 |
| TS 侧 `src/native/` | ✅ 2026-12-14 从 dangling commit `93d29d02` 恢复（8 个源文件、平台包、6 个 native 用例、API 基线）；`npx vitest run tests/unit/native` 32 passed；门面已扩展到快照/ViewTree/模块/PTA/统计/编辑入口 |
| 分析子系统 | callgraph + CHA/RTA 完成；PTA 11 个 fixture 中 9 个对拍通过；ViewTree 36 个 golden 用例通过；VFG / dataflow 首片；SSA 定义侧 + phi；statistics 模块未接入 Scene |
| C++ / ABC | 无实现，仅有 [cpp-frontend-integration.md](cpp-frontend-integration.md) 方案稿 |
| crates.io 流水线 | 已建立；三个 crate 尚未实际发布（缺 registry 凭证） |

当前最大缺口：

1. TS 默认路径已切到 native（`nativeMode()` 默认 `on`，`ARKANALYZER_LEGACY_TS=1` 回滚）；强力门禁 `cargo xtask native-on` 全绿。剩余工作是把逐目录 IR diff 继续收敛（14 个目录有差异）。
2. napi 的模型枚举已有列式快照，但分析与增量查询仍是逐次调用（3.5 的硬约束未完全满足）。
3. A7（注释）、A9（模型编辑）、A11（统计接线）、A10（语句级源码回写）未收口。
4. `inferTypes` 决定 15 个资源目录的 IR diff（`Sdk` 320 行、`inferType`/`type`/`model`/`save`/`exports`）。
5. M1.7 的布局不变量（`Idx<T>` / newtype ID、Arena 边界、Symbol 策略）未定。

## 3. 缺口清单（API × HomeGraph）

两个驱动源，优先级在这里统一裁决：

- **API 等价**：让 TS 用户不改代码就能拿到 Rust 能力（M1–M5）。
- **HomeGraph 接入**：让 ArkTS 抽取从 TS 切到 Rust（P0–P3）。

逐字段明细在 [ts-vs-rust-api.md](ts-vs-rust-api.md) 与 [homegraph-integration-gaps.md](homegraph-integration-gaps.md)；**本节是优先级的单一来源**，两份明细文档随实现更新。

### 3.1 API 缺口（TS 有、Rust 无）

| # | 缺口 | 现状（2026-12-14） | 归属 |
|---|---|---|---|
| A1 | 按签名 / 按路径查询 | ✅ `get_file_by_sig` / `get_file_by_path` / `get_file_by_name` / `get_class_with_name` / `get_method_with_name` / `get_namespace_with_name` | M1.4 |
| A2 | 反向引用 | ✅ `get_declaring_ark_file` / `get_declaring_ark_class` / `get_declaring_ark_namespace` | M1.4 |
| A3 | 类型对象 | ✅ `Scene::get_type(id) -> Option<TypeData>` | M1.4 |
| A4 | 方法直达 CFG | ✅ `ArkMethod::get_cfg(&scene)` / `get_cfg_id()` | M1.4 |
| A5 | 构建后 CFG 状态 | ✅ 收尾缓存起始块；`Cfg::rebuild_stmt_maps()` 恢复按语句查询 | M1.4 |
| A6 | 源码与行表 getter | ✅ file / class / method / namespace 的 `get_code`；`ArkFile::get_line_starts` | M1.4 |
| A7 | 注释 / JSDoc | ✅ 三个开关落地：class/method/field/namespace 挂 leading/trailing comments 与 JSDoc（`get_comments`/`get_jsdoc`）；SDK 与语句级注释未覆盖 | M1.2 |
| A8 | def-use 构建器 | ✅ `Cfg::build_def_use_chains`（opt-in），4 个单测 | M4.6 前置 |
| A9 | 模型编辑 API | ✅ `remove_file/class/method/field` + `compact_occupied_memory`（同步维护文件/类索引与 registry）；写模型仍显式传 `&mut Registry` | M1.1 |
| A10 | 输出家族 | ✅ text/DOT/JSON + source（声明层 + if/else + while/for + **try/catch/finally** + **switch**，case 标签/fallthrough/break 与嵌套结构均已还原；**Phi** 按 `phi(a, b)` 渲染）+ Graph + ViewTree | M4.1 / M4.5 |
| A11 | 统计与内存观测 | ✅ `Scene` 接入 builder/builderSdk/builderFiles/builderBodies/inferTypes 打点与签名快照，facade/napi 可导出报告（V8 heap 两列仍为 0） | M4.8 |
| A12 | 工具与 AST | 🟡 `int_map` / `packed_sparse_map` / `sparse_bit_vector` 已从 facade 导出；轻量 `Logger`（级别/模块/tag，`ARKANALYZER_LOG_LEVEL`、`ARKANALYZER_LOG_FILE`）已提供；AST 未迁移 | 待决策（第 11 节） |
| A13 | 分析子系统 | 🟡 callgraph/RTA ✅、PTA 部分、VFG/dataflow 首片、SSA 定义侧、C++ 缺 | M4 |

### 3.2 HomeGraph 接入缺口

| 层 | 缺口 | 影响 | 归属 |
|---|---|---|---|
| P0 | napi handle 化 + 枚举/按名查询 + 诊断 + 异步 + 源码 getter | ✅ 已关闭（173 项 napi 入口，smoke 全绿） | M2.2 |
| P0 | ModuleBuilder / `analyseByModule` / 按模块驱逐 | ✅ Rust + napi `buildSceneByModule` / `disposeModule`；万级 RSS 门禁未验证 | M4.2 |
| P1 | ViewTree | ✅ 模型 + builder + DOT/JSON printer，36 个 golden 通过，已过 napi | M4.1 |
| P1 | `dispose` / 模块级释放 | ✅ `dispose_module` / `dispose_all_modules` | M4.2 |
| P1 | 批量 / 列式 ABI | 🟡 模型/单文件/类/命名空间/方法/模块/调用图/PTA 列式快照已落地，场景/单文件/类/模块/调用图/PTA 支持 `ARKB` 二进制；场景快照支持文件/类级过滤，TS 侧二进制解码与场景增量快照（按已知 id 差分）已落地 | 3.5 |
| P2 | IR 表达式级访问器、`getComments` | 🟡 表达式访问器有；注释仍缺 | M1.2 / M2.2 |
| P3 | callgraph/VFG/dataflow/SSA | 🟡 callgraph/RTA ✅、PTA 部分、VFG/dataflow 首片、SSA 定义侧 | M4.3–M4.7 |

### 3.3 合并优先级

1. **M3：TS 默认切到 native**（门面已恢复，回滚开关与双跑门禁待补齐）。
2. **napi 批量 / 列式 ABI**（3.5）——按属性往返已不可接受。
3. **M1.7 布局不变量**——M1 收口。
4. **A10 source printer 语句回写**（switch/try/Phi；loop 已完成）。
5. **`inferTypes` 与 TS 逐 IR 对齐**（当前 **31/44** 目录一致；剩余差异以 TS 基线未解析/联合顺序/闭包长尾为主，逐项原因见 [implementation-report.md](implementation-report.md) 第 4 节）。
6. **M1.7 布局不变量**（`Idx<T>` / newtype、Arena 边界、Symbol 策略）。
7. 其余子系统深化（PTA 对拍、VFG/dataflow、C++）。

> 只为 HomeGraph 服务时 P3 可整体后置：它服务的是 TS API 等价，不是 ArkTS 抽取。

### 3.4 缺口与里程碑映射

| 里程碑 | 承载缺口 |
|---|---|
| M1.1 | A9 |
| M1.2 | A6、A7 |
| M1.4 | A1、A2、A3、A4、A5、A6 |
| M2.2 | P0 napi（handle / 枚举 / 按名 / 诊断 / 异步 / 源码） |
| M4.1 | A10、ViewTree、Graph 族 |
| M4.2 | ModuleBuilder、`analyseByModule`、`dispose` / 驱逐 |
| M4.3–M4.7 | A13（callgraph / PTA / VFG / dataflow / SSA） |
| M4.8 | A11 |
| M4.9 | C++ / ABC |
| M5 | A12 决策落地、API freeze |

### 3.5 HomeGraph 硬约束

- 规模：`scene_board_ext` 11,663 文件必须跑完，峰值 RSS 不高于当前 3,067.6 MB。
- 形态：不接受「每属性一次 napi 往返」；ArkTS 的「读模型 → 产节点/边」应整段留在 Rust，跨边界只有一个 buffer（列式 ABI）。
- 顺序：P0/P1 未落地前，`.ets` 继续走 TS 路径；半桥比不桥更糟。
- 验证：同一工程双管线逐字段 diff + 落库行级对比 + wall/RSS 对比，门禁复用 HomeGraph 已入库脚本。
- 当前判定（2026-12-14）：Rust 侧 P0/P1 已具备，但 TS 门面缺失、且没有列式 ABI，HomeGraph **仍不切** `.ets`。

### 3.6 缺口状态追踪

> 随实现更新。里程碑 exit gate 以本表中归属自己的缺口归零为准。

| 缺口 | 当前状态 | 关闭里程碑 |
|---|---|---|
| A1 按签名 / 按路径查询 | ✅ 已关闭（core + napi） | M1.4 |
| A2 反向引用 | ✅ 已关闭 | M1.4 |
| A3 类型对象 | ✅ 已关闭 | M1.4 |
| A4 方法直达 CFG | ✅ 已关闭 | M1.4 |
| A5 构建后 CFG 状态 | ✅ 已关闭（起始块缓存 + `rebuild_stmt_maps`） | M1.4 |
| A6 源码 / 行表 getter | ✅ 已关闭 | M1.4 |
| A7 注释 / JSDoc | ✅ 已关闭（模型级；语句级与 SDK 未覆盖） | M1.2 |
| A8 def-use 构建器 | ✅ 已关闭（opt-in） | M4.6 |
| A9 模型编辑 API | ✅ 已关闭（删除 + compact；写模型签名待 M5 收敛） | M1.1 |
| A10 输出家族 | ✅ 已关闭（switch、try/catch/finally、Phi 均可回写） | M4.1 / M4.5 |
| A11 统计与内存观测 | ✅ 已关闭（阶段打点 + 报告；V8 heap 列为 0） | M4.8 |
| A12 工具与 AST | 🟡 部分（core 有，facade 未导出；AST 未迁移） | 第 11 节 → M5 |
| A13 分析子系统 | 🟡 基本落地、成熟度分层 | M4.3–M4.7 |
| P0 napi 桥 | ✅ 已关闭 | M2.2 |
| P0 ModuleBuilder | ✅ 已关闭（Rust + napi） | M4.2 |
| P1 ViewTree | ✅ 已关闭（Rust + napi） | M4.1 |
| P1 dispose / 驱逐 | ✅ 已关闭 | M4.2 |
| P1 批量 / 列式 ABI | 🟡 模型快照已落地；分析快照与二进制编码未开始 | 3.5 |
| P2 IR 原语 / 注释 | 🟡 原语已关闭，注释未开始 | M1.2 / M1.4 / M2.2 |
| P3 callgraph/VFG/dataflow/SSA | 🟡 分层（见 A13） | M4.3–M4.7 |

## 4. 路线原则

1. **绞杀式迁移，不做一次性切换**
   TS 实现保留在 feature flag/fallback 后面，等 Rust 路径通过双跑对比后再切默认。

2. **Rust 承载业务逻辑，TS 只做门面**
   TS 负责公共 API、handle 包装、DTO 转换和 JS 语义兼容，不重新实现分析逻辑。

3. **API 兼容是门禁**
   `lib/index.d.ts` 用 API Extractor 基线对比；`src/index.ts` 不泄漏 `Native*` 类型。

4. **等价性优先于“看起来能跑”**
   单元测试、IR 逐字节 diff、app replay、stdout/exit code 都要有基线。

5. **不支持的输入必须明确失败**
   公开 API 不允许因合法 ArkTS 输入 panic；不支持语法返回 `UNSUPPORTED`，不静默降级。

6. **里程碑发布，不承诺日历**
   以 M0–M5 的 exit gate 推进；每个阶段可独立发 beta。

## 5. 里程碑总览

| 里程碑 | 目标 | 相对规模 | 依赖 | 承载缺口（第 3 节） |
|---|---|---|---|---|
| M0 | 结构落地与发布骨架 | S | 无 | — |
| M1 | Rust Core MVP：inference + printers + API | XL | M0 | A1–A7、A9 |
| M2 | napi + TS 核心门面 | L | M1；枚举面依赖 M1.4 | P0（napi 桥）、P2 —— Rust 侧完成；**TS 门面源码缺失** |
| M3 | TS 默认切到 native core | M | M2 | — |
| M4 | 补齐 AA 外围能力 | XL | M2（M4.1 / M4.2 不依赖 M3） | A8、A10–A13、P0（ModuleBuilder）、P1 |
| M5 | 2.1.0 稳定与去 fallback | M | M3 / M4 | A12、全部缺口收敛 |

关键路径：

```text
M0 -> M1（M1.4 查询补全 / M1.2 infer）-> M2（napi P0）-> M3（默认切换）-> M5（2.1.0）
                                              └-> M4.1 / M4.2（HomeGraph 前移）-> M4.3–M4.9
```

**`inferTypes` 是整个路线的最长单项，应在 M1 最优先启动。**

**服务 HomeGraph 时，`M1.4 -> M2.2 -> M4.2 -> M4.1` 是必须串行的四段**，其余 M4 工作可穿插。

## 6. 详细阶段

### M0：结构落地与发布骨架

状态：完成（`0.1.0-beta.3`）。

交付：

- workspace + `crates/arkanalyzer*`
- facade / napi / CLI / xtask / tests 骨架
- SDK 资产、crate 内测试 fixture
- LICENSE / NOTICE / README / 文档
- crates.io 发布 workflow
- `0.1.0-beta.1`

Exit gate：

- `cargo test --workspace --locked` 通过
- `cargo check/build --workspace --locked` 通过
- `cargo package -p arkanalyzer-parser` 通过
- 目录与 `docs/rust/directory-structure.md` 一致

收尾完成：

- `cargo package` 全链路按发布顺序验证
- `cargo fmt` / clippy 纳入 CI，且 `cargo clippy -- -D warnings` 通过
- Rust API 文档（`docs/rust/rust-api.md`）与 facade 示例补齐

### M1：Rust Core MVP

目标：Rust 用户可以不依赖 TS/napi 完成“建 Scene → 推导类型 → 输出 IR”。

本阶段关闭的缺口：A1–A7、A9（见 3.6）。

当前进度（2026-12-14）：

| 子项 | 状态 |
|---|---|
| M1.1 公共 API / 错误模型 | 🟡 `ArkError`/`Result` 已下沉到 core，`try_build_*` 已传播配置/项目读取错误；解析诊断尚未作为构建错误 |
| M1.2 类型推导 | 🟡 初版 pass；`tests/resources` 44 个目录 31 个一致（ifds/checker 本轮修复），剩余差异集中在 Sdk/inferType/type/model |
| M1.3 输出面 | 🟡 text/DOT/JSON + source/Graph/ViewTree printer；JSON 尚未与 TS golden 对齐 |
| M1.4 Scene 查询 | ✅ A1–A6 已关闭：按签名/路径/名称查询、声明者反查、`get_type`、`ArkMethod::get_cfg`、四个模型的 `get_code`、构建后起始块缓存 |
| M1.5 parser 诊断 | ✅ `ParseResult` + `ParseDiagnostic` + `parse_*_result` |
| M1.6 文档与示例 | 🟡 已加 dump_dot/dump_json/infer_types；TS/Rust IR 对比脚本已加 |
| M1.7 内存布局 | 🟡 P0 profiling 已落地；源码默认懒读（峰值 RSS −10~13%）；决策见 [layout-decisions.md](layout-decisions.md)；M1.7-b ✅ 已完成（Cfg 区域、Registry 缓存、stmt/block 映射、block_remap/for_of_spliced、ArkClass 与 Scene 名索引、`Cfg.starting_*`/`entry_block`） |

#### M1.1 公共 API 与错误模型

- `arkanalyzer` 门面收敛：
  - `Scene` 构建、`infer_types`、dump、查询
  - `SceneConfig` / `SceneOptions`
  - `ArkFile/ArkClass/ArkMethod/ArkField/ArkNamespace`
  - `Cfg/BasicBlock/Stmt/Value/Type/Signature`
- 引入 `ArkError` / `Result`，公开 API 不再静默跳过 IO/配置错误。
- 新 type ID/签名 ID，减少裸 `i32/u32` 和负值哨兵。
- 关键枚举加 `#[non_exhaustive]`。
- 公开 API 去 panic：napi 边界 `catch_unwind`，core 返回错误。
- facade 的模块收敛为 `api` + `prelude`，内部模块逐步 `pub(crate)`。
- 模型编辑 API 补全（A9）：`remove_*` / `compact*` 的 Rust 等价，以及写模型时不必到处传 `&mut Registry` 的封装。

#### M1.2 类型推导

- 移植 `Scene.inferTypes(times)`。
- 移植 `IRInference` / `TypeInference` / `ModelInference` / `ValueInference` / `ArkTsInference`。
- 覆盖：
  - 字段/局部变量/参数类型
  - invoke/field ref/array ref 解析
  - 泛型/别名/TypeQuery/Keyof
  - SDK 类型解析
  - `inferTypes(1)` / `inferTypes(2)` 迭代语义
- 增加 `tests/inference_*.rs` 黄金用例。
- 与 TS 录制结果做逐方法/逐 IR diff。
- 注释与 JSDoc（A7）：`enableLeadingComments` / `enableTrailingComments` / `enableJSDoc` 从空转变为真正落到模型，并补 `get_comments`。

#### M1.3 输出面

- `dump_file_to_ir` 保持文本输出兼容。
- 新增 JSON printer，字段名/顺序与 TS 对齐。
- 新增 DOT printer（CFG/类图至少一种）。
- 输出 API 统一为：
  - `dump_file`
  - `dump_project`
  - `DumpFormat::{Text, Json, Dot}`
- 大输出走批量 API，避免逐节点 napi。
- 源码 / Graph / ViewTree printer 不在本阶段（A10，见 M4.1）：M1 只保证 text / JSON / DOT 三种 dump。

#### M1.4 Scene 查询与构建

- `get_file/get_files/get_class/get_classes/get_method/get_methods`
- 按签名/按名/按路径查询（A1）：`get_file_by_sig`、`get_class_with_name`、`get_file_by_path`
- 声明者反查（A2）：`get_declaring_ark_file` / `get_declaring_ark_class`
- 类型解析（A3）：`Scene::get_type(id) -> Option<TypeData>`
- 方法直达 CFG（A4）：`ArkMethod::get_cfg`，避免 `body` + `scene.cfgs[idx]` 两跳
- 源码与行表 getter（A6）：`get_code` / `get_line_starts`
- `build_scene_from_project_dir` / `build_scene_from_files`
- 模块/SDK 查询
- `dispose/clear` 或显式生命周期
- 保留 CFG `stmt_to_block` 等构建后查询所需状态，或改成显式 build-phase 选项（A5）。
- IR 表达式级访问器（P2）：覆盖 TS 的 `Expr` 家族（instance/static/ptr invoke、new、new array、cast、typeof、await 等），供 DummyMain / RTA 这类消费者使用。

#### M1.5 parser 收口

- `parse` 返回 `ParseResult { arena, root, diagnostics }`。
- 诊断包含位置、消息、错误码（至少稳定 code）。
- 把 AST diff 语料和 harness 移入 crate 测试，不再依赖 `rust/internal`。
- 增加 fuzz/错误恢复用例。

#### M1.6 文档与示例

- `examples/build_scene.rs`
- `examples/infer_types.rs`
- `examples/dump_json.rs`
- `cargo doc` 可读；facade 公共项有 rustdoc。
- 迁移友好：公共 API 覆盖 `#[doc(alias = "<TS 名>")]`，crate 文档内置 TS→Rust 速查表（见 [ts-migration-guide.md](ts-migration-guide.md) 第 6 节）。

#### M1.7 内存布局与数据表示（与 M1.2 并行）

- 以 [memory-optimization-rust-vs-ts.md](memory-optimization-rust-vs-ts.md) 为设计输入。
- 在 M1 先锁定不可逆的布局决策：
  - `Idx<T>` / newtype ID，避免裸 `u32` 混用
  - Arena 生命周期边界（至少以 `ArkBody` 为单位）
  - `TypeId` / `TempTypeId` 两段，封存后只读
  - 字符串 `Symbol` / 长文本回读策略
  - IR 热路径采用 AoS 还是 SoA，以及枚举 side table 策略
- 先做 P0 profiling，再决定 S1–S8 的落地范围；不要在 M1 一次性做完所有优化。
- M1 只要求“布局可演进、语义正确、可测量”，不要求达到最终内存目标。

Exit gate：

- `cargo test --workspace --locked` 通过。
- 新 API 示例可运行。
- `tests/resources` 小项目 text IR 与 TS `--infer 1` 一致。
- photos/大型语料 IR diff 达到约定阈值，差异全部有归类。
- 合法 ArkTS 输入不 panic。
- `cargo package -p arkanalyzer` 可通过（parser/core 已按序发布或本地 registry 可用）。
- 3.6 中归属 M1 的缺口（A1–A7、A9）全部标记为已关闭。
- 发布 `0.1.0-beta.2`。

### M2：napi 桥与 TS 核心门面

目标：TS 侧 `Scene` 及核心模型类通过 napi 调 Rust，公共 API 不变。

本阶段关闭的缺口：P0（napi 桥）与 P2 的跨边界部分；napi 枚举面同时是 A1–A6 的对外投影（见 3.6）。

> 状态（2026-12-14）：napi 协议与覆盖已在 Rust 侧完成并扩展到 ViewTree / 模块 / PTA / 统计 / 模型编辑 / 列式快照（193 个 `#[napi]` 项，`cargo xtask native-smoke` 全绿）。TS 侧 `src/native/`、`packages/arkanalyzer-native`、native 单测与 API 基线已于 2026-12-14 从 dangling commit `93d29d02` 恢复，`tests/unit/native` 27 passed，`tsc --noEmit` 0 error；M2 的 exit gate 可在本地复现，剩余外部依赖是多平台 CI、HomeGraph 端到端与 registry 发布凭证。

#### M2.1 napi 协议

- `NativeScene` 持有 `Arc<Mutex<Scene>>`。
- 子对象 handle：`(scene_id, kind, id)`。
- TS `src/native/handles.ts` 做 handle → wrapper 缓存。
- 统一 `ArkError` → JS `Error`，带稳定 `code`。
- `NATIVE_API_VERSION` 校验。
- 所有 napi 入口 `catch_unwind`。
- 同步 API 优先；异步只作为新增接口。

#### M2.2 napi 覆盖

按依赖顺序暴露：

1. Scene：build / infer / fileCount / getFiles / dump
2. ArkFile：classes、namespaces、imports、exports、AST 兼容入口
3. ArkClass：fields、methods、heritage、category
4. ArkMethod：signature、body、CFG、locals、params
5. ArkField / ArkNamespace / ArkBody
6. CFG / BasicBlock / Stmt / Value
7. Type / Signature

HomeGraph P0 额外要求（见 3.2），与上面的覆盖一起排期：

- handle 化全部模型对象，TS 侧缓存 wrapper；
- 枚举型 API：classes(file)、methods(class)、fields、imports/exports、decorators、cfg、stmts、locals、parameters、blocks；
- 按名查询：getImportInfoBy、getExportInfoBy、getMethodWithName、getFileByPath；
- 诊断通道：解析诊断聚合为构建错误；
- 源码/行表 getter：getCode、getLineStarts；
- 异步或分块入口，避免一次构建长时间阻塞 JS 线程。

每个 `src/native/api/*.rs` 只做参数/结果转换，不写分析逻辑。

#### M2.3 TS 门面

- 新增 `src/native/{loader,binding.d.ts,handles,convert,errors,protocol}.ts`。
- 保持 `src/index.ts` 导出列表不变。
- `Scene.ts`、`core/model/*`、`core/base/*`、`core/graph/*` 改为 native 代理。
- 保留纯 TS 工具（Logger、IntMap、PackedSparseMap、Canonicalizer、`ts`）。
- 处理兼容硬点：
  - `export { ts }`：保留 `ohos-typescript`
  - `ArkFile.getAST()`：TS 侧懒解析，不伪造 Rust AST
  - `SignatureCanonicalizerRegistry.getInstance()`：单例门面或显式弃用
  - Type 子类 `instanceof`：native kind → TS factory
  - `Map`/`Set` 对象身份：handle 缓存
  - 回调 API：同步 `Function`，跨线程 `ThreadsafeFunction`
- 未迁移的 callgraph/VFG/dataflow/SSA/C++ 保持 TS 实现。

#### M2.4 API 兼容门禁

- API Extractor 基线：`lib/index.d.ts`。
- `tests/native/api-compat.test.ts`。
- 现有 vitest 全绿。
- 双跑对比：TS 旧实现 vs TS+napi，覆盖 tests/resources 与 photos。

#### M2.5 原生包

- `packages/arkanalyzer-native/` 平台包。
- Linux x64/arm64、macOS x64/arm64、Windows x64。
- 主包按平台加载，缺失时给出清晰错误。
- CI 构建 napi 并跑 e2e。

Exit gate：

- `npm run build` 通过，`lib/index.d.ts` 无非批准差异。
- 现有 vitest 通过。
- `Scene` + `inferTypes` + `getFiles` 在 TS+napi 路径与 Rust 路径一致。
- 至少 Linux/macOS 两个平台原生包可加载。
- 3.6 中 P0（napi 桥）关闭：handle 枚举、按名查询、诊断通道、源码/行表 getter、异步入口均可用。
- HomeGraph 的非 ArkUI 抽取可在 native 路径端到端跑通（不含 ViewTree）。
- 发布 `0.1.0-beta.3`。

### M3：TS 默认切到 native core

状态：🟡 进行中。M2 TS 门面已恢复，`Scene` 通过 `ARKANALYZER_NATIVE=1` opt-in；
回滚开关 `ARKANALYZER_LEGACY_TS=1` 已落地并优先生效（`src/native/protocol.ts` +
`scene-proxy.ts`）。默认切换与双跑门禁未做，`package.json` 的 `main` 仍指向纯 TS 的 `lib/index.js`。

目标：核心路径默认走 Rust，TS 旧实现保留回滚开关。

> HomeGraph 把 `.ets` 切到 Rust 与这里的 npm 默认切换是两件事：前者以 3.6 的 P0/P1 全部关闭为准，后者只看本阶段 exit gate。

工作：

- `Scene`、核心模型、save 默认 native。
- 旧 TS 实现放到 feature flag/环境变量 `ARKANALYZER_LEGACY_TS=1`（已落地，优先于 native 开关）。
- 模式开关 `ARKANALYZER_NATIVE_MODE=off|auto|on` 已落地，**默认已切到 `auto`**：addon 可加载则走 native，
  否则静默走 TS；`on` 失败按回退/严格规则处理。后续只差把默认调成 `on`（受双跑门禁与全量套件约束）。
- native 加载/构建失败时回退 TS 并显式告警（已落地：`getNativeFallbackReason()` + `process.emitWarning`；
  `ARKANALYZER_NATIVE_STRICT=1` 直接抛错）。
- 统一错误、日志、时间戳、退出码行为。
- 修复 wrapper 兼容问题：重载、getter、异常文本、对象身份、回调。
- 性能/内存基线：build、infer、dump 的 wall time 与 RSS。
- 增加回滚文档和一键切换。
- 双跑门禁（已起步）：`tests/unit/native/native-parity.test.ts` 对普通项目与 ArkUI 项目逐实体比较
  场景列式快照与**单文件列式快照**（文件/类/方法/字段），并与 text IR 对比；
  CHA 侧已覆盖**节点签名集合（两个项目）**与**边集合（普通项目）**；
  `npm run test:native` 见 [local-checks.md](local-checks.md)。
- 已知双跑差异：ArkUI 项目的 builder 闭包调用，Rust CHA 记为直接边（`build() -> %AM0$build(...)`），
  TS CHA 走 dynamic call site 表达，因此边集合门禁暂只覆盖普通项目；节点集合两边一致。
- PTA 双跑（已落地，方法级）：以 `entry` 为入口分别跑 TS `pointerAnalysisForMethod` 与 native
  `getPtaSnapshot(entryId)`，按 `类::方法::局部` 比较 points-to 计数，普通局部全部一致；
  `this` 局部被排除（TS 把 this 映射到 PagNode，Rust 以 ThisRef 建模，计数口径不同）。
  求解器计数器（`processed_*`/`iterations`）仍只作诊断信息，不参与断言（节点粒度不同）。
- 强制 `on` 的覆盖缺口已实测并归档到 [m3-native-gaps.md](m3-native-gaps.md)：全量套件
  619/1667 失败（64 个文件）；镜像默认类后复查为 657/1669（63 个文件，浅层镜像移动失败面而非消除）。
  根因是 native 只镜像模型骨架、缺 body/CFG/IR/AST/行表/类型结果；`on` 之前必须先补深层镜像或按 API 回退。
- 可行性已验证：Rust JSON IR 与 TS `JsonPrinter` 在 `defUseChain` 上逐字节一致（12590 字节、0 处结构化差异），并由 `getFileJson` + native 门禁固化；
  因此镜像路线只需实现「JSON → TS 模型」反序列化与惰性注入。

Exit gate：

- npm 默认路径使用 Rust core。
- 全量 vitest + app replay 通过。
- API Extractor 无未批准差异。
- 性能/内存不超过约定预算；超过预算的差异有解释。
- 发布 `0.1.0-beta.4`；后续进入 `2.1.0` 稳定阶段。

### M4：补齐 AA 外围能力

状态（2026-12-14）：M4.1 部分（source printer 仅声明层 + if/else；ViewTree 模型/builder/DOT+JSON 完成、36 个 golden 通过）；M4.2 完成（模块发现、依赖图、按模块构建与释放，万级 RSS 未验证）；M4.3 完成（CallGraph + CHA/RTA + CLI `cg`）；M4.4 部分（PTA 9/11 fixture 对拍）；M4.5 / M4.6 首片（VFG、到达定义）；M4.7 定义侧（SSA phi 插入，读侧重命名未完成）；M4.8 模块完成但未接入 Scene；M4.9 无实现。

目标：把 `src/index.ts` 中仍由 TS 承载的能力逐步迁到 Rust/napi。

本阶段关闭的缺口：A8、A10–A13、P0（ModuleBuilder）、P1（ViewTree / dispose）（见 3.6）。

按工作流拆分，每条都有独立 golden 语料和 exit gate：

| 工作流 | 内容 | 规模 |
|---|---|---|
| M4.1 Graph | ViewTree、Dominance、SCC、Base/ImplicitGraph、ModuleDepGraph、FileDepGraph；A10 的 source / Graph / ViewTree printer | L |
| M4.2 Modules | ArkModule、ModuleBuilder、模块分析、依赖图；`dispose` / 按模块驱逐（P1） | L |
| M4.3 CallGraph | CHA/RTA、CallGraphBuilder、统计 | XL |
| M4.4 PointerAnalysis | Pag/PagBuilder、PointerAnalysis、PTS | XL |
| M4.5 VFG | DVFG、DVFGBuilder | L |
| M4.6 Dataflow | ReachingDef、GenericDataFlow、Solver；前置 `Cfg::def_use_chains` 构建器（A8） | L |
| M4.7 SSA | StaticSingleAssignmentFormer | M |
| M4.8 Statistics | StageStatistics/Reporter | S |
| M4.9 C++/ABC | C++ frontend、ABC/ArkTS1.2 推导 | XL，可选 |

> 服务 HomeGraph 时 M4.2（ModuleBuilder）、M4.1（ViewTree）前移到 M2 之后立即启动；M4.3–M4.7 可后置（HomeGraph 自建 RTA）。见 3.3。

Exit gate：

- 对应 TS 公共 API 有 Rust 实现或明确 deprecated。
- 对应 `src/index.ts` 导出不缺失。
- 黄金测试/API Extractor 通过。
- 3.6 中归属本阶段的缺口全部关闭。
- ModuleBuilder 驱逐在 `scene_board_ext`（11,663 文件）上跑完，峰值 RSS 不高于 3,067.6 MB。
- 各子系统可独立发 beta。

### M1–M4 内存优化子路线

> 详细方案与代码示例见 [memory-optimization-rust-vs-ts.md](memory-optimization-rust-vs-ts.md)。该文档不是独立里程碑，而是跨 M1–M4 的技术设计基线。

| 方案 | 主归属 | 说明 |
|---|---|---|
| S1 Arena + 句柄 | M1 | 数据模型地基；当前已有 `IrArena` 雏形，需统一 newtype/ID |
| S2 SoA | M1 → M3 | M1 定布局与边界；M3 依据 profiling 对热路径落地 |
| S3 CSR | M3 | 等 IR/CFG 稳定、profiling 证明邻接遍历是热点后再做 |
| S4 字符串驻留/压缩 | M1 → M3 | M1 定 `Symbol`/长文本回读策略；M3 做池化与压缩 |
| S5 两段式 Canonical | M1 | 类型/签名语义核心；两段 ID 与封存后只读必须在 M1 定 |
| S6 精确核算/分代驱逐 | M3 | 先有内存基线，再谈预算与驱逐；作为 M3 性能门禁 |
| S7 并行 + 确定性编号 | M3 → M4 | M3 做构建并行；M4 用于 callgraph/pointer 等分析并行 |
| S8 边界批量化 | M2 | napi API 设计必须避免逐节点穿越 |

实施节奏建议：

1. **M1 启动时**：P0 profiling + 布局不变量（S1/S5 + S4 决策）。
2. **M1 中后期**：对 IR 热路径做最小 S2；不阻塞 inference 正确性。
3. **M2**：S8 批量查询/扁平快照进入 napi 协议。
4. **M3**：S6 内存核算 + S7 构建并行 + S3（若 profiling 证明必要）。
5. **M4**：将 S7/S6 扩展到 callgraph/pointer/VFG 等大内存分析。

**不要把整份内存优化文档塞进 M1 的完成标准**：M1 的硬目标是语义与 API；内存优化是并行工作流，只有“布局不可逆决策”必须在 M1 前定。

### M5：2.1.0 稳定

状态：未开始（无 API freeze、无 `#[non_exhaustive]`、无跨平台 CI 验证、未发布 `2.1.0`）。

目标：核心 API 稳定，TS 默认路径完全 native，fallback 删除或只保留只读应急。

本阶段关闭的缺口：A12 的决策落地（工具类是否 Rust 等价、AST 是否只留 TS），并确认 3.6 全表归零或显式 deprecated。

工作：

- Rust facade API freeze；SemVer 策略。
- `#[non_exhaustive]`、newtype ID、错误码稳定。
- `#![deny(missing_docs)]`（至少 facade）。
- MSRV 1.85 验证、跨平台 CI。
- `cargo fmt --check`、`cargo clippy -D warnings`、`cargo audit`/deny。
- 性能/内存回归基线。
- 删除 TS 旧实现（或保留明确的 legacy feature）。
- crates.io 发布 `2.1.0`；npm 发布对应 stable 版本。

Exit gate：

- 所有公共 API 有文档和示例。
- 所有支持语料/真实项目 replay 通过。
- 无已知 panic/unsupported 静默降级。
- 发布流程可重复，版本/协议一致。
- 3.6 缺口表无「未开始」项；未关闭项必须是显式 deprecated 并有迁移说明。
- 2.1.0 release notes 列出 breaking changes 和已知限制。

## 7. 并行工作流

| 工作流 | 负责内容 | 可并行阶段 |
|---|---|---|
| W1 Rust API | facade、错误、查询、生命周期 | M1 开始 |
| W2 Inference | `inferTypes`、IR/Model/Value inference | M1 最长路径 |
| W3 Save | text/JSON/DOT | M1 起 |
| W4 napi | `arkanalyzer-napi`、handle、错误 | M1 API 形状稳定后 |
| W5 TS facade | `src/native`、包装类、API Extractor | M2 起 |
| W6 Quality/Release | CI、golden、发布、文档 | 全程 |
| W7 Optional AA | graph/modules/callgraph/VFG/dataflow/SSA/C++ | M3 后 |
| W8 Memory/Layout | Arena/SoA/CSR/字符串/Canonical/核算/并行/边界批量 | M1 起，跨 M1–M4 |

建议：

- M1 先做 API/错误模型，再并行 inference 与 save。
- napi 可以在 inference 未完成时先接 noinfer 路径；`inferTypes` 后补。
- TS wrapper 可以按类逐个迁移，不要求一次全量。
- 若优先服务 HomeGraph 的 ArkTS 抽取，W4/W7 的优先级要前移：napi handle、ModuleBuilder、ViewTree 是三个硬前提，排序见第 3 节（3.3），逐项明细见 [homegraph-integration-gaps.md](homegraph-integration-gaps.md)。

## 8. 验证与度量

### 8.1 测试层级

1. **单元测试**：parser、types、canonicalizer、IR、CFG、builders。
2. **黄金对比**：Rust vs TS 录制输出，逐字节/逐字段。
3. **app replay**：同一项目 + SDK，text/JSON/DOT、stdout、exit code。
4. **API 兼容**：API Extractor + `lib/index.d.ts` diff。
5. **napi e2e**：真实 npm 包加载、基础 Scene 流程。
6. **性能/内存**：build/infer/dump 的 wall time、RSS、峰值。
7. **稳定性**：fuzz parser、错误恢复、panic 统计。

### 8.2 度量指标

| 指标 | 目标 |
|---|---|
| Rust 测试通过率 | 100% |
| tests/resources IR diff | 100% |
| photos/大型语料 IR diff | ≥99.5%，差异全部归类 |
| 现有 vitest 通过率 | 100% |
| `lib/index.d.ts` 未批准差异 | 0 |
| 合法输入 panic | 0 |
| napi 崩溃 | 0 |
| 性能回归 | 不超过约定预算 |
| 文档覆盖 | facade 公共项 100% |

## 9. 风险

| 风险 | 影响 | 缓解 |
|---|---|---|
| `inferTypes` 体量大、耦合深 | 阻塞 M1/M2 | 作为 M1 独立里程碑；先移植 IRInference，再补 TypeInference；逐方法 golden |
| TS API 兼容（`ts`/`getAST`/单例/对象身份） | 无法“API 不变” | 保留 `ohos-typescript`；手写 TS wrapper；API Extractor 门禁 |
| napi 调用过碎导致性能下降 | 默认切换失败 | handle + 批量 DTO；热路径留在 Rust；基准测试 |
| C++/callgraph 范围膨胀 | 2.1.0 延期 | MVP 明确排除；M4 独立 beta；C++ 单独决策 |
| panic/不支持语法 | 生产崩溃 | 错误模型、catch_unwind、兼容性矩阵、fuzz |
| 发布依赖顺序 | 发布失败 | workspace 版本锁步；workflow 轮询 index |
| 测试 fixture 不可移植 | CI 失败 | fixture 进 crate；跨平台 CI |
| 内存/性能回退 | 用户不接受 | 建立 build/infer/dump 基线；M3 门禁 |
| 许可/归属 | 合规风险 | LICENSE/NOTICE；保留上游头；发布前审计 |

## 10. 发布节奏

| 版本 | 内容 | 触发 |
|---|---|---|
| `0.1.0-beta.1` | 结构/发布骨架 | M0 |
| `0.1.0-beta.2` | Rust Core MVP | M1 |
| `0.1.0-beta.3` | napi + TS 核心门面 | M2 |
| `0.1.0-beta.4` | TS 默认 native core | M3 |
| `2.1.0` | 稳定核心 + 外围能力 | M5 |

npm 版本可与 Rust 版本独立，但 napi 协议版本必须匹配；主包与平台包版本必须锁步。

## 11. 待决策

1. `arkanalyzer-core` / `arkanalyzer-parser` 长期作为发布依赖，还是最终合并为单 crate？
2. `ohos-typescript` 是否长期保留用于 `ts` / `getAST()`？
3. `SignatureCanonicalizerRegistry.getInstance()` 是继续保留单例门面，还是在下个 major 弃用？
4. TS 默认切换的判定标准：IR diff 阈值、性能预算、平台覆盖。
5. C++ frontend / callgraph 是否进入 2.1.0，还是 2.x/独立产品线？
6. napi 是否需要异步 API；若需要，线程模型和取消语义如何定义？
7. 2.1.0 的性能/内存预算和平台矩阵。
8. `arkanalyzer` 公共 API 的 2.1.0 冻结范围。
9. 纯 TS 工具（`IntMap`、`PackedSparseMap`、`Canonicalizer`、`Logger`、`AstTreeUtils`）是否需要在 Rust 侧等价，还是永久保留 TS 实现？
10. `getComments`/JSDoc 是否进入 M1，还是随 ViewTree/文档类需求一起做？

## 12. 下一步

2026-12-14 重排（按“能不能被别人用上”排序）：

1. **M3：把默认路径切到 native**（`ARKANALYZER_LEGACY_TS=1` 回滚开关 + API Extractor 基线 + 双跑对比）。`src/native/` 已于 2026-12-14 恢复并通过 27 个 native 用例；`lib/` 由 `npx tsc -p tsconfig.prod.json` 生成，smoke 已改为优先加载它。
2. **napi 批量 / 列式 ABI**（3.5）：模型、单文件、调用图、PTA（CSR points-to）列式快照已落地，三者均支持二进制编码；剩余是更多过滤维度与增量传输。
3. **M1 收口**：A10 的 switch/try/Phi 回写与 M1.7 布局不变量。
4. **A10 语句级源码回写**：while/for/try-catch/finally/switch 与 Phi 均已补齐。
5. **`inferTypes` 逐 IR 对齐**：以 `tests/resources` 44 个目录为口径（当前 31 一致），差异归档到 [m1-parity-gaps.md](m1-parity-gaps.md)；`cargo xtask parity` 可直接复跑（`--json <path>` 输出机器可读报告）。
6. **M1.7 布局不变量**：决策已定稿（[layout-decisions.md](layout-decisions.md)）；下一步按 M1.7-a（`base/ids.rs` + 新 API 使用）→ b（内部结构）→ c（公共 API，M5 后）推进。
7. **发布**：`0.1.0-beta.3`（Rust）与对应 npm 版本需要 registry 凭证；发布前复跑 `cargo xtask check-all` 与 `cargo xtask native-smoke`。
8. **文档同步**：本表每次落地后更新；[supported-syntax.md](supported-syntax.md)、[rust-api.md](rust-api.md) 已按 2026-12-14 状态刷新，[api-reference.md](api-reference.md) 的版本号仍待更新。
