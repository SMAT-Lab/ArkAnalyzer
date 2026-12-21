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

use crate::graph::viewtree::{ViewTree, ViewTreeNode};
use std::collections::HashMap;
use std::rc::Rc;

const DOT_FILE_HEADER: &str = "digraph G {\n    graph [nodesep=0.1]\n    node [shape=box]\n    edge [arrowhead=vee]\n";

const MAX_LABEL_LEN: usize = 64;
const PRE_FIX_LEN: usize = 5;

fn escape_dot_label(content: &[String]) -> String {
    let label = content.join("|");
    if label.len() > MAX_LABEL_LEN {
        let head = &label[..PRE_FIX_LEN.min(label.len())];
        let tail_start = label.len().saturating_sub(MAX_LABEL_LEN - PRE_FIX_LEN);
        format!("{head}...{}", &label[tail_start..])
    } else {
        label
    }
}

struct Printer {
    out: String,
    map: HashMap<Key, String>,
    dup_count: usize,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Node(usize),
    Signature(String),
}

impl Printer {
    fn write_node(&mut self, node: &Rc<std::cell::RefCell<ViewTreeNode>>, parent: Option<usize>) -> bool {
        let key = Rc::as_ptr(node) as usize;
        let name = node.borrow().name.clone();
        let signature = node.borrow().signature_text.clone();
        let duplicate = self.map.contains_key(&Key::Node(key)) || signature.as_ref().map(|text| self.map.contains_key(&Key::Signature(text.clone()))).unwrap_or(false);
        let id = if duplicate {
            let id = format!("Node{}_{}", self.map.len(), self.dup_count);
            self.dup_count += 1;
            self.out.push_str(&format!("    {id} [label=\"{name}\" style=filled color=\"green\"]\n"));
            id
        } else {
            let id = format!("Node{}", self.map.len());
            self.out.push_str(&format!("    {id} [label=\"{name}\"]\n"));
            id
        };
        if let Some(parent_key) = parent {
            if let Some(parent_id) = self.map.get(&Key::Node(parent_key)) {
                self.out.push_str(&format!("    {parent_id} -> {id}\n"));
            }
        }
        self.write_state_values(node, &id);
        self.write_attributes(node, &id);
        self.write_signature(node, &id);
        let existing = self
            .map
            .get(&Key::Node(key))
            .cloned()
            .or_else(|| signature.as_ref().and_then(|text| self.map.get(&Key::Signature(text.clone())).cloned()));
        if let Some(existing) = existing {
            self.out.push_str(&format!("    {{rank=\"same\"; {id};{existing};}}\n"));
            self.out.push_str(&format!("    {id} -> {existing}[style=dotted]\n"));
            return true;
        }
        self.map.insert(Key::Node(key), id.clone());
        if let Some(signature) = &signature {
            self.map.entry(Key::Signature(signature.clone())).or_insert_with(|| id.clone());
        }
        false
    }

    fn write_state_values(&mut self, node: &Rc<std::cell::RefCell<ViewTreeNode>>, id: &str) {
        let values = node.borrow().state_value_names.clone();
        if values.is_empty() {
            return;
        }
        let state_values_id = format!("{id}val");
        self.out.push_str(&format!(
            "    {state_values_id} [shape=ellipse label=\"StateValues\n {}\" fontsize=10 height=.1 style=filled color=\".7 .3 1.0\" ]\n",
            escape_dot_label(&values)
        ));
        self.out.push_str(&format!("    {id} -> {state_values_id}\n"));
    }

    fn write_attributes(&mut self, node: &Rc<std::cell::RefCell<ViewTreeNode>>, id: &str) {
        let attributes: Vec<String> = node.borrow().attributes.iter().map(|(name, _)| name.clone()).filter(|name| name != "pop").collect();
        if attributes.is_empty() {
            return;
        }
        let attributes_id = format!("{id}attributes");
        self.out.push_str(&format!(
            "    {attributes_id} [shape=ellipse label=\"property|Event\n{}\" fontsize=10 height=.1 style=filled color=\".7 .3 1.0\" ]\n",
            escape_dot_label(&attributes)
        ));
        self.out.push_str(&format!("    {id} -> {attributes_id}\n"));
    }

