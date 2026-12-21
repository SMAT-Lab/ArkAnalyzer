# Rust 代码规范

本规范适用于 `rust/` 下的所有 crate，目标是把 Clean Code 的可读性、单一职责和显式边界原则落到 Rust 的类型系统、所有权模型与工具链上。规范以 Rust 官方 API Guidelines、Rust Style Guide、Clippy 和本仓库现有约束为依据，不机械照搬 Java/C# 风格的 OOP 写法。

文中 **必须**（MUST）、**应当**（SHOULD）、**可以**（MAY）分别表示强制要求、推荐做法和可选做法。`rustfmt`、Clippy、编译器和测试是最终门禁；规范与工具冲突时，以工具输出和仓库配置为准，并同步修正本规范。

相关文档：

- [本地检查](local-checks.md)
- [架构说明](../architecture/README.md)
- [TS 迁移与公共 API 兼容指南](../api/ts-migration-guide.md)
- [Node-API 协议](../architecture/napi-protocol.md)
- [Rust 内存优化实践](../memory/practices.md)

## 1. 核心原则

| 原则 | 在 Rust 中的落地方式 |
|---|---|
| 可读性优先 | 名字表达意图，控制流扁平，复杂逻辑先拆函数再写注释 |
| 显式优于隐式 | 用 `Result`、`Option`、枚举和类型表达状态；不靠约定或哨兵值 |
| 用类型表达约束 | 用 newtype、枚举、构造器校验让非法状态难以构造 |
| 单一职责 | 一个函数只做一件事，一个模块只承载一个内聚概念 |
| 最小公开面 | 默认私有，确需公开时选最小可见性，并保持公共 API 稳定 |
| 失败显式化 | 可预期失败返回 `Result`，程序员错误才使用 panic |
| 所有权即设计 | 借用、移动、克隆都是显式决策，不用克隆掩盖设计问题 |
| 先正确、再测量、后优化 | 先保证正确性与可读性，再根据基准或剖析结果优化热点 |

补充约定：

- 不要用“模式化 OOP”替代 Rust 惯用法：优先使用枚举、trait、迭代器、`Option`、`Result` 和所有权，而不是 getter/setter 样板、继承层次或 `null` 模拟。
- 抽象必须有实际复用或边界隔离价值；不要为了“可能以后会用到”预建泛型、trait 或配置层。
- 改动应保持局部、可评审；不要在功能修改中混入无关的格式化、重命名或重构。
- 发现现有代码不符合本规范时，至少保证新增代码不扩大问题；顺手修正仅限与当前改动直接相关的小范围。

## 2. 格式、Lint 与提交门禁

### 2.1 格式

- 必须使用 `cargo fmt` 格式化 Rust 代码，禁止手工排版绕过 `rustfmt`。
- 仓库配置为 Rust 2024 edition、`max_width = 200`（见 `rust/rustfmt.toml`）。不要按通用 100 列规则手工折行，也不要新增 nightly-only 的格式配置。
- 导入按标准库、第三方 crate、当前 crate 的层次组织并保持 rustfmt 输出；删除未使用导入。内部模块避免 `use ...::*`，facade 的公开再导出可以沿用现有模式。
- 不提交被注释掉的代码、调试输出、临时死代码或仅为格式化服务的无意义空行。

### 2.2 文件头

- 新建的 `.rs` 文件必须在文件最顶部包含版权和许可证头：先写版权行，再写 Apache License 2.0 的完整 License 段落，不得只写版权或只写 `SPDX-License-Identifier`。格式与仓库既有 TS 源文件保持一致：

```rust
// Copyright (c) 2026 Huawei Device Co., Ltd.
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.
```

- 版权年份按新建年份填写；跨年持续修改的文件可使用年份区间（如 `2024-2026`），同一 PR 内保持一致。
- 许可证头后空一行，再写 `//!` 模块文档、`#![...]` 内部属性或代码。
- 从上游或第三方引入的文件必须保留其原有版权与许可证头，不得删除或替换。
- 既有文件不要求一次性全仓补头；新建文件必须遵守本节要求。

### 2.3 Lint

