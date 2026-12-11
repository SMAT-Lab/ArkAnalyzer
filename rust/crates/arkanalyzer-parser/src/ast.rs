use crate::for_each_child::FOR_EACH_CHILD;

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
        let node = &self.nodes[id];
        let mut result = Vec::new();
        if node.kind <= 164 {
            return result;
        }
        if let Some((_, fields)) = FOR_EACH_CHILD.iter().find(|(k, _)| *k == node.kind) {
            for (name, is_array) in *fields {
                match node.field(name) {
                    Some(FieldValue::Node(Some(child))) => result.push(*child),
                    Some(FieldValue::Nodes(ids)) if *is_array => result.extend(ids.iter().copied()),
                    Some(FieldValue::Node(None)) => {}
                    _ => {}
                }
            }
        }
        result
    }

    pub fn for_each_child<F: FnMut(NodeId)>(&self, id: NodeId, mut f: F) {
        for child in self.children(id) {
            f(child);
        }
    }

    pub fn fixup_parent_references(&mut self, root: NodeId) {
        let children = self.children(root);
        for child in children {
            self.set_parent(child, root);
            self.fixup_parent_references(child);
        }
    }
}

impl Default for Arena {
    fn default() -> Self {
        Arena::new()
    }
}
