# TypeScript IR baselines

Generated from the TypeScript core with `--infer 1 --format text`, one directory
per fixture. `tests/save_baseline.rs` rebuilds the scene with the Rust core and
compares `dump_file_to_ir` byte for byte.

Regenerate with the TS harness (`scripts` live outside the repo in this
environment): dump the fixture to text and copy the `.ir` files here.

Only fixtures whose IR already matches are pinned here; add a directory once the
corresponding `docs/rust/m1-parity-gaps.md` entry is gone.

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
changes to the comparator (see docs/rust/m1-parity-gaps.md, union member order).

## Nested fixtures

Baselines whose fixture keeps files in subdirectories (for example `concurrent`
and `pta`) are skipped for now: the comparison only walks the flat `.ir` files of
a fixture directory and asserts that every one of them is exercised. Supporting
nested layouts needs the baseline path to be derived from the source path, which
is a follow-up.
