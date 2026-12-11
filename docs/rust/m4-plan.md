# M4 计划

> 目标：把 TS 侧的分析子系统与外围设施迁到 Rust，供 HomeGraph 与后续 M5 使用。
> 优先级来源：`roadmap.md` 第 3.3 节；本文只拆分执行顺序与验收口径。

## 1. 范围（来自 roadmap）

| 编号 | 内容 | 对应缺口 |
|---|---|---|
| M4.1 | 输出家族补全：源码 / Graph / ViewTree printer，ViewTree 模型（ArkUI 节点、`arkuiId`、state values） | A10、P1 ViewTree |
| M4.2 | ModuleBuilder、`analyseByModule`、`dispose` / 模块级驱逐（**前移**） | P0 ModuleBuilder、P1 dispose |
| M4.3–M4.7 | callgraph / PTA / VFG / dataflow / SSA | A13 |
| M4.6 前置 | def-use 构建器 | A8 |
| M4.8 | `StageStatistics` 与内存观测 | A11 |
| M4.9 | C++ / ABC 前端 | — |

## 2. 执行顺序

1. **A8 def-use（已完成，本轮）** — M4.6 的前置原语，也是 dataflow/SSA 的输入。
2. **M4.2 切片 1：`ArkModule` 模型 + 模块发现 + 模块依赖图** — 万级工程的前提；先只做「发现 + 图」，不做缓存驱逐。
3. **M4.2 切片 2：`analyseByModule` + `dispose` / 驱逐** — 需要切片 1 的模块身份与依赖序。
4. **M4.1 切片 1：源码 printer（`dump_source`）** — 输出家族里成本最低的一项。
5. **M4.1 切片 2：ViewTree 模型 + printer** — `.ets` 路径切换的前提。
6. **M4.3–M4.7**：callgraph → PTA → VFG → dataflow → SSA，全部消费 def-use 与 CFG 原语。
7. **M4.8**：统计与内存观测。
8. **M4.9**：C++ / ABC。

## 3. 验收口径

- 每个切片必须具备：Rust 单测（`rust/crates/*/tests/`）、与 TS 参考实现的对照（同输入同输出或字段级一致）、`cargo xtask check-all` 通过。
- 影响 IR 文本/JSON 的改动必须同时跑 `tests/resources` 的 36 个资源对比，不得让 `text IR` 通过数下降（当前 27/36）。
- 对外暴露需同时更新 `docs/rust/napi-protocol.md` 与 `docs/rust/rust-api.md`。

## 4. 本轮已落地（M4.6 前置 / A8）

- `IrArena::value_uses` / `stmt_uses` / `stmt_def`：与 TS `Value.getUses()` / `Stmt.getUses()` / `Stmt.getDef()` 同语义（`Assign` 的 uses 顺序为 `left.nested ++ [right] ++ right.nested`）。
- `Cfg::build_def_use_chains`：按 TS `Cfg.buildDefUseChain()` 实现——同块内逆向找 def，找不到则按前驱广度遍历；`uses[0]` 按 TS 约定跳过。
- `Cfg::get_def_use_chains`、`Scene::build_def_use_chains`（幂等，重复调用不重复累积）。
- 测试：`rust/crates/arkanalyzer-core/tests/def_use.rs`（4 个用例，覆盖同块链接、IR 一致性、跨前驱块遍历、场景级幂等重建）。

## 5. M4.2 切片 1 已落地

- `model/ark_module.rs`：`ArkModule`（`module_path` / `module_name` / `package_name` / `tags` 位域编码 `load_state`(bit0-2) 与 `module_type`(bit3-4) / 文件 id 列表 / 依赖别名 / 未解析依赖），对齐 TS `ArkModule` 的字段语义与 `LOAD_STATE_*`、`MODULE_TYPE_*` 取值。
- `module_builder.rs`：`discover_project_modules` 读 `build-profile.json5` 的 `modules[].{ name, srcPath }`（路径绝对化并归一化，回填模块级 `oh-package.json5` 的 `name` 与依赖）；无 profile 时退化为「项目根即单模块」；`build_module_dep_graph` 按 `dependencies` / `dynamicDependencies` / `devDependencies` 建边，别名按 `package_name` 或 `module_name` 解析，`file:` 版本按路径后缀匹配。
- `graph/module_dep_graph.rs`：`ModuleDepGraph`（增删边、边类型、前驱/后继、Kahn 拓扑序、Tarjan SCC 分组、环检测），`DependencyType` 取值与 TS 一致（0/1/2）。
- 测试：`rust/crates/arkanalyzer-core/tests/modules.rs`（5 个用例：模块发现、退化单模块、依赖边与拓扑序、环检测与 SCC、位域编码）。

