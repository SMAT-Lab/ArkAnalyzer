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

//! Statement and value bindings.

use arkanalyzer::{Scene, TypeData};
use napi_derive::napi;

use crate::convert::TypeDto;
use crate::convert::r#type::{class_name_of, type_dto};
use crate::error::guard;
use crate::shared::{SharedScene, stmt_kind_name, stmt_text, value_kind_name, value_text, with_scene, with_scene_ref};

fn value_type_id(scene: &Scene, value_id: u32) -> u32 {
    use arkanalyzer::ValueData;
    match scene.ir_arena.value(value_id.into()) {
        ValueData::Local(local) => local.type_id,
        ValueData::Constant(constant) => constant.get_type_id(),
        ValueData::ParameterRef { param_type_id, .. } => *param_type_id,
        ValueData::ThisRef { type_id } => *type_id,
        ValueData::CaughtExceptionRef { type_id } => *type_id,
        ValueData::ClosureFieldRef { type_id, .. } => *type_id,
        ValueData::CastExpr { type_id, .. } => *type_id,
        ValueData::UnopExpr { type_id, .. } => *type_id,
        ValueData::NewExpr { class_type_id } => *class_type_id,
        ValueData::ConditionExpr { binop } => binop.type_id,
        ValueData::InstanceFieldRef { field, .. } | ValueData::StaticFieldRef { field } => field.instantiated_type().map(|id| id.get()).unwrap_or(0),
        _ => 0,
    }
}

#[napi]
pub struct NativeStmt {
    pub(crate) scene: SharedScene,
    pub(crate) id: u32,
}

#[napi]
impl NativeStmt {
    #[napi(getter)]
    pub fn id(&self) -> u32 {
        self.id
    }

    #[napi(getter)]
    pub fn kind(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("stmt.kind", move || with_scene_ref(&scene, |scene| Ok(stmt_kind_name(id, scene))))
    }

    #[napi(js_name = "getText")]
    pub fn get_text(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("stmt.getText", move || with_scene(&scene, |scene| Ok(stmt_text(scene, id))))
    }

    #[napi(js_name = "getPosition")]
    pub fn get_position(&self) -> napi::Result<crate::convert::PositionDto> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("stmt.getPosition", move || {
            with_scene_ref(&scene, |scene| {
                Ok(crate::convert::position::full_position_to_dto(
                    scene.ir_arena.stmt(id.into()).common.get_origin_full_position().as_ref(),
                ))
            })
        })
    }

    #[napi(js_name = "getValues")]
    pub fn get_values(&self) -> napi::Result<Vec<NativeValue>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("stmt.getValues", move || {
            with_scene_ref(&scene_handle, |scene| {
                let mut uses = Vec::new();
                scene.ir_arena.stmt_uses(id.into(), &mut uses);
                Ok(uses
                    .into_iter()
                    .map(|value_id| NativeValue {
                        scene: scene_handle.clone(),
                        id: value_id.into(),
                    })
                    .collect())
            })
        })
    }
}

#[napi]
pub struct NativeValue {
    pub(crate) scene: SharedScene,
    pub(crate) id: u32,
}

#[napi]
impl NativeValue {
    #[napi(getter)]
    pub fn id(&self) -> u32 {
        self.id
    }

    #[napi(getter)]
    pub fn kind(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("value.kind", move || with_scene_ref(&scene, |scene| Ok(value_kind_name(id, scene))))
    }

    #[napi(js_name = "getText")]
    pub fn get_text(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("value.getText", move || with_scene(&scene, |scene| Ok(value_text(scene, id))))
    }

    #[napi(js_name = "getName")]
    pub fn get_name(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("value.getName", move || {
            with_scene_ref(&scene, |scene| {
                Ok(match scene.ir_arena.value(id.into()) {
                    arkanalyzer::ValueData::Local(local) => scene.ir_arena.strings.get(local.name_id).to_string(),
                    arkanalyzer::ValueData::Constant(constant) => constant.get_value(&scene.ir_arena.strings).to_string(),
                    arkanalyzer::ValueData::GlobalRef { name_id, .. } => scene.ir_arena.strings.get(*name_id).to_string(),
                    _ => String::new(),
                })
            })
        })
    }

