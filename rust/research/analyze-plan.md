# Rust migration plan: aa-rust-poc (TypeScript/JavaScript)

2 packages, 254 source files (69689 lines), 558 test files, 0 UI files, grouped into 50 units.

| Ready | Caution | Blocked | Keep in source language |
| ---: | ---: | ---: | ---: |
| 5 | 42 | 3 | 0 |

> 6 files had parse errors; their units are marked caution.

## Start here

Best first ports: safe to port (readiness) and worth porting (loops and string work, tests, size).

| # | Unit | Lines | Priority | Readiness | Tests | Bridge | Main risks |
| ---: | --- | ---: | ---: | ---: | ---: | --- | --- |
| 1 | `script/` | 174 | 61 | 83 | 0 | napi-rs | String offsets and slicing (1); Async and promises (5); Insertion-ordered maps and object keys (2) |
| 2 | `src/save/` | 578 | 59 | 54 | 1 | napi-rs | String offsets and slicing (14); Class inheritance (8); Insertion-ordered maps and object keys (3) |
| 3 | `packages/cxx-ast-parser/ts/` | 616 | 37 | 56 | 0 | napi-rs | Regexes built at runtime (1); Insertion-ordered maps and object keys (2); Callback-shaped APIs (2) |

### `script/`

174 lines in 5 files, wave 2, priority 61, readiness 83, bridge **napi-rs**.

- Imports `script/cpp/`, `script/shared/`: port them first, or port them together.
- String offsets and slicing x1: `script/ohosTypescriptVendorFiles.js:55`
- Async and promises x5: `script/npmInstall.js:61`, `script/npmInstall.js:63`, `script/npmInstall.js:73`
- Insertion-ordered maps and object keys x2: `script/ohosTypescriptVendorFiles.js:18`, `script/ohosTypescriptVendorFiles.js:20`
- State outside the arguments (globals, environment) x1: `script/vendorOhosTypescript.js:52`
- JSON round-trips x2: `script/npmInstall.js:49`, `script/npmInstall.js:57`
- Exceptions x1: `script/npmInstall.js:78`

### `src/save/`

578 lines in 7 files, wave 1, priority 59, readiness 54, bridge **napi-rs**.

- Import cycle with src/callgraph/pointerAnalysis/plugins/, src/callgraph/pointerAnalysis/context/, src/transformer/, src/statistics/, src/frontend/cppFrontend/, src/frontend/common/, src/frontend/arktsFrontend/, src/frontend/cppFrontend/inference/, src/frontend/cppFrontend/graph/builder/, src/frontend/cppFrontend/model/builder/, src/frontend/cppFrontend/common/, src/core/inference/arkts/, src/core/inference/abc/, src/core/inference/, src/frontend/, src/core/dataflow/, src/VFG/builder/, src/save/source/, src/core/graph/builder/, src/core/model/builder/, src/save/json/, src/save/base/, src/save/arkir/, src/VFG/, src/index.ts, src/frontend/cppFrontend/base/, src/utils/, src/core/graph/, src/core/common/, src/core/base/, src/callgraph/model/builder/, src/callgraph/algorithm/, src/callgraph/pointerAnalysis/, src/callgraph/common/, src/callgraph/model/, src/Scene.ts, src/core/model/, src/Config.ts: port them together.
- Imports `src/Scene.ts`, `src/callgraph/model/`, `src/core/common/`, `src/core/graph/`, `src/core/model/`, `src/save/arkir/`, `src/save/base/`, `src/save/json/`, `src/save/source/`: port them first, or port them together.
- 1 test file imports it directly.
- String offsets and slicing x14: `src/save/ArkStream.ts:63`, `src/save/DotPrinter.ts:60`, `src/save/GraphPrinter.ts:25`
- Class inheritance x8: `src/save/ArkStream.ts:81`, `src/save/CGJsonPrinter.ts:20`, `src/save/DotPrinter.ts:27`
- Insertion-ordered maps and object keys x3: `src/save/DotPrinter.ts:69`, `src/save/GraphPrinter.ts:97`, `src/save/ViewTreePrinter.ts:52`
- JSON round-trips x1: `src/save/CGJsonPrinter.ts:43`

### `packages/cxx-ast-parser/ts/`

616 lines in 4 files, wave 0, priority 37, readiness 56, bridge **napi-rs**.

