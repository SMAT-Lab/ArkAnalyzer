# TS / Rust 共用测试 fixture 的结构调整

> 目标：输入语料一份、期望值一份，TS 与 Rust 各自只留一层薄适配。
> 现状结论：**输入已经在事实上共用了（靠手工复制），期望值完全没有共用（是两种语言各自的代码）**。
> 关联文档：[`test-parity.md`](./test-parity.md)（用例覆盖对照）、[`m4-plan.md`](./m4-plan.md)（验收口径）。

## 1. 结论

1. 现在 Rust 的 7 个 fixture 目录是 `tests/resources/` 的**逐字节副本**，靠人肉同步，属于漂移风险而不是复用。
2. 44 个语料目录里混着两种东西：**输入**（`XxxSample.ts`，语言中立）和**期望**（`XxxExpect.ts`，是 TS 模块，被 `tests/unit` 直接 import）。后者是共用的真正障碍。
3. 两侧路径定位有 5 套写法（TS 3 套、Rust 2 套），其中 Rust 还有跨 crate 取 fixture 的写法。
4. 一批"看起来是共享资产"的目录（`rust/internal/research/*-golden`、`rust/internal/app-cases`）**没有任何测试消费**。
5. 语料落在 prettier 与 tsc 的作用域里：`npm run format` 会改写语料，`out/tests/resources/` 下有 46 个编译产物。

共享的正确边界是：**字符串 / JSON 可表达的输出 + 两侧同名的「抽取器」**，不是"共享模型对象"。任意结构无法跨语言序列化，硬做会失控。

## 2. 现状实测

### 2.1 TS 侧

| 项 | 实测 |
|---|---|
| `tests/resources/` | 44 个目录 / 489 文件 / 3.7 MB |
| `tests/cppResources/` | 1.1 MB（仅 C++ 前端用） |
| `tests/samples/` | 440 KB，手写脚本，不属 vitest |
| `tests/unit/**/*.test.ts` | 142 个，其中 **29 个**直接引用 `tests/resources` |
| 路径写法 | cwd 相对 `'./tests/resources/...'` **42** 处；`path.join(__dirname, '../../tests/resources/...')` **14** 处；`path.resolve('tests/resources/...')` **8** 处 |
| `tests/unit/**/*Expect*.ts` | **0** 个（`AGENTS.md` 里约定的位置实际没在用） |
| `tests/resources/**/*Expect*.ts` | **43** 个，被 `tests/unit` 以 `import ... from '../../../resources/cfg/loop/LoopExpect'` 方式引入 |
| 语料被编译 | `out/tests/resources/` 下有 **46** 个 `.js` 产物 |
| 格式约束 | 无 `.prettierignore`；`format` 脚本覆盖 `tests/`；`.prettierrc` 要求 4 空格，而语料里 **21+** 个文件是 2 空格缩进 |

三条硬约束（任何"挪语料"的方案都必须先解决）：

- `tsconfig.json` 的 `include` 只有 `src/**`、`tests/unit/**`、`tests/HeapDumpTest.ts`；语料靠 `import` 被 TS program 拉进来，所以**期望值必须留在 `tests/` 下才能被 `tsc --noEmit` 检查**。输入语料则不需要被编译。
- `vitest.config.ts` 的 `include` 是 `tests/unit/**/*.test.ts`，语料放哪儿都不会被当测试跑。
- `SignatureCanonicalizerRegistry` 是全局单例，`tests/unit/common.ts` 的 `buildScene()` 里 `dispose()` 是必需的；任何新建的 fixture 加载器必须复用它，不能另起一套构建入口。

### 2.2 Rust 侧

| 位置 | 数量 | 与 TS 关系 |
|---|---|---|
| `crates/arkanalyzer-core/tests/fixtures/` | 9 目录 / 34 文件 | **7 个与 `tests/resources/<同名>` 逐字节相同**（sha256 manifest 比对通过）：`scene`、`nsAnonObject`、`nsAnonNumbering`、`moduleMainEntry`、`genericTypeLiteral`、`condExprTempBranch`、`emptyForLoop`；另 2 个 Rust 独有：`m1regressions`、`modules` |
| `crates/arkanalyzer-tests/tests/fixtures/scene/` | 2 文件 | 手写的第三个"scene"，与上面两个都不同 |
| `crates/arkanalyzer-parser/tests/fixtures/` | 3 文件 | `core_test.ts` + `core_test.golden.json`，**已经是正确的「输入 + JSON 期望」形态** |
| `crates/arkanalyzer-core/tests/photos_equivalence.rs` | — | 输入以字符串字面量内联在 `.rs` 里，逃出了语料目录 |

