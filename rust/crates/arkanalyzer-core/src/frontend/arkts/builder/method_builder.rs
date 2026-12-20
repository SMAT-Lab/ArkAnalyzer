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

use crate::base::names::source::CONSTRUCTOR_NAME;
use crate::base::names::synthetic::{ANONYMOUS_METHOD_PREFIX, CALL_SIGNATURE_NAME, CONSTRUCT_SIGNATURE_NAME, GETTER_PREFIX, NAME_DELIMITER, NAME_PREFIX, SETTER_PREFIX};
use crate::base::position::FullPosition;
use crate::frontend::arkts::builder::AstView;
use crate::frontend::arkts::builder::builder_utils::{build_modifiers, handle_property_access_expression};
use crate::frontend::arkts::builder::ts_node2_type::{TypeBuildContext, build_generic_type, build_type_parameters, ts_node2_type};
use crate::model::ark_base_model::modifier_type;
use crate::model::ark_class::ArkClass;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::{BindingPatternParameter, ClassSignature, MethodParameter, MethodSignature, MethodSubSignature};
use crate::registry::Registry;
use arkanalyzer_parser::ast::{Arena, NodeId};
use arkanalyzer_parser::utilities::{get_start, get_text, is_identifier_kind, is_property_access_expression_kind};
use indexmap::IndexMap;

#[doc(alias = "isMethodImplementation")]
pub fn is_method_implementation(arena: &Arena, node: NodeId) -> bool {
    let n = arena.get(node);
    if matches!(n.kind, 263 | 174 | 176 | 177 | 178 | 218 | 219) {
        return n.node_field("body").is_some();
    }
    false
}

pub struct MethodSignatureBuild {
    pub signature: MethodSignature,
    pub generic_type_ids: Vec<u32>,
    pub modifiers: u32,
    pub is_implementation: bool,
    pub params_position: IndexMap<String, FullPosition>,
}

pub struct MethodSignatureContext<'a> {
    pub class_generics: &'a [u32],
    pub declaring_class_sig_id: i32,
    pub declaring_class_temp_sig_id: Option<u32>,
    pub declaring_class_sig: &'a ClassSignature,
    pub anonymous_counter: &'a mut u32,
    pub declaring_method_name: Option<&'a str>,
    pub line_starts: &'a [u32],
}

#[doc(alias = "buildMethodSignature")]
pub fn build_method_signature(reg: &mut Registry, ast_view: AstView<'_>, node: NodeId, context: MethodSignatureContext<'_>) -> MethodSignatureBuild {
    let AstView { ast: arena, text } = ast_view;
    let MethodSignatureContext {
        class_generics,
        declaring_class_sig_id,
        declaring_class_temp_sig_id,
        declaring_class_sig,
        anonymous_counter,
        declaring_method_name,
        line_starts,
    } = context;
    let n = arena.get(node);
    let modifiers_started = std::time::Instant::now();
    let modifiers = build_modifiers(arena, node);
    crate::dfx::build_counters::add("build.sig_modifiers", modifiers_started.elapsed().as_nanos() as u64);
    let is_static = modifiers & modifier_type::STATIC != 0;
    let initial_method_ctx = TypeBuildContext::method(&[], class_generics).with_declaring(declaring_class_sig.declaring_file_sig_id, declaring_class_sig.declaring_namespace_sig_id);
    let generic_type_ids = build_type_parameters(reg, arena, &n.nodes_field("typeParameters"), text, &initial_method_ctx);
    let method_name = build_method_name(arena, node, text, anonymous_counter, declaring_method_name);
    if declaring_class_sig_id > 0 {
        if let Some(mut reg_cls) = reg.class_sig_canonicalizer.get_model(declaring_class_sig_id as usize).cloned() {
            if *anonymous_counter > reg_cls.anonymous_method_number {
                reg_cls.anonymous_method_number = *anonymous_counter;
                reg.register_class(declaring_class_sig_id, reg_cls);
            }
        }
    }
    let method_ctx = TypeBuildContext::method(&generic_type_ids, class_generics)
        .with_declaring(declaring_class_sig.declaring_file_sig_id, declaring_class_sig.declaring_namespace_sig_id)
        .with_method_suffix(&declaring_class_sig.class_name, &method_name)
        .with_class_sig_id(declaring_class_sig_id);
    let method_ctx = if reg.building_project_file { method_ctx } else { method_ctx.with_defer_interface_refs(true) };
    let mut params_position = IndexMap::new();
    let params_started = std::time::Instant::now();
    let parameters = build_parameters(reg, arena, &n.nodes_field("parameters"), text, &method_ctx, line_starts, &mut params_position);
    crate::dfx::build_counters::add("build.sig_params", params_started.elapsed().as_nanos() as u64);
    let return_started = std::time::Instant::now();
    let mut return_type_id = build_return_type(reg, arena, n.node_field("type"), text, &method_ctx, Some(declaring_class_sig), Some(class_generics.to_vec()));
    crate::dfx::build_counters::add("build.sig_return", return_started.elapsed().as_nanos() as u64);
    if method_name == CONSTRUCTOR_NAME && n.node_field("type").is_none() {
        return_type_id = reg.class_type_id(declaring_class_sig, None);
    }
    let generic_started = std::time::Instant::now();
    let return_type_id = build_generic_type(reg, return_type_id, &method_ctx);
    crate::dfx::build_counters::add("build.sig_generic", generic_started.elapsed().as_nanos() as u64);
    let sub_signature = MethodSubSignature::new(&method_name, parameters, return_type_id, is_static);
    let signature = MethodSignature::new(declaring_class_sig_id, sub_signature, declaring_class_temp_sig_id);
    MethodSignatureBuild {
        signature,
        generic_type_ids,
        modifiers,
        is_implementation: is_method_implementation(arena, node),
        params_position,
    }
}

