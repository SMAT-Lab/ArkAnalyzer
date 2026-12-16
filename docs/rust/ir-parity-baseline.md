# IR 逐字节 parity 基线

> 2026-12-16 实测。逐目录命令：`NODE_BIN=... bash rust/scripts/compare-ts-ir.sh tests/resources/<dir> 1`，
> 统计 diff 的增删行数（add/del）；0/0 表示 text IR 完全一致。整体口径：
> `cargo xtask parity --json <path>` 当前 **31/44 个目录逐字节一致**（2026-12-16）。

## 完全一致（0/0）

`Sdk` 之外的多数目录已一致，包括：
`AppTestConfig`、`anonymous`、`arkIRTransformer` 之外的 pta 子集、`cfg` 之外的
`closure`、`sdkGlobalProbe`、`scene`、`ssa`、`scc`、`reverseTopo`、`originalCfg`、
`validator`、`visiblevalue`、`typeCanonicalizerIntegration`、`moduleMainEntry`、
`thirdModule`、`lottieModule`、`nsAnonNumbering`、`nsAnonObject`、`perf`、`sample`、
`typeInference` 等 30+ 个目录。

## 仍有 diff（按 add 降序）

| 目录 | add / del | 主要方向 |
|---|---|---|
| `Sdk` | 253 / 264 | SDK 类型与成员解析 |
| `viewtree` | 165 / 123 | ViewTree 生成 |
| `callgraph` | 152 / 122 | 调用图边与成员解析 |
| `pta` | 92 / 88 | 指针分析 |
| `type` | 69 / 59 | 类型推导 |
| `inferType` | 64 / 62 | 类型推导 |
| `model` | 45 / 91 | 模型/命名空间 |
| `arkIRTransformer` | 40 / 41 | IR 变换 |
| `save` | 12 / 10 | source/IR 输出 |
| `exports` | 21 / 16 | 导出/默认导入 |
| `classTransformer` | 11 / 9 | 类变换 |
| `cfg` | 3 / 3 |
| `reachingDef` | 3 / 3 | 闭包参数类型、临时变量编号 |
| `typeInference` | 0 / 0 | 单行 |

## 本轮修复

- `Number.MAX_VALUE` 一类**内建构造器上的静态字段**：`resolve_instance_field` 在类上找不到字段时，
  回退到 `<Class>Constructor`（先静态字段、再普通字段）。`save` 29/26 → **28/25**。
- 尝试过抑制 `export {default}` 输出，因 TS 在部分文件确实输出该行（`export {MathUtils as default};`）
  而无收益，已回退。

## 下一步优先项

1. `for..of` 的 `Array.Symbol.iterator` 成员解析（`exports`/`viewtree` 多处）。
2. `Promise<void>` 等泛型实参丢失（`exports` 的 `dynamicImport`）。
3. 闭包参数类型（`%AM1$case1` 的 `n: number`）与临时变量编号（`cfg`/`reachingDef`）。
4. `model` 的命名空间/类合并差异（del 91，多为重复或缺失实体）。

## `Array.Symbol.iterator` 调查（2026-12-15）

- 内建 SDK 里 `@built-in/lib.es2015.iterable.d.ts: Array` 确实有 `Symbol.iterator` 方法
  （其余 lib 的 `Array` 没有），`exports` 的 `for..of` 调用因此应解析到它；
- 仍有 1 处 `animateItems[Symbol.iterator]()` 未解析：该 invoke 由 `for..of` lower 生成，
  `method_name = None`、签名 id 为 -1，且基值类型是 **temp class type**（`is_unclear` 为真），
  在 `resolve_instance_invokes` 的 early-continue 处被跳过；
- 若放宽 `is_unclear` 判断把该 invoke 纳入，其它调用被错误解析，`exports` diff 从 21/16
  变差到 23/18，因此保持现状。

已落地的小改动：`resolve_instance_invokes` 在 `method_name` 为空时从 `invoke.signature`
取名；`resolve_class` 失败时按 temp/unclear 类型名做同名校内成员兜底（对现有目录无 diff 变化，
门禁保持全绿）。

## 结构化类型参与成员解析（2026-12-15）

`is_unclear` 会把 Array/Tuple/Union/Intersection 这类结构化类型的 temp 编码也视为 unclear，导致
`for..of` 生成的 `animateItems[Symbol.iterator]()` 在 `resolve_instance_invokes` 被早退跳过。现在对
结构化类型放宽该判断，`exports` **21/16 → 20/15**、`viewtree` **184/142 → 175/133**，其余目录不变。

## `Promise<void>` 泛型实参丢失（2026-12-15 调查）

- `exports` 的 `dynamicImport(): Promise<void>` 在 Rust 侧签名返回类型是
  `TypeData::Class { real_generic_type_ids: None }`，即泛型实参在构建期就没带上；
- 用最小输入 `let x: Promise<void>` / `function f(): Promise<void>` / 参数注解分别解析，
  TypeReference 节点的 `typeArguments` 字段均为空（`Promise` 单名节点存在）；
- 说明类型注解路径上的 TypeReference 没有挂上 `typeArguments`（或挂在别的字段/子节点），
  需要审计 `parse_type` 的 identifier 分支，而不是后处理补全；
- 修复前先不改变现有行为，避免掩盖真正的 parser 缺口。

补充（同日深入）：类型注解路径本身是正常的——`Promise<void>` 在 `TypeReference` 上确实带
`typeArguments`（`set_nodes` 写入，`nodes_field` 可读，`class_type_id` 得到 `Some([void])`）。
`dynamicImport` 丢失泛型的原因是它的**方法声明节点没有 `type` 字段**：`build_ark_method` 走
`build_return_type(None)` 得到 Unknown，随后签名由另一条路径（declare/实现合并）补成不带实参的
`Promise`。下一步应修方法声明解析（async/方法签名节点的返回类型挂载），而不是类型注解解析。

## `classTransformer` 的“反向”差异

`classTransformer`（11/9）不是 Rust 解析不足，而是 **TS 侧更“未知”**：
- TS 的 `create()` 返回 `void`、`new Bus` 落成 `@%unk Bus`；Rust 已解析为 `Bus` / `@classTransformer/project/Car.ts: Bus`；
- TS 的 `instanceinvoke %0.<BusCreator.create()>` 在 Rust 里是 `BusCreator.constructor()`（同名成员选择差异）。

这类目录不适合按“越解析越正确”的方向追平；后续对齐应先确认 TS 基线自身的语义（transformer 后的模型）再决定是否降级。

