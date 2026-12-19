# Rust 引擎接入 C++ 前端：方案分析

> 状态：分析稿（未实施），2026-12-11。对应 roadmap 中 **M4.9 C++ / ABC 前端** 的 C++ 部分。
> 2026-12-16 决策（roadmap 11.1 D2 / ADR-011）：C++ 与 ABC **不进入 2.1.0**，本条只作为 2.2 或独立产品线的方案输入；
> 若启动，先做「`.ast.flat` 解码 + 最小模型」的独立立项评估。
> 结论先行：**复用现有 Clang dumper，把边界放在进程（`.ast.flat` + 批量 runner），Rust 侧新写解码器与 C++ 模型/IR 构建**；不重写 Clang 前端。

---

## 1. 现状（事实）

### 1.1 C++ 流水线是三段式

```
project files ──► CppFrontend ──► AstParser.runCppAst(manifest)
                        │                   │
                        │                   ▼
                        │        astJsonDumper.node（N-API，LibTooling）
                        │                   │ 每 TU 一个 .ast.flat
                        │                   ▼
                        └──────◄── 解码 FlatBuffers（CxxAstNode）
                                    │
                                    ▼
                            cppFrontend builders ──► ArkFile / ArkClass / ArkMethod / ArkBody
```

- 入口：`src/frontend/cppFrontend/CppFrontend.ts:28-33` → `prepareArkFile`（`src/frontend/cppFrontend/model/builder/ArkFileBuilder.ts:185-210`）。
- **当前是「每文件一次 dumper 进程内调用」**：`prepareArkFile` 每次只传 1 个 source、`maxParallelProcesses: 1`；批量入口 `prepareArkFiles`（`ArkFileBuilder.ts:130-176`）已实现但**全仓无调用者**（`grep prepareArkFiles` 仅定义处）。
- 批处理的并行/背压在原生侧：`maxParallelProcesses` 缺省 1，`≤0` 取 `hardware_concurrency`；`maxPendingAstResults` 负数归 0、0 表示 `2*workers`。
- 单测与资源：`tests/unit/cppCore/**`（GTest `dumper/` + Vitest `graph/`、`basicFeatures/`、`export/` 等），C/C++ fixture 93 个源文件在 `tests/cppResources/`；`vitest.config.ts` 在 addon 不可用时跳过整目录。

### 1.2 边界契约（关键资产）

| 契约 | 内容 | 证据 |
|---|---|---|
| 调用 | `parseCppFilesToAst(manifest: string, onFileAst: (rec)=>void): number` | `packages/cxx-ast-parser/cpp/napi/napiBinding.cpp:136-142` |
| manifest | `files` / `defaultCcJson` / `ccJsonPaths[]` / `includeDirs[]` / `maxParallelProcesses` / `maxPendingAstResults` / `outputDir` | `packages/cxx-ast-parser/ts/astParser.ts:128-150`、原生侧 `utils/manifest_worklist.cpp:41-132` |
| 记录 | `{index, exitCode, payload}`，`payload` 是 `.ast.flat` 绝对路径，失败为空串 | `napiBinding.cpp:49-101`、`cppAstDumper.cpp:456-516` |
| 产物 | `outputDir/<slug(abs source)>.ast.flat`，分隔符折叠为 `_`，超 200 字符改用 `xxh3_64` 前缀 | `packages/cxx-ast-parser/cpp/utils/flat_output_path.cpp:26-62` |
| wire | `astWire.fbs`，`wire_version = 13`；字符串统一进 `string_pool`，**1 基索引，0 = 缺省** | `packages/cxx-ast-parser/cpp/serialization/astWire.fbs:20`、`astFlatStreamer.cpp:47` |
| C ABI | `extern "C" int ParseCppAstWithManifest(const char*, size_t, cb, void*)`，**不含任何 Node 类型** | `cppAstDumper.cpp:636-646` |

原生侧还有两个与接入强相关的事实：

1. 回调**只给路径不给字节**；但 `CxxAstFlatStreamer::Finish` 已返回 `std::vector<uint8_t>`（`serialization/astFlatStreamer.h:43`），写文件是独立一步（`astFlatStreamer.cpp:278-296`）。
2. CMake **只有** `astJsonDumper_addon`（MODULE，`:107`）和 `astJsonDumper_unit_tests`（`:243`）两个 target；`cppAstDumper.cpp:697-701` 的 `main` 被 `AST_JSON_NO_MAIN` 关掉，**没有任何 target 编出独立 exe**。`RunAstJsonDump` 是单 TU 的 libTooling CLI，只打日志、无协议，**不能直接当批量 runner 用**。

