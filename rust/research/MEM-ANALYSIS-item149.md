# 内存构成精确分析 + 降内存杠杆（item149 起）

- 日期: 2026-12-03；HEAD c49c0287（P1/item147 后）；等价 1742/1778，316 测试
- 当前峰值（MaxRSS，release ×3 中位）：photos 0.6242GiB（P1）/ sbe 3.4994GiB（基线）；TS 基线 photos 0.9702 / sbe 4.9124GiB。
- 仪表：临时 perf_scene 打印 SIZES/COUNTS/CANON/VARIANTS（测后 git checkout 回退）；原始 /tmp/opencode/memdiag_{photos,sbe}.log。

## SIZES（size_of 字节）
```
ValueData=104 Stmt=56 Cfg=280 ArkMethod=624 ArkClass=528 ArkField=168
MethodSignature=72 ClassSignature=40 FieldSignature=64 TypeData=80
LocalData=72 InvokeExprData=96 FieldRefData=48 BinopExprData=40 Constant=32 BasicBlock=128
```

## COUNTS / CANON / VARIANTS
```
photos: values=1415686 stmts=755633 cfgs=59319
        canon class=20534 method=85287 field=74070 ns=609 file=2903 type=70016
        variants local=539278(38.1%) constant=226968(16.0%) invoke=229536(16.2%)
                 fieldref=198345(14.0%) global=0 phi=0 binop=71728(5.1%) other=149831(10.6%)
sbe:    values=10633297 stmts=5486509 cfgs=403626
        canon class=83032 method=471140 field=274874 ns=617 file=11275 type=593882
        variants local=3984816(37.5%) constant=1961298(18.4%) invoke=1977141(18.6%)
                 fieldref=1263629(11.9%) global=0 phi=0 binop=463855(4.4%) other=982558(9.2%)
```
temp 签名（item138 MEMDIAG，结构同）：sbe temp class≈399530 method≈1792815 field≈834267（存**签名**非模型：MethodSignature 72B/ClassSignature 40B/FieldSignature 64B）；formal canonicalizer 存签名+模型（ArkMethod 624B 等）。

## 内存构成估算（sbe，峰值 3.5GB）
| 结构 | 量级 | 占比 |
|---|---|---|
| values Vec 10.6M×104B | ~1106MB | ~31% |
| stmts 5.49M×56B | ~307MB | ~9% |
| formal method 471K×(624模型+72签名) | ~328MB | ~9% |
| temp method 1.79M×72B + 结构 | ~129MB+ | ~4% |
| cfgs 403K×280B | ~113MB | ~3% |
| cfg_blocks 707K×128B | ~90MB | ~3% |
| formal field 274K×(168+64) | ~64MB | ~2% |
| types 593K×80B | ~47MB | ~1% |
| formal class 83K×(528+40) | ~47MB | ~1% |
| temp class/field + canonicalizer hash 表 + transient | 余量 | |

**values Vec 是最大单一消费者（31%）**。ValueData 104B 由 InvokeExprData(96B) 主导（InstanceInvokeExpr{base4,invoke96}=100→枚举104）；LocalData 72B 次之。global/phi 变体计数=0（死变体，但非最大，删之不缩枚举）。

## 杠杆评估
- **item149（最大清洁杠杆，已提交）= InvokeExprData 稀有字段 Box 化**：`real_generic_type_ids: Option<Vec<u32>>`(24B) 与 `spread_flags: Option<Vec<bool>>`(24B) 绝大多数 None → 改 `Option<Box<Vec<...>>>`(8B)。InvokeExprData 96→64B → InstanceInvokeExpr 变体 4+64→72B（对齐）→ 枚举由 LocalData 72B 主导 → **ValueData 104→80B（-24B/值）**。常见 invoke 无额外堆分配（None→空指针）；仅稀有 Some 时 +1 Box 间接。数据不变 → IR 零变化（读取经 deref）。改动：ir.rs 2 字段类型 + value_transformer.rs 10 个 CallArgs 克隆点 .map(Box::new)（None 点/invoke-to-invoke 克隆点不变）+ tests/value_transformer.rs:194 断言机械适配 Some(Box::new(vec![false,true]))（值/语义不变）。读取点 0 适配（ir.rs:324 flags.get(i) 经 Box deref 兼容）。
  - 注：仅删 instantiated_type_id(8B) 不够——InvokeExprData 96→88 仍使枚举 104（对齐后 invoke 变体 96+tag）；须降到 ≤64B 让 LocalData 主导才缩枚举。
