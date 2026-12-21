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

use std::fmt;

/// Error returned by ArkAnalyzer core operations.
#[derive(Debug)]
#[non_exhaustive]
pub enum ArkError {
    /// Configuration loading or validation failed.
    Config(String),
    /// A file or directory could not be read or written.
    Io(String),
    /// Source parsing failed.
    Parse(String),
    /// The requested operation is not supported.
    Unsupported(String),
    /// A native handle is invalid or no longer valid.
    InvalidHandle(String),
    /// An internal invariant was violated.
    Internal(String),
}

impl ArkError {
    /// Returns the stable machine-readable code (`ARK_E_*`) for this error.
    ///
    /// The codes are part of the public contract and are reused verbatim in
    /// native binding error messages. Treat unknown codes as opaque strings:
    /// new variants and codes may be added without a breaking change.
    pub const fn code(&self) -> &'static str {
        match self {
            ArkError::Config(_) => "ARK_E_CONFIG",
            ArkError::Io(_) => "ARK_E_IO",
            ArkError::Parse(_) => "ARK_E_PARSE",
            ArkError::Unsupported(_) => "ARK_E_UNSUPPORTED",
            ArkError::InvalidHandle(_) => "ARK_E_INVALID_HANDLE",
            ArkError::Internal(_) => "ARK_E_INTERNAL",
        }
    }
}

impl fmt::Display for ArkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArkError::Config(message) | ArkError::Io(message) | ArkError::Parse(message) | ArkError::Unsupported(message) | ArkError::InvalidHandle(message) | ArkError::Internal(message) => {
                f.write_str(message)
            }
        }
    }
}

impl std::error::Error for ArkError {}

/// Result type used by the public API.
pub type Result<T> = std::result::Result<T, ArkError>;