### 1.3 TS 消费侧的真实体量

`src/frontend/cppFrontend/**` = **35 文件 / 16,975 行**，按目录：

| 目录 | 行数 | 内容 |
|---|---|---|
| `common/` | 7,950 | `ArkValueTransformer`(3154)、`TypeInference`(1458)、`IRInference`(1189)、`ArkIRTransformer`(1071) 等 |
| `graph/` | 3,105 | `CfgBuilder`(1614) 与 if/loop/switch/trap 子 builder |
| `model/` | 2,814 | file/class/field/method/namespace builder、`BodyBuilder`(718)、`builderUtils`(564) |
| `base/` | 1,679 | `Type.ts`(825，含 `PointerType`/`SmartPointerType`/`CxxIntegralType` 等)、`Expr.ts`(731) |
| `utils/` | 1,021 | `ArkCxxAstNode`(503，AstKind 118 项)、`cppUtils`、`cmakeUtils` |
| `inference/` | 340 | `CxxInference`/`CxxModelInference`/`CxxValueInference` |

**这四套 transformer/CfgBuilder 是 ArkTS 管线的 fork**：`common/ArkValueTransformer.ts` 与 `src/core/common/ArkValueTransformer.ts` 的 public 方法名集合差异为 0（`ArkIRTransformer`、`TypeInference`、`IRInference` 同样为 0），差异集中在 AST 节点类型与 C++ 语义分支。这一点决定了移植策略（见 §5.3）。

### 1.4 Rust 侧现状与缺口

| 项 | 现状 | 证据 |
|---|---|---|
| 语言枚举 | 已有 `CXX = 4` | `rust/crates/arkanalyzer-core/src/model/ark_file.rs:12` |
| 扩展名识别 | `.c/.cc/.cpp/.cxx/.h/.hh/.hpp → CXX` | `rust/crates/arkanalyzer-core/src/utils/file_utils.rs:21-30` |
| 前端分派 | **不存在**。`Scene::try_build_project_file` 对任何后缀都走 ArkTS parser | `rust/crates/arkanalyzer-core/src/scene.rs:855-940` |
| 配置面 | `SceneOptions` 无 `languages.cpp`、无 `ccjson` 字段；只有 `include_dirs` | `rust/crates/arkanalyzer-core/src/config.rs:13-27,142` |
| 可复用机制 | `value_transformer.rs`(3494)、`ir_transformer.rs`(762)、`graph/cfg_builder.rs`(2434) 已移植，但**具体绑定 `arkanalyzer_parser::ast::Arena`，无 AST 抽象层** | `common/value_transformer.rs:22`、无 `pub trait` 抽象（`grep "pub trait"` 仅 `CanonKey`） |
| 模型扩展 | `ClassCategory::UNION`、`HeritageClassWithInfo`、CXX 修饰位已就位 | `model/ark_class.rs:16,23-27`、`model/ark_base_model.rs:22-30` |
| C++ 专属类型 | 缺 `PointerType`/`SmartPointerType`/`ReferenceType`/`CxxIntegralType`/`CxxFloatingPointType` | `grep PointerType rust/` 无命中 |
| napi | 已导出 handle 化 `NativeScene` 等，但 TS 侧 `src/native/` 未创建 | `docs/rust/architecture/napi-protocol.md`、`rust/crates/arkanalyzer-napi/src/lib.rs` |

**最危险的一条**：Rust 的 `get_file_language` 会返回 `CXX`，但 `Scene` 不区分语言，`.cpp` 会被当成 TS 源文件喂给 ArkTS parser。当前只是因为 `support_file_exts` 默认不含 C++ 后缀才没有暴露；一旦按 C++ 配置打开扫描，就会静默产出垃圾模型。**接入的第一件事应是「显式分派或显式跳过」，而不是「先接上解析」**。

### 1.5 环境与分发事实

