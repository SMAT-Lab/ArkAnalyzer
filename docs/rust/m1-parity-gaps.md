# M1 剩余差距清单

> 对照命令：`rust/scripts/compare-ts-ir.sh <project> 1`

## 当前结果

口径统一为 `tests/resources` 下 **44 个资源目录**（含 callgraph/pta/viewtree/reachingDef 等子系统语料）。

2026-12-14 实测：**31/44 逐字节一致，13 个仍有 diff**；与上一轮相比 6 个资源的 diff 行数下降（无新增差异）。

| 资源 | 增/删行（两轮前 → 当前） | 资源 | 增/删行（两轮前 → 当前） |
|---|---|---|---|
| `Sdk` | 302 → **269** | `callgraph` | 207/177 → **167/137** |
| `pta` | 157/153 → **119/115** | `viewtree` | 178/136 → **164/122** |
| `cfg` | 5/5 | `inference` | `inferType` 94/90 → **87/83** |
| `save` | 35/32 → **28/25** | `model` | 50/96 → **45/91** |
| `type` | 97/87 | `arkIRTransformer` | 61/62 → **40/41** |
| `exports` | 21/16 | `classTransformer` | 11/9（TS 缺陷，不复刻） |

补充（2026-12-14 第二批）：

- 推断末尾增加一轮「二次字段解析 → 赋值类型传播 → 三次字段解析 → cast / 条件表达式」，
  让 `for...of` 解构出来的 `name`/`age` 等局部变量先拿到字段类型，再解析 `name.length` 这类二次访问；
- `keyof` 与 `instanceof` 的操作数若是未解析引用，打印时按同名正式类补全声明文件（`keyof @file: User` / `instanceof @built-in/...: TypeError`）；
- 条件表达式推断只跑在传播之后，避免第一次把 `!= 0` 改写成 `!= undefined` 后无法再纠正；
- 构建期 `conditionToValueAndStmts` 与 TS 对齐：**始终**用数字 0 作为操作数（原实现按类型选了 `false`/`undefined`），
  `if` 的类型相关改写完全交给推断，`viewtree` 因此一次减少 26 行差异。

工具链：OpenHarmony 6.0 Release `ohos-typescript-4.9.5-r4`（仓库 `script/npmInstall.js` 安装的 tarball 版本）。

> 历史：曾因 `build_parameters` 跳过 `##storage` 形参，导致 4 个 ArkUI 资源（`scene`、`moduleMainEntry`、`dummyMain`、`typeInference`）出现 `constructor()` 与 `constructor(##storage?: LocalStorage)` 的差异，基线一度为 21/36。parser 早已按 `ohos-typescript` 规则合成 struct 虚拟构造函数，去掉该跳过逻辑后恢复 25/36。

## 已对齐

- 文件级 `export *` re-export 不再输出，`circularImport` IR 已一致
- 导入 class 字段类型（`Class2` / `Z`）可从全局 class 表解析
- `@Extend` / `@AnimatableExtend` 方法返回类型对齐为 `void`
- union 类型（如 `number | bigint`）的 SDK 方法解析
- `new` 表达式 declaring file / SDK constructor
- `constructor(public x: ...)` 参数属性字段
- struct 合成构造函数的 `##storage` 参数过滤
- static invoke 的项目内方法回退

## 待对齐

| 类别 | 典型资源 | 现象 |
|---|---|---|
| 类表达式解析 | `anonymous`、`validator` | 已生成 `%AC*` 类、保留字段初始化并对齐类值赋值；`new myClass()` 构造/方法签名仍为 `%unk` |
| 类型字面量 | `genericTypeLiteral`、`typeInference` | `typeliteral %AC*` 缺失或顺序不同 |
| struct 合成构造 | `inferType`、`typeInference` | 合成构造参数类型/typeliteral 与 TS 不同 |
| SDK 方法/字段 | `type`、`model`、`Promise`、`Sdk` | 静态字段/数组下标已对齐；`console.log` 等无签名调用仍输出 `<>` |
| 函数类型字段 | `save`、`cfg` | `growOld` 已降为 `ptrinvoke`；静态方法/类表达式构造仍可能 `%unk` |
| 静态方法 | `save` | `Person.wooooof()` 已变为 `staticinvoke`，但签名仍可能为 `%unk` |
| 回调参数推导 | `exports` | `Array.map(x => ...)` 的 `x` 未从元素类型推导 |
| 组件/表达式 | `scene`、`moduleMainEntry`、`condExprTempBranch` | 组件字段/调用解析与 TS 不同 |
| import/导出顺序 | `dependency`、`reverseTopo` | `circularImport` 已对齐；导入类 `new` 已能解析，构造调用签名仍有 `%unk` |
| JSON 输出 | 全部 | 字段、顺序、SDK 引用尚未与 TS golden 对齐 |

## 剩余 diff 的根因分类（2026-12-14）

| 类别 | 典型资源 | 根因 |
|---|---|---|
| SDK 泛型成员解析 | `cfg`、`reachingDef`、`type`、`save` | `iterator.next()`、`IteratorResult.value/done`、`String.length` 等在 SDK 泛型/联合类型上解析失败，回退 `%unk`；进而 for-of 的 `<yield>` 类型、闭包参数类型、cast 目标类型都留空 |
| 联合成员选择 | `reachingDef`、`model` | 联合类型上同名字段（`done` 同时存在于 `IteratorYieldResult` / `IteratorReturnResult`）的成员选择顺序与 TS 不一致 |
| 类型字面量打印 | `reachingDef`、`type` | `keyof User` 打印为 `keyof @file: User` 的限定形式差异 |
| TS 自身缺陷（不复刻） | `classTransformer` | TS 把 `new BusCreator()` 的构造调用打印成 `create()`、`create(): void` 丢失返回类型、漏掉源文件里的 `export {BusCreatorVar}`；Rust 侧保持正确语义 |
| JSON / 输出顺序 | `save`、`exports` | 字段与顺序尚未与 TS golden 对齐 |

> 结论：`classTransformer` 的差异属于 TS 侧缺陷，不应作为 parity 目标；`cfg` / `reachingDef` 收口的关键是把 SDK 泛型/iterator 成员解析补齐。

## 优先顺序

1. 解析器：类表达式、类型字面量节点
2. 构建器：函数值字段、静态方法、struct 合成构造
3. 推理器：SDK 方法/字段、回调参数、union/交叉类型
4. 输出：JSON golden、type literal 顺序
5. 错误模型：parser diagnostics 聚合到 `Scene` 构建错误（已完成）

## 当前验证

```bash
cargo xtask check-all
```

Rust 测试通过；TS/Rust IR 仍有上表差异，M1 exit gate 尚未满足。

## 剩余差异规模（2026-12-10，OpenHarmony ohos-typescript 工具链）

```text
983   cfg
606   Sdk
253   model
210   inferType
188   type
131   arkIRTransformer
77    save
37    exports
20    classTransformer
```

> 2026-12-10 更新：赋值目标参与推理（静态字段提升）+ 命名空间作用域类型解析后，`Sdk` 从 2664 行降到 882 行。`Sdk` 剩余差异主要是四类：`constructor(): unknown` 多余构造器、函数类型别名打印（`%dflt.[static]%dflt()#PropertyDecorator`）、泛型实参缺失（`AsyncCallback<void,void>` / `TransitionEffect<...>`）、元组数组类型（`[ResourceColor, number][]`）。

`sdkGlobalProbe` 剩余一处（2 行）：

```text
- pr = @built-in/lib.es5.d.ts: Intl.[static]PluralRules
+ pr = @built-in/lib.es2018.intl.d.ts: Intl.[static]PluralRules
```

`Intl` 在 `lib.es5` / `lib.es2018.intl` / `lib.es2020.intl` 等多文件重复声明，TS 合并为以首个声明为锚的单一命名空间，而 Rust 目前按文件各自建命名空间，导致成员字段的声明文件不同。尝试过按名字合并 SDK 命名空间，但会让 `formatToParts`、`ResolvedNumberFormatOptions` 的声明文件反而从 es2018/es2020 塌缩到 es5（TS 对合并接口的成员仍按声明文件归属），净差异未减少，已回退。

## 剩余差异的性质归类（2026-12-11）

| 资源 | 行数 | 性质 |
|---|---|---|
| `cfg` | 983 | **897 行集中在单个文件** `tryCatchFinally/TryFinallySample.ts.ir`：try/finally 的 return 值处理不同——TS 在 finally 之后直接 `return r`，Rust 先快照到临时量 `%1 = r` 再返回，导致块划分与 label 编号整体偏移；其余 cfg 文件差异仅 0–43 行 |
| `Sdk` | 606 | SDK 声明建模粒度（接口合并、重载、可选参数、命名空间成员） |
| `model` | 253 | 接口/类合并、继承成员索引、访问器 |
| `inferType` | 210 | 类型推理链（别名对齐、泛型实参演进） |
| `type` | 188 | 交叉/联合成员顺序（依赖 typeID 分配顺序）、模板字符串 `toString` 的解析差异 |
| `arkIRTransformer` | 131 | 闭包/箭头函数、CFG 边界语句 |
| `save` | 77 | `IteratorResult` 变体选择、`RegExpMatchArray` 索引、异步返回类型 |
| `exports` | 37 | 动态 import 的函数导出成员、`Set` 泛型限定 |
| `classTransformer` | 20 | **TS 自身缺陷**：构造调用被标成 `create()`、`create(): void` 丢失返回类型；按约定不复刻 |

### 工具提示

本机 `PATH` 中的 `diff` 来自 OpenHarmony toolchain，对差异文件会**静默返回 0**；对比请使用 `/usr/bin/diff` 或 `git diff --no-index`。

## cfg 资源的逐文件分诊（2026-12-12）

| 文件 | 行数 | 性质 |
|---|---|---|
| `tryCatchFinally/TryFinallySample.ts` | 897 | try/finally 的 CFG 块划分与 return 值快照（已知，单文件占绝对多数） |
| `labeledStatement/LabeledStatementSample.ts` | 43 | **功能性缺陷**：带标签的循环（`outer: for (...) {}`）整段循环体被丢弃，IR 里 `r = 0` 直接接 `return`，标签未降级 |
| `loop/LoopSample.ts` | 18 | **类型推理差异**：for-of 的 `IteratorYieldResult.value` 被强转成 `<unknown>`，TS 为 `<number[]>` / 匿名类联合，导致后续字段访问变 `%unk.a` |
| `increment/IncrementSample.ts` | 11 | 待分诊 |
| `mixOfStatements/MixOfStatementsSample.ts` | 10 | 待分诊 |
| `closure/ClosureSample.ts` | 4 | 待分诊 |