- 1 npm dependency not in the crate table: check it by hand.
- 5 imports use aliases or virtual modules and were not followed.
- Import cycle with packages/cxx-ast-parser/ts/serialization/, packages/cxx-ast-parser/ts/napi/: port them together.
- Imports `packages/cxx-ast-parser/ts/napi/`, `packages/cxx-ast-parser/ts/serialization/`: port them first, or port them together.
- No tests found: write characterization tests against the original code first.
- Regexes built at runtime x1: `packages/cxx-ast-parser/ts/astUtils.ts:112`
- Insertion-ordered maps and object keys x2: `packages/cxx-ast-parser/ts/astParser.ts:167`, `packages/cxx-ast-parser/ts/astUtils.ts:37`
- Callback-shaped APIs x2: `packages/cxx-ast-parser/ts/CxxAstFlatInfo.ts:58`, `packages/cxx-ast-parser/ts/CxxAstFlatInfo.ts:200`
- State outside the arguments (globals, environment) x2: `packages/cxx-ast-parser/ts/CxxAstFlatInfo.ts:101`, `packages/cxx-ast-parser/ts/astParser.ts:113`
- Class inheritance x1: `packages/cxx-ast-parser/ts/CxxAstFlatInfo.ts:29`
- Exceptions x16: `packages/cxx-ast-parser/ts/CxxAstFlatInfo.ts:96`, `packages/cxx-ast-parser/ts/CxxAstFlatInfo.ts:109`, `packages/cxx-ast-parser/ts/CxxAstFlatInfo.ts:113`
- Number semantics x6: `packages/cxx-ast-parser/ts/astParser.ts:122`, `packages/cxx-ast-parser/ts/astParser.ts:123`, `packages/cxx-ast-parser/ts/astParser.ts:124`
- JSON round-trips x1: `packages/cxx-ast-parser/ts/astParser.ts:149`

## Order by package

Packages come after the workspace packages they use. Inside a package, port by wave: a unit's imports are in earlier waves.

### 1. arkanalyzer (`.`, node, 558 test files)

