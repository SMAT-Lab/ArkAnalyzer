# arkanalyzer-xtask

ArkAnalyzer Rust 的开发期命令。不发布，也不进入使用者的依赖图。它调度 `cargo`、Node 和仓库脚本；Scene 构建发生在被拉起的 example 里，xtask 自己不做分析。

在 `rust/` 目录执行。别名来自 [`rust/.cargo/config.toml`](../../.cargo/config.toml)：

```bash
cargo xtask <command> [args]
```

不带命令，或命令名无法识别时，打印用法并以退出码 0 结束。工程路径相对于 ArkAnalyzer 仓库根（`arkanalyzer/`），不是 `rust/`。

进程启动时若环境里没有 `RUST_BACKTRACE`，xtask 会把它设为 `1`。这个值会传给它拉起的 `cargo`、example 和脚本。已经设置过的值保持不变，包括 `0` 和 `full`。

## 命令

| 命令 | 作用 |
|---|---|
| `check` | `cargo fmt --check` 与 `cargo clippy -D warnings` |
| `check-all` | `check`，再加 `cargo test --workspace --locked` 与 `cargo doc --workspace` |
| `fix` | `cargo fmt` 与 `cargo clippy --fix` |
| `doc` | 生成 `arkanalyzer` 的 API 文档，并核对首页链接 |
| `native-smoke` | 构建 napi addon，再跑 `script/native/smoke.js` |
| `profile` | 直接构建 Rust Scene。`--debug`（缺省）或 `--release` |
| `native-on` | 用 `ARKANALYZER_NATIVE_MODE=on` 跑 TypeScript 测试 |
| `parity` | 对比 `tests/resources` 的 TypeScript / Rust IR |
| `version` | 打印 workspace 版本 |

### `check` / `check-all` / `fix`

```bash
cargo xtask check
cargo xtask check-all
cargo xtask fix
```

`check-all` 里的文档步骤覆盖整个 workspace，用来做文档 lint。要对外的 `arkanalyzer` 文档用 `doc`。

### `doc`

```bash
cargo xtask doc
cargo xtask doc --open
cargo xtask doc --workspace
```

| 参数 | 作用 |
|---|---|
| `--workspace` | 为整个 workspace 生成文档。缺省只生成 `arkanalyzer` |
| `--open` | 生成后打开文档 |

缺省会先清掉 `target/doc`，再检查 `target/doc/arkanalyzer/index.html` 里指向的页面是否都生成了。`CARGO_TARGET_DIR` 会改变这个目录。

### `native-smoke`

```bash
cargo xtask native-smoke
```

先 `cargo build -p arkanalyzer-napi`，再在仓库根执行 `script/native/smoke.js`。Node 可执行文件读 `ARKANALYZER_NODE`，缺省是 `node`。

### `profile`

直接在 Rust 进程里构建 Scene 并做类型推导，不经过 napi。缺省是 debug 构建，`--release` 走优化构建：

```bash
cargo xtask profile
cargo xtask profile --release tests/resources/viewtree 1
cargo xtask profile photos --release
```

| 参数 | 缺省 | 作用 |
|---|---|---|
| `--debug` | 是 | debug 构建 |
| `--release` | | release 优化，并保留行号表（Cargo profile 名是 `perf`） |
| `<project>` 或 `--project <path>` | `tests/resources/scene` | 要构建的工程目录。两种写法不要同时用。位置参数如果是已登记的仓库名，则克隆该仓库并对比基线 |
| `<infer_times>` 或 `--infer <n>` | `1` | 类型推导轮数 |
| `--retain-source` | 关 | 默认保存源码 |
| `--hot-top <n>` | debug 不采样；release 为 `20` | 终端打印的场景热点条数。`0` 不采样。采样间隔 10ms |
| `--out <dir>` | `output/rust-perf/<UTC 时间戳>/` | 产物目录 |
| `--json <path>` | | 把 `summary.json` 再复制一份到这里 |

`--debug` 和 `--release` 只能写一个。`--release` 第一次会编译优化后的依赖。

