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

use crate::base::ir::SharedStr;
use crate::base::position::FullPosition;
use crate::model::ark_base_model::{BaseModel, base_model_tag};
use crate::model::ark_body::ArkBody;
use crate::model::ark_signature::MethodSignature;
use crate::registry::Registry;
use indexmap::IndexMap;

#[derive(Clone, Debug)]
pub struct ArkMethod {
    pub base: BaseModel,
    pub declaring_class_id: i32,
    pub outer_method_sig_id: Option<u32>,
    pub implement_sig_id: Option<u32>,
    pub declare_sig_ids: Option<Box<Vec<u32>>>,
    pub local_class_sig_ids: Option<Box<IndexMap<String, u32>>>,
    pub impl_origin_full_position: Option<FullPosition>,
    pub declare_origin_full_positions: Option<Box<Vec<FullPosition>>>,
    pub generic_type_ids: Option<Box<Vec<u32>>>,
    pub source_code: Option<Box<String>>,
    pub body: Option<std::sync::Arc<ArkBody>>,
    pub captured_globals: Option<Box<IndexMap<SharedStr, u32>>>,
    /// Whether the source carried an explicit return type annotation (undefined inferred from
    /// the body becomes void only when it did not).
    pub return_type_annotated: bool,
}

impl Default for ArkMethod {
    fn default() -> Self {
        Self {
            base: BaseModel::default(),
            declaring_class_id: -1,
            outer_method_sig_id: None,
            implement_sig_id: None,
            declare_sig_ids: None,
            local_class_sig_ids: None,
            impl_origin_full_position: None,
            declare_origin_full_positions: None,
            generic_type_ids: None,
            source_code: None,
            body: None,
            captured_globals: None,
            return_type_annotated: false,
        }
    }
}

impl ArkMethod {
    pub fn new(declaring_class_id: i32) -> Self {
        Self {
            declaring_class_id,
            ..Self::default()
        }
    }

    #[doc(alias = "getDeclaringClassID")]
    pub fn get_declaring_class_id(&self) -> i32 {
        self.declaring_class_id
    }

    #[doc(alias = "getDeclaringArkClass")]
    pub fn get_declaring_ark_class(&self, reg: &Registry) -> Option<crate::model::ark_class::ArkClass> {
        reg.class_sig_canonicalizer.get_model(self.declaring_class_id.max(0) as usize).cloned()
    }

    #[doc(alias = "getDeclaringArkFile")]
    pub fn get_declaring_ark_file(&self, reg: &Registry) -> Option<crate::model::ark_file::ArkFile> {
        self.get_declaring_ark_class(reg)?.get_declaring_ark_file(reg)
    }

    #[doc(alias = "getComments")]
    pub fn get_comments(&self) -> Vec<crate::model::ark_metadata::CommentItem> {
        self.base.get_comments()
    }

    #[doc(alias = "getTrailingComments")]
    pub fn get_trailing_comments(&self) -> Vec<crate::model::ark_metadata::CommentItem> {
        self.base.get_trailing_comments()
    }

    #[doc(alias = "getJsdoc")]
    pub fn get_jsdoc(&self) -> Vec<crate::model::ark_metadata::JsDocBlock> {
        self.base.get_jsdoc()
    }

    #[doc(alias = "getCode")]
    pub fn get_code(&self, reg: &Registry) -> Option<String> {
        if let Some(code) = &self.source_code {
            return Some(code.as_ref().clone());
        }
        let position = self
            .impl_origin_full_position
            .as_ref()
            .or_else(|| self.declare_origin_full_positions.as_ref().and_then(|positions| positions.first()))?;
        let file = self.get_declaring_ark_file(reg)?;
        crate::model::ark_file::slice_file_source(&file, position)
    }

    /// Returns the CFG index owned by this method's body.
    #[doc(alias = "getCfgID")]
    pub fn get_cfg_id(&self) -> Option<u32> {
        self.body.as_ref().and_then(|body| body.get_cfg())
    }

