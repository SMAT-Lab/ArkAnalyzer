# 主干前向移植验证（R0-b）

> 目的：在不改写 `rust-poc` 454 个提交历史的前提下，验证「`rust/` + `src/native` 补丁栈」能否落在
> pinned 主干（`cedbda49`）上，并量出需要决策的差异面。
> 结论：**可以**——类型检查全绿，native 用例 57/58 通过（唯一失败是缺失的分支专属 fixture），Rust 构建正常。
> 生成时间：2026-12-16。对应 [roadmap.md](roadmap.md) §3.5 R0-b、§4 第 2 项。

## 1. 组装方式（可复现）

前向移植 = 主干树 + 分支的**加性**资产，不重放 454 个提交：

```bash
git -C ../arkanalyzer-master archive cedbda49ab83 | tar -x -C /tmp/port
cd <arkanalyzer>
cp -R rust /tmp/port/rust                                  # 主干没有 rust/，零冲突
cp -R src/native /tmp/port/src/native                      # 分支新增 9 文件
cp -R src/save/json/JsonDeserialization.ts /tmp/port/src/save/json/
for f in src/Scene.ts src/save/json/JsonDto.ts src/callgraph/pointerAnalysis/PointerAnalysis.ts; do
    cp "$f" "/tmp/port/$f"                                 # 主干未改动这 3 个文件（实测）
done
cp -R tests/unit/native /tmp/port/tests/unit/native
ln -sfn "$PWD/node_modules" /tmp/port/node_modules
```

`package.json` 需要手工合并：保留主干的 `perf:scene_board`（分支把这行删了），加入分支的
`test:native` 与 `optionalDependencies`。

> port 树里的 `rust/` 是**快照**。改了工作仓库的 Rust 代码后，要么重跑本节、要么只 `cp` 改动的 crate，
> 然后重建 addon（`cargo build -p arkanalyzer-napi`）再跑用例；TS 侧同理，`cp src/native/*` 即可。
> `rust/target` 不要拷（本机 39 GB）。

## 2. 验证结果

组装树位置：`/Users/sunbo/code/knowlegebase/arkanalyzer-port`（不放在 `/tmp`：macOS 上 `/tmp` 是 `/private/tmp` 的符号链接，会污染路径相关用例）。

| 检查 | 命令 | 结果 |
|---|---|---|
| 类型检查（主干模型 + 门面补丁） | `npx tsc --noEmit` | **通过，0 error** |
| Rust 构建 | `cargo build -p arkanalyzer-napi` | 通过 |
| native 用例（主干预设语料） | `ARKANALYZER_NATIVE_PATH=… npx vitest run tests/unit/native` | **57 passed / 1 failed / 1 skipped** |
| 主干全套件（纯 TS 路径） | `ARKANALYZER_NATIVE_MODE=off npx vitest run --exclude tests/unit/cppCore` | **1751 passed / 4 failed / 39 skipped**；其中 3 条是强制 `MODE=off` 造成的环境干扰（单独复跑 17/17 通过），真实失败 1 条 = `ModuleBuilder` symlink |
| 主干全套件（强制 native） | `ARKANALYZER_NATIVE_MODE=on ARKANALYZER_NATIVE_PATH=… …` | **1791 passed / 2 failed**（R2-a 修复后；修复前 1787/6） |
| 同一套件 + 6 个分支 fixture | 同上，先把 6 个 fixture 拷进 `tests/resources` | **1792 passed / 1 failed**（仅主干 `ModuleBuilder` symlink 环境用例） |

失败项逐个定性（修复前 6 条）：

| 失败 | 定性 | 证据 |
|---|---|---|
| `ModuleBuilder › deduplicates symlinks` | **主干自身环境问题**，与移植无关 | 在纯主干检出（`arkanalyzer-master`）上跑同一条用例同样失败（`expected undefined not to be undefined`，macOS realpath） |
| `native/facade-api › exposes namespaces…` | 缺 fixture `nsAnonObject` | 分支专属语料，主干没有（§3-2） |
| `core/model/ArkNamespace` ×4（native 路径） | **门面缺口：命名空间镜像丢了位置信息** | 期望 `[[16,1]]` 得到 `[]`；同一用例在 `NATIVE_MODE=off` 下 10/10 通过 |

关键结论：

- 主干 `Stmt.block` / `BasicBlock.cfg` / packed `LineCol` 这些模型改动**没有**打破门面（`JsonDeserialization.ts` 本已按「先建块、再挂语句」实现）：`native-parity`（场景与单文件快照、text IR 对比）、`pta-parity`、`batch-api`、`module-snapshot` 全部通过。
- 强制 native 的失败面从旧文档的「619/1667」收敛到 **2 个真实缺口**（命名空间位置、缺失 fixture），其中命名空间位置已在 R2-a 修复；补齐 fixture 后只剩主干自身的 symlink 环境用例。门面已经跟上了主干模型，R2 不需要「深层镜像重做」。

