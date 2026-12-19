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

use crate::base::names::synthetic::{UNKNOWN_CLASS_NAME, UNKNOWN_NAMESPACE_NAME};
use crate::utils::canonicalizer::CanonKey;
use crate::utils::hash_utils::{hash_combine_u32, hash_string32};
use crate::utils::path_transfer::transfer2_unix_path;

const SEED: u32 = 0xdeadbeef;

#[derive(Clone, Debug)]
pub struct FileSignature {
    pub project_name: String,
    pub file_name: String,
    pub hash_code: u32,
}

impl FileSignature {
    pub fn new(project_name: &str, file_name: &str) -> Self {
        let file_name = transfer2_unix_path(file_name);
        let mut h = SEED;
        h = hash_combine_u32(h, hash_string32(project_name));
        h = hash_combine_u32(h, hash_string32(&file_name));
        Self {
            project_name: project_name.to_string(),
            file_name,
            hash_code: h,
        }
    }

    #[doc(alias = "isUnclear")]
    pub fn is_unclear(&self) -> bool {
        false
    }
}

impl CanonKey for FileSignature {
    fn get_hash_code(&self) -> u32 {
        self.hash_code
    }
    fn equals(&self, other: &Self) -> bool {
        self.project_name == other.project_name && self.file_name == other.file_name
    }
}

#[derive(Clone, Debug)]
pub struct NamespaceSignature {
    pub namespace_name: String,
    pub declaring_file_sig_id: i32,
    pub declaring_namespace_sig_id: Option<i32>,
    pub hash_code: u32,
}

impl NamespaceSignature {
    pub fn new(namespace_name: &str, declaring_file_sig_id: i32, declaring_namespace_sig_id: Option<i32>) -> Self {
        let mut sig = Self {
            namespace_name: namespace_name.to_string(),
            declaring_file_sig_id,
            declaring_namespace_sig_id,
            hash_code: 0,
        };
        sig.recompute_hash_code();
        sig
    }

    fn recompute_hash_code(&mut self) {
        let mut h = SEED;
        h = hash_combine_u32(h, self.declaring_file_sig_id as u32);
        h = hash_combine_u32(h, hash_string32(&self.namespace_name));
        h = hash_combine_u32(h, self.declaring_namespace_sig_id.unwrap_or(0) as u32);
        self.hash_code = h;
    }

    #[doc(alias = "isUnclear")]
    pub fn is_unclear(&self) -> bool {
        self.declaring_file_sig_id == 0 && self.namespace_name != UNKNOWN_NAMESPACE_NAME
    }
}

impl CanonKey for NamespaceSignature {
    fn get_hash_code(&self) -> u32 {
        self.hash_code
    }
    fn equals(&self, other: &Self) -> bool {
        self.namespace_name == other.namespace_name && self.declaring_file_sig_id == other.declaring_file_sig_id && self.declaring_namespace_sig_id == other.declaring_namespace_sig_id
    }
}

#[derive(Clone, Debug)]
pub struct ClassSignature {
    pub class_name: String,
    pub declaring_file_sig_id: i32,
    pub declaring_namespace_sig_id: Option<i32>,
    pub hash_code: u32,
}

impl ClassSignature {
    pub fn new(class_name: &str, declaring_file_sig_id: i32, declaring_namespace_sig_id: Option<i32>) -> Self {
        let mut sig = Self {
            class_name: class_name.to_string(),
            declaring_file_sig_id,
            declaring_namespace_sig_id,
            hash_code: 0,
        };
        sig.recompute_hash_code();
        sig
    }

    fn recompute_hash_code(&mut self) {
        let mut h = SEED;
        h = hash_combine_u32(h, self.declaring_file_sig_id as u32);
        h = hash_combine_u32(h, hash_string32(&self.class_name));
        h = hash_combine_u32(h, self.declaring_namespace_sig_id.unwrap_or(0) as u32);
        self.hash_code = h;
    }

    #[doc(alias = "getClassName")]
    pub fn get_class_name(&self) -> &str {
        &self.class_name
    }

    #[doc(alias = "isUnclear")]
    pub fn is_unclear(&self) -> bool {
        self.declaring_file_sig_id == 0 && self.class_name != UNKNOWN_CLASS_NAME
    }
}

