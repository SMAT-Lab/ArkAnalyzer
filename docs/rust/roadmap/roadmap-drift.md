# 主干漂移与 IR 差异报告

> 生成方式：`cargo xtask parity --json /tmp/parity-r186-final.json`（2026-12-17，HEAD `45c3b568`），
> TS 侧为 `build-oracle.sh` 从 pinned 主干提交构建的 oracle，Rust 侧为 `rust-poc` 工作树。
> 本文件由 [roadmap.md](roadmap.md) §3.4 的同步流程产出；oracle commit 或 Rust parity 变化后重跑并整表替换。

## 1. 口径

| 项 | 值 |
|---|---|
| oracle commit | `cedbda49ab838ad189d9e396b99fa65988961e8c`（`arkanalyzer-master`，`2.0.0-beta.3`） |
| oracle 产物 | 474 个文件，`treeSha256 = 9b101bce66a6eb19c1c27c8808f2e89aae1cf254461673c02784bff43ea9e5fa` |
| oracle tsc | `4.9.5`（`node_modules/.bin/tsc`，即 `ohos-typescript`） |
| 语料 | 主干 `tests/resources` 的 **38 个目录**（`build-oracle.sh --print-resources`） |
| 对比方式 | 每目录 `--infer 1` text IR 逐字节 |

## 2. 汇总（2026-12-17，第 37 轮 parity 收口后）

| 指标 | 2026-12-16 第 4 轮 | 当前 |
|---|---|---|
| 语料目录 | 38 | 38 |
| 逐字节一致 | 26 | **38** |
| 有差异 | 12 | **0** |
| 差异行 | +972 / −869 | **+0 / −0** |

全部 38 个目录（含 `Sdk`、`type`、`callgraph`、`save`、`exports`、`viewtree`、`classTransformer`、`model`、`pta`、`arkIRTransformer`、`reachingDef`、`inferType`）均为逐字节一致。

> 2026-12-16 之后的收口记录（每轮提交与负结果）见 [baseline.md](../memory/baseline.md) 第一百五十七至
> 一百八十一轮；本轮工作树仍多出的 6 个分支专属 fixture 不在 pinned 语料内，`parity` 跳过并提示。

## 3. 最后一轮关闭的差异（2026-12-17 第 5 轮 worktree）

| 位置 | 修复 |
|---|---|
| `inferType` `[1, 'hello', new Sample()]` newarray 联合顺序 | 数组字面量里的 fresh `new C()` 保留 temp 类成员，并移植 `upgradeRetiredType` 让持有者升级到正式类（`007c5622`→`4aae8b63`） |
| `BigInt.toLocaleString` 的 `Intl.LocalesArgument` | SDK 签名推断解析 namespace-qualified alias；SDK namespace 共享默认类时，当前文件声明的 alias 锚定到本文件自己的 namespace 默认方法签名（`5bcee4fe`→`f068ddef`） |
| `recursiveMapPush` 的 `if (!map)` 条件 | `Map.get` 返回的 alias-bearing `V|undefined` 不被 TS 当作 class union 翻转；negated operand 重新解析 invoke 特化返回类型，保持 `%1 != 0`（`22c306c8`→`4b2ca4c8`） |
| `inferType` 文件数 292 vs 291 | `softlink.ts` 是 broken symlink：TS 枚举到它、读取失败后仍写空 `softlink.ts.ir`；Rust 在读取失败且为 symlink 时注册空 `ArkFile`，文本 dump 产出同样的空文件（`d369c010`） |

结果：**38/38 exact、0 diff、+0/−0**。`cargo test --workspace --locked` 868/0、fmt/clippy 干净；
`cargo xtask profile scene_board`：总耗时 85.45→49.10 s（−42.5%）、RSS 峰值 3,430.9→3,227.3 MB（−5.9%）。

## 4. 历史（2026-12-16 第 4 轮）与已关闭类别

- 2026-12-16 第 4 轮为 26/38、+972/−869，当时六类差异：A 内建/未知解析方向、B 内建签名与重载泛型、
  C 语句/表达式形态、D 类型打印与身份顺序、E 导出语句、F 默认体。
- 之后通过多轮修复（含 2026-12-17 的四次 worktree 并行）全部关闭，当前只剩 `inferType` 3 行（见 §3）。
  关键经验：`InvokeExprData.signature` 不能直接删（承载三处 ids 还原不出的信息）；共享 `CARGO_TARGET_DIR`
  会残留旧 worktree 的 `CARGO_MANIFEST_DIR`，合并后需用全新 target 复验；`git stash` 在 worktree 间共享。
- 已试过但撤回的改动与逐轮结果保留在 [baseline.md](../memory/baseline.md) 与 git 历史中（含
  `roadmap-drift.md` 旧版第 4 轮记录）；不要重复尝试：全局 union 插入顺序、宽泛 interface 延迟解析、
  删除 `InvokeExprData.signature`、无差别优先顶层同名类等。

## 5. 复现

```bash
cd rust
cargo xtask oracle --check                 # 确认 oracle 与 rust/oracle.lock.json 一致
cargo xtask parity --json /tmp/parity.json # 38 个语料目录
cargo xtask parity inferType --json /tmp/inferType.json
```

单目录排查：

```bash
rust/scripts/compare-ts-ir.sh tests/resources/inferType 1
```
