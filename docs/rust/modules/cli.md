# `arkanalyzer-cli`

路径：`rust/crates/arkanalyzer-cli/src/`。

纯 Rust 命令行。只依赖 `arkanalyzer` 门面，不启动 Node。进程使用 `mimalloc`，分配器不放进库 crate。

`main` 把子命令分成 dump、`cg`、`pta`。解析失败退出码 2。

<a id="cli"></a>

## 1. cli

路径：`main.rs`、`cli.rs`。

### 1.1 特性

默认命令是 dump：建 Scene，可选 `infer_types`，再按格式把每个项目文件写到输出目录。输入是 `--project` 或 `--config`，二者至少给一个。

格式只接受 `text`、`json`、`dot`，对应扩展名 `ir`、`json`、`dot`。只写出项目文件（从 `first_project_file_sig_id` 到文件签名表末尾）。成功时向 stdout 打一行 JSON：`input`、`format`、`outputDir`、`fileCount`。

### 1.2 架构

```text
clap
  → Invocation::Dump | Cg | Pta
Dump → SceneConfig → Scene::build_scene_from_project_dir
     → infer_types(opts.infer)   默认 1
     → dump_file(Text|Json|Dot)
```

`--ohos-sdk-home` 传给 `build_scene_config_from_project`。`--log` 被解析但不改变分析。

### 1.3 关键接口

命令行，不是库 API。

```text
arkanalyzer --project <dir> | --config <json>
            [--format text|json|dot] [--output out/rust]
            [--infer 1] [--ohos-sdk-home <dir>]
            [--threads <n>]
```

| 参数 | 默认 | 作用 |
|---|---|---|
| `--project` / `--config` | 无 | 工程目录或 Scene JSON，至少其一 |
| `--format` | `text` | `DumpFormat` |
| `--output` | `out/rust` | 输出目录 |
| `--infer` | `1` | `Scene::infer_types` 的轮次；`0` 表示不推导 |
| `--ohos-sdk-home` | 无 | SDK 根 |
| `--threads` | `0` | 项目文件解析线程数；`0` 表示按主机并行度自动取值，`1` 关闭并行 |

<a id="cg"></a>

## 2. cg

路径：`cg.rs`。

### 2.1 特性

调用图子命令。算法默认 `rta`，也可选 CHA。输出 JSON 或 DOT。入口方法、可达性查询和边过滤与库的 `CallGraph` 相同；未知算法按配置错误失败，退出码 2。

### 2.2 架构

```text
cg <input> --algorithm rta|cha
  → 门面 cha_call_graph / rta_call_graph / rta_call_graph_from_entries
  → JSON 或 DOT，或 --stats
```

不调用 Node，也不直接依赖 core。

### 2.3 关键接口

```text
arkanalyzer cg <input>
  [-a rta|cha] [-o stdout] [-f json]
  [-e <entry>]... [-r <method>]...
  [--direction forward] [--edges all] [--stats]
  [--ohos-sdk-home <dir>]
```

| 参数 | 默认 | 作用 |
|---|---|---|
| `input` | 必填 | 工程路径 |
| `--algorithm` / `-a` | `rta` | CHA 或 RTA |
| `--format` / `-f` | `json` | `json` 或 DOT |
| `--output` / `-o` | `stdout` | 输出位置 |
| `--entry` / `-e` | 无 | 入口方法，可重复 |
| `--reachable-from` / `-r` | 无 | 可达性查询，可重复 |
| `--direction` | `forward` | 查询方向 |
| `--edges` | `all` | 边过滤 |
| `--stats` | 关 | 只打印 `CallGraphStats` |

<a id="pta"></a>

## 3. pta

路径：`pta.rs`。

### 3.1 特性

指针分析子命令。`--method` 缺省时做 whole-project。上下文与 `k` 跟 `NativeScene.pointerAnalysis` 同一套配置。报告按文本或 JSON 整份输出。

### 3.2 架构

通过门面进入 core 的 `pointer_analysis_for_method` / `pointer_analysis_for_whole_project`。配置是 `PointerAnalysisConfig`：`k` 默认 2，`context` 默认 `func`。

### 3.3 关键接口

```text
arkanalyzer pta <input>
  [-m <method>] [--k 2] [--context func]
  [--output-directory out] [-o stdout] [-f json]
  [--ohos-sdk-home <dir>]
```

| 参数 | 默认 | 作用 |
|---|---|---|
| `input` | 必填 | 工程路径 |
| `--method` / `-m` | 无 | 缺省则全工程 |
| `--k` | `2` | 上下文深度 |
| `--context` | `func` | `func` / `callsite` / `obj` |
| `--format` / `-f` | `json` | 文本或 JSON |
| `--output` / `-o` | `stdout` | 报告位置 |
| `--output-directory` | `out` | 分析输出目录 |