再补充：`dynamicImport` 的 METHOD_DECLARATION（kind 174）上 `field("type")` 的实际值是
`FieldValue::Node(None)` —— 字段存在但为空。parser 的 `parse_method_declaration` 只在有返回类型时
`set_node("type", Some(ty))`，因此这个 `Node(None)` 来自另一条写入路径（需要下一步二分定位），
`build_return_type` 于是拿到 `None` → Unknown → 后续签名合并补成无实参的 `Promise`。

## async 方法返回类型推断（2026-12-15）

`async dynamicImport()` 源码没有返回类型注解，TS 推断为 `Promise<void>`；Rust 之前得到裸 `Promise`
（甚至 Unknown）。新增 `infer:async-return-promises`：对 **async 且非 generator** 的方法，在返回类型为
Unknown/裸 Promise 时，按方法体 `return` 表达式的类型（无返回值则 `void`）合成
`Promise<T>`。`exports` **20/15 → 19/14**，`save` 保持 28/25。

## 动态 import 成员解析补充（2026-12-15）

动态 `import()` 的模块成员此前只接受「导出子句名」或默认类上的**静态**方法；`export function testing()`
在默认类上是普通方法，导致 `a.testing` 未解析。现在同时查默认类的普通方法。`exports` **19/14 → 18/13**。

`export {default}` 的打印规律仍无法用统一规则收口：TS 对 `export default new X()` 输出该行、对
`export default class` 不输出；尝试按「无别名 default」抑制会误删前者，保持现状。

## 命名空间内类型别名的缺口

`exportSample.ts` 的 `ComponentService.Constructor<MyInterface>` 在 Rust 里仍是 unclear 文本。
调查结论：
- `registry.type_alias_defs` 只有文件级别名（`Constructor` 不在键里）；
- 命名空间成员构建（`build_namespace_members`）没有处理 `TYPE_ALIAS_DECLARATION`（kind 268）；
- 即使把该分支接上，`build_global_type_alias` 对**包含对象字面量类型**的别名会直接 `return None`
  （`contains_type_literal` 守卫），而 `Constructor` 正是对象字面量别名，因此仍不会注册；
- 要解决需要放开该守卫（或为命名空间别名单独建索引），并让限定名解析按命名空间作用域查别名。
已尝试「注册命名空间别名 + 限定名查 `type_alias_defs`」，因守卫导致无效果，已回退。

### 放开 `contains_type_literal` 的负结果（2026-12-15）

尝试「注册命名空间别名 + 放开对象字面量守卫 + 限定名查别名」后：`exports` 18/13 → **27/15**、
`type` 97/87 → **180/145**、`model` 45/91 → **75/110**、`save` 28/25 → **33/26**，且 `Constructor`
仍然打成 `@%unk/%unk: %unk.%unk()#Constructor`。说明对象字面量别名的注册会引入大量错误别名；
必须为命名空间别名建**作用域索引**（namespace→alias），而不是全局按名字查。已整体回退。

## Unknown 基类型的成员解析（2026-12-15）

`is_unclear` 对 `Unknown` 也会早退，导致 `DEFAULT_ARK_CLASS_NAME.toString()` 这类基值未定型的调用在
`type` 目录大面积未解析；现在 `Unknown/None` 不再走 early-continue，交给 `resolve_class` 落到内建
`Object` 类。`type` **97/87 → 80/70**；代价是 `exports` 从 18/13 回到 21/16——TS 在该文件把同名局部
保留为 unclear（不解析 `Object.toString`），Rust 的基类型是 `Unknown`，属**过度解析**，净收益为正，
先接受并记录。

## `typeof` 局部变量打印（2026-12-15）

`TypeData::TypeQuery { op_is_local: true }` 之前一律打印 `typeof unknown`；TS 对局部的 `typeof a` /
`typeof objectA` 会保留表达式名。现在仅当 `op_name` 为空才回退 `unknown`，并同步更新
`ts_node2_type` 单测（`typeof globalThis`）。`type` **80/70 → 78/68**。

## `typeof` 名称与泛型返回（2026-12-16）

- `typeof objectA.a.b.c` 只打印最右段 `c`（TS 行为），修正 TypeQuery 打印时取 `op_name.rsplit('.')`；
- 方法返回类型是**泛型参数**（`T` 或显式 `Generic`）时，不再被方法体返回表达式推断覆盖，
  `functionWithGeneric<T>(param: T): T` 不再变成 `[number, string]`。

`type` **78/68 → 76/66**。

## 闭包回调参数对齐（2026-12-16）

带词法环境的闭包方法参数列表是 `[%closures0, n]`，而回调目标参数只有 `[number]`；此前按下标 0 覆盖，
把 `number` 写到 `%closures0`（已被占用而跳过），`n` 仍是 unknown。现在按
`offset = callback.params.len() - target.params.len()` 对齐后再覆盖。`cfg` **5/5 → 3/3**
（`n: number` 恢复）；`reachingDef` 的 7/7 主要是第 159 轮 Unknown→Object 过度解析带来的既有差异。

## 数组回调泛型与字段重解（2026-12-16）

- `array.sort((a,b)=>...)` 的回调参数来自内建 `Array<T>` 的 `T`；此前只从 **Class** 类型取
  `real_generic_type_ids`，数组基类型拿不到实参，回调参数退化为 `T/unknown`。现在 Array 的
  `base_type_id` 作为元素实参传入，`save` **28/25 → 25/22**；
- 回调参数在收敛循环中晚于字段解析，补一次 `fields-after-callback` 字段重解，`pta`
  **111/107 → 110/106**。

## 复合类型内的 unclear 收敛（2026-12-16）

`infer:unclear-locals` 之前只处理**顶层**是 `UnclearReference` 的局部变量，像
`lineTime: RegExpMatchArray | null` 这类联合类型里的 unclear 成员不会被解析。现在对所有局部变量调用
`resolve_unclear_type_at`（内部递归 Union/Intersection/Array/Alias），成员按 sdk 全局类收敛。
`save` **25/22 → 24/21**；`callgraph` 也随上一轮数组回调修复降到 156/126。

## `save` 剩余差异分类（2026-12-16）

- `T[]` 注解：TS 建成 `Class Array<T>`，Rust 仍是 `ArrayType`（打印 `LrcEntry[]`）；
- `lineTime[j]`：期望合成 `RegExpMatchArray.j`（索引签名元素访问）；尝试在字段解析里对含
  `INDEX_SIGNATURE` 的类合成同名字段，未生效（基类型来自 union 的传递/解析时机），已回退；
