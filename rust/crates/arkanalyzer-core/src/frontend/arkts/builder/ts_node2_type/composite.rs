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

use super::context::TypeBuildContext;
use super::ts_node2_type;
use crate::base::r#type::TypeData;
use crate::frontend::arkts::builder::AstView;
use crate::frontend::arkts::builder::ClassTarget;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;

pub(super) fn build_type_from_union_or_intersection(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext) -> u32 {
    let n = arena.get(node);
    let member_ctx = ctx.clone().with_defer_interface_refs(true);
    let ids: Vec<u32> = n.nodes_field("types").iter().map(|&t| ts_node2_type(reg, arena, t, text, &member_ctx, None)).collect();
    if n.kind == 192 { reg.union_type_id(&ids, 0) } else { reg.intersection_type_id(&ids) }
}

/// TS's IR `resolveTypeNode` (used for alias definitions and casts) maps primitive keyword
/// kinds it does not model to `Unknown`, while the shared type builder keeps them as an
/// unclear reference (`symbol` -> `SymbolKeyword`). Normalize such members after the shared
/// builder so alias IR matches the mainline (`PropertyKey = string | number | unknown`).
pub fn normalize_ir_keyword_types(reg: &mut Registry, type_id: u32) -> u32 {
    match reg.type_canonicalizer.get_ref(type_id).cloned() {
        Some(TypeData::UnclearReference { name, .. }) if name == "SymbolKeyword" => reg.unknown_type_id(),
        Some(TypeData::Union { type_ids, curr_type_id }) => {
            let mut changed = false;
            let ids: Vec<u32> = type_ids
                .iter()
                .map(|&id| {
                    let new_id = normalize_ir_keyword_types(reg, id);
                    changed |= new_id != id;
                    new_id
                })
                .collect();
            if changed { reg.union_type_id(&ids, curr_type_id) } else { type_id }
        }
        Some(TypeData::Intersection { type_ids }) => {
            let mut changed = false;
            let ids: Vec<u32> = type_ids
                .iter()
                .map(|&id| {
                    let new_id = normalize_ir_keyword_types(reg, id);
                    changed |= new_id != id;
                    new_id
                })
                .collect();
            if changed { reg.intersection_type_id(&ids) } else { type_id }
        }
        Some(TypeData::Tuple { type_ids, readonly_flag }) => {
            let mut changed = false;
            let ids: Vec<u32> = type_ids
                .iter()
                .map(|&id| {
                    let new_id = normalize_ir_keyword_types(reg, id);
                    changed |= new_id != id;
                    new_id
                })
                .collect();
            if changed { reg.tuple_type_id(&ids, readonly_flag) } else { type_id }
        }
        Some(TypeData::Array {
            base_type_id,
            dimension,
            readonly_flag,
        }) => {
            let new_base = normalize_ir_keyword_types(reg, base_type_id);
            if new_base != base_type_id {
                reg.array_type_id(new_base, dimension, readonly_flag)
            } else {
                type_id
            }
        }
        _ => type_id,
    }
}

pub(super) fn build_type_from_type_operator(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext) -> u32 {
    let operator = arena.get(node).int_field("operator").unwrap_or(0);
    let type_node = arena.get(node).node_field("type").unwrap();
    let type_id = ts_node2_type(reg, arena, type_node, text, ctx, None);
    match operator {
        147 => match reg.type_canonicalizer.get(type_id) {
            Some(TypeData::Array { base_type_id, dimension, .. }) => reg.array_type_id(base_type_id, dimension, Some(true)),
            Some(TypeData::Tuple { type_ids, .. }) => reg.tuple_type_id(&type_ids, Some(true)),
            _ => type_id,
        },
        142 => reg.keyof_type_id(type_id),
        158 => reg.unknown_type_id(),
        _ => reg.unknown_type_id(),
    }
}

pub(super) fn build_type_from_function_type(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext) -> u32 {
    let class_sig_id = ctx.declaring_class_sig_id;
    let mut cls = if class_sig_id > 0 {
        match reg.class_sig_canonicalizer.get_model(class_sig_id as usize).cloned() {
            Some(c) => c,
            None => {
                let mut c = crate::model::ark_class::ArkClass::new(ctx.declaring_file_id, ctx.declaring_namespace_sig_id);
                if let Some(sig) = reg.class_sig_canonicalizer.get_ref(class_sig_id as usize).cloned() {
                    c.set_signature(reg, &sig);
                    reg.register_class(class_sig_id, c.clone());
                }
                c
            }
        }
    } else {
        crate::model::ark_class::ArkClass::new(ctx.declaring_file_id, ctx.declaring_namespace_sig_id)
    };
    // While a class body is being built the registry copy may not carry its type parameters
    // yet; the enclosing context does, so seed them for the function-type's method context
    // (e.g. WrappedBuilder's constructor parameter `(...args: Args extends Object[])`).
    if !ctx.class_generics.is_empty() && cls.get_generic_type_ids().map(|ids| ids.is_empty()).unwrap_or(true) {
        cls.set_generic_type_ids(Some(ctx.class_generics.to_vec()));
    }
    let mut ir_arena = crate::base::ir::IrArena::new();
    let mut cfgs: Vec<crate::graph::cfg::Cfg> = Vec::new();
    let mtd = crate::frontend::arkts::builder::ark_method_builder::build_ark_method_from_class(
        reg,
        &mut ir_arena,
        &mut cfgs,
        AstView { ast: arena, text },
        node,
        ClassTarget { cls: &mut cls, this_type_id: 0 },
        None,
    );
    if class_sig_id > 0 {
        reg.register_class(cls.get_class_sig_id(), cls.clone());
    }
    let generic_ids: Option<Vec<u32>> = mtd.get_generic_type_ids().map(|ids| ids.to_vec()).filter(|ids| !ids.is_empty());
    match mtd.get_signature(reg).cloned() {
        Some(s) => reg.function_type_id(&s, generic_ids),
        None => reg.unknown_type_id(),
    }
}