impl CanonKey for ClassSignature {
    fn get_hash_code(&self) -> u32 {
        self.hash_code
    }
    fn equals(&self, other: &Self) -> bool {
        self.class_name == other.class_name && self.declaring_file_sig_id == other.declaring_file_sig_id && self.declaring_namespace_sig_id == other.declaring_namespace_sig_id
    }
}

#[derive(Clone, Debug)]
pub struct FieldSignature {
    pub field_name: String,
    pub type_id: u32,
    pub static_flag: bool,
    pub declaring_class_sig_id: Option<i32>,
    pub declaring_namespace_sig_id: Option<i32>,
    pub declaring_class_temp_sig_id: Option<u32>,
    pub hash_code: u32,
}

impl FieldSignature {
    pub fn new_namespace(field_name: &str, declaring_namespace_sig_id: i32, type_id: u32, static_flag: bool) -> Self {
        let mut sig = Self {
            field_name: field_name.to_string(),
            type_id,
            static_flag,
            declaring_class_sig_id: None,
            declaring_namespace_sig_id: Some(declaring_namespace_sig_id),
            declaring_class_temp_sig_id: None,
            hash_code: 0,
        };
        sig.recompute_hash_code();
        sig
    }

    pub fn new_class(field_name: &str, declaring_class_sig_id: i32, type_id: u32, static_flag: bool, declaring_class_temp_sig_id: Option<u32>) -> Self {
        let mut sig = Self {
            field_name: field_name.to_string(),
            type_id,
            static_flag,
            declaring_class_sig_id: Some(declaring_class_sig_id),
            declaring_namespace_sig_id: None,
            declaring_class_temp_sig_id,
            hash_code: 0,
        };
        sig.recompute_hash_code();
        sig
    }

    fn recompute_hash_code(&mut self) {
        let mut h = SEED;
        h = hash_combine_u32(h, self.declaring_class_sig_id.unwrap_or(0) as u32);
        h = hash_combine_u32(h, self.declaring_namespace_sig_id.unwrap_or(0) as u32);
        h = hash_combine_u32(h, self.declaring_class_temp_sig_id.unwrap_or(0));
        h = hash_combine_u32(h, hash_string32(&self.field_name));
        h = hash_combine_u32(h, if self.static_flag { 1 } else { 0 });
        self.hash_code = h;
    }

    #[doc(alias = "isUnclear")]
    pub fn is_unclear(&self) -> bool {
        self.declaring_class_sig_id == Some(-1) || self.declaring_class_sig_id == Some(0) || self.declaring_namespace_sig_id == Some(-1)
    }
}

impl crate::registry::temp_signature_canonicalizer::TempShare for FieldSignature {
    fn share_hash(&self) -> u64 {
        (self.hash_code as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ u64::from(self.type_id)
    }

    fn share_eq(&self, other: &Self) -> bool {
        self.type_id == other.type_id && self.equals(other)
    }
}

impl CanonKey for FieldSignature {
    fn get_hash_code(&self) -> u32 {
        self.hash_code
    }
    fn equals(&self, other: &Self) -> bool {
        self.field_name == other.field_name
            && self.static_flag == other.static_flag
            && self.declaring_class_sig_id == other.declaring_class_sig_id
            && self.declaring_namespace_sig_id == other.declaring_namespace_sig_id
            && self.declaring_class_temp_sig_id == other.declaring_class_temp_sig_id
    }
}

#[derive(Clone, Debug, Default)]
pub struct BindingPatternParameter {
    pub property_name: String,
    pub name: String,
    pub optional: bool,
}

#[derive(Clone, Debug, Default)]
pub struct MethodParameter {
    pub name: String,
    pub type_id: u32,
    pub optional: bool,
    pub rest_flag: bool,
    pub obj_elements: Vec<BindingPatternParameter>,
    pub array_elements: Vec<BindingPatternParameter>,
}

#[derive(Clone, Debug)]
pub struct MethodSubSignature {
    pub method_name: String,
    pub parameters: Vec<MethodParameter>,
    pub return_type_id: u32,
    pub static_flag: bool,
}

impl MethodSubSignature {
    pub fn new(method_name: &str, parameters: Vec<MethodParameter>, return_type_id: u32, static_flag: bool) -> Self {
        Self {
            method_name: method_name.to_string(),
            parameters,
            return_type_id,
            static_flag,
        }
    }