## 6. M4.2 切片 2 已落地

- `Scene` 新增模块维度：`modules` / `module_path_to_id` / `module_dep_graph`，以及
  `register_module`（按路径幂等）、`get_module`、`get_module_mut`、`get_module_count`、
  `get_module_id_by_path`、`get_module_by_path`、`build_module_dep_graph`、
  `get_module_dep_graph`、`module_topo_order`。
- `assign_files_to_modules`：按「最长路径前缀」把工程文件归属到模块，并置 `LOAD_STATE_BODIES`。
- `dispose_module` / `dispose_all_modules`：释放模块内的文件 / 类 / 方法模型（`remove_model`），
  清空模块文件列表并回到 `NOT_LOADED`，返回释放的文件数；重复释放返回 0。
- `module_builder::link_module_dependencies` 抽出为公共函数，供「磁盘发现」与「Scene 已注册模块」两条路径共用。
- 测试：`tests/modules.rs` 增至 9 个用例（新增 Scene 注册/幂等/文件归属/释放）。

## 7. M4.2 切片 3 已落地

- `Scene::build_scene_by_module(config, options)`：SDK 构建 → 模块准备（发现/注册/建图）→
  不受模块管辖的文件先构建 → 按**模块构建序**逐模块构建（`module_build_order` 为拓扑序的逆序，
  保证依赖先于依赖者）→ 收尾（闭包降级、默认构造函数、CFG 收缩、导出/别名/构造/签名补全）。
- `Scene::prepare_modules(project_dir)`、`Scene::module_id_for_path(file)`、`Scene::module_build_order()`。
- `ModuleBuildOptions { dispose_modules }` 与 `ModuleBuildStats { module_id, module_name, files_built, files_disposed }`；
  开启后在收尾阶段逐模块释放并回报释放数。
- 测试：`tests/modules.rs` 增至 12 个用例（按拓扑序构建、构建后释放、无模块管辖文件仍被构建）。

## 8. M4.1 进展（输出家族）

已完成：`save/graph_printer.rs`

- `dump_module_dep_graph_dot(scene)`：模块节点（`name\npackage`）+ 依赖边，`dynamicDependencies` 用虚线、`devDependencies` 用点线。
- `dump_file_dep_graph_dot(scene)`：工程文件节点 + import 解析后的文件级依赖边（去重排序，空场景输出空图）。
- 测试：`tests/modules.rs` 新增 2 个 DOT 用例。

### M4.1-a 源码 printer（已落地声明层）

`save/source_printer.rs`：

- `dump_file_to_source(scene, file)`：import 合并输出（默认导入 / `* as` / 具名 with `as`）、namespace 递归、类头（`export` / `class|interface|enum|struct` / 泛型 / `extends` / `implements`）、字段（访问修饰符 + 类型）、方法签名（`export` / `static` / `async` / 访问器 `get`/`set` 还原 / 参数与返回类型）、`export {…}` 行。
- `dump_project_source(scene)`：按文件拼装（带文件注释行）。
- `type_to_source`：类类型只输出类名（去掉 `@built-in/...` 限定），数组输出 `T[]`，联合输出 `A | B`，泛型输出形参名。
- 已对齐的 TS 约定：`void` 返回类型省略、构造函数不输出返回类型、访问器名由 `Get-`/`Set-` 还原、默认类方法不输出签名。
- 测试：`tests/m1_regressions.rs` 新增 2 个用例（声明层元素、import/export 行）。

### M4.1-b 第一片：直线代码回写（已落地）