- 本机（macOS arm64）：`llvm@19 19.1.7` 已装（keg-only）；`node` 不在 PATH；`packages/cxx-ast-parser/dumper/` 不存在（addon 未构建）；`tools/flatc` 不存在。
- CI 只在 4 个平台构建 addon（`linux-x64`、`linux-arm64`、`win32-x64`、`darwin-arm64`），见 `.github/workflows/npm-publish.yml:25`；平台包 `files: ['lib','dumper']`（`script/cpp/packPlatformCxxPackage.js:99`），**无 darwin-x64**。
- 主包不含 addon，npm 用户需另装平台包；未装时 TS 侧 warn + 跳过，不失败（`CppFrontend.ts:47-61`）。
- 网络可用（`cargo search flatbuffers` 正常），但仓库没有任何 `flatbuffers` Rust 依赖。

---

## 2. 约束与不变量

### 2.1 必须跨越的两个边界

1. **语言边界**：Clang AST → wire。由 C++ dumper 独占，Rust 无法在不重写的前提下替代（见 §3 方案 D）。
2. **模型边界**：wire → ArkModel/ArkIR。TS 侧 1.7 万行，无独立契约，只能在 Rust 侧重建。

### 2.2 保真不变量（对拍时必须逐条覆盖）

| # | 不变量 | 证据 |
|---|---|---|
| 1 | 字段**存在性**由 vtable slot 决定，缺省与「空串/0」不同 | `WireDecoder.ts:54-56`（`hasWireSlot`） |
| 2 | `string_pool` 1 基索引，0 表示 absent；`resolveStr` 返回 null 时**不写字段** | `WireDecoder.ts:58-78` |
| 3 | `typeAliasDeclId` 是 uint64，TS 转 Number（精度截断） | `WireDecoder.ts:144-146` |
| 4 | `loc` 缺失时由 `range.begin` 合成 | `WireDecoder.ts:210-220` |
| 5 | `inner` 恒存在（至少空数组）；`includes`/`bases`/`headerUnits` 仅在长度 > 0 时出现 | `WireDecoder.ts:337-372` |
| 6 | 解码后丢弃**无 loc 的节点**，并重设 `fileName`/`projectName` | `astParser.ts:215-234` |
| 7 | access 是**遍历态**：`class` 内默认 Private、`struct` 内默认 Public、`AccessSpecDecl` 改写当前值，再 `|=` 进 `modifierFlags` | `astParser.ts:249-292` |
| 8 | wire 版本必须 `== 13`，根 kind 必须是 `TranslationUnitDecl(95)` | `CxxAstFlatInfo.ts:25,127-131,142-146` |
| 9 | `kind` 是数字枚举（118 项），未知映射为 0 | `utils/ArkCxxAstNode.ts:41-166`、`astUtils.ts:178-183` |
| 10 | 单 TU `exitCode ≠ 0` 但 flat 存在时仍消费（仅 debug 日志） | `CxxAstFlatInfo.ts:92-118` |
| 11 | `#include` → `ImportInfo`，SDK/default 头被过滤并排序到末尾 | `ModelUtils.ts:170-182` |
| 12 | 模板类取 `inner[last]` 当类体；匿名类/命名空间计数器、`ts2cxx` 桥接表为跨类共享状态 | `ArkClassBuilder.ts:161`、`ArkFileBuilder.ts` 的 `classMap` |

> 第 1、3、5 条最容易被「顺手写成 idiomatic Rust」而丢掉，建议解码器层单测直接对 wire 字节断言。

---

## 3. 候选方案

### A. 进程内 C ABI（静态/动态链接 dumper）

- 做法：新增 `add_library(ark_cxx_ast STATIC ${AST_JSON_DUMPER_CORE_SRCS})`，复用现成 `ast_json_dumper_link_llvm`（`CMakeLists.txt:41-102`）；Rust `build.rs` 走 cmake，或运行时 `libloading` 加载同 ABI 的 `.so`。
- 优点：零 IPC、零 Node、`ParseCppAstWithManifest` 签名天然可 `extern "C"` 调用；回调里 `userData` 放 `Box<Vec<Record>>` 即可。
- 代价：Rust 产物链接 `clangTooling/clangFrontend/...` 与 `libLLVM`（Linux 走 `libLLVM.so`，其它平台 `LLVM::LLVM`）；体积和 ABI 风险转移到 Rust 二进制；clang 崩溃会带走分析进程；`cargo install` 用户必须在构建机装 LLVM 19。
- 缺口：回调只给路径 → 若要零拷贝需给 `FileAstItem` 加 `bytes`（改动点集中在 `cppAstDumper.cpp:223-227,508`）。

