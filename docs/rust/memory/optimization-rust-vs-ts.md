# 静态分析器的内存优化方案：Rust 与 TypeScript 双实现

> **文档定位**：把「对象图 → 索引化数组」这套通用内存优化手段系统化，每个方案同时给出 Rust 与 TypeScript 两种实现，并诚实标注两种语言各自的天花板。
> **案例来源**：ArkAnalyzer（方舟分析器）的 ArkIR 内存模型；数据取自本仓库实测基线，非估算。
> **读者**：编译器/静态分析框架的作者、需要把 Node.js 分析器推进到 10GB 级代码库的团队。
> **术语**：全文术语集中解释见 [附录 A](#附录-a-术语表)。先读 [§2 最小术语集](#2-最小术语集) 可以无痛读完正文。

---

## 目录

- [0. 导读：这套方案的适用边界](#0-导读这套方案的适用边界)
- [1. 结论摘要](#1-结论摘要)
- [2. 最小术语集](#2-最小术语集)
- [3. 基线：问题有多严重](#3-基线问题有多严重)
- [4. V8 的内存模型](#4-v8-的内存模型)
- [5. 方案总览](#5-方案总览)
- [6. S1 句柄化与 Arena](#6-s1-句柄化与-arena)
- [7. S2 数组的结构化（SoA）](#7-s2-数组的结构化soa)
- [8. S3 变长邻接的 CSR 布局](#8-s3-变长邻接的-csr-布局)
- [9. S4 字符串驻留与压缩](#9-s4-字符串驻留与压缩)
- [10. S5 两段式 Canonical 表](#10-s5-两段式-canonical-表)
- [11. S6 精确内存核算与分代驱逐](#11-s6-精确内存核算与分代驱逐)
- [12. S7 并行构建与确定性编号](#12-s7-并行构建与确定性编号)
- [13. S8 边界批量化](#13-s8-边界批量化)
- [14. 组合预算与验收](#14-组合预算与验收)
- [15. 实施顺序](#15-实施顺序)
- [16. 反模式清单](#16-反模式清单)
- [附录 A　术语表](#附录-a-术语表)
- [附录 B　代码索引](#附录-b-代码索引)

---

## 0. 导读：这套方案的适用边界

**适用**（三条同时成立才值得做）：

1. IR 节点数 ≥ 10⁶（语句 + 值 + 类型 + 签名），或常驻内存 ≥ 2 GB；
2. 分析是**批量遍历**型（调用图、指针分析、数据流），而不是单点随机访问；
3. 需要**并行**、**常驻/增量**，或**硬内存预算**（容器限额、IDE 插件、CI 并发）。

**不适用**：

- 单文件/小项目分析（< 10⁵ 节点）：数组化带来的是样板代码，收益在噪声内；
- 分析结果以**对象图层层暴露给调用方**（`getX().getY().getZ()`）：数组化会被 API 层抵消，必须先设计查询接口（见 [§13](#13-s8-边界批量化)）；
- 团队没有性能测量能力：数组化会**掩盖**问题，没有基线和回归门禁时，它只是把 bug 换个地方藏。

**核心命题**：真正的收益不在「省了几个字节」，而在三处质变——

| 质变 | 机制 | 章节 |
|---|---|---|
| 遍历从「跳堆」变「扫内存」 | SoA + CSR | [§7](#7-s2-数组的结构化soa)、[§8](#8-s3-变长邻接的-csr-布局) |
| 身份比较从「hash + equals」变「整数相等」 | Canonical 表 | [§10](#10-s5-两段式-canonical-表) |
| 内存从「运行时猜测」变「可精确预算」 | Arena + 核算 | [§6](#6-s1-句柄化与-arena)、[§11](#11-s6-精确内存核算与分代驱逐) |

想先弄清「为什么 JS 的对象这么贵」，直接读 [§4 V8 的内存模型](#4-v8-的内存模型)：那一章把对象头、属性溢出、元素种类、容量冗余、字符串表示、GC 分层与 RSS 口径逐项拆开，是后面所有方案的前提。

---

## 1. 结论摘要

| 结论 | 说明 |
|---|---|
| **Rust 能拿到 ~90% 的理论收益，TS 能拿到 ~60%** | 差距全部来自三件 TS 结构上做不到的事：无对象头、无 GC、可共享可变堆。 |
| **但不是「要么全做，要么不做」** | 8 个方案相互独立，可逐个落地；S1–S4 在 TS 里也能拿到大部分收益（本仓库已有半成品）。 |
| **最大单项收益是 S4（字符串）+ S2（SoA）** | 两者合计通常占可回收内存的 50–60%。 |
| **最容易被忽略的是 S6（精确核算）** | 它不只是省内存，而是让「驱逐 / 并行 / 增量」三个能力同时成立的前提。 |
| **最危险的是 S5 的「两段式」** | 语义正确性靠不变量维持，TS 里需要 1300 行校验器；Rust 里靠类型状态，但设计错一次就是全局 ID 污染。 |
| **TS 侧还有一层 V8 表示层水分** | 隐藏类/`PropertyArray`、元素种类、容量 slack、空容器共享——单项 5%–15%，低风险可叠加，见 [§4](#4-v8-的内存模型)。 |
| **不要一次重写** | 按 [§15](#15-实施顺序) 分四阶段，每阶段有独立验收指标和回退路径。 |

---

## 2. 最小术语集

先记住 8 个词，正文就通了。完整表见 [附录 A](#附录-a-术语表)。

| 术语 | 一句话 | 类比 |
|---|---|---|
| **Arena**（区域分配） | 一大块内存顺序分配，用下标引用，整块释放 | 一次性租整层楼，房间号代替门牌 |
| **Handle**（句柄） | 用 `u32` 下标代替指针/对象引用 | 数据库主键，不是行指针 |
| **SoA**（数组的结构化） | 每个字段一个数组，不是每个对象一个结构体 | 通讯录按「姓名表 / 电话表」分列 |
| **AoS**（结构体的数组） | 每个对象一个结构体，字段挨着放 | 每条联系人一张卡片 |
| **CSR**（压缩稀疏行） | `offsets` + 扁平邻接表，表示变长邻接 | 目录页 + 连续正文 |
| **Interning**（驻留） | 相同字符串只存一份，返回整数 `Symbol` | 词典 + 词条编号 |
| **Canonical 表**（规范化表） | 相同**结构**的类型/签名得到同一 ID | 身份证号，按内容发号 |
| **Seal**（封存） | 构建期可变，封存后只读 | 草稿 → 定稿 |

---

## 3. 基线：问题有多严重

### 3.1 代码规模（ArkAnalyzer，实测）

| 项 | 数值 | 出处 |
|---|---|---|
| TypeScript 源码 | 236 文件 / 89,583 行 | `src/` 统计 |
| 直接依赖 TS AST（`ohos-typescript`） | 25 文件 / 15,467 行（**17%**） | `grep -rl ohos-typescript` |
| 前端依赖包体积 | 38 MB（vendored fork） | `node_modules/ohos-typescript` |
| C++ 前端 | 已原生（clang + FlatBuffers），TS 侧 17k 行只做转换 | `src/frontend/cppFrontend` |
| Type 子类 | 20+ 个，2,560 行 | `src/core/base/Type.ts` |
| 校验器 | 1,385 行 | `src/core/common/CanonicalizerValidator.ts` |

### 3.2 内存与时间基线

> 以下基线 2026-12-16 重新录制（commit `edfe2e03`，含 position-refactor / 字符串驻留等主干优化）。

ArkTS 样例（`tests/samples/perf/baseline/photos.json`，1,779 文件 / 1,779·57,726 方法 / 721,155 语句）：

| 阶段 | 耗时 | GC 次数 | GC 停顿 | RSS 峰值 |
|---|---|---|---|---|
| `buildConfig` | 41 ms | 1 | 31 ms | 716 MB |
| `buildScene` | **8,510 ms** | 64 | 297 ms | 1,103 MB |
| `inferTypes` | **3,026 ms** | 18 | 90 ms | 1,113 MB |

大仓 ArkTS 基线（`tests/samples/perf/baseline/scene_board.json`；8,756 个 `.ets`、10,152 个扫入文件、**5,372,790 条语句**、409,992 个方法）：

| 阶段 | 耗时 | GC 次数 | GC 停顿 | RSS 峰值 |
|---|---|---|---|---|
| `buildConfig` | 270 ms | 3 | 39 ms | 716 MB |
| `buildScene` | **60,645 ms** | 433 | 1,941 ms | 3,567 MB |
| `inferTypes` | **24,537 ms** | 113 | 921 ms | **3,598 MB** |
| **合计** | **85,452 ms** | **549** | **2,900 ms** | **3,598 MB** |

RSS 峰值取各阶段高水位（平均会低估）。旧基线（`4b59f3b`）为 109,171 ms / 5,217 MB，本轮重录后下降约 22%（时间）与 31%（RSS）。

大仓（HomeGraph，SceneBoard 多模块，另一条流水线）：

| 策略 | 墙钟 | 峰值内存 |
|---|---|---|
| 默认并行 | ~433 s | **~8.5 GB** |
| 全串行（换内存） | ~458 s（+6%） | ~3.8 GB |

### 3.3 三个「已经到天花板」的信号

1. **内存靠反推**：`MemoryMonitor` 用 `RSS_TO_HEAPUSED_RATIO = 0.85` 把 RSS 限额换算成 `heapUsed` 限额——因为 V8 不告诉你一个对象有多大。见 `src/frontend/common/MemoryMonitor.ts:48`。
2. **并行靠进程**：没有 `worker_threads`，多进程各自复制堆，所以「并行」只换来内存叠加（8.5 GB），墙钟几乎不变（433 s vs 458 s）。
3. **阻塞靠看门狗**：Scene 构建是同步的，会卡死事件循环，宿主（HomeGraph）必须挂 liveness watchdog 兜底。

> 结论：**这不是调参能解决的问题**，`--max-old-space-size=16384`、`--liftoff-only`、`memoryLimitMB` 驱逐都只是延缓。要动的是数据布局。

---

## 4. V8 的内存模型

> 这一章回答「为什么 S1/S2 有效」。看懂之后可以自己估算：某个 TS 侧优化能省多少、天花板在哪、值不值得做。
> 文中字节数均为**量级估计**（指针压缩开启的 64 位 V8），具体值随 V8 版本浮动，但**方向稳定**。

### 4.1 一个对象的字节账

V8 里每个堆对象的前三个字是固定的：

| 组成 | 大小 | 作用 |
|---|---|---|
| map 指针 | 4 B（压缩）/ 8 B | 指向隐藏类（形状 + 方法表） |
| properties 指针 | 4 B | 指向属性后备存储（`PropertyArray`）或空 |
| elements 指针 | 4 B | 指向元素后备存储（数组内容）或空 |

**合计 12 B（压缩）/ 24 B**——这就是「对象头」。之后才是真正有用的字段。

字段分两类：

- **对象内属性**（in-object property）：直接排在对象头之后，4 B/个。构造函数里出现的字段数决定预留多少槽位；
- **溢出属性**（out-of-object，存进 `PropertyArray`）：槽位不够时，V8 给对象挂一个独立数组，**多一次分配 + 多一次间接寻址**。

```ts
class A {                 // 构造时看到 2 个字段 → 预留 2 个对象内槽位
    x!: number;           // ⚠️ 只声明、不初始化 → 构造时并不存在这个属性
    y!: number;
}
const a = new A();        // 此刻 {x, y} 都还没有槽
a.x = 1;                  // 隐藏类迁移 #1（新增属性 x）
a.y = 2;                  // 隐藏类迁移 #2
```

每加一个「构造时没见过」的字段就要迁移一次隐藏类；槽位用尽后属性进 `PropertyArray`。**同一个类的实例如果加字段的顺序/数量不同，会形成多个隐藏类**，让内联缓存退化成多态查找。

极端情况是**字典模式**：属性数量巨大、用了 `delete`、或 `Object.create(null)`，V8 会把属性存储换成哈希表——每个属性额外几十字节、访问要算哈希。**`delete` 是这套机制里最贵的操作**。

### 4.2 数字数组的元素种类：一次赋值可能让内存翻倍

JS 数组不只有「长度」，还有一个**元素种类**（elements kind），一旦退化就不会回去：

| 元素种类 | 每个元素 | 什么时候变成它 |
|---|---|---|
| `PACKED_SMI_ELEMENTS` | 4 B（小整数） | `[1, 2, 3]` |
| `PACKED_DOUBLE_ELEMENTS` | 8 B | 只要写入过**一个**小数或大整数 |
| `PACKED_ELEMENTS` | 4 B 指针 + 堆上对象 | 写入字符串、对象、`null` |
| `HOLEY_*` | 同上，但带空洞 | `delete arr[i]`、`arr[100] = x`、`new Array(n)` |

```ts
const a = [1, 2, 3];      // PACKED_SMI：元素区 12 B
a.push(1.5);              // 全数组升格 PACKED_DOUBLE → 元素区翻倍
a.push('x');              // 再升格 PACKED_ELEMENTS → 每元素变指针，非小整数被装箱成 HeapNumber（约 16 B）
const b = new Array(1000); b[0] = 1;   // HOLEY_SMI：容量先按 1000 分配
delete a[0];              // 打洞后永远是 HOLEY；索引过稀还会转字典模式
```

在 IR 这种百万级容器里，「一个 `1.5`、一个 `undefined`」就足以让整个数组每条元素多付 4–12 B。这也是 S2 推荐用 `Uint32Array`/`Int32Array` 存 ID 的原因——它没有元素种类的概念，值域固定。

### 4.3 容量冗余（slack）与 TypedArray 的真实成本

**增长冗余**：`Array.prototype.push` 的扩容公式大致是 `newCap = oldCap + (oldCap >> 1) + 16`（1.5 倍 + 16）。所以 `arr.length` 与底层 elements 的容量不是一回事——**常见浪费 25%–50%**，小数组更明显（长度 3 也可能已按 16 分配）。

```ts
const used = [];            // capacity 0
for (let i = 0; i < 100; i++) used.push(i);   // length=100，capacity≈150
const exact = used.slice(); // ✅ 精确容量副本；旧的 150 槽等 GC
```

**`splice` 留洞**：中间插入/删除后，尾部可能留下多余槽位，`length` 变了但容量没收。

**TypedArray 不是永远更省**：一个 `Int32Array` 在 V8 里是**三件套**——`JSTypedArray` 对象（约 40–56 B）+ `ArrayBuffer` 对象（约 32 B）+ 独立分配的后备存储（有最小块大小）。长度为 2 的 `Int32Array` 合计百字节级，而等价的紧凑 number 数组只有几十字节。

| 场景 | 该用什么 |
|---|---|
| 百万级、长度稳定、存 ID | **TypedArray**（4 B/元素，无种类、无装箱） |
| 小规模（< 32）、频繁增删 | **普通数组**（三件套开销 > 收益） |
| 长度未知、构建期不断 push | **普通数组 + 封存时 `slice()` 收口** |

这三条正是 S2 与 PR #1115 的取舍依据，详见 [§7.4](#74-容量维度slack空容器与-typedarray-的真实成本)。

### 4.4 字符串的六种表示

| 表示 | 开销 | 何时出现 |
|---|---|---|
| `SeqOneByteString` | 约 12 B 头 + 1 B/字符 | ASCII/Latin-1 字面量与拼接结果 |
| `SeqTwoByteString` | 约 12 B 头 + 2 B/字符 | 含中文等非 Latin-1 字符 |
| `ConsString` | 约 20 B（左右指针） | `a + b` 的中间结果（rope，访问时才展平） |
| `SlicedString` | 约 20 B（父串 + 偏移） | `s.substring(a, b)`，**保活整条父串** |
| `ThinString` | 约 20 B（转发指针） | 驻留表命中后的重定向 |
| `ExternalString` | 头 + 外部缓冲区 | 包装外部内存（分析器少见） |

关键词是 **internalized string**：属性名、对象字面量的键会被驻留（全进程唯一），而**运行时拼出来的字符串不会**。所以 `Map<string, ...>` 的 key 仍各自占一份内容 + 哈希缓存。

### 4.5 Map / Set 与「看不见」的分配

`Map`/`Set` 底层是 `OrderedHashMap`：桶数组 + 每条约 3 个槽（key、value、链指针）。

- **每条 32–56 B**，负载因子约 0.5–0.75，桶数组还有空位；
- **键会被保活**：`new Map<string, Local>()` 里的字符串即使别处已无人引用，也被这张表持有；
- 与「按整数下标的数组」相比，**同样信息量通常是 2–4 倍内存 + 一次哈希**。

顺带一个常见隐性分配：默认参数每次调用都会求值。

```ts
getUses(acc: Value[] = []) { ... }                                // ❌ 每次调用分配一个空数组
getUses(acc?: Value[]) { const out = acc ?? EMPTY_VALUES; ... }   // ✅ 共享冻结空数组
```

### 4.6 堆的分层与 GC 行为

| 空间 | 内容 | 回收方式 | 典型停顿 |
|---|---|---|---|
| 新生代（new space） | 新分配的小对象；两个半区（semi-space），每个几 MB–16 MB | Scavenge（复制存活对象） | 亚毫秒–几毫秒 |
| 老生代（old space） | 活过两次 scavenge 的对象 | 标记-清扫-压缩（增量标记） | 几十–几百毫秒 |
| 大对象空间 | 超过阈值（约 128–512 KB）的对象 | 不移动，随老生代回收 | 视情况 |
| 代码空间 / 只读空间 | JIT 代码、内建对象 | — | — |

两个推论：

1. **GC 成本 ≈ 存活对象数 × 标记/复制的单位成本**，与「总字节数」只是间接相关。所以「100 万个小对象换成 10 个大数组」的收益来自对象数下降，而不只是字节数下降。
2. **停顿来自老生代**。新生代 GC 便宜但频繁（`buildScene` 阶段 457 次），对象一旦晋升，就会在后续标记-压缩里变成几十毫秒级停顿。

实测对照：photos 192 次 GC 共 820 ms；scene_board 551 次共 5.95 s，且 `buildScene` 阶段 **`(garbage collector)` 是排名第一的 CPU 消耗项（7.2 s）**。

### 4.7 heapUsed ≠ RSS

```ts
process.memoryUsage()
// { rss, heapTotal, heapUsed, external, arrayBuffers }
```

| 字段 | 含义 | 是否计入 `--max-old-space-size` |
|---|---|---|
| `heapUsed` | 堆内**活着**的对象 | ✅ 受老生代上限约束 |
| `heapTotal` | V8 已向系统申请的堆 | — |
| `external` | C++ 对象、`ArrayBuffer` 后备存储等堆外内存 | ❌ |
| `arrayBuffers` | 其中的 `ArrayBuffer` 部分 | ❌ |
| `rss` | 进程常驻物理内存（代码段、栈、堆、共享库、未归还的页） | ❌ |

这解释了两件事：

1. **为什么需要 `RSS_TO_HEAPUSED_RATIO = 0.85` 这种「猜」**——代码只能观测 RSS，而能驱逐的是堆内对象，两者之间差着代码段、栈、堆外缓冲和未归还页；本次实测比值 0.875（4,160/4,756 MB）。
2. **为什么调大 `--max-old-space-size` 不一定救得了 OOM**——堆外内存（TypedArray 后备存储、SQLite、原生 AST）不受它约束，进程仍可能被 OS 杀掉。

### 4.8 汇总：五个「隐形倍率」

| # | 机制 | 典型放大 | 谁的水分 |
|---|---|---|---|
| 1 | 对象头 + 属性溢出（PropertyArray） | 1.2–2× | 每个对象 |
| 2 | 元素种类退化（double / 装箱 / 空洞） | 2–4× | 数字数组 |
| 3 | 容量冗余（push/splice 后不收口） | 1.5–2× | 每个增长型数组 |
| 4 | 字符串表示（两种编码 / rope / 切片保活父串） | 1–3× | 字符串 |
| 5 | `Map`/`Set` 的桶与链开销 | 2–4× | 键值表 |

**Rust 方案（S1–S4）的目标就是把 1–5 号倍率压回 ~1×**：arena 消掉 1，`Int32Array`/SoA 消掉 2，CSR 压平消掉 3，`Symbol` 驻留消掉 4 和 5。

### 4.9 哪些水分 TS 能挤，哪些挤不掉

| 手段 | 能省 | 代价 | 见于 |
|---|---|---|---|
| 构造函数内联全部字段（保持对象内属性） | 1 号倍率的一部分 | 8 行改动，需逐类排查 | [§6.2](#62-对象表示层隐藏类与属性溢出ts-侧能挤的第一层水分) |
| 空容器惰性化 + 共享冻结单例 | 1 号倍率的一部分 | 读写路径都要处理 `undefined` | [§7.4](#74-容量维度slack空容器与-typedarray-的真实成本) |
| 封存后 `slice()` 收口容量 | 3 号倍率 | 一次 O(n) 拷贝 + 峰值多一份 | [§7.4](#74-容量维度slack空容器与-typedarray-的真实成本) |
| 用 `Int32Array` 存 ID（大列） | 2 号倍率 | 小列反而更贵 | [§7.3](#73-typescript-实现) |
| 字符串驻留（`Map<string, id>`） | 4 号倍率的一部分 | 表自身 32–56 B/条 | [§9](#9-s4-字符串驻留与压缩) |
| **挤不掉**：对象头、GC、跨线程共享、精确字节核算 | 1 号倍率的地板 | 语言运行时决定 | [§14.2](#142-两种语言的天花板) |

### 4.10 本仓库的两个工程证据

| PR | commit | 机制 | 规模 |
|---|---|---|---|
| [#1115](https://gitcode.com/openharmony-sig/arkanalyzer/pull/1115) `compact array size` | `d81cc98b`、`1b1300f3`、`5eaa3213`、`93e555dd`、`6d23078b` | 空容器惰性化 + `slice()` 收口 + `Int32Array` 回退 | 44 文件 / +608 −337 |
| [#1116](https://gitcode.com/openharmony-sig/arkanalyzer/pull/1116) `inline hot optional fields` | `f2c73e48` | 构造函数内联 optional 字段，消除 `PropertyArray` 溢出 | 3 文件 / +8 行 |

两个 PR 都已并入 `master`，[§3.2](#32-内存与时间基线) 的 scene_board 基线（2026-12-16 更新：**85.5 s / RSS 峰值 3.60 GB**；旧值 109.2 s / 4.98 GB）已经包含它们的收益。它们属于「在现有对象模型里挤水分」，是**低风险、可叠加、单项量级通常 5%–15%** 的优化；数量级收益仍要靠 [§8](#8-s3-变长邻接的-csr-布局)（CSR / 扁平化）与 [§9](#9-s4-字符串驻留与压缩)。

## 5. 方案总览

| # | 技术 | 主要收益 | 收益量级 | Rust 可达成 | TS 可达成 | 成本（人周） | 风险 |
|---|---|---|---|---|---|---|---|
| S1 | Arena + 句柄 | 消除对象头/逐对象分配/属性溢出 | 高 | 100% | 60% | 2–3 | 低 |
| S2 | SoA | cache 利用率、精确核算、容量收口 | 高 | 100% | 80% | 2–3 | 低 |
| S3 | CSR + 树扁平化 | 遍历局部性 | 高 | 100% | 70% | 2–4 | 中 |
| S4 | 字符串驻留 + 压缩 | 字符串字节（常占 30%） | 高 | 100% | 60% | 3–4 | 低 |
| S5 | 两段式 Canonical 表 | 类型/签名比较、去重 | 高 | 100% | 90%（已实现） | 4–6 | **高** |
| S6 | 精确核算 + 分代驱逐 | 硬内存预算 | 中高 | 100% | 40% | 2–3 | 中 |
| S7 | 并行 + 确定性编号 | 墙钟（核数线性） | 高 | 90% | 50% | 4–6 | 高 |
| S8 | 边界批量化 | 消除 FFI 税 | 中 | 100% | 30% | 2–3 | 中 |

「TS 可达成」= 在该语言里能做到理论收益的百分之多少，剩余部分受语言结构限制（见 [§14.2](#142-两种语言的天花板)）。

本表只列**数据布局**层面的方案。V8 表示层的技巧（隐藏类、元素种类、容量 slack、空容器共享）不属于这 8 个方案，但决定了每个方案在 TS 里还剩多少可拿——见 [§4](#4-v8-的内存模型)。

---

## 6. S1 句柄化与 Arena

### 6.1 症状

```ts
// 每个节点都是一次独立堆分配，各自带对象头、各自被 GC 追踪
class ArkAssignStmt extends Stmt {
  private leftOp: Value;    // 指针
  private rightOp: Value;   // 指针
}
class ArkBody {
  private locals: Map<string, Local>;   // 每个 body 一张哈希表
  private cfg: Cfg;                     // Cfg 里还有 Map<Stmt, BasicBlock>
}
```

问题不在「对象」本身，而在：**每个对象 12–24 B 的对象头（指针压缩下 12 B，否则 24 B）+ 一次分配 + 一次 GC 标记 + 一次指针跳转**，且引用是地址，无法序列化、无法共享、无法换出。

### 6.2 对象表示层：隐藏类与属性溢出（TS 侧能挤的第一层水分）

在谈「把对象换成下标」之前，先看 TS 里**不动数据模型**就能拿回的一层——它来自 V8 的[对象形状](#41-一个对象的字节账)机制。

**机制**：V8 按构造函数里出现的字段数，在对象尾部预留**对象内属性槽**（4 B/个）。而 `protected cfg!: Cfg;` 这种**只声明、不初始化**的字段，构造时并不占槽，等第一次赋值才加进去：

```ts
// ❌ 每个字段第一次赋值都触发一次隐藏类迁移；槽位用尽后进 PropertyArray
class Stmt {
    protected cfg!: Cfg;
    protected originFullPosition?: FullPosition;
    protected operandPositionsPacked?: number[];
}
```

一旦溢出，每个对象要多挂一个 `PropertyArray`（约 16–32 B + 一次独立分配），字段访问也多一层间接；如果同类实例的加字段顺序不同，还会分裂成多个隐藏类，让内联缓存退化。

**修法就是把这几个字段在构造函数里显式初始化**（PR [#1116](https://gitcode.com/openharmony-sig/arkanalyzer/pull/1116) 全部内容，3 文件 8 行）：

```ts
public constructor() {
    this.cfg = undefined as unknown as Cfg;
    this.originFullPosition = undefined;
    this.operandPositionsPacked = undefined;
}
```

**可复用的规则清单**：

| 规则 | 原因 |
|---|---|
| 构造函数里初始化**所有**字段（含 optional，用 `undefined`） | 保持单态形状，字段留在对象内 |
| 不要 `delete obj.prop` | 触发字典模式 |
| 不要按条件给实例加字段 | 同类多形状 → 内联缓存多态 |
| 数组初始化时元素种类一致（别混 `undefined`/小数/对象） | 避免 `PACKED_*` 升格 |
| 不要用稀疏数组/大下标初始化 | 避免 `HOLEY` 与容量先行分配 |

**边界**：省掉的是「溢出」这一层，**字段数和对象头没变**；字段本来就少的对象收益接近于零；用 `undefined` 占位仍然占 4 B 槽位——换来的是不再溢出、形状稳定。

**Rust 对照**：arena 里字段就是列，根本没有「对象形状」这个概念，也不需要这类技巧。这也是 Rust 侧不需要「构造函数内联」的原因。

**怎么验证**：`node --allow-natives-syntax` 配合 `%HasFastProperties(obj)` / `%DebugPrint(obj)` 看对象是否处于 fast mode、属性是否在对象内；或对比堆快照里 `PropertyArray` 节点数量。

### 6.3 Rust 实现

```rust
use std::marker::PhantomData;
use std::num::NonZeroU32;

/// 零成本、按类型区分的下标。Idx<Stmt> 与 Idx<Value> 不能互赋。
pub struct Idx<T>(NonZeroU32, PhantomData<fn() -> T>);

impl<T> Idx<T> {
    fn new(raw: u32) -> Self { Idx(NonZeroU32::new(raw).expect("0 保留为 NONE"), PhantomData) }
    fn index(self) -> usize { (self.0.get() - 1) as usize }
}

/// 通用 arena：一次分配，整块释放；不做单对象 free。
pub struct Arena<T> { items: Vec<T> }
impl<T> Arena<T> {
    pub fn alloc(&mut self, v: T) -> Idx<T> { self.items.push(v); Idx::new(self.items.len() as u32) }
    pub fn get(&self, i: Idx<T>) -> &T { &self.items[i.index()] }
    pub fn len(&self) -> usize { self.items.len() }
}
```

**关键点**：

- `NonZeroU32` 让 `Option<Idx<T>>` 仍然是 **4 B**（利用了 `NonZeroU32` 的 niche，见 [附录 A](#附录-a-术语表)）；
- `PhantomData<fn() -> T>` 是**零大小**的，只用于类型区分；
- arena 的粒度 = 生命周期边界。ArkAnalyzer 里正好是 `ArkBody`：**丢一个方法体 = drop 一个 arena**，这就是 [§11](#11-s6-精确内存核算与分代驱逐) 分代驱逐能成立的前提。

```rust
pub struct BodyIr {
    locals: Arena<LocalRecord>,
    values: Arena<ValueRecord>,
    stmts:  Arena<StmtRecord>,
    cfg:    CfgSoA,
}
```

### 6.4 TypeScript 实现

TS 能做「句柄化」，但**不能**做 arena——JS 没有批量分配原语。所以 TS 版是「数字句柄 + 普通对象/并行数组」：

```ts
declare const StmtBrand: unique symbol;

/** 零运行时成本的品牌类型：StmtId 与 ValueId 编译期不互通 */
export type StmtId = number & { readonly [StmtBrand]: true };

/** 用普通数组当 arena：push 返回下标 */
export class IdArena<T> {
  private items: T[] = [];
  alloc(v: T): number { this.items.push(v); return this.items.length - 1; }
  get(i: number): T { return this.items[i]; }
  get size(): number { return this.items.length; }
}
```

TS 版的真实收益只有两项：

1. **引用从对象变成数字** → 可以进 `Uint32Array`、可以序列化、可以跨线程传递（`transfer` 不会拖整个堆）；
2. **可以用品牌类型**（branded type）拿到 Rust newtype 那样的编译期隔离。

拿不到的是：没有对象头省不掉、`T[]` 仍是对象数组、每个元素仍被 GC 追踪、没有「整块释放」。

### 6.5 对比

| 维度 | Rust | TypeScript |
|---|---|---|
| 引用形态 | `Idx<T>`（4 B，类型安全） | `number` + 品牌类型（4 B，编译期安全） |
| 分配 | 单次 `Vec` 扩容，**摊还 O(1)**，无逐对象分配 | 每个元素仍是一次堆分配 |
| 对象头 | 无（字段即列） | 12–24 B，不可消除 |
| 属性存储 | 由列布局决定，无「形状」概念 | 构造函数内联可避免 `PropertyArray`，但对象头仍在 |
| 释放 | drop 整个 arena，O(1) | 交给 GC，不可控 |
| 可序列化 | 天然（`Vec<T>` 即内存镜像） | 需要手动编码 |
| 可行性 | ★★★★★ | ★★★☆☆（+ [§6.2](#62-对象表示层隐藏类与属性溢出ts-侧能挤的第一层水分) 这一层可先拿） |

---

## 7. S2 数组的结构化（SoA）

### 7.1 症状

```ts
// AoS：一条语句的所有字段挨着放，但遍历时只用到 kind
class ArkAssignStmt extends Stmt {
  protected text?: string;            // 7 个继承字段
  protected originalText?: string;
  protected sourceCode?: string;
  protected originFullPosition?: FullPosition;
  protected cfg!: Cfg;
  protected operandPositionsPacked?: number[];
  metadata?: ArkMetadata;
  private leftOp: Value;
  private rightOp: Value;
}
```

统计「所有语句的 kind 分布」时，每读 1 B 要跳过整条记录；统计「所有 def」时又要把 kind 拖进 cache。**访问模式是成批按字段的，布局却是按对象的。**

### 7.2 Rust 实现

```rust
#[repr(u8)]
pub enum StmtKind { Assign = 0, Invoke, If, Return, ReturnVoid, Throw, AliasTypeDefine }

pub struct StmtArena {
    kind:  Vec<StmtKind>,   // 1 B
    def:   Vec<u32>,        // 4 B，NONE = u32::MAX
    use0:  Vec<u32>,        // 4 B
    use1:  Vec<u32>,        // 4 B（仅 If/Assign）
    aux:   Vec<u32>,        // 4 B：变体载荷 → side table
    flags: Vec<u8>,         // 1 B：位标记
    pos:   Vec<u32>,        // 4 B：packed (line << 12 | col)
    block: Vec<u32>,        // 4 B：取代 Cfg.stmtToBlock 的 Map
}
// 26 B/条，且各列内部无 per-element 对齐填充
```

**为什么不是 `enum Stmt`？** Rust 的 `enum` 数组按**最大变体**对齐，`Invoke { args: Vec<...> }` 会把每条语句撑到 32–40 B，且 `Vec` 又是独立堆分配。正确做法是 **enum-of-tables**：`kind` 一列 + 变体载荷进 side table（`aux` 存下标）。

```rust
struct InvokeRecord { callee: SigId, args: Range<u32>, recv: u32, is_ptr: bool }
// stmts.aux[i] 指向 invokes[j]
```

安全性不丢：`match kind[s]` 仍是穷尽检查，只是从「对象多态」变成「kind 分派 + 表访问」。

### 7.3 TypeScript 实现

TS 版必须用 `TypedArray`，且要自己写增长逻辑：

```ts
export class U32Col {
  buf = new Uint32Array(1024);
  len = 0;
  push(v: number): void {
    if (this.len === this.buf.length) this.grow();
    this.buf[this.len++] = v >>> 0;
  }
  private grow(): void {
    const next = new Uint32Array(this.buf.length * 2);
    next.set(this.buf);
    this.buf = next;
  }
  /** TypedArray 自带精确字节数——这是 TS 侧唯一的「精确核算」优势 */
  get byteLength(): number { return this.buf.byteLength; }
}

/** 同样形状的 1 字节列（枚举/位标记） */
export class U8Col {
  buf = new Uint8Array(1024);
  len = 0;
  push(v: number): void {
    if (this.len === this.buf.length) {
      const next = new Uint8Array(this.buf.length * 2);
      next.set(this.buf);
      this.buf = next;
    }
    this.buf[this.len++] = v;
  }
  get byteLength(): number { return this.buf.byteLength; }
}

const NONE = 0xFFFF_FFFF;   // 4 B 哨兵，替代 Option<number>

export class StmtArena {
  kind  = new U8Col();     // 枚举值以 number 存
  def   = new U32Col();
  use0  = new U32Col();
  use1  = new U32Col();
  block = new U32Col();

  /** 各列同步增长：下标即句柄 */
  push(kind: number, def: number, use0: number, block: number): StmtId {
    const idx = this.def.len;
    this.kind.push(kind);
    this.def.push(def);
    this.use0.push(use0);
    this.use1.push(NONE);
    this.block.push(block);
    return idx as StmtId;
  }

  get byteLength(): number {
    return this.kind.byteLength + this.def.byteLength +
           this.use0.byteLength + this.use1.byteLength + this.block.byteLength;
  }
}
```

本仓库已有这类实践的雏形：`src/utils/IntMap.ts` 用 `Int32Array` 做静态链表，注释写着 *"avoid JS object overhead"*；`src/core/common/TypeCanonicalizer.ts` 用 `Int32Array` 做引用计数。**这说明作者已经被对象开销逼到手写 SoA——Rust 只是让它成为默认且类型安全。**

TS 版拿不到的：`Uint8Array` 读出来的枚举值仍是 `number`（无编译期穷尽检查）；列的增删要手工同步；越界写是静默的（Rust 是 panic）。

### 7.4 容量维度：slack、空容器与 TypedArray 的真实成本

与「列怎么排」无关，但同属 S2 的三件容量问题（对应 [§4.8](#48-汇总五个隐形倍率) 的 1 号与 3 号倍率）：

| 问题 | 机制 | 典型浪费 |
|---|---|---|
| 增长 slack | `push` 扩容 1.5×+16；`splice` 留洞 | 25%–50% |
| 空容器 | 每个对象各自 `[]`（24–32 B/个） | 每个空数组一份 |
| TypedArray 过用 | `JSTypedArray` + `ArrayBuffer` + 后备存储三件套 | 小列上比普通数组更贵 |

**① 分期收口**：构建期允许 slack（增长快），封存后一次性换成精确容量。

```ts
const used: number[] = [];
// ... 构建期正常 push，允许冗余
// 封存期：精确容量副本；旧的冗余 elements 等 GC
this.usedStmts = used.length > 0 ? used.slice() : EMPTY_STMTS;
```

要点：

- 只在**写完之后做一次**；构建期反复 `slice()` 是 O(n²)；
- 峰值会短暂多一份数组 → 分批做，或放在内存低峰（本仓库放在 `ArkMethod` 构建结束时）；
- 空数组不要 `slice()`，直接指向共享冻结单例。

**② 空容器惰性化 + 共享单例**

```ts
// before：每个 block 两个空数组
private predecessorBlocks: BasicBlock[] = [];
// after：懒分配 + 共享冻结空数组
private predecessorBlocks?: BasicBlock[];
getPredecessors(): BasicBlock[] { return this.predecessorBlocks ?? EMPTY_BLOCKS; }
addPredecessorBlock(b: BasicBlock): void { (this.predecessorBlocks ??= []).push(b); }
```

`EMPTY_BLOCKS` 必须 `Object.freeze`——否则一处误写会污染所有对象（本仓库的 `EMPTY_STMTS`/`EMPTY_VALUES` 也是这么做的）。

**③ TypedArray 只在「大列 + 长度稳定」时赢**（见 [§4.3](#43-容量冗余slack与-typedarray-的真实成本)）。PR #1115 里有一个直接反例：`ArkClass`/`ArkFile`/`ArkNamespace` 的 SigID 列表从 `Int32Array` **改回** `number[]`——这些列表通常只有 0–3 个元素，三件套开销远大于收益。

**工程证据**（PR [#1115](https://gitcode.com/openharmony-sig/arkanalyzer/pull/1115)，44 文件 / +608 −337）

| commit | 做的事 |
|---|---|
| `d81cc98b` | 引入 `compactOccupiedMemory`：`Local._usedStmts`、`GlobalRef._usedStmts`、`Stmt.operandPositionsPacked`、`Trap` 块列表、`BasicBlock`/`Cfg` 精确容量收口 |
| `1b1300f3` | 扩大覆盖面（更多模型） |
| `5eaa3213` | `Int32Array` → `number[]`（小列表反例） |
| `93e555dd` | 空容器惰性化 + `EMPTY_BLOCKS`/`EMPTY_STMTS`/`EMPTY_VALUES` 共享 |
| `6d23078b` | 把所有 compact 收敛到 builder（`ArkMethod` 构建结束时统一触发） |

调用链：`ArkMethod.compactOccupiedMemory() → ArkBody → Cfg → BasicBlock → Local/GlobalRef/Trap/Stmt`，共 32 处。

**Rust 对照**：Rust **也不是自动没有 slack**——`Vec` 的 `capacity` 同样大于 `len`。

```rust
let mut v = Vec::new();
for i in 0..100 { v.push(i); }   // 翻倍策略：capacity 128，len 100
v.shrink_to_fit();                // 或 with_capacity(100) / into_boxed_slice()
```

三条对应做法：

1. 已知规模用 `Vec::with_capacity(n)`；
2. seal 后 `shrink_to_fit()`，或 `into_boxed_slice()`（`Box<[T]>` 无 capacity 字段，16 B 而非 24 B）；
3. `Vec<Vec<T>>` 的每一行也有 slack → 压平成 CSR 时天然消除（[§8](#8-s3-变长邻接的-csr-布局)）。

这条对**内存账本**尤其重要：S6 的 `mem_bytes()` 若按 `capacity` 计会把 slack 算进去，按 `len` 计则会低估。**要么统一收口后再记账，要么明确按 capacity 记账。**

### 7.5 对比

| 维度 | Rust | TypeScript |
|---|---|---|
| 单条语句字节 | ~26 B | `Uint8Array` + 4 列 × 4 B ≈ 17 B（**比 Rust 还小**） |
| 但配套结构 | 同样数组化 | 局部变量、类型、签名仍是对象 |
| 类型安全 | `enum` 穷尽检查 | `number`，靠约定 |
| 越界 | panic / `get_unchecked` 显式 | 静默：`arr[i] = v` 越界变属性 |
| 精确核算 | `capacity * size_of::<T>()` | `TypedArray.byteLength`（同样精确） |
| 容量收口 | `shrink_to_fit` / `Box<[T]>` | `slice()` 换成精确容量副本 |
| 空容器 | `&[]` 常量，零分配 | 共享冻结单例 + `??=` 懒分配 |
| 可行性 | ★★★★★ | ★★★★☆（含 [§7.4](#74-容量维度slack空容器与-typedarray-的真实成本) 这层可先拿） |

> **重要**：SoA 在 TS 里对 `TypedArray` 部分甚至更省（没有 Rust 的枚举 tag 对齐），但**对象部分（Local/Type/Signature/Metadata）无法数组化**，而这些才是大头。

---

## 8. S3 变长邻接的 CSR 布局

### 8.1 症状

```ts
// 每个节点一个数组：24 B 的 Array 头 + 一次独立堆分配 + 一次指针跳转
class ArkNormalBinopExpr extends AbstractBinopExpr {
  protected op1: Value;
  protected op2: Value;
}
class ArkPhiExpr extends AbstractExpr {
  private args: Value[];      // 变长
}
```

表达式树、CFG 边、类型成员、签名参数——**全是「每个节点有不同数量的邻居」**。TS 的默认答案是 `Value[]`/`Set<BasicBlock>`，代价是每个节点一次分配。

### 8.2 CSR 是什么

```
3 个父节点，孩子分别是 [b,c] / [d] / [] / [e]

nodes   = [ b, c, d, e ]        ← 所有邻接项首尾相接
offsets = [ 0, 2, 3, 3, 4 ]     ← 长度 = n + 1

父 0 的孩子 = nodes[offsets[0]..offsets[1]] = [b, c]
父 1 的孩子 = nodes[offsets[1]..offsets[2]] = [d]
父 2 的孩子 = nodes[offsets[2]..offsets[3]] = []
父 3 的孩子 = nodes[offsets[3]..offsets[4]] = [e]
```

### 8.3 Rust 实现

```rust
pub struct Csr {
    starts: Vec<u32>,   // n + 1
    nodes:  Vec<u32>,   // 边/子节点总数
}

impl Csr {
    pub fn children(&self, i: u32) -> &[u32] {
        let (a, b) = (self.starts[i as usize] as usize, self.starts[i as usize + 1] as usize);
        &self.nodes[a..b]
    }
}

pub struct ValueArena {
    kind:  Vec<ValueKind>,   // 1 B
    tag:   Vec<u16>,         // 2 B：ExprKind / 操作符
    ty:    Vec<u32>,         // 4 B：TypeId
    child: Csr,              // 子节点区间
    extra: Vec<u32>,         // 4 B：签名/字段等载荷
}
```

**三个必须守住的约束**：

1. **前序 DFS 写入**：`nodes` 的顺序必须与构建遍历一致，否则 `children()` 返回的区间不再连续；
2. **CSR 只读**：加边要重建，所以构建期用 `Vec<Vec<u32>>`，封存时一次性压平（见 [§10](#10-s5-两段式-canonical-表)）；
3. **`starts` 单调不减**：空节点的区间是 `start..start`，这是合法的。

### 8.4 TypeScript 实现

```ts
export class Csr {
  constructor(readonly starts: Uint32Array, readonly nodes: Uint32Array) {}
  children(i: number): Uint32Array {
    return this.nodes.subarray(this.starts[i], this.starts[i + 1]);  // 零拷贝视图
  }
  static build(children: number[][]): Csr {
    let total = 0;
    for (const c of children) total += c.length;
    const starts = new Uint32Array(children.length + 1);
    const nodes = new Uint32Array(total);
    let k = 0;
    for (let i = 0; i < children.length; i++) {
      starts[i] = k;
      for (const v of children[i]) nodes[k++] = v;
    }
    starts[children.length] = k;
    return new Csr(starts, nodes);
  }
}
```

TS 的 `subarray` 是**零拷贝视图**（不分配），这点和 Rust 的 slice 等价。但注意：**`subarray` 会保活底层 `ArrayBuffer`**，如果只留一个小视图，整个大 buffer 无法回收——这是 TS 特有的内存坑。

### 8.5 对比

| 维度 | Rust | TypeScript |
|---|---|---|
| 随机访问 | O(1)，一次切片 | O(1)，一次 `subarray`（有新对象分配） |
| 内存 | `n + k` 个 `u32` | 同（`Uint32Array`） |
| 增删边 | 不支持（重建） | 不支持（重建） |
| 生命周期 | 借用检查器保证不越界 | `subarray` 保活整个 buffer，需手动 `slice()` |
| 可行性 | ★★★★★ | ★★★★☆ |

---

## 9. S4 字符串驻留与压缩

### 9.1 症状

```ts
class ArkBody {
  private locals: Map<string, Local>;                    // 每个 body 一张 string → Local 表
  private aliasTypeMap?: Map<string, [number, ArkAliasTypeDefineStmt]>;
}
class Stmt {
  protected text?: string;          // 三份源码文本，绝大多数只在 debug 用
  protected originalText?: string;
  protected sourceCode?: string;
}
```

TS 里一个 10 字符的名字约占 24–48 B（含对象头），且**每次出现都是一份新对象**。按源码词频的经验分布，前 100 个标识符覆盖 40–60% 的出现次数——重复率极高。

### 9.2 四层手段

| 层 | 手段 | 省什么 | 代价 |
|---|---|---|---|
| L0 | 驻留（interning） | 重复出现的名字 | 一次哈希查表 |
| L1 | 布局压缩 | 每条字符串的元数据 | 自定义读取代码 |
| L2 | 前缀共享（front coding） | 名字族的前缀 | 只能顺序/二分查找 |
| L3 | 块压缩（zstd） | 字符本身 | 随机访问要解压 |
| L4 | 不存（回读源文件） | 全部 | 一次文件 IO |

### 9.3 Rust 实现

```rust
pub struct Symbol(NonZeroU32);   // 4 B

pub struct StringPool {
    buf:    Vec<u8>,       // 所有唯一串首尾相接
    starts: Vec<u32>,      // n + 1
    hashes: Vec<u32>,      // 缓存 hash，先比 hash 再 memcmp
    index:  std::collections::HashMap<u64, smallvec::SmallVec<[Symbol; 1]>>,
}

impl StringPool {
    pub fn intern(&mut self, s: &str) -> Symbol {
        let h = fxhash64(s.as_bytes());
        if let Some(bucket) = self.index.get(&h) {
            for &sym in bucket {
                if self.get(sym).as_bytes() == s.as_bytes() { return sym; }   // 碰撞终审
            }
        }
        let sym = Symbol(NonZeroU32::new(self.starts.len() as u32).unwrap());
        self.buf.extend_from_slice(s.as_bytes());
        self.starts.push(self.buf.len() as u32);
        self.hashes.push(h as u32);
        self.index.entry(h).or_default().push(sym);
        sym
    }
    pub fn get(&self, s: Symbol) -> &str {
        let i = s.0.get() as usize - 1;
        std::str::from_utf8(&self.buf[self.starts[i] as usize..self.starts[i + 1] as usize]).unwrap()
    }
}
```

**长文本**（`text` / `originalText` / `sourceCode` / docstring）走独立的 `TextPool`，默认**不驻留**，只存 `(FileId, byte_span)`；需要时回读源文件。这是成本最低、收益最大的一条，也最容易被忽略。

### 9.4 TypeScript 实现

```ts
export class SymbolTable {
  private byName = new Map<string, number>();
  private names: string[] = [];

  intern(s: string): number {
    const hit = this.byName.get(s);
    if (hit !== undefined) return hit;
    const id = this.names.length;
    this.names.push(s);
    this.byName.set(s, id);
    return id;
  }
  get(id: number): string { return this.names[id]; }
}
```

TS 版能做到什么、做不到什么：

- ✅ 去重成立：`Map` 以**值**为键，重复串只保留一个实例；
- ✅ 布局压缩可以仿：把唯一串拼成一个大 `string`，用 `substring` 取切片。V8 会为切片生成 **SlicedString**（约 20 B，不复制字符），但**保活父串**；
- ❌ 拿不到「4 B 句柄」：`number` 数组是 `Float64Array`/普通数组，用 `Int32Array` 才能压到 4 B；
- ❌ `Map<string, number>` 每条 entry 约 40–56 B，去重收益被表开销吃掉一部分（唯一串 < 10 万时可接受）；
- ❌ 前缀共享和 zstd 都要自己做，且无法零拷贝映射。

```ts
/** 封存期：排序归并去重，替代 Map（确定性 + 内存可控） */
function sealSymbols(shards: string[][]): { names: string[]; remap: Int32Array[] } {
  const flat: { s: string; shard: number; idx: number }[] = [];
  shards.forEach((list, shard) => list.forEach((s, idx) => flat.push({ s, shard, idx })));
  flat.sort((a, b) => (a.s < b.s ? -1 : a.s > b.s ? 1 : 0));   // 确定性排序
  // ...相邻比较去重，生成 names 与每 shard 的 remap
  return { names: [], remap: [] };
}
```

### 9.5 对比

| 维度 | Rust | TypeScript |
|---|---|---|
| 句柄 | `Symbol` 4 B | `number` 4 B（需 `Int32Array` 才真的 4 B） |
| 池 | 连续 `Vec<u8>`，可 mmap、可 zstd | 大 `string` + `SlicedString`，保活父串 |
| 去重表开销 | `hashbrown`，~8–12 B/条 | `Map`，~40–56 B/条 |
| 长文本 | 可换出 / 可压缩 / 可回读 | 只能靠 WeakRef 或手动置空 |
| 可行性 | ★★★★★ | ★★★☆☆ |

---

## 10. S5 两段式 Canonical 表

> 本节是全文最复杂、也最容易做错的一节。**「两段」有两层含义**：语义层是 **formal 段 / temp 段**（ID 空间），工程层是 **构建段 / 封存段**（生命周期）。两者必须同时成立。

### 10.1 症状

「canonical 表」把**值语义**变成**整数身份**：结构相同的类型必须同一个 ID。这有三个互相冲突的需求：

1. **热路径要 O(1)**：`isAssignable`、RTA 的 `instanceof`、PAG 建边，都在比类型；
2. **过渡对象不能污染正式空间**：推导期会造出海量 `unclear` 占位类型（`UnclearReferenceType`、未定泛型），推导结束就该消失；
3. **并行/增量要能合并**：多文件、多线程各自去重，最后合成稳定全局 ID。

### 10.2 现有实现（ArkAnalyzer / TypeScript）

不是两张表，而是**一张逻辑表 + 两个 ID 段 + 两个底层表**：

```ts
formalInner: Canonicalizer<T>   // 正式段
tempInner:   Canonicalizer<T>   // 临时段
```

| 条件 | 结果 ID | 说明 |
|---|---|---|
| `type.isUnclear()` | `0x40000000 + idx`（idx ≥ 1） | `TEMP_TYPE_BASE = 2^30`，bit30 作标志位 |
| 否则 | `formalIdx + 1` ∈ [1, 2³⁰) | 正式类型 |
| DEFAULT | `0` | 固定为 `UnknownType` 的别名 |

反查只要一次比较：

```ts
get(typeID: number) {
  if (typeID === 0) return this.tempInner.get(0);
  if (typeID < TEMP_TYPE_BASE) return this.formalInner.get(typeID - 1);
  return this.tempInner.get(typeID - TEMP_TYPE_BASE);
}
```

**temp 段可回收，formal 段永不回收**：

```
resetUseCounts()  → 全场景扫描，回填每个 TypeID 的实际使用计数
sweepTemp()       → 删除 count == 0 的 temp 行
removeAt(idx)     → 留洞，ID 不复用
get(removedID)    → undefined → 调用方降级到 UnknownType
```

这里暴露了整件事最关键的信号：**为了回收临时行，必须「扫描回填使用计数」**。因为 JS 没有所有权，没人知道「这个 temp 类型还有没有人引用」，只能把整个场景走一遍。这就是 `CanonicalizerValidator` 那 1,385 行存在的原因——反复证明两段表没串、洞没复用、DEFAULT 锚定还在。

### 10.3 Rust 实现：把「段」升级为「阶段」

语义不变（formal/temp 两段仍在），但**生命周期从运行时约定变成编译期事实**。

**阶段 A：构建期（并行、私有）**

```rust
pub struct TempInterner {
    rows:  Vec<TempRow>,                                   // TempId = 本单元内下标
    index: hashbrown::HashMap<u64, SmallVec<[TempId; 1]>>, // 结构 hash → 候选
}
pub struct TempRow {
    kind: TypeKind,        // 1 B
    a: u32, b: u32,        // 载荷（ClassId / 字面量位）
    kids: Range<u32>,      // 指向本单元共享的 kids 缓冲
    hash: u64,             // 自底向上：mix(kind, 子 hash, 载荷)
}
```

**环是唯一的硬问题**。ArkTS 里 `type A = { next: A }`、`class C { f: C }` 很常见。解法是**声明锚点**，而不是结构 hash：

```rust
enum TypeKind {
    Class(ClassId),       // ClassId 在建表前就已稳定
    Alias(DeclSiteId),    // 声明点（文件 + 字节偏移）
    Unclear(Symbol),      // 未定名，按名字锚定
    Union, Array, Tuple, Function,  // 匿名结构类型——语法上不可能成环
}
```

递归类型总挂在某个声明上，用声明 ID 做身份，绕开环；只有匿名结构类型需要结构 hash，而它们必然是 DAG。**因此阶段 A 永远只需要后序哈希，不需要占位/union-find**。

**阶段 B：封存期（合并 + 确定性编号）**

```rust
pub fn seal(temps: Vec<TempInterner>) -> TypeTable {
    // 1) 汇总 (hash, unit, temp_id)，按 hash 排序 → 相同 hash 相邻
    // 2) memcmp 终审 → 等价类
    // 3) 按深度分层：第 0 层是叶子，第 k 层只依赖 < k 层
    // 4) 层内按 (kind, 子全局 ID 序列, 载荷) 排序 → 依次编号（与线程调度解耦）
    TypeTable::new(/* ... */)
}
```

**类型状态（type-state）：Rust 相对 TS 最大的一处结构性收益**

```rust
pub struct SceneBuilder { temps: Vec<TempInterner>, /* ... */ }
pub struct SealedScene  { types: TypeTable, sigs: SigTable, /* ... */ }

impl SceneBuilder {
    pub fn seal(self) -> SealedScene { /* 消费 self */ }
}
```

`TempTypeId` 与 `TypeId` 是两个不同 newtype，`SealedScene` 里根本不存在 `TempInterner`——**混用编译不过**。

| | TS 现状 | Rust 方案 |
|---|---|---|
| 防 temp ID 泄漏 | 运行时校验器（1,385 行） | 类型系统 |
| 回收 temp 行 | 全场景扫描回填 + sweep | `drop(Vec<TempInterner>)` |
| ID 留洞 | `removeAt` 留洞，`get` 返回 `undefined` | 洞不存在，ID 连续 |
| 两段混用 | 手写 `id < TEMP_TYPE_BASE` | 两个 newtype，编译失败 |

**代价**：阶段 B 是一次 O(n log n) 全局重排，且 temp 与全局表短暂共存，峰值 = 二者之和。缓解：按文件批量 seal，每文件合并后立刻 drop。

### 10.4 TypeScript 实现

TS 版**不需要重新设计**——仓库里已经实现了。要做的只有三件加固：

```ts
// 1) 用品牌类型区分两段，替代手写 `id < TEMP_TYPE_BASE`
export type TypeId      = number & { readonly [TypeIdBrand]: true };
export type TempTypeId  = number & { readonly [TempIdBrand]: true };

// 2) 封存期改成排序归并，而不是依赖运行期 HashMap 顺序
// 3) 把「封存后只读」做成构造函数置位 + 编译期只读接口
export interface SealedScene {
  readonly types: ReadonlyTypeTable;   // 无 add/intern 方法
}
```

TS 拿不到的：

- ❌ 编译期禁止「封存后调用 intern」——只能用 `Readonly` 类型 + 运行时断言；
- ❌ 自动回收 temp 行——仍需要 `resetUseCounts()` + 全场景扫描（O(n) 额外遍历）；
- ❌ 并行构建时的合并确定性——`Map` 迭代顺序不稳定，必须排序。

### 10.5 对比

| 维度 | Rust | TypeScript |
|---|---|---|
| 回收 temp | 所有权自动，零额外遍历 | 全场景扫描 + sweep（额外 O(n)） |
| 防混用 | 编译期 | 品牌类型（编译期）+ 运行时校验 |
| 确定性编号 | 排序后编号，天然确定 | 需显式排序，易漏 |
| 校验代码量 | 基本为 0（debug 断言） | ~1,400 行 |
| 可行性 | ★★★★★ | ★★★★☆（已有实现） |

---

## 11. S6 精确内存核算与分代驱逐

### 11.1 症状

```
memoryLimitMB (RSS 限额)
      × 0.85  ← RSS_TO_HEAPUSED_RATIO，实测校准（heapUsed/RSS 的 P50 = 0.911）
      = heapUsed 限额
超限 → releaseArkAnalyzerScene()  → 整个 Scene 丢掉 → 精度下降
```

**因为 V8 不告诉你一个对象多大，只能拿 RSS 反推**，然后做「全丢」这种粗粒度决策。这是 `MemoryMonitor` 里那段注释的真实含义。

### 11.2 Rust 实现

```rust
impl StmtArena { pub fn mem_bytes(&self) -> usize { self.kind.capacity() * 1 + self.def.capacity() * 4 + /* ... */ } }
impl BodyIr    { pub fn mem_bytes(&self) -> usize { self.stmts.mem_bytes() + self.values.mem_bytes() + self.cfg.mem_bytes() } }

/// 分代：不同代有不同的可回收性
pub enum Tier { Gen0Decl, Gen1Body, Gen2Analysis }

pub struct MemoryPolicy {
    budget: usize,          // 硬预算，字节
    used:   usize,
    lru:    LruList<BodyId>,
}
```

| 代 | 内容 | 策略 |
|---|---|---|
| Gen0 | 声明 / 签名 / 类型 / 字符串 | 常驻（约 10–15%） |
| Gen1 | 方法体 IR（Stmt/Value/CFG） | LRU + 大小加权，可 `drop`，可 mmap 换出 |
| Gen2 | PAG / RTA / 指针分析中间结果 | 可整体丢弃、按需重建 |

换出用 `rkyv` 或 FlatBuffers 落盘，回读零拷贝。**RSS 从「猜测」变成「硬预算」**：SceneBoard 那种 8.5 GB 场景可以在 2.5 GB 内跑完，而不是靠「全串行换内存」。

### 11.3 TypeScript 实现

TS 能做**部分**精确核算，因为 `TypedArray` 的 `byteLength` 是精确的：

```ts
export class MemoryLedger {
  private bytes = 0;
  add(n: number) { this.bytes += n; }
  get total(): number { return this.bytes; }
  /** 对象部分只能用堆快照估算——这是 TS 的天花板 */
  estimateObjectHeap(): number {
    return process.memoryUsage().heapUsed;   // 粒度粗、含 GC 未回收垃圾
  }
}
```

于是 TS 版只能是「**TypedArray 精确 + 对象估算**」的混合账本：

- ✅ SoA 部分（stmt/value/edge）可精确到字节；
- ⚠️ 对象部分（Local/Type/Signature/Metadata）只能靠堆快照差值，或维护**手工大小常量**（易漂移）；
- ❌ 无法「整块释放」——`drop` 在 JS 里不存在，只能置 `null` 等 GC；
- ❌ 无法 mmap 换出——只能序列化到文件再重建，重建成本高一个量级。

### 11.4 对比

| 维度 | Rust | TypeScript |
|---|---|---|
| 单节点字节 | `size_of` 精确 | TypedArray 精确；对象不可知 |
| 释放粒度 | arena（方法体） | 全场景（GC 决定） |
| 换出 | mmap / 序列化，零拷贝 | 序列化 + 重建，昂贵 |
| 预算执行 | 硬约束 | 软建议（超了只能全丢） |
| 可行性 | ★★★★★ | ★★☆☆☆ |

---

## 12. S7 并行构建与确定性编号

### 12.1 症状

现状：Scene 构建**同步单线程**，没有 `worker_threads`；宿主（HomeGraph）必须挂 liveness watchdog 防止事件循环被卡死。多进程方案各自复制堆，所以：

| 策略 | 墙钟 | 峰值 |
|---|---|---|
| 默认并行 | 433 s | 8.5 GB |
| 全串行 | 458 s | 3.8 GB |

**并行只换来内存叠加，没换来时间**——这是对象图的必然结果：对象不能跨线程共享，只能复制。

### 12.2 Rust 实现

```
阶段 A（并行，无共享）  file × rayon → FileIr（每线程本地 interner + temp 表）
阶段 B（合并，分桶并行） 局部 Symbol/Type/Sig → 全局 ID（renumber）
阶段 C（分析，只读）    &SealedScene + rayon，结果写本地 Vec 再 reduce
```

```rust
let files: Vec<FileIr> = paths.par_iter()
    .map(|p| build_file(p))          // 每个线程独占自己的 arena
    .collect();
let scene = SceneBuilder::new(files).seal();   // 串行/分桶并行合并
let rta = rta(&scene);                           // 只读，rayon 并行
```

**确定性编号**是这里最容易踩的坑：并行 interning 的顺序取决于调度，如果直接分配 ID，同一份源码跑两次会得到不同的 ArkIR 文本。解法：

```
ID 分配顺序 = 按 (FileId, 声明路径) 排序，或按内容 hash 排序
即：ID 顺序必须与线程调度解耦
```

### 12.3 TypeScript 实现

TS 只有一条路：**`worker_threads` + 可转移的 `ArrayBuffer`**（transfer 是零拷贝的所有权移交）。

```ts
// 子线程：构建本文件的 SoA，然后把底层 buffer 转移出去
const { starts, nodes } = buildCsr(local);
parentPort!.postMessage({ starts: starts.buffer, nodes: nodes.buffer },
                        [starts.buffer, nodes.buffer]);   // 零拷贝转移
```

TS 版的限制（决定了它只能拿 50%）：

- ✅ 数值数组可以零拷贝转移，甚至用 `SharedArrayBuffer` + `Atomics` 做共享；
- ❌ **对象不能共享**，只能 `structuredClone`（深拷贝）或序列化；
- ❌ 合并阶段必须在主线程串行完成（或再写一套 SAB 布局的合并器）；
- ❌ 每个 worker 仍是独立 V8 堆，**empty heap 本身就有 30–60 MB 固定开销**，8 个 worker 就是几百 MB。

### 12.4 对比

| 维度 | Rust | TypeScript |
|---|---|---|
| 共享 | `&T` 只读共享，零成本 | 仅 `SharedArrayBuffer`（原始字节） |
| 并行粒度 | 线程（OS），栈小 | worker（独立 V8 堆，固定开销大） |
| 确定性 | 排序后编号 | 排序后编号（同样要做） |
| 同步阻塞 | 无事件循环概念 | 同步构建会卡死宿主 |
| 可行性 | ★★★★★ | ★★★☆☆ |

---

## 13. S8 边界批量化

### 13.1 症状

优化再好，如果上层仍逐节点访问，FFI 往返会吃掉全部收益：

```ts
for (const cls of scene.getClasses()) {          // 1 次穿越
  for (const m of cls.getMethods()) {           // N 次穿越
    for (const stmt of m.getCfg().getStmts()) { // M 次穿越
      stmt.getDef();                            // N×M 次穿越
    }
  }
}
```

### 13.2 原则

**边界只传批量化结果，不传节点。** 三种形态，按场景选：

| 形态 | 适用 | 说明 |
|---|---|---|
| 批量查询 | 调用者要「一批关系」 | `find_callers(&[SigId]) -> Vec<SiteId>` |
| 扁平快照 | 调用者要遍历 | FlatBuffers 切片，零拷贝解析 |
| 惰性代理 | 调用者坚持对象 API | 首次访问返回 ID，后续按 ID 短路 |

**反例**：不要用 `napi` 逐节点回调（每个节点一次 JS↔Native 穿越，约 100 ns 级，百万节点就是 0.1 s 起，且 GC 压力叠加）。

### 13.3 两语言实现

```rust
// Rust 侧：不导出对象，只导出「表 + 视图」
#[no_mangle]
pub extern "C" fn aa_query_callers(scene: *const Scene, sig: u32, out: *mut u32, cap: u32) -> u32;
```

```ts
// TS 侧：只暴露查询接口，不暴露 Scene 对象图
export interface ArkAnalyzerNative {
  findCallers(sig: number): Int32Array;
  getBodySnapshot(bodyId: number): { starts: Uint32Array; nodes: Uint32Array };  // 零拷贝视图
}
```

### 13.4 对比

| 维度 | Rust | TypeScript |
|---|---|---|
| 进程内调用 | 直接函数调用 | 需 `napi`/WASM，每次穿越有成本 |
| 跨语言数据 | `#[repr(C)]` + FlatBuffers | 只有 `ArrayBuffer` 可零拷贝 |
| 对象语义 | 可选（可完全不导出） | 现状是**必须**导出（消费者依赖） |

---

## 14. 组合预算与验收

### 14.1 目标（基于 [§3](#3-基线问题有多严重) 基线，标注为**目标**而非承诺）

| 指标 | 现状 | Rust 目标 | TS 目标 |
|---|---|---|---|
| photos RSS 峰值 | 2,115 MB | ≤ 700 MB | ≤ 1,300 MB |
| photos 构建+推导 | 8,845 ms | ≤ 2,500 ms | ≤ 5,500 ms |
| GC 停顿 | 820 ms / 192 次 | 0 | 300 ms |
| SceneBoard | 433 s / 8.5 GB | ≤ 120 s / ≤ 2.5 GB | ≤ 300 s / ≤ 5 GB |
| 1066 文件仓 | 13.2 s | ≤ 5 s | ≤ 9 s |
| ArkIR 文本 | — | 逐字节一致 | 逐字节一致 |
| 单文件增量 | 全量 | ≤ 200 ms | ≤ 800 ms |

### 14.2 两种语言的天花板

| 能力 | Rust | TypeScript | 差距根源 |
|---|---|---|---|
| 无对象头 | ✅ | ❌ | V8 对象必须有 map 指针 |
| 无 GC | ✅ | ❌ | 语言运行时 |
| 整块释放 | ✅ | ❌ | 无析构 |
| 可共享不可变内存 | ✅ `&T` | ⚠️ 仅 SAB | 对象不能跨 worker |
| 编译期类型状态 | ✅ | ⚠️ 品牌类型（可 `as any` 绕过） | 无名义类型系统 |
| 零成本泛型 | ✅ | ⚠️ 单态化由 JIT 决定 | 运行时 |
| 精确字节核算 | ✅ | ⚠️ 仅 TypedArray | 对象尺寸不可知 |
| 样板代码量 | 中 | 高（手写增长/越界检查） | — |
| 调试难度 | 中（`unsafe` 边界） | 低 | — |
| 生态/贡献者 | 少 | **多**（ArkTS 社区） | 人力 |

### 14.3 验收方法

1. **精度门禁**：`arkanalyzer ir` 文本输出与 TS 版**逐字节 diff**（现有 CLI 可直接用）；
2. **内存门禁**：复用 `tests/samples/perf` 的 `round_worker.ts`，采集 RSS 峰值 / GC 停顿 / 分配次数；
3. **确定性门禁**：同一输入、不同并发度（1/4/16 线程）各跑 3 次，输出必须完全一致；
4. **回归门禁**：`CanonicalizerValidator` 的全部不变量，在 Rust 里降级为 debug 断言，CI 里开 `debug_assertions` 跑。

---

## 15. 实施顺序

| 阶段 | 内容 | 周期 | 验收 | 回退 |
|---|---|---|---|---|
| **P0** | 打点：parse / IR / infer / RTA 四段占比 + 分配火焰图 | 1 周 | 有基线数字 | — |
| **P1** | S1+S2+S4（句柄 / SoA / 字符串） | 6–8 周 | RSS −50% | 保留旧实现，feature flag |
| **P2** | S3+S6（CSR / 核算驱逐） | 4–6 周 | 大仓 4 GB 内 | 同上 |
| **P3** | S5+S7（canonical / 并行） | 6–8 周 | SceneBoard ≤ 120 s | 单线程模式兜底 |
| **P4** | S8 + 增量 query + 常驻 daemon | 4–6 周 | 增量 ≤ 200 ms | — |

留 30% 缓冲。**P1 结束若 RSS 没降到 2x，立即回炉重做 profiling**——说明主因判断错了（可能是字符串不是大头，或对象数没想象的多）。

---

## 16. 反模式清单

| # | 反模式 | 为什么错 | 正确做法 |
|---|---|---|---|
| 1 | `Rc<RefCell<Node>>` 建图 | 借用检查器地狱，且等于把 JS 对象图原样搬来，cache locality 一点没赚 | arena + 句柄 |
| 2 | `enum Stmt` 做大 enum 数组 | 按最大变体对齐，padding 吃掉一半收益 | `kind` 列 + side table |
| 3 | 分析期还在 `HashMap<String, _>` | 字符串比较与分配 | `Symbol` + 整型键 |
| 4 | 分析期做 interning | 需要 `&mut`，破坏只读并行 | 严格两阶段 seal |
| 5 | 逐节点 napi 回调 | 百万次穿越 + GC 压力 | 批量查询 / FlatBuffers |
| 6 | 常驻 `text`/`originalText`/`sourceCode` | 三份源码文本，绝大多数不读 | 按需回读源文件 |
| 7 | `Option<ValueId>`（8 B） | 浪费一半 | `NONE = u32::MAX` 或 `NonZeroU32` |
| 8 | 依赖 HashMap 迭代顺序输出 | 并行后必炸 | 输出按 ID 序 |
| 9 | CSR 上增删边 | CSR 是只读结构 | 构建期 `Vec<Vec<_>>`，封存时压平 |
| 10 | `subarray` 后只留小视图（TS） | 保活整个底层 buffer | 需要长期持有则 `slice()` 拷贝 |
| 11 | 用 RSS 反推对象大小 | 只能得到「全丢」的粗粒度决策 | 精确 `mem_bytes()` |
| 12 | 一次性全量重写 | 精度回归 = 产品价值受损 | 分阶段 + 双跑 diff |

---

## 附录 A 术语表

> 按主题分组。**粗体**为正文核心概念。若只读一个词，读 **Arena**。

### A.1 内存布局与分配

| 术语 | 英文 / 缩写 | 含义 | 相关章节 |
|---|---|---|---|
| **区域分配** | **Arena**（region allocation） | 一次申请大块内存，内部顺序分配，用下标引用，整块释放。不做单对象 `free`。 | §6 |
| 顺序分配器 | bump allocator | Arena 的最简实现：只维护一个游标，分配 = 指针前移。 | §6 |
| **句柄** | **Handle** | 用整数下标代替指针/对象引用。可序列化、可跨进程、可换出。 | §6 |
| **数组的结构化** | **SoA**（Structure of Arrays） | 每个字段一列数组，而非每个对象一个结构体。 | §7 |
| 结构体的数组 | AoS（Array of Structs） | 每个对象一个结构体，字段相邻。TS/Java 的默认布局。 | §7 |
| **压缩稀疏行** | **CSR**（Compressed Sparse Row） | 用 `offsets`（n+1）+ 扁平邻接数组表示变长邻接关系。 | §8 |
| 连续内存 | contiguous memory | 元素在地址空间相邻，利于预取。 | §7 |
| 缓存行 | cache line | CPU 一次载入的最小单位（通常 64 B）。布局的目标是「一次载入尽量多有用字节」。 | §7 |
| 局部性 | locality（spatial / temporal） | 空间局部性 = 用到的数据挨着；时间局部性 = 重复访问同一数据。 | §7 |
| 对齐 / 填充 | alignment / padding | 编译器为满足对齐插入的空洞。SoA 的列内无 per-element 填充，AoS 有。 | §7 |
| 对象头 | object header | 每个堆对象的前缀元数据（V8：map 指针 + 属性指针 + 元素指针，指针压缩下 12 B，否则 24 B）。 | §6 |
| 对象图 | object graph | 对象之间靠指针互连形成的图；与「索引化数组」相对。 | §6、§12 |
| 侧表 | side table | 把变体专属字段挪到独立数组中，用下标关联，避免撑大主数组。 | §7 |
| 枚举即表 | enum-of-tables | 用「kind 列 + 侧表」代替大 `enum` 数组，避免按最大变体对齐的填充。 | §7 |
| 指针压缩 | pointer compression | V8 在 64 位下用 4 B 存压缩指针，使对象字段变窄。 | §6 |
| niche 优化 | niche optimization | Rust 利用类型的非法位模式把 `Option<T>` 压成同样大小（`NonZeroU32` → 4 B）。 | §6 |
| 分代 | generation / tier | 按生命周期把内存分成可回收性不同的层。 | §11 |
| 驱逐 | eviction | 内存超预算时把某层数据丢弃或换出。 | §11 |
| 内存映射 | mmap | 把文件映射进地址空间，读它像读内存（零拷贝加载）。 | §11 |
| 对象内属性 | in-object property | 排在对象头之后、构造时按字段数预留的槽位（4 B/个）。 | §4.1、§6.2 |
| 属性后备存储 | PropertyArray（out-of-object properties） | 对象内槽位用尽后属性溢出的独立数组；多一次分配与间接寻址。 | §4.1、§6.2 |
| 字典模式 | dictionary mode | 属性改存哈希表的慢路径；`delete`、海量属性或 `Object.create(null)` 触发。 | §4.1 |
| 内联缓存 | inline cache（IC） | 按隐藏类缓存属性访问路径；同类多形状会让它退化成多态查找。 | §4.1、§6.2 |
| 元素后备存储 | elements backing store | 数组内容所在的缓冲区，容量可与 `length` 不同。 | §4.2、§4.3 |
| 元素种类 | elements kind | V8 对数组元素的表示分类（SMI / DOUBLE / ELEMENTS / HOLEY），**只降不升**。 | §4.2 |
| 装箱 | boxing / HeapNumber | 把数字包装成堆对象（约 16 B）；数组含小数或大整数时发生。 | §4.2 |
| 容量冗余 | capacity slack | 容量大于长度造成的浪费；JS 数组与 Rust `Vec` 都有。 | §4.3、§7.4 |
| 半区 | semi-space | 新生代的一个半区；scavenge 在两个半区之间复制存活对象。 | §4.6 |
| 大对象空间 | large object space | 超过阈值的对象单独存放、不移动的区域。 | §4.6 |

### A.2 身份、去重与规范化

| 术语 | 英文 / 缩写 | 含义 | 相关章节 |
|---|---|---|---|
| **驻留** | **interning**（字符串驻留） | 相同字符串只存一份，返回整数 `Symbol`。 | §9 |
| 符号 | Symbol | 指向驻留表条目的整数句柄（4 B）。 | §9 |
| **规范化** | **canonicalization** | 把值语义相同的对象归并成同一身份（同一 ID）。 | §10 |
| 哈希 consing | hash-consing | 用结构哈希 + 相等比较实现规范化的技术；相同结构必然同一 ID。 | §10 |
| 值语义 | value semantics | 两个对象「内容相同即相等」，与内存地址无关。 | §10 |
| 对象身份 | object identity | 两个引用相等当且仅当指向同一对象（JS 的 `===`）。 | §10 |
| 两段式 | two-phase / two-segment | ①语义层：formal 段 / temp 段；②工程层：构建段 / 封存段。 | §10 |
| 正式段 | formal segment | 稳定、永不回收的 ID 段。 | §10 |
| 临时段 | temp segment | 过渡对象的 ID 段，可回收；ArkAnalyzer 用 `TEMP_TYPE_BASE = 0x40000000` 标记。 | §10 |
| 封存 | seal | 构建期结束后一次性转成只读结构，禁止再写入。 | §10 |
| 重编号 | renumber | 把局部 ID 重新映射为全局稠密 ID。 | §10 |
| 使用计数 | use count | 「有多少持有者引用它」的计数，用于判断能否回收。 | §10 |
| 扫描回填 | scan-and-backfill | 遍历整个场景，把使用计数填进数组（JS 无所有权时的替代方案）。 | §10 |
| 引用计数 | refcount | 维护引用数量、归零即释放的机制。 | §10 |
| 不变量 | invariant | 任何时刻都必须成立的断言（如「formal ID < 2³⁰」）。 | §10 |
| 校验器 | validator | 运行时检查不变量的代码（ArkAnalyzer 有 1,385 行）。 | §10 |

### A.3 存储与压缩

| 术语 | 英文 / 缩写 | 含义 | 相关章节 |
|---|---|---|---|
| 前缀共享 | front coding | 字典序排序后，只存「与上一条的公共前缀长度 + 后缀」。 | §9 |
| 字典序 | lexicographic order | 按字节比较的排序，使相同前缀相邻。 | §9 |
| 哈希桶 | bucket | 哈希表里存放同 hash 元素的槽位。 | §10 |
| 开放寻址 | open addressing | 冲突时线性探测下一个槽，不用链表。 | §10 |
| 链式 | chaining | 冲突时用链表串起来（`next` 数组）。 | §10 |
| 负载因子 | load factor | 已用槽 / 总槽；超过阈值需扩容。 | §10 |
| 排序归并 | sort-merge | 先排序使相同项相邻，再线性合并——确定、内存可控、顺序 IO。 | §9、§10 |
| 零拷贝 | zero-copy | 不复制数据，只传视图/引用（切片、`subarray`、mmap、FlatBuffers）。 | §8、§13 |
| 序列化 | serialization | 把内存结构编码成字节流（跨进程/落盘）。 | §11 |
| 压缩算法 | zstd | Zstandard，源码文本典型压缩比 3–5x，支持块级随机访问。 | §9 |
| 缓冲区转移 | transfer | 把 `ArrayBuffer` 的所有权移交给另一个 worker，不发生复制。 | §12 |
| 字符串 rope | ConsString | `a + b` 产生的树状中间表示，访问时才展平。 | §4.4 |
| 驻留字符串 | internalized string | 全进程唯一的字符串实例（属性名、字面量键会被驻留）。 | §4.4 |

### A.4 语言与运行时

| 术语 | 英文 / 缩写 | 含义 | 相关章节 |
|---|---|---|---|
| 类型状态 | type-state | 用不同类型表示不同阶段（`SceneBuilder` / `SealedScene`），把阶段约束交给编译器。 | §10 |
| 新类型 | newtype | `struct TypeId(u32)` 这类零成本包装，用于区分同底层的不同语义。 | §6 |
| 品牌类型 | branded type | TS 里用 `number & { [brand]: true }` 模拟 newtype。 | §6 |
| 唯一符号 | unique symbol | TS 的 `declare const x: unique symbol`，用于构造品牌。 | §6 |
| 幽灵数据 | PhantomData | Rust 的零大小类型参数，只参与类型检查。 | §6 |
| 定型数组 | TypedArray | JS 的 `Uint32Array` 等，连续二进制缓冲，`byteLength` 精确。 | §7 |
| 二进制缓冲 | ArrayBuffer | TypedArray 的底层字节缓冲，可转移、可共享。 | §12 |
| 共享缓冲 | SharedArrayBuffer（SAB） | 多 worker 可共享的字节缓冲；配合 Atomics 做同步。 | §12 |
| 原子操作 | Atomics | 对 SAB 的原子读写，用于跨线程同步。 | §12 |
| 结构化克隆 | structuredClone | Node/浏览器提供的深拷贝算法，用于跨 worker 传对象（有复制成本）。 | §12 |
| 存活看门狗 | liveness watchdog | 宿主进程的兜底定时器：事件循环被同步任务卡死超过阈值就告警或强杀。 | §3、§12 |
| 惰性代理 | lazy proxy | 首次访问才真正取数据的代理对象；用于兼容「对象 API」而不逐节点穿越。 | §13 |
| 快照 | snapshot | 某一时刻的只读扁平数据镜像，可零拷贝解析。 | §13 |
| 切片字符串 | SlicedString | V8 对 `substring` 的优化：只存偏移+长度，不复制字符，但保活父串。 | §9 |
| 工作线程 | worker_threads | Node.js 的多线程机制；每个 worker 有独立 V8 堆。 | §12 |
| 数据并行 | Rayon | Rust 的并行迭代库（`par_iter`），工作窃取调度。 | §12 |
| 小向量 | SmallVec | 小容量内联在栈上的向量，避免小数组的堆分配。 | §9 |
| 哈希表实现 | hashbrown | Rust 标准库 `HashMap` 的底层实现（SwissTable）。 | §9 |
| 快速哈希 | FxHash | 非加密、极快的哈希，适合整数/短串。 | §9 |
| 垃圾回收 | GC | 运行时自动回收不可达对象；代价是停顿与不可控峰值。 | §3 |
| JIT 预热 | JIT warmup | 解释执行到优化编译的过渡期，冷启动慢。 | §3 |
| 隐藏类 | hidden class | V8 为每个对象形状维护的元数据；字段增删会导致去优化。 | §6 |
| 堆 / 常驻集 | heap / RSS | `heapUsed` 是 V8 堆用量；RSS 是进程常驻物理内存（含堆外）。 | §3 |
| 最近最少使用 | LRU | 按访问时间淘汰的策略。 | §11 |
| 跨语言调用 | FFI / napi | 跨语言函数调用；每次穿越有固定成本（百纳秒级）。 | §13 |
| 序列化格式 | FlatBuffers | 零拷贝反序列化的二进制格式，可直接读内存镜像。 | §13 |
| 外部内存 | external memory | 堆外分配（`ArrayBuffer` 后备存储、C++ 对象等），**不计入** `heapUsed`。 | §4.7 |

### A.5 ArkAnalyzer 专有

| 术语 | 含义 | 相关章节 |
|---|---|---|
| 方舟分析器 | ArkAnalyzer：面向 ArkTS 的静态程序分析框架，本文的案例来源。 | 全文 |
| ArkTS | 鸿蒙（HarmonyOS/OpenHarmony）的 TypeScript 方言，含 `struct` 等非标准语法扩展。 | 全文 |
| 场景 | `Scene`：ArkAnalyzer 的项目级容器，持有全部 ArkFile / ArkClass / ArkMethod。 | §3 |
| 方舟 IR | ArkIR：ArkAnalyzer 的三地址码中间表示。 | 全文 |
| 语句 | `Stmt`：IR 的基本单位，有 7 个具体子类（Assign/Invoke/If/Return/ReturnVoid/Throw/AliasTypeDefine）。 | §7 |
| 值 | `Value`：Local / Constant / Expr 三类，可组成表达式树。 | §8 |
| 局部变量 | `Local`：方法内变量。 | §9 |
| 控制流图 | `Cfg`（CFG, Control Flow Graph）：由 `BasicBlock` 组成的图，当前用 `Map<Stmt, BasicBlock>` 反查。 | §8 |
| 中间表示 | IR（Intermediate Representation）：编译器/分析器对源码的规范化中间形态。 | 全文 |
| 抽象语法树 | AST（Abstract Syntax Tree）：语法分析产物，ArkAnalyzer 前端从 `ohos-typescript` 取得。 | §3 |
| 方法体 | `ArkBody`：持有 locals / cfg / 别名表，是天然的 arena 边界。 | §6 |
| 类型规范化器 | `TypeCanonicalizer`：formal/temp 双段 + 使用计数回收。 | §10 |
| 签名注册表 | `SignatureCanonicalizerRegistry`：类/方法/字段/文件的签名去重。 | §10 |
| 使用计数基址 | `TEMP_TYPE_BASE = 0x40000000`：temp ID 的标志位。 | §10 |
| 指针分析 | pointer analysis：求解「一个指针可能指向哪些对象」，是别名/调用图精度的基础。 | §10、§11 |
| 指针分析图 | PAG（Pointer Assignment Graph）：指针分析的约束图，节点是「指针/对象」，边是赋值约束。 | §10、§11 |
| 快速类型分析 | RTA（Rapid Type Analysis）：只看「实际被实例化过」的类型来收窄虚调用目标，比 CHA 精确、比完整指针分析便宜。 | §10 |
| 类层次分析 | CHA（Class Hierarchy Analysis）：按类型继承层次枚举虚调用目标，最便宜也最不精确。 | §10 |
| 有向无环图 | DAG（Directed Acyclic Graph）：有方向且无环的图；匿名结构类型必然构成 DAG，因此可后序哈希。 | §10 |

---

## 附录 B 代码索引

| 内容 | 位置 |
|---|---|
| Stmt 基类与 7 个子类 | `src/core/base/Stmt.ts` |
| Value 接口（`getUses` / `getTypeID`） | `src/core/base/Value.ts` |
| Type 层次与 `internChild` / `resolveChild` | `src/core/base/Type.ts` |
| Cfg / BasicBlock 的 Map 结构 | `src/core/graph/Cfg.ts`、`src/core/graph/BasicBlock.ts` |
| ArkBody 的 `Map<string, Local>` | `src/core/model/ArkBody.ts` |
| TypeCanonicalizer（formal/temp 两段） | `src/core/common/TypeCanonicalizer.ts` |
| 签名注册表 | `src/core/common/SignatureCanonicalizerRegistry.ts` |
| 不变量校验器 | `src/core/common/CanonicalizerValidator.ts` |
| TypedArray SoA 先例 | `src/utils/IntMap.ts` |
| 开放寻址表实现 | `src/utils/Canonicalizer.ts` |
| 内存监控（RSS → heapUsed 0.85） | `src/frontend/common/MemoryMonitor.ts` |
| 性能基线 | `tests/samples/perf/baseline/{photos,opencv}.json` |
| 性能采集器 | `tests/samples/perf/round_worker.ts` |
| 对象形状 / 属性溢出 | `src/core/base/Stmt.ts`（构造函数内联，PR #1116） |
| 容量收口 | `ArkMethod/ArkBody/Cfg/BasicBlock.compactOccupiedMemory`（PR #1115） |
| 空容器共享 | `src/core/graph/BasicBlock.ts`（`EMPTY_BLOCKS`）、`src/core/base/Value.ts`（`EMPTY_STMTS` / `EMPTY_VALUES`） |
| scene_board 基线 | `tests/samples/perf/baseline/scene_board.json`（2026-12-16 更新：85.5 s / 3.60 GB；旧值 109.2 s / 4.98 GB） |
