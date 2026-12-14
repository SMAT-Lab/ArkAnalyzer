# M2 最终报告

> 复核（2026-12-14）：TS 侧交付物 **已从 dangling commit `93d29d02` 恢复**——`src/native/`（8 个源文件）、
> `packages/arkanalyzer-native/`、`tests/unit/native/`（6 个用例 + API 基线）与 `tsconfig.native.json` 的等价内容
> 均回到工作区；`npx vitest run tests/unit/native` 27 passed，`tsc --noEmit` 0 error。原报告第 1 节的
> 结论重新成立；`tsconfig.native.json` 因 `rootDir` 约束无法覆盖跨目录 import，未恢复（改由 `tsconfig.prod.json` 产出 `lib/native/`）。
> Rust 侧已扩展到 ViewTree / 模块 / PTA（173 个 `#[napi]` 项）。

> 日期：2026-12-11  
> 结论：**M2 代码与交付物已完成并通过全部本地可执行门禁；exit gate 尚有三项外部依赖未满足**

## 1. 交付范围与证据

| M2 条目 | 交付内容 | 证据 |
|---|---|---|
| M2.1 napi 协议 | `NativeScene` 持有 `Arc<Mutex<Scene>>`；子对象按 `(kind, id)` 句柄寻址；`ARK_E_*` 错误码；`nativeApiVersion`/`assertNativeApiVersion` ABI 校验；`error::guard` panic 隔离；`Task` 异步构建 | `rust/crates/arkanalyzer-napi/src/{lib,error,handles,shared}.rs`（约 2.5k 行） |
| M2.2 napi 覆盖 | Scene / ArkFile / ArkClass / ArkMethod / ArkField / ArkNamespace / ArkBody / CFG / BasicBlock / Stmt / Value / Type 的枚举、按名查询、签名与类型 DTO、源码与行表 getter、诊断通道、异步入口 | `api/*.rs` 与 `convert/*.rs`；`script/native/smoke.js` 20 项断言 |
| M2.3 TS 门面 | `src/native/{protocol,binding.d.ts,loader,errors,handles,convert,index}.ts`；`Scene` 在 `ARKANALYZER_NATIVE=1` 时走 native（`scene-proxy.ts`），模型对象为真实 TS `ArkFile/ArkClass/ArkField/ArkMethod`，`ArkFile.getAST()` 懒解析 | `src/native/*`（约 960 行）；`tests/unit/native/scene-proxy.test.ts` |
| M2.4 兼容门禁 | 公共 API 基线（`lib/index.d.ts` 递归解析出 468 个导出名）；`src/index.ts` 不外泄 native 内部符号；`tsc --noEmit` 0 error；vitest 全绿 | `tests/unit/native/api-compat.test.ts`、`public-api-baseline.json` |
| M2.5 原生包 | `packages/arkanalyzer-native`：平台二进制加载、类型声明、`script/build.js` 暂存产物；主包以 `optionalDependencies` 声明 | `pnpm pack` 产物解包后 `require` → ABI=1 → 构建 scene 成功 |
| 发布工程 | 版本号 `0.1.0-beta.3`（Rust workspace）/ `2.0.0-beta.3`（npm 主包）/ `0.1.0-beta.3`（平台包）；`cargo package --list` 三个 crate 通过；`.github/workflows/native-ci.yml` 五平台矩阵与 tag 发布 | 见第 3 节 |

## 2. 本地验证结果（2026-12-11 复跑）

```text
cargo xtask check-all               ✅ fmt / clippy -D warnings / test / doc
cargo test --workspace --locked     ✅ 368 passed / 0 failed
vitest run                          ✅ 138 files / 1607 tests
vitest run tests/unit/native        ✅ 6 passed
npx tsc --noEmit                    ✅ 0 error
npx tsc -p tsconfig.prod.json       ✅ 0 error
cargo xtask native-smoke            ✅ 20 项（同步/异步、查询、CFG、IR、诊断 + 三工程双路径 IR 全等）
平台包 tgz 解包加载                 ✅ ABI=1、buildScene 成功
```

IR 对齐（`tests/resources` 36 个可对比资源）：

```text
text IR: 27/36 通过
JSON:     7/36 通过
```

## 3. Exit gate 逐项状态

| Exit gate 条件 | 状态 | 说明 |
|---|---|---|
| `npm run build` 通过、`lib/index.d.ts` 无未批准差异 | ✅ | `tsc` 双配置 0 error；API 基线用例通过 |
| 现有 vitest 通过 | ✅ | 1607/1607 |
| `Scene` + `inferTypes` + `getFiles` 双路径一致 | ✅ | native parity 用例 + smoke 三工程逐文件 IR 全等 |
| P0（napi 桥）关闭项 | ✅ | handle 枚举、按名查询、诊断通道、源码/行表 getter、异步入口全部可用 |
| 至少 Linux/macOS 两平台原生包可加载 | 🟡 | 本机仅 macOS arm64；Linux/Windows 需 CI 矩阵（工作流已就绪，仓库无 runner 访问权限） |
| HomeGraph 非 ArkUI 抽取端到端 | 🟡 | 仓库内无 HomeGraph 本体；以 `sample` / `defUseChain` / `scene` 三工程等价验证 |
| 发布 `0.1.0-beta.3` | 🟡 | 版本号、产物、流水线均就绪；`cargo publish` / `npm publish` 需要 registry 凭证 |

## 4. 后续执行步骤（具备环境时）

```bash
# 1) CI 多平台构建与冒烟（GitHub Actions）
#    push 到 rust/rust-poc 分支即可触发 .github/workflows/native-ci.yml
#    矩阵：linux x64/arm64、darwin x64/arm64、win32 x64

# 2) 发布（需凭证）
cargo publish -p arkanalyzer-parser --token "$CARGO_REGISTRY_TOKEN"
cargo publish -p arkanalyzer-core   --token "$CARGO_REGISTRY_TOKEN"
cargo publish -p arkanalyzer        --token "$CARGO_REGISTRY_TOKEN"
npm publish packages/arkanalyzer-native --access public --provenance   # 需 NPM_TOKEN
npm publish --provenance                                              # 主包

# 3) HomeGraph 端到端
#    在 HomeGraph 仓库中：npm i arkanalyzer@2.0.0-beta.3 arkanalyzer-native@0.1.0-beta.3
#    以 ARKANALYZER_NATIVE=1 运行非 ArkUI 抽取用例
```

## 5. 已知差距（与 M3 的边界）

- TS 侧默认仍走纯 TS 实现；切默认属 **M3**（`ARKANALYZER_NATIVE=1` 为 M2 的开关）
- IR 剩余差异及性质见 [m1-parity-gaps.md](m1-parity-gaps.md)：`cfg` 983（其中 897 行集中于 try/finally 单文件）、`Sdk` 606、`model` 253、`inferType` 210、`type` 188、`arkIRTransformer` 131、`save` 77、`exports` 37、`classTransformer` 20（TS 自身缺陷，不复刻）
