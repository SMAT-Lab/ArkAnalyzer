# ViewTree 黄金用例对齐现状

黄金用例是单一 JSON 源：`tests/resources/viewtree/viewtree-cases.json`。TypeScript 与 Rust 两侧
读取**同一份文件**，输入（场景、文件、命名空间、类）与期望（组件树、可选 `attributes` /
`stateValues` / DOT 哈希）完全共用：

- TypeScript：`tests/unit/ViewTree.test.ts` + `tests/unit/viewtreeCases.ts`
  （按 `scene` 分组构建场景，逐个用例比对树）
- Rust：`rust/crates/arkanalyzer-tests/tests/view_tree_golden.rs`
  （`VT_GOLDEN_VERBOSE=1` 打开差异详情）

新增或调整用例时只改这一份 JSON；两侧断言语义相同（`name`、`children` 数量、
`attributes` 集合、`stateValues` 集合，`skipReason` 表示两侧都跳过）。

## 当前状态

- 用例总数 36（含 1 个源文件缺失的用例，直接跳过）
- 通过 35
- 跳过 1：`builder/method:moreRootBuilderTest`（`tests/resources/viewtree/builder` 下没有
  `Builder.ets`，TypeScript 侧该用例在取文件后就 `return`，从未真正断言）
- 已知差距 **0**（`KNOWN_GAPS` 已清空）

## 已修复（本轮）

状态统计改为方法作用域（`stmt → method`、局部变量按方法与首次定义解析、`Assign` 左值计入 uses、
函数引用按类/文件作用域解析、对象字面量按 `ClassCategory::OBJECT` 过滤）：

- `builder/BuilderTest`、`builderparam/BuilderParamTest`、`other/TabbarTest`、`other/bindContentCoverTest`

命名空间级 `@Builder` / `@BuilderParam` 解析（`ClassSignature.declaring_namespace_sig_id` 定位类、
方法查找增加 namespace 作用域、对象字面量传递改为按对象映射解析）：

- `builder/Case1.BuilderTest`、`builder/Case3.BuilderTest`、`builderparam/Case1.BuilderParamTest`

前端修复（`value_transformer.rs`）：

- 组件创建与 `new` 的类签名改为**按文件/命名空间作用域**查找（`find_class_signature_scoped`），
  在此之前三个命名空间里同名的 `Child` 全部归一到 Case1 —— `builderparam/Case2`、`builderparam/Case3` 由此关闭
- `add_builder_node` 增加“同命名空间优先”的 `@Builder` 解析 —— `builder/Case2` 由此关闭

工程级用例（`project/Page`）：

- TS 侧该用例走 `buildBasicInfo` + `buildScene4HarmonyProject`，Rust 侧对应 `build_from_json` +
  `build_scene_by_module`（`dispose_modules: false`），按模块依赖顺序构建（worldclock 先于 entry）；
  按目录遍历顺序构建时 `Page.ets` 先解析、`RenameTest.ets` 尚未进入 registry，
  `@hmos/worldclock/src/main/ets/RenameTest` 解析失败，`Rename()` 退化成 `%unk.Rename()`。
  改用模块有序构建后为 `View.create(new RenameTest())`，树与 TypeScript 一致

## 已满足的一致性

- 树形状、属性名集合、`stateValues`、DOT 输出在 31 个用例上与 TypeScript 完全一致。
- `tests/view_tree_dot.rs` 用 TypeScript `ViewTreePrinter` 的真实输出做逐字节比对
  （`normal/CommonTest`），`normal/ParentComponent` 亦逐字节一致。