pub fn full_position_from_node(arena: &Arena, node: NodeId, text: &[u16], line_starts: &[u32]) -> FullPosition {
    let start = get_start(arena, node, text) as u32;
    let end = arena.get(node).end;
    FullPosition::build_from_offsets(line_starts, start, end)
}

/// Parameter-name positions used by mainline `prebuildStmts` (`paramsPositions` on the
/// method's body builder). The naming of binding patterns mirrors `build_parameters`.
pub fn params_positions_from_node(arena: &Arena, node: NodeId, text: &[u16], line_starts: &[u32]) -> IndexMap<String, FullPosition> {
    let mut positions = IndexMap::new();
    for parameter in arena.get(node).nodes_field("parameters") {
        let Some(name_node) = arena.get(parameter).node_field("name") else {
            continue;
        };
        let nn = arena.get(name_node);
        let name = if is_identifier_kind(nn.kind) {
            nn.str_field("escapedText").unwrap_or("").to_string()
        } else if nn.kind == 206 {
            "ObjectBindingPattern".to_string()
        } else if nn.kind == 207 {
            "ArrayBindingPattern".to_string()
        } else {
            continue;
        };
        if !name.is_empty() {
            positions.insert(name, full_position_from_node(arena, name_node, text, line_starts));
        }
    }
    positions
}

#[doc(alias = "buildNestedMethodName")]
pub fn build_nested_method_name(origin_name: &str, declaring_method_name: &str) -> String {
    if origin_name.starts_with(NAME_PREFIX) {
        format!("{}{}{}", origin_name, NAME_DELIMITER, declaring_method_name)
    } else {
        format!("{}{}{}{}", NAME_PREFIX, origin_name, NAME_DELIMITER, declaring_method_name)
    }
}

fn anonymous_method_name(counter: &mut u32) -> String {
    let name = format!("{}{}", ANONYMOUS_METHOD_PREFIX, counter);
    *counter += 1;
    name
}

fn method_name_from_name_node(arena: &Arena, node: NodeId) -> String {
    let name_node = arena.get(node);
    if is_identifier_kind(name_node.kind) {
        return name_node.str_field("escapedText").unwrap_or("").to_string();
    }
    if name_node.kind != 166 {
        return String::new();
    }
    let Some(expr) = name_node.node_field("expression") else {
        return String::new();
    };
    let en = arena.get(expr);
    if is_identifier_kind(en.kind) {
        return en.str_field("escapedText").unwrap_or("").to_string();
    }
    if is_property_access_expression_kind(en.kind) {
        return handle_property_access_expression(arena, expr);
    }
    String::new()
}

