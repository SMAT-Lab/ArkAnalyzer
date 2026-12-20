# ArkAnalyzer Rust 化路线图（以 `arkanalyzer-master` 主干为基线）

> 状态：v3，2026-12-16 重写；2026-12-19 重锁基线。
> v2 以 `rust-poc` 分支为基线（分叉点 `4b59f3b`，2026-12-01），分支已经落后主干并出现 IR 语义漂移；
> 本版把**唯一契约来源**改为主干 `arkanalyzer-master`，`rust/` 只作为 Rust 代码载体。
>
> **当前锁定基线（2026-12-19）**：`arkanalyzer-master@a2655196`（`2.0.0-beta.3`）。
> oracle 由该提交的源码重新构建：`tsc 4.9.5`、478 个产物文件、
> `treeSha256 = 8e770470…`（完整值见 [oracle.lock.json](../../../rust/oracle.lock.json)）。
> 新锁相对旧锁 `cedbda49`：主干多 10 个提交；非 C++ `src` 41 个文件、+855 / −267 行。
> 2026-12-19 复跑 `cargo xtask parity --fail-on-diff`：**38/38 exact、0 diff、+0 / −0**。
>
> 下文保留 v3 首版（2026-12-16 以 `cedbda49` 为基线）的分析与历史测量；未标注“当前”的旧数字不是当前状态。
> 当前契约、当前基线和当前门禁以上面的锁定块与 [`oracle.lock.json`](../../../rust/oracle.lock.json) 为准。
> 度量环境：macOS arm64 / Node v24.14.1 / rustc 1.100.1；命令与产物见 §2.6。
>
> 配套文档：[architecture/README.md](../architecture/README.md)（crate 边界与依赖方向）、[napi-protocol.md](../architecture/napi-protocol.md)（ABI）、
> [ts-vs-rust-api.md](../api/ts-vs-rust-api.md)（API 对照）、
> [optimization-rust-vs-ts.md](../memory/optimization-rust-vs-ts.md)（内存布局设计）。
> API 现状以 [api-reference.md](../api/api-reference.md) 与 [supported-syntax.md](../api/supported-syntax.md) 为准。

## 0. 当前基线摘要（2026-12-19）

1. 迁移对象是当前主干 TS 分析面：`src/` 共 **239 个 `.ts` / 91,161 行**；去掉 C++ 前端后为 **204 个文件 / 74,138 行**。`frontend/cppFrontend`（35 文件 / 17,023 行）仍不在范围内（D2）。
2. Rust workspace 有 8 个 crate（含 `arkanalyzer-measure`）；Scene、模型、IR、CFG、类型推导、text/DOT/source/JSON 输出、CHA/RTA、PTA、VFG/DVFG、到达定义、SSA、模块化构建、CLI 与统计都有实现。2026-12-19 `cargo test --workspace --locked` 实测：**1095 passed / 0 failed / 1 ignored**（169 个 suite，含 doctest）。
3. 当前锁定：oracle 由 `arkanalyzer-master@a2655196` 源码构建（478 产物，`treeSha256=8e770470…`）。`cargo xtask parity --fail-on-diff` 复验为 **38/38 逐字节一致**。
4. 主要仍缺：C++ 前端 / ABC / ArkTS 1.2、`pass` 层与验证器的纯 Rust 实现、通用数据流求解器框架、完整 `DummyMainCreater`，以及 TS 同名对象层兼容 API。对象图、ID+Registry、克隆返回、`Result` 等形态差异见 API 对照。
5. 验收仍是三条契约：IR 逐字节、TS API（npm 门面）、行为/性能；另有“锁定 oracle 必须从 pinned 源码可复现”这一前提。
6. 里程碑顺序不变：R0 基线重建 → R1 构建链对齐 → R2 门面 rebase → R3 分析子系统 → R4 外围 → R5 稳定；R6（内存与流式）并行。

## 1. 基线

### 1.1 为什么改成以主干为准

- **契约在主干，不在分支**：npm 用户 `import { Scene } from 'arkanalyzer'` 拿到的是主干 `src/index.ts` 的导出面与语义；`rust-poc` 上的 `src/` 只是「主干 + 门面补丁」。
- **分支会腐烂，且已经腐烂**：分叉 15 天，主干 21 个提交里有一批直接重写了 Rust 侧要对标的模型代码（`Stmt`、`BasicBlock`、`Cfg`）。**2026-12-16 已 rebase 到主干**，这条风险已关闭。
- **旧 oracle 本身不可复现**：`cargo xtask parity` 用的 TS 侧是仓库里的 `lib/`（gitignore，2026-12-14 11:57 构建；该时刻之后仍有 73 个提交触及 `src`）。本轮把它和源码现编译对比，行为不一致（§2.5 口径 A vs B），所以「31/44」这个数字今天无法从代码推出来。
- **主干自己在做同一件事**：`perf/position-refactor`、`perf/keep-unique-string`、`perf/remove-s2b-map`、`stmt-bb-cfg chain`，以及 13 个新增的布局不变量用例，写的是与 Rust 布局决策（M1.7）同一套东西。基线错位会让 Rust 侧返工两次。

### 1.2 位置与角色

| 位置 | 角色 | 说明 |
|---|---|---|
| `arkanalyzer-master`（`master` @ `a2655196`） | **唯一契约来源** | TS 分析面、`src/index.ts` 导出、`tests/resources` 语料、`tests/samples/perf` 性能基线 |
| `arkanalyzer`（`rust-poc` @ `5d638b74`） | Rust 代码载体 | `rust/`、`src/native/`、`packages/arkanalyzer-native/`；不得在此改 TS 分析语义 |

### 1.3 口径