- Box 整个 InvokeExprData（不拆稀有字段）：枚举→80B 但每 invoke +96B 堆 → 净仅 -36MB 且 +2M 分配 churn（P1 教训：churn→minor faults→时间回归），**不值**。
- Box 所有大变体（Local+invoke+constant+...）：枚举→~16B 但 +9M 堆分配 → 净 -153MB 且巨量 churn 时间回归，**不值**。
- 死字段单删（LocalData.used_stmts/GlobalRef/def_use_chains）：不缩枚举（invoke 主导），仅 ~10MB 堆，边际。
- temp 签名 retire/dedup：dedup 改类型 intern → IR-unsafe（identity_sig_key=-temp_id-1）；retire 须确认 dump 不引用，风险。
- Rc 模型共享 / String interning：降 transient 克隆与重复串，侵入 40+ 点，IR 风险，暂缓。
- ArkMethod 624B / Cfg 280B 死字段排查：潜在但需逐字段验证读取点。

## item149 实测结果（已提交，清晰双降收益）

size_of 验证（临时 perf_scene 仪表，测后回退）：**ValueData 104→80B、InvokeExprData 96→64B、LocalData 72B（转为主导）、FieldRefData 48B**；values 计数不变（photos 1415686 / sbe 10633297）。

**IR 零变化门禁 eq183**：eq183 vs eq179 参考 = **1778/1778 全等**，对基线仍 1742/36，**316 测试全绿**（exit 0）。

**耗时/内存对比（release perf_scene + /usr/bin/time -v ×3 中位数，干净测量）**：

| 靶 | 指标 | P1 前驱 | item149 | 降幅 |
|---|---|---|---|---|
| photos | MaxRSS | 0.6242GiB | **0.5918GiB** | **-5.2%（-33MB）** |
| photos | user | 2.82s | **2.72s** | -3.5% |
| photos | wall | 3.11s | **3.01s** | -3.2% |
| photos | minor faults | ~7K | ~6.6K | 持平 |
| sbe | MaxRSS | 3.5247GiB | **3.1662GiB** | **-10.2%（-367MB）** |
| sbe | user | 22.31s | **20.44s** | -8.4% |
| sbe | minor faults | ~719K | ~598K | -17% |

sbe 本次 FS inputs 0/Swaps 0/Major 0 **干净**（wall 中位 26.04s 可信）；photos Major0/FSin0 干净。
机制：枚举 104→80B 直接缩 values Vec（sbe -254MB 理论，实测 MaxRSS -367MB 含分配器/页效应 + churn 减少）；更小枚举→更好缓存局部性→user/wall 同步改善（非仅内存）。常见 invoke 无额外堆分配，故无 P1 式 churn 回归。

**测量污染教训**：首次 photos 测量与 tester 并发 cargo test（编译+316 测试抢 CPU）→ user 3.21/wall 3.55（假 +14% 回归）。**MaxRSS 不受 CPU 竞争影响（可靠），但 user/wall 须待并发负载结束后干净重测**。清洁重测后 user 2.72/wall 3.01（实际 -3.5%/-3.2% 改善）。性能测量务必独占 CPU（无并发 cargo/test/dump）。

## item150 实测结果（已提交，删死字段缩枚举 80→64B）

全仓核实死字段（所有构造点 None/Vec::new()，零有效读取）：LocalData 的 `original_value`/`declaring_stmt`/`used_stmts`（40B）、InvokeExprData 的 `instantiated_type_id`（8B，value_type_id_with_reg:2100 死读块永不触发）。删除 + 机械修 27 个 InvokeExprData 构造点 + 9 个 LocalData 构造点 + 删死读块 3 行（field 分支 FieldRefData.instantiated_type_id 保留，删它不缩枚举）+ tests/value_transformer.rs:171 机械适配。

size_of 验证：**ValueData 80→64B（优于预测 72B！）**、InvokeExprData 64→56B、LocalData 72→32B、FieldRefData 48B（保留）。
**64B 而非 72B 的原因**：删字段后主导变体 InstanceInvokeExpr{base u32(4), invoke 56}=60B→align8=64B，其 base(u32) 后有 4B padding，枚举判别式(u8)落入该 padding，无需额外 8B tag 槽 → 枚举 64B。values 计数不变（photos 1415686 / sbe 10633297）。

**IR 零变化门禁 eq184**：eq184 vs eq179 = **1778/1778 全等**，对基线仍 1742/36，**316 测试全绿**（exit 0）。

**耗时/内存对比（release ×3 中位，干净测量）**：

