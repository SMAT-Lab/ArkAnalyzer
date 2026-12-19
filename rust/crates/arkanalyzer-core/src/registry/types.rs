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

use super::store::Registry;
use crate::base::ids::ClassId;
use crate::base::ids::TypeId;
use crate::base::names::source::PROMISE;
use crate::base::r#type::LiteralValue;
use crate::base::r#type::TypeData;
use crate::base::r#type::predicates::is_unclear as id_is_unclear;
use crate::base::r#type::sorted_container_ids;
use crate::model::ark_signature::ClassSignature;
use crate::model::ark_signature::MethodSignature;

impl Registry {
    pub fn intern_type(&mut self, type_data: TypeData) -> u32 {
        let unclear = type_data.is_unclear(self);
        self.type_canonicalizer.get_or_create_id(&type_data, unclear)
    }

    pub fn any_type_id(&mut self) -> u32 {
        self.type_canonicalizer.get_or_create_id(&TypeData::Any, false)
    }

    pub fn unknown_type_id(&self) -> u32 {
        0
    }

    pub fn number_type_id(&mut self) -> u32 {
        self.type_canonicalizer.get_or_create_id(&TypeData::Number, false)
    }

    pub fn string_type_id(&mut self) -> u32 {
        self.type_canonicalizer.get_or_create_id(&TypeData::String, false)
    }

    pub fn boolean_type_id(&mut self) -> u32 {
        self.type_canonicalizer.get_or_create_id(&TypeData::Boolean, false)
    }

    pub fn void_type_id(&mut self) -> u32 {
        self.type_canonicalizer.get_or_create_id(&TypeData::Void, false)
    }

    pub fn literal_type_id(&mut self, literal: LiteralValue) -> u32 {
        self.type_canonicalizer.get_or_create_id(&TypeData::Literal { literal }, false)
    }

    pub fn unclear_reference_type_id(&mut self, name: &str, real_generic_type_ids: Option<Vec<u32>>) -> u32 {
        let td = TypeData::UnclearReference {
            name: name.to_string(),
            real_generic_type_ids,
        };
        self.type_canonicalizer.get_or_create_id(&td, true)
    }

    pub fn array_type_id(&mut self, base_type_id: u32, dimension: u32, readonly_flag: Option<bool>) -> u32 {
        let td = TypeData::Array {
            base_type_id,
            dimension,
            readonly_flag,
        };
        let unclear = id_is_unclear(base_type_id);
        self.type_canonicalizer.get_or_create_id(&td, unclear)
    }

    pub fn keyof_type_id(&mut self, op_type_id: u32) -> u32 {
        let td = TypeData::Keyof { op_type_id };
        let unclear = id_is_unclear(op_type_id);
        self.type_canonicalizer.get_or_create_id(&td, unclear)
    }

    pub fn type_query_type_id(&mut self, op_is_local: bool, op_name: &str, declaring_key: u32, generic_type_ids: Option<Vec<u32>>) -> u32 {
        let unclear = crate::base::r#type::type_query_is_unclear(op_name, &generic_type_ids);
        let td = TypeData::TypeQuery {
            op_is_local,
            op_name: op_name.to_string(),
            declaring_key,
            generic_type_ids,
        };
        self.type_canonicalizer.get_or_create_id(&td, unclear)
    }

    pub fn alias_type_id(&mut self, method_sig_id: u32, alias_name: &str, original_type_id: u32, generic_type_ids: Option<Vec<u32>>, real_generic_type_ids: Option<Vec<u32>>) -> u32 {
        let td = TypeData::AliasType {
            method_sig_id,
            alias_name: alias_name.to_string(),
            original_type_id,
            generic_type_ids,
            real_generic_type_ids,
        };
        let unclear = id_is_unclear(original_type_id);
        self.type_canonicalizer.get_or_create_id(&td, unclear)
    }

    pub fn enum_value_type_id(&mut self, field_sig_id: i32, temp_field_sig_id: Option<u32>) -> u32 {
        let td = TypeData::EnumValue { field_sig_id, temp_field_sig_id };
        self.type_canonicalizer.get_or_create_id(&td, false)
    }

    pub fn annotation_namespace_type_id(&mut self, namespace_sig_id: i32) -> u32 {
        self.type_canonicalizer.get_or_create_id(&TypeData::AnnotationNamespace { namespace_sig_id }, false)
    }

    pub fn union_type_id(&mut self, type_ids: &[u32], curr_type_id: u32) -> u32 {
        let sorted = sorted_container_ids(type_ids);
        let unclear = sorted.iter().any(|&id| id_is_unclear(id));
        let td = TypeData::Union { type_ids: sorted, curr_type_id };
        self.type_canonicalizer.get_or_create_id(&td, unclear)
    }

    pub fn intersection_type_id(&mut self, type_ids: &[u32]) -> u32 {
        let ordered = sorted_container_ids(type_ids);
        let unclear = ordered.iter().any(|&id| id_is_unclear(id));
        let td = TypeData::Intersection { type_ids: ordered };
        self.type_canonicalizer.get_or_create_id(&td, unclear)
    }

    pub fn tuple_type_id(&mut self, type_ids: &[u32], readonly_flag: Option<bool>) -> u32 {
        let unclear = type_ids.iter().any(|&id| id_is_unclear(id));
        let td = TypeData::Tuple {
            type_ids: type_ids.to_vec(),
            readonly_flag,
        };
        self.type_canonicalizer.get_or_create_id(&td, unclear)
    }

