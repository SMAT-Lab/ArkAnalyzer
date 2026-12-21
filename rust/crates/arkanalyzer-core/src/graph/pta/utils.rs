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

//! Built-in API classification for the pointer analysis.
//!
//! Ported from `src/callgraph/pointerAnalysis/PTAUtils.ts`. The classifiers take the
//! rendered signature text (what `MethodSignature.toString()` / `ClassSignature.toString()`
//! produce) so they stay pure and can be replayed against a trace recorded from the
//! TypeScript implementation.

use std::collections::HashMap;

use crate::model::ark_signature::FieldSignature;
use crate::registry::Registry;
use crate::registry::type_ids::builtin_class_signature;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltApiType {
    SetConstructor,
    MapConstructor,
    ArrayConstructor,
    SetAdd,
    MapSet,
    MapGet,
    ArrayPush,
    Foreach,
    FunctionCall,
    FunctionApply,
    FunctionBind,
    NotBuiltIn,
}

impl BuiltApiType {
    pub fn as_str(&self) -> &'static str {
        match self {
            BuiltApiType::SetConstructor => "SetConstructor",
            BuiltApiType::MapConstructor => "MapConstructor",
            BuiltApiType::ArrayConstructor => "ArrayConstructor",
            BuiltApiType::SetAdd => "SetAdd",
            BuiltApiType::MapSet => "MapSet",
            BuiltApiType::MapGet => "MapGet",
            BuiltApiType::ArrayPush => "ArrayPush",
            BuiltApiType::Foreach => "Foreach",
            BuiltApiType::FunctionCall => "FunctionCall",
            BuiltApiType::FunctionApply => "FunctionApply",
            BuiltApiType::FunctionBind => "FunctionBind",
            BuiltApiType::NotBuiltIn => "NotBuiltIn",
        }
    }
}

const BUILTIN_API_PATTERNS: &[(&str, BuiltApiType)] = &[
    ("lib.es2015.collection.d.ts: SetConstructor.construct-signature()", BuiltApiType::SetConstructor),
    ("lib.es2015.collection.d.ts: MapConstructor.construct-signature()", BuiltApiType::MapConstructor),
    ("lib.es5.d.ts: ArrayConstructor.construct-signature()", BuiltApiType::ArrayConstructor),
    ("lib.es2015.collection.d.ts: Set.add(T)", BuiltApiType::SetAdd),
    ("lib.es2015.collection.d.ts: Set.forEach(", BuiltApiType::Foreach),
    ("lib.es2015.collection.d.ts: Map.set(K, V)", BuiltApiType::MapSet),
    ("lib.es2015.collection.d.ts: Map.get(K)", BuiltApiType::MapGet),
    ("lib.es2015.collection.d.ts: Map.forEach(", BuiltApiType::Foreach),
    ("lib.es5.d.ts: Array.push(T[])", BuiltApiType::ArrayPush),
    ("lib.es5.d.ts: Array.forEach(", BuiltApiType::Foreach),
];

const FUNCTION_METHOD_PREFIX: &str = "lib.es5.d.ts: Function.";

#[doc(alias = "isCollectionClass")]
pub fn is_collection_class(class_signature_text: &str) -> bool {
    class_signature_text.ends_with("lib.es2015.collection.d.ts: Set") || class_signature_text.ends_with("lib.es2015.collection.d.ts: Map")
}

#[doc(alias = "getBuiltInApiType")]
pub fn get_built_in_api_type(method_signature_text: &str) -> BuiltApiType {
    for (pattern, api_type) in BUILTIN_API_PATTERNS {
        if method_signature_text.contains(pattern) {
            return *api_type;
        }
    }
    match function_method_name(method_signature_text) {
        Some("call") => BuiltApiType::FunctionCall,
        Some("apply") => BuiltApiType::FunctionApply,
        Some("bind") => BuiltApiType::FunctionBind,
        _ => BuiltApiType::NotBuiltIn,
    }
}

fn function_method_name(text: &str) -> Option<&'static str> {
    let mut search_start = 0;
    while let Some(offset) = text[search_start..].find(FUNCTION_METHOD_PREFIX) {
        let start = search_start + offset + FUNCTION_METHOD_PREFIX.len();
        let rest = &text[start..];
        if let Some(paren) = rest.find('(') {
            let name = &rest[..paren];
            if let Some(found) = ["call", "apply", "bind"].into_iter().find(|candidate| *candidate == name) {
                return Some(found);
            }
        }
        search_start = start;
    }
    None
}