- `newarray (unknown)`：TS 未推断字面量元素类型，Rust 推成 `number`（属于 Rust 更强推断）；
- `ViewTreeNodeType.systemComponent`：枚举成员静态字段未解析；
- `ObjectConstructor.entries()`：SDK 静态调用签名未解析（参数列表为空）。

## 计算成员访问的声明类（2026-12-16）

`base[expr]` 在 Rust 里是 `build_field_signature_from_field_name` 生成的 **无声明类** 字段；现在按基类型
（Class 或 Union 的首个可解析成员，含 unclear→SDK 全局类）挂上声明类，枚举反查
`ViewTreeNodeType.<systemComponent>` 恢复；推断阶段对 `dynamic` 字段在建类上合成同名字段，
`User.%5` 一类 `keyof` 动态访问也恢复。`save` **24/21 → 22/19**，`reachingDef` **7/7 → 6/6**
（`lineTime.<RegExpMatchArray.j>` 仍未恢复，基类型是 union 且字段解析时机仍偏早）。

### 命名空间别名索引试验（2026-12-16）

按「`namespace_alias_index: (ns_id, name) → alias` + 命名空间成员注册 + 限定名按文件内命名空间查表」实现后：
`exports` 22/19 → **26/17**（`Constructor` 仍未解析），`type`/`model`/`save` 不变。说明仅建索引还不够——
别名 original type（对象字面量）的构建或命名空间识别仍有缺口，且注册范围扩大引入新差异。已回退。

### 命名空间别名：构建顺序与泛型约束（2026-12-16）

继续追查 `ComponentService.Constructor`：

- 别名**能**注册：`REG-ALIAS ns=201`（`(ns_id, "Constructor")` 已写入索引）；
- 但限定名在**类 `dfs` 的方法签名**处解析时 `QALIAS found=None`——类先于命名空间构建，
  别名尚未注册；随后它作为 **类型参数约束**（`T extends …`）存在，推断阶段的局部/参数收敛不会
  重访泛型约束，因此始终未解析；
- 结论：需要「延迟类签名构建到命名空间之后」或「专门的泛型约束收敛 pass」，仅建索引不够。
  本轮实验已全部回退。

### 泛型约束 + 命名空间别名的组合结果（2026-12-16）

组合「命名空间别名索引 + 泛型约束收敛 pass」后，`T extends ComponentService.Constructor<MyInterface>`
已从 `ComponentService.Constructor<MyInterface>` 变成 `@%unk/%unk: %unk.%unk()#Constructor<MyInterface>`
——约束本身已解析，但别名的**声明方法**仍是 unclear：`build_global_type_alias` 里 `method_sig_id`
取命名空间默认类的 `%dflt`，其签名未定型（temp）。同时 `exports` 26/17（基线 21/16），净负。
结论：还需先让命名空间默认类/默认方法签名定型，别名才能完整打印；本轮已整体回退。

### `typeof` 函数引用重写尝试（2026-12-16）

试图在推断阶段把 `TypeQuery{op_is_local}` 的 `op_name` 换成方法的完整签名（并通过 alias 重写 + 更新
`AliasTypeDefineStmt` 引用），IR 仍然打印短名 `typeof aliasTypeWithLiteralType`。说明 alias 语句持有的
`alias_type_id` 与 canonicalizer 中收集到的 alias id 不是同一引用（temp/重路由），需要按 stmt 实际 id
定位后再替换。尝试已回退。

## 接口导出子句过滤（2026-12-16）

TS 对接口不打印 `export {Interface};`（声明层已输出 `export interface`）。现在：
- `ExportInfo.ark_export` 指向 `INTERFACE` 类；
- 或导出名能在同文件找到同名 `INTERFACE` 类（无 `ark_export` 时），
  都跳过导出子句。`inferType` **78/74 → 76/74**（`TestInterface`/`Ineterface2` 类行消除）。

## 泛型约束/默认值收敛（2026-12-16）

新增 `infer:generic-constraints`：遍历方法签名参数/返回类型与**方法自身的泛型参数**，把 `Generic` 的
`constraint`/`default` 里 unclear 的引用按方法所在文件作用域收敛，并重建 Generic 类型。
`inferType` **76/74 → 73/71**（`T extends TestInterface = InterfaceImpl` 带文件限定），`save`
**22/19 → 20/18**。

### 初始化类优先派发尝试（2026-12-16）

`let cat: Animal = new Cat(); cat.makeSound()` 期望解析到 `Cat.makeSound`（按初始化类），Rust 解析到
`Animal.makeSound`。尝试在 `resolve_instance_invokes` 建立「局部→new 类」映射并优先在初始化类上找方法
（含 Local 别名传播、允许 temp 类类型），`cat` 仍解析为 `Animal`，且 `inferType` 74/72（略差于 73/71）。
已回退。

## `Array<T>` 注解归一化（2026-12-16）

TS 把 `Array<T>` 注解打印为 `T[]`（ArrayType），Rust 之前保留为 `Class Array<T>`。现在解析到
SDK 全局 `Array` 且带泛型实参时直接返回 `array_type_id(T)`。`save` **20/18 → 19/17**。

## 方法体使用 canonical 方法签名 id（2026-12-16）

文件级函数/方法的实现签名可能是 temp，`mtd.get_method_sig_id()` 返回 `None`，导致函数体内 `type` 别名
创建时 `method_sig_id=0`（打印为裸 `StringAliasType`）。现在构造方法体前先
`route_method_signature(&build.signature)`，body 使用 canonical id。`simpleAliasType` 的签名头
（`%dflt.simpleAliasType()#StringAliasType`）已对齐；参数局部仍打印裸名（别名在推断期被重建），
diff 行数暂未变化。

### 参数局部别名的限定名（2026-12-16）

方法体已用 canonical 签名 id（上一轮），签名头别名已带 `%dflt.simpleAliasType()#`，但**参数局部**
`param = parameter0: StringAliasType|...` 仍为裸名。尝试在推断期把局部联合类型里的 unclear/alias 成员
替换为 canonical 别名（含递归 Union/Array），无效果——局部类型既不是 `UnclearReference` 也不是
`method_sig_id==0` 的 AliasType，说明它的别名实例来自签名构建阶段且仍持有另一份未定型方法签名。
需要先定位该实例的生产点（签名构建时的 alias_map 条目）。本轮尝试已回退。

