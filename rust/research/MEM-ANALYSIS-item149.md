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
- **item149（最大清洁杠杆，实施中）= InvokeExprData 稀有字段 Box 化**：`real_generic_type_ids: Option<Vec<u32>>`(24B) 与 `spread_flags: Option<Vec<bool>>`(24B) 绝大多数 None → 改 `Option<Box<Vec<...>>>`(8B)。InvokeExprData 96→64B → InstanceInvokeExpr 变体 4+64→72B（对齐）→ 枚举由 LocalData 72B 主导 → **ValueData 104→80B（-24B/值）**。sbe values -254MB（-23% values，**-7% 峰值**），photos -34MB（-5% 峰值）。常见 invoke 无额外堆分配（None→空指针）；仅稀有 Some 时 +1 Box 间接。数据不变 → IR 零变化（读取经 deref）。改动：2 字段类型 + ~10 个 CallArgs 克隆点 .map(Box::new)；None 点/invoke-to-invoke 克隆点不变。
  - 注：仅删 instantiated_type_id(8B) 不够——InvokeExprData 96→88 仍使枚举 104（对齐后 invoke 变体 96+tag）；须降到 ≤64B 让 LocalData 主导才缩枚举。
- Box 整个 InvokeExprData（不拆稀有字段）：枚举→80B 但每 invoke +96B 堆 → 净仅 -36MB 且 +2M 分配 churn（P1 教训：churn→minor faults→时间回归），**不值**。
- Box 所有大变体（Local+invoke+constant+...）：枚举→~16B 但 +9M 堆分配 → 净 -153MB 且巨量 churn 时间回归，**不值**。
- 死字段单删（LocalData.used_stmts/GlobalRef/def_use_chains）：不缩枚举（invoke 主导），仅 ~10MB 堆，边际。
- temp 签名 retire/dedup：dedup 改类型 intern → IR-unsafe（identity_sig_key=-temp_id-1）；retire 须确认 dump 不引用，风险。
- Rc 模型共享 / String interning：降 transient 克隆与重复串，侵入 40+ 点，IR 风险，暂缓。
- ArkMethod 624B / Cfg 280B 死字段排查：潜在但需逐字段验证读取点。

## 方法学
- 内存测量：主 agent `/usr/bin/time -v`（MaxRSS=峰值）；worker shell 仅 git/cargo 无法运行。
- IR 零变化门禁：debug dump-ir → eqN 对比 eq179 参考须 1778/1778 全等 + 316 测试。
- size_of 验证：临时 perf_scene 仪表（测后回退）。