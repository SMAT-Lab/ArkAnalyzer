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

use crate::ast::{Arena, FieldValue, NodeId};

pub fn create_node(arena: &mut Arena, kind: u16, pos: u32, end: u32) -> NodeId {
    arena.alloc(kind, pos, end)
}

pub fn create_token(arena: &mut Arena, kind: u16, pos: u32, end: u32) -> NodeId {
    arena.alloc(kind, pos, end)
}

pub fn create_identifier(arena: &mut Arena, text: &str, pos: u32, end: u32) -> NodeId {
    let id = arena.alloc(79, pos, end);
    arena.get_mut(id).set_field("escapedText", FieldValue::Str(text.to_string()));
    id
}

pub fn create_private_identifier(arena: &mut Arena, text: &str, pos: u32, end: u32) -> NodeId {
    let id = arena.alloc(80, pos, end);
    arena.get_mut(id).set_field("escapedText", FieldValue::Str(text.to_string()));
    id
}

pub fn create_numeric_literal(arena: &mut Arena, value: &str, pos: u32, end: u32) -> NodeId {
    let id = arena.alloc(8, pos, end);
    arena.get_mut(id).set_field("text", FieldValue::Str(value.to_string()));
    id
}

pub fn create_string_literal(arena: &mut Arena, value: &str, pos: u32, end: u32) -> NodeId {
    let id = arena.alloc(10, pos, end);
    arena.get_mut(id).set_field("text", FieldValue::Str(value.to_string()));
    id
}

pub fn create_node_array(arena: &mut Arena, elements: Vec<NodeId>, pos: u32, end: u32) -> NodeId {
    let id = arena.alloc(313, pos, end);
    arena.get_mut(id).set_field("elements", FieldValue::Nodes(elements));
    id
}

pub fn finish_node(arena: &mut Arena, id: NodeId, pos: u32, end: u32) -> NodeId {
    let n = arena.get_mut(id);
    n.pos = pos;
    n.end = end;
    id
}

pub fn set_node_field(arena: &mut Arena, id: NodeId, name: &'static str, value: FieldValue) {
    arena.get_mut(id).set_field(name, value);
}

pub fn node_field(arena: &mut Arena, id: NodeId, name: &'static str, child: Option<NodeId>) {
    arena.get_mut(id).set_field(name, FieldValue::Node(child));
}

pub fn nodes_field(arena: &mut Arena, id: NodeId, name: &'static str, children: Vec<NodeId>) {
    arena.get_mut(id).set_field(name, FieldValue::Nodes(children));
}