## 导入命名空间类的 NewExpr 后置解析（2026-12-16）

`import { MySpace } from './Target'` 时，若 `Target.ets` 尚未构建（文件顺序），`new MySpace.ClassTarget()`
在构建期解析不到目标文件，留下 unclear 类签名。现在 `infer_type` 的 `resolve_new_exprs` 阶段用已构建的
命名空间模型（namespace → class）按 `Namespace.Class` 名回填 NewExpr 的类类型。`inferType`
**73/71 → 70/68**。（同一场景下的构造调用/字段访问仍未解析。）

### 构造调用与命名空间静态化尝试（2026-12-16）

- 放开 `resolve_instance_invokes` 对 `constructor` 的过滤：MySpace 场景 +2 行，但 `localClass` 固定基线
  回归（匿名类 `Shadow$Outer-n` 构造被解析成自身而非外层 `Shadow`）；
- 把 `MySpace.funcTarget()` 从 instanceinvoke 改写成 staticinvoke（namespace 默认类）：inferType 再 +1，
  但 `type`/`exports`/`save` 全面回归（type 76→87、exports 21→36），因为「与命名空间同名的局部变量」
  被误当成命名空间；
- 「构造函数声明类限定到首个同名带命名空间类」的修正在其他目录同样误命中（callgraph 156→195）。

两项均回退；命名空间调用/构造需要**基于导入关系限定**（file/alias 作用域）而不是全局按名匹配。

## 导入作用域限定的命名空间调用（2026-12-16）

`MySpace.funcTarget()` 期望是命名空间默认类的 `staticinvoke`。全局按名转换会让同名局部变量误判；
现在只对**项目导入中被引入的命名空间别名**（import origin 名等于某个命名空间名）且基值为
Unclear/Unknown 的实例调用做静态化。`inferType` **70/68 → 69/67**，`pta` **110/106 → 104/100**，
`type`/`save`/`exports`/`callgraph` 不变，固定 IR 基线测试通过。

## NewExpr 使用类的真实命名空间（2026-12-16）

`new NumberValue()` 位于嵌套命名空间内、但类声明在外层命名空间时，构建器先命中
`class_exists_in_file` 并用**当前命名空间**伪造类签名，产生不存在的
`ClosureTest.closureNamespace.NumberValue`。现在去掉该分支，改为
`find_class_signature_scoped` 查找类的**真实**签名（外层/同名作用域）。`pta`
**104/100 → 92/88**，其余目录不变，固定 IR 基线通过。

### 闭包内局部变量的类型 id 为 0（2026-12-16）

`pta/closure` 中 `base`/`count` 等闭包内局部变量的 invoke 基值 `type_id` 查询为 `None`（类型 id 为 0），
因此 `getValue()` 无法解析；尝试用「局部→new 类」初始化映射（含 Local 别名传播、Unknown/Function 基类型）
仍无效——`initialized` 里也没有这些名字，说明它们的 new 赋值在嵌套函数 lowering 中被换成了别的临时名。
需要从闭包 lowering 的赋值链定位真实来源（或在那之前补类型）。

### 闭包调用缺少词法环境实参（2026-12-16）

`pta/closure` 中 `innerFunction1` 的调用期望 `staticinvoke(..., %closures0, %2)`，Rust 只传 `%2`：方法签名
已被注入 `[count, flag]` 词法环境参数，但调用点未插入闭包实参。`update_outer_call_sites` 的匹配条件是
`invoke.method_sig_id == old_nested_id`，实际调用点的 sig id 已不是旧 id，因此没有插入（日志无
`CLOSURE-INSERT`）。需要按「被调用方法名 + 旧/新签名映射」而不是单 id 匹配，或在更早阶段记录闭包实参。
（并发收敛中重复 `propagate_assigned_types` 无收益，已回退。）

### 闭包调用实参定位（补充，2026-12-16）

继续追踪：候选调用点的签名名是 `innerFunction1`（不含 `$outerFunction1` 后缀），而 `nested_name` 是
`%innerFunction1$outerFunction1`；按「去 `$` 与 `%` 归一化」匹配后插入逻辑仍未反映到该 staticinvoke
（IR 依旧只传 `%2`）。说明该调用点位于**另一个 body**（或插入后又被后续 lexical-env 轮次覆盖），
需要确认 `update_outer_call_sites` 的 `outer_sig_id` 是否就是包含该调用的方法。

### `model` 目录的两类差异（2026-12-16）

1. **字段类型缺失**：`Case7.staticRef: number` / `private number` 在 Rust 里没有类型。其赋值来自静态初始化块
   `Case7.[static]staticRef = %0`，`%0` 指向 `ImportedGlobalNS.nsGlobalClassField`；尝试「字段初始化语句 +
   赋值语句 + 字段名类型映射」推断，但该赋值左侧的 FieldRef 使用 **temp 字段签名**（`field_sig_id < 0`），
   当前逻辑跳过，未生效（已回退）。
2. **DummyStmtInitializer 的伪分支**：多字段初始化流被构造成 `label-1` + `if true != false goto label-1 label-1`
   + 自环 `goto label-1`，而 TS 是单块 `if true != false` 无 goto；属于字段初始化 dummy 语句的 CFG 构造缺陷。

### 按名回填字段类型尝试（2026-12-16）

针对 `staticRef`/`number` 字段缺失类型，尝试「赋值语句 → 字段名 → 全局字段模型」回填（含 temp 字段签名
与 Local 赋值链），`model` 输出无变化——说明这些字段的模型类型并非 `Unknown` 或字段名无法从 temp
签名取得（`field_name_for_ref` 对 temp 返回空）。需要先把 temp 字段签名解析到类字段模型，再做类型回填。

### 字段初始值链应按 ValueId（2026-12-16）

`Case7.staticRef = %0` 的 `%0` 来自 `ImportedGlobalNS.nsGlobalClassField`。此前用「局部变量名 →
赋值右值」的 Map 推断字段类型（`local_sources`）没有效果：`%0` 这类临时名在不同方法间复用，按名称
查到的是**别的**方法的赋值。应改为按 **ValueId**（同一 body 内唯一）建映射；字段名到类型的全局映射
也应按 `(class, name)` 限定。

### ValueId 字段推断的实测结果（2026-12-16）

