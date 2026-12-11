# TS 开发者迁移到 Rust：API 稳定性与学习成本

> 读者：从 ArkAnalyzer TypeScript 迁移到 `arkanalyzer` Rust crate 的使用者，以及维护 Rust 公共面的开发者。
> 目标：把迁移成本压到「**只记规则，不记特例**」——命名可机械推导、形态差异收敛成固定模板、记不住的部分交给工具。
> 现状依据：[ts-vs-rust-api.md](ts-vs-rust-api.md) 的逐类对照。

---

## 1. 三条原则

1. **名字只做机械变换，不换动词、不换语序。**
   `getFileSigID` → `get_file_sig_id`，不是 `fetch_signature`；`buildSceneFromProjectDir` → `build_scene_from_project_dir`，不是 `create_scene`。
   一旦允许"换个更 Rust 的说法"，使用者就必须记住两套词汇表。

2. **形态差异收敛成固定模板。**
   TS 的对象图、异常、可空、可变，到 Rust 会变成 ID 回查、`Result`、`Option`、`&mut`。这类差异只有 6 种，套模板即可，不需要逐个方法记。

3. **记不住的部分交给工具，而不是文档。**
   `#[doc(alias)]` 让 rustdoc 搜索 TS 名字能命中；速查表放进 crate 文档；parity 测试防止语义漂移。

---

## 2. 命名规则（可机械推导）

| TS | Rust | 规则 |
|---|---|---|
| `ArkFile` / `Scene` / `Cfg` | `ArkFile` / `Scene` / `Cfg` | 类型名原样保留 |
| `getFileSigID()` | `get_file_sig_id()` | camelCase → snake_case；`ID` 写作 `_id` |
| `buildSceneFromProjectDir()` | `build_scene_from_project_dir()` | 词边界逐个下划线，动词在首位不动 |
| `isDefaultArkClass()` | `is_default_ark_class()` | 布尔前缀 `is_`/`has_` 保留，不改 `default_ark_class()` |
| `setIsGeneratedFlag()` | `set_generated()` | 例外：去掉了 `is…Flag` 包装（见第 5 节） |
| `getSdkArkFiles()` | `get_sdk_files()` | 例外：方法名里的 `Ark` 被省略 |
| 字段 `targetProjectName` | `target_project_name` | 字段一律 `pub` + snake_case |
| `ArkClass.CLASS / STRUCT` | 目前是裸 `u32` 常量 | 缺口：常量模块未导出（第 5 节） |

**判断方法**：把 TS 名字按大写字母切词、全小写、下划线连接，就是 90% 的 Rust 名。剩下 10% 全在第 5 节。

---

## 3. 六个形态模板

### T1 对象 → ID + 回查

TS 模型之间互相持有引用；Rust 只存 id，所有解析都经过 `Scene`。

```ts
const file = cls.getDeclaringArkFile();
const superCls = cls.getSuperClass();
```

```rust
let file = scene.get_file(cls.get_declaring_file_id());
let super_cls = scene.get_class(cls.get_extended_class_sig_ids()[0] as i32);
```

> 遇到 `getDeclaringArkFile`/`getDeclaringArkClass`/`getSuperClass`/`getClass` 这类"返回对象"的 API，先找对应的 `*_id` getter。

### T2 解析需要 registry

凡是「把 id 变成名字/字符串」的方法都多一个 `&Registry` 参数，统一传 `&scene.registry`。

```ts
console.log(cls.getName(), method.getSignature().toString());
```

```rust
println!("{} {}", cls.get_name(&scene.registry), method.get_signature(&scene.registry).unwrap().to_string_repr(&scene.registry));
```

### T3 可空 → Option

TS `null`/`undefined`/`-1` 统一变成 `Option<T>`，用 `?`/`ok_or` 处理，不再有哨兵值。

```ts
const body = method.getBody();
if (body && body.getCfg()) { ... }
```

```rust
let Some(body) = method.get_body() else { return };
let Some(cfg_id) = body.get_cfg() else { return };
```

