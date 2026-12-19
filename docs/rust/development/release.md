# 发布

## 当前状态（2026-12-16）

本轮**不发布** crates.io：只跑 dry-run 演练，不打 `rust-v*` tag，npm 侧等凭证确认后再定 beta 形态
（单 fat 包 vs per-platform 子包，见 [roadmap.md](../roadmap/roadmap.md) 11.2-2）。原因：缺 `CARGO_REGISTRY_TOKEN`，
且公共 API 尚未按白名单冻结（roadmap 11.1 D4 / D5，ADR-013 / ADR-014）。

演练命令（不产生远端副作用）：

```bash
cargo publish --dry-run -p arkanalyzer-parser
cargo publish --dry-run -p arkanalyzer-core
cargo publish --dry-run -p arkanalyzer
```

## 发布顺序

1. `arkanalyzer-parser`
2. `arkanalyzer-core`
3. `arkanalyzer`
4. npm 原生包（`arkanalyzer-napi` 构建产物）
5. npm 主包 `arkanalyzer`

`arkanalyzer-napi` 不发布到 crates.io，只随 npm 平台包分发。

## crates.io 发布内容

crates.io 接收的是 `cargo package` 生成的 `.crate` 源码包，不是编译产物：

- Rust 源码
- `Cargo.toml`（规范化后的版本）
- `Cargo.lock`
- README、LICENSE、examples、tests
- crate 内的 `assets/sdk/*.d.ts`

不会上传 `.rlib`、`.so`、`.dylib`、`.node` 或可执行文件。`cargo publish` 的本地 verify 构建只用于校验，不会把产物上传。

## 自动化流水线

工作流：[`.github/workflows/crates-publish.yml`](../../../.github/workflows/crates-publish.yml)

- `push` tag `rust-v*`（例如 `rust-v0.1.0-beta.1`）：自动按依赖顺序发布。
- `workflow_dispatch`：`publish=false` 只做测试和 parser dry-run；`publish=true` 执行发布。
- 需要仓库 Secret：`CARGO_REGISTRY_TOKEN`。
- 每个 crate 发布后轮询 crates.io index，等待 `cargo info` 可见后再发布下一个，避免依赖尚未进入 index。

## 发布前检查

```bash
cargo test --workspace --locked
cargo publish --dry-run -p arkanalyzer-parser
cargo publish --dry-run -p arkanalyzer-core
cargo publish --dry-run -p arkanalyzer
```

`arkanalyzer-core` / `arkanalyzer` 的 dry-run 需要 `arkanalyzer-parser` 已发布到 crates.io；首次发布按顺序执行即可。

- 每次破坏性改动逐条登记在 [ts-migration-guide.md](../api/ts-migration-guide.md) 第 11 节（0.1.0-beta.5 尚未发布，本轮未单独 bump 版本，也未加 deprecated 过渡）。
