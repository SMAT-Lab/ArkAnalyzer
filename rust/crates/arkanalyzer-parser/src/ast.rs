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

use crate::for_each_child::child_fields;

pub type NodeId = usize;

#[derive(Clone, Debug)]
pub enum FieldValue {
    Node(Option<NodeId>),
    Nodes(Vec<NodeId>),
    Str(String),
    Num(f64),
    Int(i64),
    Bool(bool),
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: u16,
    pub pos: u32,
    pub end: u32,
    pub flags: u32,
    pub parent: Option<NodeId>,
    pub fields: Vec<(&'static str, FieldValue)>,
}

impl Node {
    pub fn new(kind: u16, pos: u32, end: u32) -> Node {
        Node {
            kind,
            pos,
            end,
            flags: 0,
            parent: None,
            fields: Vec::new(),
        }
    }

    pub fn field(&self, name: &str) -> Option<&FieldValue> {
        self.fields.iter().find(|(n, _)| *n == name).map(|(_, v)| v)
    }

    pub fn set_field(&mut self, name: &'static str, value: FieldValue) {
        if let Some(slot) = self.fields.iter_mut().find(|(n, _)| *n == name) {
            slot.1 = value;
        } else {
            self.fields.push((name, value));
        }
    }

    pub fn node_field(&self, name: &str) -> Option<NodeId> {
        match self.field(name) {
            Some(FieldValue::Node(id)) => *id,
            _ => None,
        }
    }

    pub fn nodes_field(&self, name: &str) -> Vec<NodeId> {
        match self.field(name) {
            Some(FieldValue::Nodes(ids)) => ids.clone(),
            _ => Vec::new(),
        }
    }

    pub fn str_field(&self, name: &str) -> Option<&str> {
        match self.field(name) {
            Some(FieldValue::Str(s)) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn bool_field(&self, name: &str) -> bool {
        matches!(self.field(name), Some(FieldValue::Bool(true)))
    }

    pub fn int_field(&self, name: &str) -> Option<i64> {
        match self.field(name) {
            Some(FieldValue::Int(i)) => Some(*i),
            _ => None,
        }
    }
}

pub struct Arena {
    pub nodes: Vec<Node>,
}

impl Arena {
    pub fn new() -> Arena {
        Arena { nodes: Vec::new() }
    }

    pub fn alloc(&mut self, kind: u16, pos: u32, end: u32) -> NodeId {
        let id = self.nodes.len();
        self.nodes.push(Node::new(kind, pos, end));
        id
    }

    pub fn get(&self, id: NodeId) -> &Node {
        &self.nodes[id]
    }

    pub fn get_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id]
    }

    pub fn set_parent(&mut self, child: NodeId, parent: NodeId) {
        self.nodes[child].parent = Some(parent);
    }

    pub fn children(&self, id: NodeId) -> Vec<NodeId> {
        let mut result = Vec::new();
        self.for_each_child(id, |child| result.push(child));
        result
    }

    pub fn for_each_child<F: FnMut(NodeId)>(&self, id: NodeId, mut f: F) {
        let node = &self.nodes[id];
        if node.kind <= 164 {
            return;
        }
        let Some(fields) = child_fields(node.kind) else {
            return;
        };
        for (name, is_array) in fields {
            match node.field(name) {
                Some(FieldValue::Node(Some(child))) => f(*child),
                Some(FieldValue::Nodes(ids)) if *is_array => ids.iter().for_each(|child| f(*child)),
                Some(FieldValue::Node(None)) => {}
                _ => {}
            }
        }
    }

    pub fn fixup_parent_references(&mut self, root: NodeId) {
        let mut stack = vec![root];
        let mut children = Vec::new();
        while let Some(parent) = stack.pop() {
            children.clear();
            self.for_each_child(parent, |child| children.push(child));
            for &child in &children {
                self.nodes[child].parent = Some(parent);
                stack.push(child);
            }
        }
    }
}

impl Default for Arena {
    fn default() -> Self {
        Arena::new()
    }
}
