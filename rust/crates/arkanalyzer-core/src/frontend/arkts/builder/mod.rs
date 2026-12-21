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

pub mod ark_class_builder;
pub mod ark_export_builder;
pub mod ark_field_builder;
pub mod ark_file_builder;
pub mod ark_import_builder;
pub mod ark_method_builder;
pub mod ark_namespace_builder;
pub mod ark_signature_builder;
pub mod body_builder;
pub mod builder_utils;
pub mod metadata_builder;
pub mod method_builder;
pub mod ts_node2_type;

use crate::model::ark_class::ArkClass;
use arkanalyzer_parser::ast::{Arena, NodeId};

#[derive(Clone, Copy)]
pub struct AstView<'a> {
    pub ast: &'a Arena,
    pub text: &'a [u16],
}

pub struct ClassTarget<'a> {
    pub cls: &'a mut ArkClass,
    pub this_type_id: u32,
}

#[derive(Clone, Copy)]
pub struct MethodNames<'a> {
    pub class_name: Option<&'a str>,
    pub method_name: Option<&'a str>,
}

#[derive(Clone, Copy)]
pub struct DeclaringMethod<'a> {
    pub sig_id: Option<u32>,
    pub class: Option<&'a ArkClass>,
}

#[derive(Clone, Copy)]
pub struct BodyNodes {
    pub method_node: NodeId,
    pub body_node: NodeId,
}

pub struct CallableOptions<'a> {
    pub declaring_method_name: Option<&'a str>,
    pub outer_method_sig_id: Option<u32>,
    pub builder_flag: bool,
}