结论：`cfg` 的 86 行非 try/finally 差异里，**43 行是标签语句未降级的真 bug**（循环体丢失，属功能缺失而非格式差异），18 行是类型推理问题（与 `inferType` 资源同源）。

### 标签语句修复后的残余（2026-12-12）

已补 `LabeledStatement` 分支（`labelExit` 块 + 内部语句),标签 fixture 从 43 行降到 24 行。剩余三处：

1. If 块只打印 `if i < n`，缺 `goto label2 label3` 两个目标（`next_t`/`next_f` 未设）
2. 循环之后的语句丢失：`labelFor` 的 `return r` 整个不见，说明 `labelExit` 没有接回后续语句
3. `labelSwitch`/`labelWhile` 出现重复的 `return r` 区块

**已修复**：缺的是把 `labelExit` 登记为标签的跳转目标——`self.exits.push(label_exit)` 与 `self.break_stack.push(label_exit)`（出栈在语句体之后）。补上后 `labeledStatement` 差异 24 → **0**，`cfg` 资源 964 → **940**。

### cfg 剩余小项分诊（2026-12-12）

| 文件 | 行数 | 性质 |
|---|---|---|
| `increment/IncrementSample.ts` | 11 | **for 循环的增量块未与条件块合并**：TS 在 `label2` 里是 `i = i + 1` + `if i != 0 goto label2 label1`（增量与条件同块），Rust 把条件拆到下一块且 If 无目标（打印成 `if i != 0` 后接独立 `goto`） |
| `mixOfStatements/MixOfStatementsSample.ts` | 10 | try/catch 结构（与 `try/finally` 同源）：块编号 `label9`/`label10` 差异，内层 catch 的语句缺失 |
| `closure/ClosureSample.ts` | 4 | **类型推理**：闭包形参 `n` 在 Rust 侧是 `unknown`，TS 为 `number`（与 `inferType` 资源同源）。已尝试扩展回调实参解析（把 `GlobalRef` 也当方法引用），无效——说明回调方法 id 能找到但目标函数类型的形参类型未解析（`(n: number) => void` 在 Rust 侧可能不是 `Function` 类型），继续排查后已排除"函数类型未 intern"：`ts_node2_type::build_type_from_function_type` 会通过 `build_ark_method_from_class` + `registry.function_type_id` 生成 `TypeData::Function`，`function_method_sig_id` 也能识别。剩余可疑点收窄为：回调方法签名解析到的是**临时签名**（`method_sig_id` 为负，代码里 `target_id.max(0)` 退化为 0 而被跳过），或闭包形参当前类型不是 unclear 从而被 `is_unclear` 守卫拒绝写入。实测 debug（`ARK_DBG_CB`）已排除这两点：`target_id=4798`（形式签名，正数）、`callback_id=4801`、`param_type=3470` 全部有效，说明 pass 已找到目标函数类型并写出更新。剩余解释是**写回的位置与打印读取的位置不同**：更新写进签名表 4801，而 IR 打印的参数类型取自方法模型上的签名（可能是另一行，或未同步），已按此实现并复测（第 37 轮）：**`closure` 仍为 4，`inferType` 由 210 → 214**——即该改动只有代价没有收益。第 35 轮观察到的 `closure` 4 → 0 是测量假象（当次构建/输出不一致），不可作为依据。因此「模型签名同步」方向作废，`closure` 的真实原因仍待查：回调 pass 已解析到有效形参类型，但写回的签名行与方法模型实际使用的那一行不是同一行；下一步应先打印两者的签名 id 与参数类型做对照，而不是继续加同步。

**第 38 轮实测已找到真正原因**：打印闭包方法模型的三行签名可见

```text
id=4797 implement=4797 params=["number"]
id=4800 implement=4800 params=["unknown"]
id=4801 implement=4801 params=["[n1]", "unknown"]   ← 闭包方法
```

闭包方法的**第一个形参是捕获环境**（`[n1]`），目标函数类型的形参只有一个（`number`）。现有代码按 `index` 直接从 0 写入，于是把 `number` 写到了捕获环境槽，真正的 `n` 仍是 `unknown`。修复方式：写入前跳过前导的捕获环境形参（类型字符串以 `[` 开头），用 `offset + index` 定位。

（第 38 轮尝试该修复时遇到借用冲突；第 39 轮用两阶段方式实现，`closure` 仍为 4，说明方向不对。）

**第 40–41 轮修正结论**：在 `resolve_callback_parameters` 的写回循环后做「写回后立即读回」打印，**没有任何输出**——说明该 pass 在这个 fixture 上 `updates` 为空，之前观察到的 `target_id/callback_id` 打印其实来自 `resolve_array_callback_parameters`（数组回调 pass）。（第 42 轮再诊断：`ARK_DBG_CB4` 打印显示 `callClosure` 的形参类型确实是 `TypeData::Function { method_sig_id: 4798 }`，`function_method_sig_id` 也返回 `Some(4798)`——即普通回调 pass **确实匹配到了**这条调用，与第 41 轮"无 updates"的读数矛盾。两种可能：①第 41 轮的回读打印被放进了数组回调 pass；②updates 生成后未落到被打印的行。下一步先确认回读打印所在函数。）

原第 41 轮判断（可能需修正）：`callClosure((n) => {...})` 这条调用**根本没被回调 pass 匹配**，`closure` 的 4 行应从这个方向查（形参类型在该 pass 运行时是否为 `Function`、实参是否为可识别的方法引用），而不是改签名写回位置。说明该同步会让另一族闭包（`inferType` 里的）形参被过度特化——需要给同步加条件（只同步那些目标形参为函数类型且回调方法未在别处被特化的情形），或先定位 `inferType` 里被反向影响的 4 行。 |

结论：`increment` 是可独立修复的块合并问题（11 行）；`mixOfStatements` 属 try/catch 大项；`closure` 属推理大项。

`increment` 的两次尝试（第 25、26 轮）都失败并已回退：

1. 直接把条件/增量顺序对调 → `increment` 归零，但 `anonymous`、`emptyForLoop`、`validator` 回归，`cfg` 940→1002
2. 只对「条件无副作用」时前移增量 → 仍回归同样三个资源

结论：合并规则不是「纯条件即合并」。已读实现，真正差异在 CFG 构建层：

- `ArkIRTransformer.forStatementToStmts` 与 Rust 的 `for_statement_to_stmts` **语句顺序完全相同**：initializer → DummyLoopInitializer → 条件 If → incrementor
- 但 `CfgBuilder.ASTNodeForStatement` **只 walk 循环体**（`c.statement.statements`），条件与增量语句是 lowering 已生成、由 `judgeLastType` 串在循环语句前后的；于是增量语句天然落在**条件判断所在的块**里
- Rust 的 `ast_node_loop_statement` 把 `for` 的三个部分一视同仁地串进块序列，导致增量单独成块

因此修法不是调整 lowering 顺序（已试两次均回归），而是让 `ast_node_loop_statement` 对 `for` 采用与 TS 相同的「只 walk 循环体 + 条件/增量随循环语句落块」接线。`anonymous`、`emptyForLoop`、`validator` 依旧是该改动的回归门禁。

`increment` 的定位（本轮排查）：`cfg_builder::ast_node_loop_statement` 只负责循环语句块与 `next_t`/`next_f`，并不生成条件判断与增量语句——两者是 lowering 阶段产出的 IR 语句，循环体的「增量语句块」与「条件判断块」在 lowering 时被拆成两个 block，因此合并点在 lowering（`ir_transformer` 的 for 重建）而不是 loop 构建器。下一轮从 `ir_transformer` 里 for 语句的块重建逻辑入手。

### for 循环块接线的下一步（交接说明，2026-12-12）

改法已定位但需要连续上下文完成，交接要点：

1. `ast_node_loop_statement` 目前被 `for` / `for-of` / `for-in` / `while` 共用，改动必须保持 while/do 的既有对齐（`anonymous`、`emptyForLoop`、`validator` 是门禁资源）
2. 目标行为：`for` 只把循环体交给 `walk_ast`，条件与增量语句沿用 lowering 产出的 `[init, Dummy, If, incrementor]` 序列，让增量随条件块落位（对齐 TS `CfgBuilder.ASTNodeForStatement` 只 walk `c.statement` 的做法）
3. 验证：`increment` fixture 差异应 11 → 0；`cfg` 940 → 929；同时 27/36 不得下降

**补充（第 30 轮排查）**：块结构在 **SB 层**决定，语句在 IR 层生成。`walk_ast` 按 AST 建 SB 并连边；`for` 节点整体经 `ts_node_to_stmts` 产出 `[init, Dummy, If, incrementor]` 挂在该 SB 上，循环体由 `walk_ast` 单独成块。因此增量语句与循环体天然分离——这解释了第 25、26 轮在**语句层**调顺序为何无效。修复必须在 SB 层做（把 incrementor 挂到循环体末块，或把循环体末块与条件块合并），并对照 TS `ConditionStatementBuilder` 的 block 归属。

### 诊断脚本的根目录陷阱（第 44 轮）

`script/diag/parity-one.sh` 目前把 `--project` 指到 `tests/resources/<resource>`。若传入的是**子目录**（如 `cfg/closure`），TS 与 Rust 的路径都是 `@closure/...`，而全量 parity 生成的基线是 `@cfg/closure/...`——两套路径不同，行数差异会从 4 膨胀到 136，直接比较会得出错误结论。

使用规则：**传入资源根目录**（`cfg`、`inferType`），或在比较前确保两侧用同一 project 根。第 44 轮的 `closure=0` 与 `closure=4` 两次读数矛盾即由此引起（一侧用了 `cfg` 根，另一侧用了 `closure` 根）。

### closure 的确定性结论（第 46 轮，实测）

dump 时打印方法模型的签名行与参数：

```text
DBG dump name=%AM1$case1 implement=Some(7002) params=["[n1]", "unknown"]
```

而回调 pass 写入的行是 **4801**（第 34 轮 debug：`callback_id=4801 name=%AM1$case1 types=[3]`）。两者**不是同一行**。

已实测无效的三个修法：

1. 同名校验后把类型写进所有同名签名行 → `cfg` 仍 940
2. 把回调 pass 追加到 `infer_types` 末尾再跑一次 → 仍 940
3. 偏移捕获环境形参（offset）→ 仍 940

