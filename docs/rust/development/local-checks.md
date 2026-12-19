# 本地检查

## 推荐命令

在 `rust/` 目录：

```bash
cargo xtask check
cargo xtask check-all
cargo xtask fix
```

IR 对齐与性能基线：

```bash
# TypeScript / Rust IR 逐字节对比（默认只打摘要，退出码 0）
cargo xtask parity
# 只跑名字包含 cfg 的资源
cargo xtask parity cfg
# 作为门禁：有 diff 时退出非 0
cargo xtask parity --fail-on-diff
# 输出机器可读报告（每个资源的 pass/diff 与增删行数）
cargo xtask parity --json /tmp/parity.json
# 差异预算：超过 N 个资源有 diff 时退出非 0（当前全量为 0）
cargo xtask parity --max-diff 0
# 基线棘轮：与既有 JSON 报告比较，任何资源差异变大即失败
cargo xtask parity --json /tmp/parity.json
cargo xtask parity --baseline /tmp/parity.json

# Rust Scene 构建：固定 perf profile（release 优化并保留行号）
cargo xtask profile tests/resources/viewtree
cargo xtask profile tests/resources/viewtree --retain-source
# 已登记仓库（目前 photos / scene_board）：克隆 fixtures/<name>，并和 baseline/<name>.json 对比
cargo xtask profile photos

# 热点采样与分配计数都是可选项（默认关闭，避免拖慢大工程）
cargo xtask profile scene_board --hot                      # sample(1)，默认 20 ms 间隔、10 s 窗口
cargo xtask profile scene_board --hot --sample-interval-ms 50 --sample-seconds 5
cargo xtask profile scene_board --alloc-count              # 打开 CountingAllocator
```

- 输出里的 `build` 是 `cargo build --profile perf` 的编译时间，`run` 是场景构建 + 推理的墙钟；采样只在 `run` 的前 `--sample-seconds` 秒内挂载。
- 采样用 macOS `/usr/bin/sample`；`--hot` 或 `--hot-top N` 触发，都不给则完全不挂采样。
- `allocations` 行只在 `--alloc-count` 时打印，否则显示 `off (pass --alloc-count)`；它的代价是每次分配两个原子操作。
```

`parity` 需要 `bash` 与 `NODE_BIN` 指向的 node（默认 `node`），TS 侧走 `build-oracle.sh` 构建的 oracle（见下节）。

native 双跑门禁（拆分/快照/IR 与 TS 模型逐实体对比）：

```bash
# 构建 addon（debug 即可）并拷到测试加载路径
cd rust && cargo build -p arkanalyzer-napi && cp target/debug/libarkanalyzer_napi.dylib /tmp/ark-native-test.node

# 运行 native 单测（含 native-parity：文件/类/方法/字段、text IR、CHA 节点/边、PTA per-local 计数）
ARKANALYZER_NATIVE_PATH=/tmp/ark-native-test.node npm run test:native
```

回滚开关：`ARKANALYZER_LEGACY_TS=1` 优先于 `ARKANALYZER_NATIVE=1`，强制走纯 TS 路径。

强制 native 覆盖检查（默认已是 `on`，失败即回归）：

```bash
ARKANALYZER_NATIVE_PATH=/tmp/ark-native-test.node ARKANALYZER_NATIVE_MODE=on \
  npx vitest run --exclude tests/unit/cppCore
```

默认模式是 `on`（`ARKANALYZER_NATIVE_MODE`）：必须加载 native；`auto` 表示能加载就用，否则静默走 TS。
native 测试里做 TS 侧对照时需显式设置 `ARKANALYZER_LEGACY_TS=1`（`native-parity` / `scene-proxy` 已封装）。


含义：

| 命令 | 内容 |
|---|---|
| `cargo xtask check` | `cargo fmt --check` + `cargo clippy -D warnings` |
| `cargo xtask check-all` | check + `cargo test --workspace --locked` + `cargo doc` |
| `cargo xtask fix` | `cargo fmt` + `cargo clippy --fix` |
| `cargo xtask doc` | 只生成对外 API 文档（仅 `arkanalyzer`）；`--open` 直接打开，`--workspace` 出整仓文档 |

`cargo xtask` 由 [rust/.cargo/config.toml](../../../rust/.cargo/config.toml) 的 alias 提供，不需要额外安装。

`cargo xtask check-all` 里的文档步骤用 `cargo doc --workspace`（覆盖全部 crate，用于文档 lint），会把整仓文档写进 `target/doc`；需要对外发布版文档时再跑一次 `cargo xtask doc`，它会清空并只重建 `arkanalyzer`。

## TS / Rust IR 对比

Rust 的门禁要比较 TS 与 Rust 的 `--infer 1` text IR。TS 侧一律由 `build-oracle.sh` 从 pinned 主干提交构建，**不使用检出目录里的 `lib/`**（它无法由源码复现，见 [roadmap.md](../roadmap/roadmap.md) §2.5 与决策 D7）。

```bash
# 换主干版本后：构建 oracle 并改写锁（rust/oracle.lock.json 需要提交）
rust/scripts/build-oracle.sh --write-lock