### B. 独立批量 runner 子进程（**推荐**）

- 做法：新增 target `arkanalyzer-cxx-dumper`（`#ifndef AST_JSON_NO_MAIN` 下已有 `main`，几乎是加壳），CLI 形如：
  `arkanalyzer-cxx-dumper --manifest <path|-> --result-jsonl <path|->`，内部直接调 `ParseCppAstWithManifest`，回调把 `{index,rc,flat}` 写成一行 JSON。
- 为什么需要 JSONL 而不是让 Rust 扫 `outputDir`：slug 规则有 200 字符截断与 `xxh3_64` 前缀（`flat_output_path.cpp:26-53`），靠文件名反查是脆的；JSONL 把 `index` 与 `rc` 显式回传，与现有 N-API 回调语义一一对应。
- 优点：复用现有文件契约（本来就要落盘）；进程隔离；Rust 构建期**不需要 LLVM**；与现有 4 平台打包路径一致；并行/背压仍由 C++ 侧负责。
- 代价：需要维护一个 C++ target 与一个 CLI 协议；Rust 用户仍需拿到 dumper 二进制与 LLVM 运行时。
- 判据：batch 是一次进程启动，IPC 成本可忽略；这是**性价比最高**的形态。

### C. Node shim 子进程（PoC 捷径）

- 做法：Rust `Command::new(node)` 跑 20 行 shim，`require('@arkanalyzer/cxx-ast-parser').AstParser.runCppAst`。
- 优点：**零 C++ 改动**，当天可验证解码器与建模链路。
- 代价：Rust CLI 被迫依赖 Node；进程语义（cwd、DLL PATH）要照抄 `napiApi.ts:44-70`。
- 定位：**只用于过渡验证**，不作为交付形态。

### D. Rust 自建 Clang 前端（libclang / clang-sys）

- 事实：dumper 的 attrs 全部来自 Clang 内部 `clang::JSONNodeDumper`（`astNodeAttrsExtract.cpp:26`），`qualType` 文本由 `QualType::print(policy)` 产出且改过 policy（`astAttrsEnrich.cpp:62-71,423-425`）；kind 名→ID 查表（`ast_attr_const.cpp`）；隐式 decl 过滤与 header_units 拆分在 `astFlatStreamer.cpp:115-129`。
- 结论：libclang 的 `CXCursorKind`/`CXCursor` 与上述语义**不同构**（无 `PrintingPolicy`、无隐式节点、模板实例化信息弱）。等价于重写 2.5k 行 C++ 并永久承担 Clang 版本漂移。**不建议**，仅在「必须彻底摆脱 C++ 代码库」时才立项。

### E. C++ 留在 TS，仅图级合并

- 做法：Rust 只接收 TS 侧构建好的 C++ 模型/图（序列化 DTO 或 IR text），在 callgraph 层合并。
- 优点：不移植 1.7 万行；短期能做「混合工程调用图」。
- 代价：双引擎、双份 canonicalizer/签名身份，跨语言节点对齐成本高；`Scene` 查询面（`getFiles()` 里同时含 CXX 与 ArkTS）无法等价。
- 定位：可作为产品裁剪版，但不满足「Rust 单引擎、TS 走 napi」的既定目标（[architecture/README.md](README.md)）。

### 对比

| 维度 | A 进程内 C ABI | **B 子进程 runner** | C Node shim | D 自建 clang | E TS 保留 |
|---|---|---|---|---|---|
| 与现有契约一致 | 路径契约可直接复用，零拷贝需加 bytes | 直接复用 | 直接复用 | 重新定义 | 复用模型 |
| 保真上限 | = 同一份 Clang AST | = 同一份 Clang AST | = 同一份 | 无法保证 | = TS |
| Rust 构建期依赖 | **需 LLVM 19** | 无 | 无 | 需 libclang | 无 |
| 运行期依赖 | 进程内 libLLVM | dumper + libLLVM | Node + addon | libclang | Node + addon |
| 故障隔离 | 差 | 好 | 好 | 中 | 好 |
| 分发 | 二进制变大 | 新增 1 个 exe | 复用平台包 | 新增 | 复用 |
| 主要风险 | 链接/体积/崩溃 | 协议维护 | 用户环境 | 语义不可对齐 | 双引擎漂移 |
| 结论 | 后续可选 | **首选** | 仅 PoC | 否 | 裁剪版 |

