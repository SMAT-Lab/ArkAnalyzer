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

**验收基准**：`tests/resources/viewtree/viewtree-cases.json`（builderparam 用例）给出了精确的期望树，要点：
`@Builder` 调用渲染为名为 `Builder` 的节点、其子节点为构建器内组件；`@BuilderParam` 调用的 `Builder` 节点带
`builderParam: '<字段名>'`；自定义组件调用渲染为 `View` 节点并展开其 `build()`；`@Builder function` 同样成 `Builder` 节点；
`stateValues` 挂在具体节点上。

**已落地**：`Builder` 包装节点（`@Builder` 调用与 `@BuilderParam` 调用都会产生，后者记录 `builderParam` 字段名）。

**仍未覆盖**：自定义组件的 `View` 包装与跨组件 `BuilderParam` 绑定（`Child({ customBuilderParam: this.componentBuilder })`
→ 子组件 `this.customBuilderParam()` 处展开父组件的 builder）、`@Builder function`、节点级 stateValues 精确归属。
`arkuiId` 按约定**不在 AA 中表达**——它对应组件属性里名为 `id` 的值，属于抽取侧职责。

## 10. M4.3 第一片：调用图

- `graph/call_graph.rs`：`CallGraph` 维护节点（方法签名 id → `CallGraphNode { signature, kind, is_sdk }`）、
  调用点（caller / callee / stmt / `CallEdgeKind`）、前驱后继索引，以及按 caller 与按 stmt 的调用点索引。
- 边类型 `CallEdgeKind { Direct, Virtual, Interface }`：静态调用与 `new` 走 `Direct`；实例/指针调用按**目标方法**
  声明类的类别分 `Virtual` 与 `Interface`（与 TS CLI 的 `call | virtual | interface` 过滤口径一致；
  TS 侧 RTA 把所有边都记成 indirect，这里按语义分类，属已知的有意差异）。
- 节点元数据：`CallGraphNodeKind { Real, Virtual }`、`is_sdk`（按 `first_project_file_sig_id` 判定）；
  `dump_dot()` 带边类型标签与节点形状，`dump_json()` 输出 `{ entries, nodes, edges }`。
- 查询：`get_callees`、`get_callers`、`get_call_sites_of(caller)`（对应 TS `getCallSitesByMethod`）、
  `call_sites_at_stmt`、`get_invoke_stmts_of`、`get_call_pairs`、`has_edge`、`edge_kind_counts`、
  `set_entries` / `entries`、`detect_reachable`。同一 `(caller, callee, stmt, kind)` 去重。
- `build_call_graph(scene)`：遍历工程类 → 方法 → CFG 语句，从 `Invoke` / `Assign{right: invoke}` 取三类调用
  表达式建节点与调用点；未解析（`method_sig_id < 0`）的调用仍跳过（TS 会建 virtual 节点，见第 13 节未覆盖）。
- 类枚举：`Scene::get_classes()` / `get_methods()` 已对齐 TS `Scene.getClasses()`——走 class canonicalizer
  按 id 枚举（去重、只保留工程文件），因此 **namespace 内的类与方法也会出现**；`get_all_classes()` /
  `get_all_methods()` 保留为同义别名。`ArkFile::get_classes()` 仍是「顶层类」语义（对齐 TS `ArkFile.getClasses`）。
- 统计：`CallGraph::stats() -> CallGraphStats`（节点数、边数、三类边数、SDK 节点数、virtual 节点数），
  门面 `call_graph_stats`，CLI `--stats` 直接输出同名计数。
- 测试：`tests/call_graph.rs` 15 个用例（节点/调用点自洽、前驱后继查询、边类型分类、按 caller/stmt 查询、
  entries 可达性、JSON/DOT 输出、节点元数据与去重、统计计数、空场景）。

**未覆盖**：未解析调用的 virtual 节点、`CallSite` 的参数绑定、调用点上下文（能否到达）、SCC 与 PT 相关统计。

## 11. M4.4 首片：RTA

- 引擎：`analyze_rta(scene, static_graph, &RtaOptions)` 做 worklist 式 RTA——
  `RtaOptions { entries, whole_project }`；`pick_entries(scene)` 优先 `main`，否则退化为所有有 CFG 的方法。
  只有从入口可达的方法才贡献实例化集合与分派边；先处理的方法把未实例化候选记进 `pending`，
  目标类后来被 `new` 时复活（对应 TS 的 `ignoredCalls`）。SDK 方法不作为调用方参与。
- `run_rta(scene, cg)` = 全程序模式，返回 `RtaResult { instantiated_classes, virtual_edges }`（delta，
  只含 override 目标）；`apply_rta(scene, &mut cg, &result)` 把 delta 并回 CHA 图；
  `build_rta_call_graph(scene, &options)` 产出 **RTA-only** 图（实例分派语句只连实例化目标，
  构造器与静态调用保留为 `Direct`），与 TS `buildRapidTypeCallGraph` / `buildRTA4WholeProject` 对齐。
- 类身份按签名 id（`ClassKey::Real`），类型里的临时类签名（`ClassKey::Temp`，命名空间/未解析场景常见）
  通过 `temp_class_sig_canonicalizer` 的「限定名」或「短名 + 文件」回填到真实类；heritage 名字解析
  依次按「限定名命名空间 → 同类命名空间 → 同文件 → 唯一」消歧，泛型实参（`Container<number>`）先剥掉。
  方法索引按 `(类, 名字)`，分派时再按形参个数过滤，避免重载互相污染。
- 构造器与初始化方法（`constructor` / `%instInit` / `%statInit`）不参与虚分派。
- 回调绑定（M4.4 第二片）：`CallbackEngine` 以 `BindingNode { Param(方法, 序号), Field(字段签名) }` 为节点，
  维护「目标集合 / 转发边 / 订阅点」。绑定来源：
  - 函数类型实参 → 被调方形参槽（实参是函数引用或闭包时按类型取方法签名，类型缺失时按名字在调用类/
    全工程唯一方法中回退——Rust 推断对函数引用常留 Unknown，这是 TS 不需要的回退）；
  - 形参转发：实参本身来自当前方法形参时记转发边，调用者后续绑定的目标会流到被调方形参槽；
  - 字段回调：`this.cb = fn` 记字段目标（仅对出现过 ptrinvoke 的字段生效），`this.cb()` 订阅该字段；
  - 订阅点（`ptrinvoke`）命中目标时补 `caller → 目标` 边并入队，目标可继续被处理。
  回调边记为 `Virtual`。
- `ptrinvoke` 分两种：目标签名有方法体（函数指针/局部 lambda）时保留一条 `Direct` 边并入队；
  目标是类型占位签名（`%AM` 无体，来自形参/字段声明类型）时不建边，真实目标由回调绑定给出
  （与 TS 一致：TS 的 CHA/RTA 都不解析占位声明目标，只走回调解析）。
- `Callback<T>` / `AsyncCallback<T>` / `ErrorCallback<T>` / `Function` 这类「类类型回调槽」也参与绑定：
  形参是这些类（别名先展开）时，按实参值/字段回调解析目标——对应 TS 的 `isCallbackType` 白名单。
- 闭包捕获：`ClosureFieldRef` 经 `ArkMethod::outer_method_sig_id` 回到外层方法，在外层局部定义表里继续
  追到 `ParameterRef`，因此 `const wrapper = () => { cb(); }; wrapper();` 能连到外层实参。
- 未解析调用保留为 virtual 节点：`method_sig_id < 0` 时用 `InvokeExprData.signature` 的渲染文本建
  `CallGraphNodeKind::Virtual` 节点（id 为负）并连边；RTA 图沿用这些边。回调调用（未解析的 `cb()`）
  按回调订阅点处理，不再额外留下 `%unk.*` 边。
- `newarray` 视为 `Array` 实例化：`instantiations_in_method` 命中 `NewArrayExpr` 时把 SDK 里所有名为
  `Array` 的类加入实例集，`array.push(...)` 这类内建调用因此能过实例化闸门。
- SDK / 未解析调用的解析（两级）：
  - 构建期：`property_access_callee_to_invoke` 对 `X.y()` 依次按「接收者类型名 → 局部标识符名 → `NameConstructor`」
    在所有同名类（含 SDK 各 d.ts 里的同名类）中查找成员，命中即落成 `InstanceInvokeExpr` 的真实签名。
  - 推断期：`resolve_instance_invokes` 不再跳过 `UnclearReference` 接收者，而是按类名跨同名类查成员并回写
    invoke 的签名（`promise` 的 `Promise` 类型只有推断后才知道，构建期无从解析）。
  - 实测：`Promise.resolve(1)` → `PromiseConstructor.resolve`、`promise.then(...)` → `Promise.then`，
    与 TS 在 `rta_sdk_gate` 上的断言一致。
