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

use super::CallArgs;
use super::LoweringEnv;
use super::LoweringState;
use super::ValueAndStmts;
use super::ValueTransformer;
use super::expressions::more_than_one_address;
use super::literals::identifier_text;
use super::lookup::find_class_signature_scoped;
use super::lookup::find_method_across_named_classes_with_args;
use super::lookup::find_method_signature_by_class_and_name;
use super::lookup::find_method_with_arity_in_class;
use super::lookup::find_object_constructor_signature;
use super::lookup::value_type_id;
use crate::base::ir::InvokeExprData;
use crate::base::ir::IrArena;
use crate::base::ir::SharedMethodSignature;
use crate::base::ir::StmtId;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::position::FullPosition;
use crate::base::r#type::TypeData;
use crate::frontend::arkts::builder::ark_signature_builder::ArkSignatureBuilder;
use crate::model::ark_signature::MethodSignature;
use crate::model::ark_signature::MethodSubSignature;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;
use arkanalyzer_parser::utilities::get_text;

struct PropertyInvokeState<'a> {
    owner: &'a mut ValueTransformer,
    arena: &'a mut IrArena,
    reg: &'a mut Registry,
    method_name: String,
    base_name: String,
    base_local: ValueId,
    base_positions: Vec<FullPosition>,
    args: &'a CallArgs,
    invoke_position: FullPosition,
    sub: MethodSubSignature,
}

impl<'a> PropertyInvokeState<'a> {
    fn invoke_data(&mut self, signature: MethodSignature, method_sig_id: i32, temp_method_sig_id: Option<u32>) -> InvokeExprData {
        InvokeExprData {
            signature: Some(SharedMethodSignature::new(signature)),
            method_name: Some(self.arena.intern_shared(&self.method_name)),
            method_sig_id,
            temp_method_sig_id,
            args: self.arena.intern_invoke_args(&self.args.arg_values),
            real_generic_type_ids: self.args.real_generic_type_ids.clone().map(Box::new),
            instantiated_type_id: None,
            spread_flags: self.args.spread_flags.clone().map(Box::new),
        }
    }

    fn super_property_invoke(&mut self) -> Option<(ValueId, Vec<FullPosition>)> {
        if self.base_name != crate::base::names::source::SUPER_NAME {
            return None;
        }
        let class = self.owner.declaring_class.clone()?;
        let super_name = class.get_super_class_name();
        let base = super_name.split('<').next().unwrap_or(&super_name).to_string();
        if base.is_empty() {
            return None;
        }
        let scoped = find_class_signature_scoped(self.reg, &base, class.get_declaring_file_id(), class.get_declaring_namespace_sig_id()).and_then(|super_signature| {
            let (class_sig_id, _) = self.reg.route_class_signature(&super_signature);
            self.reg
                .class_sig_canonicalizer
                .get_model(class_sig_id.max(0) as usize)
                .and_then(|super_class| super_class.get_method_ref_with_name(self.reg, &self.method_name))
                .and_then(|method| method.get_signature(self.reg).cloned())
        });
        let mut signature = scoped.or_else(|| find_method_signature_by_class_and_name(self.reg, &base, &self.method_name))?;
        signature.declaring_class_temp_sig_id = None;
        let (method_sig_id, temp_method_sig_id) = self.reg.route_method_signature(&signature);
        let invoke = self.invoke_data(signature, method_sig_id, temp_method_sig_id);
        let v = self.arena.add_value(ValueData::InstanceInvokeExpr {
            base: self.base_local,
            invoke: Box::new(invoke),
        });
        let mut pos = vec![self.invoke_position];
        pos.extend(self.base_positions.iter().copied());
        pos.extend(self.args.arg_positions.iter().copied());
        Some((v, pos))
    }

