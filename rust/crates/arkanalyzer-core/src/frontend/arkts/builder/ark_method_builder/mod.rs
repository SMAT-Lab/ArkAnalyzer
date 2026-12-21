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

#![allow(clippy::type_complexity)]

mod constructor;
mod declaration;
mod lookup;
mod wiring;

pub(crate) use constructor::ensure_super_constructors;
pub use constructor::{add_init_in_constructor, build_default_constructor, ensure_default_constructor, need_default_constructor, replace_super_2_constructor};
pub use declaration::{build_ark_method_from_class, build_ark_method_signature_from_class, build_callable_method, build_deferred_method_body};
pub(crate) use lookup::{find_class_in_file, find_default_export_class, resolve_import_file, resolve_import_file_id, resolve_super_class_ref};
pub use wiring::wire_nested_into_class;