| 口径 | 定义 | 命令 |
|---|---|---|
| IR 等价 | 同一项目 + SDK，`--infer 1`，text IR 逐字节 | §2.6 |
| API 等价 | `lib/index.d.ts` 的 API Extractor 基线零未批准差异；`src/index.ts` 导出列表不变 | `tests/native/api-compat.test.ts` |
| 行为等价 | 主干 `tests/unit` 全绿（当前 167 个测试文件）在 native 路径上复跑 | `npm run testonce` |
| 性能/内存 | 主干自带 harness，`stages[].rssPeakBytes` / `durationMs` | `PERF_ROUNDS=3 npm run perf:scene_board` |
| 漂移 | 主干每个提交对 Rust 的语义影响，归纳为「行为 / 布局 / 接口」三类 | §3.4 |

## 2. 现状分析

### 2.1 主干规模与结构

`src/` 共 239 个 `.ts` / 91,161 行；去掉 C++ 前端后 **204 文件 / 74,138 行**（2026-12-19 重算）。

| 区域 | 文件 | 行 | 备注 |
|---|---|---|---|
| `core/base` | 12 | 7,286 | `Type`、`Expr`、`Stmt`、`Ref`、`Local` |
| `core/common` | 26 | 13,724 | `TypeInference`、`ArkValueTransformer`、`IRInference`、`CanonicalizerValidator` |
| `core/model` | 23 | 11,645 | `ArkClass`、`ArkSignature`、`ArkMethod` |
| `core/graph` | 19 | 8,190 | `CfgBuilder`、`ViewTreeBuilder`、`BasicBlock`、`Cfg` |
| `core/inference` | 6 | 2,479 | `ModelInference` / `abc` / `arkts` |
| `core/dataflow` | 2 | 441 | `ReachingDef` |
| `frontend`（ArkTS 部分） | 11 | 3,943 | `ModuleBuilder` + `arktsFrontend` + `common` |
| `save` | 29 | 6,285 | `SourceStmt`、`arkir`、`json`、`dot` |
| `callgraph` | 25 | 8,971 | `PagBuilder`、`RapidTypeAnalysis`、`Pag` |
| `VFG` | 2 | 254 | `DVFG` + builder |
| `transformer` | 4 | 367 | `StaticSingleAssignmentFormer` |
| `utils` | 26 | 5,701 | `CfgStructualAnalysis`、`entryMethodUtils` |
| `statistics` | 2 | 814 | 阶段统计 |
| `cli` / `pass` | 4 / 10 | 697 / 1,310 | `pass` 在主干是独立入口层 |
| `Scene.ts` / `Config.ts` / `index.ts` | 3 | 2,031 | 门面与配置 |
| `frontend/cppFrontend` | 35 | 17,023 | **不在范围**（D2） |

契约面：`src/index.ts` **96 条导出语句**（含 `export *`）；`tests/unit` **167 个测试文件 / 35,988 行**；`tests/resources` **38 个工程语料目录**。

### 2.2 主干不是分层的

目录级 import 统计（跨区域引用数，2026-12-16 实测）：

| 区域 | 出边 | 入边 |
|---|---|---|
| `core/base` | 64 | **475** |
| `core/common` | 202 | 282 |
| `core/model` | 163 | **419** |
| `core/graph` | 84 | 93 |
| `frontend` | 396 | 33 |
| `callgraph` | 162 | 21 |
| `save` | 140 | 18 |
| `Scene.ts` | 42 | 39 |

`core/base` ↔ `core/model` ↔ `core/common` 之间互相 import（base 出边到 model 19 次、model 出边到 common 67 次、common 出边回到 base 83 次），形成强连通块。

**结论**：不存在「自底向上按目录依次迁移」的顺序；迁移单元只能是**垂直切片**（一条链：语料 → 模型 → IR/CFG → 推导 → 输出），切片之间靠 Scene/Registry 的 id 边界解耦。Rust 侧把 `core` + `model` + `graph` + `save` 收进同一个 `arkanalyzer-core` crate，正是这个事实的反映。

### 2.3 主干自己在往 Rust 式布局演进

分叉后主干 21 个提交的实质内容：

| 提交 | 内容 | 对 Rust 的影响 |
|---|---|---|
| `d215ce72` `cf961e1e` | `Stmt.block` 成为语句归属唯一事实源，`BasicBlock` 持有 `Cfg`，`Cfg.stmtToBlock` 降级为惰性缓存 | Rust `base/stmt` + `graph/cfg` 的所有权模型；**已改变 IR 语义**（§2.5） |
| `perf/position-refactor`（`cedbda49`） | 位置改为 packed `LineCol` 字 + 语句操作数位置池（`operandPositionsPoolOffset` + `Int32Array`） | 对应 Rust M1.7 的 `Idx<T>` / SoA 决策 |
| `perf/keep-unique-string`、`intern name string`、`perf/intern-string` | 字符串驻留与签名串池（`SignatureCanonicalizerStringPool`） | 对应 Rust `Symbol` / 驻留策略 |
| `perf/remove-s2b-map`、`usedStmts`/`empty-*` 系列 | 边与邻接关系「单值或数组」联合类型，空集合按需懒建 | 对应 Rust 的 `Union-of-one`、空集合零分配 |
| `a1d71693` | 新增 `tests/samples/perf` 的 scene_board 基线与报告 | **Rust 的性能门禁应复用这套 harness** |

同类不变量已经被主干写成可执行用例：`tests/unit/high-performance/*`（`BasicBlockEdgeStorage`、`CfgBlocksUnion`、`DeclareSigAndTrapsUnion`、`EmptyArrays`、`EmptyEdges`、`EmptyMapLazyInit`、`InlineArrayFields`、`InvokeExprArgsUnion`、`LexicalEnvClosuresUnion`、`MethodNameIndexUnion`、`UsedStmtsUnion`、`ArkFieldInitializerUnion`）+ `core/graph/StmtBlock.test.ts` + `core/common/SignatureCanonicalizerStringPool.test.ts`，共 **13 个新测试文件**。

