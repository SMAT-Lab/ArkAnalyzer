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

use indexmap::IndexMap;

#[derive(Clone)]
pub enum TypeContextKind {
    Method,
    Class,
    Field,
}

#[derive(Clone)]
pub struct TypeBuildContext<'a> {
    pub kind: TypeContextKind,
    pub method_generics: Option<&'a [u32]>,
    pub class_generics: &'a [u32],
    pub declaring_file_id: i32,
    pub declaring_namespace_sig_id: Option<i32>,
    pub declaring_method: Option<(String, String)>,
    pub declaring_class_sig_id: i32,
    pub declaring_key: u32,
    pub alias_map: Option<&'a IndexMap<String, u32>>,
    pub type_literal_generics: &'a [u32],
    pub object_as_unknown: bool,
    pub type_query_substitute_generics: bool,
    /// Build a `type` alias's type-parameter defaults the way TS does: `Object` stays the
    /// unclear `@%unk/%unk: Object` stub because TS never evolves type-alias generics.
    pub builtin_object_stub: bool,
    /// TS keeps same-file interface references unresolved at build time and only interns the
    /// class type during inference, in temporary-id order. Union/intersection members need
    /// that deferred interning to get the same member order.
    pub defer_interface_refs: bool,
}

impl<'a> TypeBuildContext<'a> {
    pub fn class(class_generics: &'a [u32]) -> Self {
        Self {
            kind: TypeContextKind::Class,
            method_generics: None,
            class_generics,
            declaring_file_id: 0,
            declaring_namespace_sig_id: None,
            declaring_method: None,
            declaring_class_sig_id: 0,
            declaring_key: 0,
            alias_map: None,
            type_literal_generics: &[],
            object_as_unknown: false,
            type_query_substitute_generics: false,
            builtin_object_stub: false,
            defer_interface_refs: false,
        }
    }
    pub fn method(method_generics: &'a [u32], class_generics: &'a [u32]) -> Self {
        Self {
            kind: TypeContextKind::Method,
            method_generics: Some(method_generics),
            class_generics,
            declaring_file_id: 0,
            declaring_namespace_sig_id: None,
            declaring_method: None,
            declaring_class_sig_id: 0,
            declaring_key: 0,
            alias_map: None,
            type_literal_generics: &[],
            object_as_unknown: false,
            type_query_substitute_generics: false,
            builtin_object_stub: false,
            defer_interface_refs: false,
        }
    }
    pub fn field(class_generics: &'a [u32]) -> Self {
        Self {
            kind: TypeContextKind::Field,
            method_generics: None,
            class_generics,
            declaring_file_id: 0,
            declaring_namespace_sig_id: None,
            declaring_method: None,
            declaring_class_sig_id: 0,
            declaring_key: 0,
            alias_map: None,
            type_literal_generics: &[],
            object_as_unknown: false,
            type_query_substitute_generics: false,
            builtin_object_stub: false,
            defer_interface_refs: false,
        }
    }
    pub fn with_declaring(mut self, file_id: i32, ns: Option<i32>) -> Self {
        self.declaring_file_id = file_id;
        self.declaring_namespace_sig_id = ns;
        self
    }
    pub fn with_method_suffix(mut self, class_name: &str, method_name: &str) -> Self {
        self.declaring_method = Some((class_name.to_string(), method_name.to_string()));
        self
    }
    pub fn with_class_sig_id(mut self, id: i32) -> Self {
        self.declaring_class_sig_id = id;
        self
    }
    pub fn with_declaring_key(mut self, key: u32) -> Self {
        self.declaring_key = key;
        self
    }
    pub fn with_alias_map(mut self, map: &'a IndexMap<String, u32>) -> Self {
        self.alias_map = Some(map);
        self
    }
    pub fn with_type_literal_generics(mut self, generics: &'a [u32]) -> Self {
        self.type_literal_generics = generics;
        self
    }
    pub fn with_object_as_unknown(mut self, v: bool) -> Self {
        self.object_as_unknown = v;
        self
    }
    pub fn with_type_query_substitute_generics(mut self, v: bool) -> Self {
        self.type_query_substitute_generics = v;
        self
    }
    pub fn with_builtin_object_stub(mut self, v: bool) -> Self {
        self.builtin_object_stub = v;
        self
    }
    pub fn with_defer_interface_refs(mut self, v: bool) -> Self {
        self.defer_interface_refs = v;
        self
    }
}
