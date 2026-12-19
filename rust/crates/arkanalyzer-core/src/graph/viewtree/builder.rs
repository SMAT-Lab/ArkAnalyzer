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

use super::lookup::BEHAVIOR_KEYS;
use super::lookup::BRANCH_FUNCTION;
use super::lookup::CREATE_FUNCTION;
use super::lookup::FOR_EACH;
use super::lookup::LAZY_FOR_EACH;
use super::lookup::POP_FUNCTION;
use super::lookup::class_name_of;
use super::lookup::class_of_type;
use super::lookup::field_name_of;
use super::lookup::find_method_by_name;
use super::lookup::find_method_of_invoke;
use super::lookup::find_method_of_type;
use super::lookup::has_decorator;
use super::lookup::has_method_decorator;
use super::lookup::has_state_decorator;
use super::lookup::is_container;
use super::lookup::method_key;
use super::lookup::method_name_of;
use super::lookup::method_namespace;
use super::lookup::signature_text_of_class;
use super::lookup::signature_text_of_method;
use super::lookup::value_name;
use super::lookup::value_type_id;
use super::state::BuildContext;
use super::state::BuiltTree;
use super::state::ObjValue;
use super::state::TreeKey;
use crate::base::ir::InvokeExprData;
use crate::base::ir::StmtId;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::r#type::TypeData;
use crate::graph::viewtree::COMPONENT_BEHAVIOR;
use crate::graph::viewtree::COMPONENT_BUILDER;
use crate::graph::viewtree::COMPONENT_BUILDER_PARAM;
use crate::graph::viewtree::COMPONENT_CUSTOMVIEW;
use crate::graph::viewtree::COMPONENT_IF;
use crate::graph::viewtree::COMPONENT_IF_BRANCH;
use crate::graph::viewtree::COMPONENT_REPEAT;
use crate::graph::viewtree::TransferValue;
use crate::graph::viewtree::ViewTree;
use crate::graph::viewtree::ViewTreeNode;
use crate::graph::viewtree::ViewTreeNodeType;
use crate::graph::viewtree::clone_subtree;
use crate::graph::viewtree::new_typed_node;
use crate::model::ark_class::ArkClass;
use crate::model::ark_field::ArkField;
use crate::model::ark_method::ArkMethod;
use crate::scene::Scene;
use std::collections::HashMap;
use std::collections::HashSet;
use std::rc::Rc;

pub(super) struct TreeBuilder<'a, 's> {
    pub(super) ctx: &'a mut BuildContext<'s>,
    pub(super) render_class: ArkClass,
    pub(super) current_method_key: String,
    pub(super) stack: Vec<Rc<std::cell::RefCell<ViewTreeNode>>>,
    pub(super) root: Option<Rc<std::cell::RefCell<ViewTreeNode>>>,
    pub(super) state_values: HashMap<String, HashSet<String>>,
    pub(super) contains_builder_param: bool,
}

impl<'a, 's> TreeBuilder<'a, 's> {
    pub(super) fn new(ctx: &'a mut BuildContext<'s>, render_class: ArkClass, current_method_key: String) -> Self {
        Self {
            ctx,
            render_class,
            current_method_key,
            stack: Vec::new(),
            root: None,
            state_values: HashMap::new(),
            contains_builder_param: false,
        }
    }

    pub(super) fn push(&mut self, node: Rc<std::cell::RefCell<ViewTreeNode>>) {
        let parent = self.parent();
        node.borrow_mut().parent = parent.clone();
        self.stack.push(node.clone());
        match parent {
            None => self.root = Some(node),
            Some(parent) => parent.borrow_mut().children.push(node),
        }
    }

    pub(super) fn pop(&mut self) {
        self.stack.pop();
    }

