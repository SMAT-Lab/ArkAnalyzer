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

#[derive(Clone, Debug)]
pub struct Decorator {
    pub kind: String,
    pub content: String,
    pub param: String,
}

impl Decorator {
    pub fn new(name: &str) -> Self {
        Self {
            kind: name.to_string(),
            content: String::new(),
            param: String::new(),
        }
    }

    #[doc(alias = "getKind")]
    pub fn get_kind(&self) -> &str {
        &self.kind
    }
    #[doc(alias = "setContent")]
    pub fn set_content(&mut self, content: &str) {
        self.content = content.to_string();
    }
    #[doc(alias = "getContent")]
    pub fn get_content(&self) -> &str {
        &self.content
    }
    #[doc(alias = "setParam")]
    pub fn set_param(&mut self, param: &str) {
        self.param = param.to_string();
    }
    #[doc(alias = "getParam")]
    pub fn get_param(&self) -> &str {
        &self.param
    }
    pub fn to_string_repr(&self) -> String {
        format!("@{}", self.content)
    }
}
