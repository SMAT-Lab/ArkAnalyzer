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
use crate::model::ark_signature::ClassSignature;
use crate::model::ark_signature::FieldSignature;
use crate::model::ark_signature::MethodSignature;

impl Registry {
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
            let temp_id = self.temp_field_sig_canonicalizer.register_shared(field_sig);
            (-1, Some(temp_id as u32))
        } else {
            let existing = self.field_sig_canonicalizer.get_existing_id(field_sig);
            if existing != -1 {
                (existing as i32, None)
            } else {
                let temp_id = self.temp_field_sig_canonicalizer.register_shared(field_sig);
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
}
