# Photos noinfer 性能里程碑 item138（内存+耗时双收益）

- 日期: 2026-12-03
- 分支: rust-poc (原 photos-noinfer-95pct, 未 push)
- 主提交: f877f966 (item136-138 实测记录); 冻结锚点 = tag perf-milestone-item138
- git tag: perf-milestone-item138
- 性能代码提交链: c73442f8(132) → 8800e3c8(133-135) → 112b28b1(136) → ccad232b(137) → 7c74e60e(138)
- 归一化等价: 1716/1778 = 96.51% (62 文件差异分析按指令暂停)
- 测试: 309 passed / 0 failed
- 等价门禁: eq167→eq171 逐文件归一化全等 (每项 IR 零变化)

## TS 基线溯源（迁移起点）

此前文档未记录 ArkAnalyzer TS 核心 git commit 起点，现从 git 历史核定补记：

- **ArkAnalyzer TS 源基线**: `f9c23e6ec778b948331bf45107ff2b559e518890`（2026-11-28 16:05:50 +0800, "fix: guard getDeclaringArkFile when file model is hollowed"）——src/ 最后一次改动; `git diff f9c23e6e HEAD -- src/` 为空, **HEAD 的 src/ 树与之逐字节相同**, 迁移期间 TS 留作参考未改（ADR-001）。
- **迁移入库时 TS HEAD**: `8ac9038290c0a188299f79df6fc7b45892acfcea`（2026-11-28 16:48:02 +0800, "!1113 merge fix/scene-hollow-declaring-file into master"）= 首个 rust 提交 045fc005 的父提交; `git describe --tags` = **2.0.2-beta.3-2-g8ac90382**（最近上游版本 tag 2.0.2-beta.3 之后 2 提交; package.json 名义版本 2.0.0-beta.2）。
- **解析器 fork 基线**: ohos-typescript 安装副本 **4.9.5-r4**（node_modules/ohos-typescript/package.json）; ADR-006 记其确切 npm tarball 来源不可判定, 以安装副本行为为 record 基准。
- **app-cases IR 基线**（photos-config-noinfer.out 等）由 harness dump_ir.js 自 lib/ prod build（上述 TS src/ + fork parser）录制, 首次入库于 045fc005。
- **首个 rust/ 提交**: `045fc0051e45f5fc7da90c040314059841d045aa`（95.44% 里程碑, 826 路径一次性入库）; 此前迁移工作在工作树未提交, 故 rust/ 的 git 历史自 045fc005 起。
- 复现核定: `git rev-list -n1 2.0.0-beta.2`=b96a871d（HEAD 祖先, 旧版本）; `git merge-base --is-ancestor f9c23e6e 045fc005`=YES; `git log 045fc005..HEAD -- src/`=空。

## 冻结对比总表

### 耗时 (wall, release 中位数)

| 靶 | TS 基线 | 优化前 Rust | 当前 Rust | vs TS 倍率 | vs TS 降幅 | vs 优化前 |
|---|---|---|---|---|---|---|
| photos | 9.20s | 15.24s | 3.03s | 3.04× | -67.1% | 5.03× |
| sbe | 55.33s | 78.35s | 25.12s | 2.20× | -54.6% | 3.12× |

### 内存

| 靶 | TS 基线(峰值) | 当前峰值(MaxRSS) | 当前末尾(VmRSS) | 峰值 vs TS | 末尾 vs TS* |
|---|---|---|---|---|---|
| photos | 0.9702GiB | 0.6489GiB | 0.6490GiB | -33.1% | -33.1% |
| sbe | 4.9124GiB | 3.5882GiB | 3.3601GiB | -27.0% | -31.6%* |

### 优化历程 (wall)

| 阶段 | photos wall | photos 峰值GiB | sbe wall | sbe 峰值GiB |
|---|---|---|---|---|
| 优化前 | 15.24s | — | 78.35s | — |
| item132 sync克隆消除 | 3.26s | 0.7946 | 25.76s | 4.3919 |
| item133-135 借用+hash | 3.06s | 0.8161 | 35.86s† | 4.3466 |
| item136-138 内存(当前) | 3.03s | 0.6489 | 25.12s | 3.5882 |