- SDK 声明目标无需 `new` 即可达（对齐 TS 的 `isUnconditionallyReachable`）：当分派目标是 SDK 方法本身时，
  声明类即使未实例化也保留该边。
- 无方法体被调方的回调合成：被调方没有 CFG（SDK / 内建）时，按实参形态（函数类型、`Callback` 类、
  `%AM` lambda 名）为调用者直接补 `caller → 回调目标` 边，并跳过内建容器写操作
  （`Array.push/unshift/splice/indexOf/lastIndexOf/includes`、`Map/Set/WeakMap/WeakSet` 的 `set/get/has/delete/add`）。
  实测 `promise.then(() => {})` 得到 `usePromise → %dflt.%AM0$usePromise`，与 TS 一致；
  `handlers.push(handler)` 只有 `Array.push`，不产生回调边。
- 残留差异：`%unk` 调用 Rust 保留 virtual 节点，TS 直接丢弃。
- 辅助：`RtaResult::has_virtual_edge`、`count_dispatch_sites(scene)`（统计尚未解析的 `instanceinvoke` 数量）。
- 测试：`tests/rta.rs` 27 例。语义用例 fixture 全部与 TS 共用（`tests/resources/callgraph/`）：
  - `cha_rta_test`：实例集恰为 `Cat`/`Dog`；`makeSound → {Cat.sound, Dog.sound}`；
    `Dog.sound → {Cat.sound, Dog.sound}`；`Pig.sound` 不出现在分派边（兼防 CHA 退化）。
  - `rta_interface`：接口形参只分派到已实例化的 `Dog.sound`。
  - `rta_typed_param`：类类型形参的覆盖能分派到 `Cow.eat`。
  - `rta_constructor`：`new Base()` 不得分派到 `Derived.constructor`，任何边都不以
    `constructor`/`%instInit`/`%statInit` 结尾。
  - `rta_generic_base`：泛型基类 `Container<T>` 的覆盖能分派到 `NumberBox.put`。
  - `rta_unreachable`：入口模式忽略只在不可达方法里 `new` 的 `Ghost`，全程序模式保留。
  - `rta_namespace`：同文件两个 namespace 里同名 `Base`/`Impl` 不互相分派；namespace 内类进入调用图。
  - `rta_callback`：`invoke(first)` / `invoke(second)` 两个函数实参都连到 `invoke` 的 `cb()` 调用点。
  - `rta_callback_forward`：`start(cb)` → `schedule(cb)` 的形参转发，最终 `schedule → job`。
  - `rta_field_callback`：`this.cb = onReady` 与 `this.cb()` 连边，且不残留 `%AM` 占位边。
  - `rta_array`：数组字面量视为 `Array` 实例，`items.push(3)` 保留 `Array.push`。
  - `rta_container`：`handlers.push(handler)` 不合成回调边（内建容器白名单），与 TS 一致。
  - `rta_unresolved`：`any` 接收者上的调用保留为 virtual 节点（TS 丢弃，记录为差异）。
  - `rta_class_callback`：`Callback<T>` 形参槽绑定函数实参（`notify → onReady`）。
  - `rta_closure`：`wrapper()` 连到 lambda，lambda 内经闭包环境把 `cb()` 连到外层实参 `job`。
  - `rta_sdk_gate`：`Promise.resolve/then` 在 TS 侧能解析（走 SDK 无条件可达），Rust 侧因接收者类型是
    `%unk` 只能保留 virtual 节点——同一 fixture 记录这条推断差异。
  - `tests/fixtures/rta/project/shapes.ts`：无入口工程用例（`describe → Circle.name`）。

**未覆盖 / 已确认无影响**：
- 内建容器非调用白名单（`Array.push`/`Map.set` 不合成回调）暂无意义：Rust 目前不会为「无方法体的被调方」
  合成回调边，该白名单只在补 SDK 回调合成后才需要。
- SDK 门控规则已实现（声明目标为 SDK 方法时免实例化），但受限于 Rust 推断：`Promise.then` 的接收者是
  `%unk`，静态图只有 virtual 节点，因此该规则目前只在「能解析到 SDK 类」的场景生效，缺 fixture。
- `private` 方法：TS 只保留声明类实现并延迟复活；Rust 的「声明目标需实例化 + pending 复活」已覆盖同样语义，
  且同名 private 不会被继承覆盖，实测无差异。
- `abstract` 目标已过滤（`abstract_methods`），因抽象类不能 `new`，与 TS 行为一致。
- `this.foo()` 的 aggressive prune 是 TS 的**可选**开关（`enableThisPrune`，CLI/测试默认关闭），
  Rust 未提供该开关；默认路径与 TS 一致，留作后续可选项。

## 11.5 PTA 数据层（手写移植，rust-anything 路线受阻后改走）

`rust-anything analyze` 把指针分析拆成 3 个单元（`src/callgraph/pointerAnalysis/` 3158 行、
`context/` 336 行、`plugins/` 1172 行），三者都是 `bridgeable: 0`；实际执行
`rust-anything bridge . src/callgraph/pointerAnalysis/PtsDS.ts --end-state bindings` 被拒，原因是
每个导出都是 JS 形态（`PtsSet`/`PtsBV` 的公有字段 `pts`、`[Symbol.iterator]` 这类计算成员、
`clone()` 返回实例、`DiffPTData` 构造函数接收函数、`createPtsCollectionCtor` 收发函数）。
因此 `bridge → record → diff → gate` 这条证明链对 PTA 整块不适用，改在手写移植 + 差分录制。

- `utils/sparse_bit_vector.rs`：`SparseBitVector`/`Element` 的 16 位字实现，元素按**插入顺序**存放
  （对齐 TS `Map` 的迭代顺序：遍历与 `findFirst` 都依赖它，不是数值升序），`union/intersect/subtract`
  返回「是否改变」供 worklist 判停；`reset` 清空元素后删除该元素槽。
- `graph/pta.rs`：`PtsCollection` trait、`PtsSet`（`IndexSet`，插入序）、`PtsBv`（`SparseBitVector`）、
  `PtsCollectionType`、`DiffPtsData<K, DS>`（diff/propa 双表，语义逐条对齐：`addPts` 过滤已传播元素、
  `resetElem` 用 propa 恢复 diff、`unionPts/unionDiffPts` 先减 propa、`flush` 只把 diff 并入 propa、
  `calculateDiff` 减目标 propa）。**刻意保留** `PtsBv::insert/remove` 恒返回 `true` 的 TS 行为。
- 差分证据：`rust/scripts/gen-pts-trace.mjs` 用构建产物 `lib/` 跑固定操作序列（含两种元素大小、
  Set/BitVector 两套 DS、DiffPTData 两套），把每步的结果/迭代序/计数序列录成
  `tests/fixtures/pta/pts_trace.json`；`tests/pta_data_structures.rs` 重放同一序列并逐步比对。
  反证：把 `PtsBv::insert` 改成「真正返回是否新增」会让 trace 里的 `Bool(false) != Bool(true)` 失败，
  证明该 harness 能抓住与 TS 的行为差异。重新录制：`npm run build && node rust/scripts/gen-pts-trace.mjs`。
- `graph/pta/context.rs`：上下文层（原 `graph/pta.rs` 拆成 `pta/{mod.rs,pts_ds.rs,context.rs}`，
  `graph::pta::*` 公开路径不变）。`Context` 用 `kind + elems` 表示三种上下文；k-limited 工厂按原语义
  「前插一个元素、保留前 k-1 个」截断；`ContextItemManager` 以 `CS:a-b` / `OBJ:x` / `FUNC:x` 签名去重；
  `ContextCache` 按 `toString()` 去重、`update_context` 保留「`id == len` 可扩展、`id > len` 返回 false」；
  三个 selector 分别保持 `DUMMY_CID` 回落、`EMPTY_ID` 直接返回调用者上下文、`emptyContext(funcID)` 先追加函数。
  未移植 `dump`（只写调试文件、需要调用图文本）。
- 差分：trace 增加 `context` 段（items / contexts / cacheOps / selectors），`tests/pta_context.rs` 4 例逐步回放；
  反证：把 k-limited 截断从 `k-1` 改成 `k`，factory 与 selector 用例同时失败（`"12-11-10" != "12-11"`）。