已登记的仓库在 `src/profile/repo.rs` 的 `REPOS` 里。目前只有 `photos`，和 `tests/samples/perf/main.ts` 用同一套工程和基线。以后加 opencv、scene_board 时在这张表里加一行即可。

```bash
cargo xtask profile photos
cargo xtask profile photos 1 --release
```

本地没有 `tests/samples/perf/fixtures/<name>` 时，会 `git clone --depth 1` 表里的地址。跑完后用 `tests/samples/perf/baseline/<name>.json`（TypeScript 基线）对比总耗时、RSS 峰值、工程文件 / 类 / 方法数，以及 `buildScene`→`builder`、`inferTypes`。`buildConfig` 在 Rust 里没有对应阶段。对比只打印差值，不因变慢或变快而失败。

终端先给出墙钟时间、Scene 计时、RSS 峰值、分配次数和请求字节数，再打印阶段报告和 RSS 增减最大的阶段。分配计数来自 example 里的计数分配器，范围是 Scene 构建加类型推导，口径是请求字节而不是退出时的存活堆。

热点函数只在 macOS 的 release 构建上采集，工具是 `/usr/bin/sample`，间隔 10ms，最多采 20 秒，之后构建不再被采样器暂停。debug 不采样，除非显式传入 `--hot-top`。等待中的线程（`__semwait_signal`、`kevent` 等）和分配器叶子（`malloc` / `free` / `memmove`）会从函数列表里分开汇总。`sample` 默认不列出出现次数少于 5 的栈。其它平台仍输出时长和内存，热点一节说明没有采样器。工程特别小、进程在采样器挂上之前就退出时，热点一节会写明没有采到。

一次运行的产物：

| 文件 | 内容 |
|---|---|
| `stage-report.txt` | 阶段耗时、RSS、签名计数 |
| `scene.json` | 模型规模、分配计数和阶段 JSON |
| `summary.json` | 墙钟、峰值、分配、阶段和热点的合并报告 |
| `rust-hot.txt` | `sample` 的原始输出（仅 macOS） |
| `sample.log` | `sample` 的进度（仅 macOS） |

### `native-on`

用 `ARKANALYZER_NATIVE_MODE=on` 跑 Vitest，并排除 `tests/unit/cppCore`。测试失败本身不改变退出码；退出码非 0 表示跑不起来、摘要无法解析、JSON 写失败，或相对 `--baseline` 失败数变多。

```bash
cargo xtask native-on
cargo xtask native-on --filter tests/unit/native
cargo xtask native-on --json /tmp/native-on.json
cargo xtask native-on --baseline /tmp/native-on.json
```

| 参数 | 作用 |
|---|---|
| `--filter <pattern>` | 传给 Vitest 的测试过滤 |
| `--json <path>` | 写出失败数、通过数和失败文件名 |
| `--baseline <json>` | 与已有报告的 `testsFailed` 比较，变多则失败 |

Node 读 `NODE_BIN`（缺省 `node`）。addon 路径读 `ARKANALYZER_NATIVE_PATH`（缺省 `/tmp/ark-native-test.node`）。

### `parity`

对 `tests/resources` 下每个子目录跑 `rust/scripts/compare-ts-ir.sh`。缺省只打印摘要，有差异也以退出码 0 结束。

```bash
cargo xtask parity
cargo xtask parity cfg
cargo xtask parity --fail-on-diff
cargo xtask parity --json /tmp/parity.json
cargo xtask parity --max-diff 13
cargo xtask parity --baseline /tmp/parity.json
```

| 参数 | 作用 |
|---|---|
| `<filter>` | 只跑目录名包含这段文字的资源 |
| `--fail-on-diff` | 任一资源有差异就失败 |
| `--json <path>` | 写出每个资源的通过与否和增删行数 |
| `--max-diff <n>` | 有差异的资源数超过 n 就失败 |
| `--baseline <json>` | 与已有报告比较，任一资源的变更行数变大就失败 |

需要 `bash`。Node 读 `NODE_BIN`，缺省是 `node`。

### `version`

```bash
cargo xtask version
```

打印 `arkanalyzer-xtask` 的 workspace 版本。
