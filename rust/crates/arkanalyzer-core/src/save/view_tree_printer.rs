use crate::graph::view_tree::{ViewTree, ViewTreeNode};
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
    map: HashMap<usize, String>,
    dup_count: usize,
}

impl Printer {
    fn write_node(&mut self, node: &Rc<std::cell::RefCell<ViewTreeNode>>, parent: Option<usize>) -> bool {
        let key = Rc::as_ptr(node) as usize;
        let name = node.borrow().name.clone();
        let duplicate = self.map.contains_key(&key);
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
            if let Some(parent_id) = self.map.get(&parent_key) {
                self.out.push_str(&format!("    {parent_id} -> {id}\n"));
            }
        }
        let state_values = node.borrow().state_value_names.clone();
        if !state_values.is_empty() {
            let state_id = format!("{id}val");
            self.out.push_str(&format!(
                "    {state_id} [shape=ellipse label=\"StateValues\\n {}\" fontsize=10 height=.1 style=filled color=\".7 .3 1.0\" ]\n",
                escape_dot_label(&state_values)
            ));
            self.out.push_str(&format!("    {id} -> {state_id}\n"));
        }
        let attributes: Vec<String> = node.borrow().attributes.iter().map(|(name, _)| name.clone()).collect();
        if !attributes.is_empty() {
            let attributes_id = format!("{id}attributes");
            self.out.push_str(&format!(
                "    {attributes_id} [shape=ellipse label=\"property|Event\\n{}\" fontsize=10 height=.1 style=filled color=\".7 .3 1.0\" ]\n",
                escape_dot_label(&attributes)
            ));
            self.out.push_str(&format!("    {id} -> {attributes_id}\n"));
        }
        if let Some(signature) = node.borrow().signature_text.clone() {
            let signature_id = format!("{id}signature");
            self.out.push_str(&format!(
                "    {signature_id} [shape=ellipse label=\"signature\\n{}\" fontsize=10 height=.1 style=filled color=\".7 .3 1.0\" ]\n",
                escape_dot_label(&[signature])
            ));
            self.out.push_str(&format!("    {id} -> {signature_id}\n"));
        }
        if duplicate {
            if let Some(original) = self.map.get(&key) {
                let original = original.clone();
                self.out.push_str(&format!("    {{rank=\"same\"; {id};{original};}}\n"));
                self.out.push_str(&format!("    {id} -> {original}[style=dotted]\n"));
            }
            return true;
        }
        self.map.insert(key, id);
        false
    }
}

pub fn dump_view_tree_to_dot(tree: &ViewTree) -> String {
    let Some(root) = tree.get_root() else {
        return String::new();
    };
    let mut printer = Printer {
        out: String::from(DOT_FILE_HEADER),
        map: HashMap::new(),
        dup_count: 0,
    };
    let mut stack: Vec<(Rc<std::cell::RefCell<ViewTreeNode>>, Option<usize>)> = vec![(root, None)];
    while let Some((node, parent)) = stack.pop() {
        let skip_children = printer.write_node(&node, parent);
        if skip_children {
            continue;
        }
        let key = Rc::as_ptr(&node) as usize;
        let children = node.borrow().children.clone();
        for child in children.into_iter().rev() {
            stack.push((child, Some(key)));
        }
    }
    printer.out.push('}');
    printer.out
}