- `graph/pta/utils.rs`：`BuiltApiType`（12 个分类）、10 条内置 API 模式（`Set/Map/Array` 构造与 `add/set/get/push/forEach`）、
  `Function.(call|apply|bind)` 识别、`is_collection_class`。分类器接收**渲染后的签名字符串**（TS 里就是 `method.toString()`），
  用 `contains` 复刻 TS 的 `escape + RegExp` 语义；`container_field_signature` 用 builtin 存根类（file 0）走 temp 空间，
  不写 formal canonicalizer，缓存由调用方通过 `ContainerFieldCache` 持有（替掉 TS 的模块级单例缓存，避免跨 Scene 的 temp id 串味）。
- `graph/pta/config.rs`：`PtaAnalysisScale`、`ContextType`、`PointerAnalysisConfig`（`kLimit > 5` 报 `K Limit too large`、
  创建输出目录、`pts_collection_ctor_name`）；TS 的进程级单例改为返回值（仓内没有 `getInstance()` 调用点）。
- 差分：trace 增加 `ptaUtils`（5 个类名 + 15 个方法签名 + 3 个容器字段）与 `ptaConfig`（默认值、构造器名、错误消息），
  `tests/pta_utils.rs` 3 例回放；反证：把 `Array.push(T[])` 模式改成 `Array.pop(T[])` → 回放报 `NotBuiltIn != ArrayPush`。
- `graph/pta/pag.rs`：PAG 的图结构层。`PagEdgeKind`/`PagEdge`、`PagNodeKind`、`PagValue`（用 value id/名字表示值，
  不依赖 TS 模型对象）、`PagNode` + `PagNodeData`（local 的调用点/存储链接/sdk 参数、new expr 与 globalThis 的字段表、
  thisRef 的 pointToNode、func 的方法签名/thisPt/builtin 类型/原调用点/argsOffset/originCid）、`Pag` 图
  （**节点 id 用 `usize` 自增、从 1 开始**；context→value→node、export→node、base value→nodes 三张表；
  addr/stash addr 边；clone 缓存按 `(src, basePt)`，已克隆节点再克隆会报错），以及 `FuncPag`/`InterFuncPag`。
- 保留的怪癖：`LoadPagEdge` 实际用 `PagEdgeKind::Copy` 构造——边按 Copy 去重、存放在 load 边集合里；
  `HeapObj` 节点默认数据是 new-expr 字段表，容器节点由 builder 用 `add_node_with(Container)` 覆盖（TS 里是
  `PagNewExprNode` 与 `PagNewContainerExprNode` 两个子类）。
- 未移植：`addPagNode` 的值分派（依赖真实 IR 值）、容器元素/字段克隆（`getOrClonePagFieldNode`/`handleContainerFieldAccess`）、
  `dump`/`GraphPrinter`；Pag 的 trace 需要真实 IR 值，会和 `PagBuilder` 一起录，当前只有纯数据层回放。
- `graph/pta/pag_builder.rs`（第一片）：`CSFuncID` 与**语句→边类型**的判定表
  （`get_edge_kind_for_assign_stmt` / `stmt_is_create_address_obj` / `stmt_is_copy_kind` / `stmt_is_write_kind` / `stmt_is_read_kind`）。
  TS 版本用 `instanceof` 检查 IR 值，Rust 把语句抽象成 `AssignStmtShape`，判定顺序保持「Address → Copy → Load → Write → Unknown」；
  函数类型且无声明语句的 local、字段上的函数类型、`globalThis` 都算 Address 对象。
- `graph/pta/pag_builder.rs`（第二片）：`AssignStmtInfo` 携带（stmt、左右值、节点种类、形状）；`PagBuilder` 的
  `build_func_pag(func_id, stmts)` 按判定表给 `FuncPag` 加内部边（右值→左值，常量与 Unknown 跳过），
  `add_edges_from_func_pag(func_id, cid)` / `build_pag_from_func_pag` 把内部边落成 PAG 节点与边
  （同 `(cid, func)` 只落一次；closure 捕获边暂跳过；返回语句的 stmt 替换机制保留）。
  `FuncPag` 内部边现在保存 `PagValue` 与两端节点种类，供后续 lowering 使用。
  实测：`Load` 语句经 `addInternalEdge(Load)` 后在 PAG 里仍是 **Copy** 边（`LoadPagEdge` 的怪癖在 builder 层同样成立）。
- `graph/pta/pag_builder.rs`（第三片）：调用点分类。`FuncStmt::{Assign, Invoke}` 区分赋值与调用语句；
  `CallGraphQueries` trait 提供 `call_sites_at_stmt` / `dyn_call_site_at_stmt` / `is_unknown_method`，
  `CallGraph` 已实现该 trait（调用点映射成 `CallSiteKey`；缺节点或 virtual 节点视为 unknown；动态调用点尚未建模）。
  `build_func_pag` 对 `Unknown` 边类型的赋值语句以及 **WholeProgram 规模下的 Invoke 语句**调用
  `build_invoke_expr_in_stmt`：有调用点则按 `is_unknown_method` 分入 normal/unknown 集合；
  否则取动态调用点（`num_dynamic_call` 计数）；两者都没有时把语句记进 `unresolved_call_stmts`（对应 TS 的 error 日志）。
- `graph/pta/pag_builder.rs`（第四片）：参数/返回值传递。`add_call_param_pag_edge(params, args, caller_cid, callee_cid, offset, call_stmt)`
  为每个实参建 Copy 边到对应形参节点（`offset` 用于 `Function.bind` 绑定接收者；常量与表达式实参跳过；
  形参缺失即停止循环，对齐 TS 循环里的 `return`）；`add_call_return_pag_edge(returns, left, caller_cid, callee_cid, call_stmt)`
  把被调方每个 Local 返回值连到调用语句左值（非常量/非表达式才连；调用语句无左值时不建边）。
  实参与返回值用 `CallArg`/`ReturnValue` 显式携带节点种类，避免 builder 依赖模型对象。
- `graph/pta/pag_builder.rs`（第五片）：静态调用边编排。`CalleeInfo`（func id、是否有 CFG、是否 SDK、形参值、返回值、语句）
  与 `StaticCallSite`（实参、调用语句、左值、`BindOverride`）把模型对象挡在 builder 外；`ContextSelection` trait
  及三个 selector 适配器负责选上下文；`build_func_pag_and_add_to_worklist` 维护 `CSFuncID` worklist（同一 (cid,func) 不重复入队）；
  `add_static_pag_call_edge` 先选上下文（即使 SDK/无体也会先调用 selector，与 TS 顺序一致），SDK 或无 CFG 直接返回，
  否则构建 callee FuncPag 入队，再连实参→形参、返回值→调用左值；`Function.bind` 的 `BindOverride` 用原始 cid 与 offset。
- `graph/pta/pag_builder.rs`（第六片）：`this` 传递与 SDK 返回值。
  `add_this_ref_call_edge(caller_cid, base, fallback_base, callee_cid, this_ref)` 在 callee 上下文建 `ThisRef` 节点，
  从调用者上下文的 base 节点连 `This` 边；base 缺失时用 fallback（对应 TS 的 `getSourceValueFromExternalScope` 兜底），
  仍缺失返回 `PagError::MissingThisBase`（TS 抛错）。
  `add_sdk_method_return_pag_edge` 为 class 类型的 SDK 返回值按 `(callee, callee_cid)` 缓存一个合成 `NewExpr`
  （合成 value id 从 1e9 起，避免与 arena id 冲突），建 `Address` 边；重复调用因 `(src,dst,kind)` 去重只保留一条边。
  `is_singleton_function(func_id, func_is_static, func_pag, return_values)` 复刻 `isValueConnected`/`funcPagDfs`：
  需要存在静态字段路径且从 Address 边的 dst（堆对象）能走到返回值；**保留 TS 的怪癖**——每个 target 只尝试第一个
  堆对象（`meetStaticField` 恒 false 导致 break），结果按 func id 记忆化。
- `graph/pta/pag_builder.rs`（第七片）：动态分派。`CalleeResolver` trait 注入候选方法解析
  （函数节点方法、new 值的类、类层级查找、invoke 签名、函数类型实参），`get_dynamic_callee` 复刻 TS 顺序：
  `PagFuncNode` → 函数方法；否则仅当 points-to 值是 `NewExpr`/`NewArrayExpr` 时，按类层级找同名方法 →
  invoke 签名兜底 → 函数类型实参兜底。`DynCallSiteInfo` + `add_dynamic_call_site` 把动态调用点挂到 base 值对应的
  **LocalVar 节点**的 `related_dyn_call_sites`（base 缺失时用外部作用域兜底值；base 是字段引用指针调用时跳过，
  与 TS 一致），并物化调用语句左值节点；未解析的 base 记入 `unresolved_dyn_bases`。