结论：行 7002 是在上述所有 pass **之后**才创建的（或由另一条注册路径产生），因此任何在 `infer_types` 内写回的做法都覆盖不到它。下一步必须定位「7002 在哪里创建」，再决定是让 pass 运行在它之后，还是让创建处从 4801 行继承参数类型。

### closure 行号错位的来源（第 47 轮，已定位）

行 7002 来自 `scene.rs:415` 的 `nested.set_implementation_signature(&mut self.registry, new_sig)`——即 `lower_closures` 在把闭包上下文（`%closures0`）并入签名时**重新注册了一行**。而回调 pass 用 `value_method_sig_id` 按方法名扫描，命中的是最早的同名行（4801），所以写到了陈旧行。

已尝试的修法（均无效）：在 `value_method_sig_id` 里优先返回「方法模型 implement 签名」的那一行（实测 `cfg` 仍 940）——说明闭包方法在 pass 运行时模型尚未注册，或 implement 行仍不是打印行。

下一步应改为：在 `lower_closures` 完成之后、写入之前，用「模型 implement 行」为唯一写入目标，并确认此时模型已注册（在 `scene.rs:415` 之后打印一次模型 implement 行即可判定）。

### closure：已投入 10 轮，建议后置（第 48 轮）

再试「模型 implement 行优先 + pass 放到 infer_types 末尾」组合：`cfg` 仍 940、`inferType` 仍 214，仍无效果。

已确认的事实链：
1. dump 读的行是 7002，由 `lower_closures` 的 `inject_closure_param` 重新注册产生
2. 回调 pass 写入的是 4801（同名旧行）
3. 「同名校验写全部同名行」「offset」「末尾重跑」「模型行优先」四种修法均无效

尚未验证的假设：`sync_parameter_refs` 在闭包体上把形参类型从 `parameter1` 局部回写为 `unknown`（该局部本身还是 unclear），因此任何更早的写入都会被覆盖；而「末尾重跑」无效说明覆盖发生在更晚（如 `infer_class` 二次遍历）。

判断：这 4 行的排查成本已远超其收益。建议在完成 `try/finally`（897 行）与 `increment`（11 行）之后再回来，届时可借助已收敛的 IR 差异定位。

### try/finally 的逐函数归类（第 49 轮）

`TryFinallySample.ts` 共 64 个方法，其中 **44 个有差异**，差异量分散（最大 57 行、多数 20 行上下），说明是**同一条系统性规则**在每个函数里重复，而不是个别 case 出错。

最小差异样本（`case20`、`case60`，各 4 行）暴露了核心规则：

```text
TS : label6: r = 2; throw   （外层 try 的 catch 在前）
     label7: r = 4; throw   （内层 try 的 catch 在后）
Rust: label6: r = 4; throw   （内层在前）
     label7: r = 2; throw   （外层在后）
```

即**嵌套 try 的 catch/finally 块编号顺序相反**：TS 让外层先占号，Rust 因"先 walk 内层再建外层块"导致内层先占号。

修复方向：`ast_node_try_statement` 在 walk 循环体**之前**先为 catch/finally 预留 SB 编号（外层先占），再填充内容；这属于局部改动但影响所有 try 结构，需要 `anonymous`/`emptyForLoop`/`validator` 作为回归门禁，且预期能把 44 个方法的差异一起收敛。

**第 50 轮负结果**：按"在 walk 循环体前预留 catch/finally 块编号"改 `ast_node_try_statement`，实测 `tryCatchFinally` 仍是 **897 行（零变化）**、`cfg` 仍 940。说明 dump 的块顺序**不取决于 SB 创建顺序**，而由 CFG 构建后的块顺序（`block_order`/重建阶段）决定。已回退。

下一步应查 `cfg_builder` 里 try 相关的**块重建**（`rebuild_try_blocks`）与 `block_order` 的赋值，确认 catch 块的排列规则。

**第 51 轮更正**：块打印顺序来自 `cfg.block_order`，而它在 `topological_sort_block_order()` 里由**从入口块出发的 DFS**（按每个块 `successor_blocks` 的**逆序**入栈）生成。因此 catch 块先后的真正决定因素是**后继链表的注册顺序**，与 SB 编号无关——这解释了第 50 轮"预留编号零变化"。

下一步：检查 `ast_node_try_statement` 里 `link_basic_block` / `successor_blocks` 的注册顺序，使其与 TS 的 DFS 访问顺序一致（TS 外层 catch 先被访问）。这是可验证的局部改动：改完用 `bash script/diag/parity-one.sh cfg` 对比 `tryCatchFinally` 的行数（基线 897）。

### try/finally 差异的两类归因（第 52 轮，实测统计）

对 44 个有差异的方法按「语句多重集是否相同」分类：

| 类别 | 数量 | 样例 | 根因 |
|---|---|---|---|
| **仅块顺序不同** | 9 | case20、case21、case29、case30、case31 | catch 块的 DFS 访问顺序（后继注册顺序） |
| **语句内容不同** | 35 | case5、case9、case10、case12、case22 | try 内 `return` 的**返回值快照**：Rust 先 `%1 = r` 再跨 finally 返回快照；TS 在 finally 之后直接 `return r` |

`case5` 最小样本：

```diff
+      goto label3        ← Rust：多一个快照块
+    label3:
+      %1 = r
-    label3:
-      return r           ← TS：直接返回变量
+    label6:
+      return %1
```

结论：897 行的主体（35 个方法）不是块顺序问题，而是 **`return_value_slot` 的快照策略**；只有 9 个方法属顺序问题。（此前第 50 轮改块编号、以及更早"移除局部快照"都未命中正确条件。）

**第 53 轮负结果**：把 `return_value_slot` 改成"任何局部都不做快照"，实测 `cfg` 940 → **956**、`tryCatchFinally` 897 → **913**（都变差），已回退。

说明 TS 的规则不是"局部一律不快照"，而是**按情形选择**：`case5` 里是 `return r`（不快照），但其它方法里 TS 同样会插入 `%N = ...` 快照。因此下一步必须先归纳 TS 的判定条件——建议对比同一文件中「TS 有快照」的方法（如 case9 的 `%2 = i`）与「TS 无快照」的方法（case5 的 `return r`），找它们返回值来源的差别（是否在 finally 中被重新赋值、return 在 try 尾部还是中部、是否有嵌套 try）。

### 快照规则的归纳结论（第 54 轮）

对 TS 输出分类：27 个方法"返回临时量"（有快照）、23 个方法"直接返回局部"（无快照）。对照源码：

```ts
// case5：return 在 try 之外（函数尾部）→ TS 不快照
let r = 0;
while (i < 1) { try { r = 1; break; } finally { r = 2; } i++; }
return r;

// case9：return 位于内层 try 的 finally 中，且外层 finally 之后还会改写 i → TS 快照
try { try { i = 1; } finally { return i; } } finally { i = 4; }
```

**判定条件**：仅当 `return` 位于「带 finally 的 try」内部（即返回时外层 finally 仍待执行、该值可能被改写）才需要快照；位于 try 之外或最外层的 `return` 直接返回局部。

对应到 Rust：`return_value_slot` 应接收「该 return 是否处于待展开的 try/finally 中」这一上下文，据此决定是否 `assign_return_slot`。当前实现用的是"名字是否以 `%` 开头"这一无关判据。

**第 55 轮细化（case5 的真实成因）**：`case5` 里 try 中只有 `break`，函数尾部才是 `return r`。Rust 输出却是

```text
label2: r = 1
label3: %1 = r        ← 快照
label5: r = 2         ← finally
label6: return %1
```

即「break 的异常/中止路径」被 `take_return_stmt` 判成了返回路径，于是把**循环之后**的 `return r` 拉到 finally 之后并加了快照。TS 的行为是 `break` 直接跳到循环出口、`return r` 留在原地。

因此 `return_value_slot` 不是主因；主因是 `link_finally_copy_after` / `take_return_stmt` 对「中止路径块末尾的 return」归属判断错误——它应只处理**位于 try 内**的 return，而不是中止路径之后语句里的 return。

**第 56 轮：中止路径的判定入口已确认**。`link_finally_copy_after` 由 `try_tails ∪ catch_tails` 里被 `is_abort_tail` 判为中止的块触发；`take_return_stmt` 只在该块 `is_return_terminator` 成立时剥离 return。

因此 case5 的问题可精确表述为：`is_abort_tail` 把「break 之后经过循环出口、再进入函数末尾 return」的块当成了中止块，而这个块的 return 并不属于 try。修复点二选一：

1. `is_abort_tail` 增加"该块必须仍在 try/catch 区域内"的判定（`try_catch_region` 已有该集合，检查 `tail ∈ try_catch_region` 是否成立即可）；
2. `take_return_stmt` 增加"return 语句的原始位置在 try 块范围内"的判定。

优先尝试 (1)：成本最低，且 `try_catch_region` 已是入参。

**第 57 轮负结果**：给 `is_abort_tail` 的空后继分支加 `try_catch_region.contains(&block)` 条件，实测 `cfg` 仍 940、`tryCatchFinally` 仍 897（零变化），已回退。

结合第 50、53、55、57 四轮，try/finally 的改动尝试全部零变化或变差。判断：**当前对 `rebuild_try_blocks` 与中止路径的理解不足以支撑一次正确改动**，继续按猜测修改只是消耗轮次。建议该线暂停，转做能确定推进的工作（如 `increment` 的 SB 层接线已在文档中定位；或把 `save/` 波次中不依赖 IR 的 2 个 printer 单元用 Rust 等价 API 覆盖）。

### exports 资源的一处多余导出（第 62 轮）

`exports` 39 行里有两条是同一问题：`from/exportAllFromOtherFile.ts` 多出 `export {MathUtils};`（TS 无）。该 fixture 有三个语句：

```ts
export * from './exportAllFromThisFile';
export * as newName from './exportAllFromThisFile';
export * from '../else';
```

先怀疑是 `export * as newName` 被 `expand_export_all` 当成普通 `export *` 展开，遂在其循环里跳过 `name_before_as == "*"` 的条目——实测 `exports` 仍 39 行（无变化），已回退。说明多出的条目来自 `export * from '../else'`（或 `./exportAllFromThisFile`）的展开。下一步：直接打印该文件的 `export_infos`（clause / name_before_as / from）定位来源，再决定过滤条件。

### exports 多余导出的确切来源（第 63 轮，探测确认）

打印 `from/exportAllFromOtherFile.ts` 的 export_infos：

