# 性能新一轮 item147（等价修复后重测 + substring ASCII 快路径）

- 日期: 2026-12-03
- 分支: rust-poc；HEAD c49c0287（P1/item147）；前置等价里程碑 1742/1778 = 97.98%（item145，316 测试）
- 上一冻结性能里程碑: MILESTONE-perf-item138.md（tag perf-milestone-item138，photos 3.03s/0.6489GiB，sbe 25.12s/3.5882GiB）
- 本轮起因: 等价修复 item139-145（尤其 item139 SDK 推断子阶段、item140 全工程预扫双 parse）改变性能特征，须重测基线并找新热点。

## 重测基线（item139-145 后，P1 前；release perf_scene + /usr/bin/time -v ×3）

| 靶 | wall 中位 | user 中位 | sys 中位 | MaxRSS 中位 | minor faults | 干净度 |
|---|---|---|---|---|---|---|
| photos | 3.30s | 2.81s | 0.47s | 653084kB=0.6228GiB | ~107K | Major0/FSin0/Swaps0/CPU99% 干净 |
| sbe | 32.59s† | 22.24s | 10.03s | 3669440kB=3.4994GiB | ~744K | Major0/Swaps0 但 FSin 10488/2672/0 → wall 污染 |

† sbe wall 受 FS inputs/sys 波动污染不可信，以 user 为准。
vs 冻结 item138：photos user 2.75→2.81(+2%)、峰值 0.6489→0.6228(-4%)；sbe user 19.90→22.24(**+11.8%**)、峰值 3.5882→3.4994(-2.5%)。
**关键异常**：photos minor faults 从 item138 的 ~6.5K 暴增到 ~107K（16×）——等价修复增加 get_text 调用量（预扫双 parse + SDK 推断），`String::from_utf16_lossy` 的 FromIterator<char> 无法预知 UTF-8 长度→String 增长 realloc churn。

## profiling（perf record -F 999 -g -e task-clock，3K 样本）

**方法学坑**：本机混合 Intel PMU（cpu_atom/cpu_core），默认硬件 cycles 事件在 perf_event_paranoid=4 下仅采到 7-21 样本（无效）。须 (1) sudo sysctl kernel.perf_event_paranoid=-1（测后还原 4）；(2) 用**软件事件 task-clock**（不受 PMU/paranoid 限制）才得 3K 有效样本。children 视图被内核地址主导（kptr_restrict），用户态相位分解不清，用 --no-children self 视图。
**worker shell 权限仅放行 git/cargo**，无法运行 /usr/bin/time、perf、二进制 → 性能测量/profiling 由主 agent 直接执行（主 agent shell 权限更广）。

photos self 热点（P1 前）：memmove 7.78% / from_utf16_lossy **5.80%** / mi_page_malloc_zero 5.62% / mi_free 5.00% / memcmp 3.55% / mi_theap_malloc_aligned 2.78% / Scanner::scan 2.41% / Arena::children 2.35% / Node::set_field 2.10% / build_scene_from_project_dir 1.91% / FullPosition::build_from_offsets 1.76% / IndexMap insert 1.57% / get_identifier_token 1.54% / Sip13 hash 1.42% / EncodeUtf16 1.39% / skip_trivia 1.36%。
归类：内存操作(alloc/free/memmove/memcmp) ~26%、utf16 转换 ~7.2%、解析 ~10%、hash ~3%。

## P1 / item147：substring ASCII 快路径（已提交 c49c0287，清晰收益）

`arkts-parser/src/text.rs` substring（= get_text utilities.rs:36 + scanner token 值热路径，5.80% self）：原 `String::from_utf16_lossy(&text[start..end])`。改为：全 ASCII 切片（所有 u16<0x80，标识符常见情形）用精确容量 `Vec<u8>` 单次 collect + `from_utf8_unchecked`；非 ASCII 回落 from_utf16_lossy 不变。**输出逐字节相同**。

- **IR 零变化门禁 eq181**：eq181 vs eq179 参考 = **1778/1778 全等**，对基线仍 1742/36（mismatch rel 集与 eq179 完全相同），**316 测试全绿**。
- **photos ×3**：wall 3.11/3.12/3.08 中位 **3.11s（基线 3.30，-6%）**；user 2.82/2.82/2.79 中位 2.82（持平）；sys 0.28/0.30/0.29 中位 **0.29（基线 0.47，-38%）**；MaxRSS 中位 654540kB=0.6242GiB（持平）；**minor faults 5865/8068/7202 ~7K（基线 107K，-93%，回到 item138 水平）**；Major0/FSin0/Swaps0 干净。
- **sbe ×3**：user 中位 22.31（基线 22.24，持平）；minor faults ~719K（基线 744K，-3%）；wall 污染不可信；MaxRSS 3.5247GiB（持平）。
- 机制：精确容量单次分配避免 from_utf16_lossy 的 String 增长 realloc → minor faults/page-fault 内核工作骤降 → sys/wall 改善（user 纯 CPU 持平）。photos 收益清晰，sbe 中性（sbe faults 由更大 arena/模型分配主导）。
- P1 后 self 热点：from_utf16_lossy **跌出 top**（确认生效）；memmove 7.35% / mi_free 5.51% / malloc 5.09% / memcmp 3.21% / 解析 ~10%。