- `graph/pta/pag_builder.rs`（第八片）：动态调用边编排。`DynamicCallInput` + 三个注入接口
  （`DynamicCallSink` 负责 `add_call_edge`/`detect_reachable`，`StaticCalleeProvider` 提供 callee 信息，
  `PluginDispatch` 处理插件）复刻 `addDynamicCallEdge`：每个候选 callee 先加调用图边，**可达即整体返回**（TS 的 `return`），
  MethodLevel 只加 SDK 返回值 `Address` 边；否则插件优先（handled 即 `continue`），normal 路径选上下文 →
  `add_static_pag_call_edge`（参数/返回值）→ 非 SDK 时补 `this` 边（带外部作用域兜底）。
  `CalleeInfo` 增 `return_is_class_type` 供 MethodLevel 判定。
- `graph/pta/pag_builder.rs`（第九片）：unknown 调用点。`add_unknown_call_site(func_id, method_exists, base_by_call_site)`
  把 unknown 调用点挂到「以 callee 名命名的 local」节点（只标 LocalVar；方法缺失返回 `PagError::MissingMethod`；
  base 缺失或非 local 静默跳过，对齐 TS 的 `return`）；`add_to_func_handled_list_this_round` / `clear_func_handled_this_round`
  维护每轮已处理函数集合（对应 `funcHandledThisRound`）；`handle_unprocessed_call_sites(processed, base_of, real_this, handler)`
  复刻重分析循环：遍历本轮函数 → 过滤已处理动态调用点 → 取 base（`getRealThisLocal` 由调用方注入）→ 按 base 的每个 cid
  调用 `UnknownDynamicHandler`（`handle_unkown_dynamic_call` 本体留待下一步接入 callee 解析）。
- `graph/pta/pag_builder.rs`（第十片）：unknown 动态调用。`UnknownDynamicCallInput` + `UnknownCalleeResolver`
  （invoke 签名优先，没有则取函数类型实参）复刻 `handleUnkownDynamicCall`：每个 callee 先加动态调用图边，
  **不可达**才 `cloneCallSiteFromDyn`（由调用方以闭包注入）→ 选上下文 → `add_static_pag_call_edge`；
  可达的 callee 跳过静态边（与 TS 的 `if (!detectReachable)` 一致）。
- `graph/pta/pag_builder.rs`（第十一片）：单例函数与 arrow-function `this`。
  `build_func_pag_and_add_to_worklist` 增 `func_is_static` / `return_values`，命中单例判定时把 `CSFuncID.cid` 重置为
  `DUMMY_CID`（对齐 `buildFuncPagAndAddToWorklist`）；`real_this_local` 把名为 `this` 的占位 local 换成具体 local；
  `setup_arrow_function_this` 对名字含 `%AM` 的函数建 `ThisRef` 节点、把函数对象节点的 `thisPt` 指向它，并从外层
  `this` 节点连 `This` 边、把外层节点加入 `retrigger_nodes`；`find_this_node_for_method` 支持按上下文或取首个节点。
- `graph/pta/pag_builder.rs`（第十二片）：外部作用域与导出传播。`ExternalScopeValue`（local 的声明语句/this/类型标记、
  字段引用的 base 递归）与 `ExternalScopeResolver`（默认方法 → 导出兜底）复刻 `handleValueFromExternalScope` /
  `getSourceValueFromExternalScope`：无声明语句、非 `this`、有类型的 local 才解析；字段引用以字段为 origin 递归 base；
  `add_inter_func_edge` 对 local 目标记 `InterProceduralCopy` 边 + 导出映射，对字段目标只记 base 的导出使用，
  并把 src 所属函数以 `emptyContext(funcID)` 入队；`add_edges_from_inter_func_pag` 把所有上下文的导出节点连到目标节点并
  加入 `retrigger_nodes`；`add_updated_node`/`get_updated_nodes`/`reset_updated_nodes` 维护本轮 pts 增量。
