# 内存分析与降内存轮（item149 起）——含重大纠正记录

- 日期: 2026-12-03；分支 rust-poc
- 等价基线: 1742/1778 = 97.98%（item145），316 测试
- 性能前驱: P1/item147（c49c0287，substring ASCII），photos MaxRSS 0.6242GiB / sbe 3.5247GiB
- TS 基线峰值: photos 0.9702GiB / sbe 4.9124GiB

## ⚠️ 重大纠正（用户指出，已回退错误删除）

**错误**：item150/151/152 以「当前 Rust 端口 grep 零读取」为据，删除了一批字段并宣称大幅降内存（累计 sbe -17.7%/-638MB）。**用户纠正：def_use_chains 是按需构建的可选公共 API 字段，不是死字段。** 逐项对照 TS 原版 src/ 核查后确认——**我删的每一个字段都是 TS 真实模型/公共 API 字段**，由惰性 API 按需填充，被推导/源码打印/调用图/SSA 消费：

| 被误删字段 | TS 原版证据（src/） | 填充 API / 消费端 |
|---|---|---|
| Cfg.def_use_chains | Cfg.ts:176 getDefUseChains()、:279 buildDefUseChain()；index.ts:42 export DefUseChain | buildDefUseChain 公共分析 API |
| LocalData.declaring_stmt | Local.getDeclaringStmt/setDeclaringStmt | Cfg.buildDefUseStmt:205；Scene.ts、ValueInference、ArkTsInference、SourceTransformer/SourceStmt/PrinterUtils、PagBuilder/RapidTypeAnalysis 等大量使用 |
| LocalData.used_stmts | Local.getUsedStmts/addUsedStmt | buildDefUseStmt:212/216/224；推导/指针分析/打印 |
| LocalData.original_value | Local.setOriginalValue | StaticSingleAssignmentFormer.ts:183（SSA） |
| InvokeExprData.instantiated_type_id | Expr.ts:106 / Ref.ts:158 instantiatedTypeID | 类型推导 TypeInference.replaceTypeWithReal 惰性计算 |
| source_code（ArkMethod/Class/Field/File/Import/Export） | 各模型 private sourceCode + getCode/setCode | 源码保存 API（save_source_code_by_default） |
| ArkNamespace.source_codes | ArkNamespace.ts:32 sourceCodes + getCodes/setCodes | 源码保存 API |
| ArkMethod.local_class_sig_ids | ArkMethod.ts:78 localClassSigIDs + addLocalClassSigID/getLocalClassSigID | 局部类解析（ModelUtils.findLocalClassInMethodChain） |

**根本错误判据**：「当前 Rust 端口零读取」≠ 死字段。这些字段在 noinfer dump 中恒 None/空，是因为**端口尚未实现这些惰性 API 的生产端/消费端**（buildDefUseStmt/buildDefUseChain/setCode/类型推导/源码打印/调用图），而非字段无用。删除它们虽通过 IR 零变化门禁（dump 不打印它们），却**破坏 TS 公共 API parity**，违反 AGENTS.md「公共 API 向后兼容」约束，并断了后续 port 这些 API 的基础设施。

**纠正动作**：`git checkout d6cf08ad -- src tests examples` 恢复全部被删字段 + DefUseChain 模块到 item149 态；仅保留两项**数据保全的表示优化**（见下）。已用 rust-anything `rules` 工具向 rust/RULES.md 追加 3 条规则：删任何字段前必查 TS getter/setter/builder API；内存优化只许保全字段与数据的表示变更（如 Box 稀有 Option<Vec>）；「端口零读取」不是死字段证据。

**撤回声明**：之前宣称的 sbe -17.7%（-638MB）/photos -14.3% 中，约 -249MB（sbe）来自错误的 API 字段删除，**予以撤回**。合法收益见下。

## 精确内存构成（仪表化 perf_scene，原始数据有效）

SIZES（原始，字节）：ValueData=104 Stmt=56 Cfg=280 ArkMethod=624 ArkClass=528 ArkField=168 MethodSignature=72 ClassSignature=40 FieldSignature=64 TypeData=80 LocalData=72 InvokeExprData=96 FieldRefData=48 BinopExprData=40 Constant=32 BasicBlock=128。

COUNTS/VARIANTS：
- photos: values=1415686 stmts=755633 cfgs=59319 blocks=114890；local 38.1% constant 16.0% invoke 16.2% fieldref 14.0% binop 5.1% other 10.6% global/phi=0。
- sbe: values=10633297 stmts=5486509 cfgs=403626 blocks=707839；local 37.5% constant 18.4% invoke 18.6% fieldref 11.9% binop 4.4% other 9.2% global/phi=0。
- canon sbe: class 83032 method 471140 field 274874 ns 617 file 11275 type 593882；temp method≈1.79M（存签名 72B 非模型）。

最大消费者：values Vec（sbe 10.6M×104B≈1.1GB，占峰值 31%），由 InvokeExprData(96B) 主导枚举尺寸；LocalData 72B 次之。

## 合法保留的优化（数据/字段保全，仅表示变更）

