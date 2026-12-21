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

use arkanalyzer::{Scene, TypeData, type_to_string};
use napi_derive::napi;

#[napi(object)]
pub struct TypeDto {
    pub id: u32,
    pub kind: String,
    pub text: String,
    pub name: String,
    pub class_sig_id: Option<i32>,
    pub element_type_id: Option<u32>,
    pub dimensions: Option<u32>,
    pub declaring_project: Option<String>,
    pub declaring_file: Option<String>,
    pub element_types: Option<Vec<TypeDto>>,
    pub type_parameters: Option<Vec<TypeDto>>,
    pub declaring_namespace: Option<String>,
    pub function_signature: Option<String>,
    pub readonly: Option<bool>,
}

fn kind_name(data: &TypeData) -> &'static str {
    match data {
        TypeData::Any => "AnyType",
        TypeData::Unknown => "UnknownType",
        TypeData::Boolean => "BooleanType",
        TypeData::Number => "NumberType",
        TypeData::BigInt => "BigIntType",
        TypeData::String => "StringType",
        TypeData::Null => "NullType",
        TypeData::Undefined => "UndefinedType",
        TypeData::Void => "VoidType",
        TypeData::Never => "NeverType",
        TypeData::Literal { .. } => "LiteralType",
        TypeData::UnclearReference { .. } => "UnclearReferenceType",
        TypeData::Union { .. } => "UnionType",
        TypeData::Intersection { .. } => "IntersectionType",
        TypeData::Class { .. } => "ClassType",
        TypeData::Array { .. } => "ArrayType",
        TypeData::Tuple { .. } => "TupleType",
        TypeData::Function { .. } => "FunctionType",
        TypeData::Closure { .. } => "ClosureType",
        TypeData::Generic { .. } => "GenericType",
        TypeData::AliasType { .. } => "AliasType",
        TypeData::AnnotationNamespace { .. } => "AnnotationNamespaceType",
        TypeData::TypeQuery { .. } => "TypeQueryType",
        TypeData::Keyof { .. } => "KeyofType",
        TypeData::LexicalEnv { .. } => "LexicalEnvType",
        TypeData::EnumValue { .. } => "EnumValueType",
    }
}

pub fn class_name_of(scene: &Scene, class_sig_id: i32) -> String {
    if class_sig_id < 0 {
        return String::new();
    }
    scene
        .registry
        .class_sig_canonicalizer
        .get(class_sig_id as usize)
        .map(|signature| signature.class_name.clone())
        .unwrap_or_default()
}

pub fn type_dto(scene: &Scene, type_id: u32) -> TypeDto {
    let Some(data) = scene.registry.type_canonicalizer.get(type_id) else {
        return TypeDto {
            id: type_id,
            kind: "UnknownType".to_string(),
            text: type_to_string(&scene.registry, type_id),
            name: String::new(),
            class_sig_id: None,
            element_type_id: None,
            dimensions: None,
            declaring_project: None,
            declaring_file: None,
            element_types: None,
            type_parameters: None,
            declaring_namespace: None,
            function_signature: None,
            readonly: None,
        };
    };
    let mut element_types: Option<Vec<TypeDto>> = None;
    let (name, class_sig_id, element_type_id, dimensions) = match &data {
        TypeData::Class { class_sig_id, temp_sig_id, .. } => {
            if *class_sig_id > 0 {
                (class_name_of(scene, *class_sig_id), Some(*class_sig_id), None, None)
            } else if let Some(temp_id) = temp_sig_id {
                match scene.registry.temp_class_sig_canonicalizer.get(*temp_id as usize) {
                    Some(signature) => (signature.class_name.clone(), None, None, None),
                    None => (String::new(), None, None, None),
                }
            } else {
                (String::new(), None, None, None)
            }
        }
        TypeData::UnclearReference { name, .. } => (name.clone(), None, None, None),
        TypeData::Generic { name, .. } => (name.clone(), None, None, None),
        TypeData::AliasType { alias_name, .. } => (alias_name.clone(), None, None, None),
        TypeData::AnnotationNamespace { namespace_sig_id } => (
            scene
                .registry
                .namespace_sig_canonicalizer
                .get(*namespace_sig_id as usize)
                .map(|signature| signature.namespace_name.clone())
                .unwrap_or_default(),
            None,
            None,
            None,
        ),
        TypeData::Array { base_type_id, dimension, .. } => {
            element_types = Some(vec![type_dto(scene, *base_type_id)]);
            (String::new(), None, Some(*base_type_id), Some(*dimension))
        }
        TypeData::Union { type_ids, .. } | TypeData::Intersection { type_ids } => {
            element_types = Some(type_ids.iter().map(|id| type_dto(scene, *id)).collect());
            (String::new(), None, None, None)
        }
        TypeData::Tuple { type_ids, .. } => {
            element_types = Some(type_ids.iter().map(|id| type_dto(scene, *id)).collect());
            (String::new(), None, None, None)
        }
        _ => (String::new(), None, None, None),
    };
    let (declaring_project, declaring_file) = class_location(scene, class_sig_id);
    TypeDto {
        declaring_project,
        declaring_file,
        element_types,
        declaring_namespace: class_namespace(scene, class_sig_id),
        function_signature: match &data {
            TypeData::Function { method_sig_id, temp_sig_id, .. } => Some(arkanalyzer::method_signature_json(scene, *method_sig_id, *temp_sig_id)),
            _ => None,
        },
        type_parameters: match &data {
            TypeData::Class { real_generic_type_ids: Some(ids), .. }
            | TypeData::UnclearReference { real_generic_type_ids: Some(ids), .. }
            | TypeData::AliasType { real_generic_type_ids: Some(ids), .. } => Some(ids.iter().map(|id| type_dto(scene, *id)).collect()),
            _ => None,
        },
        readonly: match &data {
            TypeData::Array { readonly_flag, .. } => *readonly_flag,
            _ => None,
        },
        id: type_id,
        kind: kind_name(&data).to_string(),
        text: type_to_string(&scene.registry, type_id),
        name,
        class_sig_id,
        element_type_id,
        dimensions,
    }
}

fn class_namespace(scene: &Scene, class_sig_id: Option<i32>) -> Option<String> {
    let class_sig_id = class_sig_id.filter(|id| *id > 0)?;
    let signature = scene.registry.class_sig_canonicalizer.get(class_sig_id as usize)?;
    let mut path: Vec<String> = Vec::new();
    let mut namespace_id = signature.declaring_namespace_sig_id;
    while let Some(id) = namespace_id {
        let namespace = scene.registry.namespace_sig_canonicalizer.get_model(id as usize)?;
        path.push(namespace.get_name(&scene.registry));
        namespace_id = namespace.declaring_namespace_sig_id;
    }
    if path.is_empty() {
        return None;
    }
    path.reverse();
    Some(path.join("."))
}

fn class_location(scene: &Scene, class_sig_id: Option<i32>) -> (Option<String>, Option<String>) {
    let Some(class_sig_id) = class_sig_id else {
        return (None, None);
    };
    if class_sig_id < 0 {
        return (None, None);
    }
    let Some(class_signature) = scene.registry.class_sig_canonicalizer.get(class_sig_id as usize) else {
        return (None, None);
    };
    let project = scene
        .registry
        .file_sig_canonicalizer
        .get(class_signature.declaring_file_sig_id.max(0) as usize)
        .map(|file| file.project_name.clone());
    let file = scene
        .registry
        .file_sig_canonicalizer
        .get(class_signature.declaring_file_sig_id.max(0) as usize)
        .map(|file| file.file_name.clone());
    (project, file)
}