| Wave | Unit | Status | Lines | Readiness | Bridge | Main risks |
| ---: | --- | --- | ---: | ---: | --- | --- |
| 0 | `script/shared/` | caution | 32 | 96 | napi-rs | State outside the arguments (globals, environment) (2); Exceptions (2) |
| 0 | `src/frontend/cppFrontend/utils/` | caution | 695 | 46 | napi-rs | String offsets and slicing (4); Regex features the `regex` crate lacks (3) |
| 1 | `src/VFG/builder/` | caution | 106 | 100 | napi-rs | Insertion-ordered maps and object keys (2); Dynamic typing (1) |
| 1 | `src/callgraph/model/builder/` | caution | 92 | 100 | napi-rs | - |
| 1 | `src/VFG/` | caution | 84 | 99 | napi-rs | Class inheritance (3); Insertion-ordered maps and object keys (1) |
| 1 | `src/frontend/cppFrontend/` | caution | 38 | 99 | napi-rs | Exceptions (1) |
| 1 | `src/index.ts` | ready | 102 | 97 | napi-rs | - |
| 1 | `src/save/arkir/` | caution | 325 | 95 | napi-rs | Class inheritance (5) |
| 1 | `src/frontend/cppFrontend/inference/` | caution | 266 | 89 | napi-rs | Class inheritance (9) |
| 1 | `src/core/inference/abc/` | caution | 270 | 88 | napi-rs | Class inheritance (7) |
| 1 | `src/frontend/arktsFrontend/` | caution | 137 | 81 | napi-rs | State outside the arguments (globals, environment) (7); Insertion-ordered maps and object keys (2) |
| 1 | `src/core/dataflow/` | caution | 225 | 80 | napi-rs | Insertion-ordered maps and object keys (10); Callback-shaped APIs (8) |
| 1 | `src/core/inference/arkts/` | caution | 338 | 79 | napi-rs | String offsets and slicing (1); Class inheritance (11) |
| 1 | `src/transformer/` | caution | 272 | 79 | napi-rs | String offsets and slicing (2); Insertion-ordered maps and object keys (18) |
| 1 | `src/Config.ts` | caution | 327 | 77 | napi-rs | Insertion-ordered maps and object keys (3); Dynamic typing (1) |
| 1 | `src/save/base/` | caution | 342 | 73 | napi-rs | String offsets and slicing (2); Insertion-ordered maps and object keys (3) |
| 1 | `src/callgraph/pointerAnalysis/context/` | caution | 336 | 72 | napi-rs | String offsets and slicing (2); Callback-shaped APIs (5) |
| 1 | `src/callgraph/model/` | caution | 431 | 65 | napi-rs | Insertion-ordered maps and object keys (13); Class inheritance (3) |
| 1 | `src/callgraph/common/` | caution | 223 | 61 | napi-rs | String offsets and slicing (25); Class inheritance (3) |
| 1 | `src/Scene.ts` | caution | 953 | 58 | napi-rs | Insertion-ordered maps and object keys (16); Callback-shaped APIs (1) |
| 1 | `src/save/json/` | caution | 1422 | 58 | napi-rs | Dynamic typing (8); Class inheritance (1) |
| 1 | `src/frontend/` | caution | 886 | 57 | napi-rs | String offsets and slicing (9); Insertion-ordered maps and object keys (9) |
| 1 | `src/frontend/cppFrontend/base/` | caution | 1242 | 55 | napi-rs | Class inheritance (38); Exceptions (2) |
| 1 | `src/save/` | ready | 578 | 54 | napi-rs | String offsets and slicing (14); Class inheritance (8) |
| 1 | `src/callgraph/pointerAnalysis/plugins/` | caution | 1172 | 51 | napi-rs | String offsets and slicing (3); Insertion-ordered maps and object keys (19) |
| 1 | `src/callgraph/algorithm/` | caution | 1222 | 48 | napi-rs | String offsets and slicing (1); Insertion-ordered maps and object keys (26) |
| 1 | `src/frontend/common/` | caution | 1305 | 35 | napi-rs | String offsets and slicing (7); Regex features the `regex` crate lacks (1) |
| 1 | `src/statistics/` | caution | 561 | 35 | napi-rs | Intl and locale-aware strings (27); Date parsing (8) |
| 1 | `src/core/inference/` | caution | 1198 | 33 | napi-rs | Class inheritance (19); Dynamic typing (10) |
| 1 | `script/cpp/` | blocked | 1508 | 22 | napi-rs | Regex features the `regex` crate lacks (4); String offsets and slicing (2) |
| 1 | `src/core/graph/` | caution | 1511 | 15 | napi-rs | String offsets and slicing (7); Insertion-ordered maps and object keys (39) |
| 1 | `src/save/source/` | caution | 2217 | 11 | napi-rs | String offsets and slicing (4); Regex features the `regex` crate lacks (1) |
| 1 | `src/frontend/cppFrontend/graph/builder/` | caution | 2711 | 3 | napi-rs | String offsets and slicing (20); Insertion-ordered maps and object keys (16) |
| 1 | `src/callgraph/pointerAnalysis/` | caution | 3158 | 0 | napi-rs | Regexes built at runtime (1); Insertion-ordered maps and object keys (78) |
| 1 | `src/core/base/` | caution | 4816 | 0 | napi-rs | Class inheritance (70); Callback-shaped APIs (37) |
| 1 | `src/core/common/` | caution | 11019 | 0 | napi-rs | String offsets and slicing (30); Regex features the `regex` crate lacks (1) |
| 1 | `src/core/graph/builder/` | caution | 4595 | 0 | napi-rs | String offsets and slicing (27); Insertion-ordered maps and object keys (57) |
| 1 | `src/core/model/` | caution | 4919 | 0 | napi-rs | String offsets and slicing (12); Insertion-ordered maps and object keys (28) |
| 1 | `src/core/model/builder/` | caution | 3152 | 0 | napi-rs | Regex features the `regex` crate lacks (5); String offsets and slicing (4) |
| 1 | `src/frontend/cppFrontend/common/` | caution | 6376 | 0 | napi-rs | String offsets and slicing (21); Regex features the `regex` crate lacks (2) |
| 1 | `src/frontend/cppFrontend/model/builder/` | caution | 2273 | 0 | napi-rs | String offsets and slicing (23); Regex features the `regex` crate lacks (8) |
| 1 | `src/utils/` | caution | 3762 | 0 | napi-rs | String offsets and slicing (13); Regex features the `regex` crate lacks (4) |
| 2 | `script/` | ready | 174 | 83 | napi-rs | String offsets and slicing (1); Async and promises (5) |
| 2 | `src/pass/` | caution | 391 | 80 | napi-rs | Dynamic typing (5); Insertion-ordered maps and object keys (4) |
| 2 | `src/cli/commands/` | blocked | 523 | 66 | napi-rs | String offsets and slicing (2); Regex features the `regex` crate lacks (1) |
| 3 | `src/cli/` | ready | 31 | 99 | napi-rs | Async and promises (2); JSON round-trips (1) |
| 3 | `src/pass/validators/` | caution | 353 | 83 | napi-rs | Class inheritance (10); Insertion-ordered maps and object keys (5) |

