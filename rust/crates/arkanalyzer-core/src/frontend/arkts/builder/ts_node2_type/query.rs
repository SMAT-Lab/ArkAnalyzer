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
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;
use arkanalyzer_parser::utilities::get_text;
use arkanalyzer_parser::utilities::is_qualified_name_kind;

pub(super) fn build_type_from_type_query(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext) -> u32 {
    let n = arena.get(node);
    let expr_name = n.node_field("exprName").unwrap();
    let en = arena.get(expr_name);
    let (op_is_local, op_name) = if is_qualified_name_kind(en.kind) {
        let left = en.node_field("left").unwrap();
        if get_text(arena, left, text) == "this" {
            let right = en.node_field("right").unwrap();
            (false, format!("this.{}", get_text(arena, right, text)))
        } else {
            (true, get_text(arena, expr_name, text))
        }
    } else {
        (true, en.str_field("escapedText").unwrap_or("").to_string())
    };
    let generic_type_ids: Option<Vec<u32>> = if n.field("typeArguments").is_some() {
        Some(n.nodes_field("typeArguments").iter().map(|&a| ts_node2_type(reg, arena, a, text, ctx, None)).collect())
    } else {
        None
    };
    let mut generic_type_ids = generic_type_ids;
    let op_name = if op_is_local && ctx.declaring_file_id > 0 {
        let mut found = None;
        let class_candidates: Vec<i32> = if reg.class_sig_name_index.is_empty() {
            (0..reg.class_sig_canonicalizer.size() as i32).collect()
        } else {
            reg.class_sig_name_index.get(&op_name).cloned().unwrap_or_default()
        };
        for class_id in class_candidates {
            let Some(class) = reg.class_sig_canonicalizer.get_model(class_id as usize) else {
                continue;
            };
            if class.get_name(reg) == op_name && class.get_declaring_file_id() == ctx.declaring_file_id {
                found = Some(class.get_signature(reg).to_string_repr(reg));
                break;
            }
        }
        if found.is_none() {
            found = find_type_query_method(reg, &op_name, ctx, &mut generic_type_ids);
        }
        found.unwrap_or(op_name)
    } else {
        op_name
    };
    reg.type_query_type_id(op_is_local, &op_name, ctx.declaring_key, generic_type_ids)
}

fn find_type_query_method(reg: &Registry, op_name: &str, ctx: &TypeBuildContext, generic_type_ids: &mut Option<Vec<u32>>) -> Option<String> {
    for class_id in 0..reg.class_sig_canonicalizer.size() {
        let Some(class) = reg.class_sig_canonicalizer.get_model(class_id).cloned() else {
            continue;
        };
        if class.get_declaring_file_id() != ctx.declaring_file_id {
            continue;
        }
        let Some(method) = class.get_method_with_name(reg, op_name) else {
            continue;
        };
        let Some(method_signature) = method.get_signature(reg).cloned() else {
            continue;
        };
        if !ctx.type_query_substitute_generics {
            *generic_type_ids = None;
            return Some(method_signature.to_string_repr(reg));
        }
        let reals = generic_type_ids.clone().unwrap_or_default();
        let generic_text = if reals.is_empty() {
            String::new()
        } else {
            format!("<{}>", reals.iter().map(|&id| crate::base::r#type::type_to_string(reg, id)).collect::<Vec<_>>().join(", "))
        };
        let params: Vec<String> = method_signature
            .method_sub_signature
            .parameters
            .iter()
            .map(|parameter| match reg.type_canonicalizer.get(parameter.type_id) {
                Some(crate::base::r#type::TypeData::Generic { index, .. }) => reals
                    .get(index as usize)
                    .map(|&real| crate::base::r#type::type_to_string(reg, real))
                    .unwrap_or_else(|| crate::base::r#type::type_to_string(reg, parameter.type_id)),
                _ => crate::base::r#type::type_to_string(reg, parameter.type_id),
            })
            .collect();
        *generic_type_ids = None;
        return Some(format!("{}.{}{}({})", class.get_signature(reg).to_string_repr(reg), op_name, generic_text, params.join(", ")));
    }
    None
}