- `cargo clippy --workspace --all-targets -- -D warnings` 必须零告警。
- 新代码不得新增 `#[allow(...)]`，尤其是 crate 级、模块级的 blanket allow。历史迁移模块中的 allow 是迁移债，不是可以仿效的先例。
- 若确实无法避免单条 lint 豁免，必须限定到最小作用域，并写明为什么不能通过重构消除；评审通过后才能保留。不要用 allow 掩盖错误的类型设计或超长参数列表。
- Clippy 阈值以 `rust/clippy.toml` 为准：`too-many-arguments-threshold = 7`、`type-complexity-threshold = 250`、`excessive-nesting-threshold = 4`。接近或超过参数阈值时，优先拆函数或引入上下文结构体，而不是加 allow。函数规模与复杂度的完整阈值见 [5.1 节](#51-规模与复杂度阈值)。

### 2.4 本地检查

在 `rust/` 目录执行：

```bash
cargo xtask check        # cargo fmt --check + cargo clippy -D warnings
cargo xtask check-all    # check + cargo test --workspace --locked + cargo doc
cargo xtask fix          # cargo fmt + cargo clippy --fix
```

CI 等价的核心检查为：

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
cargo doc --workspace --no-deps
```

- 提交前至少运行 `cargo xtask check` 和受影响的定向测试。
- 修改公共 API、错误码或发布前运行 `cargo xtask check-all`，并按 [local-checks.md](local-checks.md) 执行相关 parity/native 门禁。
- 不提交会引入新告警的代码；不要通过放宽 lint 阈值让检查通过。

## 3. 命名

### 3.1 基本约定

| 对象 | 约定 | 示例 |
|---|---|---|
| Cargo crate 名 | kebab-case | `arkanalyzer-core` |
| crate 标识、模块、文件名 | snake_case | `arkanalyzer_core`、`value_transformer.rs` |
| 类型、trait、枚举变体 | UpperCamelCase | `CallGraph`、`ArkError::InvalidHandle` |
| 函数、方法、字段、局部变量 | snake_case | `build_scene`、`file_count` |
| 常量、`static` | SCREAMING_SNAKE_CASE | `MAX_DEPTH`、`DEFAULT_WIDTH` |
| 类型参数 | 简短 UpperCamelCase | `T`、`E`、`K`、`V` |
| 生命周期 | 简短小写并带撇号 | `'a`、`'src` |
| 宏 | snake_case | `vec!` 风格的名称 |

### 3.2 可读性规则

- 名字必须表达领域含义或职责，不使用 `data`、`info`、`temp`、`tmp`、`manager`、`helper`、`util`、`foo`、`x` 等空泛名字，除非上下文已明确其具体含义。
- 缩略词按单词处理：使用 `HttpClient`、`JsonValue`、`IrArena`、`MethodId`，不要写 `HTTPClient`、`JSONValue`、`IR_Arena`。已冻结的 TS 公共 API 名称需要对齐时属于兼容性例外，应在 PR 或 [ts-migration-guide.md](../api/ts-migration-guide.md) 中说明，不要为风格破坏兼容性。
- 布尔值使用肯定语义：优先 `is_ready`、`has_parent`、`can_retry`，避免需要双重否定才能理解的名称；不要用 `flag`、`option` 这类无信息量的名字。
- 有单位的数值在名字中写单位：`timeout_ms`、`size_bytes`、`offset_bytes`、`max_depth`。不要用裸的 `timeout` 或 `size` 让调用方猜单位。
- 简单读取方法不加 `get_` 前缀：使用 `len()`、`name()`、`file_count()`；映射式查找沿用标准库习惯：`get(&key) -> Option<&V>`、`get_mut`。可失败或需要参数的查询使用明确的动词。
- 转换方法按语义命名：
  - `as_*`：零成本的借用视图或表示转换；
  - `to_*`：需要计算、分配或可能复制；
  - `into_*`：消耗 `self` 并转移所有权；
  - `try_*`：可能失败，通常返回 `Result`。
- 构造函数：简单且不会失败的用 `new`；可能失败的用 `try_new`；带特定参数的变体用 `with_*` 或 `from_*`。不要用 `new` 隐藏用户输入校验失败。
- 避免误导性缩写和拼写错误。领域内已经稳定的术语（如 `IR`、`CFG`、`PTA`）可以使用，但同一概念在整个 crate 内必须使用同一个词。
- 避免跨作用域遮蔽造成语义漂移；`let value = value?` 这类短转换可以接受，但不要让同名变量在长函数中代表不同含义。

## 4. 类型与数据建模

### 4.1 让类型承载语义

- 优先使用枚举表达模式、状态和种类，不要用 `bool`、`i32` 或字符串常量模拟。例如用 `DumpFormat` 表示输出格式，而不是 `format: u8`。
- 为有独立含义的 ID、偏移量和单位建立 newtype（可复用现有 `MethodId`、`BlockId` 等领域 ID），不要在不同 ID 或索引之间直接互换裸整数。API 兼容需要裸 ID 时，在边界处做显式转换。
- 用 `Option<T>` 表示“可能不存在”，用 `Result<T, E>` 表示“可能失败”。禁止用 `-1`、空字符串、魔法数字或特殊对象表示缺失。
- 在系统边界完成解析与校验，再在内部传递已验证的类型（parse, don't validate）。构造器、`TryFrom` 和 builder 应尽量让非法状态无法被构造。
- 多个相关参数一起传递时，使用上下文结构体或配置结构体；不要让调用点出现难以理解的 `foo(a, b, true, false)`。
- 对数字做显式转换：可能失败的用 `TryFrom`/`TryInto`，可能溢出的用 `checked_*` 或 `saturating_*`，并明确为何选择该语义。禁止用 `as` 静默截断可能来自外部输入的整数。

### 4.2 字符串、集合与公共签名

- 只读文本参数优先 `&str`，只读序列参数优先 `&[T]`；不要为了不需要的所有权接收 `String` 或 `Vec<T>`。
- 需要返回借用时返回 `&str`/`&[T]`；需要独立生命周期时返回拥有所有权的类型。不要返回 `&String`、`&Vec<T>` 这类多余间接层。
- 接受 `impl Iterator<Item = T>` 或 `&[T]` 而不是强制调用方先 `collect`；返回集合时按调用方是否需要所有权选择 `Vec<T>` 或迭代器。
- 公共 API 不暴露内部 arena、临时指针或实现细节类型。公开字段仅用于确实不变量很弱的纯数据；否则保持字段私有，由构造器/方法维护不变量。
- `Default`、`Clone`、`Copy`、`PartialEq`、`Hash` 只在语义确实成立时派生。不要让 `Default` 产生无效配置，不要给含资源句柄的类型随意 `Copy`。
- 可能继续扩展的公开枚举/结构体按需使用 `#[non_exhaustive]`，例如公开错误类型；新增变体、字段或错误码不得破坏已有调用方。
- 类型别名只在能增加语义时使用。不要用别名掩盖 `type-complexity` 告警，也不要隐藏关键类型导致签名难读。
- 公开数据类型应派生或实现 `Debug`，除非包含不能输出的敏感信息；错误类型还应实现 `Display` 和 `std::error::Error`。

## 5. 函数与控制流

- 每个函数只负责一个可命名的职责，并保持同一抽象层次。函数是否需要拆分以职责、嵌套深度和理解成本判断，并满足 [5.1 节](#51-规模与复杂度阈值) 的量化阈值。
- 函数名用动词短语说明行为；谓词用 `is_*`、`has_*`、`can_*` 等肯定形式，并返回 `bool`。
- 参数数量必须控制在 Clippy 阈值内（最多 7 个）；接近阈值时优先拆函数或使用上下文结构体。布尔参数和标志位尤其应当改为枚举或具名配置。
- 优先使用 guard clause、`let ... else` 和提前 `return`，把主流程留在最外层。嵌套超过两三层时，先提取具名函数或反转条件。
- `match` 应当穷尽所有相关状态。不要用 `_ => ...` 吞掉未来新增的枚举变体，除非明确表示“其余都不处理”或枚举来自外部且标了 `#[non_exhaustive]`。状态枚举新增变体时，应让编译器指出所有需要更新的分支。
- 优先使用迭代器表达转换和筛选；链式调用读起来更清楚时使用迭代器，复杂分支或带状态的循环使用普通循环。不要为了“函数式”写成难懂的一行。
- 不要在 getter、`Deref` 或运算符实现中隐藏 IO、全局状态修改或昂贵计算。副作用应在函数名和签名中可见。
- 不静默忽略 `#[must_use]` 结果。`let _ = ...` 只能用于明确需要忽略的场景，例如清理守卫；不能用来掩盖错误。
- 避免复制粘贴相似分支；把变化的部分参数化或提取函数。抽象前至少确认有两个真实调用场景。
- 不要写 `todo!()`、`unimplemented!()` 或仅用于调试的 `dbg!()` 到可发布路径；`unreachable!()` 仅用于逻辑上不可能到达且能说明原因的分支。

### 5.1 规模与复杂度阈值

| 指标 | 阈值 | 统计口径与处理方式 |
|---|---|---|
| 函数参数个数 | 最多 7 个 | Clippy `too-many-arguments-threshold`；超过时拆函数或引入上下文结构体 |
| 类型复杂度 | 最多 250 | Clippy `type-complexity-threshold`；不要用类型别名掩盖复杂度 |
| 函数最大嵌套深度 | 最多 4 层 | Clippy `excessive-nesting-threshold`；按 Clippy 的块嵌套口径统计（impl 与函数体块也计入） |
| 圈复杂度 | 最多 15 | McCabe 口径：1 + 分支点数（`if`/`else if`、循环、`match` 分支、`&&`/`||`） |
| 认知复杂度（Clippy 补充） | 最多 15 | Clippy `cognitive-complexity-threshold`；辅助指标，不等同于 McCabe 圈复杂度 |
| 单函数最大代码行数 | 最多 100 行 | 从 `fn` 签名到结束 `}`，不含空行、纯注释行和纯属性行 |
| 单文件最大代码行数 | 最多 1000 行 | 新生产源码文件，不含空行和纯注释行；`#[cfg(test)]` 测试、生成代码可单独评估 |

阈值来源说明：参数个数 7、类型复杂度 250、函数行数 100、认知复杂度 15 对应 Clippy 可配置项（其中前两项使用 Clippy 默认值）；嵌套深度 4 已配置到 Clippy（采用其块嵌套口径），圈复杂度 15、文件 1000 行是团队评审阈值，并非 Rust 官方标准。函数参数上限 7 也是 SonarQube S107（方法参数过多）和 Checkstyle `ParameterNumber` 的常见默认值；Clean Code 更倾向 0–3 个理想参数，7 是硬上限而不是目标值。Rust API Guidelines/Style Guide 不规定文件行数上限；Clippy `too_many_lines` 默认 100 针对函数。业界常见的文件规模参考通常落在 500–1000 行（如 SonarQube S104 的常见默认上限为 1000 行），本仓库取 1000 行，与 SonarQube S104 的常见默认上限一致；1000 不是唯一的行业标准，也不是硬性的语言规范。

- `rust/clippy.toml` 已配置参数数量、类型复杂度、函数行数、认知复杂度和嵌套深度阈值；当前 CI 默认启用并强制的是参数数量、类型复杂度和嵌套深度。`too_many_lines` 和 `cognitive_complexity` 需要显式启用 lint 才生效，当前作为评审阈值使用。Clippy 的认知复杂度不等同于 McCabe 圈复杂度；圈复杂度（McCabe）和文件行数没有对应的 Clippy 配置项，继续由评审或统一工具检查。
- 新建和修改的函数必须满足阈值。既有超大文件、超长函数属于迁移债：不要求一次性全仓整改，但改动相关代码时不得继续扩大，应拆出内聚模块或提取函数。
- 超过阈值时优先重构：提取有名字的函数、用 guard clause / `let ... else` 降低嵌套、用枚举和上下文结构体减少分支与参数；不要把逻辑压缩成一行来“满足行数”。
- 生成代码不纳入上述阈值统计；测试辅助和确有必要的特殊实现可放宽文件行数或函数行数，但必须保持可读并说明原因；参数数量、类型复杂度和嵌套深度不应因此放宽。

## 6. 错误处理与 Panic

### 6.1 可预期失败返回 `Result`

- 库代码中，文件/目录访问、解析、配置校验、无效句柄、平台调用失败等可预期失败必须返回 `Result<T, ArkError>`（使用公共 `Result<T>` 别名），而不是 panic。
- 使用 `?` 传播错误；需要补充上下文时在边界处 `map_err`，错误消息必须说明失败的操作和关键输入（例如路径或字段名），并保留底层原因。
- `Option` 只表示正常缺失，不用于表达错误。不要用错误字符串做流程控制，也不要把用户输入校验失败降级成“找不到”。
- 公共错误类型为 `ArkError`，错误码通过 `ArkError::code()` 暴露稳定的 `ARK_E_*` 字符串。错误码是公共契约：不要修改已有码值或语义；未知码按不透明字符串处理，新增错误码需按兼容性要求评审。
- `ArkError` 是 `#[non_exhaustive]`，下游不能穷尽匹配所有变体。新增变体或错误码时不得破坏现有调用方。
- 错误消息面向使用者，应可行动：发生了什么、涉及哪个输入、期望是什么；不要直接输出 `Debug` 表示，也不要泄露凭据或隐私路径。

### 6.2 禁止用 panic 处理正常失败

- 生产库代码禁止使用 `.unwrap()`；`.expect("...")` 只允许用于已经由不变量保证成功的位置，消息必须描述该不变量，而不是复述“出错了”。
- 测试代码可以使用 `unwrap`/`expect` 辅助断言，但断言失败信息应能定位测试场景。
- `panic!`、`assert!`、`assert_eq!` 用于程序员错误或内部不变量；用户提供的数据、缺失文件和平台能力不足必须走 `Result`。`debug_assert!` 不得携带必要副作用。
- 不得让 panic 跨越 FFI/NAPI 边界；原生适配层必须把错误转换为约定的 JS 错误或稳定错误码，而不是让 Rust panic 展开到调用方。
- 不要用 `catch_unwind` 作为正常控制流。错误处理必须保留错误类型和上下文，不能只打印日志后继续执行。
- `let _ = result`、`.ok()` 只有在明确接受失败时才使用；关键错误不得被静默丢弃。

## 7. 所有权、借用与生命周期

- 默认借用：只读参数用 `&T`，需要修改时用 `&mut T`；只有需要保存、转移所有权或返回拥有所有权的数据时才接收 `T`。签名应准确表达函数是否消费、修改或仅观察数据。
- 遇到借用检查错误时，先检查数据流和职责划分，尝试收窄借用作用域、拆分函数或调整所有权；不要把 `.clone()` 当作第一反应。确需克隆时，在热路径上要说明成本并通过基准验证。
- 避免默认使用 `Rc<RefCell<T>>` 或 `Arc<Mutex<T>>`。先建立清晰的拥有关系；只在确有共享所有权或跨线程共享需求时引入，并限制内部可变性的范围。
- 生命周期能省略就省略；不要为了“零成本”把引用保存在长期对象中，导致类型签名和公共 API 被生命周期绑死。必要时返回拥有所有权的数据更清晰。
- `Arc` 仅用于跨线程共享所有权，`Rc` 仅用于单线程共享；一次性初始化的全局状态优先使用 `OnceLock` 等安全机制，不要自建未同步的 `static mut`。
- 泛型与 trait object 的选择要基于用途：编译期多态、热路径和静态分发优先泛型；异构集合、稳定 ABI 边界或需要减小代码体积时考虑 `Box<dyn Trait>`。不要为了消除一个具体类型而引入无收益的泛型。
- `Cow<'_, T>` 只在“有时借用、有时拥有”的边界使用；不要为了看起来高级而让普通 API 的签名复杂化。
- 内部可变性（`Cell`、`RefCell`、`Mutex`、`RwLock`）必须是经过说明的设计选择；不要在 `RefCell` 借用仍存活的期间调用用户回调或可能重入的代码。
- 迭代器、切片和 `&str` 优先于中间集合；`collect()` 只放在确实需要具体集合的边界。可读性优先于微小的分配优化。

## 8. 模块、可见性与公共 API

### 8.1 分层与边界

- 依赖方向保持单向：`arkanalyzer-parser` → `arkanalyzer-core` → `arkanalyzer` → `arkanalyzer-cli` / `arkanalyzer-napi`。`arkanalyzer-napi` 目前也直接依赖 `arkanalyzer-core`，但适配器不得反向承载引擎逻辑。
- `arkanalyzer` 是对外稳定门面；`arkanalyzer-core` 和 `arkanalyzer-parser` 是引擎实现；`arkanalyzer-napi` 只负责 Node 边界转换，`arkanalyzer-cli` 只负责命令行适配。
- 领域逻辑放在 core/parser，适配层只做协议、格式和错误映射；不要让 napi/CLI 的细节渗入 core 的类型。
- 模块按内聚概念拆分，文件命名使用 snake_case。不要把所有通用函数堆进 `utils`；helper 应放在最接近使用者的模块，并保持依赖无环。
- 内部实现默认私有，跨模块需要时使用 `pub(crate)`。只有真正对外承诺的项才使用 `pub`；不得为了消除 dead_code 警告而随意公开。

### 8.2 公共 API 与兼容性

- 公共冻结面为 `arkanalyzer::api::*` 与 `arkanalyzer::prelude`；其他根级 re-export 为兼容保留但不在冻结范围内。新增公共 API 应放入 `api` 模块并通过门面有意识地导出，不要把内部模块直接暴露出去。
- 公共 API 必须保持向后兼容：不得随意删除、重命名、改变字段/变体语义、收紧 trait bound 或改变错误码。废弃接口使用 `#[deprecated(note = "替代方案")]`，并保留合理的迁移周期。
- 为未来扩展保留空间：可能新增变体的公共枚举和可能新增字段的公共结构体使用 `#[non_exhaustive]`；新增公开项优先使用 additive 方式。
- 公共 API 不得暴露内部 arena、私有指针、临时 builder 类型或依赖具体实现的泛型。返回类型应表达稳定语义，而不是泄露当前布局。
- 公共项必须有 rustdoc，且文档中的示例、错误条件和 panic 条件必须与实现一致。`arkanalyzer` crate 已有 `#![warn(missing_docs)]`，不得新增未文档化的公开项。
- 新公共 API 或行为变更必须同步更新 [api-reference.md](../api/api-reference.md) 或对应模块文档，并补充测试。

### 8.3 依赖与版本

- 优先使用标准库和现有 workspace 依赖；新增第三方依赖必须说明必要性、许可证、维护状态、MSRV、安全性和二进制体积影响。
- workspace 依赖统一在 `rust/Cargo.toml` 的 `[workspace.dependencies]` 中声明；不要引入重复版本或通配符 `*` 版本。`Cargo.lock` 必须提交，依赖变更需单独评审。
- feature 必须可加性设计并保持最小默认集；feature-gated 代码同样要能编译并通过测试。不要依赖隐式互斥的 feature 组合。
- 默认成员 MSRV 为 Rust 1.85，`arkanalyzer-napi` 因 napi 3 声明 MSRV 为 Rust 1.88。不要在不加 cfg/feature 的情况下使用超出对应 MSRV 的标准库 API；工具链版本以 `rust/rust-toolchain.toml` 和 CI 为准。
- 平台相关代码必须放在明确的 `cfg` 边界内，并为支持的平台保留编译检查；不能用 `#[cfg]` 隐藏未完成的实现。

## 9. 注释、文档与 Unsafe

### 9.1 注释与 rustdoc

- 代码应通过命名、类型和结构自解释。实现注释只解释“为什么”和反直觉的约束，不重复“代码做了什么”，不写“初始化变量”之类的废话。
- 注释不能替代重构。能通过提取函数、缩小作用域或具名常量消除的歧义，应先改代码。
- 不把任务编号、迭代版本号、路线图编号或设计文档引用写进代码注释；这些信息属于提交信息、PR 或文档。`TODO`/`FIXME` 不应进入可发布代码；确需临时保留时，必须说明阻塞原因和移除条件，并在评审中明确跟踪。
- 注释必须随行为变更同步更新；禁止保留过期注释或被注释掉的代码。
- 所有公开项必须写 rustdoc（`///`），模块和 crate 入口使用 `//!`。第一句写清用途；按需包含 `# Errors`、`# Panics`、`# Safety`、`# Examples`，没有对应情况时不要放空章节。
- rustdoc 示例应可通过 `cargo test --doc`；需要文件系统或外部环境的示例使用 `no_run`，不要用 `ignore` 掩盖失效示例。跨文档引用优先使用 intra-doc link，例如 ``[`ArkError::Io`]``。
- 同一 crate/模块内文档语言保持一致；对外 facade 当前以英文 rustdoc 为主，新增公共文档应沿用所在模块风格。
- 修改公共行为、错误条件或 panic 条件时必须同步更新 rustdoc 和对应设计文档。

### 9.2 Unsafe 与 FFI

- 默认使用安全 Rust；只有安全抽象无法表达且收益明确时才使用 `unsafe`，并且必须把不变量封装在最小、可测试的安全 API 后面。
- 每个 `unsafe` 块和 `unsafe impl` 必须有紧邻的 `// SAFETY: ...` 注释，逐项说明指针有效性、对齐、初始化、别名、生命周期和线程安全等前提为何成立。仅写“调用方保证安全”不算说明。
- 公开的 `unsafe fn` 必须在 rustdoc 的 `# Safety` 中完整列出调用方必须满足的条件。
- 禁止用 `unsafe` 绕过借用检查器、为了避免一次克隆或为了“可能更快”；性能收益必须有基准或剖析数据。不要滥用 `mem::transmute`、`MaybeUninit`、裸指针或 `unsafe impl Send/Sync`。
- 平台 FFI 调用必须处理返回码、空指针和长度上限；跨 FFI 边界禁止 unwind，必须在边界内捕获/转换错误或 panic 为稳定错误。
- 持有锁、`RefCell` 借用或 arena 内部引用时，不得调用可能重入的 JS/FFI 回调。句柄在失效、释放和跨线程使用时必须经过校验。
- 涉及 `unsafe` 的改动应补充安全不变量测试，并在可行时使用 Miri、Loom 或平台测试验证；至少覆盖边界输入和错误路径。

## 10. 并发、确定性与性能

### 10.1 并发与共享状态

- 优先通过所有权转移和消息传递表达并发关系；共享可变状态必须有清晰的所有者和同步策略。
- 锁的持有范围尽可能短；不要持锁执行 IO、等待、调用未知回调或跨 FFI。多把锁必须约定固定获取顺序，并在模块文档中说明。
- 不要在不变量未证明的情况下使用 `Ordering::Relaxed`；原子操作必须写明内存序选择的理由。并发容器不能替代对组合操作原子性的思考。
- 避免全局可变状态；必须存在时使用 `OnceLock`、受控的 `Mutex` 等安全机制，并保证测试之间可隔离。测试中修改环境变量、当前目录或全局 logger 时，必须串行化并恢复原值。
- 引入 async 时，不得在 `.await` 之间持有普通 `MutexGuard` 或 `RefCell` 借用；阻塞 IO 必须隔离到专用线程或阻塞池。

### 10.2 确定性与资源边界

- 输出和快照不得依赖 `HashMap` 的迭代顺序；需要稳定结果时使用排序、`BTreeMap` 或带序的 `IndexMap`，并写测试固定顺序。
- 对外部输入做边界检查：整数转换用 `TryFrom`/`checked_*`，解析器必须有递归深度、输入大小或节点数量等资源限制，避免无界分配和栈溢出。
- 错误路径不得留下半初始化状态、未释放锁或破坏不变量；资源清理使用 RAII，而不是依赖手工 `Drop` 调用顺序。

### 10.3 性能与内存

- 先测量再优化：使用 `cargo xtask profile` 或等效基准定位热点，性能结论以数据为准，不凭直觉引入复杂抽象或 `unsafe`。
- 热路径避免不必要的克隆、格式化字符串、临时 `Vec` 和重复分配；已知规模时预留容量，只读数据使用 `&str`/切片。不要为了微优化牺牲可读性，除非基准证明有显著收益。
- `#[inline]`、`#[cold]`、`#[inline(always)]` 等提示只能在剖析或基准支持下使用；不要给所有小函数加 `#[inline]`。
- 内存布局优化必须保持数据和语义不变。迁移自 TS 的模型/IR 字段，即使当前 Rust 路径没有读取，也不得当作 dead code 删除：先核对 TS 原实现的 getter/setter/公共 API。只允许不改变字段和数据的表示优化（例如对罕见字段装箱），删除字段必须有明确的兼容性评审。
- 性能相关的非常规写法必须说明原因和约束；基准数字放在 PR/报告中，不要用易过期的数字污染代码注释。

## 11. 测试与依赖

### 11.1 测试

- 每个 bug 修复必须附带能复现问题的最小回归测试；没有回归测试的修复不完整。
- 单元测试优先与实现放在同一模块的 `#[cfg(test)] mod tests`；跨模块和公共行为测试放在 `tests/` 或 `arkanalyzer-tests`。一个测试只验证一个行为，名称写清“场景 + 条件 + 期望”。
- 测试必须确定性、隔离、可重复：不依赖真实网络、当前时间、用户目录、未隔离的环境变量、locale 或 `HashMap` 顺序；临时文件使用独立目录并在结束后清理。
- 覆盖正常路径、边界值、错误路径和公开错误码；`#[should_panic]` 只用于必须 panic 的契约，并使用 `expected` 约束消息，不要用它替代错误返回值测试。
- 涉及 TS 兼容的行为变化，必须按 [testing.md](testing.md) 补充对照用例或明确更新期望；不得为了让测试变绿而盲目重写期望文件。
- 新增 `#[ignore]` 必须说明原因和启用条件；不要让被忽略的测试长期无人处理。涉及 `unsafe`、并发或资源上限的代码应有专门的边界测试。

### 11.2 依赖

- 能用标准库或现有 workspace 依赖解决时不新增依赖；新增依赖必须评审其必要性、许可证、维护活跃度、MSRV、安全公告和二进制体积影响。
- 使用 workspace 统一版本，避免同一依赖出现多个版本；禁止 `*` 版本约束。Cargo.lock 与代码一起提交，依赖升级单独评审并运行完整检查。
- 默认关闭不必要的 feature；启用 feature 时保持最小集合并测试所有受支持组合。不要把平台特定依赖带入通用 crate 的默认构建。

## 12. 评审清单

提交 PR 前逐项检查：

- [ ] `cargo xtask check` 通过；受影响的定向测试通过；公共 API/错误码改动已运行 `cargo xtask check-all` 和相关 parity/native 门禁。
- [ ] 改动聚焦，无无关格式化、死代码、调试输出或被注释掉的代码。
- [ ] 新建 `.rs` 文件已包含 Apache License 2.0 版权与 License 头，年份正确；上游文件的原有版权头未被删除。
- [ ] 名称、类型和模块边界符合本规范；新增抽象有真实用途，没有引入无意义的泛型、trait 或配置层。
- [ ] 可预期失败返回 `Result`，没有新增无依据的 `unwrap`/`expect`/`panic!`；错误码和错误消息保持兼容且有上下文。
- [ ] 没有新增 `#[allow]`；确需的豁免已限定最小作用域并说明原因。
- [ ] 没有新增 `unsafe`；如确需，已封装安全抽象、补齐 `SAFETY`/`# Safety`、边界测试和验证。
- [ ] 公共 API 向后兼容，rustdoc、模块文档和迁移文档已同步更新；公共项无缺失文档。
- [ ] 新行为或 bug 修复有回归测试；测试确定、隔离，parity 期望更新有明确理由。
- [ ] 函数参数不超过 7 个、类型复杂度不超过 250；嵌套深度不超过 4 层、圈复杂度不超过 15、单函数不超过 100 行、新文件不超过 1000 行；超标项已重构或说明豁免。
- [ ] 输出顺序、整数转换、递归深度和资源上限有确定性/安全性保障；性能优化有测量依据。
- [ ] 未把当前 Rust 路径未读取的 TS 模型字段误删；内存布局优化保留全部数据。
- [ ] 依赖变更已说明必要性、许可证、MSRV 和 feature 影响，锁文件已同步。

评审者应优先检查正确性、不变量、错误语义、公共 API 兼容性和可测试性；格式问题交给工具处理，不用人工评论替代 `cargo fmt`。

## 参考资料

- [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/)
- [Rust Style Guide](https://doc.rust-lang.org/style-guide/)
- [The Rust Programming Language](https://doc.rust-lang.org/book/)
- [Clippy Documentation](https://doc.rust-lang.org/clippy/)
- [The Rustonomicon](https://doc.rust-lang.org/nomicon/)
- [Rust Reference: Behavior considered undefined](https://doc.rust-lang.org/reference/behavior-considered-undefined.html)
- 仓库内 [本地检查](local-checks.md)、[架构说明](../architecture/README.md)、[TS 迁移与公共 API 兼容指南](../api/ts-migration-guide.md)、[Node-API 协议](../architecture/napi-protocol.md) 与 [内存优化实践](../memory/practices.md)