- `graph/pta/pointer_analysis.rs`（求解骨架）：`PointerAnalysis` 持有 `DiffPtsData<PagNodeId, PtsData>` 与 worklist，
  复刻 `initWorklist`（addr 边播种、`globalThis` 自指、清空 addr 边、retrigger 先入队）/`solveWorklist`/`processNode`
  （顺序 this → copy → pt，与 TS 一致，保证 copy 传播时 diff 还在）/`handlePt`（flush 后回写节点 pts）/
  `propagate`（`calculateDiff` + 去重入队）/`addToReanalyze`；`PtsData` 实现 `PtsCollection` 以便复用 `DiffPtsData`。
  字段读写传播（第十三片）：`Pag::get_or_clone_pag_field_node` 对 NewExpr/globalThis 基对象按 `basePt` 克隆并缓存于
  `fieldNodes`，`handle_container_field_access` 按容器类名区分「元素访问」（Array 非属性名、Map/Set 的 `field`）与
  「属性访问」，元素访问走 `get_or_clone_pag_container_field_node`（`cid = CONTAINER_ELEMENT_CID`、字段名 `field`）；
  克隆节点不再写入 context map（`refresh = false`）。`PointerAnalysis::handle_load_write` 按
  `getNodesByBaseValue`（含导出映射合并）遍历字段节点，`handle_field_in_edges`/`handle_field_out_edges`
  为每个 points-to 克隆字段节点并连 `Copy` 边、重置源节点入队。
  动态调用重分析（第十四片）：`PointerAnalysis::on_the_fly_dynamic_call_solve(processor)` 复刻 `onTheFlyDynamicCallSolve`：
  本轮被更新（`updatedNodesThisRound`）的 LocalVar 节点按其 `related_dyn_call_sites`/`related_unknown_call_sites`
  对每个新 points-to 目标调用 `DynamicCallProcessor::process_dynamic_call`，结果节点重新入队；已处理动态调用点集合交给
  `handle_unprocessed_call_sites` 重分析；`handle_reachable` 与 `init_worklist` 的结果合并进 `changed`。
  `handle_pt` 现在记录真实增量到 `updated_nodes_this_round`（`calculate_diff` 语义）。
  插件层（第十五片）：`graph/pta/plugins.rs` 提供 `PluginManager` 注册/查找/分发、`PagPlugin` trait、
  `PluginContext`（由 `PagBuilder` 实现，插件不直接依赖 Scene/CallGraph）与 `ContainerPlugin`
  （`Array.push`/`Set.add` 用第 0 个实参、`Map.set` 用第 1 个实参、`Map.get` 用调用左值，边都连到
  `getOrClonePagContainerFieldNode` 的元素节点；基对象必须是容器节点）。`Foreach` 与
  `Foreach`（第十六片）：`ForeachInfo` 携带回调 func id、容器类名、回调形参与「首参是否 LexicalEnv」，
  插件选上下文（`PluginContext::select_context` → builder 的 `plugin_selector`）→ 取容器元素节点 → 连 `Copy` 到回调的
  元素形参（首参是闭包环境时用第二个）→ `enqueue_callee` 把回调加入 worklist。
  `SdkPlugin`（第十七片）：`can_handle` = SDK 且 `NotBuiltIn`；class 类型返回值按 `(callee, callee_cid)` 缓存伪 `NewExpr`
  并连 `Address` 到调用左值；`SdkParamBinding`（函数类型实参）建参数节点、标 `sdk_param` 并挂上动态调用点，
  再连 `Copy` 边。与 TS 一致，srcNodes 无条件返回（边可能已存在被去重）。
  `SdkReturnKind`（第十八片）：`Class`、`Array { collections_create }`（仅 `collections.Array.create` 建伪 `NewArrayExpr`，
  独立的缓存键）、`Union { class }`（取 union 中的 class 成员，与 class 共享缓存）、
  `Generic { make_observed, first_arg_is_class }`（仅 `makeObserved` 且首参为 class 时建伪 `NewExpr`）。
  `FunctionPlugin`（第十九片）：`can_handle` = `Function.call/apply/bind`；`FunctionInfo` 携带 callee 形参、实参（`CallArg`）、
  `thisArg`/是否 null、apply 的数组元素值、bind 的结果左值与 `bind_this_pt`。Call 走 offset=1 的参数边 + this 边；
  Apply 走预解析数组元素的 offset=0 参数边 + this 边；Bind 克隆函数节点（`getOrClonePagFuncNode`）、连 `Copy` 到结果左值、
  记录 `origin_call_site`/`args_offset=1`/`origin_cid`/`this_pt`。manager 顺序：Storage → Function → SDK → Container。
  `StoragePlugin`（第二十片）：`StorageType`（AppStorage/LocalStorage/SubscribedAbstractProperty）+ `StorageInfo`
  （api=setOrCreate/link/prop/set/get、属性名、存储对象/是否 class、base 及是否已 link）。属性节点按
  `(storage, property)` 共享、cid = -1、名字为 `AppStorage.<prop>`/`LocalStorage.<prop>`；
  setOrCreate 连 `Local2Property`，link 连双向 `Copy` 并写 `storage_link`，prop 单向 + `storage_link`，
  set 只对已 link 的 base 生效，get 从属性节点或实例 base 取。
  `TaskPoolPlugin` / `WorkerPlugin`（第二十一/二十二片）：`PluginCallee.namespace` 决定认领；
  taskpool 的 `constructor` 注册 `taskObj → taskFunc`，`execute/executeDelayed/executePeriodically/addTask`
  把函数实参连到 callee 的参数节点（标 `sdk_param` + 动态调用点）、其余实参复制到 callee 上下文，class 返回值建伪堆对象；
  worker 的 `constructor` 注册 `workerObj → onmessage func`，`postMessage/sendable` 按目标列表把 data 实参连到
  callee 的 data local 并入队。
  `PTAStat`/`PAGStat`（第二十三片）：`graph/pta/stat.rs` 复刻计数项与 `getStat` 文本格式（`LABEL_WIDTH = 55`、
  标题居中填充、`Infered Value unknown+different type` 的 `a+b` 形式）；内存占用在 Rust 侧无 `process.memoryUsage()`
  对应物，RSS/Heap 固定输出 `0.000 Mb`。`PointerAnalysis` 的 addr/copy/this/load/write/real* 计数已接入 stat，
  `iterations` 映射 `iterTimes`，`solve` 记录总耗时。
  入口装配（第二十四片）：`PagBuilder::build_for_entries(entries, stmts_for, queries, ctx, func_is_static, returns_for)`
  复刻 `buildForEntries`（每个 entry 用 `emptyContext` 入队）+ `handle_reachable`（清空每轮 handled 集合、逐个
  `build_pag_from_func_pag` 并记录）；`take_pag`/`export_variable_map_snapshot` 把构建结果交给 `PointerAnalysis`，
  端到端用例验证「new 语句 → 地址边 → 拷贝边 → 求解后 pts 一致」。
  IR 适配层（第二十五片）：`graph/pta/ir_adapter.rs` 把 `IrArena` 的 `ValueData` 映射为 `PagValue`/`PagNodeKind`
  （Local/Constant/InstanceField/StaticField/ArrayRef/NewExpr/NewArrayExpr/Parameter/This/ClosureField），
  并把 `Assign` 语句转成 `AssignStmtInfo` + `AssignStmtShape`；函数类型、字段名、集合类名通过闭包注入
  （`field_name`/`is_collection_class`/`class_name_of_type`），另提供 `container_class`、`call_arg`、`invoke_args`。
  `pointer_analysis_for_method`（第二十六片）：`graph/pta/glue.rs` 从 `Scene`（`ir_arena`/`cfgs`/`registry`）
  取方法的 CFG 语句与返回值/形参，用 `IrAdapter` 转成 `FuncStmt`，交给 `PagBuilder::build_for_entries`，
  再把 PAG 与导出映射交给 `PointerAnalysis` 求解；上下文选择按 `config.context_type` 构造 selector。
  端到端用例 `tests/pta_glue.rs`：真实 fixture `new Foo()` + 拷贝链，断言 `a`/`b` 的 pts 一致且非空。
  `pointer_analysis_for_whole_project`（第二十七片）：入口取 `cg.entries()`，为空时回退 `rta::pick_entries`；
  `ReachabilityContext`（ctx/queries/calls_for）让 `handle_reachable_with` 在降级每个函数后经
  `add_calls_edges_from_func_pag` 把 normal 调用点展开成静态调用边（参数/返回值），callee 的 `FuncPag` 随队列继续降级。
  `IrAdapter::assign_left` 单独取调用语句左值（`a = make()` 的右值是 invoke，不能走 `assign_stmt_info`）；
  `method_func_stmts` 对「右值为 invoke 的赋值」补发 `FuncStmt::Invoke`，否则调用点会被漏掉。
  端到端用例：`main()` 调 `make()`，`make` 返回 `new Foo()`，断言 `b` 的 pts 跨调用非空。
  首个端到端对拍（第二十八片）：`rust/scripts/gen-pta-solve-trace.mjs` 用 TS `PointerAnalysis`
  在 `tests/fixtures/pta/project/main.ts` 上录制「函数.局部 → pts 数量」到 `tests/fixtures/pta/solve_trace.json`；
  Rust `tests/pta_glue.rs::whole_project_matches_the_recorded_pts_counts` 用同一 fixture 跑 whole-project 入口，
  逐项比对 `main.a/main.b/make.%0` 的「非空」关系。入口 roots 取「无调用者且非 virtual/SDK 的节点 ∪ `%dflt` 方法 ∪
  `rta::pick_entries`」（TS 的 `setEntries` 也把所有无入边节点当入口）。
  多场景对拍（第二十九片）：trace 脚本支持多 fixture（`schema @2`，每项带 `parity`/`reason`），已录制
  `tests/fixtures/pta/project`、`tests/resources/pta/ExportNew`、`tests/resources/pta/Container`；
  Rust 侧对 `parity=true` 的 fixture 逐「函数.局部」断言 pts 非空。容器节点现在带 `ContainerNodeData`
  （`PagBuilder::set_container_classes` + `Pag::get_or_new_node_with`），容器元素克隆具备前提。
  实测缺口（已记录 `parity=false`）：`ExportNew` 的导出/全局传播（builder 尚未在 `build_func_pag` 调
  `handle_value_from_external_scope`）、`Container` 的数组元素流（本轮接上 `ContainerNodeData` 后
  `getArrayElement.%0` 仍为 0；本轮为字段/数组节点自身补上 `handle_field_in/out_edges`（字段节点拿到 pts 后可直接沿自己的
  Write/Load 边克隆传播，单测 `field_nodes_propagate_their_own_points_to_through_load_and_write_edges`），但容器 API
  （`push/add/set/get`）仍需要把 `PluginManager` 接进求解循环，`Container` 的端到端对拍因此暂列 `parity=false`）；自定义 fixture 的未调用
  `entry` 在 whole-project 下不可达（dummy-main 未移植）。
  未移植：LocalStorage 的 setOrCreate/link/prop 分支（TS 亦为 WIP）、Function.call/apply 的返回值、
  dummy-main 生成（当前用 `%dflt`/roots 充当入口）与动态分派接线。
- 未移植（PagBuilder 其余部分）：`cloneCallSiteFromDyn` 里调用点对象本身的克隆语义（当前由闭包提供）、
  `processExternalScopeValue` 的调用表达式 uses 展开（`ArkInstanceInvokeExpr.getUses()`）、`getExportVariableMap` 的反查侧
  使用点；这些的 trace 需要真实 IR 与调用图，会和 `PointerAnalysis` 一起录。
- `%AM*` 可达性诊断（第六十三片）：探针确认 `%AM*` 函数是**Direct 调用点**（CG 已解析出具体 callee，非 ptr invoke），
  但这些 callee 的 `body.locals` 有 5~10 个、PAG 节点数为 **0** —— 即 `add_static_pag_call_edge` 从未为它们建 FuncPag。
  说明调用者（`ClosureTest.%dflt.outerFunction1` 等模块级方法）未被降级，或其 FuncPag 里没有该调用点。
  下一轮：打印 entries 列表与 `add_static_pag_call_edge` 的入参（callee sig id / has_cfg），确认是入口遗漏还是
  `build_invoke_expr_in_stmt` 未记录这些 stmt。
- 函数指针分派接线（第六十二片）：新增 `FunctionNodeResolver`（从 `PagNodeData::Func.method_sig_id` 解析 callee）、
  `GlueCalleeProvider`、`run_pointer_invoke_dispatch`（扫描 CFG 的 `Invoke` 与「右值为 PtrInvokeExpr 的 Assign」，
  以 ptr 局部的 pts 目标为 base 调用 `add_dynamic_call_edge` 并触发 reachability）；同时把函数类型局部的
  `method_sig_id` 写入 `FuncNodeData`（`build_function_method_ids`）。实测 closure+FunctionType 的 0 项**仍为 190**，
  说明 `%AM*` 并不是通过 `PtrInvokeExpr` 被调用（或 ptr 局部的 pts 为空）。下一步用探针列出 closure fixture 里
  调用 `%AM*` 的 CG call site 的 kind/callee 与对应 IR 语句形状，再决定分派入口。