```text
clause="%*0"     from=Some("./exportAllFromThisFile")  before=Some("%*0")  type=9
clause="newName" from=Some("./exportAllFromThisFile")  before=Some("*")    type=9
clause="%*1"     from=Some("../else")                  before=Some("%*1")  type=9
clause="MathUtils" from=None before=None type=1        ← 展开产物（CLASS）
```

即 `MathUtils` 是 `expand_export_all` 从 `./exportAllFromThisFile`（该文件 `export class MathUtils`）复制出来的 CLASS 条目；TS 对同样的 `export *` **不生成**该条目（TS 输出只有 `export * as newName ...`）。

矛盾点：`save/modules.ts` 的同类 `export * from "./classes"` 在 TS 侧**确有**展开（`export {ZipCodeValidator}`）。两者差异尚未查明——候选：目标文件的类是否为 `export class` 声明、是否有 `export * as` 并存、是否跨目录。下一步应针对这两个 fixture 做最小对照（各自只保留一条 `export *`）来定位判据。

### export * 展开的判据（第 64 轮，最小实验确定）

最小工程验证（`a.ts: export class X` + `b.ts: export * from './a'`）：

```text
TS   : b.ts 无任何 export 行（不展开）
Rust : export {X};   ← 多生成
```

对照另一组事实：`save/modules.ts` 的 `export * from './classes'` 在 TS 侧**确有**展开，而 `classes.ets` 里是**显式导出列表** `export { ZipCodeValidator, ZipCodeValidator as mainValidator }`。

**结论（判据）**：TS 只把目标文件中**显式导出语句**（`export { … }` / `export { … } from`）产生的条目复制进来；**不复制**由 `export class` 声明本身产生的条目。Rust 的 `expand_export_all` 把两类都复制了，因此多出 `MathUtils`（`exports`）与 `X`（最小工程）。

修复方向：区分「声明式导出信息」与「显式导出语句信息」（例如在建文件时给声明式条目打标记，或让 `expand_export_all` 只复制来自 ExportDeclaration 的条目），然后仅在后者上展开。

**第 65 轮：判据与既有测试冲突**。按「只展开 `name_before_as.is_some()` 的条目」实施后：

```text
exports  39 → 37   inferType 214 → 210   save 79 → 78   （正向）
但 arkanalyzer-core 的 m1_regressions 两个用例失败
  · export_star_expands_class_members
  · source_printer_emits_imports_and_exports
```

即 `save/modules.ts` 依赖「`export class` 声明条目也被展开」这一行为，与第 64 轮最小工程的 TS 观察（不展开）矛盾。已回退，基线恢复 27/36 与 506 测试全绿。

**剩余可能性**：两个 fixture 的差别可能是文件扩展名（`.ets` vs `.ts`）或是否存在显式 `export {…}` 并存。下一步应复制 `save/modules` 的最小剪裁版本做对照（只保留 `export * from './classes'` 与一个 `.ets` 类），确认 TS 是否仅对 `.ets` 目标展开。

**第 66 轮：三组最小工程对照（决定性）**

```text
e1: a.ets(export class X) + b.ts(export * from './a')      → TS 无 export 行
e2: a.ts(export class X; export { X as Y }) + b.ts(export *) → TS 输出 export {X as Y}
e3: a.ets + b.ets(export *)                                 → 无输出（.ets 不参与 scene 构建）
```

结论：**确为「只复制显式导出语句产生的条目」**（e2 证明），与文件扩展名无关（e1/e3 均不展开）。第 64 轮判据成立。

第 65 轮失败原因也已明确：`classes.ets` 同时有

```ts
export default class ZipCodeValidator …            ← 声明条目（不该展开）
export { ZipCodeValidator, ZipCodeValidator as mainValidator };  ← 显式条目（应展开）
```

而 `export { ZipCodeValidator }` 不带 `as`，`name_before_as` 为 None，被第 65 轮的过滤条件（`is_some()`）一并丢弃，于是既有测试失败。

**正确实现**：给 `ExportInfo` 增加「来自显式导出语句」标记，在建文件时对 kind 281（`build_export_declaration`）产出的条目置位，`expand_export_all` 只复制置位条目。不能再用 `name_before_as` 作代理判据。

**第 67 轮：显式标记实现后仍与回归测试冲突**。给 `ExportInfo` 加 `explicit_statement` 标记（`build_export_declaration` 置位）、`expand_export_all` 只复制置位条目后：

```text
exports 39 → 37、inferType 214 → 210、save 79 未变（正向）
但 m1_regressions 的 export_star_expands_class_members 仍失败：找不到 export {ZipCodeValidator};
```

说明 `classes.ets` 的 `export { ZipCodeValidator, ZipCodeValidator as mainValidator }` 并没有按预期进入展开（或该条目在被复制前已被别处合并/过滤）。已回退，506 测试恢复全绿。

下一步应先打印「target 文件 export_infos + 展开候选」两处清单，确认标记是否真的落在目标条目上，再决定过滤条件；本轮不再盲改。

**第 68 轮：探测确认条目在合并时被丢弃**。打印 `tests/fixtures/m1regressions/project` 全部文件的 export_infos 可见：

```text
mod.ts: clause="ZipCodeValidator" before=None from=None type=1
        clause="mainValidator"    before=Some("ZipCodeValidator") from=None type=1
```

`ZipCodeValidator` 只有一条、且 `before=None`——说明 `export { ZipCodeValidator, ZipCodeValidator as mainValidator }` 中**不带 `as` 的那条与类声明条目合并后只保留一条**，显式信息在合并时丢失。据此又试了两种补救（声明处打标记 + 合并后回写标记 / 展开时按同名兄弟推断），m1_regressions 仍 2 例失败，已全部回退（506 测试恢复全绿）。

**结论**：exports 这条线的瓶颈在「export 条目合并策略」而非展开过滤条件。要修必须先改 `add_export_info` 的合并规则（保留显式条目、或以显式条目覆盖声明条目），这会影响所有依赖 export_infos 的下游逻辑，属于需要连续上下文的改动。建议与 `cfg`/`try-finally` 一并列为「需完整预算」的事项。

### try/finally 的阅读地图（第 75 轮，为完整预算的准备）

入口与职责：

```text
rebuild_try_blocks                遍历每个 try SB：算出 try_head / catch_head / finally_block /
                                  after_finally_block，再用 bfs_region 划出 try / catch 区域
  ├─ build_traps_if_no_finally   无 finally（或 dummyFinally）时的 trap 边
  └─ build_traps_if_finally_exist 有 finally：把 try/catch 的中止尾接到 finally 副本
       ├─ duplicate_finally      复制 finally 块（含 copy_blocks）
       ├─ take_return_stmt       从「中止尾」摘出 return（case5 误判点）
       ├─ return_value_slot      决定是否做返回值快照
       └─ place_return_after_finally / link_fall_through 接线
is_abort_tail                     判定哪些尾是中止尾（空后继分支见第 57 轮）
```

下一轮若要做实质改动，建议顺序：

1. 在 `build_traps_if_finally_exist` 里打印每次处理时的 (try_tails, catch_tails, finally_cfg, after_finally_block)，对照 TS 的块的顺序，先确认「9 个顺序类」差异发生在 trap 边还是 copy 边
2. 再针对 35 个内容类（快照）差异，确认 `take_return_stmt` 摘到的 return 是否真的位于 try 区域内

### try/finally 的最小复现（第 77 轮）

用 15 行 fixture 稳定复现两类问题（`rust/crates/arkanalyzer-tests/tests/fixtures/try_finally/t.ts`，测试 `tests/try_finally_minimal.rs`）：

```ts
try { try { r = 1; } finally { r = 2; } } finally { r = 4; }
```

```text
TS   : label5: r = 2 throw   label6: r = 4 throw            （2 个异常副本）
Rust : label5: r = 4 throw   label6: r = 2 throw   label7: r = 4 throw （3 个，且顺序相反）
```

即：①内外层 finally 副本顺序相反；②外层 finally 被复制两次。两个用例已作为 `#[ignore]` 的已知缺陷测试入库，修复后去掉 `#[ignore]` 即可作为回归门禁。

**第 78 轮追踪**：对最小 fixture 打开 `copy_finally_blocks` 的打印，得到两次复制：

```text
copy finally_bfs=[4]     tails=[4]     end=Some(5)   ← 内层 finally（r = 2）
copy finally_bfs=[3, 6]  tails=[3, 6]  end=Some(4)   ← 外层 try：区域里多出 block 3
```

外层 try 的 `bfs_region` 把 **block 3** 也纳入了 finally 区域（本应只有外层 finally 块），因此外层复制了 2 个块，产生了多出的 `r = 4` 异常路径。定位方向：`bfs_region(cfg, finally_cfg, after_finally_block)` 的边界在嵌套 finally 下不收敛——`after_finally_block` 指向内层 finally 的出口，导致区域回溯过界。

修复思路：`bfs_region` 应只按 finally 自身块集合遍历，不跨越内层 finally 的 `after_final` 边界；或在 `rebuild_try_blocks` 里为每个 try 预计算其 finally 独占块集合并传入。

**第 79 轮：`bfs_region` 的边界不生效的直接原因**。函数签名 `bfs_region(cfg, start, end)` 从 `start` 出发、遇到 `end` 记 tail 并停止该分支。第 78 轮打印的第二次调用为 `finally_bfs=[3, 6]`，其中**首元素即 start=3**——说明该 try 的 `finally_statement` 解析到的是 block 3 而不是外层 finally 块；而 block 3 的后继包含 block 6（不等于 `end=4`），于是 6 被一并纳入区域，外层 finally 因此被复制成两个块。

结论：问题不在 `bfs_region` 的遍历逻辑，而在 `finally_statement` → `stable_to_cfg` 的映射取错了块（拿到了内层 finally 的块）。下一步：打印 `try_sb`、`finally_statement` 的 SB 编号与其 `code`，确认外层 try 指向的 finally SB 是否被内层覆盖（`stmts[try_sb].finally_statement` 可能被内层 try 的处理回写）。

**第 80 轮：两个 try 的字段映射正确，问题在复制后的可达性**。打印结果：

```text
try_sb=3 (外层) finally_sb=13 code="r = 4;" after_final=14
try_sb=5 (内层) finally_sb=10 code="r = 2;" after_final=13
```

映射本身没有错（内层 `after_final=13` 正好是外层 finally，语义正确）。但结合第 78 轮的两次复制：

```text
copy #1  bfs=[4]     end=Some(5)   ← 外层 finally（先处理 try_sb=3）
copy #2  bfs=[3, 6]  end=Some(4)   ← 内层 finally，区域里多出 block 6
```

