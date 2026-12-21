# DECISIONS.md — ArkAnalyzer Scene→IR Rust 迁移

ADR 按批准顺序编号，永不重编号。变更以新 ADR supersede 旧者。

## ADR-001: 最终形态 = 纯 Rust 库 + CLI 前门
Status: accepted (2026-11-30)
Context: 用户要把 tests/samples/AppTest.ts:30-31 两个入口（Scene.buildSceneFromProjectDir + Scene.inferTypes）到 IR 生成的整个流程与数据结构迁移到 Rust。analyze 检测 shape=cli（bin arkanalyzer），但用户入口是库式 Scene API。现成 CLI ir 命令（src/cli/commands/ir.ts:32-59 dumpProjectToReadableIR）正好封装两个入口 + ScenePrinter(text/json/dot)，提供 app 级 replay 面。
Decision: Rust 产物 = 纯 Rust 库 crate（rust/app，暴露 Scene 等价 API）+ 复刻 arkanalyzer ir 的 CLI 前门（clap）用于 replay。原 TS 仅留作参考。每单元 --end-state scaffold，最后 app lift 删除 bindings/shadows。
Consequences: 排除 bindings 模式（TS 宿主永久 napi 调用）；npm 包对外契约不保留（PoC）；lift 后 rust/app 为纯 Rust lib+CLI。

## ADR-002: 范围
Status: accepted (2026-11-30)
Context: 调用链取证确认默认 ArkTS 路径涉及模块。C++ 前端不在默认路径（languages.cpp.enabled=false，supportFileExts 不含 .cpp/.h，SDK 阶段跳过 C++）。语言检测 .ets→ARKTS1_1、.ts→TYPESCRIPT、.js→JAVASCRIPT；ABC/ArkTS1.2/CXX 不由扩展名触发。
Decision: 入范围 = Scene/Config、frontend（根+arktsFrontend+common）、core/base、core/model(+builder)、core/common、core/graph(+builder)、core/inference(+arkts)、utils、save（打印机，验证输出面）。出范围 = cppFrontend、packages/cxx-ast-parser、flatbuffers、script/cpp、callgraph/pointerAnalysis、VFG、dataflow、pass、transformer、statistics、原 cli/scripts。abc/ArkTs2/Cxx 推导分发表保留 arm 但不移植实现。utils 中 callgraph/cpp 专用文件移植时逐一核实排除。
Consequences: statistics 排除（opt-in 默认关）→ Rust Scene 的 enableStatistics 钩子置空，录制负载默认关故无行为差异；若未来用例启用统计属出范围差异需用户决策。Scene.ts 静态 import 的 C++ 清理函数在 Rust 侧去除。JS 推导（JsInferenceBuilder）在范围内。

## ADR-003: 等价性标准
Status: accepted (2026-11-30)
Context: 两个入口纯内存态，不自动 dump；可观察输出需显式 printer。bridge 对取类实例/读模块状态的导出保留原语言 → ArkAnalyzer 类重+单例，单元级 record 只覆盖纯函数。
Decision: 两层。(a) 单元级 record/diff N/N（含调用后参数、stdout、throw）。(b) app 级：同项目+SDK → IR dump（text/json/dot）逐字节一致、stdout JSON 摘要一致、错误路径与退出码一致。TS Map/Set 插入序用 indexmap 保留。SceneConfig JSON 格式兼容（buildFromJson 与 buildSceneConfigFromProject 两条路径）。日志时间戳等噪声在 record 时归一化，不在 port 里归一化。等价证明主力 = app 级 IR dump replay + 移植 vitest 黄金断言为 Rust 测试。
Consequences: parser 单元 diff 需自写 AST visitor 序列化（fork 无 AST→JSON API）。浮点/键序差异需用户批准后进 known-diffs.jsonl，不得为绿而放宽。

## ADR-004: 验证工作负载
Status: accepted (2026-11-30)
Context: applications_photos + OH SDK 6.1 路径存在；tests/unit 558 测试文件（72 个直接调用入口）；tests/resources 小项目；已知 ModuleBuilder symlink EPERM 环境问题（AGENTS.md 基线）。
Decision: applications_photos+SDK 6.1（AppTest local config）为主真实负载；tests/unit 作 --from-tests 录制来源；tests/resources 小项目作快速冒烟。symlink EPERM 按基线噪声，不算 port 回归。
Consequences: 录制覆盖两条配置路径（buildFromJson 显式 SDK / buildSceneConfigFromProject 自动探测）+ inferTypes(1)/(2)。

## ADR-005: 目标 / 检查点 / 切换
Status: accepted (2026-11-30)
Context: linux x86_64，Rust 1.100.1、Node 24 可用。aa-rust-poc 为 PoC 仓库，无生产部署。
Decision: 目标 linux x86_64、stable Rust。每 wave 完成后停下汇报、等用户确认再继续。同 wave 独立单元可派子代理并行（tangled 部分不拆给多代理互写）。最后 lift 成纯 Rust crate，原仓库保留作参考。
Consequences: 无生产 cutover，不需要 cutover.sh。每检查点更新 MAP.md + 写 HANDOFF.md。

