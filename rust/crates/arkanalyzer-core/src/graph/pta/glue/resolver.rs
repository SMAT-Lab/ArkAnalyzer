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

use super::dispatch::callee_this_ref;
use super::external::default_local_in;
use super::external::resolve_import_file;
use super::external::single_default_local;
use super::functions::cfg_stmt_ids;
use super::functions::method_param_values;
use super::functions::{method_func_stmts, method_return_values_with_stmts};
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::r#type::TypeData;
use crate::base::r#type::type_to_string;
use crate::graph::pta::CalleeInfo;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::ir_adapter::IrAdapter;
use crate::graph::pta::pag::PagNodeKind;
use crate::graph::pta::pag::PagValue;
use crate::graph::pta::pag_builder::CallArg;
use crate::graph::pta::pag_builder::PagBuilder;
use crate::graph::pta::plugins::FunctionMethodKind;
use crate::graph::pta::utils::BuiltApiType;
use crate::scene::Scene;

pub struct FunctionNodeResolver;

pub(super) struct GlueCalleeProvider<'a> {
    pub(super) scene: &'a Scene,
    pub(super) adapter: &'a IrAdapter<'a>,
}

pub(super) fn build_sdk_info(scene: &Scene, callee_id: u32) -> Option<crate::graph::pta::plugins::SdkInfo> {
    let method = scene.get_method(callee_id)?;
    let return_type_id = method.get_signature(&scene.registry)?.method_sub_signature.return_type_id;
    let (return_kind, return_type_name) = match scene.registry.type_canonicalizer.get(return_type_id) {
        Some(TypeData::Class { .. }) => (crate::graph::pta::plugins::SdkReturnKind::Class, Some(type_to_string(&scene.registry, return_type_id))),
        Some(TypeData::UnclearReference { name, real_generic_type_ids }) => {
            let base = crate::base::r#type::class_string_by_name(&scene.registry, &name).unwrap_or_else(|| name.clone());
            let full = match real_generic_type_ids {
                Some(ids) if !ids.is_empty() => {
                    let generics: Vec<String> = ids.iter().map(|id| type_to_string(&scene.registry, *id)).collect();
                    format!("{base}<{}>", generics.join(","))
                }
                _ => base,
            };
            (crate::graph::pta::plugins::SdkReturnKind::Class, Some(full))
        }
        Some(TypeData::Union { type_ids, .. }) => {
            let class = type_ids.iter().any(|id| matches!(scene.registry.type_canonicalizer.get(*id), Some(TypeData::Class { .. })));
            (crate::graph::pta::plugins::SdkReturnKind::Union { class: class.then(String::new) }, None)
        }
        _ => (crate::graph::pta::plugins::SdkReturnKind::None, None),
    };
    Some(crate::graph::pta::plugins::SdkInfo {
        return_kind,
        return_type_name,
        params: Vec::new(),
    })
}

pub(super) fn function_invoke_kind(method_type: BuiltApiType) -> Option<FunctionMethodKind> {
    match method_type {
        BuiltApiType::FunctionCall => Some(FunctionMethodKind::Call),
        BuiltApiType::FunctionApply => Some(FunctionMethodKind::Apply),
        BuiltApiType::FunctionBind => Some(FunctionMethodKind::Bind),
        _ => None,
    }
}

pub(super) fn invoke_call_args(adapter: &IrAdapter<'_>, invoke: &crate::base::ir::InvokeExprData) -> Vec<CallArg> {
    adapter
        .arena
        .invoke_args_of(invoke)
        .iter()
        .map(|id| {
            adapter.call_arg(*id).unwrap_or(CallArg {
                value: PagValue::Constant {
                    value_id: (*id).into(),
                    text: String::new(),
                },
                kind: PagNodeKind::LocalVar,
                is_constant: false,
                is_expression: true,
            })
        })
        .collect()
}