## P2 / line_starts Arc 共享（已回退，非清晰收益）

设想：build_line_starts（position.rs:64）thread_local 缓存每次命中 `v.clone()` 整个 Vec<u32>，被多 builder 每文件多次调用（ts_node2_type 每类型字面量、ark_class_builder 每类）→ 改返回 Arc<Vec<u32>> 共享免克隆。改 position.rs + cfg_builder.rs(line_starts 字段) + value_transformer.rs(字段+set_line_starts)。
- release perf_scene 编译 exit0（deref 强制转换兼容 &[u32] 用法），但 **debug cargo test 编译失败**：tests/method_signature.rs:14 helper 声明 Vec<u32> 与 Arc 返回不匹配（E0308）。
- IR 零变化（eq182 vs eq179 = 1778/1778），但 **photos 时间中性**（wall 中位 3.09 vs P1 3.11、user 2.81 vs 2.82，均在噪声内），**MaxRSS 反升 +2%**（0.6372 vs 0.6242GiB），minor faults 5786 vs 7202。
- 判定：无 measurable 时间收益 + 峰值内存升 + 破坏测试编译 → **回退**（git checkout 3 文件，恢复 c49c0287）。line_starts Vec 克隆成本本就小（P1 后 faults 已低），Arc 理论正确但实测不值。

## 剩余空间评估（安全杠杆枯竭，与 item138 结论一致）

- P1 后热点：alloc/free/memmove ~21% + 解析 ~10% + memcmp 3.2%，无单一 >8% 可 tractable 目标。
- 边际安全杠杆（各 ~1-2%，多需中等改动）：line_starts Arc（P2 已试，中性回退）、readlink/canonicalize 缓存（resolve_import_file 0.68% + __readlink 0.71%）、模型克隆 scoped-borrow（BaseModel clone 1.11% + ArkClass.method_name_index IndexMap<String,Vec<u32>> clone 1.05% + IndexMap<String,u32> clone 0.62%）。
- pre_register_components 双 parse（~5% 潜在）：IR 需要它（C-over 前向引用补偿构建序），文本预检跳过非组件文件有 false-negative IR 风险（@ 与名间可含 trivia/注释），暂缓。
- 大收益需架构改动（IR 等价风险/侵入）：Box<InvokeExprData>（ValueData 104B→~24B，缩 values Vec + 改善局部性，但加堆分配，净收益不确定）、Rc 模型共享（27+ get_model().cloned()，make_mut COW，侵入 40+ 点）、String interning、rayon 并行（canonicalizer 插入序敏感）。
- 结论：本轮 P1 为清晰安全收益（photos wall -6%、alloc churn -93%、IR 零变化）；进一步大收益须承担 IR 等价风险，暂缓。

## 复现

- 重测基线/P1：`cargo build --release --example perf_scene`；仓库根 `/usr/bin/time -v ./rust/arkts-core/target/release/examples/perf_scene tests/resources/AppTestConfig.local.json`（photos）/ `/tmp/opencode/SceneBoardExtConfig.json`（sbe，fileCount 11275）。
- profiling：`sudo -A sysctl -w kernel.perf_event_paranoid=-1`（SUDO_ASKPASS=/usr/bin/ssh-askpass）；`perf record -F 999 -g -e task-clock -o <data> ./...perf_scene <config>`；`perf report -i <data> --stdio --no-children`；测后 `sysctl -w kernel.perf_event_paranoid=4` 还原。
- IR 零变化门禁：debug dump-ir → /tmp/opencode/photos-eqN，对比参考 eq179（`re.sub(r'\b\d{2}:\d{2}:\d{2}(?:[.,]\d+)?\b','[..]',text)` splitlines 全等），须 1778/1778。
- 原始日志：/tmp/opencode/perfbase_{photos,sbe}_*.log、perfp1_{photos,sbe}_*.log、perfp2_photos_*.log、perf_photos_report.txt(P1前)、perf_photos_p1_self.txt(P1后)、test_eq181.log、compare_eq181.log。

## 提交 hygiene
- *.log gitignore，原始证据嵌入本文档；0 target/基线/.ir 入 git；perf_event_paranoid 测后还原 4；P2 仪表/改动测后 git checkout 回退。