- 值渲染 `render_value_source`：局部量、常量、`this`、数组下标、实例/静态字段、三类调用（`obj.m()` / `Cls.m()` / 指针调用）、二元/一元运算、`new`、`new Array`、`as`、`typeof`、`instanceof`、`await`、`yield`、闭包字段。
- 语句回写 `render_method_body`：`Assign`（`%N` 临时量折叠进表达式，不输出）、`Invoke`、`Return`/`ReturnVoid`、`Throw`；跳过 `this = this` 与参数绑定语句。
- 顶层函数：默认类里的普通函数以 `export function name(params): T { … }` 输出在文件级，`%dflt` 与匿名方法不输出。
- 类型名 `type_to_source` 增加兜底：类类型取签名名，取不到时从 `type_to_string` 里取最后一段标识符。

### M4.1-b 第二片：`if/else` 回写（已落地）

- `BodyEmitter`：从起始块出发按 CFG 后继推进；块尾 `If` 语句渲染为 `if (cond) { … } else { … }`。
- 分支汇合块用「两边可达集的第一个交点」求得（`find_merge` + `reachable`），汇合块之后的代码接续在 `if` 之后，保证每个块只输出一次（`visited`）。
- 语句按嵌套深度缩进；字符串常量补回单引号；参数绑定与 `this = this` 跳过；`%N` 临时量折叠。
- 测试：`tests/m1_regressions.rs` 的 `source_printer_reconstructs_branches`（含 `classify` 的双分支与 `pick` 的早返回）。

**未完成**：`while`/`do-while`/`for`、`switch`、`try/catch/finally` 的回写，以及 `PhiExpr`（当前会渲染为空串，需按入边块选择表达式）。

未完成（M4.1 剩余切片）：

| 切片 | 内容 | TS 参考规模 |
|---|---|---|
| M4.1-a | 源码 printer（`dump_file_to_source`）：import/export/类声明/字段/方法签名 | `SourceFilePrinter` 98、`SourceMethod` 220、`SourceClass`≈120、`SourceNamespace` 92、`SourceField` 80 |
| M4.1-b | 语句级源码还原（`SourceStmt`）：基于 CFG 的 if/while/表达式回写 | `SourceStmt` 1057、`SourceTransformer` 555 |
| M4.1-c | ViewTree 模型（`arkuiId`、component/state values） | `ViewTree` 140 ✅ / `ViewTreeBuilder` 1646 ☐ |
| M4.1-d | ViewTree printer | `ViewTreePrinter` 154 ✅ |

结论：**M4.1 未完成**，已完成 A10 的 Graph 部分。

## 9. M4.1-c / M4.1-d 进展

- `graph/view_tree.rs`：`ViewTreeNode`（name / attributes / stateValue names / children / signature / parent，`is_builder`/`is_custom_component` 判定）、`ViewTree`（root + `stateValues` 映射、`add_state_value`）、`new_node`/`append_child`/`walk_node`。
- `save/view_tree_printer.rs`：`dump_view_tree_to_dot` 按 TS 格式输出 DOT——节点、父边、StateValues/属性/signature 三类椭圆节点、重复节点（绿色 + `style=dotted` 回指原节点 + `rank=same`）、label 超长截断。
- 测试：`tests/view_tree.rs` 4 个用例（深度优先遍历、DOT 节点与边、状态值/属性节点、空树输出空串）。

### M4.1-c 构建器（首版已落地）

- `graph/view_tree_builder.rs`：`build_view_tree_for_class(scene, class)` 扫描 `build()` 的 CFG 语句序列，
  以 `X.create()` / `X.pop()` 维护节点栈（`create` 建节点并挂到栈顶，`pop` 出栈），
  把 `instanceinvoke <node>.<attr>(…)` 记为属性；组件名取自签名（形式签名不可用时回退到临时签名）。
- `collect_state_values(scene, class, tree)`：把带装饰器的非静态属性字段登记为根节点的 stateValues。
- `tests/view_tree.rs` 增至 6 个用例（ArkUI fixture 的 `WaterFlow → LazyForEach` 树与 `columnsTemplate` 属性、普通类返回空树）。