    fn builtin_object_property_invoke(&mut self) -> Option<(ValueId, Vec<FullPosition>)> {
        if self.base_name != crate::registry::type_ids::BUILTIN_OBJECT {
            return None;
        }
        let base_name = self.base_name.clone();
        self.owner.locals.shift_remove(&base_name);
        let object_sig = ValueTransformer::builtin_constructor_signature(self.reg, crate::registry::type_ids::BUILTIN_OBJECT)
            .unwrap_or_else(|| crate::registry::type_ids::builtin_class_signature(crate::registry::type_ids::BUILTIN_OBJECT));
        let (class_sig_id, temp_sig_id) = self.reg.route_class_signature(&object_sig);
        let object_ctor_sig = find_object_constructor_signature(self.reg, self.arena, &self.method_name, &self.args.arg_values);
        let msig = object_ctor_sig.unwrap_or_else(|| MethodSignature::new(class_sig_id, self.sub.clone(), temp_sig_id));
        let (method_sig_id, temp_method_sig_id) = self.reg.route_method_signature(&msig);
        let invoke = self.invoke_data(msig, method_sig_id, temp_method_sig_id);
        let v = self.arena.add_value(ValueData::StaticInvokeExpr { invoke: Box::new(invoke) });
        let mut pos = vec![self.invoke_position];
        pos.extend(self.args.arg_positions.iter().copied());
        Some((v, pos))
    }

    fn field_property_invoke(&mut self, base_type_id: u32) -> Option<(ValueId, Vec<FullPosition>)> {
        let base_class_sig = match self.reg.type_canonicalizer.get(base_type_id) {
            Some(TypeData::Class { class_sig_id, .. }) if class_sig_id > 0 => Some(class_sig_id),
            _ => None,
        };
        let field_hit = {
            let base_class = match base_class_sig {
                Some(class_sig_id) => self.reg.class_sig_canonicalizer.get_model(class_sig_id as usize),
                None => self.owner.declaring_class.as_ref(),
            };
            base_class
                .and_then(|class| class.get_field_ref_with_name(self.reg, &self.method_name))
                .map(|field| (field.get_field_sig_id(), field.get_type_id(self.reg)))
        };
        let (field_sig_id, field_type_id) = field_hit?;
        let function_signature = match self.reg.type_canonicalizer.get(field_type_id) {
            Some(TypeData::Function { method_sig_id, temp_sig_id, .. }) => {
                let direct = if method_sig_id >= 0 {
                    self.reg.method_sig_canonicalizer.get(method_sig_id as usize)
                } else {
                    None
                };
                direct.or_else(|| temp_sig_id.and_then(|id| self.reg.temp_method_sig_canonicalizer.get(id as usize)))
            }
            _ => None,
        };
        let mut signature = function_signature?;
        signature.declaring_class_temp_sig_id = None;
        let (method_sig_id, temp_method_sig_id) = self.reg.route_method_signature(&signature);
        let invoke = self.invoke_data(signature, method_sig_id, temp_method_sig_id);
        let field_value = self.arena.add_value(ValueData::InstanceFieldRef {
            base: self.base_local,
            field: crate::base::ir::FieldRefData::new(field_sig_id, None, None),
        });
        let v = self.arena.add_value(ValueData::PtrInvokeExpr {
            ptr: field_value,
            invoke: Box::new(invoke),
        });
        let mut pos = vec![self.invoke_position];
        pos.extend(self.base_positions.iter().copied());
        pos.extend(self.args.arg_positions.iter().copied());
        Some((v, pos))
    }

    fn adjust_same_class_signature(&mut self, msig: &mut MethodSignature, base_type_id: u32) {
        let base_class_sig_id = match self.reg.type_canonicalizer.get(base_type_id) {
            Some(TypeData::Class { class_sig_id, .. }) => Some(class_sig_id),
            _ => None,
        };
        let Some(base_class_sig_id) = base_class_sig_id else {
            return;
        };
        let same_class = self.owner.declaring_class.as_ref().map(|c| c.get_class_sig_id() == base_class_sig_id).unwrap_or(false);
        if !same_class {
            return;
        }
        let candidate = self
            .reg
            .class_sig_canonicalizer
            .get_model(base_class_sig_id as usize)
            .and_then(|cls| cls.method_name_index.get(&self.method_name).and_then(|ids| if ids.len() == 1 { Some(ids[0].get()) } else { None }));
        if let Some(id) = candidate
            && let Some(m) = self.reg.method_sig_canonicalizer.get_model(id as usize)
            && m.get_declare_sig_ids().is_none()
            && m.implement_sig_id.is_some()
            && let Some(sig) = m.get_signature(self.reg)
        {
            *msig = sig.clone();
        }
    }

