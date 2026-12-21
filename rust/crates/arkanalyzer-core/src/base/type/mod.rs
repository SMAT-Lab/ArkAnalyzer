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

mod display;
mod model;
mod resolve;

pub mod predicates;

pub(crate) use display::class_string_by_name;
pub use display::{type_to_string, type_to_string_with_visited};
pub use model::{LiteralValue, TypeData, container_sort_key, for_each_held_type_id, sorted_container_ids};
pub(crate) use predicates::type_query_is_unclear;
pub use resolve::replace_type_with_real;
