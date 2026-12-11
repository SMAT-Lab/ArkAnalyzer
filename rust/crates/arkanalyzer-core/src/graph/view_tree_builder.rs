use crate::base::ir::{StmtKind, ValueData};
use crate::graph::view_tree::{ViewTree, ViewTreeNode, append_child, new_node};
use crate::model::ark_class::ArkClass;
use crate::scene::Scene;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

fn component_name(scene: &Scene, invoke: &crate::base::ir::InvokeExprData) -> Option<String> {
    let signature = invoke.signature.as_ref()?;
    let formal_name = if signature.declaring_class_sig_id > 0 {
        scene
            .registry
            .class_sig_canonicalizer
            .get(signature.declaring_class_sig_id as usize)
            .map(|class| class.class_name.clone())
    } else {
        None
    };
    let class_name = formal_name.filter(|name| !name.starts_with('%')).or_else(|| {
        signature
            .declaring_class_temp_sig_id
            .and_then(|temp_id| scene.registry.temp_class_sig_canonicalizer.get(temp_id as usize).map(|sig| sig.class_name.clone()))
    })?;
    if class_name.is_empty() || class_name.starts_with('%') {
        return None;
    }
    Some(class_name)
}

fn invoke_method_name(invoke: &crate::base::ir::InvokeExprData) -> Option<String> {
    invoke
        .method_name
        .clone()
        .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.clone()))
}

fn state_field_names(scene: &Scene, class: &ArkClass) -> HashSet<String> {
    class
        .get_fields(&scene.registry)
        .into_iter()
        .filter(|field| !field.get_decorators().is_empty() && (field.get_modifiers() & crate::model::ark_base_model::modifier_type::STATIC) == 0)
        .map(|field| field.get_name(&scene.registry))
        .collect()
}

fn value_name(scene: &Scene, value_id: u32) -> String {
    match scene.ir_arena.value(value_id) {
        ValueData::Local(local) => local.name.clone(),
        ValueData::GlobalRef { name, .. } => name.clone(),
        _ => String::new(),
    }
}

fn builder_method_name(scene: &Scene, class: &ArkClass, name: &str) -> Option<String> {
    let method = class.get_methods(&scene.registry, true).into_iter().find(|method| method.get_name(&scene.registry) == name)?;
    let has_builder = method
        .get_decorators()
        .iter()
        .any(|decorator| decorator.kind.contains("Builder") || decorator.content.contains("Builder"));
    has_builder.then(|| name.to_string())
}

struct Builder<'a> {
    scene: &'a Scene,
    class: &'a ArkClass,
    state_fields: HashSet<String>,
    visited_builders: HashSet<String>,
    node_of_local: HashMap<u32, Rc<std::cell::RefCell<ViewTreeNode>>>,
    field_of_temp: HashMap<u32, String>,
}

impl<'a> Builder<'a> {
    fn method(&self, name: &str) -> Option<crate::model::ark_method::ArkMethod> {
        self.class
            .get_methods(&self.scene.registry, true)
            .into_iter()
            .find(|method| method.get_name(&self.scene.registry) == name)
    }

