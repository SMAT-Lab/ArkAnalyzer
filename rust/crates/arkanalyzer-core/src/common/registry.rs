#![allow(clippy::type_complexity)]

use crate::base::ids::{ClassId, NamespaceId, TypeId};
use crate::base::r#type::{LiteralValue, TypeData, sorted_container_ids};
use crate::common::consts::{UNKNOWN_CLASS_NAME, UNKNOWN_FIELD_NAME, UNKNOWN_FILE_NAME, UNKNOWN_METHOD_NAME, UNKNOWN_NAMESPACE_NAME, UNKNOWN_PROJECT_NAME};
use crate::common::signature_canonicalizer::SignatureModelCanonicalizer;
use crate::common::temp_signature_canonicalizer::TempSignatureCanonicalizer;
use crate::common::ts_const::PROMISE;
use crate::common::type_canonicalizer::TypeCanonicalizer;
use crate::model::ark_class::ArkClass;
use crate::model::ark_field::ArkField;
use crate::model::ark_file::ArkFile;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_namespace::ArkNamespace;
use crate::model::ark_signature::{ClassSignature, FieldSignature, FileSignature, MethodSignature, MethodSubSignature, NamespaceSignature};
use crate::utils::type_utils::is_unclear as id_is_unclear;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

static REGISTRY_IDENTITY: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq)]
pub enum SdkGlobal {
    Class(i32),
    Method(u32),
    Namespace(i32),
}

pub struct Registry {
    pub file_sig_canonicalizer: SignatureModelCanonicalizer<FileSignature, ArkFile>,
    pub class_sig_canonicalizer: SignatureModelCanonicalizer<ClassSignature, ArkClass>,
    pub namespace_sig_canonicalizer: SignatureModelCanonicalizer<NamespaceSignature, ArkNamespace>,
    pub field_sig_canonicalizer: SignatureModelCanonicalizer<FieldSignature, ArkField>,
    pub method_sig_canonicalizer: SignatureModelCanonicalizer<MethodSignature, ArkMethod>,
    pub temp_class_sig_canonicalizer: TempSignatureCanonicalizer<ClassSignature>,
    pub temp_method_sig_canonicalizer: TempSignatureCanonicalizer<MethodSignature>,
    pub temp_field_sig_canonicalizer: TempSignatureCanonicalizer<FieldSignature>,
    pub type_canonicalizer: TypeCanonicalizer,
    pub builtin_class_type_cache: HashMap<String, u32>,
    pub class_type_id_cache: HashMap<ClassId, TypeId>,
    pub type_alias_defs: HashMap<String, TypeId>,
    pub class_ns_name_index: HashMap<(NamespaceId, String), Vec<ClassId>>,
    pub file_scope_types: HashMap<i32, HashMap<String, u32>>,
    pub namespace_var_types: HashMap<(String, String), u32>,
    pub custom_component_map: indexmap::IndexMap<String, ClassSignature>,
    pub sdk_global_map: indexmap::IndexMap<String, Vec<SdkGlobal>>,
    pub emit_block_order: bool,
    pub module_name2path_map: indexmap::IndexMap<String, String>,
    pub module_name2main_map: indexmap::IndexMap<String, String>,
    pub implicit_builder_methods: std::collections::HashSet<u32>,
    pub defer_class_bodies: bool,
    pub deferred_class_bodies: Vec<(i32, u32, Vec<(arkanalyzer_parser::ast::NodeId, ArkMethod)>, Vec<(arkanalyzer_parser::ast::NodeId, ArkMethod, u32)>)>,
    pub defer_function_bodies: bool,
    pub building_project_file: bool,
    pub deferred_function_bodies: Vec<(arkanalyzer_parser::ast::NodeId, ArkMethod)>,
    pub pending_ns_class_ids: indexmap::IndexMap<i32, Vec<u32>>,
    pub pending_ns_anon_numbers: indexmap::IndexMap<i32, u32>,
    first_project_file_sig_id: i32,
    identity: u64,
}

impl Registry {
    pub(crate) fn identity(&self) -> u64 {
        self.identity
    }