    pub fn value_equals(&self, other: &Self) -> bool {
        if self.static_flag != other.static_flag {
            return false;
        }
        if self.method_name != other.method_name {
            return false;
        }
        if self.parameters.len() != other.parameters.len() {
            return false;
        }
        for (a, b) in self.parameters.iter().zip(other.parameters.iter()) {
            if a.type_id != b.type_id {
                return false;
            }
        }
        self.return_type_id == other.return_type_id
    }
}

#[derive(Clone, Debug)]
pub struct MethodSignature {
    pub method_sub_signature: MethodSubSignature,
    pub declaring_class_sig_id: i32,
    pub declaring_class_temp_sig_id: Option<u32>,
    pub hash_code: u32,
}

impl MethodSignature {
    pub fn new(declaring_class_sig_id: i32, method_sub_signature: MethodSubSignature, declaring_class_temp_sig_id: Option<u32>) -> Self {
        let mut h = SEED;
        h = hash_combine_u32(h, declaring_class_sig_id as u32);
        h = hash_combine_u32(h, declaring_class_temp_sig_id.unwrap_or(0));
        h = hash_combine_u32(h, hash_string32(&method_sub_signature.method_name));
        h = hash_combine_u32(h, method_sub_signature.parameters.len() as u32);
        h = hash_combine_u32(h, if method_sub_signature.static_flag { 1 } else { 0 });
        Self {
            method_sub_signature,
            declaring_class_sig_id,
            declaring_class_temp_sig_id,
            hash_code: h,
        }
    }

    #[doc(alias = "isUnclear")]
    pub fn is_unclear(&self) -> bool {
        self.declaring_class_sig_id == -1 || self.declaring_class_sig_id == 0
    }

    #[doc(alias = "isMatch")]
    pub fn is_match(&self, other: &MethodSignature) -> bool {
        self.declaring_class_sig_id == other.declaring_class_sig_id
            && self.declaring_class_temp_sig_id == other.declaring_class_temp_sig_id
            && self.method_sub_signature.value_equals(&other.method_sub_signature)
    }
}

impl CanonKey for MethodSignature {
    fn get_hash_code(&self) -> u32 {
        self.hash_code
    }
    fn equals(&self, other: &Self) -> bool {
        self.declaring_class_sig_id == other.declaring_class_sig_id
            && self.declaring_class_temp_sig_id == other.declaring_class_temp_sig_id
            && self.method_sub_signature.value_equals(&other.method_sub_signature)
    }
}

use crate::registry::Registry;

impl FileSignature {
    pub fn to_string_repr(&self) -> String {
        format!("@{}/{}: ", self.project_name, self.file_name)
    }
}

impl NamespaceSignature {
    pub fn to_string_repr(&self, reg: &Registry) -> String {
        if let Some(ns_id) = self.declaring_namespace_sig_id
            && ns_id >= 0
            && let Some(ns) = reg.namespace_sig_canonicalizer.get(ns_id as usize)
        {
            return format!("{}.{}", ns.to_string_repr(reg), self.namespace_name);
        }
        let file = reg.file_sig_canonicalizer.get(self.declaring_file_sig_id as usize);
        let file_str = match file {
            Some(f) => f.to_string_repr(),
            None => FileSignature::new(crate::base::names::synthetic::UNKNOWN_PROJECT_NAME, crate::base::names::synthetic::UNKNOWN_FILE_NAME).to_string_repr(),
        };
        format!("{}{}", file_str, self.namespace_name)
    }
}

impl ClassSignature {
    pub fn to_string_repr(&self, reg: &Registry) -> String {
        if let Some(ns_id) = self.declaring_namespace_sig_id
            && ns_id >= 0
            && let Some(ns) = reg.namespace_sig_canonicalizer.get(ns_id as usize)
        {
            return format!("{}.{}", ns.to_string_repr(reg), self.class_name);
        }
        let file = reg.file_sig_canonicalizer.get(self.declaring_file_sig_id as usize);
        let file_str = match file {
            Some(f) => f.to_string_repr(),
            None => FileSignature::new(crate::base::names::synthetic::UNKNOWN_PROJECT_NAME, crate::base::names::synthetic::UNKNOWN_FILE_NAME).to_string_repr(),
        };
        format!("{}{}", file_str, self.class_name)
    }
}

impl FieldSignature {
    pub fn to_string_repr(&self, reg: &Registry) -> String {
        let mut tmp = self.field_name.clone();
        if self.static_flag {
            tmp = format!("[static]{tmp}");
        }
        let declaring = self.declaring_signature_string(reg);
        format!("{}.{}", declaring, tmp)
    }