/// Builds the private abstract field signature that stands for "all elements" of a container.
///
/// The declaring class is the builtin stub (`ClassSignature` with file id 0), which routes to
/// the temp space and never writes to the formal class canonicalizer; the type is the empty
/// unclear reference, matching `UnclearReferenceType.getOrCreate('')`.
pub fn container_field_signature(class_name: &str, registry: &mut Registry) -> FieldSignature {
    let class_signature = builtin_class_signature(class_name);
    let (class_sig_id, temp_sig_id) = registry.route_class_signature(&class_signature);
    let type_id = registry.unclear_reference_type_id("", None);
    FieldSignature::new_class("field", class_sig_id, type_id, false, temp_sig_id)
}

/// Cache with the same effect as the module-level map in the TypeScript version.
#[derive(Default)]
pub struct ContainerFieldCache {
    cache: HashMap<String, FieldSignature>,
}

impl ContainerFieldCache {
    pub fn new() -> Self {
        Self::default()
    }

    #[doc(alias = "getOrCreate")]
    pub fn get_or_create(&mut self, class_name: &str, registry: &mut Registry) -> FieldSignature {
        if let Some(signature) = self.cache.get(class_name) {
            return signature.clone();
        }
        let signature = container_field_signature(class_name, registry);
        self.cache.insert(class_name.to_string(), signature.clone());
        signature
    }

    pub fn get(&self, class_name: &str) -> Option<&FieldSignature> {
        self.cache.get(class_name)
    }
}

#[cfg(test)]
mod tests {
    use super::{BuiltApiType, ContainerFieldCache, container_field_signature, get_built_in_api_type, is_collection_class};
    use crate::model::ark_signature::FieldSignature;
    use crate::registry::Registry;

    #[test]
    fn collection_classes_are_recognized_by_suffix() {
        assert!(is_collection_class("@built-in/lib.es2015.collection.d.ts: Set"));
        assert!(is_collection_class("@built-in/lib.es2015.collection.d.ts: Map"));
        assert!(!is_collection_class("@built-in/lib.es5.d.ts: Array"));
        assert!(!is_collection_class("@proj/main.ts: Set"));
    }

    #[test]
    fn built_in_api_types_cover_patterns_and_function_methods() {
        assert_eq!(
            get_built_in_api_type("@built-in/lib.es2015.collection.d.ts: SetConstructor.construct-signature()"),
            BuiltApiType::SetConstructor
        );
        assert_eq!(get_built_in_api_type("@built-in/lib.es2015.collection.d.ts: Set.add(T)"), BuiltApiType::SetAdd);
        assert_eq!(get_built_in_api_type("@built-in/lib.es2015.collection.d.ts: Set.forEach(cb)"), BuiltApiType::Foreach);
        assert_eq!(get_built_in_api_type("@built-in/lib.es5.d.ts: Array.push(T[])"), BuiltApiType::ArrayPush);
        assert_eq!(get_built_in_api_type("@built-in/lib.es5.d.ts: Function.call(thisArg)"), BuiltApiType::FunctionCall);
        assert_eq!(get_built_in_api_type("@built-in/lib.es5.d.ts: Function.apply(thisArg)"), BuiltApiType::FunctionApply);
        assert_eq!(get_built_in_api_type("@built-in/lib.es5.d.ts: Function.bind(thisArg)"), BuiltApiType::FunctionBind);
        assert_eq!(get_built_in_api_type("@proj/main.ts: Foo.bar()"), BuiltApiType::NotBuiltIn);
        assert_eq!(get_built_in_api_type("lib.es5.d.ts: Function.callback(x)"), BuiltApiType::NotBuiltIn);
    }

    fn same_field_signature(left: &FieldSignature, right: &FieldSignature) -> bool {
        left.field_name == right.field_name
            && left.declaring_class_sig_id == right.declaring_class_sig_id
            && left.declaring_class_temp_sig_id == right.declaring_class_temp_sig_id
            && left.type_id == right.type_id
            && left.static_flag == right.static_flag
    }

    // The TypeScript version caches the stub in a module-level map. Here the cache is owned by
    // the caller (ContainerFieldCache) so temp ids never leak across scenes; without a cache two
    // calls still describe the same abstract field but register distinct temp entries.
    #[test]
    fn container_field_signature_is_an_unclear_stub() {
        let mut registry = Registry::default();
        let first = container_field_signature("Set", &mut registry);
        assert_eq!(first.field_name, "field");
        assert_eq!(first.declaring_class_sig_id, Some(-1));
        assert!(first.is_unclear(), "the declaring class is the builtin stub");
        let mut cache = ContainerFieldCache::new();
        let cached = cache.get_or_create("Set", &mut registry);
        assert_eq!(cached.field_name, "field");
        assert!(same_field_signature(&cache.get_or_create("Set", &mut registry), &cached));
        assert!(cache.get("Set").map(|signature| same_field_signature(signature, &cached)).unwrap_or(false));
    }
}