按 ValueId 建「左值 → 右值」并用 4 跳链回填字段类型后：`model` 仍无变化（`staticRef` 依旧无类型），
`inferType` 反而 69/67 → 71/69。全局 `by_name` 映射在跨类同名字段上误命中。需要按
`(class, field)` 限定并先确认为什么 canonical field sig 的类型更新没有反映到类字段模型。已回退。

### 导入命名空间字段类型仍未定型（2026-12-16）

`Case7.staticRef = %0` 的 `%0` 最终指向 `ImportedGlobalNS.nsGlobalClassField`；即使按 `(class, name)` 回填，
`staticRef` 仍无类型，因为**源字段本身**（导入命名空间里的 `nsGlobalClassField`）在模型里也是 Unknown。
根因前移：导入命名空间的静态字段访问没有把类型带到本地字段。需要先解析
`ImportedGlobalNS.nsGlobalClassField` 的字段类型，再做字段赋值回填。

### 命名空间变量的字段模型（2026-12-16）

`ImportedGlobalNS.nsGlobalClassField` 访问未解析的根因是**项目文件不构建命名空间变量字段**：
`build_namespace_variable_fields` 在 `building_project_file` 时直接返回（因为 TS 侧不把命名空间变量
打印为类字段）。访问因此没有静态字段模型可挂。尝试放开该 early return 并在初始化器推断字段类型：
`model` 略好（44/90 → 41/84）但 `save` 19/17 → 24/17、`inferType` 69/67 → 70/65、`callgraph`
156/126 → 158/126，因为多出了 TS 没有的字段声明。已回退。
需要的是**不打印字段、但可解析**的旁路模型（或在访问处直接按命名空间变量表解析）。

## 命名空间变量侧表（2026-12-16）

项目文件的命名空间变量不生成类字段（TS 不打印），改为登记 `registry.namespace_var_types:
(namespace, name) → type` 侧表，并在推断阶段把 `NS.member` 的 InstanceFieldRef 改写为
`StaticFieldRef`（字段签名按命名空间默认类 + 侧表类型生成，temp 时保留 temp id）。
`model` **44/90 → 38/84**，`inferType` **69/67 → 67/65**，`save`/`type`/`exports`/`callgraph` 不变。

### 字段类型回填仍缺 class 归属（2026-12-16）

命名空间变量访问已可解析后，继续尝试「赋值语句 → 字段类型（按 class+name 更新全部字段模型）」：
`Case7.staticRef` 仍无类型。原因是这类赋值左侧的字段签名 **没有 declaring_class_sig_id**（temp 类），
按 `(class,name)` 无法匹配。需要先从 temp 类签名解析出真实类，再回填字段类型。
（收敛循环内重复 `propagate_assigned_types` 与 `StaticFieldRef.instantiated_type_id` 均无增量，已回退。）

### 字段声明读取 temp 签名（2026-12-16）

把 temp 字段签名解析到真实类、并按 `(class,name)` 回填类型后，`Case7.staticRef`/`private number`
依旧打印无类型（而访问处已正确解析）。推测**字段声明**读取的是 ArkField 中保存的 temp 字段签名，
而不是 canonical `field_sig_canonicalizer` 模型，因此更新 canonical 模型不反映到声明行。需要核对
`ArkField::get_type_id` 的读取路径或同步更新 temp 模型。本轮组合改动无增量，已回退。

## 字段类型来自赋值链（2026-12-16）

`StaticFieldRef.instantiated_type_id` 只在 `value_type_id_with_reg` 里生效；字段赋值推断改用该 API，并把
`NS.member` 转换后的静态字段引用带上 `instantiated_type_id`，按 `(class, field)` 回填字段模型类型。
`model` **38/84 → 34/80**，其他目录不变。

## 字段初始化 CFG 扁平化（2026-12-16）

字段初始化里的条件表达式（`x = true ? 1 : 2`）之前会生成 4 个块且块 id 未初始化（`label-1`、自环
`goto label-1`）。TS 基线是把条件与两个分支**顺序**放在同一块。`build_init_method` 改为恒定单块
（跳过 Dummy 语句），与 TS 一致；`model` **34/80 → 20/76**。对应 Rust 测试更新为
「初始化 CFG 扁平化、无 Dummy、可达 return」。

### 嵌套命名空间的变量访问（2026-12-16）

`OuterNS.InnerNS.innerGlobalClassField` 期望 `OuterNS.InnerNS.[static]...`（包含 InnerNS 本身也是
`OuterNS.[static]InnerNS`）。尝试把侧表键改成完整路径（`OuterNS.InnerNS`）并按访问链（Local 定义链）
匹配，路径能算出且表能命中，但**默认类解析失败**（InnerNS 的 `get_default_class` 在推断期为空/路径
`namespace_path_of` 取不到父命名空间），因此仍未改写。需要从文件命名空间树构建 子→父 映射，
或在 InnerNS 默认类建立后再解析。

## 嵌套命名空间访问（2026-12-16）

- 从文件命名空间树建立 **子→父映射**（`get_namespaces` 递归），路径不再依赖 `declaring_namespace_sig_id`；
- 命名空间默认类改为按 `declaring_namespace_sig_id` + `is_default_ark_class` 查找；
- `field_ref_path` 支持 Local 定义链与 `StaticFieldRef`（映射回命名空间路径）；
- 命名空间对象访问（`OuterNS.InnerNS`）按父命名空间默认类生成静态字段。

`model` **20/76 → 12/68**，`inferType` **67/65 → 66/64**，其他目录不变。

## 重载声明签名选择（2026-12-16）

`TestClass.testMethod(123)` 之前用实现签名 `testMethod(number|string)`；现在解析实例调用时会收集方法自身的
**declare 签名**与实现签名，按实参个数和类型（含形参类型与实参类型一致）挑选，命中重载声明
（`testMethod(number)` / `testMethod(string)`）。`model` **12/68 → 10/66**。

### 点式命名空间 `namespace Foo.Bar`（2026-12-16）

TS 的 AST 把 `namespace Foo.Bar` 表示为外层 `Foo` 的 body 里再嵌一个 `Bar` ModuleDeclaration；Rust 侧
只生成了 `Foo`，`Bar` 未创建，反而在 `Foo` 的默认方法里出现 `%0 = .<Bar>`（未解析的字段访问）。
尝试把命名空间名取完整文本（无效）以及从命名空间默认方法体过滤声明类语句（`exports`/`inferType` 回归），
均未解决 `Bar` 缺失。下一步：在 `build_namespace_members` 里确认内层 ModuleDeclaration 的 kind/name
识别，或直接按 AST name 链构造嵌套命名空间。

