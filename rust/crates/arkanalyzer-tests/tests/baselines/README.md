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
`AnimationEventName` union is emitted in a different member order by the Rust
core (`'enterFrame'|'loopComplete'|...`) than by the TypeScript core
(`'complete'|'error'|...`). The order follows type-id allocation, which is not
stable yet, so pinning it would make the suite flaky. Fix the ordering first
(see docs/rust/m1-parity-gaps.md, union member order), then add the file back.
