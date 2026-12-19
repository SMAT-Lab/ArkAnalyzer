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

use crate::base::position::FullPosition;
use indexmap::IndexMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArkMetadataKind {
    LeadingComments,
    TrailingComments,
    JsDoc,
    EnumInitTypeUser,
}

#[derive(Clone, Debug)]
pub struct CommentItem {
    pub content: String,
    pub position: FullPosition,
}

#[derive(Clone, Debug)]
pub struct JsDocParamItem {
    pub name: String,
    pub type_: Option<String>,
    pub description: String,
}

#[derive(Clone, Debug)]
pub struct JsDocTagItem {
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug)]
pub struct JsDocReturnItem {
    pub type_: Option<String>,
    pub description: String,
}

#[derive(Clone, Debug)]
pub struct JsDocThrowItem {
    pub type_: Option<String>,
    pub description: String,
}

#[derive(Clone, Debug, Default)]
pub struct JsDocBlock {
    pub description: String,
    pub params: Vec<JsDocParamItem>,
    pub tags: Vec<JsDocTagItem>,
    pub returns: Vec<JsDocReturnItem>,
    pub throws: Vec<JsDocThrowItem>,
}

#[derive(Clone, Debug)]
pub enum ArkMetadataType {
    Comments(Vec<CommentItem>),
    JsDoc(Vec<JsDocBlock>),
    EnumInitTypeUser(bool),
}

#[derive(Clone, Debug, Default)]
pub struct ArkMetadata {
    metadata: IndexMap<ArkMetadataKind, ArkMetadataType>,
}

impl ArkMetadata {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn get(&self, kind: ArkMetadataKind) -> Option<&ArkMetadataType> {
        self.metadata.get(&kind)
    }
    pub fn set(&mut self, kind: ArkMetadataKind, value: ArkMetadataType) {
        self.metadata.insert(kind, value);
    }
}