    pub fn new() -> Self {
        let mut reg = Self {
            file_sig_canonicalizer: SignatureModelCanonicalizer::new(),
            class_sig_canonicalizer: SignatureModelCanonicalizer::new(),
            namespace_sig_canonicalizer: SignatureModelCanonicalizer::new(),
            field_sig_canonicalizer: SignatureModelCanonicalizer::new(),
            method_sig_canonicalizer: SignatureModelCanonicalizer::new(),
            temp_class_sig_canonicalizer: TempSignatureCanonicalizer::new(),
            temp_method_sig_canonicalizer: TempSignatureCanonicalizer::new(),
            temp_field_sig_canonicalizer: TempSignatureCanonicalizer::new(),
            type_canonicalizer: TypeCanonicalizer::new(TypeData::Unknown),
            builtin_class_type_cache: HashMap::new(),
            class_type_id_cache: HashMap::new(),
            type_alias_defs: HashMap::new(),
            class_ns_name_index: HashMap::new(),
            file_scope_types: HashMap::new(),
            namespace_var_types: HashMap::new(),
            custom_component_map: indexmap::IndexMap::new(),
            sdk_global_map: indexmap::IndexMap::new(),
            emit_block_order: false,
            module_name2path_map: indexmap::IndexMap::new(),
            module_name2main_map: indexmap::IndexMap::new(),
            implicit_builder_methods: std::collections::HashSet::new(),
            defer_class_bodies: false,
            deferred_class_bodies: Vec::new(),
            defer_function_bodies: false,
            building_project_file: false,
            deferred_function_bodies: Vec::new(),
            pending_ns_class_ids: indexmap::IndexMap::new(),
            pending_ns_anon_numbers: indexmap::IndexMap::new(),
            first_project_file_sig_id: -1,
            identity: REGISTRY_IDENTITY.fetch_add(1, Ordering::Relaxed),
        };
        reg.intern_defaults();
        reg
    }

    fn intern_defaults(&mut self) {
        self.file_sig_canonicalizer.get_or_create_id(&FileSignature::new(UNKNOWN_PROJECT_NAME, UNKNOWN_FILE_NAME));
        self.class_sig_canonicalizer.get_or_create_id(&ClassSignature::new(UNKNOWN_CLASS_NAME, 0, None));
        self.namespace_sig_canonicalizer.get_or_create_id(&NamespaceSignature::new(UNKNOWN_NAMESPACE_NAME, 0, None));
        self.field_sig_canonicalizer.get_or_create_id(&FieldSignature::new_class(UNKNOWN_FIELD_NAME, 0, 0, false, None));
        self.method_sig_canonicalizer
            .get_or_create_id(&MethodSignature::new(0, MethodSubSignature::new(UNKNOWN_METHOD_NAME, Vec::new(), 0, false), None));
        self.type_canonicalizer.get_or_create_id(&TypeData::Any, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Boolean, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Number, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::BigInt, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::String, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Null, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Void, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Never, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Literal { literal: LiteralValue::Bool(true) }, false);
        self.type_canonicalizer.get_or_create_id(&TypeData::Literal { literal: LiteralValue::Bool(false) }, false);
    }

    pub fn mark_project_file_boundary(&mut self) {
        if self.first_project_file_sig_id != -1 {
            return;
        }
        self.first_project_file_sig_id = self.file_sig_canonicalizer.size() as i32;
    }

    pub fn first_project_file_sig_id(&self) -> i32 {
        self.first_project_file_sig_id
    }

    pub fn register_class(&mut self, class_sig_id: i32, cls: ArkClass) {
        if class_sig_id > 0 {
            if let Some(namespace_id) = cls.get_declaring_namespace_sig_id() {
                let name = cls.get_name(self);
                let entry = self.class_ns_name_index.entry((NamespaceId::new(namespace_id), name)).or_default();
                let class_id = ClassId::new(class_sig_id);
                if !entry.contains(&class_id) {
                    entry.push(class_id);
                }
            }
            self.class_sig_canonicalizer.set_model(class_sig_id as usize, cls);
        }
    }

    pub fn register_file(&mut self, file_sig_id: i32, file: ArkFile) {
        if file_sig_id > 0 {
            self.file_sig_canonicalizer.set_model(file_sig_id as usize, file);
        }
    }

    pub fn register_field(&mut self, field_sig_id: i32, field: ArkField) {
        if field_sig_id > 0 {
            self.field_sig_canonicalizer.set_model(field_sig_id as usize, field);
        }
    }

    pub fn register_method(&mut self, method_sig_id: u32, method: ArkMethod) {
        if method_sig_id > 0 {
            self.method_sig_canonicalizer.set_model(method_sig_id as usize, method);
        }
    }