    fn write_signature(&mut self, node: &Rc<std::cell::RefCell<ViewTreeNode>>, id: &str) {
        let signature = node.borrow().signature_text.clone();
        let Some(signature) = signature else {
            return;
        };
        let signature_id = format!("{id}signature");
        self.out.push_str(&format!(
            "    {signature_id} [shape=ellipse label=\"signature\n{}\" fontsize=10 height=.1 style=filled color=\".7 .3 1.0\" ]\n",
            escape_dot_label(&[signature])
        ));
        self.out.push_str(&format!("    {id} -> {signature_id}\n"));
    }
}

#[doc(alias = "dumpViewTreeToDot")]
pub fn dump_view_tree_to_dot(tree: &ViewTree) -> String {
    let Some(root) = tree.get_root() else {
        return String::new();
    };
    let mut printer = Printer {
        out: String::from(DOT_FILE_HEADER),
        map: HashMap::new(),
        dup_count: 0,
    };
    walk(&root, None, &mut printer);
    printer.out.push('}');
    printer.out
}

fn walk(node: &Rc<std::cell::RefCell<ViewTreeNode>>, parent: Option<usize>, printer: &mut Printer) {
    let key = Rc::as_ptr(node) as usize;
    if printer.write_node(node, parent) {
        return;
    }
    let children = node.borrow().children.clone();
    for child in children {
        walk(&child, Some(key), printer);
    }
}

#[doc(alias = "dumpViewTreeToJson")]
pub fn dump_view_tree_to_json(tree: &ViewTree) -> String {
    let mut object = serde_json::Map::new();
    object.insert("root".to_string(), tree.get_root().map(|root| node_to_json(&root)).unwrap_or(serde_json::Value::Null));
    let mut state_values = serde_json::Map::new();
    for (field, nodes) in tree.get_state_values() {
        let mut names: Vec<&String> = nodes.iter().collect();
        names.sort();
        state_values.insert(field.clone(), serde_json::Value::Array(names.into_iter().map(|name| serde_json::Value::String(name.clone())).collect()));
    }
    object.insert("stateValues".to_string(), serde_json::Value::Object(state_values));
    object.insert("containsBuilderParam".to_string(), serde_json::Value::Bool(tree.contains_builder_param()));
    serde_json::Value::Object(object).to_string()
}

fn node_to_json(node: &Rc<std::cell::RefCell<ViewTreeNode>>) -> serde_json::Value {
    let node = node.borrow();
    let mut object = serde_json::Map::new();
    object.insert("name".to_string(), serde_json::Value::String(node.name.clone()));
    object.insert("type".to_string(), serde_json::Value::String(node.node_type.as_str().to_string()));
    object.insert(
        "attributes".to_string(),
        serde_json::Value::Array(
            node.attributes
                .iter()
                .map(|(name, values)| {
                    let mut attribute = serde_json::Map::new();
                    attribute.insert("name".to_string(), serde_json::Value::String(name.clone()));
                    attribute.insert(
                        "values".to_string(),
                        serde_json::Value::Array(values.iter().map(|value| serde_json::Value::Number((*value).into())).collect()),
                    );
                    serde_json::Value::Object(attribute)
                })
                .collect(),
        ),
    );
    object.insert(
        "stateValues".to_string(),
        serde_json::Value::Array(node.state_value_names.iter().cloned().map(serde_json::Value::String).collect()),
    );
    if let Some(signature) = &node.signature_text {
        object.insert("signature".to_string(), serde_json::Value::String(signature.clone()));
    }
    if let Some(builder_param) = &node.builder_param {
        object.insert("builderParam".to_string(), serde_json::Value::String(builder_param.clone()));
    }
    object.insert("children".to_string(), serde_json::Value::Array(node.children.iter().map(node_to_json).collect()));
    serde_json::Value::Object(object)
}
