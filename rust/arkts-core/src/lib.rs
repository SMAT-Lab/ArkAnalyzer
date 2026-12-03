#[global_allocator]
static GLOBAL_ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

pub mod base;
pub mod common;
pub mod config;
pub mod graph;
pub mod json5;
pub mod model;
pub mod save;
pub mod scene;
pub mod sdk;
pub mod sdk_assets;
pub mod utils;