    pub fn register_namespace(&mut self, namespace_sig_id: i32, ns: ArkNamespace) {
        if namespace_sig_id > 0 {
            self.namespace_sig_canonicalizer.set_model(namespace_sig_id as usize, ns);
        }
    }

    pub fn next_anonymous_class_number(&mut self, file_id: i32, ns_id: Option<i32>) -> u32 {
        if let Some(ns_id) = ns_id {
            if ns_id >= 0 {
                if let Some(mut ns) = self.namespace_sig_canonicalizer.get_model(ns_id as usize).cloned() {
                    let n = ns.anonymous_class_number;
                    ns.anonymous_class_number += 1;
                    self.register_namespace(ns_id, ns);
                    return n;
                }
                let slot = self.pending_ns_anon_numbers.entry(ns_id).or_insert(0);
                let n = *slot;
                *slot += 1;
                return n;
            }
        }
        if file_id > 0 {
            if let Some(mut file) = self.file_sig_canonicalizer.get_model(file_id as usize).cloned() {
                let n = file.anonymous_class_number;
                file.anonymous_class_number += 1;
                self.register_file(file_id, file);
                return n;
            }
        }
        0
    }

    pub fn route_class_signature(&mut self, class_sig: &ClassSignature) -> (i32, Option<u32>) {
        if class_sig.is_unclear() {
            let temp_id = self.temp_class_sig_canonicalizer.register(class_sig.clone());
            (-1, Some(temp_id as u32))
        } else {
            let existing = self.class_sig_canonicalizer.get_existing_id(class_sig);
            if existing != -1 {
                (existing as i32, None)
            } else {
                let temp_id = self.temp_class_sig_canonicalizer.register(class_sig.clone());
                (-1, Some(temp_id as u32))
            }
        }
    }

    pub fn route_field_signature(&mut self, field_sig: &FieldSignature) -> (i32, Option<u32>) {
        if field_sig.is_unclear() {
            let temp_id = self.temp_field_sig_canonicalizer.register(field_sig.clone());
            (-1, Some(temp_id as u32))
        } else {
            let existing = self.field_sig_canonicalizer.get_existing_id(field_sig);
            if existing != -1 {
                (existing as i32, None)
            } else {
                let temp_id = self.temp_field_sig_canonicalizer.register(field_sig.clone());
                (-1, Some(temp_id as u32))
            }
        }
    }

    pub fn route_method_signature(&mut self, method_sig: &MethodSignature) -> (i32, Option<u32>) {
        if method_sig.is_unclear() {
            let temp_id = self.temp_method_sig_canonicalizer.register(method_sig.clone());
            (-1, Some(temp_id as u32))
        } else {
            let existing = self.method_sig_canonicalizer.get_existing_id(method_sig);
            if existing != -1 {
                (existing as i32, None)
            } else {
                let temp_id = self.temp_method_sig_canonicalizer.register(method_sig.clone());
                (-1, Some(temp_id as u32))
            }
        }
    }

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
        let td = TypeData::TypeQuery {
            op_is_local,
            op_name: op_name.to_string(),
            declaring_key,
            generic_type_ids,
        };
        self.type_canonicalizer.get_or_create_id(&td, true)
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

    pub fn register_custom_component(&mut self, cls: &ArkClass) {
        if !cls.has_component_decorator() {
            return;
        }
        let name = cls.get_name(self);
        if name.is_empty() || name.starts_with('%') {
            return;
        }
        let sig = cls.get_signature(self).clone();
        self.custom_component_map.insert(name, sig);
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
        let (identity_sig_key, class_sig_id, temp_sig_id, unclear) = if class_sig.is_unclear() {
            let temp_id = self.temp_class_sig_canonicalizer.register(class_sig.clone());
            (-(temp_id as i32) - 1, -1, Some(temp_id as u32), true)
        } else {
            let existing = self.class_sig_canonicalizer.get_existing_id(class_sig);
            if existing != -1 {
                if !has_generics {
                    if let Some(cached) = self.class_type_id_cache.get(&ClassId::new(existing as i32)) {
                        return cached.get();
                    }
                }
                (existing as i32, existing as i32, None, false)
            } else {
                let temp_id = self.temp_class_sig_canonicalizer.register(class_sig.clone());
                (-(temp_id as i32) - 1, -1, Some(temp_id as u32), true)
            }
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
            self.class_type_id_cache.insert(ClassId::new(class_sig_id), TypeId::new(type_id));
        }
        type_id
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
        let sig = crate::common::type_inference::builtin_class_signature(name);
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

impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}
