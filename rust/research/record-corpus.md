# app record 语料与机制（DRAFT，待 tester 构建/冒烟证据后定稿）

依据：ADR-009。事实来源：src/Config.ts:60-77（buildSceneConfigFromProject SDK 解析）、src/save/PrinterBuilder.ts（ScenePrinter 输出命名）、src/cli/commands/ir.ts:32-59（dumpProjectToReadableIR）。

## 录制面

主面 = 原 CLI `arkanalyzer ir`（documented app，ADR-001）：
- run = ["node", "lib/cli/cli.js"]（**prod build**：`npx tsc -p tsconfig.prod.json` → lib/，include src/**/*。dev build out/ 路径深度不对：getPackageVersion 读 out/package.json 缺失、Config 默认配置读 out/config 缺失，均 ENOENT。lib/cli/../../package.json=repo root ✓，lib/../config=repo config ✓）。
- 命令形：`ir <input> -f <text|json|dot> -o <outdir> [--ohos-sdk-home <home>] [--no-infer-types] [--stats]`。
- 核心 dumpProjectToReadableIR：buildSceneConfigFromProject → buildSceneFromProjectDir → inferTypes()（**1 轮**，--no-infer-types 则 0 轮）→ ScenePrinter → stdout JSON 摘要 {input,format,outputDir,fileCount}。
- 限制：CLI 无法设 inferTypes(2)，也无法 buildFromJson。

补面 = harness `rust/app-cases/harness/dump_ir.ts`（buildFromJson + 可配 infer 轮数，镜像 dumpProjectToReadableIR）：
- run = ["node", "-r", "ts-node/register", "rust/app-cases/harness/dump_ir.ts"]。
- 参数 --config <json> --output <dir> --format <fmt> --infer <n> --log <path>。
- 覆盖 AppTest 精确入口：buildFromJson（显式双 SDK）+ inferTypes(2)。
- 录制面（已定，trial 验证）：**统一 harness** rust/app-cases/harness/dump_ir.js（plain node，require 自 lib/ prod build，快）。支持 --project（buildSceneConfigFromProject，≡ CLI ir）与 --config（buildFromJson）两模式 + 可配 --infer。run=["node","--max-old-space-size=4096","rust/app-cases/harness/dump_ir.js"]。
  - trial 证据：harness --project scene/mainModule --infer 1 → fileCount=47、main.ts.ir 214 bytes，与 CLI ir 直跑一致。app_record 单 run 不支持混合命令，故统一 harness；原 CLI ir 留作参考。
  - auto-examples（README 发现的 cg/ir CLI 形）经 harness run 会失败且 cg 出范围 → 每次 record 后删除 example-* 文件再 replay/front-door。
  - fresh=["tests/resources","config","node_modules/ohos-typescript"]（built-in SDK 资产必须在 fresh，否则 fileCount 降级 47→2、IR 空）；sandbox:false。run 命令脚本与 lib/ 由工具自动提供，无需入 fresh。
  - dump_ir.ts（ts-node 版）已被 dump_ir.js 取代（plain node 更快、自包含）。
- 小项目 config JSON 已备：rust/app-cases/configs/{scene,type,reverseTopo}.json（相对路径，sdks=[]，built-in only）。tests/resources 多为扁平 .ts 集合或子目录，非完整 HarmonyOS 工程（无 build-profile.json5）；parseProjectConfigs 须容忍缺失（72 测试据此通过）。SceneTestConfig.json 陈旧（Windows SDK 路径），不可复用。

## SDK 解析（关键事实）

buildSceneConfigFromProject(project, ohosSdkHome?, options?)（Config.ts:72-77）：
- collectSdksFromOhosSdkHome(ohosSdkHome)：ohosSdkHome 须含 `<home>/openharmony/ets` 或 `<home>/hms/ets`。
- 解析序：显式 ohosSdkHome → env OHOS_SDK_HOME。
- config.buildConfig(path.basename(project), project, sdks)。
- → photos 双 SDK 可用 `--ohos-sdk-home /home/redx/OH_SDK/6.1/default`（父目录，自动发现 openharmony/ets + hms/ets），与 AppTestConfig.local.json 的双 SDK 等价。
- AppTestConfig.local.json：ohosSdk path=.../openharmony/ets/，hmsSdk path=.../hms/ets（直接 ets 子目录，moduleName 空→buildSdk 全量）。

