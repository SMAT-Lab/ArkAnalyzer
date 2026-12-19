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

//! Comment and JSDoc DTOs.

use arkanalyzer::model::ark_metadata::{CommentItem, JsDocBlock};
use napi_derive::napi;

use crate::convert::position::{PositionDto, position_to_dto};

#[napi(object)]
pub struct CommentDto {
    pub content: String,
    pub position: PositionDto,
}

#[napi(object)]
pub struct JsDocParamDto {
    pub name: String,
    pub type_name: Option<String>,
    pub description: String,
}

#[napi(object)]
pub struct JsDocTagDto {
    pub name: String,
    pub description: String,
}

#[napi(object)]
pub struct JsDocReturnDto {
    pub type_name: Option<String>,
    pub description: String,
}

#[napi(object)]
pub struct JsDocThrowDto {
    pub type_name: Option<String>,
    pub description: String,
}

#[napi(object)]
pub struct JsDocDto {
    pub description: String,
    pub params: Vec<JsDocParamDto>,
    pub tags: Vec<JsDocTagDto>,
    pub returns: Vec<JsDocReturnDto>,
    pub throws: Vec<JsDocThrowDto>,
}

pub fn comment_dtos(items: &[CommentItem]) -> Vec<CommentDto> {
    items
        .iter()
        .map(|item| CommentDto {
            content: item.content.clone(),
            position: position_to_dto(&item.position),
        })
        .collect()
}

pub fn jsdoc_dtos(blocks: &[JsDocBlock]) -> Vec<JsDocDto> {
    blocks
        .iter()
        .map(|block| JsDocDto {
            description: block.description.clone(),
            params: block
                .params
                .iter()
                .map(|param| JsDocParamDto {
                    name: param.name.clone(),
                    type_name: param.type_.clone(),
                    description: param.description.clone(),
                })
                .collect(),
            tags: block
                .tags
                .iter()
                .map(|tag| JsDocTagDto {
                    name: tag.name.clone(),
                    description: tag.description.clone(),
                })
                .collect(),
            returns: block
                .returns
                .iter()
                .map(|item| JsDocReturnDto {
                    type_name: item.type_.clone(),
                    description: item.description.clone(),
                })
                .collect(),
            throws: block
                .throws
                .iter()
                .map(|item| JsDocThrowDto {
                    type_name: item.type_.clone(),
                    description: item.description.clone(),
                })
                .collect(),
        })
        .collect()
}