### 2. @arkanalyzer/cxx-ast-parser (`packages/cxx-ast-parser`, node, 0 test files)

| Wave | Unit | Status | Lines | Readiness | Bridge | Main risks |
| ---: | --- | --- | ---: | ---: | --- | --- |
| 0 | `packages/cxx-ast-parser/ts/napi/` | blocked | 38 | 84 | napi-rs | Dynamic code (eval, code built at runtime, computed import) (1); Callback-shaped APIs (3) |
| 0 | `packages/cxx-ast-parser/ts/serialization/` | caution | 366 | 80 | napi-rs | Callback-shaped APIs (2); Exceptions (2) |
| 0 | `packages/cxx-ast-parser/ts/` | ready | 616 | 56 | napi-rs | Regexes built at runtime (1); Insertion-ordered maps and object keys (2) |

## npm dependencies

| Package | Units | Rust | Fit | Note |
| --- | ---: | --- | --- | --- |
| `ohos-typescript` | 10 | ? | unknown |  |
| `flatbuffers` | 2 | ? | unknown |  |
| `log4js` | 1 | ? | unknown |  |
| `commander` | 3 | clap | partial | clap is strict; minimist and yargs accept what clap rejects: record the argument shapes your CLI really gets. |

## Blocked

- `packages/cxx-ast-parser/ts/napi/`: Uses dynamic code (eval, code built at runtime or computed imports).
- `script/cpp/`: Uses dynamic code (eval, code built at runtime or computed imports).
- `src/cli/commands/`: Uses dynamic code (eval, code built at runtime or computed imports).

## Risk guide