---

## 4. 推荐架构

### 4.1 分层

```
Scene::build_scene_from_project_dir
  ├─ build_sdk_stage（不变）
  ├─ partition：按 get_file_language 分桶
  │    ├─ CXX  → frontend::cxx::build_batch(scene, cxx_files)   ← 一次 runner 调用
  │    └─ 其它 → 现有 ArkTS per-file 构建（不变）
  └─ infer_types：CXX 走 cxx 推导
```

代码落位建议放在 `arkanalyzer-core` 内部（与 TS 的 `src/frontend` 同构），**不新建独立 crate**：C++ 前端要产出 `ArkClass`/`ArkMethod`，若独立成 crate 再让 core 依赖，会形成 `core ↔ cxx` 环。目录：

```text
rust/crates/arkanalyzer-core/src/frontend/
├── mod.rs                 # 语言分派、分桶、顺序保持
└── cxx/
    ├── config.rs          # CppOptions（enabled/sourceExts/headerExts/maxParallel/maxPending/logAstInfo）
    ├── wire.rs            # FlatBuffers 只读访问（Table + get_opt 的 presence 语义）
    ├── ast.rs             # CxxArena：Vec<CxxNode> + children/parent/header_units: Vec<u32>
    ├── decode.rs          # wire → arena、loc 合成、丢无 loc 节点
    ├── filter.rs          # access 继承 / modifierFlags / fileName 重写
    ├── runner.rs          # trait CxxRunner + ProcessRunner + DisabledRunner
    ├── build/             # file/class/field/method/namespace/body builders
    ├── transform/         # value_transformer / ir_transformer / cfg_builder 的 C++ 版
    └── infer/             # CxxInference 对应物
```

### 4.2 Runner 抽象

```rust
pub trait CxxRunner {
    fn run(&mut self, batch: &CxxBatch) -> Result<Vec<CxxRecord>, CxxRunnerError>;
}
```

- `CxxBatch`：`files`、`ccjson`、`include_dirs`、`output_dir`（临时目录，runner 负责创建/清理）、`max_parallel`、`max_pending`。
- `CxxRecord`：`index`、`exit_code`、`flat_path`（可选 `bytes`）。
- `ProcessRunner`：按可执行文件解析顺序查找——`ARKANALYZER_CXX_DUMPER` → 平台包 `@arkanalyzer/cxx-ast-parser-*/dumper/` → `PATH`；找不到返回 `Disabled`，由上层 warn 并跳过 CXX。
- `DisabledRunner`：显式禁用路径，保证「没有 dumper 时行为可预测」，而不是落到 ArkTS parser。

### 4.3 解码器要点

- 依赖选择：用 `flatbuffers` crate 的 `Table`/`get_opt` 手写 7 张表的 accessor（schema 很小，约 300–500 行），**不引入 flatc 构建期工具**；`wire_version` 硬校验 13，不匹配直接报错（不静默降级）。
- 用 `enum CxxAstKind(u16)` + `TryFrom` 复刻 `wireKindToAstKind`；未知值归 0 并计数告警。
- 字段一律用 `Option<T>` 表达 presence；**不要**用默认值语义替代（不变量 1/5）。
- `CxxArena` 用索引互引替代 TS 的 `getParent` 闭包与对象身份；`parent` 在 decode 时填好，`full_info` 阶段的 access 继承按先序 DFS 一次完成。

### 4.4 语言分派与顺序

- `support_file_exts` 默认不含 C++ 后缀；只有在 `languages.cpp.enabled = true` 时才并入 `source_extensions + header_extensions`（对齐 `docs/cppFrontend/cpp_frontend_user_guide.md` §2.2）。
- 构建顺序：TS 侧是 `SceneBuilder.buildProjectFiles` 的 DFS 顺序（`src/frontend/SceneBuilder.ts:243-250`），C++ 文件在其中逐个 `setFile`。Rust 采用 batch 时，**按 manifest 顺序回填**并保持 `built_file_order` 与 TS 一致；对拍必须先验证 `builtFileOrder` 而不是只比 IR 文本。
- 一个进程内只跑一个 dumper 进程；不要把 `maxParallelProcesses` 再乘上 Rust 侧线程数（会 OOM，TS 侧已有同类建议）。

### 4.5 配置面

`SceneOptions` 增加：