#[doc(alias = "buildMethodName")]
pub fn build_method_name(arena: &Arena, node: NodeId, text: &[u16], anonymous_counter: &mut u32, declaring_method_name: Option<&str>) -> String {
    let n = arena.get(node);
    let mut name = String::new();
    match n.kind {
        263 | 218 => {
            name = match n.node_field("name") {
                Some(nm) => arena.get(nm).str_field("escapedText").unwrap_or("").to_string(),
                None => anonymous_method_name(anonymous_counter),
            };
        }
        184 => {
            name = match n.node_field("name") {
                Some(nm) => get_text(arena, nm, text),
                None => anonymous_method_name(anonymous_counter),
            };
        }
        174 | 173 => {
            if let Some(nm) = n.node_field("name") {
                name = method_name_from_name_node(arena, nm);
            }
        }
        176 => name = CONSTRUCTOR_NAME.to_string(),
        180 => name = CONSTRUCT_SIGNATURE_NAME.to_string(),
        179 => name = CALL_SIGNATURE_NAME.to_string(),
        177 => {
            if let Some(nm) = n.node_field("name") {
                if is_identifier_kind(arena.get(nm).kind) {
                    name = format!("{}{}", GETTER_PREFIX, arena.get(nm).str_field("escapedText").unwrap_or(""));
                }
            }
        }
        178 => {
            if let Some(nm) = n.node_field("name") {
                if is_identifier_kind(arena.get(nm).kind) {
                    name = format!("{}{}", SETTER_PREFIX, arena.get(nm).str_field("escapedText").unwrap_or(""));
                }
            }
        }
        219 => name = anonymous_method_name(anonymous_counter),
        _ => {}
    }
    if let Some(declaring) = declaring_method_name {
        if declaring != crate::base::names::synthetic::DEFAULT_ARK_METHOD_NAME {
            name = build_nested_method_name(&name, declaring);
        }
    }
    name
}

#[doc(alias = "buildReturnType")]
pub fn build_return_type(
    reg: &mut Registry,
    arena: &Arena,
    node: Option<NodeId>,
    text: &[u16],
    ctx: &TypeBuildContext,
    declaring_class_sig: Option<&ClassSignature>,
    declaring_class_generics: Option<Vec<u32>>,
) -> u32 {
    let node = match node {
        Some(n) => n,
        None => return reg.unknown_type_id(),
    };
    if arena.get(node).kind == 197 {
        if let Some(sig) = declaring_class_sig {
            return reg.class_type_id(sig, declaring_class_generics);
        }
    }
    ts_node2_type(reg, arena, node, text, ctx, None)
}

fn build_object_binding_pattern_param(arena: &Arena, pattern: NodeId, param: &mut MethodParameter) {
    param.name = "ObjectBindingPattern".to_string();
    let mut elements = Vec::new();
    for element in arena.get(pattern).nodes_field("elements") {
        let en = arena.get(element);
        let mut ele = BindingPatternParameter::default();
        if let Some(pn) = en.node_field("propertyName") {
            if is_identifier_kind(arena.get(pn).kind) {
                ele.property_name = arena.get(pn).str_field("escapedText").unwrap_or("").to_string();
            }
        }
        if let Some(nm) = en.node_field("name") {
            if is_identifier_kind(arena.get(nm).kind) {
                ele.name = arena.get(nm).str_field("escapedText").unwrap_or("").to_string();
            }
        }
        if en.node_field("dotDotDotToken").is_some() {
            ele.optional = true;
        }
        elements.push(ele);
    }
    param.obj_elements = elements;
}

fn build_array_binding_pattern_param(arena: &Arena, pattern: NodeId, param: &mut MethodParameter) {
    param.name = "ArrayBindingPattern".to_string();
    let mut elements = Vec::new();
    for element in arena.get(pattern).nodes_field("elements") {
        let en = arena.get(element);
        let mut ele = BindingPatternParameter::default();
        if en.kind != 208 {
            elements.push(ele);
            continue;
        }
        if let Some(pn) = en.node_field("propertyName")
            && is_identifier_kind(arena.get(pn).kind)
        {
            ele.property_name = arena.get(pn).str_field("escapedText").unwrap_or("").to_string();
        }
        if let Some(nm) = en.node_field("name")
            && is_identifier_kind(arena.get(nm).kind)
        {
            ele.name = arena.get(nm).str_field("escapedText").unwrap_or("").to_string();
        }
        if en.node_field("dotDotDotToken").is_some() {
            ele.optional = true;
        }
        elements.push(ele);
    }
    param.array_elements = elements;
}

