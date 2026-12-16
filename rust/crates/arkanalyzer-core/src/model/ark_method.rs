use crate::base::position::FullPosition;
use crate::common::registry::Registry;
use crate::model::ark_base_model::{BaseModel, base_model_tag};
use crate::model::ark_body::ArkBody;
use crate::model::ark_signature::MethodSignature;
use indexmap::IndexMap;

#[derive(Clone, Debug)]
pub struct ArkMethod {
    pub base: BaseModel,
    pub declaring_class_id: i32,
    pub outer_method_sig_id: Option<u32>,
    pub implement_sig_id: Option<u32>,
    pub declare_sig_ids: Option<Vec<u32>>,
    pub local_class_sig_ids: Option<IndexMap<String, u32>>,
    pub impl_origin_full_position: Option<FullPosition>,
    pub declare_origin_full_positions: Option<Vec<FullPosition>>,
    pub generic_type_ids: Option<Vec<u32>>,
    pub source_code: Option<String>,
    pub body: Option<ArkBody>,
    pub captured_globals: IndexMap<String, u32>,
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
            captured_globals: IndexMap::new(),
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

    pub fn get_declaring_class_id(&self) -> i32 {
        self.declaring_class_id
    }

    pub fn get_declaring_ark_class(&self, reg: &Registry) -> Option<crate::model::ark_class::ArkClass> {
        reg.class_sig_canonicalizer.get_model(self.declaring_class_id.max(0) as usize).cloned()
    }

    pub fn get_declaring_ark_file(&self, reg: &Registry) -> Option<crate::model::ark_file::ArkFile> {
        self.get_declaring_ark_class(reg)?.get_declaring_ark_file(reg)
    }

    pub fn get_comments(&self) -> Vec<crate::model::ark_metadata::CommentItem> {
        self.base.get_comments()
    }

    pub fn get_trailing_comments(&self) -> Vec<crate::model::ark_metadata::CommentItem> {
        self.base.get_trailing_comments()
    }

    pub fn get_jsdoc(&self) -> Vec<crate::model::ark_metadata::JsDocBlock> {
        self.base.get_jsdoc()
    }

    pub fn get_code(&self, reg: &Registry) -> Option<String> {
        if let Some(code) = &self.source_code {
            return Some(code.clone());
        }
        let position = self
            .impl_origin_full_position
            .as_ref()
            .or_else(|| self.declare_origin_full_positions.as_ref().and_then(|positions| positions.first()))?;
        let file = self.get_declaring_ark_file(reg)?;
        crate::model::ark_file::slice_file_source(&file, position)
    }

    /// Returns the CFG index owned by this method's body.
    pub fn get_cfg_id(&self) -> Option<u32> {
        self.body.as_ref().and_then(|body| body.get_cfg())
    }