口径: * 末尾 vs TS 为 VmRSS-to-峰值混合口径, 公平对比用峰值-to-峰值(sbe -27.0%)。† item135 轮 sbe wall 受 swap 污染(sys 14-17s, major faults 波动)不可信; 当前轮干净(Major faults=0, FS inputs=0, CPU 99%)wall 可信。TS 基线取自历史日志未重跑。

## 性能修复项 (每项 IR 零变化门禁)

| item | 机制 | 提交 | 门禁 |
|---|---|---|---|
| 132 | sync_class_methods_from_registry 克隆消除 (scoped borrow 替代 1 ArkClass+2K ArkMethod 克隆/sync) | c73442f8 | eq167 |
| 133 | property_access 字段查找内联 probe (免 base_class ArkClass+ArkField 克隆) | 8800e3c8 | eq168 |
| 134 | build_array_method_signature scoped 借用 (免 builtin Array ArkClass 克隆) | 8800e3c8 | eq168 |
| 135 | hash_string32 encode_utf16 peekable 迭代免临时 Vec (hash 值逐字不变) | 8800e3c8 | eq168 |
| 136 | StmtCommon 删除 text/original_text/source_code/operand_positions_packed 四死字段 (Stmt 152→56B) | 112b28b1 | eq169 |
| 137 | build 末尾清 cfg.stmt_to_block/block_remap/for_of_spliced (dump 仅用 block_order+blocks) | ccad232b | eq170 |
| 138 | Vec shrink_to_fit 容量回收 (ir_arena.values/stmts, cfgs, 各 canonicalizer list/models) | 7c74e60e | eq171 |

## 原始实测证据 (冻结, *.log 被 gitignore 故嵌入本文档)

### SIZES (size_of 字节, 6 次一致)

```
ValueData=104 Stmt=56 Cfg=280 ArkMethod=624 ArkClass=528 MethodSignature=72 TypeData=80
```

ValueData 枚举 104B 由 InvokeExprData(96B) 主导; Stmt 56B = StmtKind(40) + StmtCommon(Option<FullPosition> 12) 对齐。

### CAPS (item138 shrink 后 cap==len 核实)

```
photos: values_len=1415678 values_cap=1415678 stmts_len=755627 stmts_cap=755627 cfgs_len=59319 cfgs_cap=59319
sbe:    values_len=10633297 values_cap=10633297 stmts_len=5486509 stmts_cap=5486509 cfgs_len=403626 cfgs_cap=403626
```

### item138 六次运行原始计时 (/usr/bin/time -v + /proc/self/status)

| run | fileCount | wall | user | sys | MaxRSS kB | VmHWM kB | VmRSS kB | Major | FSin | Exit |
|---|---|---|---|---|---|---|---|---|---|---|
| photos_1 | 2903 | 2.91 | 2.65 | 0.26 | 684836 | 684976 | 684976 | 0 | 0 | 0 |
| photos_2 | 2903 | 3.26 | 2.93 | 0.32 | 669608 | 669608 | 588700 | 0 | 0 | 0 |
| photos_3 | 2903 | 3.03 | 2.75 | 0.28 | 680404 | 680576 | 680576 | 0 | 0 | 0 |
| sbe_1 | 11275 | 26.72 | 19.90 | 6.81 | 3698380 | 3698380 | 3523276 | 0 | 0 | 0 |
| sbe_2 | 11275 | 25.12 | 19.78 | 5.33 | 3767620 | 3767620 | 3503396 | 0 | 0 | 0 |
| sbe_3 | 11275 | 24.66 | 20.08 | 4.57 | 3762520 | 3762520 | 3549428 | 0 | 0 | 0 |

中位数: photos wall 3.03 / MaxRSS 680404kB=0.648884GiB / VmRSS 680576kB=0.649048GiB; sbe wall 25.12 / MaxRSS 3762520kB=3.588219GiB / VmRSS 3523276kB=3.360058GiB。
VmHWM vs VmRSS: photos 2/3 次相等(mimalloc 原地缩), 1 次峰值高 79MiB; sbe 峰值高 171-258MiB(构建期 transient)。本轮 6 次 Major faults=0/FS inputs=0/Swaps=0/CPU 99%, sbe wall 未受 swap 污染。

