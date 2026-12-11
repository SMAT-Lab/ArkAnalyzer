use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[derive(Clone, Debug, Default)]
pub struct ViewTreeNode {
    pub name: String,
    pub attributes: Vec<(String, Vec<u32>)>,
    pub state_value_names: Vec<String>,
    pub children: Vec<Rc<std::cell::RefCell<ViewTreeNode>>>,
    pub signature_text: Option<String>,
    pub builder_param: Option<String>,
    pub parent: Option<Rc<std::cell::RefCell<ViewTreeNode>>>,
}

impl ViewTreeNode {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            ..Self::default()
        }
    }

    pub fn is_builder(&self) -> bool {
        self.signature_text.as_deref().map(|text| text.contains("#Builder")).unwrap_or(false) && self.name.ends_with("Builder")
    }

    pub fn is_custom_component(&self) -> bool {
        self.signature_text.as_deref().map(|text| text.starts_with('@')).unwrap_or(false)
    }
}

#[derive(Clone, Debug)]
pub struct ViewTree {
    root: Option<Rc<std::cell::RefCell<ViewTreeNode>>>,
    state_values: HashMap<String, HashSet<String>>,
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
        }
    }

    pub fn set_root(&mut self, root: Rc<std::cell::RefCell<ViewTreeNode>>) {
        self.root = Some(root);
    }

    pub fn get_root(&self) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        self.root.clone()
    }

    pub fn get_state_values(&self) -> &HashMap<String, HashSet<String>> {
        &self.state_values
    }

    pub fn add_state_value(&mut self, field: &str, node: &str) {
        self.state_values.entry(field.to_string()).or_default().insert(node.to_string());
    }
}

pub fn new_node(name: &str) -> Rc<std::cell::RefCell<ViewTreeNode>> {
    Rc::new(std::cell::RefCell::new(ViewTreeNode::new(name)))
}

pub fn append_child(parent: &Rc<std::cell::RefCell<ViewTreeNode>>, child: Rc<std::cell::RefCell<ViewTreeNode>>) {
    child.borrow_mut().parent = Some(parent.clone());
    parent.borrow_mut().children.push(child);
}

pub fn walk_node<F: FnMut(&ViewTreeNode, usize)>(node: &Rc<std::cell::RefCell<ViewTreeNode>>, depth: usize, visit: &mut F) {
    visit(&node.borrow(), depth);
    let children = node.borrow().children.clone();
    for child in children {
        walk_node(&child, depth + 1, visit);
    }
}