- **String offsets and slicing** (High): Rust slices strings at UTF-8 byte offsets that fall on character boundaries. Convert offsets from the source's indexing units as needed and test with non-ASCII text.
- **Regex features the `regex` crate lacks** (High): Lookaround, backreferences and the `y` flag are not in the `regex` crate. Use `fancy-regex` for those patterns, or rewrite them, and test them on non-ASCII text: `\w`, `\b` and case-insensitive matching differ between engines even where a pattern compiles. JS `/i` without `u` never matches a non-ASCII letter to an ASCII one, Rust `(?i)` does (`ſ` matches `s`, the Kelvin sign `K` matches `k`): write `(?i-u)` or compare with `eq_ignore_ascii_case`.
- **Regexes built at runtime** (High): Patterns come from data or config, in the original language's regex syntax. Rust regex syntax differs, so user-visible behavior can change. Pin it with tests on real patterns.
- **Dynamic code (eval, code built at runtime, computed import)** (High): eval, code built and run at runtime, and computed imports have no Rust equivalent. Keep this part in the original language or replace it with an explicit registry.
- **Dynamic typing** (Medium): Values whose shape is checked at runtime need an explicit Rust enum or `serde_json::Value`.
- **Insertion-ordered maps and object keys** (Medium): JS Map, Set and object keys keep insertion order. `HashMap` does not: use `indexmap` wherever order reaches output. With serde_json's `preserve_order`, `Map::remove` swaps the last key into the hole: use `shift_remove` for JS `delete`. Sort with `js::sort` when a comparator can return NaN: the order then depends on V8's algorithm.
- **Exceptions** (Low): Represent source exceptions with `Result`. Preserve the original exception type and message when errors cross the bridge.
- **Async and promises** (Medium): Promises become futures. Bridge with napi-rs `async fn` or `wasm-bindgen-futures`, or keep the async shell in JS and port the sync core.
- **Generators** (Medium): Lazy generators become iterators, or return a collected Vec across the bridge.
- **Class inheritance** (Medium): Class hierarchies become traits plus composition; `instanceof` checks become enums.
- **Reflection and prototypes** (Medium): Proxy, Reflect, Symbol and prototype tricks need a redesign, not a translation.
- **Callback-shaped APIs** (Medium): Function-typed parameters and methods cross the bridge on every call. Keep boundaries coarse: pass data in, get data out.
- **Number semantics** (Low): JS numbers are f64; bitwise ops truncate to i32; parseInt is lenient. Pick Rust integer types deliberately. Printing differs: `${n}` gives `1e+21`, `1e-7` and `0` for -0 where Rust's `{}` does not, so use `js::number_to_string`. `Math.round` rounds halves up (-2.5 gives -2), Rust's `round` away from zero: use `js::math_round`. `toFixed` rounds exact halves up ((2.5).toFixed(0) is "3"), Rust's `{:.0}` to even.
- **JSON round-trips** (Low): JSON.stringify key order and number formatting must match `serde_json` output if the result is user-visible.
- **Clock and random numbers** (Low): Results that depend on the time or on random numbers differ on every run, so a plain recording cannot pin them down. Record with `record --pin-clock` (TS/JS with the napi bridge, Python): `Date.now()`, `new Date()` and `Math.random` (`time.time`, `datetime.now` and `random`) then return fixed values during record, diff and gate, and the port reads the same ones from `src/port/pinned.rs` (`now_ms()`, `random()`, a documented mulberry32). Or pass the time and the seed in as parameters.
- **Intl and locale-aware strings** (High): `Intl.Segmenter`, `Intl.Collator`, `normalize` and the `toLocale*` methods run on the engine's ICU data. ICU4X (`icu_segmenter`, `icu_collator`, `icu_normalizer`) covers them, but engines still differ at the edges: V8 splits a katakana compound such as "ドラゴンクエスト" with its CJK dictionary where ICU4X keeps it whole. Record CJK, Thai and accented inputs, and list a difference you accept in `known-diffs.jsonl`.
- **Date parsing** (High): `Date.parse` and `new Date(string)` accept implementation-defined formats: V8 takes `Wed, 25 Nov 2026 10:00:00 GMT`, `May 1, 21` and `Wed Sep 1 2021 08:43:51 (Coordinated Universal Time)`, rolls `2026-02-30` over to 2 March, and reads a date-time without a zone in local time. No crate parses the same set. Port the formats the data really holds, and test them with a generator of date strings, not only the recorded cases: dates inside other encodings rarely come out of `record` or `fuzz`.
- **State outside the arguments (globals, environment)** (Medium): A function that reads or changes a module, package or global variable, or reads the environment, does not depend on its arguments alone: a port owns a second copy of the variable (other code of the source module no longer sees its changes) and a recording holds this machine's value. `bridge` keeps such an export in the source language; port it together with the state, or pass the state in as a parameter.

## Whole app

Shape: **cli**.

| Entry point | Kind | Found from |
| --- | --- | --- |
| arkanalyzer: `lib/cli/cli.js` | cli | package.json `bin` |
| `src/cli/cli.ts` | cli | `#!/usr/bin/env node` at src/cli/cli.ts:1 |

### Every dependency

| Dependency | Declared | Used by | Rust | Fit | Note |
| --- | --- | --- | --- | --- | --- |
| `ohos-typescript` | no | 10 | ? | unknown |  |
| `flatbuffers` | yes | 2 | ? | unknown |  |
| `log4js` | yes | 1 | ? | unknown |  |
| `commander` | yes | 3 | clap | partial | clap is strict; minimist and yargs accept what clap rejects: record the argument shapes your CLI really gets. |

### Pieces, in port order