    /// Resolves this method's CFG through the scene that owns it.
    #[doc(alias = "getCfg")]
    pub fn get_cfg<'a>(&self, scene: &'a crate::scene::Scene) -> Option<&'a crate::graph::cfg::Cfg> {
        self.get_cfg_id().and_then(|id| scene.cfgs.get(id as usize))
    }
    #[doc(alias = "getImplementSigID")]
    pub fn get_implement_sig_id(&self) -> Option<u32> {
        self.implement_sig_id
    }
    #[doc(alias = "getDeclareSigIDs")]
    pub fn get_declare_sig_ids(&self) -> Option<&[u32]> {
        self.declare_sig_ids.as_deref().map(|ids| ids.as_slice())
    }
    #[doc(alias = "getOuterMethodSigID")]
    pub fn get_outer_method_sig_id(&self) -> Option<u32> {
        self.outer_method_sig_id
    }

    #[doc(alias = "getMethodSigID")]
    pub fn get_method_sig_id(&self) -> Option<u32> {
        self.implement_sig_id.or_else(|| self.declare_sig_ids.as_ref().and_then(|v| v.first().copied()))
    }

    #[doc(alias = "getSignature")]
    pub fn get_signature<'a>(&self, reg: &'a Registry) -> Option<&'a crate::model::ark_signature::MethodSignature> {
        if let Some(id) = self.implement_sig_id {
            if let Some(sig) = reg.method_sig_canonicalizer.get_ref(id as usize) {
                return Some(sig);
            }
        }
        if let Some(declares) = &self.declare_sig_ids {
            return declares.iter().find_map(|&id| reg.method_sig_canonicalizer.get_ref(id as usize));
        }
        None
    }

    #[doc(alias = "getName")]
    pub fn get_name(&self, reg: &Registry) -> String {
        self.get_signature(reg).map(|s| s.method_sub_signature.method_name.to_string()).unwrap_or_default()
    }

    #[doc(alias = "getLanguage")]
    pub fn get_language(&self, reg: &Registry) -> i32 {
        reg.class_sig_canonicalizer
            .get_model(self.declaring_class_id.max(0) as usize)
            .map(|class| class.get_language(reg))
            .unwrap_or(-1)
    }

    #[doc(alias = "getReturnTypeID")]
    pub fn get_return_type_id(&self, reg: &Registry) -> u32 {
        self.get_signature(reg).map(|s| s.method_sub_signature.return_type_id).unwrap_or(0)
    }

    #[doc(alias = "getParameters")]
    pub fn get_parameters(&self, reg: &Registry) -> Vec<crate::model::ark_signature::MethodParameter> {
        self.get_signature(reg).map(|s| s.method_sub_signature.parameters.clone()).unwrap_or_default()
    }
    #[doc(alias = "getDecorators")]
    pub fn get_decorators(&self) -> Vec<crate::base::decorator::Decorator> {
        self.base.get_decorators().to_vec()
    }

    #[doc(alias = "getBody")]
    pub fn get_body(&self) -> Option<&ArkBody> {
        self.body.as_deref()
    }
    #[doc(alias = "getBodyMut")]
    pub fn get_body_mut(&mut self) -> Option<&mut ArkBody> {
        self.body.as_mut().map(std::sync::Arc::make_mut)
    }
    #[doc(alias = "setBody")]
    pub fn set_body(&mut self, body: ArkBody) {
        self.body = Some(std::sync::Arc::new(body));
    }

    #[doc(alias = "getImplOriginFullPosition")]
    pub fn get_impl_origin_full_position(&self) -> Option<FullPosition> {
        self.impl_origin_full_position
    }
    #[doc(alias = "setImplOriginFullPosition")]
    pub fn set_impl_origin_full_position(&mut self, position: FullPosition) {
        self.impl_origin_full_position = Some(position);
    }

    #[doc(alias = "getGenericTypeIDs")]
    pub fn get_generic_type_ids(&self) -> Option<&[u32]> {
        self.generic_type_ids.as_deref().map(|ids| ids.as_slice())
    }
    #[doc(alias = "setGenericTypeIDs")]
    pub fn set_generic_type_ids(&mut self, ids: Option<Vec<u32>>) {
        self.generic_type_ids = ids.map(Box::new);
    }

    #[doc(alias = "isGenerated")]
    pub fn is_generated(&self) -> bool {
        self.base.contains_tag(base_model_tag::GENERATED)
    }
    #[doc(alias = "setGenerated")]
    #[doc(alias = "setIsGeneratedFlag")]
    pub fn set_generated(&mut self, v: bool) {
        if v {
            self.base.add_tag(base_model_tag::GENERATED);
        } else {
            self.base.remove_tag(base_model_tag::GENERATED);
        }
    }
    #[doc(alias = "getAsteriskToken")]
    pub fn get_asterisk_token(&self) -> bool {
        self.base.contains_tag(base_model_tag::ASTERISK_TOKEN)
    }
    #[doc(alias = "setAsteriskToken")]
    pub fn set_asterisk_token(&mut self, v: bool) {
        if v {
            self.base.add_tag(base_model_tag::ASTERISK_TOKEN);
        } else {
            self.base.remove_tag(base_model_tag::ASTERISK_TOKEN);
        }
    }
    #[doc(alias = "getQuestionToken")]
    pub fn get_question_token(&self) -> bool {
        self.base.contains_tag(base_model_tag::QUESTION_TOKEN)
    }
    #[doc(alias = "setQuestionToken")]
    pub fn set_question_token(&mut self, v: bool) {
        if v {
            self.base.add_tag(base_model_tag::QUESTION_TOKEN);
        } else {
            self.base.remove_tag(base_model_tag::QUESTION_TOKEN);
        }
    }

    #[doc(alias = "isStatic")]
    pub fn is_static(&self) -> bool {
        self.base.is_static()
    }
    #[doc(alias = "setModifiers")]
    pub fn set_modifiers(&mut self, modifiers: u32) {
        self.base.set_modifiers(modifiers);
    }
    #[doc(alias = "setDecorators")]
    pub fn set_decorators(&mut self, decorators: Vec<crate::base::decorator::Decorator>) {
        self.base.set_decorators(decorators);
    }
    #[doc(alias = "getModifiers")]
    pub fn get_modifiers(&self) -> u32 {
        self.base.get_modifiers()
    }

    #[doc(alias = "setDeclareSignatures")]
    pub fn set_declare_signatures(&mut self, reg: &mut Registry, signatures: Vec<MethodSignature>) {
        let ids: Vec<u32> = signatures.iter().map(|s| reg.method_sig_canonicalizer.get_or_create_id(s) as u32).collect();
        self.declare_sig_ids = Some(Box::new(ids));
    }

    #[doc(alias = "setImplementationSignature")]
    pub fn set_implementation_signature(&mut self, reg: &mut Registry, signature: MethodSignature) {
        let id = reg.method_sig_canonicalizer.get_or_create_id(&signature);
        self.implement_sig_id = Some(id as u32);
        let impl_params = signature.method_sub_signature.parameters.clone();
        if let Some(canonical) = reg.method_sig_canonicalizer.get_mut(id) {
            let names_differ =
                canonical.method_sub_signature.parameters.len() != impl_params.len() || canonical.method_sub_signature.parameters.iter().zip(&impl_params).any(|(a, b)| a.name != b.name);
            if names_differ {
                canonical.method_sub_signature.parameters = impl_params;
            }
        }
        let mut should_set = true;
        if let Some(existing) = reg.method_sig_canonicalizer.get_model(id) {
            if self.declaring_class_id > 0 && self.declaring_class_id == existing.declaring_class_id {
                should_set = false;
            }
        }
        if should_set {
            reg.method_sig_canonicalizer.set_model(id, self.clone());
        }
    }

    #[doc(alias = "getDeclareSignatures")]
    pub fn get_declare_signatures(&self, reg: &Registry) -> Option<Vec<MethodSignature>> {
        let ids = self.declare_sig_ids.as_ref()?;
        let mut sigs = Vec::new();
        for &id in ids.iter() {
            if let Some(sig) = reg.method_sig_canonicalizer.get(id as usize) {
                sigs.push(sig);
            }
        }
        Some(sigs)
    }

    #[doc(alias = "getImplementationSignature")]
    pub fn get_implementation_signature(&self, reg: &Registry) -> Option<MethodSignature> {
        let id = self.implement_sig_id?;
        reg.method_sig_canonicalizer.get(id as usize)
    }

    #[doc(alias = "getDeclareOriginFullPositions")]
    pub fn get_declare_origin_full_positions(&self) -> Option<&[FullPosition]> {
        self.declare_origin_full_positions.as_deref().map(|positions| positions.as_slice())
    }
    #[doc(alias = "setDeclareOriginFullPositions")]
    pub fn set_declare_origin_full_positions(&mut self, positions: Vec<FullPosition>) {
        self.declare_origin_full_positions = Some(Box::new(positions));
    }

    #[doc(alias = "getDeclareSignatureIndex")]
    pub fn get_declare_signature_index(&self, reg: &Registry, target: &MethodSignature) -> i32 {
        let declares = match self.get_declare_signatures(reg) {
            Some(d) => d,
            None => return -1,
        };
        for (i, sig) in declares.iter().enumerate() {
            if sig.is_match(target) {
                return i as i32;
            }
        }
        -1
    }

    pub fn validate(&self, reg: &Registry) -> bool {
        let declare_signatures = self.get_declare_signatures(reg);
        let declare_positions = self.declare_origin_full_positions.as_ref();
        let signature = self.get_implementation_signature(reg);
        let origin_position = self.impl_origin_full_position;
        if declare_signatures.is_none() && signature.is_none() {
            return false;
        }
        if declare_signatures.is_none() != declare_positions.is_none() {
            return false;
        }
        if let (Some(ds), Some(dp)) = (&declare_signatures, declare_positions) {
            if ds.len() != dp.len() {
                return false;
            }
        }
        if signature.is_none() != origin_position.is_none() {
            return false;
        }
        self.declaring_class_id != 0
    }

    #[doc(alias = "getReturnType")]
    pub fn get_return_type(&self, reg: &Registry) -> Option<crate::base::r#type::TypeData> {
        reg.type_canonicalizer.get(self.get_return_type_id(reg))
    }

    #[doc(alias = "isDefaultArkMethod")]
    pub fn is_default_ark_method(&self, reg: &Registry) -> bool {
        self.get_name(reg) == crate::base::names::synthetic::DEFAULT_ARK_METHOD_NAME
    }

    #[doc(alias = "isAnonymousMethod")]
    pub fn is_anonymous_method(&self, reg: &Registry) -> bool {
        self.get_name(reg).starts_with(crate::base::names::synthetic::ANONYMOUS_METHOD_PREFIX)
    }

    #[doc(alias = "isGenericsMethod")]
    pub fn is_generics_method(&self) -> bool {
        self.generic_type_ids.is_some()
    }

    #[doc(alias = "isPublic")]
    pub fn is_public(&self) -> bool {
        self.base.is_public()
    }

    #[doc(alias = "getParameterRefs")]
    pub fn get_parameter_refs(&self, scene: &crate::scene::Scene) -> Vec<crate::base::ids::ValueId> {
        let mut refs = Vec::new();
        let Some(cfg) = self.get_cfg(scene) else { return refs };
        for stmt_id in cfg.iter_stmts() {
            let crate::base::ir::StmtKind::Assign { right, .. } = &scene.ir_arena.stmt(stmt_id).kind else {
                continue;
            };
            if matches!(scene.ir_arena.value(*right), crate::base::ir::ValueData::ParameterRef { .. }) {
                refs.push(*right);
            }
        }
        refs
    }

    #[doc(alias = "getThisInstance")]
    pub fn get_this_instance(&self, scene: &crate::scene::Scene) -> Option<crate::base::ids::ValueId> {
        let cfg = self.get_cfg(scene)?;
        for stmt_id in cfg.iter_stmts() {
            let crate::base::ir::StmtKind::Assign { left, right } = &scene.ir_arena.stmt(stmt_id).kind else {
                continue;
            };
            if matches!(scene.ir_arena.value(*right), crate::base::ir::ValueData::ThisRef { .. }) {
                return Some(*left);
            }
        }
        None
    }

    #[doc(alias = "getReturnValues")]
    pub fn get_return_values(&self, scene: &crate::scene::Scene) -> Vec<crate::base::ids::ValueId> {
        let mut values = Vec::new();
        let Some(cfg) = self.get_cfg(scene) else { return values };
        for stmt_id in cfg.iter_stmts() {
            let crate::base::ir::StmtKind::Return { op } = &scene.ir_arena.stmt(stmt_id).kind else {
                continue;
            };
            values.push(*op);
        }
        values
    }

    #[doc(alias = "getReturnStmt")]
    pub fn get_return_stmt(&self, scene: &crate::scene::Scene) -> Vec<crate::base::ids::StmtId> {
        let mut stmts = Vec::new();
        let Some(cfg) = self.get_cfg(scene) else { return stmts };
        for stmt_id in cfg.iter_stmts() {
            if matches!(scene.ir_arena.stmt(stmt_id).kind, crate::base::ir::StmtKind::Return { .. }) {
                stmts.push(stmt_id);
            }
        }
        stmts
    }

    #[doc(alias = "getReturnVoidStmt")]
    pub fn get_return_void_stmt(&self, scene: &crate::scene::Scene) -> Vec<crate::base::ids::StmtId> {
        let mut stmts = Vec::new();
        let Some(cfg) = self.get_cfg(scene) else { return stmts };
        for stmt_id in cfg.iter_stmts() {
            if matches!(scene.ir_arena.stmt(stmt_id).kind, crate::base::ir::StmtKind::ReturnVoid) {
                stmts.push(stmt_id);
            }
        }
        stmts
    }

    #[doc(alias = "getViewTree")]
    pub fn get_view_tree(&self, scene: &crate::scene::Scene) -> crate::graph::viewtree::ViewTree {
        crate::graph::viewtree::build_view_tree_for_method(scene, self)
    }

    #[doc(alias = "hasViewTree")]
    pub fn has_view_tree(&self, scene: &crate::scene::Scene) -> bool {
        self.get_view_tree(scene).get_root().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloned_method_shares_body_until_written() {
        let mut method = ArkMethod::default();
        method.set_body(ArkBody::new(crate::model::ark_body::LocalMap::new(), 7));
        let mut clone = method.clone();
        assert_eq!(clone.get_body().and_then(|body| body.get_cfg()), Some(7));
        clone.get_body_mut().expect("body").set_cfg(9);
        assert_eq!(clone.get_body().and_then(|body| body.get_cfg()), Some(9));
        assert_eq!(method.get_body().and_then(|body| body.get_cfg()), Some(7), "copy-on-write must not leak into the original");
    }
}