这些用例就是 Rust 布局 v2 的验收清单，不需要另造一套。

### 2.4 Rust 侧资产（v3 首版快照，2026-12-16）

| crate | src 文件/行 | 测试文件/行 | `#[test]` |
|---|---|---|---|
| `arkanalyzer`（门面） | 13 / 275 | 4 / 163 | 11 |
| `arkanalyzer-core` | 106 / 44,099 | 63 / 8,120 | 624 |
| `arkanalyzer-parser` | 19 / 7,667 | 1 / 15 | 2 |
| `arkanalyzer-napi` | 21 / 3,346 | — | — |
| `arkanalyzer-cli` | 4 / 674 | 3 / 236 | 11 |
| `arkanalyzer-tests` | 1 / 3 | 48 / 3,596 | 198 |
| `arkanalyzer-xtask` | 14 / 1,766 | — | 7 |
| **合计** | **334 / 71,913** | | **853**（实测 854 passed，含 1 个 doctest） |

`arkanalyzer-core` 内部：`scene.rs`/`inference.rs`/`module_builder.rs` 等 10 个顶层文件 6,951 行，`graph` 7,320 + `graph/pta` 9,514，`common` 6,303，`model` 2,423 + `model/builder` 4,742，`save` 3,245，`base` 1,982，`utils` 1,375。

napi 适配器 **221 处 `#[napi]` 标注**（handle、枚举、按名查询、诊断、源码/行表、ViewTree、模块、PTA、调用图、统计、模型编辑、列式快照）。

分支独有的 TS 资产（主干没有，rebase 时必须作为补丁栈重新落地）：

| 资产 | 规模 | 作用 |
|---|---|---|
| `src/native/`（9 个文件） | 约 2,600 行 | 加载 `.node`、校验 ABI、handle 缓存、DTO 转换、`scene-proxy` 把 native Scene 灌回现有 TS 类 |
| `packages/arkanalyzer-native/`（6 个文件） | 约 200 行 | 平台包分发 `arkanalyzer-native` |

### 2.5 双轨漂移（v3 首版历史测量，2026-12-16）

> 以下数字记录的是 2026-12-16 首次重写时的旧分叉与旧 oracle，不是 2026-12-19 锁定基线的现状。

**分叉事实**：`rust-poc` 从 `4b59f3b`（2026-12-01 10:34）分出；主干此后 21 个提交、`src` 侧 53 个文件、+2,313 −1,799 行；`rust-poc` 侧 454 个提交。

**语义漂移**（同一脚本、同一语料 44 个目录、`--infer 1`，对比「主干 HEAD 现编译」与「分支源码现编译」）：

| 项目 | 数值 |
|---|---|
| 有差异的目录 | **22 / 44** |
| 有差异的 IR 文件 | **112 / 406** |
| 行差异 | **+999 / −998** |
| 首个可见提交 | `d215ce72 add block info for stmts`（以 `cfg/increment` 的内建解析为探针 bisect 得出） |

形态（前 4 类，占绝大多数）：

1. **内建库解析**：`@%unk/%unk: Object.toString()` → `@built-in/lib.es5.d.ts: Number.toString(number)`；`%unk.length` → `@built-in/lib.es5.d.ts: Array.length`；`WeakMap`、`Iterator`、`JSON`、`ClassDecorator` 同理。
2. **返回类型收敛**：`foo(arr): void` → `foo(arr): number`（`pta/ArrayFieldOut`）。
3. **语句归属/顺序**：同一块内 `this.<...>.btnList` 的插入位置变化（`pta`、`save`）。
4. **temp 编号**：块内临时量编号整体位移（`cfg/loop/LoopSample`）。

**三口径对拍**（Rust 工作树产物不变，只换 oracle）：

| 口径 | oracle | exact / diff | 行差异（add/del） |
|---|---|---|---|
| A | 检出目录 `lib/`（2026-12-14 构建，此后 73 个提交触及 `src`） | 31 / 44，13 diff | +975 / −872 |
| B | `rust-poc` 源码现编译（= `4b59f3b` + native 门面） | **21 / 44，23 diff** | +1,761 / −1,657 |
| C | `arkanalyzer-master@cedbda49` 现编译 | 31 / 44，13 diff | +982 / −879 |

三个结论：

- **A ≈ C，A ≠ B**：检出里的 `lib/` 行为与主干一致，与分支自己的源码不一致。也就是说旧文档里的「31/44」是**在一个主干形状的 oracle 上测出来的**，分支源码给不出这个数。
- 差异目录集合稳定（13 个：`Sdk`、`arkIRTransformer`、`callgraph`、`cfg`、`classTransformer`、`exports`、`inferType`、`model`、`pta`、`reachingDef`、`save`、`type`、`viewtree`），但**行构成随 oracle 变**：`cfg` 在 B 口径 93 行、C 口径 3 行；`save` B 124 行、C 12 行——因为 Rust 早就按 `@built-in/...` 打印，B 把这项算成了 Rust 的缺陷。
- 主干口径下的 13 个差异是**真差异**：内建签名泛型/参数类型（`Object.entries`、`hasOwnProperty`）、`Iterator` 结果类型、块内语句顺序、`CompilationErrorFile` 默认体、联合类型打印顺序、`Sdk` 跨文件枚举。

**当前门禁（2026-12-19 重锁）**：oracle 由 `a2655196` 构建，锁在 [`rust/oracle.lock.json`](../../../rust/oracle.lock.json)（478 个产物文件、`treeSha256 = 8e770470…`；tsc 4.9.5），
语料取 pinned 主干 `tests/resources` 的 **38 个目录**。`cargo xtask parity --fail-on-diff` 结果为
**38/38 逐字节一致、0 diff、+0 / −0**；逐目录结果见 [roadmap-drift.md](roadmap-drift.md)。