路径定位：`CARGO_MANIFEST_DIR` 共 **21** 处 / **12** 个文件，最差的是跨 crate 相对路径：

```rust
// crates/arkanalyzer/tests/dump_format.rs:5
concat!(env!("CARGO_MANIFEST_DIR"), "/../arkanalyzer-core/tests/fixtures/scene/mainModule")
```

未被消费的"僵尸资产"：

| 目录 | 体量 | 谁读它 |
|---|---|---|
| `rust/internal/research/*-golden/` | 19 目录 / 51 文件，**全部已入 git** | 无人。生成脚本是 `internal/app-cases/harness/gen_*.js`，`.rs`/`.toml`/`.sh` 中对 `ops.json`、`golden.json` 的引用为 **0** |
| `rust/internal/app-cases/` | 578 文件（23 case × stdout/stderr + `*.toml` + digest 清单 + 26 个 harness JS） | 无人。由外部 `rust-anything` replay 工具驱动，不在 `cargo test` 链路里 |

## 3. 五个结构性障碍

| # | 现象 | 后果 |
|---|---|---|
| P1 | Rust 靠复制 TS 语料 | 改 TS 语料后 Rust 静默变旧；同一个 fixture 有两个真相 |
| P2 | 期望值是 TS 模块（43 个 `*Expect.ts`）或 `.test.ts` 里的模板字符串 | Rust 无法读取；想共用只能重写成数据 |
| P3 | 5 套路径写法，含跨 crate 相对路径 | 换目录 = 全仓改字符串；且 `dump_format.rs` 依赖 crate 内部布局 |
| P4 | 51 个 golden + 578 个 app-case 没人消费 | 占 git 体积、看起来"有对照"实际没有门禁；真出问题不会被发现 |
| P5 | 语料在 prettier（`tests/`）与 tsc（靠 import 拉入）作用域内 | `npm run format` 会改写输入语料；挪语料会同时动 `out/` 布局与类型检查范围 |

## 4. 目标结构

把「输入」「期望」「用例声明」三类东西分开，且**输入语料整体移出 prettier / tsc 的作用域**：

```
repo/
├── fixtures/                          # 唯一语料根：纯数据，禁止被 formatter / tsc 处理
│   ├── README.md                      # 约定：只读、命名规则、如何新增
│   ├── projects/                      # 可被 Scene 直接构建的工程目录（原 tests/resources 的输入部分）
│   │   ├── scene/{mainModule/main.ts, mainModuleEts/sample.ets}
│   │   ├── nsAnonObject/mainModule/main.ts
│   │   ├── moduleMainEntry/...
│   │   └── ...
│   ├── sdk/                           # 原 tests/resources/Sdk（1.2 MB）
│   ├── cases/<case-id>/               # 用例声明 + 期望，一个 case 一个目录
│   │   ├── case.json                  # 怎么构建、断言什么
│   │   └── golden.json | golden.txt   # 语言中立期望
│   └── normalizers.json               # 归一化规则名 → 语义说明（两侧同名实现）
│
├── tests/unit/**/*.test.ts            # TS 测试代码与 TS 专属期望（保留，继续被 tsc 检查）
└── rust/crates/arkanalyzer-testkit/   # Rust 侧适配层（publish = false）
```

两个关键点：

- **`projects/` 与 `cases/` 分开**。一个工程可以服务多个 case（不同 `infer` / config / printer），这正是现在 Rust 需要复制语料的根因——它没有"用例维度"的表达能力，只能复制"输入维度"。例：`fixtures/projects/scene` 一个目录同时支撑 `scene_build`、`scene_json_config`、`scene_ets` 三个 case。
- **`*Expect.ts` 不进 `fixtures/`**。它们留在 `tests/unit/` 附近（或改写成 `golden.json`）。共用的是数据，TS 的期望模块是 TS 的实现细节。

`tests/resources` 的处置有两个选项，见 §8 决策 A。

## 5. case / golden 契约

### 5.1 `case.json`

