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

mod builder;
mod components;
mod lookup;
mod state;

use std::collections::HashMap;
use std::collections::HashSet;
use std::rc::Rc;

pub use builder::{build_view_tree, build_view_tree_for_class, build_view_tree_for_method};
pub use components::{ATOMIC_COMPONENTS, DEFAULT_COMPONENTS, is_atomic_component, is_container_component, is_system_component};

pub const COMPONENT_CUSTOMVIEW: &str = "View";

pub const COMPONENT_IF: &str = "If";

pub const COMPONENT_IF_BRANCH: &str = "IfBranch";

pub const COMPONENT_REPEAT: &str = "Repeat";

pub const COMPONENT_BUILDER: &str = "Builder";

pub const COMPONENT_BUILDER_PARAM: &str = "BuilderParam";

pub const COMPONENT_BEHAVIOR: &str = "Behavior";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewTreeNodeType {
    #[default]
    SystemComponent,
    CustomComponent,
    Builder,
    BuilderParam,
}

impl ViewTreeNodeType {
    pub fn as_str(&self) -> &'static str {
        match self {
            ViewTreeNodeType::SystemComponent => "SystemComponent",
            ViewTreeNodeType::CustomComponent => "CustomComponent",
            ViewTreeNodeType::Builder => "Builder",
            ViewTreeNodeType::BuilderParam => "BuilderParam",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransferValue {
    Field(String),
    Builder(String),
}

#[derive(Clone, Debug, Default)]
pub struct ViewTreeNode {
    pub name: String,
    pub attributes: Vec<(String, Vec<u32>)>,
    pub state_value_names: Vec<String>,
    pub children: Vec<Rc<std::cell::RefCell<ViewTreeNode>>>,
    pub signature_text: Option<String>,
    pub builder_param: Option<String>,
    pub parent: Option<Rc<std::cell::RefCell<ViewTreeNode>>>,
    pub node_type: ViewTreeNodeType,
    pub builder: Option<String>,
    pub transfer: Vec<(String, TransferValue)>,
}

impl ViewTreeNode {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            ..Self::default()
        }
    }

    pub fn new_with_type(name: &str, node_type: ViewTreeNodeType) -> Self {
        Self {
            name: name.to_string(),
            node_type,
            ..Self::default()
        }
    }

    #[doc(alias = "isBuilder")]
    pub fn is_builder(&self) -> bool {
        self.node_type == ViewTreeNodeType::Builder
    }

    #[doc(alias = "isBuilderParam")]
    pub fn is_builder_param(&self) -> bool {
        self.node_type == ViewTreeNodeType::BuilderParam
    }

    #[doc(alias = "isCustomComponent")]
    pub fn is_custom_component(&self) -> bool {
        self.node_type == ViewTreeNodeType::CustomComponent
    }

    pub fn add_attribute(&mut self, name: &str, values: Vec<u32>) {
        match self.attributes.iter_mut().find(|(key, _)| key == name) {
            Some(entry) => entry.1 = values,
            None => self.attributes.push((name.to_string(), values)),
        }
    }

    pub fn add_state_value_name(&mut self, name: &str) {
        if !self.state_value_names.iter().any(|existing| existing == name) {
            self.state_value_names.push(name.to_string());
        }
    }

    pub fn walk<F: FnMut(&ViewTreeNode)>(node: &Rc<std::cell::RefCell<ViewTreeNode>>, visit: &mut F) {
        visit(&node.borrow());
        let children = node.borrow().children.clone();
        for child in children {
            Self::walk(&child, visit);
        }
    }

    #[doc(alias = "hasBuilderParam")]
    pub fn has_builder_param(&self) -> bool {
        if self.is_builder_param() {
            return true;
        }
        self.children.iter().any(|child| child.borrow().has_builder_param())
    }
}

#[derive(Clone, Debug)]
pub struct ViewTree {
    root: Option<Rc<std::cell::RefCell<ViewTreeNode>>>,
    state_values: HashMap<String, HashSet<String>>,
    contains_builder_param: bool,
}

impl Default for ViewTree {
    fn default() -> Self {
        Self::new()
    }
}

impl ViewTree {
    pub fn new() -> Self {
        Self {
            root: None,
            state_values: HashMap::new(),
            contains_builder_param: false,
        }
    }

    #[doc(alias = "setRoot")]
    pub fn set_root(&mut self, root: Rc<std::cell::RefCell<ViewTreeNode>>) {
        self.root = Some(root);
    }

    #[doc(alias = "getRoot")]
    pub fn get_root(&self) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        self.root.clone()
    }

    #[doc(alias = "getStateValues")]
    pub fn get_state_values(&self) -> &HashMap<String, HashSet<String>> {
        &self.state_values
    }

    pub fn contains_builder_param(&self) -> bool {
        self.contains_builder_param
    }

    #[doc(alias = "setContainsBuilderParam")]
    pub fn set_contains_builder_param(&mut self, value: bool) {
        self.contains_builder_param = value;
    }

    pub fn add_state_value(&mut self, field: &str, node: &str) {
        self.state_values.entry(field.to_string()).or_default().insert(node.to_string());
    }

    pub fn merge_state_values(&mut self, other: &HashMap<String, HashSet<String>>) {
        for (field, nodes) in other {
            self.state_values.entry(field.clone()).or_default().extend(nodes.iter().cloned());
        }
    }
}

pub fn new_node(name: &str) -> Rc<std::cell::RefCell<ViewTreeNode>> {
    Rc::new(std::cell::RefCell::new(ViewTreeNode::new(name)))
}

pub fn new_typed_node(name: &str, node_type: ViewTreeNodeType) -> Rc<std::cell::RefCell<ViewTreeNode>> {
    Rc::new(std::cell::RefCell::new(ViewTreeNode::new_with_type(name, node_type)))
}

pub fn append_child(parent: &Rc<std::cell::RefCell<ViewTreeNode>>, child: Rc<std::cell::RefCell<ViewTreeNode>>) {
    child.borrow_mut().parent = Some(parent.clone());
    parent.borrow_mut().children.push(child);
}

pub fn clone_subtree(source: &Rc<std::cell::RefCell<ViewTreeNode>>, parent: Option<&Rc<std::cell::RefCell<ViewTreeNode>>>) -> Rc<std::cell::RefCell<ViewTreeNode>> {
    let (name, attributes, state_value_names, node_type, signature_text, builder_param, builder, transfer, children) = {
        let node = source.borrow();
        (
            node.name.clone(),
            node.attributes.clone(),
            node.state_value_names.clone(),
            node.node_type,
            node.signature_text.clone(),
            node.builder_param.clone(),
            node.builder.clone(),
            node.transfer.clone(),
            node.children.clone(),
        )
    };
    let clone = Rc::new(std::cell::RefCell::new(ViewTreeNode {
        name,
        attributes,
        state_value_names,
        children: Vec::new(),
        signature_text,
        builder_param,
        parent: parent.cloned(),
        node_type,
        builder,
        transfer,
    }));
    for child in children {
        let child_clone = clone_subtree(&child, Some(&clone));
        clone.borrow_mut().children.push(child_clone);
    }
    clone
}

pub fn walk_node<F: FnMut(&ViewTreeNode, usize)>(node: &Rc<std::cell::RefCell<ViewTreeNode>>, depth: usize, visit: &mut F) {
    visit(&node.borrow(), depth);
    let children = node.borrow().children.clone();
    for child in children {
        walk_node(&child, depth + 1, visit);
    }
}