fn stmt_mentions_value(scene: &Scene, value_id: u32, needle: u32) -> bool {
    if value_id == needle {
        return true;
    }
    match scene.ir_arena.values.get(value_id as usize) {
        Some(ValueData::ArrayRef { base, .. }) | Some(ValueData::InstanceFieldRef { base, .. }) => stmt_mentions_value(scene, base.get(), needle),
        Some(ValueData::InstanceInvokeExpr { base, invoke }) => {
            stmt_mentions_value(scene, base.get(), needle) || scene.ir_arena.invoke_args_of(invoke).iter().any(|id| stmt_mentions_value(scene, id.get(), needle))
        }
        Some(ValueData::StaticInvokeExpr { invoke }) | Some(ValueData::PtrInvokeExpr { invoke, .. }) => {
            scene.ir_arena.invoke_args_of(invoke).iter().any(|id| stmt_mentions_value(scene, id.get(), needle))
        }
        _ => false,
    }
}

pub(super) fn transfer_apply_args(scene: &Scene, adapter: &IrAdapter<'_>, array_value: Option<ValueId>) -> Vec<CallArg> {
    let Some(array_value) = array_value else {
        return Vec::new();
    };
    let Some(ValueData::Local(local)) = scene.ir_arena.values.get(array_value.get() as usize) else {
        return Vec::new();
    };
    if !matches!(scene.registry.type_canonicalizer.get(local.type_id), Some(TypeData::Array { .. })) {
        return Vec::new();
    }
    let mut result = Vec::new();
    for stmt in scene.ir_arena.stmts.iter() {
        let StmtKind::Assign { left, right } = &stmt.kind else {
            continue;
        };
        let Some(ValueData::Local(_)) = scene.ir_arena.values.get(right.get() as usize) else {
            continue;
        };
        if !stmt_mentions_value(scene, (*left).into(), array_value.get()) {
            continue;
        }
        if let Some(arg) = adapter.call_arg(*right) {
            result.push(arg);
        }
    }
    result
}

pub(super) fn setup_arrow_function_this(builder: &mut PagBuilder, scene: &Scene, adapter: &IrAdapter<'_>, func_id: u32, cid: ContextId) {
    let Some(method) = scene.get_method(func_id) else {
        return;
    };
    let name = method.get_name(&scene.registry);
    if !name.contains("%AM") {
        return;
    }
    let Some(outer_id) = method.get_outer_method_sig_id() else {
        return;
    };
    let Some(this_ref) = callee_this_ref(scene, adapter, func_id) else {
        return;
    };
    let object_node = builder.arrow_function_object_node(&name);
    let outer_cid = object_node.and_then(|node| builder.pag().get_node(node)).and_then(|node| node.cid);
    let outer_this = scene.get_method(outer_id).and_then(|method| {
        let id = method.body.as_ref().and_then(|body| body.get_locals().get(&scene.ir_arena.strings, "this")).copied();
        id.map(|id| PagValue::Local {
            value_id: id,
            name: "this".to_string(),
        })
    });
    let outer_node = outer_this.as_ref().and_then(|local| builder.find_this_node_for_method(local, outer_cid));
    builder.setup_arrow_function_this(&name, cid, &this_ref, object_node, outer_node);
}

pub(super) fn build_function_method_ids(scene: &Scene) -> std::collections::HashMap<u32, u32> {
    let mut ids = std::collections::HashMap::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let type_id = match value {
            ValueData::Local(local) => local.type_id,
            ValueData::InstanceFieldRef { field, .. } | ValueData::StaticFieldRef { field } => match field.instantiated_type() {
                Some(type_id) => type_id.get(),
                None => continue,
            },
            _ => continue,
        };
        let Some(type_data) = scene.registry.type_canonicalizer.get(type_id) else {
            continue;
        };
        let method_sig_id = match type_data {
            TypeData::Function { method_sig_id, .. } | TypeData::Closure { method_sig_id, .. } => method_sig_id,
            _ => continue,
        };
        if method_sig_id >= 0 {
            ids.insert(index as u32, method_sig_id as u32);
        }
    }
    ids
}

