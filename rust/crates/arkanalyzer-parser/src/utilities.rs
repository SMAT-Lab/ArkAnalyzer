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

use crate::ast::{Arena, NodeId};
use crate::text::{skip_trivia, substring};

pub fn is_modifier_kind(kind: u16) -> bool {
    matches!(kind, 127 | 128 | 133 | 86 | 137 | 89 | 94 | 102 | 124 | 122 | 123 | 147 | 125 | 146 | 163)
}

pub fn can_have_modifiers(kind: u16) -> bool {
    matches!(
        kind,
        167 | 168 | 170 | 171 | 173 | 174 | 176 | 177 | 178 | 181 | 185 | 218 | 219 | 232 | 265 | 266 | 244 | 263 | 264 | 267 | 268 | 269 | 270 | 274 | 275 | 280 | 281
    )
}

pub fn is_decorator_kind(kind: u16) -> bool {
    kind == 169
}

pub fn get_decorators(arena: &Arena, node: NodeId) -> Vec<NodeId> {
    arena.get(node).nodes_field("modifiers").into_iter().filter(|&m| is_decorator_kind(arena.get(m).kind)).collect()
}

pub fn get_modifiers(arena: &Arena, node: NodeId) -> Vec<NodeId> {
    arena.get(node).nodes_field("modifiers").into_iter().filter(|&m| is_modifier_kind(arena.get(m).kind)).collect()
}

pub fn get_all_decorators(arena: &Arena, node: NodeId) -> Vec<NodeId> {
    let mut all = get_decorators(arena, node);
    all.extend(arena.get(node).nodes_field("illegalDecorators"));
    all
}

pub fn get_start(arena: &Arena, node: NodeId, text: &[u16]) -> usize {
    skip_trivia(text, arena.get(node).pos as usize, false, false, false)
}

pub fn get_text(arena: &Arena, node: NodeId, text: &[u16]) -> String {
    let start = get_start(arena, node, text);
    substring(text, start, arena.get(node).end as usize)
}

pub fn is_identifier_kind(kind: u16) -> bool {
    kind == 79
}

pub fn is_call_expression_kind(kind: u16) -> bool {
    kind == 213
}

pub fn is_arrow_function_kind(kind: u16) -> bool {
    kind == 219
}

pub fn is_property_access_expression_kind(kind: u16) -> bool {
    kind == 211
}

pub fn is_string_literal_kind(kind: u16) -> bool {
    kind == 10
}

pub fn is_qualified_name_kind(kind: u16) -> bool {
    kind == 165
}