```jsonc
{
  "schema": "aa-fixture-case/1",
  "project": "../projects/scene",          // 相对 cases/ 的输入工程
  "build": { "kind": "dir" },              // 或 { "kind": "json", "path": "../projects/scene/SceneTestConfig.json" }
  "infer": 0,
  "normalize": ["timestamps", "abs-path"],
  "assertions": [
    { "extractor": "scene.files",  "args": {},                        "golden": "files" },
    { "extractor": "dump.fileIr",  "args": { "file": "main.ts" },     "golden": "ir.main" },
    { "extractor": "dump.cfgDot",  "args": { "file": "main.ts", "method": "compute" }, "golden": "dot.compute" }
  ]
}
```

### 5.2 抽取器表才是真正的共享契约

只允许**返回 `string` 或 JSON 值**的抽取器，两侧同名实现，未知抽取器一律**测试失败**（不静默跳过）。

| extractor | args | 返回 | TS 对应 |
|---|---|---|---|
| `scene.files` | — | `string[]` | `scene.getFiles().map(f => f.getName())` |
| `scene.classes` | — | `string[]` | 同名能力 |
| `scene.methods` | `{ class }` | `string[]` | 同名能力 |
| `dump.fileIr` | `{ file }` | `string` | `ScenePrinter.dumpToIR()` 单文件 |
| `dump.fileJson` | `{ file }` | JSON | `JsonPrinter` |
| `dump.fileSource` | `{ file }` | `string` | `SourceFilePrinter`（M4.1-a 后可用） |
| `dump.cfgDot` | `{ file, method }` | `string` | `PrinterBuilder` DOT |
| `sig.render` | `{ class, method }` | `string` | `Signature.toString()` |
| `type.render` | `{ ... }` | `string` | `Type.toString()` |

这张表是**唯一需要两侧同步维护的清单**，也是可被 review 的东西；它把"共用 fixture"从"共用对象模型"降级成"共用字符串"，工程量可控。

### 5.3 归一化

`normalize` 里的名字必须在 `fixtures/normalizers.json` 有定义，两侧实现同名函数。已知需要的三个：`timestamps`（日志时间戳）、`abs-path`（绝对路径 → `<root>`）、`crlf`。不要试图用正则字符串跨语言共享，共享**名字 + 语义说明**，实现各写一份并各自单测。

## 6. 两侧适配层

### 6.1 TS：`tests/unit/support/`

```ts
// paths.ts
export function fixtureRoot(): string;                 // 基于 import.meta.url 定位仓库根，与 cwd 无关
export function project(name: string): string;         // fixtures/projects/<name>
export function loadCase(id: string): CaseDef;

// case.ts —— 必须复用 tests/unit/common.ts 的 buildScene（含 dispose 单例）
export function buildFromCase(def: CaseDef): Scene;
export function runExtractor(scene: Scene, name: string, args: unknown): string | unknown;

// golden.ts
export function readGolden(caseId: string, key: string): string | unknown;
export function expectGolden(actual: unknown, caseId: string, key: string): void;
```

同时把散落的 64 处路径字符串收敛成 `project('cfg/closure')` 这类调用，并在 `vitest.config.ts` 的 `setupFiles` 里加一条"fixtureRoot 存在且可读"的断言，避免路径写错时表现为莫名其妙的空场景。

### 6.2 Rust：`rust/crates/arkanalyzer-testkit/`

```rust
// build.rs —— 编译期把仓库根钉死，替代散落的 "../../../"
// println!("cargo:rustc-env=AA_FIXTURES_ROOT={}", fixtures_dir.display());

pub fn fixtures_root() -> &'static Path;
pub fn project(name: &str) -> PathBuf;          // 替代 21 处 concat!(CARGO_MANIFEST_DIR, ...)
pub fn load_case(id: &str) -> CaseDef;
pub fn golden(case_id: &str, key: &str) -> serde_json::Value;
pub fn assert_extractor(scene: &Scene, case: &CaseDef);   // 与 TS 同名的抽取器表
pub fn normalize(name: &str, text: &str) -> String;
```

`arkanalyzer-tests/tests/common/mod.rs` 整体上移到 testkit（现在是"只有 integration crate 能用的私有 copy"，`arkanalyzer-core` 的 8 个测试文件各自手写路径）。testkit 设为 `publish = false`、不进 `default-members`。