## ADR-006: 解析器策略 = 移植 fork parser 子集
Status: accepted (2026-11-30)
Context: 调研（docs/rust/architecture/ohos-typescript.md）证实无与 ohos-typescript AST 等价的 Rust 解析器。swc/oxc 上游 TS partial、ArkTS none、自有 AST；ohos-rs/oxc fork ArkTS 语法 full 但 AST 形状异构、git rev 固定、语义一致性未验证；tree-sitter-arkts CST 级。fork 差异有界（+6 SyntaxKind/-1、EtsFlags/EtsOptions、getAllDecorators、createSourceFile 额外参数、合成 heritage），无 checker。14 条语义陷阱。
Decision: 移植 ohos-typescript 4.9.5-r4 的 parser 子集为 Rust crate arkts-parser（scanner+parser+AST+SyntaxKind+守卫+位置/getText/forEachChild+EtsOptions/EtsFlags+合成 heritage+getAllDecorators+blankJsDocOpeners/parent fixup）。以安装副本行为为 record 基准；从 gitcode OpenHarmony-6.0-Release TS 源码移植前先验证 parser 源码与安装副本一致（d.ts 15 行差异在 linter/MemoryUtils，非 parser）。排除 swc/oxc 路线与 Node 边界混合路线。
Consequences: parser 单元 diff 需自写 AST visitor 序列化（fork 无 AST→JSON API）。必须复现 options 依赖解析、合成 heritage、可写 text/lineMap+内部 jsDoc、pos/getStart trivia 语义、UTF-16 span、错误忽略。SyntaxKind 用 fork 数值。版本异常：安装副本不匹配任何 npm tarball，确切来源不可判定，以行为为准。

## ADR-007: 第一个单元 = arkts-parser，end-state scaffold
Status: accepted (2026-11-30)
Context: parser 是独立基础件、关键路径、最大未知；核心流程全部消费其 AST。
Decision: 第一个移植单元 = arkts-parser，--end-state scaffold（lift 时删除 bindings）。验证：自写 AST visitor 序列化 diff on 语料（SDK .d.ts + 项目 .ets/.ts）+ parse_ark_source_file 纯函数 record。
Consequences: 先证明 AST 等价再往上建核心。core 数据模型+registry 为 Wave 2。

## ADR-008: 内置 SDK 资产嵌入
Status: accepted (2026-11-30)
Context: enableBuiltIn=true 时 SdkUtils.fetchBuiltInFiles 从 ohos-typescript/lib 扫描 lib.es*.d.ts（SdkUtils.ts:103-112）。纯 Rust app 不能运行时依赖 node_modules。
Decision: 把 fork lib 的 lib.es*.d.ts + 内置 SDK 声明文件嵌入 Rust crate（include_dir!/rust-embed）。
Consequences: lift checklist 资产项；嵌入文件版本与安装副本一致；更新 fork 时需同步嵌入资产。

## ADR-009: app record 语料与噪声
Status: accepted (2026-11-30)
Context: 两个入口纯内存态；可观察输出 = CLI ir 的 IR dump（text/json/dot）+ stdout 摘要。tests/resources 41 项小项目；applications_photos+SDK6.1 真实负载；72 个 vitest 入口测试 + save 黄金 IR。
Decision: 原 CLI arkanalyzer ir 录 text/json/dot dump + stdout 摘要。语料：(i) 冒烟 tests/resources 小项目（scene/model/type/inferType/cfg/save/reverseTopo/viewtree/Sdk）；(ii) 真实 applications_photos+OH SDK6.1；(iii) 错误路径（坏配置/缺目录/语法错误文件）。覆盖两条配置路径（buildFromJson 显式 SDK / buildSceneConfigFromProject 自动探测）+ inferTypes(1)/(2)。双跑归一化噪声（时间戳/绝对路径/日志/顺序）；symlink EPERM 按基线噪声。72 个 vitest 入口测试 + save 黄金 IR 作单元级补充。
Consequences: buildFromJson 路径需一个录制 harness（镜像 dumpProjectToReadableIR 但用 buildFromJson + 可配 infer 轮数），因原 CLI ir 仅走 buildSceneConfigFromProject。噪声归一化在 record 侧，不在 port 侧。
## ADR-010: crate 形态 = 三 crate，不合并
Status: accepted (2026-12-16)
Context: `arkanalyzer-core` 44,050 行、`arkanalyzer-parser` 7,667 行；core 依赖 parser，且 core 的 19 个测试文件直接调 `parser::parse_with_full_options`。三 crate 发布顺序与 index 轮询已在 `.github/workflows/crates-publish.yml` 与 release.md 固化。
Decision: 保持 `arkanalyzer` / `arkanalyzer-core` / `arkanalyzer-parser` 三个发布 crate，parser 不并入 core，core 不并入门面。门面继续 `pub use arkanalyzer_parser as parser`，但该 re-export 属于待收敛项（ADR-014）。
Consequences: 每次发布需按 parser → core → 门面顺序并轮询 index；parser 可独立复用、编译单元更小。若发布摩擦成为常态，再评估合并，届时改动为纯模块路径重写。

