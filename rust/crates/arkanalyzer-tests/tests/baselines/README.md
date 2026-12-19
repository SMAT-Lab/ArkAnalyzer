# TypeScript IR baselines

`tests/save_baseline.rs` rebuilds each fixture with the Rust core and compares
`dump_file_to_ir` against text IR dumped live from the pinned TypeScript oracle
(`--infer 1 --format text`). The `.ir` snapshots are not stored in git.

The oracle comes from `rust/scripts/build-oracle.sh` and `rust/oracle.lock.json`.
Set `ARKANALYZER_ORACLE` to reuse an already built tree. Without Node or a
buildable oracle the test skips, unless `ARKANALYZER_REQUIRE_TS_ORACLE=1`.

Full-corpus comparison, including fixtures outside this list, is
`cargo xtask parity`.

## Exceptions

`lottieModule/@ohos/lottie/index.d.ts` is deliberately not pinned: its
`AnimationEventName` union keeps the declaration order in Rust
(`'enterFrame'|'loopComplete'|'complete'|...`, matching the source) while the
TypeScript core reorders the members (`'complete'|'error'|'enterFrame'|...`).
Both cores normalize union members with the same rule — ascending
`containerSortKey(id) = id < TEMP_TYPE_BASE ? id : -(id - TEMP_TYPE_BASE)` (see
Type.ts containerSortCompare and base/type.rs container_sort_key) — so the
difference comes from the temp type ids themselves: string literal types are
interned in a different order, and the normalized order follows the ids.
Closing this needs type-interning order parity with the TypeScript core, not a
changes to the comparator (see docs/rust/roadmap/roadmap-drift.md).