```rust
pub struct CppOptions {
    pub enabled: bool,
    pub source_extensions: Vec<String>,
    pub header_extensions: Vec<String>,
    pub max_parallel_processes: i32,   // -1 = 自动
    pub max_pending_ast_results: i32, // -1 = 自动
    pub log_ast_info: bool,
}
```

`SceneConfig` 增加 `ccjson_path: Option<String>`（对应 `setCcjsonPath`）。缺省 `enabled = false`，与 TS 行为一致；`config/arkanalyzer.json` 已有同名段可直接解析。

---

## 5. 移植面与工作量

### 5.1 分层估算（单人，含对拍）

| 层 | 内容 | Rust 行数（估） | 工期 |
|---|---|---|---|
| L0 | runner + CMake target + CLI 协议 + 打包 | 300 | 2 周 |
| L1 | wire 解码 + arena + filter + stats | 800–1,200 | 2–3 周 |
| L2 | 文件/命名空间/类/字段/方法/枚举/union/模板/继承/导入导出 | 4,000–5,000 | 6–8 周 |
| L3 | BodyBuilder + ValueTransformer + CfgBuilder + IRInference | 8,000–10,000 | 3–4 个月 |
| L4 | CxxInference（类型推导） | 1,200–1,500 | 3–4 周 |
| L5 | 混合工程对拍、CI、文档、平台包 | — | 3 周 |
| | **合计** | **约 1.5 万行** | **约 7–8 人月（含缓冲）；只做 L0–L2 约 3 人月** |

这与 roadmap 把 M4.9 标为 **XL / 可选** 的判断一致。建议按 §6 的 gate 分期投入，L3 是分水岭：只做 L0–L2 就能覆盖「类/方法/字段/签名 + 调用图节点」，L3 才谈得上 CFG/数据流。

### 5.2 机械 vs 语义

- 机械（可直译）：字段/导入/命名空间 builder、`base/Expr.ts`、`base/Type.ts` 的数据结构、`CxxInference` 的分发骨架。
- 语义（必须逐条对拍，不能凭直觉）：模板类 `inner[last]`、声明/定义合并（`ArkClassBuilder.ts:165-203`）、多继承/虚继承可见性（`:184-245`）、匿名类与命名空间计数器（`:169-182`）、`using` 跨类共享（`:292-310`）、枚举自增（`:388-397`）、默认构造合成（`ArkMethodBuilder.ts:282-349`）、`qualType` 字符串词法解析（`builderUtils.ts:344-499`）、闭包/捕获（`BodyBuilder.ts:93-156,645-717`）、`ImplicitCastExpr` 穿透（`ArkValueTransformer.ts:307` 起）、`%statInit` 全局初始化、`#include` 白名单与排序、`ts2cxx` 桥接表、`mangledName` 回查（`ArkFileBuilder.ts:393-405`）。

### 5.3 与 ArkTS 管线的关系：先直译，后合流

现状是两套并行 fork（public API 完全一致、AST 类型不同）。两条路：

- **直译**（推荐先做）：C++ 专用 transformer 从 TS 逐函数搬，Rust 现有 `value_transformer` 保持不动。语义可控、对拍直接，代价是约 8–10k 行并行实现。
- **合流**（后续重构）：把 Rust 的 AST 访问抽象成 `AstAdapter`（kind/name/loc/children/type_text/...），让 ArkTS 与 C++ 共用一套 transformer。
  - 前置条件：两份 AST 都稳定、对拍已通过。**过早抽象会因 C++ 语义差异反复返工**，且现有 3,494 行 ArkTS transformer 的每个 AST 调用点都要改，风险高于收益。

建议：M4.9 阶段只做直译；合流作为独立重构项在 C++ 对拍稳定后再评估。

---

## 6. 验证与 gate

| Gate | 内容 | 通过标准 |
|---|---|---|
| **G0** | 契约固化 + 语料 | `wire v13`/manifest 字段写进文档；用 CI（有 LLVM）对 `tests/cppResources` 的 93 个源文件生成 `.ast.flat` + TS 侧 IR/JSON golden，入库 |
| **G1** | 解码对拍 | Rust `CxxArena` 序列化后与 TS `CxxAstDecoder` 的 dump **字段级全等**（含 presence、空串 vs 缺省） |
| **G2** | 模型对拍 | `ArkFile/ArkClass/ArkMethod/ArkField` 签名集合 + `built_file_order` 与 TS 一致（先关 method body，只比签名） |
| **G3** | IR 对拍 | `--format text` IR dump 逐字节一致（复用 `rust/scripts/compare-ts-ir.sh` 的形态，扩展成 C++ 语料） |
| **G4** | 混合工程 | ArkTS + C++ 同 Scene，IR/调用图与 TS 一致；C++ 推导（L4）单独 gate |