    /// Resolves this method's CFG through the scene that owns it.
    pub fn get_cfg<'a>(&self, scene: &'a crate::scene::Scene) -> Option<&'a crate::graph::cfg::Cfg> {
        self.get_cfg_id().and_then(|id| scene.cfgs.get(id as usize))
    }
    pub fn get_implement_sig_id(&self) -> Option<u32> {
        self.implement_sig_id
    }
    pub fn get_declare_sig_ids(&self) -> Option<&[u32]> {
        self.declare_sig_ids.as_deref()
    }
    pub fn get_outer_method_sig_id(&self) -> Option<u32> {
        self.outer_method_sig_id
    }

    pub fn get_method_sig_id(&self) -> Option<u32> {
        self.implement_sig_id.or_else(|| self.declare_sig_ids.as_ref().and_then(|v| v.first().copied()))
    }

    pub fn get_signature<'a>(&self, reg: &'a Registry) -> Option<&'a crate::model::ark_signature::MethodSignature> {
        if let Some(id) = self.implement_sig_id {
            if let Some(sig) = reg.method_sig_canonicalizer.get_ref(id as usize) {
                return Some(sig);
            }
        }
        if let Some(declares) = &self.declare_sig_ids {
            for &id in declares {
                if let Some(sig) = reg.method_sig_canonicalizer.get_ref(id as usize) {
                    return Some(sig);
                }
            }
        }
        None
    }

    pub fn get_name(&self, reg: &Registry) -> String {
        self.get_signature(reg).map(|s| s.method_sub_signature.method_name.clone()).unwrap_or_default()
    }

    pub fn get_language(&self, reg: &Registry) -> i32 {
        reg.class_sig_canonicalizer
            .get_model(self.declaring_class_id.max(0) as usize)
            .map(|class| class.get_language(reg))
            .unwrap_or(-1)
    }

    pub fn get_return_type_id(&self, reg: &Registry) -> u32 {
        self.get_signature(reg).map(|s| s.method_sub_signature.return_type_id).unwrap_or(0)
    }

    pub fn get_parameters(&self, reg: &Registry) -> Vec<crate::model::ark_signature::MethodParameter> {
        self.get_signature(reg).map(|s| s.method_sub_signature.parameters.clone()).unwrap_or_default()
    }
    pub fn get_decorators(&self) -> Vec<crate::base::decorator::Decorator> {
        self.base.get_decorators().to_vec()
    }

    pub fn get_body(&self) -> Option<&ArkBody> {
        self.body.as_ref()
    }
    pub fn set_body(&mut self, body: ArkBody) {
        self.body = Some(body);
    }

    pub fn get_impl_origin_full_position(&self) -> Option<FullPosition> {
        self.impl_origin_full_position
    }
    pub fn set_impl_origin_full_position(&mut self, position: FullPosition) {
        self.impl_origin_full_position = Some(position);
    }

    pub fn get_generic_type_ids(&self) -> Option<&[u32]> {
        self.generic_type_ids.as_deref()
    }
    pub fn set_generic_type_ids(&mut self, ids: Option<Vec<u32>>) {
        self.generic_type_ids = ids;
    }

    pub fn is_generated(&self) -> bool {
        self.base.contains_tag(base_model_tag::GENERATED)
    }
    pub fn set_generated(&mut self, v: bool) {
        if v {
            self.base.add_tag(base_model_tag::GENERATED);
        } else {
            self.base.remove_tag(base_model_tag::GENERATED);
        }
    }
    pub fn get_asterisk_token(&self) -> bool {
        self.base.contains_tag(base_model_tag::ASTERISK_TOKEN)
    }
    pub fn set_asterisk_token(&mut self, v: bool) {
        if v {
            self.base.add_tag(base_model_tag::ASTERISK_TOKEN);
        } else {
            self.base.remove_tag(base_model_tag::ASTERISK_TOKEN);
        }
    }
    pub fn get_question_token(&self) -> bool {
        self.base.contains_tag(base_model_tag::QUESTION_TOKEN)
    }
    pub fn set_question_token(&mut self, v: bool) {
        if v {
            self.base.add_tag(base_model_tag::QUESTION_TOKEN);
        } else {
            self.base.remove_tag(base_model_tag::QUESTION_TOKEN);
        }
    }

    pub fn is_static(&self) -> bool {
        self.base.is_static()
    }
    pub fn set_modifiers(&mut self, modifiers: u32) {
        self.base.set_modifiers(modifiers);
    }
    pub fn set_decorators(&mut self, decorators: Vec<crate::base::decorator::Decorator>) {
        self.base.set_decorators(decorators);
    }
    pub fn get_modifiers(&self) -> u32 {
        self.base.get_modifiers()
    }

    pub fn set_declare_signatures(&mut self, reg: &mut Registry, signatures: Vec<MethodSignature>) {
        let ids: Vec<u32> = signatures.iter().map(|s| reg.method_sig_canonicalizer.get_or_create_id(s) as u32).collect();
        self.declare_sig_ids = Some(ids);
    }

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

    pub fn get_declare_signatures(&self, reg: &Registry) -> Option<Vec<MethodSignature>> {
        let ids = self.declare_sig_ids.as_ref()?;
        let mut sigs = Vec::new();
        for &id in ids {
            if let Some(sig) = reg.method_sig_canonicalizer.get(id as usize) {
                sigs.push(sig);
            }
        }
        Some(sigs)
    }

    pub fn get_implementation_signature(&self, reg: &Registry) -> Option<MethodSignature> {
        let id = self.implement_sig_id?;
        reg.method_sig_canonicalizer.get(id as usize)
    }

    pub fn get_declare_origin_full_positions(&self) -> Option<&[FullPosition]> {
        self.declare_origin_full_positions.as_deref()
    }
    pub fn set_declare_origin_full_positions(&mut self, positions: Vec<FullPosition>) {
        self.declare_origin_full_positions = Some(positions);
    }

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
}