**语料也分叉**：分支有 44 个语料目录，主干只有 38 个；分支多出的 6 个（`condExprTempBranch`、`emptyForLoop`、`genericTypeLiteral`、`moduleMainEntry`、`nsAnonNumbering`、`nsAnonObject`）只用于分支自己的回归，主干没有对应输入。

**性能基线（2026-12-18 更新，第 217 轮）**：主干 `tests/samples/perf/baseline/scene_board.json`（`edfe2e03` 后版本）与 `cargo xtask profile scene_board` 的当前 Rust 结果。峰值来自主工作树 `70bef261`（worktree `r6-wt-217`）：

| 指标 | 主干 harness | Rust（`scene_board`，2026-12-18） |
|---|---|---|
| 文件数 | 10,152 个 ArkFile | 10,421 个文件（10,150 project） |
| 峰值 RSS | **3,430.9 MB**（buildScene 3,401.3 / inferTypes 3,430.9） | **2,969.8 MB**（builder 28.08 s 时段 / inferTypes 30.77 s；**−13.4%**；首次低于旧 HomeGraph **3,067.6 MB**） |
| 总耗时 | **85.45 s**（buildScene 60.65 s + inferTypes 24.54 s） | **58.94 s**（builder 28.08 s + inferTypes 30.77 s，**−31.0%**；同窗口墙钟 59.92 → 59.39 s） |
| 模型规模 | 74,444 class / 409,992 method / 5,372,790 stmt | 74,307 class / 409,459 method / 248,276 field |

`photos.json` 也同步更新（1,779 文件，11.6 s，1,113.3 MB）。`cargo xtask profile photos|scene_board` 会自动读取上述基线做对照。

两组数字测的仍不是同一件事（TS harness 全量 Scene vs Rust 侧 CLI 单独计时，文件集合有差异），门槛仍以这张表为准。当前 Rust 总耗时低于主干（−31.0%）、峰值 RSS 低于主干（−13.4%）。第 217 轮同窗口 A/B 再降 205.2 MB（−6.4%），`scene_board` 峰值 2,969.8 MB，首次低于旧 HomeGraph 3,067.6 MB。这一轮主机负载偏高，墙钟记 58.94 s（同窗口 59.92 → 59.39 s）；2026-12-17 的墙钟记录仍是 49.10 s。R6/C3 的性能目标以这张表为对照基线。

### 2.6 复现命令

```bash
# 以下均在 arkanalyzer/ 下执行

# oracle：pinned 主干源码构建，缓存 + 锁（rust/oracle.lock.json）
rust/scripts/build-oracle.sh --print-root     # 需要时自动构建，打印 <root>（内含 lib/）
rust/scripts/build-oracle.sh --check          # 与锁比对 commit / tsc 版本 / 产物树 hash
rust/scripts/build-oracle.sh --write-lock     # 主干版本变化后重新锁定（需评审）

# 单项目逐字节对比（TS 侧自动走 oracle）
rust/scripts/compare-ts-ir.sh tests/resources/model 1

# 全量门禁（38 个语料目录）
cd rust && cargo xtask oracle --check
cargo xtask parity --json /tmp/parity.json

# Rust 侧测试与静态检查
cargo test --workspace --locked
cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings

# 主干性能基线
PERF_ROUNDS=3 npm run perf:scene_board
```

> 本机的 `diff` 若指向 OpenHarmony 工具链版本，它不支持 `-r` 且会静默返回「全部一致」；手工比对请用 `/usr/bin/diff`。

### 2.7 旧路线图（v2）的六个问题

| # | 问题 | 佐证 |
|---|---|---|
| 1 | 基线写成分支，`master` 不在视野内 | 全文以 `rust-poc` 为参照；主干 21 个提交未计入 |
| 2 | 主指标（31/44）不可复现 | §2.5 口径 A vs B：31 vs 21 |
| 3 | 语料口径与主干不符 | 分支 44 目录 vs 主干 38 目录 |
| 4 | 性能数字来自另一条管线 | §2.5 性能表 |
| 5 | 把「布局优化」当作纯工程项 | 主干 `d215ce72` 证明归属链改动会改 IR 语义，布局与语义不能分开排期 |
| 6 | 缺口表（A1–A13 / P0–P3）已整表关闭，但其中多数是「对分支 TS 等价」，不是「对主干等价」 | §3.6 重新按主干判定 |

## 3. 对齐目标

### 3.1 目标形态与「完成」的定义

目标形态不变：**一个 Rust 分析内核，两个门面**（Rust 用户依赖 `arkanalyzer` crate；npm 用户继续 `import { Scene } from 'arkanalyzer'`）。详见 [architecture/README.md](../architecture/README.md)。

变化的是「完成」的定义：不是「分支上 Rust 与分支 TS 一致」，而是**「主干 HEAD 的三条契约同时成立，且 oracle 可从源码复现」**。

### 3.2 三条契约

| 契约 | 判据 | 门槛 | 门禁位置 |
|---|---|---|---|
| C1 行为 | 主干 38 个语料目录 text IR 逐字节 | **100%**，无 diff 预算 | `cargo xtask parity --fail-on-diff` |
| C2 API | `lib/index.d.ts` + `src/index.ts` 导出面 | 0 未批准差异；`src/index.ts` 不泄漏 `Native*` | `tests/native/api-compat.test.ts` |
| C3 性能/内存 | 主干 harness 同机同语料 | wall/RSS 不劣于主干基线 ×1.05；R6 预算见 §3.8 | `npm run perf:scene_board` + `cargo xtask profile` |