- 虚调用点回退（第六十一片）：`CallGraphQueries::resolved_callees` 从调用图取同语句上的**具体 callee**；当调用点的 callee 是
  virtual（负 id、`calls_for` 返回 None）时，回退到这些具体目标逐一下降级。closure+FunctionType 合计 0 项从 246 降到 190，
  剩余主要是 `%AM*` 函数本身不可达（函数指针调用需要 pts 驱动的动态分派，`DynamicCallProcessor` 尚未接入 whole-project）。
- 闭包捕获边（第六十片）：`ReachabilityContext.closures` + `build_closure_lookup` 从 IR（`ClosureFieldRef` 的 base 局部类型
  `LexicalEnv.closures`）解析捕获变量；`add_closure_edges` 在降级函数后把捕获值在**所有 cid** 的节点连到闭包字段的 dst 并入 retrigger。
  实测 closure fixture 的缺口从「全部 0」变为 162 项仍为 0（说明捕获边只覆盖了部分场景，剩余多为嵌套闭包/多层捕获与函数指针调用）。
  `parity=true` 仍维持 6 个 fixture；closure 作为下一阶段 oracle 留在 trace 中（`parity=false`）。
- 全量 fixture 对拍盘点（第五十九片）：trace 扩展到 11 个 fixture（新增 AVMetadataLiteral/ArrayFieldOut/closure/Foreach/FunctionType），
  对拍测试改为**收集全部失败**再断言（一次运行给出完整缺口清单）。当前 `parity=true` 仍为已验证的 6 个
  （project/array/nested/nested2/ExportNew/Container）；其余 5 个共 196 个「函数.局部」为 0，按主题分类：
  closure（闭包捕获/嵌套函数 100+ 项）、FunctionType（ptr invoke 的 call/apply/bind 参数）、Foreach（回调元素）、
  ArrayFieldOut（`clone`/`map` 字段输出）、AVMetadataLiteral（元数据字面量）。这些将作为后续逐项攻克的 oracle。
- 容器 Map 打通（第五十八片）：根因是**重建求解器后只播种了 pts 但没有把节点入队**——`seed_from_existing_pts` 现在对播种成功的
  节点 push 到 worklist，二次求解才会真正沿新增插件边传播。修后 `Container.test.v` 非空，`Container` 转为 `parity=true`；
  6 个 fixture（project/array/nested/nested2/ExportNew/Container）全部通过。注意：pts 数量上是过近似（v 有 8 个目标 vs TS 2 个），
  对拍目前只断言「非空关系」。
- 诊断修正（第五十七片）：复核发现第五十六片的 `MapSet` 日志实际来自 **ArrayPush 分支**（两分支代码形状相同，patch 命中了前者），
  所以「MapSet 在 46/89/43/37/40/67 上执行」是误读。事实是：元素 117（base 67，Set）与 118（base 76，Map）都已被创建，
  说明 SetAdd/MapSet 确实各自跑过一次；但 117/118 都没有 incoming/outgoing `Copy` 边，`v`（119）为空。
  下一步：在 `MapSet`/`MapGet` 分支用**唯一标签**打印（含 `args.len()`、`arg`/`left` 的 value id 与节点 id、`add_edge` 返回值），
  并在 glue 侧打印 pending 的 `(value_id, cid)`，确定是「插件未被调用」还是「add_edge 落到别的节点」。
- Map 基点多目标诊断（第五十六片）：插件日志显示 `MapSet` 实际在多组 base_pt 上执行（46/89/43/37/40/67），
  **唯独没有 76**（`map` 节点的 pts 目标）；说明 `map` 的 base 节点在被插件遍历时 pts 已不是 `[76]`（或 76 在另一 cid 的节点上）。
  `Container.test.v` 因此仍为 0。下一步：在 pending 处理时按 `(base value id, cid)` 精确取节点并打印该节点的 pts 历史，
  确认 76 属于哪个节点、为何未被选中。
- 参数位次与求解器重播种（第五十五片）：`calls_for` 的实参改为**保位**（不可转换的表达式用 `is_expression` 占位），
  修复 `map.set(ele.getBase(), ele)` 因过滤实参导致 `args[1]` 错位（MapSet 拿不到值实参）；重建求解器时用
  `seed_from_existing_pts` 从节点已有 pts 重新播种（此前重建后 addr 边已被消费，导致二次求解是空跑）。
  `Container.test.v` 仍为 0，下一步打印插件处理后的 `element`/`v` 节点与边，确认是边缺失还是 pts 未传播。
- 插件按全部 cid 处理（第五十四片）：pending 插件调用改为遍历 base 值的**所有** cid 节点（与 TS `getNodesByValue(base)`
  后逐节点取 pts 一致），不再只取 `caller_cid` 对应的节点。probe 显示 `MapTest` 的 `map` 节点在 cid 12、pts `[76]`，
  而元素节点（base 184/197）pts 为空、`v` 为空——说明 MapSet/MapGet 的 pending 记录用的 base 与 `map` 的实际 pts 目标
  不是同一批节点，需要回看 pending 的 `base` 值来源（`instance_base` 取的是 Invoke 的 base，可能与数据流里的 `map` 不同）。
- 容器元素缓存（第五十三片）：`Pag::container_elements` 以 `(base_pt, class_name)` 缓存元素节点（不再依赖
  `ContainerNodeData.element_node`，因为 base 节点可能没有该数据，导致 MapSet/MapGet 各建一个互不相连的元素节点）。
  probe 显示 MapSet 元素 126 / MapGet 元素 127 → 修复后应共享；`test.v` 仍为 0，下一步打印重建求解后的
  `element`/`left` 节点 pts 与 cid，确认是「pts 未播种」还是「cid 不一致」。
- Map 容器诊断（第五十二片）：`ContainerPlugin.process_call_site` 的基节点检查从「必须有 Container 数据」放宽为「任意 HeapObj」；
  probe 确认 pending 收集正确（`[ArrayPush, SetAdd, MapSet, MapGet]`，处理后第二轮为空），但 `Map.get` 的 `v` 仍为 0，
  说明插件在 MapSet/MapGet 分支没有产生有效边（或元素节点未拿到 `ele` 的 pts）。下一步在插件分支打印
  `element` 节点 id、`ctx.add_edge` 返回值与 `ele` 节点 pts。
- 实例调用的 this 边（第五十一片）：`StaticCallSite` 增 `this_ref`，`add_static_pag_call_edge` 对带实例 base 的调用补
  `base → ThisRef(callee)` 的 `This` 边（此前只有动态调用路径加 this 边，静态/实例调用下 callee 的 `this` 没有 pts）。
  修后 `Container.getArrayElement` 的 `this` 与 `%0/%1/%2` 都有 pts（`this` 从 0 → 1，`%0` 从 0 → 5）；
  `Container` 对拍只剩 `MapTest.test.v`（`map.get`）为 0，`getArrayElement` 相关项已通过。
- 导出传播打通（第五十片）：`build_local_aliases` 改为扫描导入文件**方法语句里的操作数**（Assign/Return/Throw/If/Invoke），
  按名字把实际使用的 local（如 test1 里 id 126 的 `et`）映射到导出文件的 `p`，而不是只扫 `body.get_locals()`（那里没有 `et`）。
  修复后 `ExportNew` 的 `test1.lo` 通过，`ExportNew` 转为 `parity=true`；`Container` 仍失败（`getArrayElement.%0`），保持 `parity=false`。
- 别名合并修正（第四十九片）：`apply_alias_groups` 改用 `Pag::nodes_by_value_id` 按 value id 查节点（原按 `PagValue` 精确匹配，
  name 不一致导致查不到），并补单测 `alias_groups_share_points_to_across_contexts`（跨 cid 的 pts 合并生效）。
  `ExportNew.test1.lo` 仍为 0，说明 `lo = et` 的降级/别名作用点仍未覆盖，留待下一轮用 `test1` 的 FuncPag 边打印定位。
- 跨 cid 别名合并（第四十八片）：`PointerAnalysis.alias_groups` + `apply_alias_groups` 在每轮 worklist 后把同一导出 local
  组（目标 `p` 与导入 `et`/`et2` 的 value id）在各 cid 节点上的 pts 取并集并回灌，`solve_with_retrigger` 循环到稳定。
  `ExportNew` 的 `test1.lo` 仍为 0，说明 `lo` 侧没有可传播的节点（或 `lo = et` 未被降级/别名未作用到该 stmt），
  下一轮直接打印 `test1` 的 FuncPag/边与 `lo` 节点确认。