| 靶 | 指标 | item149 | item150 | 降幅 |
|---|---|---|---|---|
| photos | MaxRSS | 0.5918GiB | **0.5483GiB** | **-7.3%（-45MB）** |
| photos | user | 2.72s | 2.75s | 持平 |
| photos | wall | 3.01s | 3.04s | 持平 |
| sbe | MaxRSS | 3.1662GiB | **3.0174GiB** | **-4.7%（-152MB）** |
| sbe | user | 20.44s | 20.32s | 持平 |
| sbe | wall | 26.04s | **23.79s** | -8.6% |
| sbe | minor faults | ~598K | ~530K | -11% |

sbe FSin0/Swaps0/Major0 干净；photos 干净。理论 16B×10.6M=-170MB，实测 sbe MaxRSS -152MB 吻合。

## item151 实测结果（已提交，删模型死字段）

全仓核实死字段（所有构造点 None，零读取、无 getter，IR dump 不打印）：`source_code: Option<String>`（ArkMethod/ArkClass/ArkField/ArkFile/ImportInfo/ExportInfo）、`source_codes: Option<Vec<String>>`（ArkNamespace）、`local_class_sig_ids: Option<IndexMap<String,u32>>`（ArkMethod）。纯删 7 模型文件 15 行（struct 字段 + Default 初始化器 + ark_field clear_all_references 的 self.source_code=None）。config.save_source_code_by_default 标志保留（vestigial，超范围）。tests/ 零构造站点（无需适配）。

size_of 验证：**ArkMethod 624→528B（-96B：local_class_sig_ids 的 Option<IndexMap> 实为 72B + source_code 24B）**、ArkClass 528→504B（-24B）、ArkField 168→144B（-24B）、ArkFile 360B、ValueData 64B（不变）。计数不变（sbe methods 471140 / classes 83032 / fields 274874）。

**IR 零变化门禁 eq185**：eq185 vs eq179 = **1778/1778 全等（连 raw 字节级都相同）**，对基线仍 1742/36，**316 测试全绿**（exit 0）。

**耗时/内存对比（release ×3 中位，干净测量）**：

| 靶 | 指标 | item150 | item151 | 降幅 |
|---|---|---|---|---|
| photos | MaxRSS | 0.5483GiB | **0.5265GiB** | **-4.0%（-22MB）** |
| photos | user/wall | 2.75/3.04s | 2.74/3.04s | 持平 |
| sbe | MaxRSS | 3.0174GiB | **2.9575GiB** | **-2.0%（-61MB），跌破 3GB** |
| sbe | user/wall | 20.32/23.79s | 20.60/23.99s | 持平 |
| sbe | minor faults | ~530K | ~497K | -6% |

sbe FSin0/Swaps0/Major0 干净。理论 ArkMethod -96B×471K=-45MB + ArkClass -2MB + ArkField -6.6MB=-54MB，实测 sbe -61MB 吻合（含克隆/分配器效应）。ArkMethod 克隆频繁，缩小亦降克隆成本。

## item152 实测结果（已提交，graph 内存：删 def_use_chains + BasicBlock exceptional Box）