    #[napi(js_name = "getType")]
    pub fn get_type(&self) -> napi::Result<TypeDto> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("value.getType", move || {
            with_scene_ref(&scene, |scene| {
                let type_id = value_type_id(scene, id);
                Ok(type_dto(scene, type_id))
            })
        })
    }

    #[napi(js_name = "getTypeText")]
    pub fn get_type_text(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("value.getTypeText", move || {
            with_scene_ref(&scene, |scene| {
                let type_id = value_type_id(scene, id);
                Ok(arkanalyzer::type_to_string(&scene.registry, type_id))
            })
        })
    }

    #[napi(js_name = "getClassName")]
    pub fn get_class_name(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("value.getClassName", move || {
            with_scene_ref(&scene, |scene| {
                let type_id = value_type_id(scene, id);
                Ok(match scene.registry.type_canonicalizer.get(type_id) {
                    Some(TypeData::Class { class_sig_id, .. }) => class_name_of(scene, class_sig_id),
                    _ => String::new(),
                })
            })
        })
    }

    #[napi(js_name = "isLocal")]
    pub fn is_local(&self) -> napi::Result<bool> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("value.isLocal", move || {
            with_scene_ref(&scene, |scene| Ok(matches!(scene.ir_arena.value(id.into()), arkanalyzer::ValueData::Local(_))))
        })
    }

    #[napi(js_name = "isConstant")]
    pub fn is_constant(&self) -> napi::Result<bool> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("value.isConstant", move || {
            with_scene_ref(&scene, |scene| Ok(matches!(scene.ir_arena.value(id.into()), arkanalyzer::ValueData::Constant(_))))
        })
    }

    #[napi(js_name = "getConstFlag")]
    pub fn get_const_flag(&self) -> napi::Result<bool> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("value.getConstFlag", move || {
            with_scene_ref(&scene, |scene| {
                Ok(match scene.ir_arena.value(id.into()) {
                    arkanalyzer::ValueData::Local(local) => local.get_const_flag(),
                    _ => false,
                })
            })
        })
    }

    #[napi(js_name = "getDeclaringStmt")]
    pub fn get_declaring_stmt(&self) -> napi::Result<Option<NativeStmt>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("value.getDeclaringStmt", move || {
            with_scene_ref(&scene_handle, |scene| {
                Ok(match scene.ir_arena.value(id.into()) {
                    arkanalyzer::ValueData::Local(local) => local.get_declaring_stmt().map(|stmt| NativeStmt {
                        scene: scene_handle.clone(),
                        id: stmt.get(),
                    }),
                    _ => None,
                })
            })
        })
    }

    #[napi(js_name = "getUsedStmts")]
    pub fn get_used_stmts(&self) -> napi::Result<Vec<NativeStmt>> {
        let scene_handle = self.scene.clone();
        let id = self.id;
        guard("value.getUsedStmts", move || {
            with_scene_ref(&scene_handle, |scene| {
                let used = match scene.ir_arena.value(id.into()) {
                    arkanalyzer::ValueData::Local(_) | arkanalyzer::ValueData::GlobalRef { .. } => scene.ir_arena.used_stmts.get(&id.into()).map(|stmts| (**stmts).clone()).unwrap_or_default(),
                    _ => Vec::new(),
                };
                Ok(used
                    .into_iter()
                    .map(|stmt_id| NativeStmt {
                        scene: scene_handle.clone(),
                        id: stmt_id.into(),
                    })
                    .collect())
            })
        })
    }
}

#[napi]
pub struct NativeType {
    pub(crate) scene: SharedScene,
    pub(crate) id: u32,
}

#[napi]
impl NativeType {
    #[napi(getter)]
    pub fn id(&self) -> u32 {
        self.id
    }

    #[napi(js_name = "getText")]
    pub fn get_text(&self) -> napi::Result<String> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("type.getText", move || with_scene_ref(&scene, |scene| Ok(arkanalyzer::type_to_string(&scene.registry, id))))
    }

    #[napi(js_name = "toDto")]
    pub fn to_dto(&self) -> napi::Result<TypeDto> {
        let scene = self.scene.clone();
        let id = self.id;
        guard("type.toDto", move || with_scene_ref(&scene, |scene| Ok(type_dto(scene, id))))
    }
}

pub fn value_dto(scene: &mut Scene, value_id: u32) -> ValueDto {
    let kind = value_kind_name(value_id, scene);
    let text = value_text(scene, value_id);
    let type_text = type_dto(scene, value_type_id(scene, value_id));
    ValueDto {
        id: value_id,
        kind,
        text,
        r#type: type_text,
    }
}

#[napi(object)]
pub struct ValueDto {
    pub id: u32,
    pub kind: String,
    pub text: String,
    pub r#type: TypeDto,
}