## 3. 差异面（需要决策）

| # | 差异 | 规模 | 处置建议 |
|---|---|---|---|
| 1 | `package.json` 冲突 | 主干加了 `perf:scene_board`，分支删了它并加了 `test:native` | 合并：两者都保留 |
| 2 | 分支专属语料 6 个（`nsAnonObject` 等） | 6 目录 | D9：上游进主干，或改用主干语料（会让上面那条失败消失，但丢掉该场景覆盖） |
| 3 | `callgraph/rta_*` 语料 | 15 个文件 | 无测试引用，建议随 R3 一起上游进主干 |
| 4 | ViewTree 测试重写 | 主干 `ViewTree.test.ts` 557 行 + 15 个 `ExpectView.ts`；分支改成 101 行 + `viewtree-cases.json`（2,582 行） | **不并入 R0**：主干的期望文件是 C3 基线，保留；分支的数据驱动用例作为 R3 的 Rust 侧 golden |
| 5 | 分支删除主干 14 个资源文件 | 其中 16 个在 `viewtree/` | 同上，R0 不动主干期望文件 |

其余差异（`docs/rust/*` 全部为新增、`rust/` 全部为新增）无冲突。

## 4. 已修复与遗留

### 4.1 已修复：命名空间位置镜像（R2-a，2026-12-16）

`ArkNamespace.test.ts` 在 native 路径从 **6/10 → 10/10**。改动三处，缺一不可：

| 层 | 文件 | 改动 |
|---|---|---|
| parser | `rust/crates/arkanalyzer-parser/src/parser.rs` | 嵌套 `ModuleDeclaration` 的 `pos` 原来沿用外层声明（`namespace A.B` 的内层 `B` 也指向 `namespace` 关键字），改为取该段标识符的 `pos`；TS 的 `node.getStart()` 正是段首 |
| napi | `rust/crates/arkanalyzer-napi/src/api/namespace.rs` | 新增 `NativeNamespace.getOriginFullPositions(): PositionDto[]`（读模型里已有的 `origin_full_positions`） |
| 门面 | `src/native/binding.d.ts`、`src/native/scene-proxy.ts` | 建命名空间时用 `setOriginFullPositions()` 注入位置 |

回归证据：`cargo test --workspace --locked` 854 passed / 0 failed；`fmt`/`clippy` 干净；IR parity 不变（25/38 exact、13 diff）——位置只影响模型，不影响 text IR。

### 4.2 遗留与 R2 输入

1. ~~命名空间位置镜像~~（已修复，见 §4.1）。
2. **JSON DTO 不带命名空间位置**：`NamespaceDto`（主干 TS 与 Rust `save/json.rs` 一致）只有 `signature/classes/namespaces`，`--format json` 往返会丢位置；mirror 走 napi，不受影响。若下游需要 JSON 也带位置，属主干 JSON 契约变更，另立条目。
3. **`nsAnonObject` fixture**：随 §3-2 的 D9 决策一起处理；不解决则 `facade-api` 少一条覆盖。
4. **主干 `ModuleBuilder` symlink 用例**：主干自身环境问题，R0/R2 都不应把它算作回归；CI 上需要固定路径或跳过。
5. ✅ **已完成：分支历史 rebase 到主干**（2026-12-16，维护者决定）。
   - `git fetch ../arkanalyzer-master master:refs/heads/mainline`（`mainline` = `cedbda49`）
   - `git rebase -X ours mainline`：450 个提交重放，冲突一律取主干（D8）
   - 工作树快照（本文件与 round 1–6 的改动）以 `wip/pre-mainline-rebase` 分支 cherry-pick 回 `rust-poc`
   - 结果：`src/` 相对主干只剩门面补丁栈（13 文件、+2,669 −2），无 core 语义改动
   - 复验：`tsc --noEmit` 0；`cargo test --workspace --locked` 860 passed / 0 failed；`fmt`/`clippy` 干净；
     `cargo xtask oracle --check` 通过；IR parity 26/38（与 rebase 前一致）；TS 全套件 1777 passed / 3 failed，
     3 条均为强制 `MODE=off` 造成的环境干扰（单独复跑 17/17）
   - 回滚点：tag `pre-mainline-rebase-20261216`（旧 tip `0db05944`）
   - 未做：远端 force-push（`bbsun/rust-poc` 仍是旧历史）

## 5. 复现

```bash
# 组装
bash -c 'see §1'
# 类型检查
cd /tmp/port && npx tsc --noEmit
# native 用例
cd /tmp/port/rust && CARGO_TARGET_DIR=/tmp/port-target cargo build -p arkanalyzer-napi
cp /tmp/port-target/debug/libarkanalyzer_napi.dylib /tmp/ark-native-port.node
cd /tmp/port && ARKANALYZER_NATIVE_PATH=/tmp/ark-native-port.node npx vitest run tests/unit/native
```