### T4 异常 → Result

| TS | Rust |
|---|---|
| `throw new Error(...)` | 返回 `ArkError::Config/Io/Parse/...` |
| `try { ... } catch` | `match` 或 `?` |
| 静默忽略 | 显式选择静默入口（`build_scene_from_project_dir`）或严格入口（`try_build_scene_from_project_dir`） |

### T5 集合顺序

TS `Map`/`Set` 保持插入序；Rust 侧统一用 `IndexMap`/`IndexSet`（已如此），不要换成 `HashMap` 以免遍历序变化。

### T6 输出

TS：`new PrinterBuilder(dir).dumpToIR(file)` 直接落盘。
Rust：`dump_file_to_ir(&mut scene, &file)` 返回 `String`，落盘由调用方决定（`std::fs::write`）。

---

## 4. 常用调用速查

| TS | Rust |
|---|---|
| `new Scene()` | `Scene::new()` |
| `scene.buildSceneFromProjectDir(config)` | `scene.build_scene_from_project_dir(&config)` |
| `scene.inferTypes(1)` | `scene.infer_types(1)` |
| `scene.getFiles()` | `scene.get_files()`（都只含项目文件） |
| `scene.getSdkArkFiles()` | `scene.get_sdk_files()` |
| `scene.getFile(id)` / `getClass(id)` / `getMethod(id)` | `get_file(i32)` / `get_class(i32)` / `get_method(u32)` |
| `file.getClasses()` | `file.get_classes(&scene.registry)` |
| `cls.getMethods()` | `cls.get_methods(&scene.registry, false)`（`false` = 不含 generated，与 TS 默认一致） |
| `scene.getMethods()` | `scene.get_methods()`（都含 generated） |
| `cls.getMethodWithName(n)` | `cls.get_method_with_name(&scene.registry, n)` |
| `method.getBody()` / `method.getCfg()` | `method.get_body()` / `scene.cfgs[cfg_id as usize]` |
| `field.getType()` | `field.get_type_id(&scene.registry)` + `type_to_string` |
| `new PrinterBuilder(d).dumpToJson(file)` | `dump_file_to_json(&mut scene, &file)` |
| `scene.dispose()` | `scene.clear()`（语义不同，见第 5 节） |

---

## 5. 已知不一致（需要专门记的部分）

| # | TS | Rust 现状 | 建议 |
|---|---|---|---|
| D1 | `Scene.getMethods()` **包含** generated 方法（内部调用 `getMethods(true)`） | 已对齐：`Scene::get_methods()` 同样包含 generated | ✅ 已修复（2026-12-10），回归测试 `crates/arkanalyzer/tests/scene_methods.rs` |
| D2 | `getAnonymousMethodNumber()` 只读 | `get_anonymous_method_number(&mut self)` 会自增 | 保留旧名并 `deprecated`，改叫 `next_anonymous_method_number` |
| D3 | `getName()` 无参 | `get_name(&reg)` 多一个参数 | 加入 T2 模板；不为此改签名 |
| D4 | `isDefaultArkClass()` 无参 | `is_default_ark_class(&reg)` | 同上 |
| D5 | `setIsGeneratedFlag(v)` | `set_generated(v)` | 保留别名 `doc(alias)`，M5 前不改名 |
| D6 | `ArkClass.CLASS` 等常量 | 裸 `u32`，常量模块未导出 | 导出 `ClassCategory` 枚举或常量模块（对应 roadmap A-编号缺口） |
| D7 | `getCode()` / `getLineStarts()` | 只有字段，且当前构建不填充 | roadmap A6 |
| D8 | `getDeclaringArkFile()` | 需要两跳 | roadmap A2 的便捷方法 |
| D9 | `scene.dispose()` 释放全局单例 | `clear()` 只重置当前场景 | 文档写清差异，不要当成同一操作 |
| D10 | `ArkFile.getAST()` / `export { ts }` | 不可用 | 依赖 AST 的用法保留在 TS 侧 |