- 别名命中诊断（第四十七片）：probe 显示 aliases 为 `{103: 87, 107: 96}`，`p`（id 87）在 3 个上下文里共有 9 个 pts 目标，
  但 `test1.lo` 仍为 0。根因是**上下文不一致**：别名把 `et` 改写成 `p`，`lo = p` 在 test1 的 cid 下新建了一个「空的 p 节点」，
  与 `%dflt` 里已有 pts 的 p 节点（另一个 cid）不是同一个节点；inter-func 边按单一 cid 连接不足以覆盖所有 cid。
  结论：导出传播应按「每个 cid」执行（对 `p` 的每个 cid 节点、对目标函数出现的每个 cid 各连一次），或直接在 solver 里
  对同名导出 local 做跨 cid 的 pts 合并。
- 导入 local 别名（第四十六片）：`IrAdapter.local_aliases` 把导入 local（如 `et`）直接映射到导出文件的 `p`（value id），
  使 `lo = et` 在 IR 适配层就变成 `lo = p`，绕过 inter-func 边的时序问题；`build_local_aliases` 按文件 import_infos →
  目标文件 `%dflt` 的 default local 构建映射。`test1.lo` 仍为 0，说明别名未生效或 `p` 节点 pts 未播种，下一步打印
  `aliases` 与 `p` 节点的 pts 定位。
- 导出链路定位（第四十五片）：诊断确认 `export_source` 已能解析 `et → p (value 87)`（`imp.ts` 的 `et`、`exp.ts` 的 `%dflt.p`），
  且 `inter_func_pag` 的边在 post-pass 后已落地；`test1.lo` 仍为 0。当前判断：`p` 的节点在 `%dflt` 降级前不存在，
  `add_edges_from_inter_func_pag` 首次调用时取不到 src 节点；已把该调用移到 `handle_reachable_with` 之后（仍不够）。
  下一轮改为「按函数分阶段」：先降级所有 `inter_func_pag` 的 src 函数，再统一补一次边，并在补边后立即再跑一轮
  `handle_reachable_with`（让新边对应的节点可被后续 solve 看到）。
- 导入 local 探测（第四十四片）：用临时 probe 测试确认 `imp.ts` 的 `import et from "./exp"` 中
  `get_origin_name()` 返回 **"et"**（不是 "p"），目标文件 `exp.ts` 的 `%dflt` locals 为 `[this, p, %0]`；已补
  `single_default_local`（`%dflt` 中唯一非 `this`/非 `%` 的 local）作为 default import 的兜底，并在 post-pass 后对所有
  `inter_func_pag` 调用 `add_edges_from_inter_func_pag`（此前从未调用，inter-func 边不会落地）。`test1.lo` 仍为 0，
  说明 `handle_value_from_external_scope` 在 post-pass 中未真正产生边，下一步直接在 `export_source` 入口打印
  （file/name/import_from/解析结果）定位。
- 路径式导出解析（第四十三片）：不依赖 `lazy_export_info`，改为由 `import_from`（`./exp`）拼候选路径（`/exp.ts`、`/exp.ets`、
  `/exp/index.ts`）在 `scene.get_files()` 中匹配目标文件，再按 `import.get_origin_name()` / `export_infos` 的 default/clause
  取本地名，回落到 `%dflt` 同名 local。实测 `ExportNew` 的 `test1.lo` 仍为 0：说明 `et` 这个导入 local 在 Rust IR 里没有走到
  post-pass（可能 `declaring_stmt` 非空或 working list 时序问题），下一轮需在 post-pass 内打印「每个候选 local 的
  declaring_stmt 与解析结果」定位，再决定是补 IR 侧的 import local 标记还是调整 post-pass 触发条件。
- 导出解析接入（第四十二片）：`glue.rs` 新增 `GlueExternalResolver`（`default_method_source` 走同文件 `%dflt` 同名 local，
  `export_source` 走 `ImportInfo.lazy_export_info` → `ExportRef::Local` → 导出文件 `%dflt`），并在 whole-project
  构建后对所有方法的「无声明语句 local」调用 `handle_value_from_external_scope`。实测 Rust 的 `ImportInfo.lazy_export_info`
  为 `None`（builder 未做 lazy 解析），所以导出分支目前是空转；下一轮改为按 `import_from` 路径自行定位导出文件，再从
  `export_infos` 的 default/clause 取 `ExportRef::Local` 名称。
- 导出场景诊断（第四十一片）：把 `ExportNew` 临时纳入对拍后，`%dflt.p` 已通过（模块级 `let p = new ExpTest()` 的 pts 正常），
  失败点是 `test1.lo`——`imp.ts` 里 `import { ExpTest }` 之后的跨文件导入局部没有接上。对拍恢复为只覆盖
  `tests/fixtures/pta/*`；下一轮接 `handle_value_from_external_scope` 的导出/导入解析（default method source + export source）。
- base 键归一化（第四十片）：`get_nodes_by_base_value_of` 现在对**任何**带 `value_id` 的值都归一化为
  `Local{value_id, ""}` 键，使「字段值作为数组 base」的 ArrayRef 也能被字段节点找到；`fieldnested` 仍为 0（已从对拍列表移除，
  fixture 保留供后续调试），四个 `parity=true` fixture 全部通过。
- 字段克隆播种实验（第三十九片）：试过在克隆字段时用 `address_in` 源与字段自身 pts 播种克隆，`fieldnested`
  （`Box.arr: Foo[][]` 的 `box.arr[0][0]`）仍为 0，已回退（不改动既有语义）。当前判断：缺口在**链式字段数组访问的
  中间节点**（`box.arr[0]` 的 ArrayRef 以字段值为 base，其 base 映射与字段 pts 的同步时机不匹配），需要针对
  「字段值作为数组 base」单独建模，而不是在克隆处打补丁。
- 内层数组诊断（第三十八片）：新增 `tests/fixtures/pta/nested2`（命名内层 `let inner: Foo[] = [new Foo()]; let outer: Foo[][] = [inner]; outer[0][0]`）
  纳入 `parity=true` 并通过，说明「内层数组写边 + 二维链」在局部变量场景是通的；`fieldnested`（字段持有 `Foo[][]`）仍为 0，
  证明缺口在「字段初始化器里的数组字面量」：`%instInit` 里 `this.arr = [[new Foo()]]` 走 Address 边，字段克隆没有 Write 源，
  只把 `address_in` 也当写入源仍不生效（已回退），需要按 Address 边的 src 给克隆节点播种 pts 的正确时机。
- 同字段 pts 同步（第三十七片）：`Pag::fields_by_key` 记录每个字段签名的所有抽象节点，`handle_load_write` 处理字段节点时把
  本轮 pts 增量同步给同字段的其它节点（不合并节点，保留各自的 base 关联）。`tests/fixtures/pta/array`、`nested` 保持通过；
  字段+二维数组组合 `fieldnested`（`Box.arr: Foo[][] = [[new Foo()]]` 的 `box.arr[0][0]`）仍为 0，说明同步到读侧节点后
  还需元素写入侧（内层写边）配合，留待下一轮。
- 字段归一化尝试（第三十六片）：试过「按 `field_key` 建全局抽象字段节点」并让所有 base 复用，结果把此前通过的
  `tests/fixtures/pta/array`（字段+数组 `box.arr[0]`）打回 0——不同 base 的字段节点合并后 `context_base_to_id` 只登记到
  一个 base，元素克隆拿不到对应的 points-to 目标。该方案已回退。结论：不能靠合并抽象节点，需要在**保持 base 关联**的
  前提下，把读侧字段值重定向到写侧同签名节点（即 TS 的 `getRealInstanceRef` 语义），或为每个 `(field_key, base_value_id)`
  建立规范键并让写/读两侧都落到同一键。
- 字段克隆共享（第三十五片）：`Pag::field_clones` 以 `(field_key, basePt)` 为键共享字段克隆，使同一字段在不同访问点上
  复用同一克隆节点；但 `box.arr[0][0]` 仍为 0——读侧抽象字段节点（`box.arr`）自身没有 pts（写侧是 `this.arr` 节点），
  克隆共享无法弥补「读侧节点为空」。下一步需要 `getRealInstanceRef` 级别的归一化：把读侧字段值重定向到声明类的
  `this` 字段节点（或按字段签名建立全局抽象字段节点），再按 `basePt` 克隆。
- 字段链诊断（第三十四片）：新增 `tests/fixtures/pta/nested`（局部二维 `[[new Foo()]]` → `nested[0]` → `inner[0]`）纳入
  `parity=true` 并通过（`inner`/`a` 均非空）；把同一模式换成字段链 `box.arr[0][0]`（`Box.arr: Foo[][] = [[new Foo()]]`）
  后 `main.a` 为 0——字段写在 `%instInit` 里以 `this.arr` 为 base，读在 `main` 里以 `box.arr` 为 base，两个抽象字段节点
  不同，按 `basePt` 克隆时无法共享，需要在字段节点上用字段签名归一化 base（TS 的 `getRealInstanceRef`/`getRealThisLocal`）。