可推断：**#1 复制外层 finally 后，原内层 finally（block 3）的后继被改到新副本 block 6 上**，于是 #2 的 BFS 从 block 3 出发自然走到 block 6，把「外层 finally 的副本」当成内层 finally 区域的一部分再复制一次——这正是多出的第三条 throw。

修复方向：`copy_blocks` 里对 `fall_through_target` / 后继重连的处理需避免把「已被复制的块」重新挂到仍在原区域的块上；或在 `rebuild_try_blocks` 里为每个 try 的 finally 区域显式传入其独占块集合（而非靠 BFS 从块出发）。

### try/finally 修复落地（第 81 轮）

两个改动：

1. **区域遍历排除已生成的 finally 副本**：`rebuild_try_blocks` 维护 `copies` 集合（每轮记录新增块），`bfs_region_excluding` 跳过这些块，避免「外层 finally 副本」被内层区域再次纳入并复制
2. **try 处理顺序反转**：`try_cfg_blocks.iter().rev()`，让内层 try 先复制，副本编号与 TS 一致

效果：

```text
最小 fixture          与 TS 逐字节一致（此前 3 条 throw → 2 条，且顺序正确）
tests/try_finally_minimal.rs  两个用例去掉 #[ignore]，转正为回归门禁
cfg  940 → 756（−184）      model 265 → 246（−19）      text_pass 27/36 不变
```

**第 82 轮重新分诊（修复后）**：

```text
cfg 756 行分布：try/finally 723 · loop 18 · increment 11 · closure 4
TryFinallySample 中仍有 41 个方法有差异，最大 45 行（case58 类）
最小样本：case42（1 行，缺 goto）、case60（9 行，catch 体后缺 goto）
```

两者源码都是**组合形态**（catch 里套 try/finally；try/finally 后 throw），而纯 `try/catch` 最小工程与 TS 完全一致——说明剩余差异集中在「catch 与 finally 同时存在」的接线，以及派生的 `goto` 缺失/多余。下一步应针对「catch + finally 组合」再造一个最小 fixture（catch 内含 finally、以及 finally 之后 throw），把 41 个方法拆成这两类分别定位。

**第 83 轮：新增「catch 内含 try/finally」最小复现**（`/tmp/tc2`，形态同 `case42`）：

```text
TS   : label3: r = 1 / goto label4
Rust : label3: r = 1        ← 少了 goto label4（try 体尾没有接回 finally）
```

其余块（catch 入口 `e = caughtexception` → label3、finally label4 → return、副本 label6）都一致，差异仅 1 行。

试过「把被排除的后继当作区域边界（补 tail）」，`/tmp/tc2` 仍差 1 行、`cfg` 仍 756、`/tmp/tf` 仍完全一致，已回退。说明 try 体尾与 finally 的连接不是丢失在 bfs 的 tail 判定，而是在 trap/finally 接线阶段被 `unlink_successors_of_basic_block` 断开后未重新连回（`link_finally_copy_after` / `connect_exits` 路径）。下一步：在该路径上打印 label3 对应块的 successor 变化。

**第 84 轮追踪（tc2，catch 内含 finally）**：在 `connect_exits` 末尾打印各块后继，得到：

```text
try_tails=[3] catch_tails=[] shared_finally=4 handler=7
blk 3 = [...] succ=[4]     ← try 体尾此时已正确指向 finally
blk 4 = [...] succ=[]      ← finally 出口未接回（应为 5）
```

而最终 IR 中 label3 的 goto 消失，说明 **`connect_exits` 之后还有一步把这些链接解开**（候选：`prune_original_finally_if_unreachable`，或外层 try 的下一轮迭代对该区域再次 `unlink_successors_of_basic_block`）。另外 `blk4.succ` 为空也提示 finally 出口本就未接回，两处可能同源。

下一步：在 `rebuild_try_blocks` 每轮迭代**结束后**打印一次块后继，定位是哪一轮把 `3 → 4` 解开。

**第 85 轮：找到「goto 消失」的直接原因**。按 try 迭代打印后继：

```text
第 1 轮 try_sb=8 : blk3.succ=[4]      blk4.succ=[]      ← 正确
第 2 轮 try_sb=3 : blk3.succ=[4, 6]   blk4.succ=[6]      ← 被外层 try 改成 2 个后继
```

`blk3` 是一条**无条件的普通块**（只有 `r = 1`），却被挂上两个后继 `[4, 6]`；dumper 对「2 个后继」按条件分支渲染（打印 `if … goto`），而该块没有条件语句，于是什么也不打印——这就是 IR 里 `goto label4` 消失的原因。

结论：外层 try 的处理把一条**异常后继**当成了普通后继写入 `successor_blocks`（`[4, 6]` 中的 6 是 finally 副本入口，属异常路径）。修复点：该处应使用 `exceptional_successor_blocks` 而不是 `link_basic_block`。下一步在 `link_unprotected_tails` / `splice_finally_after_abort` / `connect_exits` 中定位这条错误的 link。

**第 86 轮：用 backtrace 锁定错误的 link 来自 `build_traps_if_no_finally`**

```text
DBG link 3 -> 6
  3: Cfg::link_basic_block
  4: CfgBuilder::build_traps_if_no_finally
  5: CfgBuilder::rebuild_try_blocks
```

即 gc2 里外层 try（**没有 finally**，走 `is_dummy_finally` 分支）的 `build_traps_if_no_finally` 把内层 try 体尾 `blk3` 直接 `link_basic_block` 到 `blk6`（异常副本入口），导致 `blk3` 变成 2 个后继、失去 goto。

修复方向（二选一）：

1. 该函数内对「catch 区域尾」的连接应写 `exceptional_successor_blocks`，而非普通后继
2. 或连接目标应为 `after_final` 对应的正常出口块，而不是异常副本入口

优先试 (2)，因为它与 TS 的行为（`label3: r = 1 / goto label4`，即接回 finally 正常出口）一致。

**第 88 轮：外层也有 finally 时缺口不同源**。构造 case42 同形最小工程（`/tmp/tc3`：外层 try/catch/finally，catch 内含 try/finally），仍差 1 行：

```text
TS   : label3: r = 1 / goto label4
Rust : label3: r = 1        （无后继）
```

对 `block 3` 挂 `unlink_successors_of_basic_block` 的追踪打印**没有任何输出**——说明这一次**不是"先连后被解开"**，而是 `build_traps_if_finally_exist` 路径下**从未创建过该连接**。与第 87 轮修复的 no-finally 路径（多余后继）是两个不同缺陷。

下一步：在 `build_traps_if_finally_exist` 内打印 `try_tails` 与 `finally_bfs`，确认内层 try 的尾块是否出现在 `try_tails` 里；若不在，问题在 `bfs_region` 的 tail 判定（该块因后继指向已被复制的 finally 而被跳过）。

**第 89 轮：`build_traps_if_finally_exist` 的输入看起来是对的**。对 `/tmp/tc3` 打印：

```text
内层 try : try_bfs=[3] try_tails=[3] finally_cfg=4 after=None   （此时 blk3.succ=[4]，正确）
外层 try : try_bfs=[1] try_tails=[1] finally_cfg=5 after=Some(6)
```

即进入 finally 接线时内层 try 尾**已经**指向 finally（succ=[4]），而 `unlink_basic_block`/`unlink_successors_of_basic_block` 对 3 的追踪都**没有命中**——说明最终 IR 里缺 goto 的那个块并不是跟踪时的下标 3（dumper 打印的是 `block.id`，`prune_basic_block` 会造成空洞）。

**结论**：后续追踪必须**按 block.id 而非 Vec 下标**定位（或打印 id+index 对照），否则会跟错块。第 84–88 轮部分结论需要按此复核。

**第 90 轮修复**：`connect_exits` 里把「catch 尾」登记为共享 finally 的前驱时，未排除**已有后继**的尾；内层 try 尾因此被额外连到外层 finally（`succ=[4,5]`），dumper 按条件渲染又不打印 → 缺 goto。

修复：该过滤增加 `cfg.block(t).successor_blocks.is_empty()`。

```text
/tmp/tc3（case42 同形）  与 TS 逐字节一致
cfg   756 → 754      model 246 → 245      tests 521 全绿      text_pass 27/36 不变
```

### TryFinallySample 剩余差异的再分类（第 91 轮）

40 个方法有差异，**全部为内容差异**（此前 9 个"仅顺序不同"已被前两轮修复消灭）。

| 类别 | 样例 | 形态 |
|---|---|---|
| 返回值快照 | `case5` | Rust 先 `%1 = r` 再 `return %1`；TS 在 finally 之后直接 `return r` |
| catch 副本块增删 | `case21`、`case26` | TS 有 `label6: r = 3 / goto label7` 等块，Rust 合并或省略，导致编号错位 |

优先级建议：先做「副本块增删」（`case21` 类，形态更接近已修复的两处守卫问题），最后处理快照（其规则在第 53、54 轮已证明与"finally 是否改写该变量"相关，需要更完整的语义判断）。

**第 92 轮：case21 类（return 穿透双层 finally）最小复现**（`/tmp/tr`）：

```ts
try { try { return 1; } finally { r = 2; } } finally { r = 3; }
```

```text
TS   : label4(r = 2) → goto label6(r = 3) → label7(return %1)
Rust : label4(r = 2) → goto label5(return %1)        ← 跳过了外层 finally 的正常路径
其他块（异常副本 label3/label6、return %1 的快照）均一致
```

结论：**内层 finally 的正常出口应指向外层 finally，实际指向了 return 块**。这与 `after_final` 字段（内层 after_final 正是外层 finally）不符，说明在 `place_return_after_finally` / `link_fall_through` 里用了 `original_successors`（此时已被 hoist 成 return 块）而不是 `after_finally_block`。

修复方向：该分支的 fall-through 目标应优先用 `after_finally_block`，仅当其为空时才退回 `original_successors`。

**第 93 轮：定位到候选代码位置（未改动）**

- `cfg_builder.rs:1521-1525` 计算 `after_finally_block`（内层为外层 finally，正确）
- `cfg_builder.rs:1784` `self.link_fall_through(cfg, &fall_through, &original_successors)` —— 用的是**中止尾的原始后继**（此时已被 hoist 成 return 块），而非 `after_finally_block`
- `cfg_builder.rs:1566` `bfs_region(cfg, finally_cfg, after_finally_block)` 已把 after 作为边界