    fn top(&self) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        self.stack.last().cloned()
    }

    pub(super) fn parent(&mut self) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        if self.stack.is_empty() {
            return None;
        }
        let top_name = self.stack.last().map(|node| node.borrow().name.clone()).unwrap_or_default();
        if !is_container(&top_name) {
            self.stack.pop();
        }
        self.stack.last().cloned()
    }

    fn pop_atomic_component(&mut self, name: &str) {
        let Some(top) = self.stack.last() else {
            return;
        };
        let top_name = top.borrow().name.clone();
        if top_name != name && !is_container(&top_name) {
            self.stack.pop();
        }
    }

    fn pop_component_expect(&mut self, name: &str) {
        while let Some(top) = self.stack.last() {
            if top.borrow().name == name {
                break;
            }
            self.stack.pop();
        }
    }

    fn add_state_value(&mut self, field: &str, node: &Rc<std::cell::RefCell<ViewTreeNode>>) {
        node.borrow_mut().add_state_value_name(field);
        let node_name = node.borrow().name.clone();
        self.state_values.entry(field.to_string()).or_default().insert(node_name);
    }

    fn parse_state_values(&mut self, node: &Rc<std::cell::RefCell<ViewTreeNode>>, stmt: StmtId) {
        let class = self.render_class.clone();
        let method_key = self.current_method_key.clone();
        let fields = self.ctx.stmt_state_values(&class, &method_key, stmt, false);
        for field in fields {
            self.add_state_value(&field, node);
        }
    }

    pub(super) fn build_cfg(&mut self, cfg_id: u32) {
        let Some(cfg) = self.ctx.scene.cfgs.get(cfg_id as usize) else {
            return;
        };
        let previous_method_key = self.current_method_key.clone();
        if let Some(owner) = self.ctx.cfg_owner.get(&cfg_id) {
            self.current_method_key = owner.clone();
        }
        let blocks: Vec<Vec<StmtId>> = cfg.blocks.iter().map(|block| block.stmts.to_vec()).collect();
        let mut local2node: HashMap<ValueId, Rc<std::cell::RefCell<ViewTreeNode>>> = HashMap::new();
        for stmts in blocks {
            for stmt in stmts {
                self.parse_stmt(&mut local2node, stmt);
            }
        }
        self.current_method_key = previous_method_key;
    }

    fn parse_stmt(&mut self, local2node: &mut HashMap<ValueId, Rc<std::cell::RefCell<ViewTreeNode>>>, stmt: StmtId) {
        match self.ctx.scene.ir_arena.stmt(stmt).kind.clone() {
            StmtKind::Assign { left, right } => self.parse_assign(local2node, stmt, left, right),
            StmtKind::Invoke { invoke_expr } => self.parse_invoke_stmt(local2node, stmt, invoke_expr),
            _ => {}
        }
    }

    fn parse_assign(&mut self, local2node: &mut HashMap<ValueId, Rc<std::cell::RefCell<ViewTreeNode>>>, stmt: StmtId, left: ValueId, right: ValueId) {
        if !matches!(self.ctx.scene.ir_arena.value(left), ValueData::Local(_)) {
            return;
        }
        let component = match self.ctx.scene.ir_arena.value(right).clone() {
            ValueData::StaticInvokeExpr { invoke } => self.parse_static_invoke(local2node, stmt, &invoke, false),
            ValueData::InstanceInvokeExpr { base, invoke } => self.parse_instance_invoke(local2node, stmt, base, &invoke, false),
            ValueData::PtrInvokeExpr { ptr, invoke } => self.parse_ptr_invoke(local2node, stmt, ptr, &invoke, false),
            _ => None,
        };
        if let Some(component) = component {
            local2node.insert(left, component);
        }
    }

    fn parse_invoke_stmt(&mut self, local2node: &mut HashMap<ValueId, Rc<std::cell::RefCell<ViewTreeNode>>>, stmt: StmtId, invoke_expr: ValueId) {
        match self.ctx.scene.ir_arena.value(invoke_expr).clone() {
            ValueData::StaticInvokeExpr { invoke } => {
                self.parse_static_invoke(local2node, stmt, &invoke, true);
            }
            ValueData::InstanceInvokeExpr { base, invoke } => {
                self.parse_instance_invoke(local2node, stmt, base, &invoke, true);
            }
            ValueData::PtrInvokeExpr { ptr, invoke } => {
                self.parse_ptr_invoke(local2node, stmt, ptr, &invoke, true);
            }
            _ => {}
        }
    }

    fn parse_static_invoke(
        &mut self,
        local2node: &mut HashMap<ValueId, Rc<std::cell::RefCell<ViewTreeNode>>>,
        stmt: StmtId,
        invoke: &InvokeExprData,
        should_push: bool,
    ) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        if let Some(method) = find_method_of_invoke(self.ctx.scene, invoke) {
            if has_method_decorator(&method, COMPONENT_BUILDER) {
                let node = self.add_builder_node(&method, should_push);
                self.parse_state_values(&node, stmt);
                return Some(node);
            }
        }
        let name = class_name_of(self.ctx.scene, invoke)?;
        let method_name = method_name_of(invoke)?;
        if method_name == CREATE_FUNCTION || method_name == BRANCH_FUNCTION {
            return self.component_create_parse(local2node, &name, &method_name, stmt, invoke);
        }
        let current = self.top()?;
        if current.borrow().name == name {
            self.add_stmt_to_node(&current, local2node, stmt);
            if method_name == POP_FUNCTION {
                self.pop();
            }
            return Some(current);
        }
        if name == COMPONENT_IF && method_name == POP_FUNCTION {
            self.pop_component_expect(COMPONENT_IF);
            self.pop();
        }
        None
    }

    fn component_create_parse(
        &mut self,
        local2node: &mut HashMap<ValueId, Rc<std::cell::RefCell<ViewTreeNode>>>,
        name: &str,
        method_name: &str,
        stmt: StmtId,
        invoke: &InvokeExprData,
    ) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        let node = match (name, method_name) {
            (FOR_EACH, CREATE_FUNCTION) | (LAZY_FOR_EACH, CREATE_FUNCTION) => self.for_each_creation(stmt, invoke),
            (COMPONENT_REPEAT, CREATE_FUNCTION) => self.repeat_creation(stmt, invoke),
            (COMPONENT_CUSTOMVIEW, CREATE_FUNCTION) => self.view_component_creation(stmt, invoke),
            (COMPONENT_IF, BRANCH_FUNCTION) => {
                self.pop_component_expect(COMPONENT_IF);
                Some(self.add_system_component_node(COMPONENT_IF_BRANCH))
            }
            ("WaterFlow", CREATE_FUNCTION) => self.water_flow_creation(invoke),
            _ => {
                self.pop_atomic_component(name);
                Some(self.add_system_component_node(name))
            }
        };
        if let Some(node) = &node {
            self.add_stmt_to_node(node, local2node, stmt);
        }
        node
    }

    fn add_system_component_node(&mut self, name: &str) -> Rc<std::cell::RefCell<ViewTreeNode>> {
        let node = new_typed_node(name, ViewTreeNodeType::SystemComponent);
        self.push(node.clone());
        node
    }

    fn for_each_creation(&mut self, stmt: StmtId, invoke: &InvokeExprData) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        let node = self.add_system_component_node(if class_name_of(self.ctx.scene, invoke).as_deref() == Some(FOR_EACH) {
            FOR_EACH
        } else {
            LAZY_FOR_EACH
        });
        if let Some(values) = self.ctx.scene.ir_arena.invoke_args_of(invoke).first().copied() {
            let method_key = self.current_method_key.clone();
            if let Some(declaring_stmt) = self.ctx.declaring_stmt_of(&method_key, values, Some(stmt)) {
                let class = self.render_class.clone();
                self.add_state_values(&class, &method_key, declaring_stmt, &node);
            }
        }
        if let Some(builder) = self.ctx.scene.ir_arena.invoke_args_of(invoke).get(1).copied() {
            self.build_builder_cfg(builder);
        }
        Some(node)
    }

    fn add_state_values(&mut self, class: &ArkClass, method_key: &str, declaring_stmt: StmtId, node: &Rc<std::cell::RefCell<ViewTreeNode>>) {
        let fields = self.ctx.stmt_state_values(class, method_key, declaring_stmt, false);
        for field in fields {
            self.add_state_value(&field, node);
        }
    }

    fn build_method_cfg(&mut self, method: &ArkMethod) {
        if let Some(cfg) = method.get_body().and_then(|body| body.get_cfg()) {
            self.build_cfg(cfg);
        }
    }

    fn build_cfg_for_typed_value(&mut self, value: ValueId) {
        let Some(method) = value_type_id(self.ctx.scene, value).and_then(|type_id| find_method_of_type(self.ctx.scene, type_id)) else {
            return;
        };
        self.build_method_cfg(&method);
    }

    fn build_builder_cfg(&mut self, builder: ValueId) {
        if let Some(method) = value_type_id(self.ctx.scene, builder).and_then(|type_id| find_method_of_type(self.ctx.scene, type_id)) {
            self.build_method_cfg(&method);
            return;
        }
        let name = value_name(self.ctx.scene, builder);
        let mut fallback: Option<ArkMethod> = None;
        for method in self.ctx.scene.get_methods() {
            if method.get_name(&self.ctx.scene.registry) == name {
                fallback = Some(method);
            }
        }
        if let Some(method) = fallback {
            self.build_method_cfg(&method);
        }
    }

    fn repeat_creation(&mut self, stmt: StmtId, invoke: &InvokeExprData) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        let node = self.add_system_component_node(COMPONENT_REPEAT);
        if let Some(arg) = self.ctx.scene.ir_arena.invoke_args_of(invoke).first().copied() {
            let method_key = self.current_method_key.clone();
            if let Some(declaring_stmt) = self.ctx.declaring_stmt_of(&method_key, arg, Some(stmt)) {
                let class = self.render_class.clone();
                self.add_state_values(&class, &method_key, declaring_stmt, &node);
            }
        }
        Some(node)
    }

    fn water_flow_creation(&mut self, invoke: &InvokeExprData) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        let node = self.add_system_component_node("WaterFlow");
        let Some(object) = self.ctx.scene.ir_arena.invoke_args_of(invoke).first().copied() else {
            return Some(node);
        };
        let Some(type_id) = value_type_id(self.ctx.scene, object) else {
            return Some(node);
        };
        let Some(anonymous) = class_of_type(self.ctx.scene, type_id) else {
            return Some(node);
        };
        if !anonymous.get_fields(&self.ctx.scene.registry).iter().any(|field| field.get_name(&self.ctx.scene.registry) == "footer") {
            return Some(node);
        }
        let method_key = self.current_method_key.clone();
        let map = self.ctx.object_literal_map(&anonymous, &mut HashSet::new(), &method_key);
        let Some(ObjValue::Value(value)) = map.iter().find(|(name, _)| name == "footer").map(|(_, value)| value.clone()) else {
            return Some(node);
        };
        let method = match self.ctx.scene.ir_arena.value(value).clone() {
            ValueData::InstanceFieldRef { field, .. } => field_name_of(self.ctx.scene, &field).and_then(|name| find_method_by_name(self.ctx.scene, &self.render_class, &name)),
            _ => self.find_builder_method(value),
        };
        match method {
            Some(method) if has_method_decorator(&method, COMPONENT_BUILDER) => Some(self.add_builder_node(&method, true)),
            _ => Some(node),
        }
    }

    fn view_component_creation(&mut self, _stmt: StmtId, invoke: &InvokeExprData) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        let temp = *self.ctx.scene.ir_arena.invoke_args_of(invoke).first()?;
        let arg = self.constructor_arg_of_assignments(temp);
        let mut builder_method: Option<ArkMethod> = None;
        if let Some(builder) = self.ctx.scene.ir_arena.invoke_args_of(invoke).get(1).copied() {
            builder_method = value_type_id(self.ctx.scene, builder).and_then(|type_id| find_method_of_type(self.ctx.scene, type_id));
        }
        let init_value = self.ctx.backtrace(&self.current_method_key.clone(), temp);
        let ValueData::NewExpr { class_type_id } = self.ctx.scene.ir_arena.value(init_value).clone() else {
            return None;
        };
        let class = class_of_type(self.ctx.scene, class_type_id)?;
        if !class.has_component_decorator() {
            return None;
        }
        Some(self.add_custom_component_node(&class, arg, builder_method.as_ref()))
    }

    fn constructor_arg_of_assignments(&self, temp: ValueId) -> Option<ValueId> {
        let stmts = self.ctx.assigns_of.get(&temp)?.clone();
        for used in stmts {
            let StmtKind::Assign { right, .. } = self.ctx.scene.ir_arena.stmt(used).kind.clone() else {
                continue;
            };
            let ValueData::InstanceInvokeExpr { invoke: constructor, .. } = self.ctx.scene.ir_arena.value(right) else {
                continue;
            };
            if method_name_of(constructor).as_deref() != Some("constructor") {
                continue;
            }
            return self.ctx.scene.ir_arena.invoke_args_of(constructor).first().copied();
        }
        None
    }

    fn prefer_namespace_builder(&self, method: ArkMethod) -> ArkMethod {
        let Some(namespace_id) = self.render_class.get_declaring_namespace_sig_id() else {
            return method;
        };
        if method_namespace(self.ctx.scene, &method) == Some(namespace_id) {
            return method;
        }
        let name = method.get_name(&self.ctx.scene.registry);
        if let Some(candidate) = self.find_namespace_builder_method(namespace_id, &name) {
            return candidate;
        }
        method
    }

    fn find_namespace_builder_method(&self, namespace_id: i32, name: &str) -> Option<ArkMethod> {
        let namespace = self.ctx.scene.get_namespace(namespace_id)?;
        for class in namespace.get_classes(&self.ctx.scene.registry) {
            let Some(candidate) = class.get_method_with_name(&self.ctx.scene.registry, name) else {
                continue;
            };
            if has_method_decorator(&candidate, COMPONENT_BUILDER) {
                return Some(candidate);
            }
        }
        None
    }

    fn add_builder_node(&mut self, method: &ArkMethod, should_push: bool) -> Rc<std::cell::RefCell<ViewTreeNode>> {
        let method = &self.prefer_namespace_builder(method.clone());
        let key = TreeKey::Method(method_key(&self.ctx.scene.registry, method), true);
        if self.ctx.building.contains(&key) {
            let node = new_typed_node(COMPONENT_BUILDER, ViewTreeNodeType::Builder);
            node.borrow_mut().signature_text = Some(signature_text_of_method(self.ctx.scene, method));
            if should_push {
                self.push(node.clone());
                self.pop();
            }
            return node;
        }
        let class = self.ctx.scene.get_class(method.get_declaring_class_id()).unwrap_or_else(|| self.render_class.clone());
        let built = self.ctx.build_tree(&class, Some(method), true);
        let Some(built) = built else {
            let node = new_typed_node(COMPONENT_BUILDER, ViewTreeNodeType::Builder);
            node.borrow_mut().signature_text = Some(signature_text_of_method(self.ctx.scene, method));
            if should_push {
                self.push(node.clone());
                self.pop();
            }
            return node;
        };
        let same_class = class.get_class_sig_id() == self.render_class.get_class_sig_id();
        let root = built.root.clone();
        if should_push {
            self.push(root.clone());
        }
        if same_class {
            for (field, nodes) in &built.state_values {
                self.state_values.entry(field.clone()).or_default().extend(nodes.iter().cloned());
            }
        }
        if should_push {
            self.pop();
        }
        root
    }

    fn add_custom_component_node(&mut self, class: &ArkClass, arg: Option<ValueId>, builder: Option<&ArkMethod>) -> Rc<std::cell::RefCell<ViewTreeNode>> {
        let node = new_typed_node(COMPONENT_CUSTOMVIEW, ViewTreeNodeType::CustomComponent);
        node.borrow_mut().signature_text = Some(signature_text_of_class(self.ctx.scene, class));
        let transfer = self.parse_object_literal_expr(class, arg, builder);
        node.borrow_mut().transfer = transfer;
        if let Some(arg) = arg {
            self.add_custom_component_state_values(arg, &node);
        }
        self.push(node.clone());
        let key = TreeKey::Class(class.get_class_sig_id());
        if self.ctx.building.contains(&key) {
            return node;
        }
        let built = self.ctx.build_tree(class, None, false);
        let Some(built) = built else {
            return node;
        };
        let mut root = built.root.clone();
        if built.contains_builder_param {
            root = self.clone_builder_param_node(&node, &root);
        }
        node.borrow_mut().children.push(root);
        node
    }

    fn add_custom_component_state_values(&mut self, arg: ValueId, node: &Rc<std::cell::RefCell<ViewTreeNode>>) {
        let Some(type_id) = value_type_id(self.ctx.scene, arg) else {
            return;
        };
        let render_class = self.render_class.clone();
        let state_fields = self.ctx.state_fields_of(&render_class);
        let method_key = self.current_method_key.clone();
        let mut uses: HashSet<String> = HashSet::new();
        self.ctx.object_used_state_values(&render_class, &state_fields, &method_key, type_id, &mut uses, None);
        let mut names: Vec<String> = uses.into_iter().collect();
        names.sort();
        for name in names {
            self.add_state_value(&name, node);
        }
    }

    fn clone_builder_param_node(&mut self, node: &Rc<std::cell::RefCell<ViewTreeNode>>, root: &Rc<std::cell::RefCell<ViewTreeNode>>) -> Rc<std::cell::RefCell<ViewTreeNode>> {
        let clone = clone_subtree(root, Some(node));
        let transfer = node.borrow().transfer.clone();
        let mut targets: Vec<Rc<std::cell::RefCell<ViewTreeNode>>> = Vec::new();
        collect_builder_param_nodes(&clone, &mut targets);
        for target in targets {
            let Some(field) = target.borrow().builder_param.clone() else {
                continue;
            };
            let Some(TransferValue::Builder(builder_name)) = transfer.iter().find(|(name, _)| name == &field).map(|(_, value)| value.clone()) else {
                continue;
            };
            self.change_builder_param_to_builder(&target, &builder_name);
        }
        clone
    }

    fn change_builder_param_to_builder(&mut self, node: &Rc<std::cell::RefCell<ViewTreeNode>>, builder_name: &str) {
        {
            let mut borrowed = node.borrow_mut();
            borrowed.name = COMPONENT_BUILDER.to_string();
            borrowed.node_type = ViewTreeNodeType::Builder;
            borrowed.builder = Some(builder_name.to_string());
        }
        let Some(method) = find_method_by_name(self.ctx.scene, &self.render_class, builder_name) else {
            return;
        };
        node.borrow_mut().signature_text = Some(signature_text_of_method(self.ctx.scene, &method));
        let key = TreeKey::Method(method_key(&self.ctx.scene.registry, &method), true);
        if self.ctx.building.contains(&key) {
            return;
        }
        let class = self.ctx.scene.get_class(method.get_declaring_class_id()).unwrap_or_else(|| self.render_class.clone());
        let built = self.ctx.build_tree(&class, Some(&method), true);
        if let Some(built) = built {
            let children = built.root.borrow().children.clone();
            node.borrow_mut().children.extend(children);
        }
    }

    fn add_builder_param_node(&mut self, field_name: &str) -> Rc<std::cell::RefCell<ViewTreeNode>> {
        let node = new_typed_node(COMPONENT_BUILDER_PARAM, ViewTreeNodeType::BuilderParam);
        node.borrow_mut().builder_param = Some(field_name.to_string());
        self.contains_builder_param = true;
        self.push(node.clone());
        self.pop();
        node
    }

    fn parse_instance_invoke(
        &mut self,
        local2node: &mut HashMap<ValueId, Rc<std::cell::RefCell<ViewTreeNode>>>,
        stmt: StmtId,
        base: ValueId,
        invoke: &InvokeExprData,
        should_push: bool,
    ) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        if let Some(component) = local2node.get(&base).cloned() {
            self.handle_existing_component(&component, local2node, stmt, invoke);
            return Some(component);
        }

        let mut name = value_name(self.ctx.scene, base);
        if name.starts_with('%') {
            if let ValueData::ThisRef { .. } = self.ctx.scene.ir_arena.value(self.ctx.backtrace(&self.current_method_key.clone(), base)) {
                name = "this".to_string();
            }
        }
        let method_name = method_name_of(invoke).unwrap_or_default();
        if name == "this" {
            let field = self.render_field(&method_name);
            if field.as_ref().map(|field| has_decorator(field, COMPONENT_BUILDER_PARAM)).unwrap_or(false) {
                return Some(self.add_builder_param_node(&method_name));
            }
        }
        if let Some(method) = find_method_of_invoke(self.ctx.scene, invoke) {
            if name == "this" && has_method_decorator(&method, COMPONENT_BUILDER) {
                return Some(self.add_builder_node(&method, should_push));
            }
        }
        None
    }

    fn handle_existing_component(
        &mut self,
        component: &Rc<std::cell::RefCell<ViewTreeNode>>,
        local2node: &mut HashMap<ValueId, Rc<std::cell::RefCell<ViewTreeNode>>>,
        stmt: StmtId,
        invoke: &InvokeExprData,
    ) {
        let method_name = method_name_of(invoke).unwrap_or_default();
        if component.borrow().name == COMPONENT_REPEAT && method_name == "each" {
            if let Some(arg) = self.ctx.scene.ir_arena.invoke_args_of(invoke).first().copied() {
                self.build_cfg_for_typed_value(arg);
            }
            self.pop();
        } else {
            self.add_stmt_to_node(component, local2node, stmt);
        }
    }

    fn parse_ptr_invoke(
        &mut self,
        local2node: &mut HashMap<ValueId, Rc<std::cell::RefCell<ViewTreeNode>>>,
        stmt: StmtId,
        ptr: ValueId,
        invoke: &InvokeExprData,
        should_push: bool,
    ) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        if let Some(component) = local2node.get(&ptr).cloned() {
            let method_name = method_name_of(invoke).unwrap_or_default();
            if component.borrow().name == COMPONENT_REPEAT && method_name == "each" {
                self.pop();
            } else {
                self.add_stmt_to_node(&component, local2node, stmt);
            }
            return Some(component);
        }
        let ValueData::InstanceFieldRef { base, field, .. } = self.ctx.scene.ir_arena.value(ptr).clone() else {
            return None;
        };
        let mut name = value_name(self.ctx.scene, base);
        if name.starts_with('%') {
            if let ValueData::ThisRef { .. } = self.ctx.scene.ir_arena.value(self.ctx.backtrace(&self.current_method_key.clone(), base)) {
                name = "this".to_string();
            }
        }
        let field_name = field_name_of(self.ctx.scene, &field).unwrap_or_default();
        if name == "this" {
            let field = self.render_field(&field_name);
            if field.as_ref().map(|field| has_decorator(field, COMPONENT_BUILDER_PARAM)).unwrap_or(false) {
                return Some(self.add_builder_param_node(&field_name));
            }
        }
        if let Some(method) = find_method_of_invoke(self.ctx.scene, invoke) {
            if name == "this" && has_method_decorator(&method, COMPONENT_BUILDER) {
                return Some(self.add_builder_node(&method, should_push));
            }
        }
        None
    }

    fn render_field(&self, name: &str) -> Option<ArkField> {
        self.render_class
            .get_fields(&self.ctx.scene.registry)
            .into_iter()
            .find(|field| field.get_name(&self.ctx.scene.registry) == name)
    }

    fn add_stmt_to_node(&mut self, node: &Rc<std::cell::RefCell<ViewTreeNode>>, local2node: &mut HashMap<ValueId, Rc<std::cell::RefCell<ViewTreeNode>>>, stmt: StmtId) {
        self.parse_attributes(node, local2node, stmt);
        let node_name = node.borrow().name.clone();
        if node_name != FOR_EACH && node_name != LAZY_FOR_EACH {
            self.parse_state_values(node, stmt);
        }
    }

    fn parse_attributes(&mut self, node: &Rc<std::cell::RefCell<ViewTreeNode>>, local2node: &mut HashMap<ValueId, Rc<std::cell::RefCell<ViewTreeNode>>>, stmt: StmtId) {
        let expr = match self.ctx.scene.ir_arena.stmt(stmt).kind.clone() {
            StmtKind::Assign { right, .. } => match self.ctx.scene.ir_arena.value(right).clone() {
                ValueData::InstanceInvokeExpr { base, invoke } => Some((base, invoke, true)),
                ValueData::StaticInvokeExpr { invoke } => Some((ValueId::from(0), invoke, false)),
                _ => None,
            },
            StmtKind::Invoke { invoke_expr } => match self.ctx.scene.ir_arena.value(invoke_expr).clone() {
                ValueData::InstanceInvokeExpr { base, invoke } => Some((base, invoke, true)),
                ValueData::StaticInvokeExpr { invoke } => Some((ValueId::from(0), invoke, false)),
                _ => None,
            },
            _ => None,
        };
        let Some((base, invoke, instance)) = expr else {
            return;
        };
        let Some(key) = method_name_of(&invoke) else {
            return;
        };
        let relation_values: Vec<u32> = self.ctx.scene.ir_arena.invoke_args_of(&invoke).iter().map(|id| id.get()).collect();
        if instance && BEHAVIOR_KEYS.contains(&key.as_str()) {
            if let Some(builder_node) = self.parse_behavior(local2node, stmt, base, &invoke, &key) {
                let behavior = new_typed_node(COMPONENT_BEHAVIOR, ViewTreeNodeType::SystemComponent);
                behavior.borrow_mut().add_attribute(&key, relation_values.clone());
                self.parse_state_values(&behavior, stmt);
                builder_node.borrow_mut().parent = Some(behavior.clone());
                behavior.borrow_mut().children.push(builder_node);
                behavior.borrow_mut().parent = Some(node.clone());
                node.borrow_mut().children.push(behavior);
            }
        }
        node.borrow_mut().add_attribute(&key, relation_values);
    }

    fn parse_behavior(
        &mut self,
        local2node: &mut HashMap<ValueId, Rc<std::cell::RefCell<ViewTreeNode>>>,
        _stmt: StmtId,
        _base: ValueId,
        invoke: &InvokeExprData,
        key: &str,
    ) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        let (index, builder_field) = match key {
            "tabBar" => (0usize, None),
            "navDestination" => (0, None),
            "bindContextMenu" | "bindMenu" => {
                let first = *self.ctx.scene.ir_arena.invoke_args_of(invoke).first()?;
                let boolean = value_type_id(self.ctx.scene, first)
                    .map(|type_id| matches!(self.ctx.scene.registry.type_canonicalizer.get(type_id), Some(TypeData::Boolean)))
                    .unwrap_or(false);
                if boolean { (1, None) } else { (0, None) }
            }
            "bindContentCover" | "bindSheet" => (1, None),
            "bindPopup" => (1, Some("builder")),
            _ => return None,
        };
        self.parse_behavior_component(local2node, invoke, index, builder_field)
    }

    fn parse_behavior_component(
        &mut self,
        local2node: &mut HashMap<ValueId, Rc<std::cell::RefCell<ViewTreeNode>>>,
        invoke: &InvokeExprData,
        index: usize,
        builder_field: Option<&str>,
    ) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        let arg = *self.ctx.scene.ir_arena.invoke_args_of(invoke).get(index)?;
        if let Some(existing) = local2node.get(&arg) {
            return Some(existing.clone());
        }
        let type_id = value_type_id(self.ctx.scene, arg);
        match builder_field {
            None => {
                let method = type_id.and_then(|type_id| find_method_of_type(self.ctx.scene, type_id)).or_else(|| self.find_builder_method(arg))?;
                if !has_method_decorator(&method, COMPONENT_BUILDER) {
                    return None;
                }
                let node = self.add_builder_node(&method, false);
                local2node.insert(arg, node.clone());
                Some(node)
            }
            Some(field_name) => {
                let class = class_of_type(self.ctx.scene, type_id?)?;
                let method_key = self.current_method_key.clone();
                let map = self.ctx.object_literal_map(&class, &mut HashSet::new(), &method_key);
                let entry = map.iter().find(|(name, _)| name == field_name).map(|(_, value)| value.clone())?;
                let ObjValue::Value(value) = entry else {
                    return None;
                };
                let ValueData::InstanceFieldRef { field, .. } = self.ctx.scene.ir_arena.value(value).clone() else {
                    return None;
                };
                let field_name = field_name_of(self.ctx.scene, &field)?;
                let method = find_method_by_name(self.ctx.scene, &self.render_class, &field_name)?;
                if !has_method_decorator(&method, COMPONENT_BUILDER) {
                    return None;
                }
                let node = self.add_builder_node(&method, false);
                local2node.insert(arg, node.clone());
                Some(node)
            }
        }
    }

    fn parse_object_literal_expr(&mut self, target: &ArkClass, arg: Option<ValueId>, builder: Option<&ArkMethod>) -> Vec<(String, TransferValue)> {
        let mut transfer: Vec<(String, TransferValue)> = Vec::new();
        if let Some(arg) = arg {
            self.add_object_literal_transfer(arg, target, &mut transfer);
        }
        if let Some(builder) = builder {
            let builder_name = builder.get_name(&self.ctx.scene.registry);
            for field in target.get_fields(&self.ctx.scene.registry).into_iter().filter(|field| has_decorator(field, COMPONENT_BUILDER_PARAM)) {
                transfer.push((field.get_name(&self.ctx.scene.registry), TransferValue::Builder(builder_name.clone())));
            }
        }
        transfer
    }

    fn add_object_literal_transfer(&mut self, arg: ValueId, target: &ArkClass, transfer: &mut Vec<(String, TransferValue)>) {
        let Some(anonymous) = value_type_id(self.ctx.scene, arg).and_then(|type_id| class_of_type(self.ctx.scene, type_id)) else {
            return;
        };
        let method_key = self.current_method_key.clone();
        for (field_name, value) in self.ctx.object_literal_map(&anonymous, &mut HashSet::new(), &method_key) {
            self.parse_object_literal_field(&field_name, value, target, transfer);
        }
    }

    fn parse_object_literal_field(&mut self, field_name: &str, value: ObjValue, target: &ArkClass, transfer: &mut Vec<(String, TransferValue)>) {
        let Some(dst) = target
            .get_fields(&self.ctx.scene.registry)
            .into_iter()
            .find(|candidate| candidate.get_name(&self.ctx.scene.registry) == field_name)
        else {
            return;
        };
        let is_state = has_state_decorator(&dst);
        let is_builder_param = has_decorator(&dst, COMPONENT_BUILDER_PARAM);
        if !is_state && !is_builder_param {
            return;
        }
        let ObjValue::Value(value) = value else {
            return;
        };
        if is_builder_param {
            let found = self.find_builder_method(value);
            if let Some(method) = found {
                transfer.push((field_name.to_string(), TransferValue::Builder(method.get_name(&self.ctx.scene.registry))));
            }
            return;
        }
        let ValueData::InstanceFieldRef { field: source, .. } = self.ctx.scene.ir_arena.value(value).clone() else {
            return;
        };
        let Some(source_name) = field_name_of(self.ctx.scene, &source) else {
            return;
        };
        if self.render_field(&source_name).is_some() {
            transfer.push((field_name.to_string(), TransferValue::Field(source_name)));
        }
    }

    fn find_builder_method(&mut self, value: ValueId) -> Option<ArkMethod> {
        let method = match self.ctx.scene.ir_arena.value(value).clone() {
            ValueData::InstanceFieldRef { field, .. } => field_name_of(self.ctx.scene, &field).and_then(|name| find_method_by_name(self.ctx.scene, &self.render_class, &name)),
            ValueData::StaticInvokeExpr { invoke } => find_method_of_invoke(self.ctx.scene, &invoke),
            ValueData::Local(local) => {
                if let Some(method) = find_method_of_type(self.ctx.scene, local.type_id) {
                    Some(method)
                } else if let Some(method) = find_method_by_name(self.ctx.scene, &self.render_class, crate::base::ir::local_str(&self.ctx.scene.ir_arena.strings, &local)) {
                    Some(method)
                } else {
                    let declaring = local.get_declaring_stmt().or_else(|| self.ctx.local_decl.get(&value).copied());
                    match declaring.map(|stmt| self.ctx.scene.ir_arena.stmt(stmt).kind.clone()) {
                        Some(StmtKind::Assign { right, .. }) => self.builder_method_of_reference(right),
                        _ => self.ctx.find_arrow_method(&self.render_class, crate::base::ir::local_str(&self.ctx.scene.ir_arena.strings, &local)),
                    }
                }
            }
            _ => None,
        };
        match method {
            Some(method) if has_method_decorator(&method, COMPONENT_BUILDER) => Some(method),
            Some(method) => self.find_method_invoke_builder_method(&method),
            None => None,
        }
    }

    fn builder_method_of_reference(&mut self, value: ValueId) -> Option<ArkMethod> {
        match self.ctx.scene.ir_arena.value(value).clone() {
            ValueData::InstanceFieldRef { field, .. } => {
                let name = field_name_of(self.ctx.scene, &field)?;
                find_method_by_name(self.ctx.scene, &self.render_class, &name)
            }
            ValueData::StaticInvokeExpr { invoke } | ValueData::InstanceInvokeExpr { invoke, .. } => find_method_of_invoke(self.ctx.scene, &invoke),
            _ => None,
        }
    }

    fn find_method_invoke_builder_method(&mut self, method: &ArkMethod) -> Option<ArkMethod> {
        for stmt in self.ctx.method_stmts(method)? {
            let invoke = match self.ctx.scene.ir_arena.stmt(stmt).kind.clone() {
                StmtKind::Invoke { invoke_expr } => match self.ctx.scene.ir_arena.value(invoke_expr).clone() {
                    ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } => Some(invoke),
                    _ => None,
                },
                StmtKind::Assign { right, .. } => match self.ctx.scene.ir_arena.value(right).clone() {
                    ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } => Some(invoke),
                    _ => None,
                },
                _ => None,
            };
            let Some(invoke) = invoke else {
                continue;
            };
            let candidate = find_method_of_invoke(self.ctx.scene, &invoke);
            if let Some(candidate) = candidate.filter(|candidate| has_method_decorator(candidate, COMPONENT_BUILDER)) {
                return Some(candidate);
            }
        }
        None
    }
}