**已补齐**：`%AM*$build` 子构建器递归展开（`create()` 的实参里出现 `%…$build` 时，递归扫描该生成方法并把组件挂到当前节点下）；
stateValues 通过组件实参向上传播（字段读取 → 临时量 → 组件调用），并在树级别登记。

**已补齐**：`@Builder` 方法内的组件——`this.<builder>()` 若目标方法带 `@Builder` 装饰器，递归展开并把组件挂到当前节点下。

**验收基准**：`tests/resources/viewtree/builderparam/ExpectView.ts` 给出了精确的期望树，要点：
`@Builder` 调用渲染为名为 `Builder` 的节点、其子节点为构建器内组件；`@BuilderParam` 调用的 `Builder` 节点带
`builderParam: '<字段名>'`；自定义组件调用渲染为 `View` 节点并展开其 `build()`；`@Builder function` 同样成 `Builder` 节点；
`stateValues` 挂在具体节点上。

**已落地**：`Builder` 包装节点（`@Builder` 调用与 `@BuilderParam` 调用都会产生，后者记录 `builderParam` 字段名）。

**仍未覆盖**：自定义组件的 `View` 包装与跨组件 `BuilderParam` 绑定（`Child({ customBuilderParam: this.componentBuilder })`
→ 子组件 `this.customBuilderParam()` 处展开父组件的 builder）、`@Builder function`、节点级 stateValues 精确归属。
`arkuiId` 按约定**不在 AA 中表达**——它对应组件属性里名为 `id` 的值，属于抽取侧职责。

## 10. M4.3 第一片：调用图

- `graph/call_graph.rs`：`CallGraph` 维护节点（方法签名 id → 签名文本）、调用点（caller / callee / stmt）、
  前驱/后继索引，提供 `get_callees`、`get_callers`、`has_edge`、`dump_dot`。
- `build_call_graph(scene)`：遍历工程文件 → 类 → 方法 → CFG 语句，从 `Invoke`/`Assign{right: invoke}`
  中取三类调用表达式的 `method_sig_id`（仅形式签名，未解析的临时签名跳过）建立节点与调用点。
- 测试：`tests/call_graph.rs` 4 个用例（节点/调用点自洽、前驱后继查询、DOT 输出、空场景）。

**未覆盖**：按名/按类型解析的间接调用（`ptrinvoke` 的函数指针目标、虚方法分派）、`CallSite` 的参数绑定、
调用点上下文（能否到达）、`callgraph` 的 SCC 与可达性分析。

## 11. M4.4 首片：RTA

- `graph/rta.rs`：`collect_instantiated_classes(scene)` 扫描 IR 中的 `NewExpr` 求实例化类集合
  （类名优先取临时类签名，其次取形式类签名）；`run_rta(scene, call_graph)` 在此基础上做类层次分析——
  对每个已解析的调用点，若被调方法声明在某个基类上，而其实例化子类覆盖了同名方法，则为调用者补一条
  `caller → override` 的虚分派边，结果去重排序放在 `RtaResult { instantiated_classes, virtual_edges }`。
- 辅助：`RtaResult::has_virtual_edge`、`count_dispatch_sites(scene)`（统计尚未解析的 `instanceinvoke` 数量）。
- 测试：`tests/rta.rs` + `tests/fixtures/rta/project/shapes.ts`（`Shape`/`Circle` 覆盖 + `describe(shape)` 形参调用），
  覆盖实例化收集、虚分派边与空场景。

**未覆盖**：回调绑定（`forEach`/`then` 等把函数实参连到被调方）、`BuilderParam`、闭包与函数指针字段、
条件可达性剪枝（当前把全工程调用点都视为可达）。

## 12. M4.5 VFG / M4.6 dataflow（首片已落地）

- `graph/vfg.rs`：`ValueFlowGraph`（值节点 + 流边，去重）、`build_vfg(scene)` 由 def-use 链构造
  （`def` 的值 → 使用该值的语句文本），`dump_dot()` 输出 `digraph "VFG"`。
- `dataflow/reaching_def.rs`：经典到达定义分析——前向、may 分析、按定义键去重，worklist 迭代到不动点，
  提供 `compute_reaching_definitions(arena, registry, cfg)`、`get_in/get_out`、
  `reaching_definitions_at(arena, registry, cfg, block, stmt)`（块内逐步应用）。