pub(super) fn build_foreach_info(scene: &Scene, adapter: &IrAdapter<'_>, signature: &str, arg_ids: &[ValueId]) -> Option<crate::graph::pta::plugins::ForeachInfo> {
    let class_part = signature.split(": ").nth(1).unwrap_or(signature);
    let container_class = class_part.split(['.', ' ', '(']).next()?.trim().to_string();
    let callback_id = arg_ids.iter().copied().find(|id| {
        let Some(ValueData::Local(local)) = scene.ir_arena.values.get(id.get() as usize) else {
            return false;
        };
        matches!(scene.registry.type_canonicalizer.get(local.type_id), Some(TypeData::Function { .. } | TypeData::Closure { .. }))
    })?;
    let ValueData::Local(callback_local) = scene.ir_arena.values.get(callback_id.get() as usize)? else {
        return None;
    };
    let callback_sig = match scene.registry.type_canonicalizer.get(callback_local.type_id)? {
        TypeData::Function { method_sig_id, .. } | TypeData::Closure { method_sig_id, .. } => method_sig_id,
        _ => return None,
    };
    if callback_sig < 0 {
        return None;
    }
    let callback_func_id = callback_sig as u32;
    let params = method_param_values(scene, adapter, callback_func_id);
    let first_param_is_lexical_env = first_param_is_lexical_env(scene, callback_func_id);
    Some(crate::graph::pta::plugins::ForeachInfo {
        callback_func_id,
        container_class,
        callback_params: params,
        first_param_is_lexical_env,
    })
}

fn first_param_is_lexical_env(scene: &Scene, func_id: u32) -> bool {
    let Some(method) = scene.get_method(func_id) else {
        return false;
    };
    let Some(cfg_id) = method.body.as_ref().and_then(|body| body.get_cfg()) else {
        return false;
    };
    for stmt in scene.cfgs.get(cfg_id as usize).map(cfg_stmt_ids).unwrap_or_default() {
        let Some(StmtKind::Assign { right, .. }) = scene.ir_arena.stmts.get(stmt as usize).map(|stmt| &stmt.kind) else {
            continue;
        };
        let Some(ValueData::ParameterRef { index, param_type_id }) = scene.ir_arena.values.get(right.get() as usize) else {
            continue;
        };
        if *index == 0 {
            return matches!(scene.registry.type_canonicalizer.get(*param_type_id), Some(TypeData::LexicalEnv { .. }));
        }
    }
    false
}

pub(super) fn build_closure_lookup(scene: &Scene) -> std::collections::HashMap<u32, Vec<u32>> {
    let mut lookup: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
    for (index, value) in scene.ir_arena.values.iter().enumerate() {
        let (base, field_name_id) = match value {
            ValueData::ClosureFieldRef { base, field_name_id, .. } => (*base, *field_name_id),
            _ => continue,
        };
        let Some(ValueData::Local(local)) = scene.ir_arena.values.get(base.get() as usize) else {
            continue;
        };
        let Some(TypeData::LexicalEnv { closures, .. }) = scene.registry.type_canonicalizer.get(local.type_id) else {
            continue;
        };
        let field_name = scene.ir_arena.strings.get(field_name_id);
        for (name, captured) in closures {
            if name.as_str() == field_name {
                lookup.entry(index as u32).or_default().push(captured);
            }
        }
    }
    lookup
}

pub(super) fn build_local_aliases(scene: &Scene) -> std::collections::HashMap<u32, u32> {
    let mut aliases = std::collections::HashMap::new();
    for file in scene.get_files() {
        for (name, import) in file.import_infos.iter() {
            let Some(from) = import.import_from.as_deref() else {
                continue;
            };
            let Some(target_file) = resolve_import_file(scene, from) else {
                continue;
            };
            let target = single_default_local(scene, target_file.file_sig_id)
                .or_else(|| default_local_in(scene, target_file.file_sig_id, &import.get_origin_name()))
                .or_else(|| default_local_in(scene, target_file.file_sig_id, name));
            let Some(target) = target else {
                continue;
            };
            collect_local_aliases(scene, &mut aliases, file.file_sig_id, name, target.value_id());
        }
    }
    aliases
}