补充：合法 ArkTS 输入不得 panic（错误返回 `UNSUPPORTED`）；不支持语法必须显式失败，不静默降级。

### 3.3 迁移单元与顺序

按垂直切片排，切片内的模型/IR/推导/输出一起走：

| 切片 | 主干源（文件/行） | Rust 落点 | 现状 | 顺序 |
|---|---|---|---|---|
| S0 基线 | 语料 + harness + oracle | `xtask` | 需重建（oracle 不可复现） | R0 |
| S1 模型 + 归属 | `core/base`、`core/model`、`core/graph`（54 / 27,041） | `base`、`model`、`graph` | 有，需按主干布局 v2 重写 | R1 |
| S2 IR 构建 | `core/common`（26 / 13,758）、`frontend` ArkTS（11 / 3,939） | `common`、`model/builder` | 部分 | R1 |
| S3 类型推导 | `core/common` 推导族 + `core/inference`（6 / 2,479） | `inference.rs` | 首片 | R1 |
| S4 输出 | `save`（29 / 6,285） | `save` | text/DOT/JSON/source 已有 | R4 |
| S5 门面/ABI | `src/index.ts` + `src/native` 补丁栈 | `arkanalyzer-napi` + `src/native` | 有，需 rebase | R2 |
| S6 图分析 | `callgraph`（25 / 8,971）、`VFG`（2 / 254） | `graph`、`graph/pta`、`dataflow` | CHA/RTA ✅、PTA 部分、VFG 首片 | R3 |
| S7 变换/数据流 | `transformer`（4 / 367）、`core/dataflow`（2 / 441） | `transform`、`dataflow` | SSA 定义侧、到达定义首片 | R3 |
| S8 模块/工具/入口 | `utils`（24 / 5,155）、`statistics`（2 / 814）、`cli`（4 / 697）、`pass`（10 / 1,310） | `utils`、`statistics.rs`、`arkanalyzer-cli` | 部分；`pass` 未迁 | R4 |

### 3.4 主干同步机制

**触发**：主干前进 ≥ 10 个提交，或距上次同步 ≥ 7 天，或主干改动 `src/core/{base,model,graph,common}` 任一文件。

**动作**（顺序固定）：

```text
1. git fetch && rebase rust-poc onto master
2. 冲突按「主干为准」解决；TS 分析语义一律不改，只保留 src/native + packages/arkanalyzer-native 补丁
3. 用主干源码构建 oracle（pinned commit + 产物 hash 入库），复跑 C1/C2/C3
4. 生成漂移报告：行为 / 布局 / 接口三类，逐目录落表
5. 报告进 docs/rust/roadmap/roadmap-drift.md（新建，取代手工维护的对拍数字）
```

**门禁**：rebase 后 C1–C3 任一退化，rebase 视为未完成；漂移报告未更新，不得发 beta。

**禁止**：不得用检出目录里的 `lib/`（或任何未由 pinned 源码构建的产物）当 oracle；不得在 `rust-poc` 上修 TS 分析语义（门面补丁除外）。

### 3.5 里程碑

| 里程碑 | 目标 | 规模 | 依赖 | exit gate |
|---|---|---|---|---|
| R0 | 基线重建 | M | 无 | `rust/` + `src/native` rebase 到 `cedbda49`；oracle 由 pinned 主干源码构建并入库（构建脚本 + hash）；语料切到主干 38 目录；三口径合一，`cargo xtask parity` 可一条命令复现；漂移报告首版 |
| R1 ✅ | 构建链对齐（S1–S3） | XL | R0 | **2026-12-18 已达成**：IR **38/38 逐字节 100%**；R1-a `Stmt.block`/`BasicBlock.cfg`（Stmt 32 B、Cfg 224 B、21 tests）、联合边 `EdgeList`（BasicBlock 80 B、+11 tests）、操作数位置 arena 宽池 + invoke 索引 + 推理改写 splice（+46 tests）；38 个合法语料 CLI 跑通 **0 panic**（rc=0） |
| R2 ✅ | 门面 rebase 与默认切换（S5） | M | R1 | **2026-12-17 已达成**：`src/native` 已落地；`lib/index.d.ts` 与 mainline 无 diff；`nativeMode()` 默认 `on` + `ARKANALYZER_LEGACY_TS=1` 回滚；native 模式全量 unit **162/162 files、1818 passed / 0 failed**；`tsc --noEmit` 0 error |
| R3 ✅ | 分析子系统（S6–S7） | XL | R2 | **2026-12-18 已达成**：DVFG golden（+5 tests）；SSA 完整移植+golden（+4）；**callgraph CHA/RTA 84/84 exact**（+3）；**PTA 12/12 cases、424/424 locals exact，0 gaps**（PTA golden +5）；**reaching-def 13/13 methods、365/365 statements + DVFG 369/369 edges exact**（+2，4 oracle node-id-0 duplicates pinned） |
| R4 ✅ | 输出与外围（S4、S8） | L | R2 | **2026-12-18 已达成**：text IR 38/38；DOT 14/14；source 14/14 + comments 8/8；JSON 14/14 byte-exact；CLI `ir` 子命令 + cg/pta `--stats`（22 CLI tests）；**pass 层决策：保留 TS（native 镜像，PassMgr/validator 50/50 tests）** |
| R5 🟡 | 稳定与发布 | M | R1–R4 | 2026-12-18：`#[non_exhaustive]` + `ArkError::code()` + 4 tests；**MSRV 1.85 实修**（25 处 let-chain，1.85 check/test 995/0/1）；CI：native-v* tag、MSRV job、fixtures tracked、artifact/dist-tag 检查；**publish dry-run 仅 leaf parser 通过**；**npm native 版本已对齐 0.1.0-beta.5**；**代码门槛已完成**；剩外部：真实 crates.io/npm 发布（registry/NPM 凭证）与 GitHub CI 实跑 |
| R6 🟡 | 内存与流式（并行） | L | R1 | R6.1–R6.3 ✅；M6.5 archive ✅；M6.6 napi/TS 暴露；streaming 增量 pass（2.52×→1.37×）；**第 230 轮 retained state 压缩后 M6.4：scene_board default 1GiB/0.8 streaming `Exceeded`→`Within`（127/127 modules、increment 774.42 MiB ≤819.2 soft、peak 780.34 MiB；主树复验 peak 754.8 MB）；photos Within increment 242.3 MiB**；代码门槛已完成；**第 232–233 轮外部集成：`../HomeGraph-rust/crates/homegraph-core` 对当前 arkanalyzer path dependency `cargo check` rc=0、`cargo test` 329/0 通过**；仅 HomeGraph 上游 TS repo/真实 corpus 的 typed-calls ≤2% / index-time ≤30% 行为回归未做（外部不可用） |

