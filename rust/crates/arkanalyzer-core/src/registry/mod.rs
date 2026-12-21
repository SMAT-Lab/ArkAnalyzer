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

mod canonicalize;
mod signatures;
mod store;
pub mod type_ids;
mod types;

pub use canonicalize::signature_canonicalizer::{SignatureCanonicalizer, SignatureModelCanonicalizer};
pub use canonicalize::temp_signature_canonicalizer::{TempShare, TempSignatureCanonicalizer};
pub use canonicalize::type_canonicalizer::TypeCanonicalizer;
pub use canonicalize::{signature_canonicalizer, temp_signature_canonicalizer, type_canonicalizer};
pub use store::{ArchivedClassMethodIds, Registry, SdkGlobal};
pub use type_ids::{BUILTIN_ARRAY, BUILTIN_BIGINT, BUILTIN_FUNCTION, BUILTIN_MAP, BUILTIN_OBJECT, BUILTIN_REGEXP, BUILTIN_SET, build_type_id_from_str, builtin_class_signature};