## 点式命名空间解析（2026-12-16）

- parser 在 `parse_module_declaration` 中支持 `A.B.C` 限定名：按段收集后构造成**嵌套 ModuleDeclaration**；
- `build_ark_namespace` 遇到外层命名空间 body 仍是 ModuleDeclaration 时递归构建内层命名空间；
- 命名空间默认方法签名改为 `void`，并为没有 block 的命名空间补一个空白默认方法体（`this = ...; return`），
  使用命名空间默认类类型。

`model` **10/66 → 9/4**，`Sdk` **327/338 → 253/264**，`viewtree` **175/133 → 165/123**；其余目录不变。

### 环境类型回退与错误文件默认体（2026-12-16）

- **环境（ambient）类型回退**：对未解析的 TypeReference 回退到库文件中同名类。`Sdk` 253→257（变差）、
  `save` 19→22（`Person` 被 `TextReader.Person` 误命中），仅 `inferType`/`callgraph` 略好，已回退。
- **语法错误文件默认方法体**：跳过错误文件的 `%dflt` 方法体可让 `model` 9/4→4/3（`%dflt(): unknown` 对齐），
  但 `type` 76/66→86/138、`inferType` 66/64→67/70 大幅回归（错误文件在 type 目录仍需要 body），已回退。
  需要按错误类别/是否可构建区分，而不是一律跳过。

### 无执行语句文件的默认体（2026-12-16）

按「文件中没有可执行语句就不建 `%dflt` 默认方法体」的条件可让 `CompilationErrorFile` 对齐，但大量
仅含声明（SDK `.d.ts`、纯类文件）的默认体也被跳过：`model` 9/4→13/48、`save` 19/17→24/49、
`type` 76/66→78/77、`inferType` 66/64→75/107、`callgraph` 156/126→199/341。说明 TS 对这些文件仍
生成默认体，`CompilationErrorFile` 的差异另有原因（解析诊断导致 AST 缺失），不能按语句种类一刀切。已回退。

### 嵌套函数的调用解析（2026-12-16）

类方法内的 `innerFunction1()` 被解析成文件级同名嵌套函数
`%dflt.%innerFunction1$outerFunction1`，期望 `NestedTestClass.%innerFunction1$outerMethod`。原因：
调用点在函数声明之前，嵌套方法尚未注册到声明类，`handle_local_invoke` 的
`class.get_method_with_name(nested_name)` 返回空，回退到按名查找，命中另一个类里的同名嵌套函数。
需要在函数体构建前预注册嵌套函数签名，或回退时按当前类 + 外层方法名合成签名。

### 合成嵌套签名被静态度解析覆盖（2026-12-16）

在 `handle_local_invoke` 里为「类方法内调用本类嵌套函数」合成 `CurrentClass.%name$outerMethod` 签名后，
IR 仍是 `%dflt.%innerFunction1$outerFunction1`——推断阶段的 `resolve_static_invokes` 按方法名重新解析并
覆盖了该签名。若要让合成签名生效，需要同时让静态调用解析优先使用调用点已有签名/本类嵌套方法。
（尝试已回退。）

## 类方法内嵌套函数调用的作用域签名（2026-12-16）

方法体构建前收集 AST 中的嵌套函数名（`nested_function_names`），`handle_local_invoke` 对「本方法内声明的
嵌套函数」按当前类 + 外层方法名合成签名；`resolve_static_invokes` 在目标为非默认类且签名含 `$` 时保留
调用点签名，不再被全局按名解析覆盖。`model` **9/4 → 8/3**，其他目录不变。

## 参数属性默认值（2026-12-16）

`public a: number = 123` 的默认值现在作为**字段初始化语句**进入 `%instInit`（`this.a = 123`），构造器仍按
参数赋值；可选参数属性（`public d?: string`）的构造器赋值放到默认参数 if 的**合并块**开头，与 TS 的
「`label2` 先赋值 d」一致。`model` **8/3 → 7/1**。

### Sdk 跨文件枚举类型是 TS 侧未解析（2026-12-16）

`align: HorizontalAlign` 在 TS 基线里就是**裸名**（未跨文件解析），我们尝试在推断期把 d.ts 环境类型
（同名类在 `*.d.ts`）回填到字段类型后，输出变成 `@Sdk/api/.../enums.d.ts: HorizontalAlign`，反而与
TS 基线不同（`Sdk` 保持 253/264，diff 行含义变了）。结论：Sdk 这一簇不要追「更解析」，TS 基线本身
选择保留 unclear；回填尝试已回退。

### Object 方法在未解析基值上的取舍（2026-12-16）

`rowCount.toString()` 期望保持 `%unk`（TS 不解析），但 `DEFAULT_ARK_CLASS_NAME.toString()` 在 `type`
目录期望解析到 `Object.toString`。尝试「基值 Unknown/未命名类时跳过 Object 方法解析」：`viewtree`
165→153（好转），但 `type` 76→93、`exports`/`inferType` 略好、`pta` 略差，净收益为负，已回退。
需要更细的作用域判据（基值标识符是否可解析为类/常量），而不是按类型分类。

### 枚举数组的 `newarray (unknown)`（2026-12-16）

`[SceneBuildStage.BUILD_INIT, ...]` 在 TS 里 `newarray (unknown)`，Rust 是 `newarray (number)`：枚举成员值在
TS 的 IR 类型里是 unknown，而 Rust 的枚举静态字段类型是 number。若要让数组元素变 unknown，需要把枚举
成员字段类型也改为 unknown（影响面待评估）；另尝试「类名静态字段访问解析」未命中
`ViewTreeNodeType.systemComponent`（TS 也保留该访问为实例字段访问），已回退。

## 枚举成员类型（2026-12-16）

枚举类的字段类型改为 `unknown`（TS 的枚举成员值在 IR 里就是 unknown）。`save` **19/17 → 18/16**
（`newarray (unknown)` 对齐），`inferType` 66/64 → 67/65（一个派生差异），其余目录不变。

### `lrc.sort((a, b) => ...)` 回调参数（2026-12-16）

`a.lineStartTime` 未解析是因为箭头回调参数 `a`/`b` 类型没有从 `Array<LrcEntry>.sort` 的泛型实参代入。
`sort` 调用能取到 real generics（`[LrcEntry]`，函数参数类型为 Function 97），但回调方法签名里的参数类型
既不是 unclear 也不是 Unknown，现有的「unclear → 代入」条件不会覆盖，放宽条件仍未生效（说明写入的不是
回调实际使用的那个签名实例）。需要沿函数类型 → 回调方法 → 参数签名的实际 id 追踪。

