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

use super::INDENT;
use super::body::BodyEmitter;
use super::control_flow::analyze_loops;
use super::declarations::render_class_inner;
use super::types::modifiers_to_string;
use super::types::type_to_source;
use crate::base::ir::ValueData;
use crate::model::ark_class::ArkClass;
use crate::model::ark_method::ArkMethod;
use crate::registry::Registry;
use crate::scene::Scene;

fn escape_string_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{0b}' => out.push_str("\\v"),
            '?' => out.push_str("\\?"),
            '\'' => out.push_str("\\'"),
            '"' => out.push_str("\\\""),
            other => out.push(other),
        }
    }
    out
}

fn constant_to_source(scene: &Scene, constant: &crate::base::constant::Constant) -> String {
    use crate::base::r#type::TypeData;
    let is_string = matches!(scene.registry.type_canonicalizer.get(constant.get_type_id()), Some(TypeData::String));
    if is_string {
        format!("'{}'", escape_string_literal(constant.get_value(&scene.ir_arena.strings)))
    } else {
        constant.get_value(&scene.ir_arena.strings).to_string()
    }
}

fn non_empty_method_name(signature: &crate::model::ark_signature::MethodSignature) -> Option<String> {
    if signature.method_sub_signature.method_name.is_empty() {
        return None;
    }
    Some(signature.method_sub_signature.method_name.to_string())
}

pub(super) fn invoke_method_name(reg: &Registry, invoke: &crate::base::ir::InvokeExprData) -> String {
    if let Some(name) = invoke.signature.as_ref().and_then(|signature| non_empty_method_name(signature)) {
        return name;
    }
    if invoke.method_sig_id >= 0 {
        if let Some(name) = reg.method_sig_canonicalizer.get(invoke.method_sig_id as usize).and_then(|signature| non_empty_method_name(&signature)) {
            return name;
        }
    }
    if let Some(temp_id) = invoke.temp_method_sig_id {
        if let Some(name) = reg.temp_method_sig_canonicalizer.get(temp_id as usize).and_then(|signature| non_empty_method_name(&signature)) {
            return name;
        }
        let formal_id = reg.temp_method_sig_canonicalizer.get_replacement(temp_id as usize);
        if formal_id != -1 {
            if let Some(name) = reg.method_sig_canonicalizer.get(formal_id as usize).and_then(|signature| non_empty_method_name(&signature)) {
                return name;
            }
        }
    }
    invoke.method_name.as_deref().unwrap_or_default().to_string()
}

pub(super) fn display_invoke_method_name(scene: &Scene, invoke: &crate::base::ir::InvokeExprData) -> String {
    let name = invoke_method_name(&scene.registry, invoke);
    if !scene.types_inferred && name == crate::base::names::synthetic::CONSTRUCT_SIGNATURE_NAME && invoke.method_name.as_deref() == Some(crate::base::names::source::CONSTRUCTOR_NAME) {
        return crate::base::names::source::CONSTRUCTOR_NAME.to_string();
    }
    name
}

fn invoke_declaring_class_name(reg: &Registry, invoke: &crate::base::ir::InvokeExprData) -> String {
    let class_sig_id = invoke.signature.as_ref().map(|signature| signature.declaring_class_sig_id).or_else(|| {
        if invoke.method_sig_id >= 0 {
            reg.method_sig_canonicalizer.get(invoke.method_sig_id as usize).map(|signature| signature.declaring_class_sig_id)
        } else {
            None
        }
    });
    class_sig_id
        .and_then(|id| reg.class_sig_canonicalizer.get(id.max(0) as usize))
        .map(|class| class.class_name.clone())
        .unwrap_or_default()
}

