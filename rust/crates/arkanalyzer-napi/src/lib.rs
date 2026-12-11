//! Node-API bindings for ArkAnalyzer.
//!
//! The addon exposes a handle based view over a single `Scene`: every model
//! object (file, class, method, field, namespace, CFG, statement, value, type)
//! is addressed by an id, while the native side owns the data. TypeScript keeps
//! wrapper objects cached per handle.

mod api;
mod convert;
mod error;
mod handles;
mod shared;

pub use api::body::NativeBody;
pub use api::cfg::{BlockDto, NativeBlock, NativeCfg};
pub use api::class::{DecoratorDto, NativeClass};
pub use api::field::NativeField;
pub use api::file::NativeFile;
pub use api::ir::value_dto;
pub use api::ir::{NativeStmt, NativeType, NativeValue, ValueDto};
pub use api::method::NativeMethod;
pub use api::namespace::NativeNamespace;
pub use api::scene::{BuildTask, NativeScene};
pub use convert::{DiagnosticDto, ExportDto, ImportDto, ParameterDto, PositionDto, SignatureDto, TypeDto};
pub use handles::HandleDto;

use napi_derive::napi;

/// Version of the native ABI exposed by this addon.
pub const NATIVE_API_VERSION: u32 = 1;

#[napi]
pub fn native_api_version() -> u32 {
    NATIVE_API_VERSION
}

/// Fails when the embedding TypeScript layer was built against another ABI.
#[napi(js_name = "assertNativeApiVersion")]
pub fn assert_native_api_version(expected: u32) -> napi::Result<()> {
    if expected == NATIVE_API_VERSION {
        return Ok(());
    }
    Err(error::coded_error(
        error::CODE_VERSION_MISMATCH,
        format!("native addon ABI {NATIVE_API_VERSION} does not match expected {expected}"),
    ))
}