## 7. 迁移步骤

### P0 —— 去复制，最小可用共用（不动 TS，约 1–2 小时）

1. 删 `crates/arkanalyzer-core/tests/fixtures/{scene,nsAnonObject,nsAnonNumbering,moduleMainEntry,genericTypeLiteral,condExprTempBranch,emptyForLoop}`。
2. 新建 `arkanalyzer-testkit`，`build.rs` 算出仓库根，提供 `fixtures_root()` / `project()`；`fixtures_root` 先指向 `tests/resources`（语料原地不动）。
3. 21 处 `CARGO_MANIFEST_DIR` 改走 testkit，重点消灭 `../arkanalyzer-core/tests/fixtures/...` 这种跨 crate 路径。
4. 验收：`cargo test --workspace` 全绿；`grep -r "tests/fixtures" crates` 为 0。

这一步就消除了 P1 与 P3，且完全不碰 TS 侧。

### P1 —— 契约化（约 1–2 天）

5. `tests/unit/support/paths.ts` 落地，替换 64 处路径字符串。
6. 加 `.prettierignore`（`tests/resources/`，迁完改 `fixtures/`），`format` 范围收窄到 `src tests/unit packages`——现状下 `npm run format` 会改写语料，这是必须先堵的洞。
7. 引入 `fixtures/cases` + `normalizers.json`，先只做 3 个 case 打通闭环：`scene_build`（等价 `scene_build.rs`）、`cfg`（`CfgStructualAnalysis`）、`save_ir`（`save_output`）。
8. 期望值由 TS 生成、Rust 只读。**Rust 永不写 golden**——TS 是参考实现。

### P2 —— 收敛僵尸资产（按需）

9. `internal/research/*-golden/`：要么提升为 `fixtures/cases` 并加 Rust 消费，要么删。**保持现状是最差选项**：占 51 个文件却零门禁。
10. `internal/app-cases/`：578 文件 / ~204 MB 的 replay 产物，建议移出版本库（`.gitignore`），保留 `harness/` 与 `rust-anything.json` 定义。

## 8. 风险与坑

| 风险 | 说明 | 缓解 |
|---|---|---|
| `cargo package` 边界 | crate 外的 `fixtures/` 不会被 `cargo package` 打包；dev-dependency 的 path 依赖在发布时仍需版本号 | testkit `publish = false`；发布的 crate 若需在包内可跑的测试，`package.exclude = ["tests"]` 或保留一份最小自包含 fixture |
| symlink | 本仓已有 `ModuleBuilder` symlink EPERM 记录（见 `AGENTS.md` 基线说明） | **不要用 symlink 做共用**，用路径函数 |
| prettier 改写语料 | 当前 21+ 个语料文件是 2 空格缩进，`.prettierrc` 要 4 | 先加 `.prettierignore` 再谈迁移 |
| tsc / `out/` 布局 | 43 个 `*Expect.ts` 被 import，已产出 46 个 `.js` 到 `out/tests/resources/` | 输入语料与 TS 期望模块必须分家，否则挪语料会连带改构建产物路径 |
| golden 僵化 | 单个万行 JSON diff 不可读，一旦更新就"全接受" | 一个 case 一个文件；文本类用 `golden.txt`；为每个 golden 记 `inputDigest`，输入变了但 golden 没变要报错 |
| 单例污染 | `SignatureCanonicalizerRegistry` 全局单例 | case 构建统一走 `tests/unit/common.ts` 的 `buildScene()`（含 `dispose()`），不要另写入口 |

## 9. 待决策

| 编号 | 问题 | 选项 |
|---|---|---|
| A | 语料根放哪 | A1 原地共用（`tests/resources` 不动，Rust 通过 testkit 读）：改动小，但 prettier/tsc 纠缠仍在；A2 提升到根 `fixtures/`：干净，代价是移动 489 文件 + 改 64 处路径 + 调整 `out/` 产物布局 |
| B | 期望值格式 | B1 维持 TS 代码（不共用，接受 Rust 另写）；B2 JSON golden + 抽取器表（真共用，需两侧维护同一张表）；B3 纯文本快照（最省事，只能比整段输出，粒度粗） |
| C | `rust/internal/*` 去留 | C1 删除；C2 提升为一等公民并接入门禁；C3 移出版本库 |