fn render_invoke_source(
    scene: &Scene,
    invoke: &crate::base::ir::InvokeExprData,
    base: Option<String>,
    base_value: Option<u32>,
    temps: &std::collections::HashMap<u32, String>,
    depth: usize,
) -> String {
    let reg = &scene.registry;
    let method_name = display_invoke_method_name(scene, invoke);
    if method_name == crate::base::names::synthetic::INSTANCE_INIT_METHOD_NAME {
        return String::new();
    }
    let args: Vec<String> = scene
        .ir_arena
        .invoke_args_of(invoke)
        .iter()
        .map(|&arg| render_value_source_at(scene, arg.into(), temps, depth))
        .collect();
    if base.as_deref() == Some("this") && method_name == crate::base::names::source::CONSTRUCTOR_NAME {
        return format!("super({})", args.join(", "));
    }
    let mut generic_ids: Vec<u32> = invoke.real_generic_type_ids.as_deref().cloned().unwrap_or_default();
    if generic_ids.is_empty() && scene.types_inferred {
        generic_ids = derived_invoke_generics(scene, invoke, &method_name, base_value);
    }
    let generic_code = if generic_ids.is_empty() {
        String::new()
    } else {
        format!("<{}>", generic_ids.iter().map(|&id| type_to_source(reg, id)).collect::<Vec<String>>().join(", "))
    };
    let callee = if let Some(base) = base {
        format!("{base}.{method_name}{generic_code}")
    } else {
        let mut class_name = invoke_declaring_class_name(reg, invoke);
        if !scene.types_inferred && class_name == "ObjectConstructor" {
            class_name = "Object".to_string();
        }
        if class_name.is_empty() || class_name == crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME {
            format!("{method_name}{generic_code}")
        } else {
            format!("{class_name}.{method_name}{generic_code}")
        }
    };
    format!("{callee}({})", args.join(", "))
}

fn derived_invoke_generics(scene: &Scene, invoke: &crate::base::ir::InvokeExprData, method_name: &str, base_value: Option<u32>) -> Vec<u32> {
    use crate::base::r#type::TypeData;
    let base_type = base_value
        .and_then(|value| value_expression_type_id(scene, value))
        .and_then(|type_id| scene.registry.type_canonicalizer.get(type_id));
    match base_type {
        Some(TypeData::Array { base_type_id, .. }) if matches!(method_name, "forEach" | "push" | "sort" | "Symbol.iterator") => return vec![base_type_id],
        _ => {}
    }
    if method_name == "next" {
        if let Some(TypeData::Class { real_generic_type_ids: Some(ids), .. }) = base_type {
            if !ids.is_empty() {
                return ids;
            }
        }
    }
    if method_name == crate::base::names::synthetic::CONSTRUCT_SIGNATURE_NAME {
        if let Some(type_id) = construct_invoke_generic(scene, invoke) {
            return vec![type_id];
        }
    }
    Vec::new()
}

fn construct_invoke_generic(scene: &Scene, invoke: &crate::base::ir::InvokeExprData) -> Option<u32> {
    use crate::base::r#type::TypeData;
    let first_arg = *scene.ir_arena.invoke_args_of(invoke).first()?;
    let type_id = value_expression_type_id(scene, first_arg.into())?;
    matches!(scene.registry.type_canonicalizer.get(type_id), Some(TypeData::Array { .. })).then_some(type_id)
}

fn resolve_function_method(scene: &Scene, type_id: u32) -> Option<ArkMethod> {
    use crate::base::r#type::TypeData;
    let reg = &scene.registry;
    let (method_sig_id, temp_sig_id) = match reg.type_canonicalizer.get(type_id) {
        Some(TypeData::Function { method_sig_id, temp_sig_id, .. }) | Some(TypeData::Closure { method_sig_id, temp_sig_id, .. }) => (method_sig_id, temp_sig_id),
        _ => return None,
    };
    if method_sig_id >= 0 {
        if let Some(method) = scene.get_method(method_sig_id as u32) {
            return Some(method);
        }
    }
    let temp_id = temp_sig_id?;
    let replacement = reg.temp_method_sig_canonicalizer.get_replacement(temp_id as usize);
    if replacement >= 0 {
        if let Some(method) = scene.get_method(replacement as u32) {
            return Some(method);
        }
    }
    let signature = reg.temp_method_sig_canonicalizer.get(temp_id as usize)?;
    let method_name = signature.method_sub_signature.method_name.to_string();
    if signature.declaring_class_sig_id >= 0 {
        if let Some(method) = reg
            .class_sig_canonicalizer
            .get_model(signature.declaring_class_sig_id as usize)
            .and_then(|class| class.get_method_with_name(reg, &method_name))
        {
            return Some(method);
        }
    }
    if let Some(class_temp) = signature.declaring_class_temp_sig_id {
        if let Some(method) = reg
            .temp_class_sig_canonicalizer
            .get(class_temp as usize)
            .and_then(|class_sig| scene.get_class_with_name(&class_sig.class_name))
            .and_then(|class| class.get_method_with_name(reg, &method_name))
        {
            return Some(method);
        }
    }
    None
}