(A) Cfg.def_use_chains 死字段（全仓零 insert/read，DefUseChain 仅被此字段引用）→ 删字段 + import + 整个死模块 src/base/def_use_chain.rs + base/mod.rs 声明。(B) BasicBlock.exceptional_successor_blocks/exceptional_predecessor_blocks（Option<Vec<BlockId>> 各 24B，仅 try/catch 块有，绝大多数 None）→ Option<Box<Vec<BlockId>>>（8B，item149 模式）。get_or_insert_with(|| Box::new(Vec::new())) 适配；cfg_builder 仅 2 处按值迭代改 *excs/*exceptional（deref 移动）；其余 .as_ref().map 读取与 tests 经 deref/Debug 兼容零改动。

size_of 验证：**Cfg 280→256B（-24B def_use_chains）**、**BasicBlock 128→96B（-32B exceptional Box）**、ValueData 64B/ArkMethod 528B（不变）。sbe cfgs 403626 / blocks 707839。

**IR 零变化门禁 eq186**：eq186 vs eq179 = **1778/1778 全等**，对基线仍 1742/36，**316 测试全绿**（exit 0）。

**耗时/内存对比（release ×3 中位，干净测量）**：

| 靶 | 指标 | item151 | item152 | 降幅 |
|---|---|---|---|---|
| sbe | MaxRSS | 2.9575GiB | **2.9010GiB** | **-1.9%（-58MB）** |
| sbe | user/wall | 20.60/23.99s | 20.41/23.91s | 持平 |
| sbe | minor faults | ~497K | ~477K | -4% |
| photos | MaxRSS 中位 | 0.5265GiB | 0.5349GiB | 均值持平（见下） |

sbe FSin0/Swaps0/Major0 干净。理论 Cfg -24B×403K=-9.7MB + BasicBlock -32B×707K=-22.6MB=-32MB，实测 sbe -58MB（含 mimalloc 尺寸类 96B 比 128B  packing 更优 + Vec 容量效应）。
**photos 中位 +1.6% 是噪声**：item151 三 run 578496/552044/551984（均值 560841，1 高 2 低双峰→中位偏低 552044），item152 三 run 562768/560700/560840（均值 561436）；**均值差 +0.1%（持平）**。photos 理论仅 -5MB（cfgs 59K/blocks 115K 小），低于 ±10MB run 方差底。判定 photos 持平、sbe 清晰 -58MB 收益。

## 本轮累计内存成果（P1 → item149 → item150 → item151 → item152）

| 靶 | P1 前驱 | item149 | item150 | item151 | item152 | 累计降幅 | TS 基线 | Rust/TS |
|---|---|---|---|---|---|---|---|---|
| photos MaxRSS | 0.6242GiB | 0.5918 | 0.5483 | 0.5265 | **0.5349GiB** | **-14.3%（-93MB）** | 0.9702GiB | **55.1%** |
| sbe MaxRSS | 3.5247GiB | 3.1662 | 3.0174 | 2.9575 | **2.9010GiB** | **-17.7%（-638MB）** | 4.9124GiB | **59.1%** |

四项均 IR 零变化 + 316 测试 + 时间持平或改善（无 churn 回归）。机制：item149 Box 稀有 Option<Vec>（InvokeExprData 96→64B）；item150 删死字段（LocalData 72→32B + InvokeExprData 64→56B）→ 枚举 104→80→64B（-38%），values Vec sbe 1.1GB→680MB；item151 删模型死字段（ArkMethod 624→528B 等）；item152 删 Cfg 死字段 + BasicBlock exceptional Box（Cfg 280→256B、BasicBlock 128→96B）。sbe 峰值跌破 3GB 至 2.90GiB。
（photos 中位在 item151/152 间 ±9MB 波动属 run 方差，均值持平；累计以 P1→item152 中位计 -14.3%。）

## 后续候选杠杆（较侵入/已否定，暂缓）

- **stmt_to_block 提前清理（已排查否定）**：Cfg.stmt_to_block HashMap（sbe ~5.49M 条目≈88MB）现在 scene.rs:59-68 于 build 末尾 clear+shrink。设想每文件 build 后即清以降峰值——**否定**：scene.rs:375 `cfg.get_starting_block()`（→stmt_to_block.get）在 **lower_closures** post-build 相位使用，提前清会使 `?` 早退跳过闭包 lowering → IR 变化。ir_transformer 不用 stmt_to_block，但 lower_closures 用。现有末尾清理已在最早安全点（lower_closures+update_constructors 之后），~88MB 峰值时必需存活，无可行杠杆。
- **ArkMethod 528B**（item151 后，sbe 471K×528B≈249MB）：body Option<ArkBody>（ArkBody=locals IndexMap + used_globals/alias_type_map Option<IndexMap> + traps Option<Vec> + cfg Option<u32>）、declare_sig_ids/declare_origin_full_positions/generic_type_ids Option<Vec> 多稀有。Box 化潜在 -20~40MB，但访问点多（get_declare_sig_ids .as_deref()、body 频繁访问），侵入；Box body 对 Some body 反增堆分配（churn 风险）。
- **Stmt 56B**（sbe 5.49M×56B≈307MB）：StmtKind 由稀有 AliasTypeDefine{...import_rhs Option<String>}(40B) 主导，Box 稀有变体潜在收益，侵入（StmtKind match 点多）。
- 进一步缩 values 枚举 64→? 须改 temp_method_sig_id Option<u32> 为哨兵 u32（IR 核心机制，风险高），暂缓。
- String interning / Rc 模型共享：降重复串与 transient 克隆，IR 风险（插入序敏感），暂缓。
- **结论**：清洁死字段/稀有 Box 杠杆已枯竭（values 枚举 64B 近最优、ArkMethod/Cfg/BasicBlock 死字段已删、exceptional 已 Box）。本轮 4 项累计 sbe -17.7%（-638MB）/photos -14.3%。进一步须承担侵入/IR 风险，收益递减（各 ~0.7-1.5%），暂缓。

## 方法学
- 内存测量：主 agent `/usr/bin/time -v`（MaxRSS=峰值）；worker shell 仅 git/cargo 无法运行。
- IR 零变化门禁：debug dump-ir → eqN 对比 eq179 参考须 1778/1778 全等 + 316 测试。
- size_of 验证：临时 perf_scene 仪表（测后回退）。