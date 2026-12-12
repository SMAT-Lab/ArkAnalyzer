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
The difference is stable, not flaky: TypeScript normalizes union members and the
Rust core does not. Port the TypeScript normalization (see
docs/rust/m1-parity-gaps.md, union member order), then add the file back.