fn resolve_class_type(scene: &Scene, type_id: u32) -> Option<ArkClass> {
    use crate::base::r#type::TypeData;
    let reg = &scene.registry;
    match reg.type_canonicalizer.get(type_id) {
        Some(TypeData::Class { class_sig_id, temp_sig_id, .. }) => {
            if class_sig_id >= 0 {
                if let Some(class) = reg.class_sig_canonicalizer.get_model(class_sig_id as usize).cloned() {
                    return Some(class);
                }
            }
            if let Some(temp_id) = temp_sig_id {
                if let Some(signature) = reg.temp_class_sig_canonicalizer.get(temp_id as usize) {
                    return scene.get_class_with_name(&signature.class_name);
                }
            }
            None
        }
        _ => None,
    }
}

fn anonymous_method_source(scene: &Scene, method: &ArkMethod, depth: usize) -> String {
    let reg = &scene.registry;
    let mut proto = String::new();
    if let Some(signature) = method.get_signature(reg) {
        let params: Vec<String> = signature
            .method_sub_signature
            .parameters
            .iter()
            .filter(|parameter| !parameter.name.starts_with(crate::base::names::synthetic::LEXICAL_ENV_NAME_PREFIX))
            .map(|parameter| {
                let mut text = parameter.name.clone();
                if parameter.optional {
                    text.push('?');
                }
                let type_text = type_to_source(reg, parameter.type_id);
                if !type_text.is_empty() {
                    text.push_str(&format!(": {type_text}"));
                }
                text
            })
            .collect();
        proto.push_str(&format!("({})", params.join(", ")));
        let return_type_id = signature.method_sub_signature.return_type_id;
        let return_text = type_to_source(reg, return_type_id);
        let is_unknown = matches!(reg.type_canonicalizer.get(return_type_id), None | Some(crate::base::r#type::TypeData::Unknown));
        if !is_unknown && !return_text.is_empty() {
            proto.push_str(&format!(": {return_text}"));
        }
    }
    proto.push_str(" =>");
    let lines = render_method_body_full_with_depth(scene, method, depth + 1).0;
    let close_indent = INDENT.repeat(depth);
    let mut out = format!("{proto} {{\n");
    for (_, line) in lines {
        out.push_str(&format!("{line}\n"));
    }
    out.push_str(&format!("{close_indent}}}"));
    out
}

fn anonymous_class_source(scene: &Scene, class: &ArkClass, depth: usize) -> String {
    render_class_inner(scene, class, depth, true)
}

pub(super) fn strip_constructor_suffix(text: &str) -> Option<String> {
    let marker = ").constructor";
    let index = text.find(marker)?;
    let bytes = text.as_bytes();
    let mut depth = 1i32;
    let mut open = None;
    for i in (0..index).rev() {
        match bytes[i] {
            b')' => depth += 1,
            b'(' => {
                depth -= 1;
                if depth == 0 {
                    open = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let open = open?;
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..open]);
    out.push_str(&text[index + marker.len()..]);
    Some(out)
}

#[cfg(test)]
pub(super) fn render_value_source(scene: &Scene, value_id: u32, temps: &std::collections::HashMap<u32, String>) -> String {
    render_value_source_at(scene, value_id, temps, 0)
}

pub(super) fn render_value_source_at(scene: &Scene, value_id: u32, temps: &std::collections::HashMap<u32, String>, depth: usize) -> String {
    render_value_source_with(scene, value_id, temps, depth, None)
}

fn operand_needs_parens(scene: &Scene, value_id: u32) -> bool {
    use crate::base::ir::{StmtKind, ValueData};
    let ValueData::Local(local) = scene.ir_arena.value(value_id.into()) else {
        return false;
    };
    if !crate::base::ir::local_str(&scene.ir_arena.strings, local).starts_with(crate::base::names::synthetic::TEMP_LOCAL_PREFIX) {
        return false;
    }
    let Some(stmt_id) = local.get_declaring_stmt() else {
        return false;
    };
    match &scene.ir_arena.stmt(stmt_id).kind {
        StmtKind::Assign { right, .. } => matches!(scene.ir_arena.value(*right), ValueData::NormalBinopExpr { .. }),
        _ => false,
    }
}

fn field_ref_type_id(scene: &Scene, field: &crate::base::ir::FieldRefData) -> Option<u32> {
    if field.get_field_sig_id() >= 0 {
        if let Some(signature) = scene.registry.field_sig_canonicalizer.get(field.get_field_sig_id() as usize) {
            return Some(signature.type_id);
        }
    }
    if let Some(temp_id) = field.temp_sig() {
        if let Some(signature) = scene.registry.temp_field_sig_canonicalizer.get(temp_id.get() as usize) {
            return Some(signature.type_id);
        }
    }
    None
}

fn value_expression_type_id(scene: &Scene, value_id: u32) -> Option<u32> {
    use crate::base::ir::ValueData;
    match scene.ir_arena.value(value_id.into()) {
        ValueData::Local(local) => Some(local.type_id),
        ValueData::InstanceFieldRef { field, .. } | ValueData::StaticFieldRef { field } => field_ref_type_id(scene, field),
        _ => None,
    }
}

fn function_signature_from_type(scene: &Scene, type_id: u32) -> Option<crate::model::ark_signature::MethodSignature> {
    use crate::base::r#type::TypeData;
    let reg = &scene.registry;
    let (method_sig_id, temp_sig_id) = match reg.type_canonicalizer.get(type_id) {
        Some(TypeData::Function { method_sig_id, temp_sig_id, .. }) | Some(TypeData::Closure { method_sig_id, temp_sig_id, .. }) => (method_sig_id, temp_sig_id),
        _ => return None,
    };
    if method_sig_id >= 0 {
        if let Some(signature) = reg.method_sig_canonicalizer.get(method_sig_id as usize) {
            return Some(signature);
        }
    }
    let temp_id = temp_sig_id?;
    if let Some(signature) = reg.temp_method_sig_canonicalizer.get(temp_id as usize) {
        return Some(signature);
    }
    let replacement = reg.temp_method_sig_canonicalizer.get_replacement(temp_id as usize);
    if replacement >= 0 {
        return reg.method_sig_canonicalizer.get(replacement as usize);
    }
    None
}

fn render_local_source(scene: &Scene, value: &ValueData, depth: usize) -> String {
    let ValueData::Local(local) = value else {
        return String::new();
    };
    let name = crate::base::ir::local_str(&scene.ir_arena.strings, local).to_string();
    if name.starts_with(crate::base::names::synthetic::ANONYMOUS_METHOD_PREFIX) {
        if let Some(method) = resolve_function_method(scene, local.type_id) {
            return anonymous_method_source(scene, &method, depth);
        }
    }
    if name.starts_with(crate::base::names::synthetic::ANONYMOUS_CLASS_PREFIX) {
        if let Some(class) = resolve_class_type(scene, local.type_id) {
            return anonymous_class_source(scene, &class, depth);
        }
    }
    name
}

fn render_ptr_invoke_source(scene: &Scene, value: &ValueData, temps: &std::collections::HashMap<u32, String>, depth: usize) -> String {
    let ValueData::PtrInvokeExpr { ptr, invoke } = value else {
        return String::new();
    };
    let ptr_text = render_value_source_at(scene, (*ptr).into(), temps, depth);
    let mut signature_text = invoke
        .signature
        .as_ref()
        .map(|signature| signature.to_string_repr(&scene.registry))
        .or_else(|| {
            if invoke.method_sig_id >= 0 {
                scene
                    .registry
                    .method_sig_canonicalizer
                    .get(invoke.method_sig_id as usize)
                    .map(|signature| signature.to_string_repr(&scene.registry))
            } else {
                None
            }
        })
        .unwrap_or_default();
    if signature_text.contains("%unk") {
        if let Some(ptr_type_id) = value_expression_type_id(scene, (*ptr).into()) {
            if let Some(signature) = function_signature_from_type(scene, ptr_type_id) {
                signature_text = signature.to_string_repr(&scene.registry);
            }
        }
    }
    let args: Vec<String> = scene
        .ir_arena
        .invoke_args_of(invoke)
        .iter()
        .map(|&arg| render_value_source_at(scene, arg.into(), temps, depth))
        .collect();
    format!("ptrinvoke {ptr_text}<{signature_text}>({})", args.join(", "))
}

fn render_delete_source(scene: &Scene, value: &ValueData, temps: &std::collections::HashMap<u32, String>, depth: usize) -> String {
    let ValueData::DeleteExpr { field } = value else {
        return String::new();
    };
    let target = if !scene.types_inferred {
        if let ValueData::InstanceFieldRef { base, field: field_ref, .. } = scene.ir_arena.value(*field) {
            format!("{}.'{}'", render_value_source_at(scene, (*base).into(), temps, depth), field_name_source(scene, field_ref))
        } else {
            render_value_source_at(scene, (*field).into(), temps, depth)
        }
    } else {
        render_value_source_at(scene, (*field).into(), temps, depth)
    };
    format!("delete {target}")
}

fn render_binop_source(scene: &Scene, value: &ValueData, temps: &std::collections::HashMap<u32, String>, depth: usize) -> String {
    let binop = match value {
        ValueData::ConditionExpr { binop } | ValueData::NormalBinopExpr { binop } => binop,
        _ => return String::new(),
    };
    let operator = binop.operator.as_str();
    format!(
        "{} {} {}",
        render_value_source_with(scene, binop.op1.into(), temps, depth, Some(operator)),
        binop.operator,
        render_value_source_with(scene, binop.op2.into(), temps, depth, Some(operator))
    )
}

fn render_value_source_with(scene: &Scene, value_id: u32, temps: &std::collections::HashMap<u32, String>, depth: usize, parent_operator: Option<&str>) -> String {
    let wrap = matches!(parent_operator, Some("*") | Some("/") | Some("%")) && operand_needs_parens(scene, value_id);
    let body = |text: String| if wrap { format!("({text})") } else { text };
    if let Some(text) = temps.get(&value_id) {
        return body(text.clone());
    }
    let value = scene.ir_arena.value(value_id.into());
    match value {
        ValueData::Local(_) => body(render_local_source(scene, value, depth)),
        ValueData::Constant(constant) => body(constant_to_source(scene, constant)),
        ValueData::ThisRef { .. } => body("this".to_string()),
        ValueData::ParameterRef { .. } => body(format!("parameter{value_id}")),
        ValueData::ArrayRef { base, index } => body(format!(
            "{}[{}]",
            render_value_source_at(scene, (*base).into(), temps, depth),
            render_value_source_at(scene, (*index).into(), temps, depth)
        )),
        ValueData::InstanceFieldRef { base, field, .. } => {
            let name = field_name_source(scene, field);
            body(format!("{}.{}", render_value_source_at(scene, (*base).into(), temps, depth), name))
        }
        ValueData::StaticFieldRef { field } => {
            let name = field_name_source(scene, field);
            let class_name = field_declaring_class_name(scene, field);
            body(if class_name.is_empty() { name } else { format!("{class_name}.{name}") })
        }
        ValueData::InstanceInvokeExpr { base, invoke } => {
            let base_text = render_value_source_at(scene, (*base).into(), temps, depth);
            body(render_invoke_source(scene, invoke, Some(base_text), Some((*base).into()), temps, depth))
        }
        ValueData::StaticInvokeExpr { invoke } => body(render_invoke_source(scene, invoke, None, None, temps, depth)),
        ValueData::PtrInvokeExpr { .. } => body(render_ptr_invoke_source(scene, value, temps, depth)),
        ValueData::ConditionExpr { .. } | ValueData::NormalBinopExpr { .. } => body(render_binop_source(scene, value, temps, depth)),
        ValueData::UnopExpr { op, operator, .. } => body(format!("{operator}{}", render_value_source_at(scene, (*op).into(), temps, depth))),
        ValueData::NewExpr { class_type_id } => body(format!("new {}()", type_to_source(&scene.registry, *class_type_id))),
        ValueData::NewArrayExpr { base_type_id, size, .. } => body(format!(
            "new Array<{}>({})",
            type_to_source(&scene.registry, *base_type_id),
            render_value_source_at(scene, (*size).into(), temps, depth)
        )),
        ValueData::DeleteExpr { .. } => body(render_delete_source(scene, value, temps, depth)),
        ValueData::CastExpr { op, type_id } => body(format!(
            "{} as {}",
            render_value_source_at(scene, (*op).into(), temps, depth),
            type_to_source(&scene.registry, *type_id)
        )),
        ValueData::TypeOfExpr { op } => body(format!("typeof({})", render_value_source_at(scene, (*op).into(), temps, depth))),
        ValueData::InstanceOfExpr { op, check_type_id } => body(format!(
            "{} instanceof {}",
            render_value_source_at(scene, (*op).into(), temps, depth),
            type_to_source(&scene.registry, *check_type_id)
        )),
        ValueData::AwaitExpr { promise } => body(format!("await {}", render_value_source_at(scene, (*promise).into(), temps, depth))),
        ValueData::YieldExpr { yield_value } => body(format!("yield {}", render_value_source_at(scene, (*yield_value).into(), temps, depth))),
        ValueData::ClosureFieldRef { base, field_name_id, .. } => {
            let base = *base;
            let field_name_id = *field_name_id;
            body(format!("{}.{}", render_value_source_at(scene, base.into(), temps, depth), scene.ir_arena.strings.get(field_name_id)))
        }
        ValueData::PhiExpr(phi) => {
            let rendered: Vec<String> = phi.args.iter().map(|&arg| render_value_source_at(scene, arg.into(), temps, depth)).collect();
            body(format!("phi({})", rendered.join(", ")))
        }
        ValueData::GlobalRef { name_id, .. } => {
            let name_id = *name_id;
            body(scene.ir_arena.strings.get(name_id).to_string())
        }
        _ => String::new(),
    }
}

pub(super) fn field_name_source(scene: &Scene, field: &crate::base::ir::FieldRefData) -> String {
    if field.get_field_sig_id() >= 0 {
        if let Some(signature) = scene.registry.field_sig_canonicalizer.get(field.get_field_sig_id() as usize) {
            return signature.field_name.clone();
        }
    }
    if let Some(temp_id) = field.temp_sig() {
        if let Some(signature) = scene.registry.temp_field_sig_canonicalizer.get(temp_id.get() as usize) {
            return signature.field_name.clone();
        }
    }
    String::new()
}

fn field_declaring_class_name(scene: &Scene, field: &crate::base::ir::FieldRefData) -> String {
    let class_sig_id = if field.get_field_sig_id() >= 0 {
        scene
            .registry
            .field_sig_canonicalizer
            .get(field.get_field_sig_id() as usize)
            .and_then(|signature| signature.declaring_class_sig_id)
    } else if let Some(temp_id) = field.temp_sig() {
        scene
            .registry
            .temp_field_sig_canonicalizer
            .get(temp_id.get() as usize)
            .and_then(|signature| signature.declaring_class_sig_id)
    } else {
        None
    };
    class_sig_id
        .and_then(|class_id| scene.registry.class_sig_canonicalizer.get(class_id.max(0) as usize))
        .map(|class| class.class_name.clone())
        .unwrap_or_default()
}

pub(super) fn field_declaring_class_is_enum(scene: &Scene, field: &crate::base::ir::FieldRefData) -> bool {
    let class_sig_id = if field.get_field_sig_id() >= 0 {
        scene
            .registry
            .field_sig_canonicalizer
            .get(field.get_field_sig_id() as usize)
            .and_then(|signature| signature.declaring_class_sig_id)
    } else if let Some(temp_id) = field.temp_sig() {
        scene
            .registry
            .temp_field_sig_canonicalizer
            .get(temp_id.get() as usize)
            .and_then(|signature| signature.declaring_class_sig_id)
    } else {
        None
    };
    class_sig_id
        .and_then(|class_id| scene.registry.class_sig_canonicalizer.get_model(class_id.max(0) as usize))
        .map(|class| class.get_category() == crate::model::ark_class::class_category::ENUM)
        .unwrap_or(false)
}

fn collect_used_temp_names(scene: &Scene, cfg: &crate::graph::cfg::Cfg) -> std::collections::HashSet<String> {
    use crate::base::ir::StmtKind;
    let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut seen: std::collections::HashSet<u32> = std::collections::HashSet::new();
    let mut stack = vec![cfg.get_starting_block(&scene.ir_arena).unwrap_or(cfg.entry_block.get().into()).get()];
    while let Some(block) = stack.pop() {
        if !seen.insert(block) {
            continue;
        }
        for &stmt_id in &cfg.blocks[block as usize].stmts {
            match &scene.ir_arena.stmt(stmt_id).kind {
                StmtKind::Assign { left, right } => collect_assign_used_temps(scene, (*left).into(), (*right).into(), &mut used),
                StmtKind::Invoke { invoke_expr } => collect_value_used_temps(scene, (*invoke_expr).into(), &mut used),
                StmtKind::If { condition_expr } => collect_value_used_temps(scene, (*condition_expr).into(), &mut used),
                StmtKind::Return { op } | StmtKind::Throw { op } => collect_value_used_temps(scene, (*op).into(), &mut used),
                StmtKind::ReturnVoid | StmtKind::Dummy { .. } | StmtKind::AliasTypeDefine(_) => {}
            }
        }
        for successor in cfg.blocks[block as usize].successor_blocks.iter() {
            stack.push(successor.get());
        }
    }
    used
}

fn collect_assign_used_temps(scene: &Scene, left: u32, right: u32, used: &mut std::collections::HashSet<String>) {
    if !matches!(scene.ir_arena.value(left.into()), crate::base::ir::ValueData::Local(_)) {
        collect_value_used_temps(scene, left, used);
    }
    collect_value_used_temps(scene, right, used);
}

fn collect_value_used_temps(scene: &Scene, value_id: u32, used: &mut std::collections::HashSet<String>) {
    use crate::base::ir::ValueData;
    match scene.ir_arena.value(value_id.into()) {
        ValueData::Local(local) => {
            let name = crate::base::ir::local_str(&scene.ir_arena.strings, local);
            if name.starts_with(crate::base::names::synthetic::TEMP_LOCAL_PREFIX) {
                used.insert(name.to_string());
            }
        }
        ValueData::ArrayRef { base, index } => {
            collect_value_used_temps(scene, (*base).into(), used);
            collect_value_used_temps(scene, (*index).into(), used);
        }
        ValueData::InstanceFieldRef { base, .. } => collect_value_used_temps(scene, (*base).into(), used),
        ValueData::InstanceInvokeExpr { base, invoke } => {
            collect_value_used_temps(scene, (*base).into(), used);
            for &arg in scene.ir_arena.invoke_args_of(invoke) {
                collect_value_used_temps(scene, arg.into(), used);
            }
        }
        ValueData::StaticInvokeExpr { invoke } => {
            for &arg in scene.ir_arena.invoke_args_of(invoke) {
                collect_value_used_temps(scene, arg.into(), used);
            }
        }
        ValueData::PtrInvokeExpr { ptr, invoke } => {
            collect_value_used_temps(scene, (*ptr).into(), used);
            for &arg in scene.ir_arena.invoke_args_of(invoke) {
                collect_value_used_temps(scene, arg.into(), used);
            }
        }
        ValueData::ConditionExpr { binop } | ValueData::NormalBinopExpr { binop } => {
            collect_value_used_temps(scene, binop.op1.into(), used);
            collect_value_used_temps(scene, binop.op2.into(), used);
        }
        ValueData::UnopExpr { op, .. } => collect_value_used_temps(scene, (*op).into(), used),
        ValueData::NewArrayExpr { size, .. } => collect_value_used_temps(scene, (*size).into(), used),
        ValueData::DeleteExpr { field } => collect_value_used_temps(scene, (*field).into(), used),
        ValueData::CastExpr { op, .. } | ValueData::TypeOfExpr { op } | ValueData::InstanceOfExpr { op, .. } => collect_value_used_temps(scene, (*op).into(), used),
        ValueData::AwaitExpr { promise } => collect_value_used_temps(scene, (*promise).into(), used),
        ValueData::YieldExpr { yield_value } => collect_value_used_temps(scene, (*yield_value).into(), used),
        ValueData::ClosureFieldRef { base, .. } => collect_value_used_temps(scene, (*base).into(), used),
        ValueData::PhiExpr(phi) => {
            for &arg in phi.args.iter() {
                collect_value_used_temps(scene, arg.into(), used);
            }
        }
        _ => {}
    }
}

pub(super) fn render_method_body_full_with_depth(scene: &Scene, method: &ArkMethod, base_depth: usize) -> (Vec<(i32, String)>, std::collections::HashMap<String, String>) {
    let Some(body) = method.get_body() else {
        return (Vec::new(), std::collections::HashMap::new());
    };
    let Some(cfg_id) = body.get_cfg() else {
        return (Vec::new(), std::collections::HashMap::new());
    };
    let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
        return (Vec::new(), std::collections::HashMap::new());
    };
    let local_names: std::collections::HashSet<String> = body.get_locals().keys(&scene.ir_arena.strings).map(str::to_string).collect();
    let is_default_method = method.get_name(&scene.registry) == crate::base::names::synthetic::DEFAULT_ARK_METHOD_NAME;
    let exported_locals: std::collections::HashSet<String> = if is_default_method {
        method
            .get_declaring_ark_file(&scene.registry)
            .map(|file| {
                file.get_export_infos()
                    .iter()
                    .filter(|info| info.get_from().is_none())
                    .map(|info| info.get_export_clause_name().to_string())
                    .collect()
            })
            .unwrap_or_default()
    } else {
        std::collections::HashSet::new()
    };
    let mut emitter = BodyEmitter {
        scene,
        cfg,
        source_file: if scene.types_inferred { None } else { method.get_declaring_ark_file(&scene.registry) },
        base_depth,
        used_temps: collect_used_temp_names(scene, cfg),
        loops: analyze_loops(scene, cfg),
        active_loop_headers: std::collections::HashSet::new(),
        loop_contexts: Vec::new(),
        skip_stmts: std::collections::HashSet::new(),
        force_print_temps: false,
        temps: std::collections::HashMap::new(),
        visited: std::collections::HashSet::new(),
        handled_traps: std::collections::HashSet::new(),
        handled_try_regions: std::collections::HashSet::new(),
        last_block: None,
        lines: Vec::new(),
        current_line: 0,
        pending_comments: Vec::new(),
        last_real_comments: Vec::new(),
        field_temps: std::collections::HashMap::new(),
        object_literals: std::collections::HashMap::new(),
        local_names,
        defined_locals: std::collections::HashSet::new(),
        is_default_method,
        exported_locals,
    };
    let start = cfg.get_starting_block(&scene.ir_arena).unwrap_or(cfg.entry_block.get().into());
    emitter.emit_region(start.into(), &std::collections::HashSet::new(), 0);
    (emitter.lines, emitter.field_temps)
}

pub(super) fn block_ids(blocks: &[crate::base::ids::BlockId]) -> Vec<u32> {
    blocks.iter().map(|block| block.get()).collect()
}

pub(super) fn render_alias_define(scene: &Scene, data: &crate::base::ir::AliasTypeDefineData) -> String {
    use crate::base::r#type::TypeData;
    let reg = &scene.registry;
    let mut modifier = modifiers_to_string(data.modifiers);
    if !modifier.is_empty() {
        modifier.push(' ');
    }
    let (name, generics) = match reg.type_canonicalizer.get(data.alias_type_id) {
        Some(TypeData::AliasType { alias_name, generic_type_ids, .. }) => {
            let generics = generic_type_ids
                .as_ref()
                .map(|ids| format!("<{}>", ids.iter().map(|&id| type_to_source(reg, id)).collect::<Vec<String>>().join(", ")))
                .unwrap_or_default();
            (alias_name.clone(), generics)
        }
        _ => (type_to_source(reg, data.alias_type_id), String::new()),
    };
    let rhs = if data.import_rhs == 0 {
        type_to_source(reg, data.right_type_id)
    } else {
        scene.ir_arena.strings.get(data.import_rhs - 1).to_string()
    };
    format!("{modifier}type {name}{generics} = {rhs};")
}