### item149（d6cf08ad，保留）：InvokeExprData 稀有字段 Box 化
`real_generic_type_ids: Option<Vec<u32>>`(24B) 与 `spread_flags: Option<Vec<bool>>`(24B) 绝大多数 None → `Option<Box<Vec<...>>>`(8B)。**字段保留、数据不变**，仅表示变更（读取经 deref，TS getRealGenericTypes/getSpreadFlags API 不受影响）。InvokeExprData 96→64B → ValueData 枚举 **104→80B**（LocalData 72B 转为主导）。
- IR 零变化 eq183=eq179 1778/1778，316 测试。
- sbe MaxRSS 3.5247→3.1662GiB（**-10.2%/-367MB**），user 22.31→20.44（-8.4%），minor faults -17%。
- photos MaxRSS 0.6242→0.5918GiB（-5.2%/-33MB），user 2.82→2.72，wall 3.11→3.01。
- 机制：缩 values Vec（sbe -254MB 理论）+ 更好局部性；常见 invoke 无额外堆分配（None→空指针），无 churn 回归。

### BasicBlock exceptional 边 Box 化（保留，原 item152 的合法部分）
`exceptional_successor_blocks`/`exceptional_predecessor_blocks`（Option<Vec<BlockId>> 各 24B，仅 try/catch 块有，绝大多数 None）→ `Option<Box<Vec<BlockId>>>`(8B)。**字段保留、数据不变**。BasicBlock **128→96B**。get_or_insert_with(|| Box::new(Vec::new())) 适配；cfg_builder 2 处按值迭代 *excs/*exceptional；其余 .as_ref().map 读取与 tests 经 deref 兼容。
- 理论 sbe -22MB（707839 块×32B），photos -3.7MB；**在 ±50MB(sbe)/±20MB(photos) run 方差内，单独信号不清**。

## 纠正后实测（item149 + BasicBlock Box，所有 API 字段恢复）

size_of 确认：ValueData=80 InvokeExprData=64 LocalData=72 **Cfg=280（def_use_chains 恢复）BasicBlock=96（Box）ArkMethod=624（source_code/local_class 恢复）**。

**IR 零变化门禁 eq187**：eq187 vs eq179 = **1778/1778 全等（总字节 58,299,550 亦相同）**，对基线仍 1742/36，**316 测试全绿**。

耗时/内存（release ×3 中位，干净测量）：

| 靶 | 指标 | P1 前驱 | 纠正后 | 降幅 |
|---|---|---|---|---|
| sbe | MaxRSS | 3.5247GiB | **3.1806GiB** | **-9.8%（-352MB）** |
| sbe | user | 22.31s | 19.59s | -12.2% |
| photos | MaxRSS 中位 | 0.6242GiB | 0.6108GiB | -2.1%（均值 0.6043，-3.2%） |
| photos | user | 2.82s | 2.59s | -8% |

sbe FSin0/Swaps0/Major0 干净。**合法收益由 item149 主导**（ValueData 104→80B，sbe -367MB）；BasicBlock Box 理论 -22MB 但淹没在 run 方差（纠正态 sbe 均值比 item149 略低 5.6MB，方向一致）。photos run 方差大（619720~640748），中位/均值差异属噪声。Rust 峰值约 TS 的 photos 63% / sbe 65%。

## 后续杠杆评估（纠正后）

- **字段删除：禁止**（凡 TS 模型/API 存在的字段）。见 RULES.md。values 枚举进一步缩小须改 temp_method_sig_id 等为哨兵——但这些都是 API 字段，不可删；表示优化（Box）已用于稀有 Option<Vec>。
- 仍可考虑（数据保全、侵入）：Stmt 稀有变体 Box、ArkMethod 稀有 Option<Vec>（declare_sig_ids/generic_type_ids 等）Box——但须保全字段，且访问点多、收益递减、churn 风险。
- String interning / Rc 模型共享：IR 风险（插入序敏感），暂缓。
- stmt_to_block 提前清理：已否定（lower_closures scene.rs:375 get_starting_block 需它，现有末尾清理已在最早安全点）。
- **结论**：清洁且 API 安全的降内存杠杆基本用尽（item149 为主，sbe ~-10%）。进一步须侵入式表示优化且收益递减，暂缓。

## 方法学与教训

- 内存测量：主 agent /usr/bin/time -v（MaxRSS=峰值），须独占 CPU（并发 cargo/test 会污染 user/wall，但 MaxRSS 不受 CPU 竞争影响）。
- **死字段判据教训（核心）**：判断字段是否可删，必须对照 **TS 原版 src/ 的 getter/setter/builder API**，而非仅 grep 当前 Rust 端口。端口零读取通常意味着对应 API 尚未 port，绝非字段死。IR 零变化门禁只保证当前 dump 输出不变，**不保证 API parity**——noinfer dump 不调用惰性分析/源码/推导 API，故删其字段也能过门禁，这是盲区。
- IR 零变化门禁：debug dump-ir → eqN 对比 eq179（时间戳归一化 splitlines 全等），须 1778/1778。
- 原始日志：/tmp/opencode/memdiag_{photos,sbe}.log、membox_clean_*（item149）、mem150_*、mem151_*、mem152_*、memcorr_*（纠正后）、test_eq183/184/185/186/187.log、compare_eq18*.log。