    pub fn class_type_id(&mut self, class_sig: &ClassSignature, real_generic_type_ids: Option<Vec<u32>>) -> u32 {
        let has_generics = real_generic_type_ids.is_some();
        let existing = if class_sig.is_unclear() { -1 } else { self.class_sig_canonicalizer.get_existing_id(class_sig) };
        let (identity_sig_key, class_sig_id, temp_sig_id, unclear) = if existing != -1 {
            if let Some(cached) = self.cached_class_type_id(existing, has_generics) {
                return cached;
            }
            (existing as i32, existing as i32, None, false)
        } else {
            let temp_id = self.temp_class_sig_canonicalizer.register(class_sig.clone());
            (-(temp_id as i32) - 1, -1, Some(temp_id as u32), true)
        };
        let bare_promise = class_sig.get_class_name() == PROMISE && !has_generics;
        let td = TypeData::Class {
            identity_sig_key,
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids,
        };
        let type_id = self.type_canonicalizer.get_or_create_id(&td, unclear || bare_promise);
        if !has_generics && class_sig_id > 0 && !unclear && !bare_promise {
            self.class_type_id_cache
                .insert(ClassId::new(class_sig_id as u32).expect("class id is valid"), TypeId::new(type_id).expect("type id is valid"));
        }
        type_id
    }

    fn cached_class_type_id(&self, existing: i64, has_generics: bool) -> Option<u32> {
        if has_generics {
            return None;
        }
        self.class_type_id_cache.get(&ClassId::new(existing as u32).expect("class id is valid")).map(|cached| cached.get())
    }

    pub fn generic_type_id(&mut self, name: &str, default_type_id: Option<u32>, constraint_id: Option<u32>, index: u32) -> u32 {
        let td = TypeData::Generic {
            name: name.to_string(),
            default_type_id,
            constraint_id,
            index,
        };
        self.type_canonicalizer.get_or_create_id(&td, true)
    }

    pub fn builtin_class_type_id(&mut self, name: &str) -> u32 {
        if let Some(&id) = self.builtin_class_type_cache.get(name) {
            return id;
        }
        let sig = crate::registry::type_ids::builtin_class_signature(name);
        let id = self.class_type_id(&sig, None);
        self.builtin_class_type_cache.insert(name.to_string(), id);
        id
    }

    pub fn function_type_id(&mut self, method_sig: &MethodSignature, real_generic_type_ids: Option<Vec<u32>>) -> u32 {
        let (identity_sig_key, method_sig_id, temp_sig_id) = if method_sig.is_unclear() {
            let temp_id = self.temp_method_sig_canonicalizer.register(method_sig.clone());
            (-(temp_id as i32) - 1, -1, Some(temp_id as u32))
        } else {
            let existing = self.method_sig_canonicalizer.get_existing_id(method_sig);
            if existing != -1 {
                (existing as i32, existing as i32, None)
            } else {
                let temp_id = self.temp_method_sig_canonicalizer.register(method_sig.clone());
                (-(temp_id as i32) - 1, -1, Some(temp_id as u32))
            }
        };
        let td = TypeData::Function {
            identity_sig_key,
            method_sig_id,
            temp_sig_id,
            real_generic_type_ids,
        };
        self.type_canonicalizer.get_or_create_id(&td, false)
    }

    pub fn lexical_env_type_id(&mut self, method_sig: &MethodSignature, closures: Vec<(String, u32)>) -> u32 {
        let (identity_sig_key, method_sig_id, temp_sig_id) = if method_sig.is_unclear() {
            let temp_id = self.temp_method_sig_canonicalizer.register(method_sig.clone());
            (-(temp_id as i32) - 1, -1, Some(temp_id as u32))
        } else {
            let existing = self.method_sig_canonicalizer.get_existing_id(method_sig);
            if existing != -1 {
                (existing as i32, existing as i32, None)
            } else {
                let temp_id = self.temp_method_sig_canonicalizer.register(method_sig.clone());
                (-(temp_id as i32) - 1, -1, Some(temp_id as u32))
            }
        };
        let td = TypeData::LexicalEnv {
            identity_sig_key,
            method_sig_id,
            temp_sig_id,
            closures,
        };
        self.type_canonicalizer.get_or_create_id(&td, false)
    }

    pub fn closure_type_id(&mut self, method_sig: &MethodSignature, real_generic_type_ids: Option<Vec<u32>>, lexical_env_type_id: u32) -> u32 {
        let (identity_sig_key, method_sig_id, temp_sig_id) = if method_sig.is_unclear() {
            let temp_id = self.temp_method_sig_canonicalizer.register(method_sig.clone());
            (-(temp_id as i32) - 1, -1, Some(temp_id as u32))
        } else {
            let existing = self.method_sig_canonicalizer.get_existing_id(method_sig);
            if existing != -1 {
                (existing as i32, existing as i32, None)
            } else {
                let temp_id = self.temp_method_sig_canonicalizer.register(method_sig.clone());
                (-(temp_id as i32) - 1, -1, Some(temp_id as u32))
            }
        };
        let td = TypeData::Closure {
            identity_sig_key,
            method_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            lexical_env_type_id,
        };
        self.type_canonicalizer.get_or_create_id(&td, false)
    }
}