## 回调参数局部类型同步（2026-12-16）

`Array<T>.sort` 等回调的签名参数已能代入 `T`，但方法体里的同名局部仍保留构建期的 `unknown`/旧类型，
导致 `a.lineStartTime` 解析失败。新增 `sync_callback_parameter_locals`：在回调签名代入后，按参数名把
局部局部值类型同步为签名参数类型。`save` **18/16 → 16/14**（`lineStartTime` 两行对齐），其他目录不变。

### 无类型标注回调参数的 any/unknown（2026-12-16）

viewtree 的 `listeners.forEach(listener => ...)` 里 TS 把 `listener` 标成 `any`，Rust 是 `unknown`。尝试
「箭头/函数表达式无标注参数默认 any」：viewtree 165→179、save 16→21、model 7→11、inferType 67→73 等
全面回归——多数场景 TS 仍是 unknown。TS 的 any 属于该处上下文类型推断失败的局部结果，不能按语法类别
统一处理。已回退。

## 模块命名空间下的类构造调用（2026-12-16）

`import * as XX from './MyComponent'` 后 `XX.MyComponent({...})` 期望解析为 `MyComponent.constructor(string)`
的实例调用；新增 pass 按「命名空间导入（`NAMESPACE_IMPORT`）→ 目标文件同名类 → constructor」改写签名。
`typeInference` **1/1 → 0/0**，整体 **31/44** 逐字节一致。

## 库类合成字段与 temp 签名（2026-12-16）

`lineTime[j]` 在 TS 侧是 `RegExpMatchArray.j` 的合成字段访问。现在实例字段解析失败时，若基类是库内
**Array 系**类，则合成同名字段（unknown 类型），并保留 `route_field_signature` 返回的 temp id，
避免打印成空字段名。`save` **16/14 → 14/12**，其他目录不变。

### 联合类型顺序与 Iterator.done（2026-12-16）

`next()` 的返回联合在 Rust 里成员顺序是 `IteratorReturnResult, IteratorYieldResult`（TS 源顺序相反），
`done` 字段解析因此选到 ReturnResult。尝试：
- 联合/交叉类型改为**保序去重**：所有目录大幅回归（`Sdk` 253→328、`save` 14→29），因为 canonical 身份
  依赖排序，已回退；
- 在字段打分里优先 YieldResult/降权 ReturnResult：`save` 14→17、`exports` 21→22，且目标行未变，已回退。
`ObjectConstructor.entries` 的形参缺失（`entries()` vs es2017 签名）仍是 builtin 方法重载问题。

### `ObjectConstructor.entries` 重载补充尝试（2026-12-16）

尝试两处补充：
1. 推断阶段对「无参签名 + 有实参」的静态调用按实参个数从类方法里选重载——该调用未进入
   `resolve_static_invokes` 的候选（`resolved` 为空，pass 不处理）；
2. 构建期 `Object.entries(...)` 分支回退到 SDK `ObjectConstructor` 类按名 + 参数个数选方法——仍打印
   es5 无参签名，说明 `ObjectConstructor` 模型里没有可匹配的一参方法或 `get_sdk_global` 未命中。
两项均无效果，已回退。

### Sdk 类型解析路径与局部类命名（2026-12-16）

- `HorizontalAlign` 等跨文件枚举类型在 `resolve_namespace_class_type` 中命中（SDK 命名空间镜像），尝试按
  `declaring_file_sig_id == ctx.declaring_file_id` 限制到同文件后无变化，说明实际命中路径与索引时机不符
  （调试时索引候选为空）；暂不改动。
- viewtree 的局部类命名是**上下文相关**的：TS 在同一命名空间/类内部打印 `Tmp`，在外部打印 `Case1.Tmp`
  （`ts-dump` 统计：`Tmp.paramA1` 9 次、`Case1.Tmp` 10 次），不是单向前缀规则。
- `export default new MathUtils()` 在 `exportClassInstanceWithNewIndependent.ts` 里 TS 不输出
  `export {default}`，而 `exportSample.ts` 会输出；差异与源码其它导出/类的组合有关，不能按单一规则抑制。

### `arkIRTransformer` 的两类差异（2026-12-16）

- 匿名方法命名：期望 `%AM7$returnFunc1`，Rust 为 `%AM6`（匿名编号与嵌套后缀不一致）；
- 数组元素复合赋值：TS 打印 `%7[0] = %7[0] + 5`，Rust 先 `%8 = %7[0]` 再 `%7[0] = %8 + 5`
  （复合赋值左侧 ArrayRef 被临时化）。尝试在 `compound_assignment_to_value_and_stmts` 里折叠该临时，
  未生效（临时值与左值不是同一 ValueId/Local 名称匹配也未命中），已回退。

### 函数类型局部变量的方法签名（2026-12-16）

`const nestedReturnFunc: () => void = () => {...}; nestedReturnFunc();` 的 ptrinvoke 期望指向箭头方法
`%AM7$returnFunc1`，Rust 解析到 `%AM6`。尝试：
1. 构建期优先用 callee 局部的 Function/Closure 方法签名；
2. 推断期 `resolve_pointer_invokes` 用局部类型的方法签名回填；
3. 赋值传播时允许 Function→Function 覆盖。
均无变化：局部 `nestedReturnFunc` 的类型在注释 `() => void` 建立时已绑定到另一个匿名方法（AM6），
而实际箭头方法（AM7）没有写回该局部类型。需要在箭头赋值时同时更新标注类型的函数签名。

## 函数类型声明与箭头初始化统一（2026-12-16）

`const nestedReturnFunc: () => void = () => {...}` 的声明类型是注解生成的匿名函数签名，与初始化的箭头方法
签名不同；`unify_declared_type_with_initializer` 现在在「declared/initializer 均为 Function/Closure 且
method_sig_id 不同」时采用初始化类型。`arkIRTransformer` **122/123 → 121/122**、`callgraph`
**156/126 → 155/125**，其余目录不变。

## 标签模板字符串 lowering（2026-12-16）

`myTag\`raw text3, ${a} raw text4 ${b}.\`` 之前没有 IR（源码打印原样文本）。现在按 TS 的方式降低：
cooked 字符串数组（`newarray (string)` + 元素赋值）、表达式数组（`newarray (any)`），再以
`(any, any[])` 签名生成 `staticinvoke`。`arkIRTransformer` **121/122 → 120/114**，其他目录不变。

