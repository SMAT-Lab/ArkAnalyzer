# Photos noinfer 等价里程碑 95.44%

- 日期: 2026-12-03
- 分支: rust-poc (原 photos-noinfer-95pct, 未 push)
- 主提交: 8f51d2a5
- 归一化等价: 1697/1778 = 95.44%
- 测试: 296 passed / 0 failed
- 本会话净增: +236 (1461 -> 1697)

## 转正修复 (0 回归门禁)

| item | 机制 | 增量 | 回归测试 |
|---|---|---|---|
| 110 | 嵌套 function declaration (kind263) | +1 | nested_function_declaration_builds_method |
| 111 | 嵌套 class declaration (kind264) | +6 | nested_class_declaration_builds_class |
| 112 | export default new X() IR 语句 | +2 | export_default_new_builds_stmts |
| 113 | 自定义组件尾随 builder body -> View.create 第2参 | +2 | custom_view_trailing_builder_body |
| 117 | element-access callee -> instanceinvoke | +3 | element_access_callee_instanceinvoke |
| 119 | closure 调用点 name-chain 匹配 | +2 | closure_name_chain_call_site |
| - | 度量方法学纠正 (两侧 timestamps 归一化) | +3 | - |

## Groundwork (0 效果, 待架构修复激活)

- item116a: object-literal 传 namespace_sig_id (前缀打印逻辑已就绪)
- item118: resolve_super_class dotted-name fallback (SDK namespace 成员查找待修)
- item114: C-style for incrementor 移入独立块 (ExifUtil 残差为块序)

## 回退实验 (门禁拦截, 勿重试)

- item115: SDK 类型解析 -> union 序回归 (interning-order 副作用)
- item116b: namespace counter -> lower_closures cfg 越界 panic
- item120: unknown 关键字映射 -> 基线用 UnknownKeyword unclear 形态, 2 回归 + 2 测试失败
- item94/106/109: 早前 map 移除 / namespace AC 限定 / customView 守卫

## 剩余 81 文件三大架构根因

1. 构建顺序: Rust 名字排序 vs TS DFS 依赖序 (customView over/under 9, namespace AC 8)
2. Interning 顺序: type canonicalizer 按 ID 排序 union/newarray (concat_array 5, newarray-order 6, union-order 2 = 13 同根因)
3. 复杂机制/碎片: unknown-dropped 8, qualified-access-fold 5, goto-only-insert 3, closure/块序残差, field-flag/class-modifier 等

## 度量方法学

基线 rust/app-cases/photos-config-noinfer.out 是 rust-anything timestamps 归一化产物。
比较前两侧都须 `re.sub(r'\b\d{2}:\d{2}:\d{2}(?:[.,]\d+)?\b', '[..]', text)` 再 splitlines。
真实 TS<->Rust 等价以归一化后为准。

## 参考 dump 与复现

- 参考: /tmp/opencode/photos-eq152 (易失 tmpfs, 重启即失)
- 重生成: `./rust/app/target/debug/dump-ir --config tests/resources/AppTestConfig.local.json --format text --output <dir> --infer 0`
- TS 基线已在仓库: rust/app-cases/photos-config-noinfer.out (61M, 被根 .gitignore out/ 排除, 不入 git)
- 全量测试: `cd rust/arkts-core && cargo test --quiet --no-fail-fast` (296/0)

## 提交 hygiene

- rust/.gitignore 排除 target/ 与 **/target/
- 826 路径入提交 (824 rust 源码/测试/文档 + AppTestConfig.local.json + AppTest.ts)
- 0 target/, 0 基线 .out, 0 .ir 产物入 git
- rustfmt 组件未安装, 本次未做 cargo fmt