> D1 是唯一"同名但结果不同"的项，迁移时最容易踩坑；其余是参数或命名差异，套模板即可。

---

## 6. 四个低成本机制（建议落地）

### M1 `#[doc(alias)]`：让 rustdoc 搜索命中 TS 名字

当前 crate 里 `doc(alias)` 用量为 0。给每个保留 TS 名的方法加别名，成本一行、收益是"搜旧名字就能找到新名字"：

```rust
#[doc(alias = "getFileSigID")]
#[doc(alias = "getFileSignatureID")]
pub fn get_file_sig_id(&self) -> i32 { ... }
```

建议覆盖：所有 `get_*`/`set_*`/`is_*`/`has_*`/`build_*`/`infer_*`/`dump_*` 公共方法。

### M2 速查表进 crate 文档

把第 4 节搬进 `lib.rs` 的 crate 文档（或 `api-reference.md` 顶部），使用者 `cargo doc --open` 第一屏就能看到 TS→Rust 对照，不必翻仓库。

### M3 便捷方法消除"两跳"

对应 roadmap 的 A1–A4：

- `Scene::get_file_by_sig(&FileSignature)`、`get_class_with_name(&str)`、`get_file_by_path(&str)`
- `ArkClass::get_declaring_ark_file(&Scene)`、`ArkMethod::get_declaring_ark_class(&Scene)`
- `Scene::get_type(id) -> Option<TypeData>`
- `ArkMethod::get_cfg(&Scene) -> Option<&Cfg>`

### M4 同名方法的语义断言

每条"同名方法"在小项目上写一条断言（`get_files` 不含 SDK、`get_methods(false)` 不含 generated、`scene.get_methods()` 含 generated、`get_declaring_file_id` 能回查到文件），把"名字相同但语义不同"挡在 CI 里。D1 就是这类测试拦下来的，回归用例见 `crates/arkanalyzer/tests/scene_methods.rs`。

---

## 7. 不要为了"像 TS"做的事

- **不要提供 camelCase 方法**：破坏 Rust 生态工具链（clippy、文档、IDE），且两套命名会长期分叉。
- **不要把 `Registry` 藏进全局单例**：Rust 侧多 `Scene` 并存、`Send + Sync` 都是靠显式传参换来的。
- **不要返回模型引用**：模型存在 canonicalizer 里，用 `&` 暴露会带来生命周期与借用冲突；返回克隆是刻意的取舍。
- **不要用 `-1` 当"没有"**：`Option<T>` 是 T3 模板的核心。
- **不要复制 TS 的重载**：`getFile(sig | id)` 在 Rust 里拆成 `get_file(id)` + `get_file_by_sig(&sig)` 两个名字，比 `impl Trait` 更好猜。

---

## 8. 新增公共 API 的检查清单

1. 名字能否由 TS 名机械推导？不能就登记到第 5 节。
2. 是否需要 `&Registry` / `&mut`？属于 T2 或 D2 类，显式记录。
3. 返回 `Option` 还是 `Result`？对应 T3 / T4。
4. 是否加了 `#[doc(alias = "<TS 名>")]`？
5. 是否有语义断言测试（M4）？
6. 是否同步更新 [api-reference.md](api-reference.md) 与 [ts-vs-rust-api.md](ts-vs-rust-api.md)？
7. 是否破坏已有签名？破坏则走 `#[deprecated]` + 过渡期。
8. 是否进了 prelude（若属于高频入口）？

---

## 9. 落地顺序（与 roadmap 对齐）

1. **M1.4**：便捷方法（M3）——消掉最常见的两跳，收益最高。
2. **M1.6**：`doc(alias)` 全量补齐（M1）+ 速查表进 crate 文档（M2），纯机械、零风险。
3. **M1 末**：语义断言测试（M4）补齐其余同名方法（D1 已修复并有回归用例）。
4. **M5**：常量模块/枚举（D6）、`getCode`（D7）、`deprecated` 旧名清理。
