# 主干漂移与 IR 差异报告

> 生成方式：`cargo xtask parity --fail-on-diff --json /tmp/ark-parity-a265.json`（2026-12-19，Rust 工作树 `5d638b74`），
> TS 侧为 `build-oracle.sh` 从 pinned 主干提交构建的 oracle，Rust 侧为 `rust-poc` 工作树。
> 本文件由 [roadmap.md](roadmap.md) §3.4 的同步流程产出；oracle commit 或 Rust parity 变化后重跑并整表替换。

## 1. 口径

| 项 | 值 |
|---|---|
| oracle commit | `a26551964c655d8240191a6dfecee93e763fcc2c`（`arkanalyzer-master`，`2.0.0-beta.3`，2026-12-18） |
| 相对旧锁 | `cedbda49` → `a2655196`：10 个提交；非 C++ `src` 41 个文件、+855 / −267 行 |
| oracle 产物 | 478 个文件，`treeSha256 = 8e7704707cdfbb01049d0658e29af09cabf4c228e95f0c56312460f082c91b44` |
| oracle tsc | `4.9.5`（`node_modules/.bin/tsc`，即 `ohos-typescript`） |
| 语料 | 主干 `tests/resources` 的 **38 个目录**（`build-oracle.sh --print-resources`） |
| 对比方式 | 每目录 `--infer 1` text IR 逐字节 |

## 2. 汇总（2026-12-19 当前锁定基线）

| 指标 | 2026-12-16 旧记录 | 当前 |
|---|---|---|
| 语料目录 | 38 | 38 |
| 逐字节一致 | 26 | **38** |
| 有差异 | 12 | **0** |
| 差异行 | +972 / −869 | **+0 / −0** |

全部 38 个目录（含 `Sdk`、`type`、`callgraph`、`save`、`exports`、`viewtree`、`classTransformer`、`model`、`pta`、`arkIRTransformer`、`reachingDef`、`inferType`）均为逐字节一致，详见本报告生成时的 parity JSON。

同日 `cargo test --workspace --locked`：**1095 passed / 0 failed / 1 ignored**（169 个 suite，含 doctest）；save 的 DOT/source/JSON golden 也已用新 oracle 重新生成并只更新了 oracle 元数据，内容无差异。

当前锁定的完整值是 `rust/oracle.lock.json` 中的：
`commit=a26551964c655d8240191a6dfecee93e763fcc2c`、`tscVersion=4.9.5`、`files=478`、
`treeSha256=8e7704707cdfbb01049d0658e29af09cabf4c228e95f0c56312460f082c91b44`。

> `tests/resources` 中的 6 个分支专属 fixture 不在 pinned 语料内，`parity` 会跳过并提示：`condExprTempBranch`、`emptyForLoop`、`genericTypeLiteral`、`moduleMainEntry`、`nsAnonNumbering`、`nsAnonObject`。它们不作为当前 38 目录门禁的一部分。
>
> 2026-12-16 的 26/38 差异与后续逐轮关闭过程是历史记录，见 [baseline.md](../memory/baseline.md)；当前没有已知的 IR 差异，旧报告中的具体差异条目已不再适用。

## 3. 复现

```bash
cd rust
cargo xtask oracle --check
cargo xtask parity --fail-on-diff --json /tmp/parity.json
```

单目录排查：

```bash
rust/scripts/compare-ts-ir.sh tests/resources/inferType 1
```