## 枚举数组元素类型（2026-12-16）

撤回「枚举成员字段类型 unknown」，恢复为数值类型（`Number.toString(number)` 等调用恢复正确）；改为在
**数组字面量**里识别元素来源：沿赋值链回溯到枚举静态字段时，元素类型用 unknown。`save` 保持 14/12
（`newarray (unknown)`），`arkIRTransformer` **120/114 → 118/112**，`inferType` **67/65 → 66/64**。

## `typeof Class` 类型限定（2026-12-16）

类型查询（`typeof GenericClass<...>`）里的本地类名现在解析为类签名文本（含文件/命名空间限定），打印时
不再截断最后一个 `.` 段。`type` **76/66 → 71/61**，其他目录不变。函数名与泛型参数顺序（
`functionWithGeneric<number>(number)`）仍未对齐。

## `typeof` 函数限定与泛型参数（2026-12-16）

`typeof functionWithGeneric<number>` 现在解析为函数签名文本：`@type/...: %dflt.functionWithGeneric<number>(number)`
（类限定 + 泛型实参 + 形参，泛型形参按实参替换），`type` **71/61 → 69/59**；`keyof typeof person`
（变量）与交叉类型顺序仍未对齐。

### 对象字面量的函数引用字段（2026-12-16）

viewtree 的 `{ builder: this.popupBuilder, ... }` 期望字段类型是函数签名 `bindPopupTest.popupBuilder()`，Rust
字段类型为 unknown。字符字面量类（`%AC9$...`）的字段赋值在 `resolve_field_assignment_types` 中回溯到的
右侧最终值是 `this.popupBuilder` 的字段引用，其类型仍 unknown（方法引用未转成函数类型），因此未写入字段类型。
尝试补 temp 类归属无变化，已回退；需要在右侧为方法引用字段时用方法的函数签名类型。

## 枚举小写成员访问（2026-12-16）

`ViewTreeNodeType.systemComponent` 期望解析为枚举类实例字段。新增：当实例字段解析失败、基类是项目内**枚举**，
且字段名首字母大写后正好同名静态枚举成员（`SystemComponent`）时，合成同名实例字段（unknown 类型）。
`save` **14/12 → 13/11**，其他目录不变。

## 方法签名参数类型同步到局部（2026-12-16）

新增 `sync_signature_parameter_locals`：把方法签名参数类型写回方法体同名局部，保证签名推导后的类型
（如泛型约束/别名）出现在 `parameterN` 赋值行。`callgraph` **155/125 → 152/122**；`save` 的
`T extends Lengthwise` 仍为裸名（该泛型实例的 constraint 未解析，属另一路径）。

### 泛型参数 constraint 已解析但局部仍是旧实例（2026-12-16）

`loggingIdentity<T extends Lengthwise>`：`resolve_generic_in_type` 对该参数返回了新 Generic（constraint 已
解析为类 3888），方法签名参数也更新；但 IR 的 `arg = parameter0: T extends Lengthwise` 仍打印裸名。
说明该行打印的 `Local` 与 `body.locals` 里的同名 Local 不是同一个 ValueId（同名 Local 多实例问题）。
需要在创建参数局部时复用同一 Local，或在同步时按「方法内 Local 名称」定位实际值节点。

### 参数局部双实例的进一步验证（2026-12-16）

在同一场景打印所有名为 `arg` 的 Local：`body.locals` 指向的实例 constraint 为 None，另一个实例
constraint 为 temp id；IR 打印的是后者。把签名同步 pass 放到推断末尾再跑一次，输出仍为裸名，说明
问题在**构建期生成了两个 Local**（其中一个未进 body.locals），不是推断顺序问题。已回退额外同步。

## 参数 ParameterRef 与签名同步（2026-12-16）

签名参数同步现在也更新 `parameterN` 赋值语句里的 `ParameterRef.param_type_id`（否则收敛阶段会用它把局部
重置回旧 temp 泛型）；无约束的 Generic 参数跳过同步，避免把回调参数从 `unknown` 改成 `T`。`save`
**13/11 → 12/10**、`inferType` **66/64 → 64/62**，固定 IR 基线保持通过。

### 对象字面量函数字段回填（二，2026-12-16）

为 `builder: this.popupBuilder` 增加两阶段回填（赋值链 → 右侧字段引用 → 方法的函数签名），并从 base
（`this`/局部）类型兜底取字段所属类；输出仍未变化，说明赋值左值/右值的类归属与预期不同（或该方法不在
所属类里）。尝试已回退。

### 对象字面量字段类型写入路径（2026-12-16）

打印确认：`%AC9.builder` 的字段签名 class 2525、RHS 为 `this.popupBuilder`（base 类型 class 2515、temp 字段
签名为 popupBuilder/class 2515）。按两阶段回填并以 base 类找方法、再按类模型字段写回后输出仍无变化，
说明类型写入的字段实例与声明打印所用实例又不是同一模型（或方法查找落空）。与参数局部双实例属于同类问题，
需要在构建期统一对象字面量字段/方法引用的签名实例。

### `ObjectConstructor.entries` 参数与 `reachingDef` 组合（2026-12-16）

按类名 `ObjectConstructor` + 方法名 + 实参个数补回退后，`save` 的 `entries` 已带上 es2017 形参，但联合顺序
变成 `ArrayLike<T>|%AC2`（TS 为 `%AC2|ArrayLike<T>`），diff 行数 +1，已回退。
`reachingDef` 的 6/6 由三类组成：`Iterator.done` 联合顺序、未知基值上的 `Object.toString` 过度解析、
catch 回调参数 `err` 期望 `Error` 而 Rust 为 `unknown`。

### 全量验证（2026-12-16）

- `npx tsc --noEmit` 通过；TS 默认套件 **1646 passed / 39 skipped**；native 套件 **59 passed**
- Rust workspace `cargo test --locked` **839 passed / 0 failed**；`fmt`/`clippy -D warnings` 通过
- 强制 native 门禁 **0 failed / 1684 passed（146 文件）**

## 声明函数类型驱动的回调参数（2026-12-16）

`type Handler2 = (err: Error) => void; const fn2: Handler2 = (err) => ...` 现在把声明类型的函数签名参数
（`err: Error`）复制到实际箭头方法签名的 unknown/0 参数上。`reachingDef` **6/6 → 3/3**，其他目录不变。