关键路径：

```text
R0（基线）-> R1（构建链 100%）-> R2（门面/默认切换）-> R3（子系统）-> R5（稳定）
                                   └-> R4（输出/外围）
R1 -> R6（内存与流式，可与 R3/R4 并行）
```

> R1 是唯一的「必须先做到 100%」的里程碑：只要 IR 还有 diff，R2 的 API 门禁和 R3 的子系统门禁都会建在流沙上。

> **R6 的设计与分阶段验收沿用 v2**：预算口径（RSS 增量、默认 1 GB、`evict_at = 0.8`）、`build_scene_streaming` / `ModuleBuildOptions`、`dispose` 真回收（`truncate` + `compact`）、跨模块签名表、`SceneBuildReport`，以及 M6.1–M6.6 的逐阶段 exit gate，仍以 `git show HEAD:docs/rust/roadmap.md`（本文件重写前的 v2）与 [optimization-rust-vs-ts.md](../memory/optimization-rust-vs-ts.md) 的 S6 为准；本版只改它的度量口径与依赖顺序。

### 3.6 缺口追踪（按主干重判）

| 缺口 | 主干口径的状态（2026-12-16） | 关闭里程碑 |
|---|---|---|
| G1 oracle 可复现 | ❌ 检出 `lib/` 与源码不一致（31/44 vs 21/44） | R0 |
| G2 语料一致 | ❌ 分支 44 目录 vs 主干 38 目录 | R0 |
| G3 模型归属链 | 🟡 Rust 有 CFG 与语句，但主干的 `Stmt.block` 单一事实源、位置池、联合边未落 | R1 |
| G4 内建库类型 | 🟡 Rust 已按 `@built-in/...` 打印，与主干方向一致；签名泛型/参数类型仍有差异（`Object.entries`、`hasOwnProperty`、`Iterator` 结果类型） | R1 |
| G5 推导长尾 | 🟡 联合类型打印顺序、闭包环境实参、匿名方法编号、`Sdk` 跨文件枚举、`CompilationErrorFile` 默认体 | R1 |
| G6 TS 门面 rebase | ✅ 当前主工作树 native 专用 59/59；全量 unit native 模式 **1818 passed / 0 failed / 1 skipped**（162/162 files）；`tsc --noEmit` 0 error；`src/native` 已落地 | R2 |
| G7 主干测试在 native 路径全绿 | ✅ 2026-12-17 复测 **1818 passed / 0 failed / 1 skipped**（162/162 files）；native 专用 59/59 | R2 |
| G8 分析子系统 | ✅ **CHA/RTA 84/84 主干 golden exact**、**PTA 424/424 locals exact（12/12 cases）**、**DVFG golden**、**reaching-def 13/13 methods、365/365 statements + DVFG 369/369 edges exact**、**SSA former 完整移植 + golden** | R3 |
| G9 输出面 | ✅ **text parity 38/38、DOT 14/14、source 14/14 + 8/8、JSON 14/14 byte-exact、CLI `ir`/cg/pta stats 覆盖** | R4 |
| G10 `pass` 层 | ✅ 决策：**保留 TS + native 镜像**（不迁 Rust；`PassMgr`/`SceneValidator`/`CanonicalizerValidator` 4 files 50/50 native tests） | R4 |
| G11 注释 / JSDoc | 🟡 模型级已有；SDK 与语句级未覆盖 | R3 |
| G12 AST 面 | ⏸ 决策待定：`AstTreeUtils` 是否要 Rust 等价（倾向「AST 只留 TS」） | R5 |
| G13 内存预算 | ✅ **M6.4 gate：photos Within（increment 242.3 MiB）、scene_board Within（127/127 modules，increment 774.42 MiB ≤819.2 soft，peak 780.34 MiB）**；normal peak 2,969.8 MB ≤3,067.6；M6.2 RSS two-module −75.6%/scene_board −52.3%；M6.5 archive；M6.6 napi/TS；streaming 1.37× full；仅 HomeGraph 外部集成待 | R6 |
| G14 发布 | 🟡 parser dry-run 通过；core/facade 依赖 beta.5 未上 crates.io 阻塞 dry-run；无 registry 凭证；npm native 版本对齐 beta.5 + CI 触发修复（native-v*）；`ArkError::code()` 稳定码 | R5 |
| G16 大工程性能 | ✅ 第 217 轮 `scene_board`：**58.94 s / 2,969.8 MB**（主工作树；host load 偏高，same-window A/B 59.92 → 59.39 s；首次低于旧 3,067.6 MB 预算）vs 基线 85.45 s / 3,430.9 MB（−31.0% / −13.4%）；见 memory-baseline 第二百零六轮 | R6 / C3 |
| G15 大工程稳定性 | 🟡 `scene_board_ext` 上匿名类/闭包的 body `cfg` id 会被重复偏移（400k cfgs 却出现 1.1M 的 id），触发 panic；已加边界保护 + 幂等 remap（`base + old` 只对 class-local 段生效），根治需在 `ArkBody` 上区分绝对/相对 id | R1 |