#[doc(alias = "buildParameters")]
pub fn build_parameters(
    reg: &mut Registry,
    arena: &Arena,
    params: &[NodeId],
    text: &[u16],
    ctx: &TypeBuildContext,
    line_starts: &[u32],
    params_position: &mut IndexMap<String, FullPosition>,
) -> Vec<MethodParameter> {
    let mut parameters = Vec::with_capacity(params.len());
    for &parameter in params {
        let pn = arena.get(parameter);
        let mut method_parameter = MethodParameter::default();
        if let Some(name_node) = pn.node_field("name") {
            let nn = arena.get(name_node);
            if is_identifier_kind(nn.kind) {
                let name = nn.str_field("escapedText").unwrap_or("").to_string();
                params_position.insert(name.clone(), full_position_from_node(arena, name_node, text, line_starts));
                method_parameter.name = name;
            } else if nn.kind == 206 {
                build_object_binding_pattern_param(arena, name_node, &mut method_parameter);
                params_position.insert("ObjectBindingPattern".to_string(), full_position_from_node(arena, name_node, text, line_starts));
            } else if nn.kind == 207 {
                build_array_binding_pattern_param(arena, name_node, &mut method_parameter);
                params_position.insert("ArrayBindingPattern".to_string(), full_position_from_node(arena, name_node, text, line_starts));
            }
        }
        if pn.node_field("questionToken").is_some() {
            method_parameter.optional = true;
        }
        if let Some(type_node) = pn.node_field("type") {
            let type_id = ts_node2_type(reg, arena, type_node, text, ctx, None);
            method_parameter.type_id = build_generic_type(reg, type_id, ctx);
        } else {
            method_parameter.type_id = reg.unknown_type_id();
        }
        if pn.node_field("initializer").is_some() {
            method_parameter.optional = true;
        }
        if pn.node_field("dotDotDotToken").is_some() {
            method_parameter.rest_flag = true;
        }
        parameters.push(method_parameter);
    }
    parameters
}

pub fn check_and_update_method(reg: &mut Registry, method: &mut ArkMethod, cls: &ArkClass) {
    let name = method.get_name(reg);
    let present_method = if method.is_static() {
        cls.get_static_method_with_name(reg, &name)
    } else {
        cls.get_method_with_name(reg, &name)
    };
    let present_method = match present_method {
        Some(m) => m,
        None => return,
    };
    update_method_signatures_and_line_cols(reg, method, &present_method);
}

#[allow(clippy::unnecessary_unwrap)]
pub fn update_method_signatures_and_line_cols(reg: &mut Registry, method: &mut ArkMethod, present_method: &ArkMethod) {
    if !method.validate(reg) || !present_method.validate(reg) {
        return;
    }
    let present_declare = present_method.get_declare_signatures(reg);
    let present_declare_positions = present_method.get_declare_origin_full_positions().map(|p| p.to_vec());
    let present_impl = present_method.get_implementation_signature(reg);
    let new_declare = method.get_declare_signatures(reg);
    let new_declare_positions = method.get_declare_origin_full_positions().map(|p| p.to_vec());
    let new_impl = method.get_implementation_signature(reg);

    if present_declare.is_some() && present_impl.is_none() {
        let present_declare = present_declare.unwrap();
        let should_replace = match &new_declare {
            None => true,
            Some(nd) => present_method.get_declare_signature_index(reg, &nd[0]) >= 0,
        };
        if should_replace {
            method.set_declare_signatures(reg, present_declare);
            if let Some(pos) = present_declare_positions {
                method.set_declare_origin_full_positions(pos);
            }
        } else {
            let mut combined = present_declare;
            combined.extend(new_declare.unwrap());
            method.set_declare_signatures(reg, combined);
            if let (Some(pp), Some(np)) = (present_declare_positions, new_declare_positions) {
                let mut combined_pos = pp;
                combined_pos.extend(np);
                method.set_declare_origin_full_positions(combined_pos);
            }
        }
        return;
    }
    if present_declare.is_none() && present_impl.is_some() && new_impl.is_none() {
        method.set_implementation_signature(reg, present_impl.unwrap());
        if let Some(pos) = present_method.get_impl_origin_full_position() {
            method.set_impl_origin_full_position(pos);
        }
    }
}