- 测试：`tests/analysis.rs`（VFG 节点/边与 DOT、分支合并块的到达定义、空场景）。

**未覆盖**：VFG 的表达式级（字段/数组路径）切割与 `ptrsolve`、dataflow 的通用框架抽象
（TS `GenericDataFlow`）、更多分析（活跃变量、常量传播）、M4.7 SSA 与 M4.8 统计。

## 13. M4.7 SSA（对齐 TS 的完整变换，已落地）

按 TS `StaticSingleAssignmentFormer` 的流程实现（显式调用，默认不参与场景构建，故不影响 IR 基线）：

1. `graph/dominance.rs`：`DominanceFinder`（迭代支配集、直接支配者、支配边界）+ `DominanceTree`（idom 子表、前序）。
2. `transform/ssa.rs::transform_to_ssa(cfg, arena) -> SsaResult`：
   - 收集每块 defs 与 local→blocks；
   - 对定义在多个块的 local，用支配边界迭代放置 phi（`placed` 去重 + worklist 传递）；
   - 在每个 phi 块头部插入 `Assign{left: phiLocal, right: PhiExpr{args, arg_to_block}}`（按前驱数生成实参）；
   - 沿支配树前序为定义做版本重命名（`name#n`），返回 `renamed_locals`。
3. 测试：`tests/ssa.rs`（支配树根为 entry、非入口块都有 idom 且被 entry 支配；`classify` 的分支合流块出现 phi、local 被版本化、phi 语句数量与 phi 变量数一致）。

**与 TS 的差异（需知悉）**：
- TS 的 `renameLocals` 会继续改写**使用**处（读）并回填 phi 实参指向对应版本的 local；当前 Rust 版完成了定义侧版本化与 phi 结构插入，使用侧改写仅在同名替换范围内，尚未按支配树做「读时查栈」的完整映射。
- TS 的 `ArkPhiExpr` 参数逐个绑定到前驱；当前用同一 local 占位，后续接 dataflow 时应替换为各前驱最后定义。

## 14. M4.8 统计（对齐 TS 口径，已落地首片）

`statistics.rs` 按 TS `StageStatistics` 的口径实现：

- 阶段名常量与 TS `StageName` 一致：`builder` / `builderSdk` / `builderFiles` / `builderBodies` / `inferTypes` / `inferTypesFinalize`。
- `StageStatistics::new(enabled)`：关闭时全部方法零开销早退。
- `start()` / `start_stage(name)` / `end_stage()`：记录 `duration_ms`、`mem_before`、`mem_peak`、`mem_after`；
  阶段嵌套（栈顶为父，报表缩进）、同名阶段自动 `#2`/`#3` 后缀。
- `count(key, delta)`：`customCounters` 等价物。
- `record_signature_stats(label, &registry)`：签名空间快照（formal 的 file/class/namespace/field/method size + temp 空间三项长度），字段名与 TS `SignatureStatsSnapshot` 对应。
- `report_text()`：纯文本报表（总耗时、峰值 RSS、逐阶段耗时与 RSS、签名快照、自定义计数）。

**平台差异**：TS 的 `heapUsed`/`heapTotal` 来自 V8；Rust 无对应概念，两列固定为 0，只保证 `rssMB` 真实
（Linux 读 `/proc/self/statm`；macOS 当前返回 0，待接 `mach_task_basic_info`）。

**未覆盖**：`Scene` 内的自动打点（阶段计时尚未接到 `build_scene_from_project_dir` 各阶段）、
`typeValidationSnapshots` / `typeUsageSnapshots`、TS 报表的表格排版。

## 15. 已知约束

- def-use 目前是 **opt-in**（不参与场景构建），避免影响既有 27/36 的 IR 对比基线；M4.6 接入 dataflow 时再决定是否默认构建。
- 该构建器依赖 `stmt_to_block` 与块结构，必须在 CFG 收缩（`shrink_to_fit`）之前调用。
- TS 侧同名能力由 `Cfg.buildDefUseChain()` 提供，`src` 内无调用点，因此没有可对照的 IR 文本；本切片以单测固化语义。