# 校验 oracle 与锁一致：commit + tsc 版本 + 产物树 hash
rust/scripts/build-oracle.sh --check

# 打印已构建 oracle 的根（内部含 lib/）
rust/scripts/build-oracle.sh --print-root

# 单项目逐字节对比（TS 侧自动走 oracle）
rust/scripts/compare-ts-ir.sh tests/resources/model 1

# 没有独立 node 时，可用 Electron 的 Node 模式
NODE_BIN="/Applications/DeepSeek Harness.app/Contents/MacOS/DeepSeek Harness" \
ELECTRON_RUN_AS_NODE=1 \
rust/scripts/compare-ts-ir.sh tests/resources/model 1
```

输出为空表示逐字节一致；有 diff 时按文件输出。

oracle 规则：

- 缓存目录 `rust/target/oracle/<sha12>/`（已 gitignore）；换 commit 自动重建，同 commit 复用。
- 主干源码来源优先级：`--repo` > `ARKANALYZER_MAINLINE` > `../arkanalyzer-master` > 本仓库；版本优先级：`--commit` > `ARKANALYZER_ORACLE_COMMIT` > `rust/oracle.lock.json` > `master`。
- `ARKANALYZER_ORACLE=<root>` 指定已构建的 oracle；不设置时由 `compare-ts-ir.sh` 自动解析。
- 锁里记 `commit` / `tscVersion` / `files` / `treeSha256`；任何一个变了，`--check` 都会失败并要求重新评审差异。
- 当前锁定：`cedbda49ab83`（`arkanalyzer-master` 的 HEAD，`2.0.0-beta.3`），474 个产物文件。

## Clippy 阈值

[rust/clippy.toml](../../../rust/clippy.toml) 配置：

```toml
too-many-arguments-threshold = 7
type-complexity-threshold = 250
excessive-nesting-threshold = 4
```

参数数量、类型复杂度和嵌套深度由 Clippy 强制；嵌套深度按 Clippy 的块嵌套口径统计（impl 与函数体块也计入）。已移植的 legacy 模块（parser、value_transformer、cfg_builder、builders、scene、registry）存在少量模块级 `allow`，原因是保留 TS 原函数签名，属于迁移债。新代码不得新增此类豁免；超过 7 个参数应使用 context struct 或拆函数。

## Git hooks

仓库提供可选钩子：

- `.githooks/pre-commit`：只有暂存了 `rust/**/*.rs` 时才跑 `cargo fmt --check`
- `.githooks/pre-push`：跑完整 `cargo xtask check-all`

每个 clone 需要手动启用一次：

```bash
git config core.hooksPath .githooks
```

紧急情况可临时跳过：

```bash
git commit --no-verify
git push --no-verify
```

## rust-analyzer

VS Code 建议配置：

```json
{
    "rust-analyzer.check.command": "clippy",
    "rust-analyzer.check.extraArgs": [
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings"
    ],
    "editor.formatOnSave": true
}
```

## 与 CI 对齐

CI 工作流 [.github/workflows/rust-ci.yml](../../../.github/workflows/rust-ci.yml) 执行：

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo xtask oracle --check
ARKANALYZER_REQUIRE_TS_ORACLE=1 cargo test --workspace --locked
cargo xtask parity --fail-on-diff
cargo doc --workspace --no-deps
```