## ADR-011: C++ / ABC 不进入 2.1.0
Status: accepted (2026-12-16)
Context: Rust 侧 C++ 前端 0 实现，仅有 docs/rust/architecture/cpp-frontend.md 方案稿（复用 Clang dumper，边界在 `.ast.flat` 与批量 runner）；LLVM 四平台构建矩阵会主导发布节奏。TS 侧 cppFrontend 继续可用。
Decision: M4.9 移出 2.1.0，记入 2.2 或独立产品线候选；ABC/ArkTS1.2 同样不作承诺。2.1.0 只承诺 ArkTS/TS 内核稳定与 native 默认。
Consequences: 扩展名仍识别 CXX，但 Scene 构建继续交给 ArkTS parser（与原行为一致）。启动时先做「解码 + 最小模型」独立立项，不直接对标 TS cppFrontend 全量等价。

## ADR-012: napi 异步与取消语义
Status: accepted (2026-12-16)
Context: 现有唯一异步入口 `buildSceneFromProjectDirAsync` 通过 `AsyncTask<BuildTask>` 在 libuv 线程池执行，`compute` 内整段持有 `Arc<Mutex<Scene>>`；无进度、无取消。M6 已把「超预算 → 返回 BudgetOutcome::Exceeded，由调用方降级」定为预算语义。
Decision: 不新增通用取消 API，也不引入 tokio 运行时。中断语义 = 构建期在文件边界检查 M6 预算，返回 `BudgetOutcome::Exceeded`；同一 scene 的并发调用按锁排队，语义为串行。
Consequences: 长构建无法中途 abort，只能等待文件边界检查点；跨场景并发由调用方各自持 Scene 实例解决。若后续需要进度回调，走列式快照轮询而非新增 ABI。

## ADR-013: 本轮不发布 crates.io
Status: accepted (2026-12-16)
Context: 缺 `CARGO_REGISTRY_TOKEN`；公共 API 未按 ADR-014 冻结，`0.1.0-beta.3` 的签名若发布不可撤回。
Decision: 本轮只执行三个 `cargo publish --dry-run` 作为发布演练，不打 `rust-v*` tag；npm beta 待凭证与平台包形态确认后另定。正式发布与 2.1.0 / API 冻结对齐。
Consequences: 下游无法经 registry 拉取验证，集成验证继续走本地 path 依赖与 `packages/arkanalyzer-native` 本地构建。dry-run 纳入发布前检查清单。

## ADR-014: 公共 API 冻结范围 = 白名单
Status: accepted (2026-12-16)
Context: 门面 `lib.rs` 除 `api::*` 外还通配 `pub use arkanalyzer_core::{base, common, graph, model, save, utils}` 并 re-export parser；这等于把 44k 行内部实现写进公共契约（architecture.md §6 已记录该偏差），且会让 M1.7 布局不变量与 M6 改造全部成为 breaking。
Decision: 2.1.0 冻结范围 = `api::*` + `prelude` 白名单，冻结清单以实际导出项为基线写入 api-reference.md，并在 CI 加 `cargo public-api` 对比。2.1.0 前完成：移除 core 通配 re-export；`arkanalyzer_parser as parser` 收进 `api::parser` 并标注 unstable；`arkanalyzer-napi` 去掉对 `arkanalyzer-core` 的直接依赖。
Consequences: 内部重排不再构成 breaking；代价是 napi 需要一次性改走门面，且部分 core 类型要新增门面再导出。`SignatureCanonicalizerRegistry::getInstance()` 2.1.0 保留、2.2 弃用并给静态替代。

## ADR-015: C++ 前端交接 = 子进程 + 共享内存
Status: accepted (2026-12-20)
Context: Rust 引擎不再经过 napi。当前 TS 路径虽在 Node 进程内调用 addon，但每个 TU 仍把 `Finish()` 字节写成 `.ast.flat` 再读回，并铺成 JS 对象树。进程内链接 LLVM 能省掉映射，但会把 Clang 崩溃和 LLVM 构建依赖带进分析进程。用户选定子进程 + 共享内存。
Decision: Rust 侧 C++ 前端通过独立进程 `arkanalyzer-cxx-dumper` 批量解析。数据面把 wire v13 FlatBuffers 写入按 TU 创建的共享内存；控制面用 JSONL 通知、用 ack 释放。TS / N-API 继续使用 `.ast.flat` 文件。运行期仍依赖 dumper 与 LLVM 运行时；Rust 构建期不链接 LLVM。C++ 是否进入 2.1.0 仍以 ADR-011 为准。
Consequences: 需要跨平台 shm 封装与背压（未 ack 映射数 ≤ `maxPendingAstResults`）。CI 无 LLVM 时用预生成 `.ast.flat` 字节做解码语料。方案细节见 `docs/rust/architecture/cpp-frontend.md` §4.2。
