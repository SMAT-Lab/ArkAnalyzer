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

use super::lookup::{cook_template_literal, unify_declared_type_with_initializer};
use crate::registry::Registry;

#[test]
fn template_literal_cooking() {
    assert_eq!(cook_template_literal("`raw text3, ${", true, false), "raw text3, ");
    assert_eq!(cook_template_literal("} raw text4 ${", false, false), " raw text4 ");
    assert_eq!(cook_template_literal("}.`", false, true), ".");
}

#[test]
fn non_function_declared_type_is_kept() {
    let mut reg = Registry::default();
    let declared = reg.number_type_id();
    let initializer = reg.string_type_id();
    assert_eq!(unify_declared_type_with_initializer(&mut reg, declared, initializer), declared);
}