据此，`/tmp/tr` 现象（`label4 → label5(return)` 而非 `→ label6(外层 finally)`）应来自 1784 这一行：`original_successors` 在此场景不含外层 finally。修复候选：把该行目标改为 `after_finally_block`（存在时）与 `original_successors` 的并集。

本轮未实施：改动会让 return 路径的接线变化，需连续验证（`/tmp/tr`、`/tmp/tf`、`/tmp/tc3`、全量 parity、521 测试），当前上下文不足以完成一轮完整闭环。

**第 94 轮负结果**：把该 fall-through 的目标改为「有 `finally_end` 时用它」：

```text
cfg 754 → 780（变差 26）    /tmp/tr 仍差 10 行    tf/tc2/tc3 保持 0
```

已回退。说明 `/tmp/tr` 的问题不在 `link_finally_copy_after` 的 fall-through 目标，而在**更早**：内层 finally 块（label4）本身的后继在 CFG 建设时就被接到了 return，属于 `prune_basic_block` / 空 finally 消除阶段的接线问题。下一轮应从「label4 的 successor 是在哪一步被设为 return」入手。

**第 95 轮分析（未改动）**：`place_return_after_finally`（cfg_builder.rs:1846）在复制完当前 finally 后**直接新建 return 块**并把副本尾接到它，完全没有参考 `finally_end`——而内层 try 的 `after_finally_block` 正是外层 finally。因此 `return 1` 在穿过内层 finally 后就立刻返回，跳过了外层 finally 的正常路径（`/tmp/tr` 的现象）。

修复候选：该函数接收 `finally_end`，当其指向的块**仍是 finally**（而非 return/普通出口）时，应把副本尾接到它、并把 return 的创建工作交给外层 try 的处理，而不是就地新建 return。

本轮未实施：改动跨两个函数（`link_finally_copy_after` 需把 `finally_end` 传入，`place_return_after_finally` 需改造），且第 94 轮已证明"直接换目标"会让 cfg 从 754 升到 780，必须配套处理才能避免回归。

**第 96 轮负结果**：把 try 处理顺序从「内层优先（`iter().rev()`）」改回「外层优先」：

```text
cfg 754 → 1075（大幅变差）    tr 18 / tf 9 / tc2 5 / tc3 16（四个 fixture 全部变差）
```

已回退。说明第 81 轮引入的「内层优先」是必要条件，`/tmp/tr` 的 return 提前返回问题不能靠调整整体顺序解决，必须按第 95 轮记录的方式改造 `place_return_after_finally`（考虑 `finally_end` 指向的外层 finally）。


### 第 97 轮：try/finally 收口（cfg 754 → 33，TryFinallySample 归零）

第 95 轮把问题定位为「`place_return_after_finally` 不参考外层 pending finally」，但第 94 轮的负结果说明只改这一个函数的接线目标不成立。本轮按 TS `TrapBuilder` 的真实机制逐项对齐，共五处配套改动，全部在 `rust/crates/arkanalyzer-core/src/graph/cfg_builder.rs`：

1. **外层 finally 延迟 prune**（镜像 TS `pendingFinallyPrunes`）：`build_traps_if_finally_exist` 不再立刻做 `prune_original_finally_if_unreachable`，而是把 `finally_bfs` 收集到 `pending_finally_prunes`，等所有 try 处理完再统一 prune。原实现处理内层时会把「已无前驱的内层 finally」及其出边（外层 finally）级联删除，外层 try 再处理时 `finally` 已是 tombstone，正常路径整段丢失。
2. **块映射重定向**（镜像 TS `blockBuilderToCfgBlock` / `retargetBlock`）：新增 `retarget: HashMap<u32, u32>`，两处写入——空 try 前块 prune 时记 `try_block_cfg → try_head`；`attach_finally_copy` 在 abort 尾为空时记 `abort_tail → copy_head`。`try_head` / `catch_head` / `finally_block` / `after_finally_block` 以及区域映射都沿该表解析。否则外层 try 的 head/finally 会指向已删除的下标（`try_first` 是内层 tryStatement、finally 是 finally 体的 tryStatement 时最典型）。
3. **TS 式区域集合**：新增 `collect_region_blocks`（在 `self.blocks` 的 builder 图上 BFS，并用 `hasPredecessorOutside` 剔除有区域外前驱的块）与 `map_region`；`bfs_trap_region` 按 TS `successorLeavesTryRegion` 判定——后继等于 end 或「是真实块且不在区域内」才成 tail，**合成副本不算真实块、继续穿透**。原实现的 `copies` 排除把内层 finally 副本当作边界，外层 try 会误把 abort 尾判在副本之前。
4. **source 集合用原始块快照**：`source_blocks` 改为 try 处理前所有现存块（解析重定向后过滤已删块）。`stable_to_cfg` 只含非空 builder 块，循环重建产生的增量块不在其中，用它当 source 会把 `for` 的 incrementor 误当副本穿透（`case10` 的 `continue` 把 incrementor 排到了 finally 之前）。
5. **break/continue 包一层 abrupt 语句**（镜像 TS `linkAbruptCompletion`）：当 `last` 是 tryStatement/catchOrNot 时不再直接 `judge_last_type(target, last)`（这会把 `tryFirst` 改成 loopExit），而是新建 `break`/`continue` SB，`try.next = abrupt; abrupt.next = target`。修复 `case37/41/59` 一类「try 体只有 break/continue」的 head 解析与 finally 串联。

验证：

```text
cfg       754 → 33（累计 −950）        model 245 → 158      text_pass 27/36（不变）
TryFinallySample  426 → 0 行 diff      Rust 用例 521 → 526
剩余 cfg   loop 18 · increment 11 · closure 4（均非 try/finally）
```

回归 fixture（`rust/crates/arkanalyzer-tests/tests/fixtures`）：

```text
try_finally_nested_return   嵌套 return 先内层 finally、再外层 finally
try_finally_siblings        同级 try 按源序执行 finally（异常副本编号同步）
try_finally_break           break 穿过 finally 且循环分支序不变（不做返回值快照）
try_finally_finally_try     finally 体内再套 try/finally
try_finally_continue        catch 的 continue 经 finally 后才合并 incrementor
```

### 第 98 轮：CFG UT 用例对齐 + loop 重建修正（cfg 33 → 22，increment 归零）

核对 `tests/unit/core/graph/Cfg.test.ts` / `BasicBlock.test.ts` 与 Rust 侧用例，先补齐用例再对拍：

- 新增 `rust/scripts/gen-cfg-blocks-expect.mjs`：直接 import TS 的 `*Expect.ts`，导出 `rust/crates/arkanalyzer-tests/tests/cfg_expect/blocks.json`（12 组 / 128 个方法）。
- 新增 `rust/crates/arkanalyzer-tests/tests/cfg_blocks.rs`：逐块比较 `id` / `stmts` / `preds` / `succes` / 异常边，构建配置对齐 TS UT（不加载 SDK、不做 `inferTypes`）。
- 新增 `rust/crates/arkanalyzer-tests/tests/basic_block.rs`：覆盖 BasicBlock 的语句增删、前驱/后继顺序、异常边懒创建。
- `Cfg.test.ts` 的 `case1: patching interface` 移植了 insertAfter/insertBefore/remove 的顺序断言（TS 的 `validate()` 错误码 API 在 Rust 未移植，见 `ts-vs-rust-api.md` §3.9）。

对拍暴露 4 处 loop 重建差异，按 TS `LoopBuilder` 修正（`cfg_builder.rs::rebuild_loop_block`）：

1. **空循环体自环**：TS 在 `emptyLoopBody` 时 `prependSuccessorBlock(self)` + `addPredecessorBlock(self)`。Rust 缺，`while (i++) {}` 的条件块少一条自环边（`increment/case7`）。
2. **空循环体的 incrementor 块**：TS `adjustIncrementorStmts` 的 `emptyLoopBody` 分支始终新建 incrementor 块并把条件块的 `succ[0]/lasts[1]` 换成它；Rust 之前把 incrementor 并入条件块或丢失（`increment/case9` 内层 for）。
3. **reenter 是循环条件块时必须新建 incrementor 块**：TS 的 `blocksContainLoopCondition.has(reenter[0])` 判断。Rust 只判「reenter 单后继」就把 incrementor 语句 append 进 reenter 块，导致内层 for 的 incrementor 被写进外层 incrementor 块。
4. **stmts_before 前插块的前驱顺序**：TS `updateConditionBlockBuilder` 得到 `[pre, ...reenter]`；Rust 之前 push 到末尾，条件块前驱变成 `[reenter, pre]`（`LogicalExpr/case1`、`case3` 的 `preds` 顺序）。

验证（构建配置与 TS UT 一致、无 SDK/无推导时 128/128 块级用例通过；4 处 for-of 差异为「TS 推导期 vs Rust 构建期」的等价形式，已在测试内归一）：

```text
cfg 块级用例        128/128 通过（12 组）
BasicBlock 用例     6/6 通过
cfg IR 差异         33 → 22（increment 11 → 0；余 loop 18 + closure 4，均为类型推导差异）
Rust 用例           新增 8（cfg_blocks 2 + basic_block 6）
```

`--infer 1` 下这 4 处 for-of 差异与 TS 逐字节一致（Rust 在构建期完成了 TS 的推导期解析），因此不随测试归一而丢失门禁。

## 文件作用域的非清晰引用解析（已落地）

`resolve_unclear_type` 原来只处理顶层名字，且按全局第一个同名类解析。现在：

- 支持递归到 `Array` 元素（`Animal[]`、`T[]` 等容器内的引用会被解析）；
- 对 **字段类型、方法形参、返回类型** 这类有声明类上下文的调用点，先用“声明文件内同名类”解析，
  再回退 SDK/全局查找，避免其它文件的同名类抢先命中；
- 效果：`viewtree` 178/136 → 164/122、`callgraph` 207/177 → 169/139、`pta` 157/153 → 136/132、
  `Sdk` 302 → 269、`save` 35/32 → 33/30，通过集合保持 31/44 不变。

## 闭包回调参数类型（已尝试，回退）

`cfg/closure/ClosureSample.ts` 的 `callClosure((n) => ...)`：TS 把闭包参数推断为 `number`（来自
`callClosure` 形参的 `(n: number) => void`），Rust 保持 `unknown`。

尝试方案：在回调传递处把目标函数类型的形参类型写回 lambda 的方法签名、`ParameterRef` 与参数 local
（含闭包 `LexicalEnv` 形参的索引偏移）。结果：
- `cfg` 的闭包参数行修好（差异 5 → 3 行），
- 但 `anonymous`、`validator` 出现回归（`Set.forEach` 的泛型回调参数被写成 `unknown`，TS 保留 `T`），
  且 `save_baseline` 的 `%AM0$sayHello(e: T)` 基线不再匹配。