- wave 0: `packages/cxx-ast-parser/ts/`, `packages/cxx-ast-parser/ts/napi/`, `packages/cxx-ast-parser/ts/serialization/`, tangled: one piece (1020 lines)
- wave 0: `script/shared/` (32 lines)
- wave 0: `src/frontend/cppFrontend/utils/` (695 lines)
- wave 1: `script/cpp/` (1508 lines)
- wave 1: `src/Config.ts`, `src/Scene.ts`, `src/VFG/`, `src/VFG/builder/`, `src/callgraph/algorithm/`, `src/callgraph/common/`, `src/callgraph/model/`, `src/callgraph/model/builder/`, `src/callgraph/pointerAnalysis/`, `src/callgraph/pointerAnalysis/context/`, `src/callgraph/pointerAnalysis/plugins/`, `src/core/base/`, `src/core/common/`, `src/core/dataflow/`, `src/core/graph/`, `src/core/graph/builder/`, `src/core/inference/`, `src/core/inference/abc/`, `src/core/inference/arkts/`, `src/core/model/`, `src/core/model/builder/`, `src/frontend/`, `src/frontend/arktsFrontend/`, `src/frontend/common/`, `src/frontend/cppFrontend/`, `src/frontend/cppFrontend/base/`, `src/frontend/cppFrontend/common/`, `src/frontend/cppFrontend/graph/builder/`, `src/frontend/cppFrontend/inference/`, `src/frontend/cppFrontend/model/builder/`, `src/index.ts`, `src/save/`, `src/save/arkir/`, `src/save/base/`, `src/save/json/`, `src/save/source/`, `src/statistics/`, `src/transformer/`, `src/utils/`, tangled: one piece (64962 lines)
- wave 2: `script/` (174 lines)
- wave 2: `src/cli/commands/` (523 lines)
- wave 2: `src/pass/` (391 lines)
- wave 3: `src/cli/` (31 lines)
- wave 3: `src/pass/validators/` (353 lines)

### Decisions for the user

**D1** (shape): The app is a cli, entered through arkanalyzer (lib/cli/cli.js), src/cli/cli.ts. Port every entry point, in that shape?

> Yes: a clap front door (`app front-door`) takes every command over first

**D2** (blocked packages/cxx-ast-parser/ts/napi/): packages/cxx-ast-parser/ts/napi/ is blocked: Uses dynamic code (eval, code built at runtime or computed imports). Rework that part in Rust, or keep the unit outside?

> Research the blocker first; then port it with the piece that uses it

**D3** (blocked script/cpp/): script/cpp/ is blocked: Uses dynamic code (eval, code built at runtime or computed imports). Rework that part in Rust, or keep the unit outside?

> Research the blocker first; then port it with the piece that uses it

**D4** (blocked src/cli/commands/): src/cli/commands/ is blocked: Uses dynamic code (eval, code built at runtime or computed imports). Rework that part in Rust, or keep the unit outside?

> Research the blocker first; then port it with the piece that uses it

**D5** (dependency ohos-typescript): Which crate replaces ohos-typescript (used by 10 units)?

> Research it against primary sources into rust/research/ohos-typescript.md before porting what uses it

**D6** (dependency flatbuffers): Which crate replaces flatbuffers (used by 2 units)?

> Research it against primary sources into rust/research/flatbuffers.md before porting what uses it

**D7** (dependency log4js): Which crate replaces log4js (used by 1 unit)?

> Research it against primary sources into rust/research/log4js.md before porting what uses it

**D8** (dependency commander): commander maps to clap only in part (used by 3 units; clap is strict; minimist and yargs accept what clap rejects: record the argument shapes your CLI really gets). Use it?

> Use clap, and record cases for the behavior it does not cover

**D9** (tangled units): packages/cxx-ast-parser/ts/, packages/cxx-ast-parser/ts/napi/, packages/cxx-ast-parser/ts/serialization/ import each other (1020 lines). Port them as one piece?

> Yes: one piece in wave 0, no glue between its parts

**D10** (tangled units): src/Config.ts, src/Scene.ts, src/VFG/, src/VFG/builder/, src/callgraph/algorithm/, src/callgraph/common/, src/callgraph/model/, src/callgraph/model/builder/, src/callgraph/pointerAnalysis/, src/callgraph/pointerAnalysis/context/, src/callgraph/pointerAnalysis/plugins/, src/core/base/, src/core/common/, src/core/dataflow/, src/core/graph/, src/core/graph/builder/, src/core/inference/, src/core/inference/abc/, src/core/inference/arkts/, src/core/model/, src/core/model/builder/, src/frontend/, src/frontend/arktsFrontend/, src/frontend/common/, src/frontend/cppFrontend/, src/frontend/cppFrontend/base/, src/frontend/cppFrontend/common/, src/frontend/cppFrontend/graph/builder/, src/frontend/cppFrontend/inference/, src/frontend/cppFrontend/model/builder/, src/index.ts, src/save/, src/save/arkir/, src/save/base/, src/save/json/, src/save/source/, src/statistics/, src/transformer/, src/utils/ import each other (64962 lines). Port them as one piece?

> Yes: one piece in wave 1, no glue between its parts