    fn named_class_property_invoke(&mut self, base_type_id: u32) -> Option<(ValueId, Vec<FullPosition>)> {
        let base_class_sig = match self.reg.type_canonicalizer.get(base_type_id) {
            Some(TypeData::Class { class_sig_id, .. }) if class_sig_id > 0 => Some(class_sig_id),
            _ => None,
        };
        let named_class_sig = self.resolve_named_class_signature(base_type_id, base_class_sig);
        let mut signature = named_class_sig?;
        signature.declaring_class_temp_sig_id = None;
        let (fn_id, fn_temp) = self.reg.route_method_signature(&signature);
        let invoke = self.invoke_data(signature, fn_id, fn_temp);
        let v = self.arena.add_value(ValueData::InstanceInvokeExpr {
            base: self.base_local,
            invoke: Box::new(invoke),
        });
        let mut pos = vec![self.invoke_position];
        pos.extend(self.base_positions.iter().copied());
        pos.extend(self.args.arg_positions.iter().copied());
        Some((v, pos))
    }

    fn resolve_named_class_signature(&mut self, base_type_id: u32, base_class_sig: Option<i32>) -> Option<MethodSignature> {
        let candidates = self.named_class_candidate_names(base_type_id);
        if let Some(found) = self.find_direct_named_class_method(base_type_id) {
            return Some(found);
        }
        self.find_fallback_named_class_method(&candidates, base_class_sig.is_some())
    }

    fn named_class_candidate_names(&self, base_type_id: u32) -> Vec<String> {
        let mut wanted: Vec<String> = Vec::new();
        match self.reg.type_canonicalizer.get(base_type_id) {
            Some(TypeData::Class { class_sig_id, temp_sig_id, .. }) => {
                let signature = if class_sig_id > 0 {
                    self.reg.class_sig_canonicalizer.get(class_sig_id as usize)
                } else {
                    temp_sig_id.and_then(|temp_id| self.reg.temp_class_sig_canonicalizer.get(temp_id as usize))
                };
                if let Some(signature) = signature {
                    wanted.push(signature.class_name.clone());
                }
            }
            Some(TypeData::UnclearReference { name, .. }) => wanted.push(name.clone()),
            _ => {}
        }
        wanted.push(self.base_name.clone());
        let mut candidates: Vec<String> = Vec::new();
        for name in wanted {
            if name.is_empty() {
                continue;
            }
            if !candidates.contains(&name) {
                candidates.push(name.clone());
            }
            let ctor = format!("{name}Constructor");
            if !candidates.contains(&ctor) {
                candidates.push(ctor);
            }
        }
        candidates
    }

    fn find_direct_named_class_method(&mut self, base_type_id: u32) -> Option<MethodSignature> {
        let Some(TypeData::Class { class_sig_id, .. }) = self.reg.type_canonicalizer.get_ref(base_type_id) else {
            return None;
        };
        if *class_sig_id <= 0 {
            return None;
        }
        let class = self.reg.class_sig_canonicalizer.get_model(*class_sig_id as usize)?;
        find_method_with_arity_in_class(self.reg, class, &self.method_name, self.args.arg_values.len())
    }

    fn find_fallback_named_class_method(&mut self, candidates: &[String], sdk_only: bool) -> Option<MethodSignature> {
        // TS resolves an instance member on the receiver's class hierarchy and on SDK
        // declarations that share its simple name; project classes that only share the
        // name are not candidates once the receiver type is a clear class.
        for candidate in candidates {
            if let Some(signature) = find_method_across_named_classes_with_args(self.reg, candidate, &self.method_name, self.args.arg_values.len(), sdk_only) {
                return Some(signature);
            }
        }
        None
    }