### MEMDIAG 内存构成计数 (release perf_scene 仪表, 测后已回退)

```
photos: formal class=20394 method=85287 field=73850 ns=609 file=2903
        temp class=37844 method=194315 field=100747
        type=69451 values=1415678 stmts=755627 cfgs=59319
        cfg_blocks=114889 stmt_to_block=738203 removed_blocks=4559
sbe:    formal class=82895 method=471140 field=274653 ns=617 file=11275
        temp class=399530 method=1792815 field=834267
        type=593325 values=10633297 stmts=5486509 cfgs=403626
        cfg_blocks=707837 stmt_to_block=5396602 removed_blocks=26102
```

sbe temp 总 3.03M = formal 3.65× (无去重无 retire); temp 签名 identity_sig_key=-temp_id-1 (registry:272) → dedup 改类型 intern → IR-unsafe。

## 度量方法学

- Rust 必须 release: `cd rust/arkts-core && cargo build --release --example perf_scene`
- 计时: 仓库根 `/usr/bin/time -v ./rust/arkts-core/target/release/examples/perf_scene [config]`
- photos config: tests/resources/AppTestConfig.local.json (fileCount 2903)
- sbe config: /tmp/opencode/SceneBoardExtConfig.json (fileCount 11275, 易失需重生成)
- 峰值=Max RSS(VmHWM), 末尾=VmRSS(/proc/self/status 仪表读取); user 是稳定代码成本口径, wall 含 swap 环境噪声, 归因优先 user, 干净轮(faults=0)wall 可信
- 等价归一化: 两侧 `re.sub(r'\b\d{2}:\d{2}:\d{2}(?:[.,]\d+)?\b', '[..]', text)` 后 splitlines
- TS 基线(历史日志未重跑): photos 9.20s/0.9702GiB, sbe 55.33s/4.9124GiB
- 优化前 Rust: photos 15.24s, sbe 78.35s

## 剩余空间评估 (安全杠杆枯竭)

- 安全边际杠杆: readlink 缓存 / utf16 4× 编码去重 / line_starts Arc 共享, 各~3-8% 时间或~10MB 内存, 边际。
- 8-20× 目标需并行化(rayon): canonicalizer 插入序敏感, IR 等价风险高。
- 更多内存需 Rc 模型共享 / String interning / Box<InvokeExprData>: 27 处 get_model().cloned() 多为 mutate+set_model 模式, Rc 需 make_mut 拷贝-on-write, 侵入 40+ 点+时间风险; box 堆(96B/invoke)加回, 净收益不确定(~120-320MB)。
- 死字段单删(LocalData/GlobalRef/def_use_chains)不缩 ValueData 枚举(invoke 主导), 仅~10MB+const_flag 写消除, 单独不值。
- 结论: 上述架构改动需承担 IR 等价风险, 暂缓; 当前为安全收益稳固里程碑。

## 参考 dump 与复现

- 当前参考: /tmp/opencode/photos-eq171 (易失 tmpfs, 重启即失)
- 重生成: `./rust/app/target/debug/dump-ir --config tests/resources/AppTestConfig.local.json --format text --output <dir> --infer 0`
- TS 基线已在仓库: rust/app-cases/photos-config-noinfer.out (61M, .gitignore out/ 排除, 不入 git)
- 全量测试: `cd rust/arkts-core && cargo test --quiet --no-fail-fast` (309/0)
- 性能复现: `cargo build --release --example perf_scene`; `/usr/bin/time -v ./rust/arkts-core/target/release/examples/perf_scene [config]`
- 内存计数复现: 临时给 TempSignatureCanonicalizer 加 len() + perf_scene 打印 MEMDIAG/SIZES/CAPS/MEM (测后回退)

## 提交 hygiene

- *.log 被 .gitignore 排除, 原始证据冻结于本文档
- 0 target/, 0 基线 .out, 0 .ir 产物入 git
- 仪表(perf_scene MEMDIAG/SIZES/CAPS/MEM + TempSignatureCanonicalizer::len)测后已 git checkout 回退, perf_scene.rs 恢复 12 行原状
- rustfmt 组件未安装, 未做 cargo fmt