### 3.7 旧里程碑映射

| 旧 | 新 | 说明 |
|---|---|---|
| M0 结构/发布骨架 | 已完成 | 7 crate 骨架保持 |
| M1 Rust Core MVP | R1 | 但验收从「分支 TS 一致」改为「主干 IR 100%」 |
| M2 napi + TS 门面 | R2（napi 部分已完成） | 门面需 rebase |
| M3 TS 默认切 native | R2 | 与 M2 合并：默认切换只在主干测试全绿后成立 |
| M4 外围能力 | R3 + R4 | 按切片拆 |
| M5 稳定与去 fallback | R5 | 决策 D1–D5 沿用 |
| M6 Scene 流式与预算 | R6 | 设计与决策沿用，口径改到主干 harness |
| — | R0（新增） | 基线重建是本轮新增的硬前置 |

### 3.8 HomeGraph 约束（沿用，口径待 R6 统一）

- 规模：`scene_board`（10,421 文件）第 217 轮峰值 **2,969.8 MB**，首次低于旧 HomeGraph 预算 3,067.6 MB（同窗口 −205.2 MB / −6.4%）。旧口径 `scene_board_ext`（11,663 文件）的 3,067.6 MB 门禁以这次 `scene_board` profile 为准。R6.3 分段回收仍未做。
- 形态：不接受「每属性一次 napi 往返」；「读模型 → 产节点/边」整段留在 Rust，跨边界只有列式 buffer。
- 顺序：任意 `.ets` 切 Rust 的前提是 R1（IR 100%）+ R2（门面可用）+ R6（峰值可控）同时成立；半桥比不桥更糟。
- 验证：同一工程双管线逐字段 diff + 落库行级对比 + wall/RSS 对比。
- M6 定稿的三项约束继续有效：预算口径 = RSS 增量（默认 1 GB，`evict_at = 0.8`）；超预算返回 `BudgetOutcome::Exceeded` 由调用方降级，不 panic、不 abort；跨模块只保留类型签名与方法签名，不允许持有 IR 值或语句引用。

### 3.9 决策

沿用（2026-12-16 定，仍适用）：

| # | 决策 | 结论 |
|---|---|---|
| D1 | crate 形态 | 保持三 crate（`arkanalyzer` / `core` / `parser`），不合并 |
| D2 | C++ / ABC | 排除在 2.1.0 之外，单列 2.2 或独立产品线 |
| D3 | napi 异步 | 维持现状 + 预算检查点；不新增通用 abort |
| D4 | 发布 | 本轮不发 crates.io，只跑 `--dry-run` |
| D5 | API 冻结 | 白名单冻结：只冻 `api::*` + `prelude`；2.1.0 前移除 core 通配 re-export、napi 去 core 直依赖 |

新增（v3）：

| # | 决策 | 结论 | 依据 |
|---|---|---|---|
| D6 | 基线与从属 | **主干是唯一契约**；`rust-poc` 只是代码载体，不得承载 TS 语义改动 | §2.5：分支 TS 与主干已产生 22 个目录的语义差异 |
| D7 | oracle 生成 | oracle 必须由 **pinned 主干 commit 的源码**构建，入库构建脚本 + 产物 hash；禁止用检出目录里的 `lib/` | §2.5 口径 A/B 矛盾 |
| D8 | TS 补丁栈范围 | `src/native/` + `packages/arkanalyzer-native/` 以补丁栈维护，冲突按主干解决；补丁不得改 `core/**` 与 `frontend/**` 语义 | §2.2 强连通块一旦改动会牵连全部切片 |
| D9 | 语料 | 语料以主干为准（38 目录）；分支新增 fixture 必须先进主干再进 Rust 门禁 | §2.5：6 个 fixture 只存在于分支 |

### 3.10 开放问题

1. **oracle 构建成本**：每次 sync 都要 tsc 全量 + 跑 38 个目录。是否只在主干改动触达 `core/**` 时全量、其余用增量？需要在 R0 用实测数据定阈值。
2. **联合类型打印顺序**：主干按「每一处引用」的顺序渲染，Rust 侧当前按 canonical 身份排序。改为按引用位置存序会引入类型身份膨胀（旧实测：改为保序会让 `Sdk` 差异 253 → 328 行）。R1 需给出方案。
3. ✅ **`pass` 层归属（2026-12-18 决策）**：保留 TS + native 镜像，不迁 Rust。`pass/`（10 文件 / 1,310 行）是 TS 类层次上的 IR 访问器；native 模式 `PassMgr`/`SceneValidator`/`SceneValidatorFwk`/`CanonicalizerValidator` 4 files 50/50 tests 通过，napi 场景镜像足以支撑，无需 Rust 重复 visitor 类层次。
4. **性能口径**：主干 harness（TS 全量 Scene，2026-12-16 基线 3,598 MB / 85.5 s）与 HomeGraph 侧索引器（3,067.6 MB 预算）不是同一指标。R6 需定义一套「Rust 侧同口径」基线。
5. **npm 平台包形态**：单 fat 包 vs per-platform 子包（`packages/arkanalyzer-native/package.json` 当前 `os`/`cpu` 全开且只装本机 `.node`）。R5 前拍板。
6. **主干预算与 Rust 的对比单位**：主干把内存优化写进了 TS，Rust 的「内存优势」需要用同一 harness 重新证明，不能引用旧数字。

### 3.11 风险