fn collect_local_aliases(scene: &Scene, aliases: &mut std::collections::HashMap<u32, u32>, file_sig_id: i32, name: &str, target_value: Option<u32>) {
    for method in scene.get_all_methods() {
        let Some(class) = scene.get_class(method.get_declaring_class_id()) else {
            continue;
        };
        if class.get_declaring_file_id() != file_sig_id {
            continue;
        }
        let Some(body) = method.body.as_ref() else {
            continue;
        };
        let Some(cfg_id) = body.get_cfg() else {
            continue;
        };
        for stmt in scene.cfgs.get(cfg_id as usize).map(cfg_stmt_ids).unwrap_or_default() {
            collect_stmt_aliases(scene, aliases, stmt, name, target_value);
        }
    }
}

fn collect_stmt_aliases(scene: &Scene, aliases: &mut std::collections::HashMap<u32, u32>, stmt: u32, name: &str, target_value: Option<u32>) {
    for id in stmt_value_ids(scene, stmt) {
        let Some(ValueData::Local(local)) = scene.ir_arena.values.get(id as usize) else {
            continue;
        };
        if crate::base::ir::local_str(&scene.ir_arena.strings, local) == name {
            aliases.insert(id, target_value.unwrap_or(id));
        }
    }
}

fn stmt_value_ids(scene: &Scene, stmt: u32) -> Vec<u32> {
    match &scene.ir_arena.stmts[stmt as usize].kind {
        StmtKind::Assign { left, right } => vec![(*left).into(), (*right).into()],
        StmtKind::Return { op } => vec![(*op).into()],
        StmtKind::Throw { op } => vec![(*op).into()],
        StmtKind::If { condition_expr } => vec![(*condition_expr).into()],
        StmtKind::Invoke { invoke_expr } => vec![(*invoke_expr).into()],
        _ => Vec::new(),
    }
}

pub(super) fn container_class_map(scene: &Scene, adapter: &IrAdapter<'_>) -> std::collections::HashMap<u32, String> {
    let mut classes = std::collections::HashMap::new();
    for value_id in 0..scene.ir_arena.values.len() as u32 {
        if let Some(class_name) = adapter.container_class(value_id.into()) {
            classes.insert(value_id, class_name);
        }
    }
    classes
}

impl crate::graph::pta::pag_builder::CalleeResolver for FunctionNodeResolver {
    fn method_of_function_node(&self, node: &crate::graph::pta::pag::PagNode) -> Option<u32> {
        match &node.data {
            crate::graph::pta::pag::PagNodeData::Func(func) => func.method_sig_id.filter(|id| *id >= 0).map(|id| id as u32),
            _ => None,
        }
    }

    fn class_of_new_value(&self, _value: &PagValue) -> Option<i32> {
        None
    }

    fn method_in_class_hierarchy(&self, _class_id: i32, _method_name: &str) -> Option<u32> {
        None
    }

    fn method_of_signature(&self, _signature: u32) -> Option<u32> {
        None
    }

    fn function_typed_arg_methods(&self, _call_site: &crate::graph::pta::pag::DynCallSiteKey) -> Vec<u32> {
        Vec::new()
    }
}

impl crate::graph::pta::pag_builder::StaticCalleeProvider for GlueCalleeProvider<'_> {
    fn callee_info(&self, func_id: u32) -> Option<CalleeInfo> {
        let method = self.scene.get_method(func_id)?;
        Some(CalleeInfo {
            func_id,
            has_cfg: method.body.as_ref().and_then(|body| body.get_cfg()).is_some(),
            is_sdk: false,
            params: method_param_values(self.scene, self.adapter, func_id),
            returns: method_return_values_with_stmts(self.scene, self.adapter, func_id),
            statements: method_func_stmts(self.scene, self.adapter, func_id),
            return_is_class_type: false,
            is_static: method.is_static(),
        })
    }
}
