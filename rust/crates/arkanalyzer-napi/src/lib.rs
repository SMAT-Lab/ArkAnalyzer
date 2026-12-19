// Copyright (c) 2026 Huawei Device Co., Ltd.
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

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