fn collect_builder_param_nodes(node: &Rc<std::cell::RefCell<ViewTreeNode>>, out: &mut Vec<Rc<std::cell::RefCell<ViewTreeNode>>>) {
    if node.borrow().is_builder_param() {
        out.push(node.clone());
        return;
    }
    let children = node.borrow().children.clone();
    for child in children {
        collect_builder_param_nodes(&child, out);
    }
}

#[doc(alias = "buildViewTree")]
pub fn build_view_tree(scene: &Scene, class: &ArkClass) -> ViewTree {
    let mut ctx = BuildContext::new(scene);
    finish(ctx.build_tree(class, None, false))
}

#[doc(alias = "buildViewTreeForClass")]
pub fn build_view_tree_for_class(scene: &Scene, class: &ArkClass) -> ViewTree {
    build_view_tree(scene, class)
}

#[doc(alias = "buildViewTreeForMethod")]
pub fn build_view_tree_for_method(scene: &Scene, method: &ArkMethod) -> ViewTree {
    let Some(class) = scene.get_class(method.get_declaring_class_id()) else {
        return ViewTree::new();
    };
    let builder_root = has_method_decorator(method, COMPONENT_BUILDER);
    let mut ctx = BuildContext::new(scene);
    finish(ctx.build_tree(&class, Some(method), builder_root))
}

fn finish(built: Option<BuiltTree>) -> ViewTree {
    let mut tree = ViewTree::new();
    let Some(built) = built else {
        return tree;
    };
    tree.set_root(built.root);
    tree.merge_state_values(&built.state_values);
    tree.set_contains_builder_param(built.contains_builder_param);
    tree
}