结论：TS 的回调参数类型来自**泛型替换 + 多趟推断的顺序**（`T` 不会被具体化），简单的“按目标形参回写”
会改变泛型回调的签名。回退该方案；后续需要与 `TypeInference` 的泛型替换一起实现，单独立项。

## SDK 成员解析：`RegExp.test` / `Array.length` / `Number.MAX_VALUE`（定位到根因）

现象：`save`/`viewtree` 的差异里，`numberRegexp.<%unk.test()>`、`lineTime.<%unk.length>`、
`Number.<%unk.MAX_VALUE>` 等 SDK 成员调用/字段访问仍未解析。

本轮用探针确认：

| 事实 | 证据 |
|---|---|
| SDK 类本身存在且可解析 | `RegExp` 类在 `lib.es5.d.ts` 有 5 个同名类，其中 `id=28` 的类 `get_method_with_name("test")` 为真 |
| 接收者类型在 invoke 解析时是 **0/Unknown** | 在 `resolve_instance_invokes` 的候选收集处打印，`base_type=0`、`TypeData::Unknown` |
| 最终类型是 **临时类**（unclear） | 探针显示 `numberRegexp` 最终为 `Class { class_sig_id: -1, temp_sig_id: 60 }`，打印为 `@built-in/lib.es5.d.ts: RegExp` |

因此这不是“SDK 表缺失”，而是**局部变量类型推断顺序**问题：`const numberRegexp = /^[0-9]+$/`
的接收者类型在 `resolve_instance_invokes` 运行时还没写回 local（或只写入了 unclear 临时类型），
而 `resolve_instance_invokes` 对 unclear/0 的接收者直接跳过。

本轮还验证了三种局部修复，均无效或有害：

1. 临时类按名字回退（`resolve_class` / `unclear_reference_name` 扩展）：无输出变化（invoke 在更早处已被跳过）；
2. 正则字面量解析为正式 `RegExp` 类：无输出变化（字面量类型不走该分支）；
3. 在 invoke 前新增“源类型传播到 unclear local”：`save` 33/30 → 34/31（条件表达式回写退化为 `!= 0`），无效且引入新差异。

结论：需要把「局部变量类型推断」与「invoke/字段解析」的**轮次顺序**一起调整（TS 的 LocalInference 与
ValueInference 在同一轮内互相驱动），单点修一处不会生效。建议后续把 `assign` 的源类型写回、invoke/字段解析、
条件表达式回写放进同一轮迭代直至收敛，再评估 `RegExp.test` 等差异。

## 推断收敛轮（已落地）

按上一轮的根因结论，在推断尾部加入 3 轮收敛循环：

```
for _ in 0..3 {
    赋值源类型写回（temp/unclear 源也允许）→ 实例 invoke → 字段 → 静态 invoke → cast → 条件表达式
}
```

- `propagate_assigned_source_types` 只在 local 为 unclear/Unknown 时写回，跳过源类型为 `Unknown` 的情况；
- 3 轮后停止（当前语料 2 轮即可稳定）；
- 效果：`save` 33/30 → **32/29**、`callgraph` 169/139 → **168/138**、`pta` 136/132 → **135/131**，
  通过集合保持 31/44，815 测试全绿；release 下收敛轮耗时 ~2 ms（`converge:fields`），可忽略。

仍未解决：`numberRegexp`（正则**字面量**）的接收者类型最终是临时类且 `find_member_across_named_classes`
返回的签名带临时声明类，导致 `RegExp.test` 仍打印 `%unk`；`Array.length`/`Number.MAX_VALUE` 同类。

### 进一步定位：SDK 成员调用失败在「字段接收者」

上一节的探针只看了 `Local` 接收者；本轮补充发现：

- `numberRegexp.test(s)` 的接收者不是 local，而是**模块级常量的静态字段**（`%dflt.[static]numberRegexp`）；
- 该字段签名在推断结束时 type 仍为 0/unclear，因此 `value_type_id` 取到 0，
  `resolve_instance_invokes` 的候选过滤（`is_unclear(base_type)`）直接跳过；
- 同理 `Array.length`、`Number.MAX_VALUE` 是实例/静态字段访问，与 invoke 共享同一根因。

尝试「把赋值源类型写回字段签名」（对静态/实例字段都生效）：

| 资源 | 前 | 后 |
|---|---|---|
| `viewtree` | 164/122 | **156/114**（−8） |
| `arkIRTransformer` | 62/63 | **61/62**（−1） |
| `save` | 32/29 | 34/31（+2） |
| `inferType` | 92/88 | 94/90（+2） |
| `exports` | 22/17 | 23/18（+1） |

净差异减少但出现三个资源回退；限制为「仅默认类静态字段」后所有收益消失（viewtree 回到 164/122）。
结论：需要按 TS `FieldInference` 的口径实现——只在字段**无显式类型**且赋值为字面量/new 时推断，
并区分实例/静态与初始化时机；无差别传播会改变类字段类型进而影响条件回写与导出分类。

本轮未提交代码改动（三条路径均未达到净正向且无回归），仅记录结论与数据，供下一轮实现
`FieldInference` 时对照。

### 受控字段推断复核（init 方法 + 字面量/new）

把字段推断限制到 `%instInit`/`%statInit` 中的「字面量/new 初始化」后仍有两处回退，逐行定位如下：

| 回退行 | 原因 |
|---|---|
| `+ private songItem: null` | `constant null` 的类型是 `Null`，被写成字段类型；TS 不会把 null/undefined 字面量作为字段类型 → 追加跳过 `Null`/`Undefined` 后该行消失 |
| `+ private field1: number` | TS 对**实例字段**的初始化赋值不做类型推断（仍打印无类型），而 Rust 从 `field1 = 1` 推出了 `number` → 实例字段必须整体排除 |

追加两条过滤后：`viewtree` 回到 164/122、`save` 32/29、`exports` 22/17、`inferType` 仍 93/89（基线 92/88），
即**没有任何净收益**。结论：当前唯一可能有收益的是「模块级 `%dflt` 静态字段 + 正则字面量」，
但它依赖临时类名字解析与正式签名重写（此前单独引入会让 `lettersRegexp.test` 回退），需要与字段类型、签名重写一起收敛。
本轮未保留代码，仅记录该结论。

### 联合收敛尝试（临时类名 + 正式签名 + 默认类静态字段）

把三件事一次改动：`unclear_reference_name` 识别临时类、`find_member_across_named_classes` 优先正式类并重写
`declaring_class_sig_id`、默认类 `%dflt` 静态字段从初始化写回类型（跳过 `Null`/`Undefined`/`Unknown`）。

结果：`save` 32/29、`viewtree` 164/122、`inferType` 92/88、`exports` 22/17、`pta` 135/131 —— **与基线完全相同**，
`numberRegexp`/`lettersRegexp` 的 `.test` 仍打印 `%unk`。说明默认类静态字段的 RHS 类型在收敛轮里仍是 0
（字段签名未被写回），因此后两步根本没被触发。下次应先加读取端断言（字段类型非 0）再谈签名重写。

### 新发现：同名 local 存在两个 ValueId

用探针对 `save/namespaces.ts` 的 `numberRegexp` 检查：

| 位置 | ValueId | type |
|---|---|---|
| 赋值语句左侧 | 968 | 临时类 `RegExp`（1073742290） |
| `instanceinvoke` 的 base | 968? 否 —— 另一个 id | **0 / unknown** |

即同一个名字在 IR 里出现两个 `Local`：赋值目标带类型，`invoke` 读取的副本仍是 0。
本轮尝试「按名字在同一个 method/cfg 内同步 local 类型」，`save`/`viewtree`/`inferType`/`pta` 仍全部停在
基线（32/29、164/122、92/88、135/131），说明副本不在同一个 cfg 内（或同步发生在类型写回之前）。

进一步探针（按方法名区分）显示副本并非同一方法内的重复：

| 出现位置 | 方法 | type |
|---|---|---|
| 赋值语句左侧 | `%dflt` | 临时类 `RegExp`（1073742290） |
| `numberRegexp.test(s)` 的 base | **`isAcceptable`** | **0 / unknown** |

`isAcceptable` 是外层 `%dflt` 作用域里的 `const numberRegexp` 的**跨方法引用**：构建器在
`isAcceptable` 里为这个名字新建了一个 local，类型未知；TS 的值推断能跨作用域拿到它的类型。

因此正确的修法在**构建期的标识符解析**：当标识符不在当前方法 locals 里时，应解析为外层绑定
（字段/GlobalRef 或复制同文件字段/外层 local 的类型），而不是新建一个 type 0 的 local。
本轮已让「声明被重复访问」不再额外建 local（`variable_def_flag` 命中已有名字即复用），
但跨方法绑定的解析尚未实现，`RegExp.test` 仍为 `%unk`。

### 文件级跨方法 local 同步（已尝试，回退）

按上一节结论实现「同文件内按名字同步 local 类型」（含递归收集 invoke 的 base、字段访问等操作数），
并额外在推断尾部再跑一次同步 + invoke 解析。实测：

- 同步确实命中了 `isAcceptable` 里的 `numberRegexp`/`lettersRegexp`，但写入的类型是
  **`unknown`（1073744820）** 而非临时类 `RegExp`；
- 说明同步发生时，`%dflt` 里带类型的那个 local 已被写成 `unknown`，临时类 `RegExp` 是更晚才出现的；
- 因此 `save`/`viewtree`/`pta`/`cfg` 仍停在基线（32/29、164/122、135/131、5/5），`.test` 仍为 `%unk`。

结论：局部变量类型的**写回顺序**本身有问题（先写 unknown，后写真实类型），需要先让
「声明处的常量/字面量类型」在第一次赋值时就写入 local，再做跨方法同步；否则同步只会搬运 `unknown`。

### 结论修正：同名 local 不是「同一方法内重复」

在 `add_new_local` 入口加断言统计后跑 `save`：**没有任何一次**命中「名字已存在」。
结合上一轮探针（赋值在 `%dflt`、使用在 `isAcceptable`），可以确认：

- 两个 local 属于**不同方法**，不是同一方法里的重复创建；
- `numberRegexp` 是**命名空间级变量**，被建模成 `%dflt` 方法里的 local，兄弟函数 `isAcceptable` 里
  又各自建了一个 type 0 的 local；
