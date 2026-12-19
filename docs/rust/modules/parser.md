# `arkanalyzer-parser`

路径：`rust/crates/arkanalyzer-parser/src/`。

语法前端。不依赖 core，也不知道 `Scene`。crate 根再导出解析入口；其余模块按文件公开。

`scanner` 产 token，`parser` 产 `ParseResult`，`ast` 是节点。core 的 builder 消费这棵树。诊断记不记成构建失败，由 [core 的 scene](core.md#scene) 决定。

<a id="scanner"></a>

## 1. scanner

路径：`scanner.rs`、`scanner_tables.rs`。

### 1.1 特性

把 UTF-16 源码切成 token。关键字和运算符表在 `scanner_tables`，字符分类在 [syntax](#syntax) 的 `character_codes`。扫描结果只给 parser 用，不产出 Scene。

### 1.2 架构

```text
源码 &[u16]
  → Scanner（内部 ScannerState）
  → token kind + TokenFlags
表：KEYWORDS、TOKENS、UNICODE_ES3/ES5/ESNEXT_*
```

`CommentDirective` 记录注释指令的位置。scanner 不建 AST。

### 1.3 关键接口

```rust
pub struct Scanner;
pub struct ScannerState;
pub struct CommentDirective;

pub const KEYWORDS: &[(&str, u16)];
pub const TOKENS: &[(&str, u16)];
```

<a id="parser"></a>

## 2. parser

路径：`parser.rs`。

### 2.1 特性

对外解析入口。`parse*` 丢掉诊断，只返回 `(Arena, NodeId)`。`*_result` 保留 `ParseDiagnostic`（起止位置、稳定 `code`、消息）。ArkTS 组件、自定义组件、styles、extend 从 full options 传入。

源文本在入口编成 UTF-16。解析结束后 `fixup_parent_references`。

### 2.2 架构

```text
parse / parse_with_options / parse_with_full_options
  → *_result
  → Parser::new + set_ets_options + parse_source_file
  → ParseResult { arena, root, diagnostics }
```

`Parser` 自己持有 arena、scanner、ETS 组件表和诊断缓冲。它不调用 core。

### 2.3 关键接口

```rust
pub struct ParseDiagnostic { pub start: u32, pub end: u32, pub code: &'static str, pub message: &'static str }
pub struct ParseResult { pub arena: Arena, pub root: NodeId, pub diagnostics: Vec<ParseDiagnostic> }
pub struct EtsOptions { pub components: Vec<String>, pub custom_component: String, pub styles_type: String, pub extend_components: Vec<(String, String)> }

pub fn parse(file_name: &str, text: &str, language_version: u32, script_kind: u32) -> (Arena, NodeId);
pub fn parse_with_options(..., components: Vec<String>, custom_component: String) -> (Arena, NodeId);
pub fn parse_with_options_result(...) -> ParseResult;
pub fn parse_with_full_options(..., ets_options: EtsOptions) -> (Arena, NodeId);
pub fn parse_with_full_options_result(...) -> ParseResult;
pub fn serialize_node_text(arena: &Arena, id: NodeId, text: &[u16]) -> String;
```

`ParseResult::into_parts(self) -> (Arena, NodeId)`。

<a id="ast"></a>

## 3. ast

路径：`ast.rs`、`factory.rs`、`for_each_child.rs`。

### 3.1 特性

parser 自己的 AST，用来建 IR。它不冒充 `ohos-typescript` 的 `ts.SourceFile`。TS 的 `ArkFile.getAST()` 仍在 TS 侧懒解析。

节点字段是 `(名字, FieldValue)` 列表，不是固定结构体。子节点遍历表在 `FOR_EACH_CHILD`。

### 3.2 架构

```text
factory::create_*  → Arena 分配 NodeId
Node.fields        → FieldValue::{Node, Nodes, Str, Num, Int, Bool}
for_each_child     → 按 SyntaxKind 列出子字段
```

### 3.3 关键接口

```rust
pub type NodeId = usize;
pub enum FieldValue { Node(Option<NodeId>), Nodes(Vec<NodeId>), Str(String), Num(f64), Int(i64), Bool(bool) }
pub struct Node { pub kind: u16, pub pos: u32, pub end: u32, pub flags: u32, pub parent: Option<NodeId>, /* fields */ }
pub struct Arena { pub nodes: Vec<Node> }

impl Node {
    pub fn field(&self, name: &str) -> Option<&FieldValue>;
    pub fn node_field(&self, name: &str) -> Option<NodeId>;
    pub fn nodes_field(&self, name: &str) -> Vec<NodeId>;
}

pub fn create_node(arena: &mut Arena, kind: u16, pos: u32, end: u32) -> NodeId;
pub fn create_identifier(...);
pub fn set_node_field(...);
pub const FOR_EACH_CHILD: &[(u16, &[(&str, bool)])];
```

<a id="syntax"></a>

## 4. syntax

路径：种类与 flag 文件。

### 4.1 特性

语法种类和位标志。没有 Scene，也不做类型推导。`character_codes` 给 scanner 做字符分类，`utilities` 判断修饰符、装饰器和若干表达式种类。

### 4.2 架构

每个 flag 文件是一个 newtype：`SyntaxKind(u16)`、`TokenFlags(u32)`、`NodeFlags(u32)`、`ModifierFlags(u32)`、`EtsFlags(u32)`、`CharacterCodes(u32)`。

### 4.3 关键接口

```rust
pub struct SyntaxKind(pub u16);
pub struct TokenFlags(pub u32);
pub struct NodeFlags(pub u32);
pub struct ModifierFlags(pub u32);
pub struct EtsFlags(pub u32);
pub struct CharacterCodes(pub u32);

pub fn is_modifier_kind(kind: u16) -> bool;
pub fn get_decorators(arena: &Arena, node: NodeId) -> Vec<NodeId>;
pub fn get_modifiers(arena: &Arena, node: NodeId) -> Vec<NodeId>;
pub fn get_text(arena: &Arena, node: NodeId, text: &[u16]) -> String;
```

<a id="text"></a>

## 5. text

路径：`text.rs`、`serialize.rs`。

### 5.1 特性

按位置从 UTF-16 源码切片，并计算行表。`serialize` 把 AST 写成可对比文本，黄金测试用它和 TS parser 对齐。

从 IR 打回 ArkTS 源码不在这里，在 [core 的 save](core.md#save) 的 `source_printer`。

### 5.2 架构

`text` 是无状态函数。`serialize(arena, root, text)` 按节点递归写出。行号用 `compute_line_starts` 的 `Vec<u32>`。

### 5.3 关键接口

```rust
pub fn substring(text: &[u16], start: usize, end: usize) -> String;
pub fn compute_line_starts(text: &[u16]) -> Vec<u32>;
pub fn compute_line_and_character_of_position(line_starts: &[u32], position: u32) -> (usize, u32);
pub fn skip_trivia(text: &[u16], pos: usize, stop_after_line_break: bool, stop_at_comments: bool, in_jsdoc: bool) -> usize;
pub fn get_leading_comment_ranges(text: &[u16], pos: usize) -> Vec<CommentRange>;
pub fn get_trailing_comment_ranges(text: &[u16], pos: usize) -> Vec<CommentRange>;
pub fn keyword_lookup(text: &str) -> Option<u16>;
pub fn serialize(arena: &Arena, root: NodeId, text: &[u16]) -> String;
```

<a id="script"></a>

## 6. script

路径：`script_kind.rs`、`script_target.rs`、`language_variant.rs`。

### 6.1 特性

区分脚本种类、编译目标和语言变体（TS / ArkTS）。`parse_with_options` 用 `language_version` 与 `script_kind` 选择扫描和语法分支。

扩展名到语言的映射在 [core 的 utils](core.md#utils) 的 `file_utils`，不在 parser。

### 6.2 架构

三个 newtype，数值与 TS 枚举对齐，parser 只读这些整数。

### 6.3 关键接口

```rust
pub struct ScriptKind(pub u32);
pub struct ScriptTarget(pub u32);
pub struct LanguageVariant(pub u32);
```
