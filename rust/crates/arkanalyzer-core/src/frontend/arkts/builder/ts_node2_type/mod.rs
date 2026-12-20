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

mod composite;
mod context;
mod generics;
mod literal;
mod query;
mod reference;

use crate::frontend::arkts::builder::builder_utils::build_type_from_pre_str;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;
use arkanalyzer_parser::utilities::get_text;
use composite::build_type_from_function_type;
use composite::build_type_from_type_operator;
use composite::build_type_from_union_or_intersection;
use generics::build_type_from_type_parameter;
use literal::build_type_from_type_literal;
use literal::syntax_kind_name;
use query::build_type_from_type_query;
use reference::build_type_from_type_reference;

pub use composite::normalize_ir_keyword_types;
pub use context::{TypeBuildContext, TypeContextKind};
pub use generics::{build_generic_type, build_type_parameters};
pub use literal::{js_parse_float, resolve_literal_type_node};

/// Render an `ImportType` node (`import('...').a.b`) as the canonical spec string that
/// `resolve_unclear_type_at` can later resolve against the declaring file's imports.
pub fn import_type_spec(ast: &Arena, node: NodeId, text: &[u16]) -> Option<String> {
    if ast.get(node).kind != 205 {
        return None;
    }
    let from = ast
        .get(node)
        .node_field("argument")
        .map(|a| {
            let lit = ast.get(a).node_field("literal").unwrap_or(a);
            ast.get(lit).str_field("text").unwrap_or("").to_string()
        })
        .unwrap_or_default();
    let qualifier = ast.get(node).node_field("qualifier").map(|q| get_text(ast, q, text)).unwrap_or_default();
    let mut s = format!("import('{}')", from);
    if !qualifier.is_empty() {
        s.push('.');
        s.push_str(&qualifier);
    }
    if ast.get(node).bool_field("isTypeOf") {
        s = format!("typeof {}", s);
    }
    Some(s)
}

pub fn ts_node2_type(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext, generic_index: Option<u32>) -> u32 {
    let n = arena.get(node);
    match n.kind {
        183 => build_type_from_type_reference(reg, arena, node, text, ctx),
        192 | 193 => build_type_from_union_or_intersection(reg, arena, node, text, ctx),
        201 => resolve_literal_type_node(reg, arena, node, text),
        167 => build_type_from_type_parameter(reg, arena, node, text, ctx, generic_index),
        189 => {
            let ids: Vec<u32> = n.nodes_field("elements").iter().map(|&e| ts_node2_type(reg, arena, e, text, ctx, None)).collect();
            reg.tuple_type_id(&ids, None)
        }
        188 => {
            let elem = n.node_field("elementType").unwrap();
            let base = ts_node2_type(reg, arena, elem, text, ctx, None);
            reg.array_type_id(base, 1, None)
        }
        196 => {
            let inner = n.node_field("type").unwrap();
            ts_node2_type(reg, arena, inner, text, ctx, None)
        }
        150 => {
            if ctx.object_as_unknown {
                reg.unknown_type_id()
            } else {
                reg.unclear_reference_type_id("object", None)
            }
        }
        187 => build_type_from_type_literal(reg, arena, node, text, ctx),
        184 => build_type_from_function_type(reg, arena, node, text, ctx),
        198 => build_type_from_type_operator(reg, arena, node, text, ctx),
        186 => build_type_from_type_query(reg, arena, node, text, ctx),
        202 => {
            let inner = n.node_field("type").unwrap();
            ts_node2_type(reg, arena, inner, text, ctx, None)
        }
        185 => build_type_from_pre_str(reg, "ConstructorType"),
        _ => build_type_from_pre_str(reg, syntax_kind_name(n.kind)),
    }
}