    fn namespace_default_class_property_invoke(&mut self) -> Option<(ValueId, Vec<FullPosition>)> {
        let default_class = self.owner.resolve_namespace_member_default_class(self.reg, &self.base_name)?;
        let arg_count = self.args.arg_values.len();
        let mut method = default_class
            .get_method_with_name(self.reg, &self.method_name)
            .or_else(|| default_class.get_static_method_with_name(self.reg, &self.method_name));
        let matches_arity = |candidate: &crate::model::ark_method::ArkMethod| {
            candidate
                .get_signature(self.reg)
                .map(|signature| signature.method_sub_signature.parameters.len() == arg_count)
                .unwrap_or(false)
        };
        if method.as_ref().map(|candidate| !matches_arity(candidate)).unwrap_or(false) {
            if let Some(candidate) = default_class
                .get_methods(self.reg, true)
                .into_iter()
                .find(|candidate| candidate.get_name(self.reg) == self.method_name && matches_arity(candidate))
            {
                method = Some(candidate);
            }
        }
        let mut chosen_signature = method.as_ref().and_then(|candidate| candidate.get_signature(self.reg).cloned());
        if chosen_signature.as_ref().map(|signature| signature.method_sub_signature.parameters.len() != arg_count).unwrap_or(false) {
            let mut declare_signatures: Vec<MethodSignature> = method
                .as_ref()
                .and_then(|candidate| candidate.get_declare_sig_ids())
                .map(|ids| ids.iter().filter_map(|id| self.reg.method_sig_canonicalizer.get(*id as usize)).collect())
                .unwrap_or_default();
            declare_signatures.sort_by_key(|signature| signature.method_sub_signature.parameters.len());
            chosen_signature = declare_signatures
                .iter()
                .find(|signature| {
                    let parameters = &signature.method_sub_signature.parameters;
                    parameters.len() >= arg_count && parameters[arg_count..].iter().all(|parameter| parameter.optional)
                })
                .cloned()
                .or_else(|| declare_signatures.iter().find(|signature| signature.method_sub_signature.parameters.len() >= arg_count).cloned());
        }
        let mut signature = chosen_signature?;
        signature.declaring_class_sig_id = default_class.get_class_sig_id();
        signature.declaring_class_temp_sig_id = None;
        let (fn_id, fn_temp) = self.reg.route_method_signature(&signature);
        let invoke = self.invoke_data(signature, fn_id, fn_temp);
        let v = self.arena.add_value(ValueData::StaticInvokeExpr { invoke: Box::new(invoke) });
        let mut pos = vec![self.invoke_position];
        pos.extend(self.args.arg_positions.iter().copied());
        Some((v, pos))
    }

    fn namespace_member_class_property_invoke(&mut self) -> Option<(ValueId, Vec<FullPosition>)> {
        let target = self.owner.resolve_namespace_member_class(self.reg, &self.base_name, &self.method_name)?;
        let ctor = target
            .get_method_with_name(self.reg, crate::base::names::source::CONSTRUCTOR_NAME)
            .and_then(|method| method.get_signature(self.reg).cloned())?;
        let (ctor_id, ctor_temp) = self.reg.route_method_signature(&ctor);
        let invoke = InvokeExprData {
            signature: Some(SharedMethodSignature::new(ctor.clone())),
            method_name: Some(self.arena.intern_shared(crate::base::names::source::CONSTRUCTOR_NAME)),
            method_sig_id: ctor_id,
            temp_method_sig_id: ctor_temp,
            args: self.arena.intern_invoke_args(&self.args.arg_values),
            real_generic_type_ids: self.args.real_generic_type_ids.clone().map(Box::new),
            instantiated_type_id: None,
            spread_flags: self.args.spread_flags.clone().map(Box::new),
        };
        let v = self.arena.add_value(ValueData::InstanceInvokeExpr {
            base: self.base_local,
            invoke: Box::new(invoke),
        });
        let mut pos = vec![self.invoke_position];
        pos.extend(self.base_positions.iter().copied());
        pos.extend(self.args.arg_positions.iter().copied());
        Some((v, pos))
    }

    fn fallback_property_invoke(&mut self, msig: &MethodSignature) -> (ValueId, Vec<FullPosition>) {
        let (method_sig_id, temp_method_sig_id) = self.reg.route_method_signature(msig);
        let invoke = self.invoke_data(msig.clone(), method_sig_id, temp_method_sig_id);
        let static_target = msig.declaring_class_sig_id > 0
            && self
                .reg
                .class_sig_canonicalizer
                .get_model(msig.declaring_class_sig_id as usize)
                .map(|class| class.is_default_ark_class(self.reg))
                .unwrap_or(false);
        if static_target {
            let v = self.arena.add_value(ValueData::StaticInvokeExpr { invoke: Box::new(invoke) });
            let mut pos = vec![self.invoke_position];
            pos.extend(self.args.arg_positions.iter().copied());
            return (v, pos);
        }
        let v = self.arena.add_value(ValueData::InstanceInvokeExpr {
            base: self.base_local,
            invoke: Box::new(invoke),
        });
        let mut pos = vec![self.invoke_position];
        pos.extend(self.base_positions.iter().copied());
        pos.extend(self.args.arg_positions.iter().copied());
        (v, pos)
    }
}