## 输出命名（app_record 捕获的 files out）

ScenePrinter（PrinterBuilder.ts:125-163）遍历 scene.getFiles()（**仅 project 文件**，SDK 不 dump）：
- dumpToIR：outputDir/<arkFile.getName()>.ir（getName=项目内相对路径，如 entry/src/main/ets/pages/Index.ets.ir）。
- dumpToJson：outputDir/<name>.json；dumpToDot：outputDir/<name>.dot。
- dumpToTs：outputDir/path.relative(projectDir, filePath)（.ts）。
- 目录递归创建。stdout 摘要单行 JSON。
- 日志：CLI Logger.configure('', ERROR, INFO, false)（无 console，无文件）；harness --log 可配。AppTest 写 out/apptest.log。

## 语料（ADR-009）

冒烟（tests/resources 小项目，待 tester 确认有效目录）：
| case | input | format | infer | 备注 |
|---|---|---|---|---|
| scene-text/json/dot | tests/resources/scene | text/json/dot | 1 | 三格式 |
| model-text | tests/resources/model | text | 1 | |
| type-text | tests/resources/type | text | 1 | |
| inferType-text | tests/resources/inferType | text | 1 | |
| cfg-text | tests/resources/cfg | text | 1 | |
| save-text | tests/resources/save | text | 1 | 黄金 IR 对照 |
| reverseTopo-text | tests/resources/reverseTopo | text | 1 | 拓扑序 |
| viewtree-text | tests/resources/viewtree | text | 1 | ArkUI struct/component（parser 陷阱） |
| scene-noinfer | tests/resources/scene | text | 0 | --no-infer-types |

真实（重负载，timeout 需加大，node --max-old-space-size）：
| photos-text/json/dot | /home/redx/Tests/hm/applications_photos | text/json/dot | 1 | --ohos-sdk-home /home/redx/OH_SDK/6.1/default |
| photos-harness-text | AppTestConfig.local.json | text | 2 | buildFromJson 双 SDK + inferTypes(2) |

错误路径：
| bad-config | 不存在/非法 JSON config | — | — | harness，退出码+stderr |
| missing-dir | ir /nonexistent | text | 1 | CLI，退出码+stderr |
| syntax-error-file | 含语法错误但可恢复文件的小项目 | text | 1 | 解析错误被忽略仍建模（陷阱#8） |

## 噪声归一化（record 侧，normalize 参数）

- 时间戳：日志/统计含时间 → normalize timestamps（默认统计关，主要日志）。
- 绝对路径：dump 内容/摘要含项目绝对路径 → name=regex 归一化（如 /home/redx/... → [PATH]）。注意 IR dump 内可能含 originFullPosition 的绝对路径。
- 顺序：scene.getFiles() 按 registry project 区间（构建序），应稳定；若双跑出现 order 噪声需逐案问用户（ADR-003）。
- symlink EPERM：ModuleBuilder 已知环境问题 → 基线噪声，不算回归（ADR-004）。
- fileCount：registry.size()，应稳定。

## fresh / timeout

- fresh：tests/resources（项目树）、config/arkanalyzer.json（默认选项）。photos 在 repo 外（/home/redx/Tests/hm/），fresh 无法快照→直接读外部目录；输出 dir 相对 cwd（fresh 工作目录）。
- node_modules/ohos-typescript/lib（内置 SDK 资产）：app 读取，read-only；fresh 是否需含待 trial 确认。
- timeout：默认 30s；photos 重负载需加大（如 300s+），node --max-old-space-size=4096。

## 待办（tester 返回后）
1. 据 tester 证据确认 CLI/harness 可运行、有效小项目目录。
2. 小样 app_record trial（1 个 scene-text case）学 fresh/output/noise 机制。
3. 定录制面（CLI 主 + harness 补，或统一 harness）。
4. 写 inputs JSONL + normalize + fresh + timeout，全量 app record。
5. app replay 原工程 100%。