- 因此修法不在「去重」或「尾部同步」，而在**作用域建模**：命名空间/文件级变量应有可被兄弟方法查到的
  绑定（静态字段或文件级 type map），构建 `isAcceptable` 时据此写入初始类型。

建议实现：为每个 ArkFile（或 namespace 默认类）在构建前收集「顶层变量名 → 类型」表，构建方法时传给
`ValueTransformer` 作为 fallback（`get_or_create_local` 的新建路径优先取表中类型）。这样 `isAcceptable`
的 local 一开始就是 `RegExp`，后续 invoke/字段解析无需再兜底。

### 文件/命名空间作用域类型表（已落地）

按上一节结论实现：`Registry` 新增 `file_scope_types: HashMap<file_id, HashMap<name, type_id>>`，
在构建「顶层变量声明」（`declaring_method_name == %dflt`）时把 unify 后的类型记录进去；
`get_or_create_local` 新建 local 时优先取该表中的类型，再回退到调用方给的 `unknown`。

效果（全量 sweep，通过集合 31/44 不变，无回退）：

| 资源 | 前 | 后 |
|---|---|---|
| `save` | 32/29 | **28/25** |
| `inferType` | 92/88 | **90/86** |
| `model` | 49/95 | **45/91** |

`save` 里 `numberRegexp.test` / `lettersRegexp.test` 的 `@%unk` 差异**全部消失**；剩余是
`Array.length`/`RegExpMatchArray.j`/`Number.MAX_VALUE` 等**字段**访问与闭包泛型参数，
属于下一条链路（字段接收者与泛型替换）。

### 字段接收者现状（`Array.length` / `RegExpMatchArray.j` / `Number.MAX_VALUE`）

探针显示 `lineTime` 的 local 类型是 `Union(RegExpMatchArray|null)`，`resolve_instance_field` 本身支持 union，
但失败在两处：

1. union 成员 `RegExpMatchArray` 是 **临时类**，`resolve_class` 走临时签名 -> `find_class_by_signature`
   找不到正式类（SDK 里可能没有同名 class，只有 interface 的派生）；
2. `null` 成员不是类，直接跳过；
3. `Number.MAX_VALUE` 是 `NumberConstructor` 的**静态字段**，走的是另一条解析路径（静态字段引用）。

尝试移除 `resolve_instance_field_refs` 对 unclear base 的提前过滤：无任何输出变化（save 仍 28/25），
说明瓶颈在 `resolve_class(temp RegExpMatchArray)` 而不是候选过滤。下一实验：在临时类回退中按名字查
interface/派生类（含 `Array` 基类字段 `length` 的父类链），并对静态字段引用单独解析 `NumberConstructor`。

## `ArkIRTransformer` 差异分类（61/62 行，当前）

| 类别 | 行数 | 代表 | 可能修法 |
|---|---|---|---|
| `%unk` 成员/函数解析 | ~14 | `nestedNMethod()`、`unboundStatic`、`bundleManager.BundleType`、`APP`/`ATOMIC_SERVICE`、`listener.forEach` | 静态字段按类名解析、方法引用字段类型、命名空间函数签名 |
| 闭包参数类型 | ~6 | `ClosureParamsTest` 的 `outerInput`/`innerInput`/`num`/`item` 为 `unknown`/`string` | 闭包捕获与参数推断（与已回退的 callback 传递实验同源） |
| Promise 构造签名 | 4 | `PromiseConstructor.construct-signature(...)` vs `iterable.constructor()` | 构造签名选择（Promise 专用构造签名） |
| 复合赋值（数组元素） | 2 | `%7[0] = %7[0] + 5` vs `%8 = %7[0]; %7[0] = %8 + 5` | 赋值左侧为 ArrayRef 时不做临时变量 |
| 标签模板 | 2 | `myTag\`raw text³${p}...\`` vs 展开的 `newarray` 序列 | 标签模板 lowering |
| 方法引用 | 3 | `ContainsMethods.[static]unboundStatic`、`ptrinvoke staticUnbound<...>` | 与第一类同源 |
| 其他 | ~30 | `if staticUnbound != undefined`、`item = <unknown>%N` 等 | 逐项定位 |

结论：`ArkIRTransformer` 的差异是**多个独立 lowering/推断问题**的集合，不是单点可批量修复；这解释了为何
「减少回退」的实验会净负（fixture 一旦走 native 就会暴露这些差异）。后续按表逐类修，优先第一类（`%unk` 成员，
约 14 行）与 Promise 构造签名（4 行）。

### 静态方法引用解析（已落地）

`ContainsMethods.unboundStatic`（源码是 `static unboundStatic?(): void`，即**方法引用**而非字段）此前被当成
实例字段解析，class 上找不到字段 → 保持 `%unk`。现在在 `infer_value` 的 `InstanceFieldRef` 兜底分支中：
base 解析出 class、类上无同名字段但有同名**静态方法**时，构造 `FieldSignature`（类型为该方法签名对应的
`FunctionType`，static=true）并改写为 `StaticFieldRef`。

效果：`arkIRTransformer` 61/62 → **57/58**、`pta` 135/131 → **125/121**、`callgraph` 168/138 → **167/137**；
通过集合与其余资源不变，822 测试全绿。

### 嵌套函数调用解析（已落地，含类内限定）

`handle_local_invoke` 在解析 callee 时，先按 `enclosingMethod` 构造嵌套名（`build_nested_method_name`）在
声明类里查找；命中则用嵌套方法的完整签名（含 `%closures0` 参数）建立 invoke。

**关键限定**：只对**非默认类**（`class_name != %dflt`）启用。TS 对默认类里 `function case5(){ function add(){} add(...) }`
这种调用保持 `%unk.add()`（构建顺序导致 add 尚未注册），若无条件解析会与 `cfg/increment` 的 TS 基线冲突
（`cfg_blocks` 测试失败）。closures 实参由 `scene.rs` 既有的嵌套调用补参逻辑插入，构建期不重复插入，
否则会出现 `(%closures0, %closures0, 2)`。

效果：`arkIRTransformer` 57/58 → **50/51**、`pta` 125/121 → **119/115**；其余资源与通过集合不变，822 测试全绿。

### 命名空间成员与枚举字段类型（已落地）

1. **命名空间成员访问**：`bundleManager.BundleType`（`import`/`namespace` 成员）此前按实例字段解析成 `%unk`；
   现在 `infer_value` 的 `InstanceFieldRef` 分支会先按 base local 名查**命名空间**，命中成员类/枚举后构造
   `FieldSignature::new_namespace(..., static=true)` 并改写为 `StaticFieldRef`（类型 = 该成员的 ClassType）。
2. **枚举成员字段类型**：`enum X { APP = 0 }` 的字段类型此前被设为**枚举类本身**，导致 `t.toString()` 解析成
   `%unk`；现在按初始化字面量取 `number`/`string`（无初始化按 `number`），因此 `t`/`kind` 的类型变成 number，
   `toString` 正确解析为 `Number.toString(number)`。

效果：`arkIRTransformer` 50/51 → **44/45**、`inferType` 90/86 → **87/83**；其余资源与通过集合不变，822 测试全绿。

### Promise 构造签名（已定位，未修）

`new Promise((resolve, reject) => ...)` 在 TS 走 `@built-in/lib.es2015.promise.d.ts` 的
`PromiseConstructor.construct-signature(executor: (resolve, reject) => void)`；Rust 此前解析到
`lib.es2015.iterable.d.ts` 的 `PromiseConstructor.constructor()`。

本轮修了**候选选择**（优先 `construct-signature`，并在同名类中挑选真正带该方法的类），正确落到
`lib.es2015.promise.d.ts`；但 executor 的内层函数类型参数只建出 **1 个**：

```
实际: construct-signature(executor: %AM0(T|PromiseLike<T>))
期望: construct-signature(executor: %AM0(%AM1(T|PromiseLike<T>), %AM2(any)))
```

即 `executor: (resolve: (value: T|PromiseLike<T>) => void, reject: (reason?: any) => void) => void`
被建成了「一个参数、类型是 resolve 的参数类型」的函数类型。

**AST 已验证正确**，且最小复现进一步缩小了范围：

| 场景 | 结果 |
|---|---|
| `ts_node2_type(node 32)`（executor 节点，`TypeBuildContext::field` 无声明类） | ✅ 2 个参数（resolve/reject） |
| `build_ark_method_signature_from_class(node 38)`（construct-signature，显式 class） | ✅ `executor: %AM0(%AM0(PromiseLike<T>|T), %AM0(any))` |
| 真实场景构建出的 `PromiseConstructor.construct-signature` | ❌ `executor: %AM0(PromiseLike<T>|T)` |

差别在 **真实构建时的 ctx（含 declaring_class_sig_id、类泛型）与类内匿名方法注册**：嵌套函数类型的方法会被
注册进声明类并参与匿名编号/签名规范化，executor 因此拿到了 resolve 的签名。尝试“为每个函数类型新建独立类”
可修好参数个数，但会让全量资源大幅退化（`arkIRTransformer` 44→61、`pta` 119→148），说明 TS 确实把嵌套函数
类型注册在声明类里，不能改类。

插桩结果（真实构建，`ctxclass=172`）：

```
node 21 (resolve) name=%AM0 params=1
node 29 (reject)  name=%AM1 params=1
node 32 (executor) name=%AM0 params=1   ← 与 resolve 同名且参数被覆盖
anon-name class=172 name=%AM1 counter=2 prev=1
```

即同一次构建里 executor 与 resolve 抢到同一个匿名名 `%AM0`：函数类型递归时各自从 registry 取**类副本**，
计数器的回写只在其后发生一次，递归路径上看不到对方已占用的编号，最终签名规范化把 resolve 的参数
合并到 executor 上。

**修复（已落地）**：

1. `build_type_from_function_type` 在 `declaring_class_sig_id > 0` 但 registry 里**还没有该类模型**时
   （正在构建该类的签名阶段），会先创建类、设置签名并 **`register_class`**，再递归构建嵌套函数类型；
   这样 executor 与 resolve 共享同一个计数器，不再抢同一个 `%AM0`；
2. 构造签名选择改为优先 `construct-signature`，并在同名类中挑选真正带该方法的类。

`promise_construct_signature_executor_keeps_both_parameters` 已去掉 `#[ignore]`，作为门禁常驻。
效果：`arkIRTransformer` 44/45 → **40/41**（Promise 4 行消失），其余资源与通过集合不变，824 测试全绿。
修正候选选择本身无差异行收益（44/45 不变），已回退以保持零风险。