impl ValueTransformer {
    pub(super) fn invoke_method_name(reg: &Registry, invoke: &InvokeExprData) -> Option<String> {
        if invoke.method_sig_id >= 0 {
            if let Some(sig) = reg.method_sig_canonicalizer.get(invoke.method_sig_id as usize) {
                return Some(sig.method_sub_signature.method_name.to_string());
            }
        }
        if let Some(temp_id) = invoke.temp_method_sig_id {
            if let Some(sig) = reg.temp_method_sig_canonicalizer.get(temp_id as usize) {
                return Some(sig.method_sub_signature.method_name.to_string());
            }
            let formal_id = reg.temp_method_sig_canonicalizer.get_replacement(temp_id as usize);
            if formal_id != -1
                && let Some(sig) = reg.method_sig_canonicalizer.get(formal_id as usize)
            {
                return Some(sig.method_sub_signature.method_name.to_string());
            }
        }
        None
    }

    pub fn parse_arguments(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, argument_nodes: &[NodeId], text: &[u16], stmts: &mut Vec<StmtId>) -> CallArgs {
        let mut arg_values = Vec::with_capacity(argument_nodes.len());
        let mut arg_positions = Vec::with_capacity(argument_nodes.len());
        let mut spread_flags = Vec::with_capacity(argument_nodes.len());
        for (i, &arg) in argument_nodes.iter().enumerate() {
            spread_flags.push(ast.get(arg).kind == 231);
            let prev_flag = self.builder_context_flag;
            if self.builder_arg_index == Some(i) {
                self.builder_context_flag = true;
            }
            let result = self.ts_node_to_single_address_value_and_stmts(arena, reg, ast, arg, text);
            self.builder_context_flag = prev_flag;
            stmts.extend(result.stmts);
            arg_values.push(result.value);
            arg_positions.push(result.positions.first().copied().unwrap_or(FullPosition::DEFAULT));
        }
        let spread_flags = if spread_flags.iter().all(|&f| !f) { None } else { Some(spread_flags) };
        CallArgs {
            arg_values,
            arg_positions,
            spread_flags,
            real_generic_type_ids: None,
        }
    }

