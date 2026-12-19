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

use arkanalyzer::ArkError;

pub const CODE_NOT_FOUND: &str = "ARK_E_NOT_FOUND";
pub const CODE_LOCK_POISONED: &str = "ARK_E_LOCK_POISONED";
pub const CODE_CONFIG: &str = "ARK_E_CONFIG";
pub const CODE_INTERNAL: &str = "ARK_E_INTERNAL";
pub const CODE_VERSION_MISMATCH: &str = "ARK_E_VERSION_MISMATCH";

pub fn coded_error(code: &str, message: impl Into<String>) -> napi::Error {
    napi::Error::from_reason(format!("{code}: {}", message.into()))
}

pub fn not_found(message: impl Into<String>) -> napi::Error {
    coded_error(CODE_NOT_FOUND, message)
}

pub fn lock_poisoned() -> napi::Error {
    coded_error(CODE_LOCK_POISONED, "scene lock poisoned")
}

pub fn from_ark_error(error: ArkError) -> napi::Error {
    coded_error(error.code(), error.to_string())
}

pub fn guard<T>(label: &str, f: impl FnOnce() -> napi::Result<T>) -> napi::Result<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(result) => result,
        Err(payload) => {
            let detail = payload
                .downcast_ref::<&str>()
                .map(|value| (*value).to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".to_string());
            Err(coded_error(CODE_INTERNAL, format!("{label} panicked: {detail}")))
        }
    }
}
