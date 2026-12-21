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

use arkanalyzer::Scene;
use napi_derive::napi;

use crate::convert::position::{PositionDto, full_position_to_dto};

#[napi(object)]
pub struct ImportDto {
    pub name: String,
    pub origin_name: String,
    pub from: Option<String>,
    pub is_default: bool,
    pub is_namespace: bool,
    pub kind: String,
    pub position: PositionDto,
}

#[napi(object)]
pub struct ExportDto {
    pub name: String,
    pub origin_name: String,
    pub from: Option<String>,
    pub export_type: u32,
    pub is_default: bool,
    pub modifiers: u32,
    pub ark_export_kind: String,
    pub ark_export_name: String,
    pub position: PositionDto,
}

#[napi(object)]
pub struct DiagnosticDto {
    pub file_path: String,
    pub start: u32,
    pub end: u32,
    pub code: String,
    pub message: String,
}

pub fn import_dto(reg: &arkanalyzer_core::registry::Registry, info: &arkanalyzer::model::ark_import::ImportInfo) -> ImportDto {
    let _ = reg;
    ImportDto {
        name: info.get_import_clause_name().to_string(),
        origin_name: info.get_origin_name(),
        from: info.get_from().map(|value| value.to_string()),
        is_default: info.is_default(),
        is_namespace: info.get_import_type_tag() == arkanalyzer::model::ark_import::import_type::NAMESPACE_IMPORT,
        kind: info.get_import_type().to_string(),
        position: full_position_to_dto(Some(&info.origin_full_position)),
    }
}

pub fn export_dto(info: &arkanalyzer::model::ark_export::ExportInfo, reg: &arkanalyzer_core::registry::Registry) -> ExportDto {
    use arkanalyzer::model::ark_export::ExportRef;
    let (kind, name) = match info.ark_export.as_ref() {
        Some(ExportRef::Local(name)) => ("local".to_string(), name.to_string()),
        Some(ExportRef::Class(id)) => (
            "class".to_string(),
            reg.class_sig_canonicalizer.get_model(*id as usize).map(|class| class.get_name(reg)).unwrap_or_default(),
        ),
        Some(ExportRef::Namespace(id)) => (
            "namespace".to_string(),
            reg.namespace_sig_canonicalizer.get_model(*id as usize).map(|namespace| namespace.get_name(reg)).unwrap_or_default(),
        ),
        Some(ExportRef::Method(_)) => ("method".to_string(), String::new()),
        None => (String::new(), String::new()),
    };
    ExportDto {
        name: info.get_export_clause_name().to_string(),
        origin_name: info.get_origin_name(),
        from: info.get_from().map(|value| value.to_string()),
        export_type: info.get_export_clause_type(),
        is_default: info.is_default(),
        modifiers: info.base.get_modifiers(),
        ark_export_kind: kind,
        ark_export_name: name,
        position: full_position_to_dto(Some(&info.get_origin_full_position())),
    }
}

pub fn diagnostics_dto(scene: &Scene) -> Vec<DiagnosticDto> {
    scene
        .parse_diagnostics
        .iter()
        .map(|diagnostic| DiagnosticDto {
            file_path: diagnostic.file_path.clone(),
            start: diagnostic.start,
            end: diagnostic.end,
            code: diagnostic.code.clone(),
            message: diagnostic.message.clone(),
        })
        .collect()
}
