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

use napi_derive::napi;

pub mod kind {
    pub const FILE: u32 = 1;
    pub const CLASS: u32 = 2;
    pub const METHOD: u32 = 3;
    pub const FIELD: u32 = 4;
    pub const NAMESPACE: u32 = 5;
    pub const STMT: u32 = 6;
    pub const VALUE: u32 = 7;
    pub const TYPE: u32 = 8;
    pub const BLOCK: u32 = 9;
}

#[napi(object)]
pub struct HandleDto {
    pub scene: u32,
    pub kind: u32,
    pub id: i32,
    pub message: String,
}

pub fn kind_name(kind: u32) -> &'static str {
    match kind {
        kind::FILE => "file",
        kind::CLASS => "class",
        kind::METHOD => "method",
        kind::FIELD => "field",
        kind::NAMESPACE => "namespace",
        kind::STMT => "stmt",
        kind::VALUE => "value",
        kind::TYPE => "type",
        kind::BLOCK => "block",
        _ => "unknown",
    }
}