    fn scan(&mut self, method_name: &str, parent: Option<Rc<std::cell::RefCell<ViewTreeNode>>>, tree: &mut ViewTree) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        if !self.visited_builders.insert(method_name.to_string()) {
            return None;
        }
        let method = self.method(method_name)?;
        let body = method.get_body()?;
        let cfg_id = body.get_cfg()?;
        let cfg = self.scene.cfgs.get(cfg_id as usize)?;
        let mut stack: Vec<Rc<std::cell::RefCell<ViewTreeNode>>> = Vec::new();
        let mut root: Option<Rc<std::cell::RefCell<ViewTreeNode>>> = None;
        let mut nested_builders: Vec<(Rc<std::cell::RefCell<ViewTreeNode>>, String)> = Vec::new();
        for block in &cfg.blocks {
            for &stmt_id in &block.stmts {
                match &self.scene.ir_arena.stmt(stmt_id).kind {
                    StmtKind::Assign { left, right } => {
                        if let ValueData::InstanceFieldRef { field, .. } = self.scene.ir_arena.value(*right) {
                            let field_name = if field.field_sig_id >= 0 {
                                self.scene
                                    .registry
                                    .field_sig_canonicalizer
                                    .get(field.field_sig_id as usize)
                                    .map(|signature| signature.field_name.clone())
                            } else {
                                field
                                    .temp_field_sig_id
                                    .and_then(|temp_id| self.scene.registry.temp_field_sig_canonicalizer.get(temp_id as usize).map(|signature| signature.field_name.clone()))
                            };
                            if let Some(field_name) = field_name {
                                self.field_of_temp.insert(*left, field_name);
                            }
                        }
                        let ValueData::StaticInvokeExpr { invoke } = self.scene.ir_arena.value(*right) else {
                            continue;
                        };
                        if invoke_method_name(invoke).as_deref() != Some("create") {
                            continue;
                        }
                        let Some(component) = component_name(self.scene, invoke) else {
                            continue;
                        };
                        let node = new_node(&component);
                        let current_parent = stack.last().cloned().or_else(|| parent.clone());
                        match current_parent {
                            Some(current) => append_child(&current, node.clone()),
                            None => {
                                tree.set_root(node.clone());
                                root = Some(node.clone());
                            }
                        }
                        let mut used_fields: Vec<String> = Vec::new();
                        for &arg in &invoke.args {
                            let mut uses: Vec<u32> = vec![arg];
                            self.scene.ir_arena.value_uses(arg, &mut uses);
                            for value_id in uses {
                                if let Some(field_name) = self.field_of_temp.get(&value_id) {
                                    if self.state_fields.contains(field_name) && !used_fields.contains(field_name) {
                                        used_fields.push(field_name.clone());
                                    }
                                }
                            }
                        }
                        for field_name in used_fields {
                            node.borrow_mut().state_value_names.push(field_name.clone());
                            let node_name = node.borrow().name.clone();
                            tree.add_state_value(&field_name, &node_name);
                        }
                        self.node_of_local.insert(*left, node.clone());
                        stack.push(node.clone());
                        for &arg in &invoke.args {
                            let name = value_name(self.scene, arg);
                            if name.starts_with('%') && name.contains("$build") {
                                nested_builders.push((node.clone(), name));
                            }
                        }
                    }
                    StmtKind::Invoke { invoke_expr } => match self.scene.ir_arena.value(*invoke_expr) {
                        ValueData::StaticInvokeExpr { invoke } => {
                            if invoke_method_name(invoke).as_deref() == Some("pop") {
                                stack.pop();
                            }
                        }
                        ValueData::InstanceInvokeExpr { base, invoke } => {
                            let name = invoke_method_name(invoke).unwrap_or_default();
                            let base_is_this = matches!(self.scene.ir_arena.value(*base), ValueData::Local(local) if local.name == "this");
                            if base_is_this && builder_method_name(self.scene, self.class, &name).is_some() {
                                let builder_node = new_node("Builder");
                                if let Some(current) = stack.last().cloned() {
                                    append_child(&current, builder_node.clone());
                                } else {
                                    tree.set_root(builder_node.clone());
                                }
                                nested_builders.push((builder_node, name));
                                continue;
                            }
                            if let ValueData::PtrInvokeExpr { invoke, .. } = self.scene.ir_arena.value(*invoke_expr) {
                                let param_name = invoke_method_name(invoke).unwrap_or_default();
                                let builder_node = new_node("Builder");
                                builder_node.borrow_mut().builder_param = Some(name.clone());
                                let _ = param_name;
                                if let Some(current) = stack.last().cloned() {
                                    append_child(&current, builder_node.clone());
                                } else {
                                    tree.set_root(builder_node.clone());
                                }
                                nested_builders.push((builder_node, String::new()));
                                continue;
                            }
                            if let Some(node) = self.node_of_local.get(base) {
                                node.borrow_mut().attributes.push((name, Vec::new()));
                            } else if let Some(current) = stack.last() {
                                current.borrow_mut().attributes.push((name, Vec::new()));
                            }
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
        for (node, builder_method) in nested_builders {
            self.scan(&builder_method, Some(node), tree);
        }
        self.visited_builders.remove(method_name);
        root
    }
}

pub fn build_view_tree(scene: &Scene, class: &ArkClass) -> ViewTree {
    let mut tree = ViewTree::new();
    let state_fields = state_field_names(scene, class);
    let mut builder = Builder {
        scene,
        class,
        state_fields,
        visited_builders: HashSet::new(),
        node_of_local: HashMap::new(),
        field_of_temp: HashMap::new(),
    };
    builder.scan("build", None, &mut tree);
    collect_state_values(scene, class, &mut tree);
    tree
}

pub fn build_view_tree_for_class(scene: &Scene, class: &ArkClass) -> ViewTree {
    build_view_tree(scene, class)
}

pub fn collect_state_values(scene: &Scene, class: &ArkClass, tree: &mut ViewTree) {
    let Some(root) = tree.get_root() else {
        return;
    };
    let root_name = root.borrow().name.clone();
    for field in class.get_fields(&scene.registry) {
        if field.get_modifiers() & crate::model::ark_base_model::modifier_type::STATIC != 0 {
            continue;
        }
        if !field.get_decorators().is_empty() {
            tree.add_state_value(&field.get_name(&scene.registry), &root_name);
        }
    }
}
