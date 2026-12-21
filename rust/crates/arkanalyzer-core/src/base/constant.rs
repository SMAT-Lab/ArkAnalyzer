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

use crate::base::ir::StringIntern;

#[derive(Clone, Debug)]
pub struct Constant {
    value_id: u32,
    type_id: u32,
}

impl Constant {
    pub fn new(strings: &mut StringIntern, value: &str, type_id: u32) -> Self {
        Self {
            value_id: strings.intern(value),
            type_id,
        }
    }

    pub fn boolean(strings: &mut StringIntern, value: bool, type_id: u32) -> Self {
        Self::new(strings, if value { "true" } else { "false" }, type_id)
    }

    pub fn number(strings: &mut StringIntern, value: &str, type_id: u32) -> Self {
        Self::new(strings, value, type_id)
    }

    pub fn big_int(strings: &mut StringIntern, value: &str, type_id: u32) -> Self {
        let text = format!("{value}n");
        Self::new(strings, &text, type_id)
    }

    pub fn string(strings: &mut StringIntern, value: &str, type_id: u32) -> Self {
        Self::new(strings, value, type_id)
    }

    pub fn value_id(&self) -> u32 {
        self.value_id
    }

    #[doc(alias = "getValue")]
    pub fn get_value<'a>(&self, strings: &'a StringIntern) -> &'a str {
        strings.get(self.value_id)
    }

    #[doc(alias = "getTypeID")]
    pub fn get_type_id(&self) -> u32 {
        self.type_id
    }

    #[doc(alias = "setTypeID")]
    pub fn set_type_id(&mut self, id: u32) {
        self.type_id = id;
    }

    pub fn to_string_with(&self, strings: &StringIntern, string_type_id: u32) -> String {
        let value = strings.get(self.value_id);
        if self.type_id == string_type_id { format!("'{value}'") } else { value.to_string() }
    }
}