`save_baseline.rs` 在 `cargo test` 里现场 dump pinned oracle 的 text IR，不再读取入库的 `.ir` 快照。没有 Node 或 oracle 时该测试跳过；CI 设置 `ARKANALYZER_REQUIRE_TS_ORACLE=1`，缺 oracle 即失败。

本地提交前至少跑 `cargo xtask check`；改公共 API 或发布前跑 `cargo xtask check-all`。

## 无系统 Node 时的 TS 侧检查

若本机没有独立 `node`/`npm`（例如只有 Electron），可用 shim 复用其内置 Node：

```bash
mkdir -p /tmp/node-shim
cat > /tmp/node-shim/node <<'EOF2'
#!/bin/sh
export ELECTRON_RUN_AS_NODE=1
exec "/Applications/DeepSeek Harness.app/Contents/MacOS/DeepSeek Harness" "$@"
EOF2
chmod +x /tmp/node-shim/node
```

`script/npmInstall.js` 要求 `node_modules/ohos-typescript` 为 OpenHarmony 6.0 Release 的 4.9.5-r4，并带有版本标记。准备好之后：

```bash
git clone --depth 1 https://gitee.com/yifei-xue/arktools.git
rm -rf node_modules/ohos-typescript
mkdir -p node_modules/ohos-typescript
tar -xzf arktools/lib/ohos-typescript-4.9.5-r4-OpenHarmony-6.0-Release.tgz -C node_modules/ohos-typescript --strip-components=1
printf 'ohos-typescript-4.9.5-r4-OpenHarmony-6.0-Release' > node_modules/ohos-typescript/.ohos-typescript-version
```

```bash
PATH=/tmp/node-shim:$PATH pnpm install --ignore-scripts
PATH=/tmp/node-shim:$PATH node node_modules/typescript/bin/tsc --noEmit -p tsconfig.json
PATH=/tmp/node-shim:$PATH node node_modules/typescript/bin/tsc -p tsconfig.prod.json
PATH=/tmp/node-shim:$PATH node node_modules/vitest/vitest.mjs run
PATH=/tmp/node-shim:$PATH node node_modules/vitest/vitest.mjs run tests/unit/native
```

`pnpm run build` 的 `prebuild` 步骤会调用 `npm`（用于安装 ohos-typescript tarball），在无 npm 的环境需按上述方式手动准备。

## IR 基线对比（脚本已入库）

```bash
bash script/diag/parity-all.sh                # 全量：27/36，附每个差异资源的行数
bash script/diag/parity-one.sh cfg            # 单资源；参数必须是 tests/resources 下一级目录名
```

两者都从同一 project 根生成 TS 与 Rust 输出，避免了「一侧用子目录、一侧用资源根」导致的路径前缀差异（该陷阱曾使同一 fixture 被读成 4 行或 136 行）。

环境变量：`PARITY_WORKDIR`（默认 `/tmp/arkanalyzer-parity`）、`PARITY_NODE`、`PARITY_TS_DUMP`、`PARITY_SKIP`。

当前基线（2026-12-12）：

```text
text_pass=27/36
Sdk 606 · cfg 940 · model 265 · inferType 214 · type 188
arkIRTransformer 131 · save 79 · exports 39 · classTransformer 20
```

## native-on 门禁

```bash
# 以 ARKANALYZER_NATIVE_MODE=on 跑 TS 全量，输出机器可读报告
NODE_BIN=$(command -v node) cargo xtask native-on --json /tmp/native-on.json
# 与基线比较：失败数增加则退出非 0（当前基线 50 failed / 1634 passed）
cargo xtask native-on --baseline /tmp/native-on.json
```

当前基线：**39 failed / 1645 passed（15/131 文件）**。

`--filter <pattern>` 可只跑匹配的测试文件（快速迭代），例如：

```bash
cargo xtask native-on --filter tests/unit/cg/rta
# native-on: 5 failed / 14 passed tests
```

`--json` 报告同时包含 `failures` 数组（`FILE > describe > it` 全名），便于跨改动做失败集合 diff。

`native-on` 会自动设置 `ARKANALYZER_NATIVE_MODE=on`、`ARKANALYZER_NATIVE_PATH`（默认
`/tmp/ark-native-test.node`）与 `NO_COLOR`，解析 vitest 摘要并写
`{testsFailed,testsPassed,filesFailed,filesPassed}`。