关键前提：**Rust CI 不装 LLVM**。语料在现有的 `npm-publish`（唯一装了 LLVM 19 的 job）或本地预生成并入库，Rust 侧只消费 `.ast.flat`，这样 G1–G3 不依赖本机 Clang。这与 `rust/scripts/*` 的录制-回放思路一致。

---

## 7. 风险与缓解

| 风险 | 影响 | 缓解 |
|---|---|---|
| 解码语义偏差（presence/池索引/uint64） | IR 静默不一致 | G1 字段级对拍；decode 层单测直接对字节断言；wire 版本硬校验 |
| 顺序漂移（batch vs TS DFS） | IR dump 顺序不同 → 对拍失败 | 先按 TS 顺序回填；单独比对 `builtFileOrder` |
| `.cpp` 被 ArkTS parser 误解析 | 静默垃圾模型 | 分派先行；`DisabledRunner` 显式跳过 + warn（与 TS 一致） |
| dumper/LLVM 分发 | Rust 用户装不上 | 复用 4 平台 npm 包；`ARKANALYZER_CXX_DUMPER` 显式覆盖；文档写清依赖 |
| 平台矩阵缺口（无 darwin-x64） | Intel Mac 不可用 | 明确不支持；或要求本地自建 |
| 1.5 万行直译的维护成本 | 双份 C++ 语义 | 里程碑化投入；合流列为后续重构；与 TS 侧同步修改流程写入贡献指南 |
| Clang 版本漂移 | wire 语义/attrs 变化 | 版本号进 wire（已有 v13）+ 平台包锁 LLVM 19；升级走 wire 版本升级流程 |
| 大工程 OOM | 分析失败 | 复用原生背压；Rust 侧 decode 后立即建模型并释放 AST |
| 模板/宏语义不完整 | 与用户预期不符 | 沿用 TS 侧「受限支持」口径，文档标注，不追求超越 TS |

---

## 8. 里程碑

1. **M0（1–2 周）**：分派与降级先行——`frontend/mod.rs` + `CppOptions` + `.cpp` 不被 ArkTS parser 消费；无 runner 时 warn 跳过。**先修 §1.4 的静默误解析**。
2. **M1（3–4 周）**：`arkanalyzer-cxx-dumper` target + JSONL 协议；`ProcessRunner`；用 Node shim 交叉验证协议（仅验证阶段，不进入产品依赖）。
3. **M2（4–6 周）**：wire 解码 + arena + filter，G1 通过。
4. **M3（8–10 周）**：L2 模型构建，G2 通过（`enable_method_body_build=false` 的签名级）。
5. **M4（3–4 个月）**：L3 方法体/CFG/IR，G3 通过。
6. **M5**：L4 推导 + G4 混合工程 + 平台包与文档。

每个里程碑以「单独可合入、有 gate」为粒度；M4 之后才建议在 README 与 roadmap 里宣称「C++ 支持」。

---

## 9. 未决问题

1. **产品定位**：Rust 用户是否需要「零外部依赖」的 C++？若需要，最终得回到方案 A（进程内链接 LLVM）或自建前端——成本差一个量级，需先定。
2. **代码落位**：`frontend/cxx` 放进 `arkanalyzer-core`（本文建议），还是独立 crate + hook？后者利于 feature 化与可选依赖，但要设计反向注入。
3. **顺序策略**：batch 回填能否稳定复现 TS 的 DFS 构建序？需要先用现有 fixture 做一次实测再定。
4. **上游协同**：能否把 batch runner 与 wire 语义在 TS 侧一并收敛（例如让 TS 也改用 batch），避免两边各维护一套驱动逻辑？
5. **语法子集边界**：模板实例化、宏、重载决议的支持深度是否与 TS 侧完全对齐，还是允许 Rust 侧更窄并在文档标注？
6. **是否保留方案 E 作为裁剪版**：若只服务「混合工程调用图」，投入可从 7–8 人月降到 1 人月量级，但会成为长期双引擎。