| 风险 | 影响 | 缓解 |
|---|---|---|
| 主干持续推进布局重构 | R1 反复返工 | 每个 sync 周期固定复跑 C1；布局不变量以主干的 13 个测试为准（§2.3） |
| oracle 仍不可复现 | 门禁数字失真 | D7：pinned 源码 + hash 入库；CI 构建 |
| rebase 冲突集中在 `Scene.ts` | 门面失效 | D8：补丁只碰 `src/native/**` 与 `packages/**`；`Scene.ts` 的挂钩点收敛为一个入口函数 |
| 语料两边继续分叉 | 对拍无意义 | D9：fixture 先进主干 |
| 13 个差异拖成无底洞 | R1 无法收口 | 差异按「内建签名 / 打印顺序 / 归属顺序 / 默认体」四类归并，逐类一次性修，不逐目录打补丁 |
| 内存目标按旧口径定 | 结论错误 | R6 先统一口径，再谈预算 |
| 发布依赖顺序 | 发布失败 | workspace 版本锁步；D4 本轮只 dry-run |

## 4. 下一步

### 4.1 当前下一步（2026-12-19 重锁后）

1. 已重锁 `a2655196` 并复验 IR parity 38/38、`cargo test --workspace --locked` 1095/0；后续保持 `oracle.lock.json` 与保存的 golden 元数据锁步。
2. 在清除当前基线的文档矛盾后，再处理功能性缺口：C++ / ABC / ArkTS 1.2 的归属决策、`pass` 层、通用数据流求解器、完整 `DummyMainCreater`。
3. 继续收敛 API 差距：模型编辑/校验入口、enums/类型重导出、稳定化 PTA/VFG/dataflow/SSA/模块公共 API。

### 4.2 已完成记录（2026-12-16—18，历史）

1. ✅ **R0-a（已完成）**：`rust/scripts/build-oracle.sh`（缓存、锁、`--check`、`--print-root`、`--print-resources`）+ `rust/oracle.lock.json`；`compare-ts-ir.sh` 与 `cargo xtask parity` 只接受 oracle，新增 `cargo xtask oracle`。
2. ✅ **R0-b（已完成：rebase）**：维护者定「rebase 到主干」。执行 `git rebase -X ours mainline`（`mainline` = 从 `../arkanalyzer-master` fetch 的 `cedbda49`），450 个提交重放，冲突按 D8 取主干；随后把工作树快照 `wip/pre-mainline-rebase` cherry-pick 回分支。复验：`tsc --noEmit` 0、`cargo test` 860/0、`fmt`/`clippy` 干净、`cargo xtask oracle --check` 通过、IR parity 26/38。旧历史保留在 tag `pre-mainline-rebase-20261216`；远端 `bbsun/rust-poc` 仍是旧历史，需 force-push（**尚未执行**，等维护者确认时机）。
3. ✅ **R0-c（已切换）**：`parity` 的语料由 oracle 的 pinned 提交给出（38 个目录），6 个分支专属 fixture 跳过并提示；其去留待 D9 判定（当前无测试引用）。
4. ✅ **R1（已收口，2026-12-18）**：R1-a 全部落地（`Stmt.block`/`BasicBlock.cfg`、联合边 `EdgeList`、操作数位置 arena 宽池 + invoke 索引、推理改写 splice、super/repeat span 转移、主干 OperandOriginalPositionsTest 移植）；38 个合法语料 CLI 全部 rc=0 无 panic；`cargo test` 950/0、parity 38/38、native 162/162、scene_board 50.33 s / 3,104.6 MB。少量 TS-quirk 审计项（非回归）保留记录。
5. ✅ **R1-b（已收口，2026-12-17）**：parity 从 13 目录 / +982 −879 降到 **38/38 逐字节一致、0 diff、+0 −0**（见 [roadmap-drift.md](roadmap-drift.md)）。
6. ✅ **R2 前置（已具备）**：`JsonDeserialization.ts` 已是「先建 `BasicBlock`、再 `addStmt` 挂语句」，主干 `Stmt.block` 不变量的成立已由前向移植的 `native-parity` 用例证实。
7. ✅ **R2（已完成，2026-12-17）**：门面/默认切换全部 exit gate 通过（native 162/162 files 全绿、tsc 0 error、`lib/index.d.ts` 0 diff、nativeMode 默认 on + legacy 回滚）。
7. **R6 口径**：把主干 harness 的 `stages[].rssPeakBytes` / `durationMs` 接到 Rust 侧报告，形成一张同机对比表。

## 5. 文档与引用

2026-12-19 重锁时的文档状态：

| 文档 | 状态 | 处理 |
|---|---|---|
| [architecture/README.md](../architecture/README.md) | 结构描述有效 | 保持与当前实现同步 |
| [napi-protocol.md](../architecture/napi-protocol.md) | 协议仍有效 | 补「JSON 镜像先建块」约束 |
| [roadmap-drift.md](roadmap-drift.md) | **当前主口径** | 已按 `a2655196` 重跑；每次 oracle 变化后重跑 `cargo xtask parity` 整表替换 |
| [ts-vs-rust-api.md](../api/ts-vs-rust-api.md) / [api-reference.md](../api/api-reference.md) | 已按当前基线复核 | 继续按 `src/index.ts` 和当前 Rust API 更新 |
| [supported-syntax.md](../api/supported-syntax.md) / [testing.md](../development/testing.md) | 已移除过时的能力声明 | 历史分类只作底稿，不再作为当前缺口依据 |
| [baseline.md](../memory/baseline.md) / [optimization-rust-vs-ts.md](../memory/optimization-rust-vs-ts.md) | 历史测量与优化记录 | 旧数字不做当前结论；R6 重测后再更新当前性能表 |
| [layout-and-ids.md](../memory/layout-and-ids.md) | 设计与提案记录 | 仅以其中已实现状态为准 |