- 容器元素节点泛化（第三十三片）：`get_or_clone_pag_container_field_node` 不再要求 base 节点带 `Container` 数据，
  只要 base 是 points-to 的 `HeapObj` 就允许按 className 克隆元素节点（二维链第二层不会被拒）；`Container` 的
  `getArrayElement.%0` 仍为 0，说明剩余断点在元素写入侧（`[[ele2]]` 的内层写边）而不是元素克隆侧。
- 入口覆盖修复（第三十二片）：`pointer_analysis_for_whole_project` 的入口改为「`cg.entries()` ∪ 无可见调用者的节点 ∪
  所有 `%dflt*` ∪ `rta::pick_entries`」（此前 `cg.entries()` 非空时会丢掉其它根）；对没有 CFG 的模块级方法，`stmts_for`
  用调用图里的调用点合成 `FuncStmt::Invoke`。修复后 `tests/fixtures/pta/array` 的 `nested()`（二维数组 `[[new Foo()]]`、
  `nestedArr[0][0]`）纳入 `parity=true` 并通过；`Container` 的 `getArrayElement` 现在**可达**（`node_exists=true`），
  但 `%0` 仍为 0——剩余断点在「元素节点作为容器再取元素」：克隆出的元素节点是 `Plain`，`get_or_clone_pag_container_field_node`
  只接受 `Container` 数据，二维链在第二层停下。
- 嵌套/模块级入口诊断（第三十一片）：新增 `tests/fixtures/pta/array`（单层数组、字段+数组、`getFirst` 参数传递）并纳入
  `parity=true`，TS↔Rust pts 全部对上；`nested()`（仅被模块级 `%dflt` 调用）在 Rust 侧不可达——调用者是
  `%dflt.[static]%dflt`（sig 1357），说明入口集合只覆盖了 `%dflt` 的一个变体。这是 dummy-main/roots 缺口，不是容器链路缺口。
  solver 侧新增单测 `container_element_write_and_read_flow_through_cloned_element_nodes`，证明「地址边 → 元素写 → 元素读」
  在 PAG 层是通的。
- `PendingPluginCall`（第三十片）：容器 API 调用在可达性阶段收集为待处理项，首轮求解后按 base 的 points-to 目标调用
  `ContainerPlugin`，有处理则重建求解器迭代（最多 8 轮）；unknown 调用点也纳入调用边降级，`instance_base` 支持 invoke 语句。
- CLI `pta` 子命令（第七十片）：`arkanalyzer-cli` 新增 `pta` 子命令（`--method/-m` 可选，缺省 whole-project；`--k`、`--context`、
  `--output-directory`、`--output`、`--format json|text`），输出 `mode/nodes/edges/stats(mode/processed…)/locals(func→local→pts)`。
  实测：`pta <fixture> -m entry -f text` → `entry: a→1, %0→1, b→1`；whole-project JSON 正常。
- FunctionType 上游确认（第六十九片）：探针显示 `Function.call/apply/bind` 的调用点存在且 stmt 在其 caller（`%dflt.ptrInvoke1Call`）
  的 CFG 中，但 `%dflt`（sig 1357）的 **CG 调用点数为 0**——模块级调用链在 CG 里完全缺失，导致 `ptrInvoke1Call` 自身不可达。
  这确认 closure/FunctionType 的 60 项根因在上游 CG/IR（模块级调用），不在 PTA 侧。
  另注：探针用 `PagValue::Local{name:""}` 精确匹配会漏掉命名节点，后续诊断应使用 `Pag::nodes_by_value_id`。
- 回调 cid 对齐 + Function.call/apply/bind 分派（第六十八片）：Foreach 回调参数优先复用「已有节点的 cid」，避免同一 ParameterRef
  在多个 cid 下分裂；修后 **Foreach / ArrayFieldOut / AVMetadataLiteral 三个 fixture 全部转为 parity=true**（累计 9 个）。
  另在 ptr 分派中新增 `Function.call/apply/bind` 分支（按 base pts 的 PagFuncNode 解析真实 callee，call 用 offset=1、apply 用 0、
  bind 克隆函数节点并记 args_offset=1）。实测 closure+FunctionType 仍从 190 降到 **60**（cid 对齐带来的收益），但
  `Function.call/apply` 分支未带来额外下降（疑似调用点不可达或函数节点无 pts），留待下一轮诊断。
- Foreach 容器类名解析修正（第六十七片）：`build_foreach_info` 的容器类名原用 `split_whitespace().last()`，遇到
  `Array.forEach(T, number, T[])` 这类带空格泛型会取到 `T[])`，导致插件提前返回；改为取 `": "` 之后、按 `.`/空格/`(` 切分的首段。
  插件日志确认三条 Foreach 都已执行（Array/Set/Map，`added=true`），但插件用 `callee_cid=0` 建参数节点，而回调方法
  另一条路径在 cid 4 建了同名参数节点，**同一 ParameterRef 出现两个 cid 节点**，pts 落在 cid 0 而 `value` 的 copy 边在 cid 4，
  导致 6 项仍为 0。下一步：回调分派时优先复用「回调已存在的 cid」（或把 `enqueue_callee` 的 cid 与现有节点对齐）。
- Foreach 接线（第六十六片）：`StaticCallSite.foreach` + `build_foreach_info`（回调 func id 来自 `Function/Closure` 类型、
  容器类名来自 callee 签名、回调形参、首参是否 `LexicalEnv`）+ 插件调用时透传；并在插件处理（`handled`）后也执行
  `handle_reachable_with`（此前只有 ptr 分派会触发，插件 `enqueue_callee` 的回调从未降级）。Foreach fixture 的 0 项
  从 **20 降到 6**，剩余 6 项集中在回调自身的 `value`/`temp`（`%AM0$arrayForeach` 2+2、`%AM1$setForeach` 1+1、`%AM2$mapForeach` 1）。
- closure 根因确认（第六十五片）：把「所有有 CFG 的方法」加入入口后 closure+FunctionType 仍为 190 项，说明不是入口问题。
  关键证据：`%AM1$outerFunction1`（sig 1428）有 CFG 与 locals，其调用者是 `ClosureTest.%dflt.outerFunction1`（cfg 30，含调用 stmt 212），
  但该「外层函数」在 CG 中没有被模块级 `%dflt` 调用的调用点，且 `%dflt` 的 CFG 只有 2 条语句——**模块级调用没进 IR/CFG**，
  `%AM0`（sig 1376）也没有 body。结论：closure/FunctionType 的缺口主要来自**上游 IR/CG（模块级语句与部分 `%AM*` body）**，
  不是 PTA 侧可达性或传播问题。该实验（全 CFG 入口）已回退，不引入过近似。
- PTA 现状快照（第六十四片，截至本轮）：
  - **已移植**：SparseBitVector / PtsSet / PtsBV / DiffPtsData / Context+ContextSelector / PAG（节点、边、字段克隆、容器元素）/
    PagBuilder（语句判定、参数返回边、静态与动态调用、插件、外部作用域/导出、别名、闭包捕获、单例、this 边）/
    PointerAnalysis（worklist、load-write、动态重分析、别名组、重播种）/ 插件（Storage/TaskPool/Worker/Function/SDK/Container）/
    PTAStat·PAGStat / IrAdapter / `pointer_analysis_for_method` 与 `_for_whole_project`。
  - **对拍通过（6 个 fixture，parity=true）**：`tests/fixtures/pta/{project,array,nested,nested2}`、`tests/resources/pta/{ExportNew,Container}`。
  - **仍失败（parity=false，共 190 项「函数.局部」）**：closure（多数 `%AM*`，已确认是 Direct 调用点但 callee FuncPag 未被构建）、
    FunctionType（ptr invoke 的 call/apply/bind）、Foreach（回调元素）、ArrayFieldOut（`clone`/`map`）、AVMetadataLiteral。
  - **已确认的上游疑点**：`%AM*` callee 的 `body.locals` 存在、CFG 也存在（部分），但 PAG 节点为 0，且不在 entries 中；
    下一步需确认「调用者的 call site stmt 是否在其 CFG 中」以及 CG 是否把 `%AM*` 记为 caller 的调用点。
- 后续顺序：`pointerAnalysisForWholeProject`（dummy main + 动态分派接线）→ 端到端 trace 与 `tests/unit/pta/*`
  （DataDS/closure/container/Export/FunctionBuiltin/ArrayFieldOut/AVMetadataLiteral）对拍。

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