    pub fn call_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let callee = n.node_field("expression").unwrap();
        let argument_nodes = n.nodes_field("arguments");
        let mut stmts = Vec::new();
        let mut callee_peek = callee;
        while ast.get(callee_peek).kind == 217 {
            callee_peek = ast.get(callee_peek).node_field("expression").unwrap();
        }
        let prev_builder_arg_index = self.builder_arg_index;
        self.builder_arg_index = None;
        if ast.get(callee_peek).kind == 79 {
            let cn = ast.get(callee_peek).str_field("escapedText").unwrap_or("");
            if cn == "ForEach" || cn == "LazyForEach" {
                self.builder_arg_index = Some(1);
            }
        }
        let mut args = self.parse_arguments(arena, reg, ast, &argument_nodes, text, &mut stmts);
        self.builder_arg_index = prev_builder_arg_index;
        if n.field("typeArguments").is_some() {
            args.real_generic_type_ids = Some(n.nodes_field("typeArguments").iter().map(|&ta| self.resolve_type_node(arena, reg, ast, ta, text)).collect());
        }
        let invoke_position = self.node_position(ast, node, text);
        let mut callee_node = callee;
        while ast.get(callee_node).kind == 217 {
            callee_node = ast.get(callee_node).node_field("expression").unwrap();
        }
        if ast.get(callee_node).kind == 79 {
            let callee_name = ast.get(callee_node).str_field("escapedText").unwrap_or("");
            if callee_name == "ForEach" || callee_name == "LazyForEach" {
                return self.generate_system_component_stmt(LoweringEnv { arena, reg, ast, text }, callee_name, args, node, stmts);
            }
            if self.is_custom_view_call(reg, callee_name) {
                return self.generate_custom_view_stmt(LoweringEnv { arena, reg, ast, text }, callee_name, args, node, stmts);
            }
        }
        let (value, positions) = if ast.get(callee_node).kind == 211 {
            self.property_access_callee_to_invoke(LoweringEnv { arena, reg, ast, text }, callee_node, &args, invoke_position, &mut stmts)
        } else if ast.get(callee_node).kind == 212 {
            self.element_access_callee_to_invoke(LoweringEnv { arena, reg, ast, text }, callee_node, &args, invoke_position, &mut stmts)
        } else {
            let callee_result = self.ts_node_to_value_and_stmts(arena, reg, ast, callee, text);
            stmts.extend(callee_result.stmts);
            if matches!(arena.value(callee_result.value), ValueData::Local(_)) {
                self.handle_local_invoke(arena, reg, callee_result.value, &args, invoke_position, &mut stmts)
            } else {
                self.handle_default_invoke(LoweringState { arena, reg }, callee_result.value, &callee_result.positions, &args, invoke_position, &mut stmts)
            }
        };
        if matches!(
            arena.value(value),
            ValueData::InstanceInvokeExpr { .. } | ValueData::StaticInvokeExpr { .. } | ValueData::PtrInvokeExpr { .. }
        ) {
            if let Some(span) = self.invoke_position(ast, callee, node, text) {
                arena.set_invoke_full_position(value, span);
            }
        }
        ValueAndStmts { value, positions, stmts }
    }

    fn handle_local_invoke(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        callee_value: ValueId,
        args: &CallArgs,
        invoke_position: FullPosition,
        stmts: &mut Vec<StmtId>,
    ) -> (ValueId, Vec<FullPosition>) {
        let callee_name = match arena.value(callee_value) {
            ValueData::Local(l) => crate::base::ir::local_str(&arena.strings, l).to_string(),
            _ => String::new(),
        };
        let is_global = self.globals.as_ref().map(|g| g.contains_key(&callee_name)).unwrap_or(false);
        let callee_is_function = match arena.value(callee_value) {
            ValueData::Local(l) => matches!(reg.type_canonicalizer.get_ref(l.type_id), Some(crate::base::r#type::TypeData::Function { .. })),
            _ => false,
        };
        let is_ptr_invoke = !is_global || callee_is_function || callee_name == "import";
        let nested_signature = self.declaring_method_name.as_ref().and_then(|declaring| {
            let class = self.declaring_class.as_ref()?;
            if class.get_name(reg) == crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME {
                return None;
            }
            let nested_name = crate::frontend::arkts::builder::method_builder::build_nested_method_name(&callee_name, declaring);
            class.get_method_with_name(reg, &nested_name)?.get_signature(reg).cloned()
        });
        let mut call_args = args.arg_values.clone();
        let method_sig = match nested_signature {
            Some(signature) => signature,
            None => {
                let fallback = ArkSignatureBuilder::build_method_signature_from_method_name(&callee_name, false);
                let current_class = self.declaring_class.as_ref();
                let current_is_default = current_class.map(|class| class.get_name(reg) == crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME).unwrap_or(true);
                let is_local_nested = self.nested_function_names.contains(&callee_name);
                match (current_class, self.declaring_method_name.as_deref()) {
                    (Some(class), Some(declaring)) if is_local_nested && !current_is_default => {
                        let nested_name = crate::frontend::arkts::builder::method_builder::build_nested_method_name(&callee_name, declaring);
                        let parameters = build_parameter_list(arena, reg, args);
                        let sub = crate::model::ark_signature::MethodSubSignature::new(&nested_name, parameters, reg.unknown_type_id(), false);
                        crate::model::ark_signature::MethodSignature::new(class.get_class_sig_id(), sub, None)
                    }
                    _ => fallback,
                }
            }
        };
        // A nested function whose signature starts with a lexical-environment parameter
        // receives the caller's `%closuresN` local as the first argument.
        if let Some(first) = method_sig.method_sub_signature.parameters.first() {
            if first.name.starts_with(crate::base::names::synthetic::LEXICAL_ENV_NAME_PREFIX) && call_args.len() + 1 == method_sig.method_sub_signature.parameters.len() {
                let closures = self.add_new_local(arena, &first.name, first.type_id);
                call_args.insert(0, closures);
            }
        }
        let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&method_sig);
        let invoke = InvokeExprData {
            signature: Some(SharedMethodSignature::new(method_sig.clone())),
            method_name: Some(arena.intern_shared(&(callee_name.clone()))),
            method_sig_id,
            temp_method_sig_id,
            args: arena.intern_invoke_args(&call_args),
            real_generic_type_ids: args.real_generic_type_ids.clone().map(Box::new),
            instantiated_type_id: None,
            spread_flags: args.spread_flags.clone().map(Box::new),
        };
        let invoke_expr = if is_ptr_invoke {
            arena.add_value(ValueData::PtrInvokeExpr {
                ptr: callee_value,
                invoke: Box::new(invoke),
            })
        } else {
            arena.add_value(ValueData::StaticInvokeExpr { invoke: Box::new(invoke) })
        };
        let mut positions = vec![invoke_position];
        positions.extend(args.arg_positions.iter().copied());
        let _ = stmts;
        (invoke_expr, positions)
    }

    fn handle_default_invoke(
        &mut self,
        state: LoweringState<'_>,
        callee_value: ValueId,
        callee_positions: &[FullPosition],
        args: &CallArgs,
        invoke_position: FullPosition,
        stmts: &mut Vec<StmtId>,
    ) -> (ValueId, Vec<FullPosition>) {
        let LoweringState { arena, reg } = state;
        let (new_callee, _) = self.generate_assign_stmt_for_value_into(arena, callee_value, callee_positions, stmts);
        let callee_name = match arena.value(new_callee) {
            ValueData::Local(l) => crate::base::ir::local_str(&arena.strings, l).to_string(),
            _ => String::new(),
        };
        let method_sig = ArkSignatureBuilder::build_method_signature_from_method_name(&callee_name, false);
        let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&method_sig);
        let invoke = InvokeExprData {
            signature: Some(SharedMethodSignature::new(method_sig.clone())),
            method_name: Some(arena.intern_shared(&(callee_name.clone()))),
            method_sig_id,
            temp_method_sig_id,
            args: arena.intern_invoke_args(&args.arg_values),
            real_generic_type_ids: args.real_generic_type_ids.clone().map(Box::new),
            instantiated_type_id: None,
            spread_flags: args.spread_flags.clone().map(Box::new),
        };
        let invoke_expr = arena.add_value(ValueData::PtrInvokeExpr {
            ptr: new_callee,
            invoke: Box::new(invoke),
        });
        let mut positions = vec![invoke_position, callee_positions.get(1).copied().unwrap_or(FullPosition::DEFAULT)];
        positions.extend(args.arg_positions.iter().copied());
        (invoke_expr, positions)
    }

    fn property_access_callee_to_invoke(&mut self, env: LoweringEnv<'_>, pa_node: NodeId, args: &CallArgs, invoke_position: FullPosition, stmts: &mut Vec<StmtId>) -> (ValueId, Vec<FullPosition>) {
        let LoweringEnv { arena, reg, ast, text } = env;
        let n = ast.get(pa_node);
        let expression = n.node_field("expression").unwrap();
        let name_node = n.node_field("name").unwrap();
        let base_inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        stmts.extend(base_inner.stmts);
        let mut base_local = base_inner.value;
        let mut base_positions = base_inner.positions;
        let is_simple_local = matches!(arena.value(base_local), ValueData::Local(_)) && !more_than_one_address(arena.value(base_local));
        if !is_simple_local {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, base_local, &base_positions, stmts);
            base_local = v;
            base_positions = p;
        }
        let method_name = identifier_text(ast, name_node, text);
        let base_name = match arena.value(base_local) {
            ValueData::Local(l) => crate::base::ir::local_str(&arena.strings, l).to_string(),
            _ => String::new(),
        };
        let sub = MethodSubSignature::new(&method_name, Vec::new(), reg.unknown_type_id(), false);
        let mut state = PropertyInvokeState {
            owner: self,
            arena,
            reg,
            method_name,
            base_name,
            base_local,
            base_positions,
            args,
            invoke_position,
            sub,
        };
        if let Some(result) = state.super_property_invoke() {
            return result;
        }
        if let Some(result) = state.builtin_object_property_invoke() {
            return result;
        }
        let base_type_id = value_type_id(state.arena, state.base_local);
        let mut msig = MethodSignature::new(0, state.sub.clone(), None);
        if let Some(result) = state.field_property_invoke(base_type_id) {
            return result;
        }
        state.adjust_same_class_signature(&mut msig, base_type_id);
        if let Some(result) = state.named_class_property_invoke(base_type_id) {
            return result;
        }
        if let Some(result) = state.namespace_default_class_property_invoke() {
            return result;
        }
        if let Some(result) = state.namespace_member_class_property_invoke() {
            return result;
        }
        state.fallback_property_invoke(&msig)
    }

    fn element_access_callee_to_invoke(&mut self, env: LoweringEnv<'_>, ea_node: NodeId, args: &CallArgs, invoke_position: FullPosition, stmts: &mut Vec<StmtId>) -> (ValueId, Vec<FullPosition>) {
        let LoweringEnv { arena, reg, ast, text } = env;
        let n = ast.get(ea_node);
        let expression = n.node_field("expression").unwrap();
        let argument = n.node_field("argumentExpression").unwrap();
        let base_inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        stmts.extend(base_inner.stmts);
        let mut base_local = base_inner.value;
        let mut base_positions = base_inner.positions;
        let is_simple_local = matches!(arena.value(base_local), ValueData::Local(_)) && !more_than_one_address(arena.value(base_local));
        if !is_simple_local {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, base_local, &base_positions, stmts);
            base_local = v;
            base_positions = p;
        }
        let base_type_id = match arena.value(base_local) {
            ValueData::Local(l) => l.type_id,
            _ => 0,
        };
        let is_array_or_string = matches!(reg.type_canonicalizer.get_ref(base_type_id), Some(TypeData::Array { .. }) | Some(TypeData::String));
        let method_name = if is_array_or_string {
            // The TS transformer materialises the index argument (consuming a temp id) and then drops
            // the assignment for Array/String callees. Keeping the counter step keeps temp ids aligned.
            let arg_inner = self.ts_node_to_value_and_stmts(arena, reg, ast, argument, text);
            stmts.extend(arg_inner.stmts);
            if more_than_one_address(arena.value(arg_inner.value)) {
                self.generate_assign_stmt_for_value_into(arena, arg_inner.value, &arg_inner.positions, stmts);
                stmts.pop();
            }
            get_text(ast, argument, text)
        } else {
            let arg_inner = self.ts_node_to_value_and_stmts(arena, reg, ast, argument, text);
            stmts.extend(arg_inner.stmts);
            let str_id = reg.string_type_id();
            arena.value_to_string(reg, arg_inner.value, str_id)
        };
        let sub = MethodSubSignature::new(&method_name, Vec::new(), reg.unknown_type_id(), false);
        let msig = MethodSignature::new(0, sub, None);
        let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&msig);
        let invoke = InvokeExprData {
            signature: None,
            method_name: Some(arena.intern_shared(&(method_name.clone()))),
            method_sig_id,
            temp_method_sig_id,
            args: arena.intern_invoke_args(&args.arg_values),
            real_generic_type_ids: args.real_generic_type_ids.clone().map(Box::new),
            instantiated_type_id: None,
            spread_flags: args.spread_flags.clone().map(Box::new),
        };
        let v = arena.add_value(ValueData::InstanceInvokeExpr {
            base: base_local,
            invoke: Box::new(invoke),
        });
        let mut positions = vec![invoke_position];
        positions.extend(base_positions);
        positions.extend(args.arg_positions.iter().copied());
        (v, positions)
    }
}

fn build_parameter_list(arena: &mut IrArena, reg: &mut Registry, args: &CallArgs) -> Vec<crate::model::ark_signature::MethodParameter> {
    args.arg_values
        .iter()
        .enumerate()
        .map(|(index, &arg)| crate::model::ark_signature::MethodParameter {
            name: format!("parameter{index}"),
            type_id: crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(arena, reg, arg),
            optional: false,
            rest_flag: false,
            obj_elements: Vec::new(),
            array_elements: Vec::new(),
        })
        .collect()
}