    fn declaring_signature_string(&self, reg: &Registry) -> String {
        if let Some(class_id) = self.declaring_class_sig_id {
            if class_id >= 0
                && let Some(sig) = reg.class_sig_canonicalizer.get(class_id as usize)
            {
                return Self::class_signature_repr(&sig, reg);
            }
        } else if let Some(ns_id) = self.declaring_namespace_sig_id
            && ns_id >= 0
            && let Some(sig) = reg.namespace_sig_canonicalizer.get(ns_id as usize)
        {
            return sig.to_string_repr(reg);
        }
        if let Some(temp_id) = self.declaring_class_temp_sig_id {
            if let Some(sig) = reg.temp_class_sig_canonicalizer.get(temp_id as usize) {
                return sig.to_string_repr(reg);
            }
            let formal_id = reg.temp_class_sig_canonicalizer.get_replacement(temp_id as usize);
            if formal_id != -1
                && let Some(sig) = reg.class_sig_canonicalizer.get(formal_id as usize)
            {
                return sig.to_string_repr(reg);
            }
        }
        reg.class_sig_canonicalizer.get(0).map(|s| s.to_string_repr(reg)).filter(|value| !value.is_empty()).unwrap_or_else(|| {
            format!(
                "@{}/{}: {}",
                crate::base::names::synthetic::UNKNOWN_PROJECT_NAME,
                crate::base::names::synthetic::UNKNOWN_FILE_NAME,
                crate::base::names::synthetic::UNKNOWN_CLASS_NAME
            )
        })
    }

    fn class_signature_repr(sig: &ClassSignature, reg: &Registry) -> String {
        if sig.class_name == crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME
            && let Some(namespace_id) = sig.declaring_namespace_sig_id
            && let Some(namespace_sig) = reg.namespace_sig_canonicalizer.get(namespace_id as usize)
        {
            return namespace_sig.to_string_repr(reg);
        }
        sig.to_string_repr(reg)
    }
}

impl MethodSubSignature {
    pub fn to_string_repr(&self, reg: &Registry, ptr_name: Option<&str>) -> String {
        let para: Vec<String> = self.parameters.iter().map(|p| crate::base::r#type::type_to_string(reg, p.type_id)).collect();
        let para_str = para.join(", ");
        let name = ptr_name.unwrap_or(&self.method_name);
        let tmp = format!("{}({})", name, para_str);
        if self.static_flag { format!("[static]{tmp}") } else { tmp }
    }
}

impl MethodSignature {
    pub fn to_string_repr(&self, reg: &Registry) -> String {
        let declaring = self.declaring_class_string(reg);
        format!("{}.{}", declaring, self.method_sub_signature.to_string_repr(reg, None))
    }

    pub(crate) fn declaring_class_string(&self, reg: &Registry) -> String {
        if self.declaring_class_sig_id >= 0 {
            let value = reg
                .class_sig_canonicalizer
                .get(self.declaring_class_sig_id as usize)
                .map(|sig| sig.to_string_repr(reg))
                .filter(|value| !value.is_empty());
            if let Some(value) = value {
                return value;
            }
        } else if let Some(temp_id) = self.declaring_class_temp_sig_id {
            if let Some(sig) = reg.temp_class_sig_canonicalizer.get(temp_id as usize) {
                return sig.to_string_repr(reg);
            }
            let formal_id = reg.temp_class_sig_canonicalizer.get_replacement(temp_id as usize);
            if formal_id != -1
                && let Some(sig) = reg.class_sig_canonicalizer.get(formal_id as usize)
            {
                return sig.to_string_repr(reg);
            }
        }
        reg.class_sig_canonicalizer.get(0).map(|s| s.to_string_repr(reg)).filter(|value| !value.is_empty()).unwrap_or_else(|| {
            format!(
                "@{}/{}: {}",
                crate::base::names::synthetic::UNKNOWN_PROJECT_NAME,
                crate::base::names::synthetic::UNKNOWN_FILE_NAME,
                crate::base::names::synthetic::UNKNOWN_CLASS_NAME
            )
        })
    }
}
