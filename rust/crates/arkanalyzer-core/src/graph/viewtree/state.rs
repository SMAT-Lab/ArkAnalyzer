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

use super::builder::TreeBuilder;
use super::lookup::BUILD_FUNCTION;
use super::lookup::class_of_type;
use super::lookup::field_name_of;
use super::lookup::find_method_by_name;
use super::lookup::find_method_by_signature;
use super::lookup::find_method_of_type;
use super::lookup::has_state_decorator;
use super::lookup::method_key;
use super::lookup::signature_text_of_method;
use super::lookup::value_type_id;
use crate::base::ir::LocalData;
use crate::base::ir::StmtId;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::graph::viewtree::COMPONENT_BUILDER;
use crate::graph::viewtree::ViewTreeNode;
use crate::graph::viewtree::ViewTreeNodeType;
use crate::graph::viewtree::new_typed_node;
use crate::model::ark_class::ArkClass;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::MethodSignature;
use crate::scene::Scene;
use std::collections::HashMap;
use std::collections::HashSet;
use std::rc::Rc;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum TreeKey {
    Class(i32),
    Method(String, bool),
}

#[derive(Clone)]
pub(super) struct BuiltTree {
    pub(super) root: Rc<std::cell::RefCell<ViewTreeNode>>,
    pub(super) state_values: HashMap<String, HashSet<String>>,
    pub(super) contains_builder_param: bool,
}

#[derive(Clone)]
pub(super) enum ObjValue {
    Value(ValueId),
    Nested(Vec<(String, ObjValue)>),
}

pub(super) struct BuildContext<'s> {
    pub(super) scene: &'s Scene,
    pub(super) trees: HashMap<TreeKey, BuiltTree>,
    pub(super) building: HashSet<TreeKey>,
    pub(super) stmt_state: HashMap<(i32, StmtId), HashSet<String>>,
    pub(super) computing_stmts: HashSet<(i32, StmtId)>,
    pub(super) method_state: HashMap<String, HashSet<String>>,
    pub(super) computing_methods: HashSet<String>,
    pub(super) object_literals: HashMap<(i32, String), Vec<(String, ObjValue)>>,
    pub(super) state_fields: HashMap<i32, HashSet<String>>,
    pub(super) local_decl: HashMap<ValueId, StmtId>,
    pub(super) assigns_of: HashMap<ValueId, Vec<StmtId>>,
    pub(super) stmt_owner: HashMap<StmtId, String>,
    pub(super) local_defs: HashMap<(String, String), Vec<StmtId>>,
    pub(super) cfg_owner: HashMap<u32, String>,
}

struct StateValueContext<'a> {
    class: &'a ArkClass,
    state_fields: &'a HashSet<String>,
    method: &'a str,
    whole_method: bool,
    at: Option<StmtId>,
}

fn collect_stmt_indexes(scene: &Scene, stmt_owner: &mut HashMap<StmtId, String>, local_defs: &mut HashMap<(String, String), Vec<StmtId>>, cfg_owner: &mut HashMap<u32, String>) {
    for method in scene.get_methods() {
        let key = method_key(&scene.registry, &method);
        let Some(cfg_id) = method.get_body().and_then(|body| body.get_cfg()) else {
            continue;
        };
        let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
            continue;
        };
        cfg_owner.entry(cfg_id).or_insert_with(|| key.clone());
        for &stmt in cfg.blocks.iter().flat_map(|block| block.stmts.iter()) {
            stmt_owner.entry(stmt).or_insert_with(|| key.clone());
            if let StmtKind::Assign { left, .. } = scene.ir_arena.stmt(stmt).kind
                && let ValueData::Local(local) = scene.ir_arena.value(left)
            {
                local_defs
                    .entry((key.clone(), crate::base::ir::local_str(&scene.ir_arena.strings, local).to_string()))
                    .or_default()
                    .push(stmt);
            }
        }
    }
}

impl<'s> BuildContext<'s> {
    pub(super) fn new(scene: &'s Scene) -> Self {
        let mut local_decl: HashMap<ValueId, StmtId> = HashMap::new();
        let mut assigns_of: HashMap<ValueId, Vec<StmtId>> = HashMap::new();
        let mut stmt_owner: HashMap<StmtId, String> = HashMap::new();
        let mut local_defs: HashMap<(String, String), Vec<StmtId>> = HashMap::new();
        let mut cfg_owner: HashMap<u32, String> = HashMap::new();
        collect_stmt_indexes(scene, &mut stmt_owner, &mut local_defs, &mut cfg_owner);
        for (index, stmt) in scene.ir_arena.stmts.iter().enumerate() {
            if let StmtKind::Assign { left, .. } = stmt.kind
                && matches!(scene.ir_arena.value(left), ValueData::Local(_))
            {
                let stmt_id = StmtId::new(index as u32).expect("statement id is valid");
                local_decl.entry(left).or_insert(stmt_id);
                assigns_of.entry(left).or_default().push(stmt_id);
            }
        }
        Self {
            scene,
            trees: HashMap::new(),
            building: HashSet::new(),
            stmt_state: HashMap::new(),
            computing_stmts: HashSet::new(),
            method_state: HashMap::new(),
            computing_methods: HashSet::new(),
            object_literals: HashMap::new(),
            state_fields: HashMap::new(),
            local_decl,
            assigns_of,
            stmt_owner,
            local_defs,
            cfg_owner,
        }
    }

    pub(super) fn state_fields_of(&mut self, class: &ArkClass) -> HashSet<String> {
        let id = class.get_class_sig_id();
        if let Some(fields) = self.state_fields.get(&id) {
            return fields.clone();
        }
        let fields: HashSet<String> = class
            .get_fields(&self.scene.registry)
            .into_iter()
            .filter(has_state_decorator)
            .map(|field| field.get_name(&self.scene.registry))
            .collect();
        self.state_fields.insert(id, fields.clone());
        fields
    }

    pub(super) fn declaring_stmt_of(&self, method: &str, value: ValueId, at: Option<StmtId>) -> Option<StmtId> {
        let ValueData::Local(local) = self.scene.ir_arena.value(value) else {
            return None;
        };
        let _ = at;
        if let Some(defs) = self.local_defs.get(&(method.to_string(), crate::base::ir::local_str(&self.scene.ir_arena.strings, local).to_string())) {
            if let Some(stmt) = defs.first() {
                return Some(*stmt);
            }
        }
        if let Some(declaring_stmt) = local.get_declaring_stmt() {
            return Some(declaring_stmt);
        }
        self.local_decl.get(&value).copied()
    }

    pub(super) fn find_arrow_method(&self, class: &ArkClass, name: &str) -> Option<ArkMethod> {
        if let Some(method) = class.get_method_with_name(&self.scene.registry, name) {
            return Some(method);
        }
        let file_id = class.get_declaring_file_id();
        let mut same_file: Option<ArkMethod> = None;
        for method in self.scene.get_methods() {
            if method.get_name(&self.scene.registry) != name {
                continue;
            }
            let Some(declaring) = self.scene.get_class(method.get_declaring_class_id()) else {
                continue;
            };
            if declaring.get_declaring_file_id() != file_id {
                continue;
            }
            same_file = Some(method);
        }
        same_file.or_else(|| self.scene.get_methods().into_iter().rfind(|method| method.get_name(&self.scene.registry) == name))
    }

    pub(super) fn stmt_state_values(&mut self, class: &ArkClass, method: &str, stmt: StmtId, whole_method: bool) -> HashSet<String> {
        let class_id = class.get_class_sig_id();
        let cache_key = (class_id, stmt);
        if !whole_method {
            if let Some(cached) = self.stmt_state.get(&cache_key) {
                return cached.clone();
            }
        }
        if !self.computing_stmts.insert(cache_key) {
            return HashSet::new();
        }
        let state_fields = self.state_fields_of(class);
        let mut uses: HashSet<String> = HashSet::new();
        let mut values: Vec<ValueId> = Vec::new();
        self.scene.ir_arena.stmt_uses(stmt, &mut values);
        if let StmtKind::Assign { left, .. } = self.scene.ir_arena.stmt(stmt).kind {
            values.push(left);
        }
        let ctx = StateValueContext {
            class,
            state_fields: &state_fields,
            method,
            whole_method,
            at: Some(stmt),
        };
        for value in values {
            self.value_state_values(&ctx, value, &mut uses);
        }
        self.computing_stmts.remove(&cache_key);
        if !whole_method {
            self.stmt_state.insert(cache_key, uses.clone());
        }
        uses
    }

    fn value_state_values(&mut self, ctx: &StateValueContext<'_>, value: ValueId, uses: &mut HashSet<String>) {
        let data = self.scene.ir_arena.value(value).clone();
        match data {
            ValueData::InstanceFieldRef { field, .. } => {
                if let Some(name) = field_name_of(self.scene, &field)
                    && ctx.state_fields.contains(&name)
                {
                    uses.insert(name);
                }
            }
            ValueData::ArrayRef { base, index } => {
                self.value_state_values(ctx, base, uses);
                self.value_state_values(ctx, index, uses);
            }
            ValueData::InstanceInvokeExpr { base, invoke } => {
                self.value_state_values(ctx, base, uses);
                let args: Vec<ValueId> = self.scene.ir_arena.invoke_args_of(&invoke).to_vec();
                for arg in args {
                    self.value_state_values(ctx, arg, uses);
                }
                self.method_state_values(ctx.class, invoke.signature.as_deref(), uses);
            }
            ValueData::StaticInvokeExpr { invoke } => {
                let args: Vec<ValueId> = self.scene.ir_arena.invoke_args_of(&invoke).to_vec();
                for arg in args {
                    self.value_state_values(ctx, arg, uses);
                }
            }
            ValueData::PtrInvokeExpr { ptr, invoke } => {
                self.value_state_values(ctx, ptr, uses);
                let args: Vec<ValueId> = self.scene.ir_arena.invoke_args_of(&invoke).to_vec();
                for arg in args {
                    self.value_state_values(ctx, arg, uses);
                }
            }
            ValueData::ConditionExpr { binop } | ValueData::NormalBinopExpr { binop } => {
                self.value_state_values(ctx, binop.op1, uses);
                self.value_state_values(ctx, binop.op2, uses);
            }
            ValueData::Local(local) => {
                self.local_state_values(ctx, value, &local, uses);
            }
            ValueData::GlobalRef { name_id, reference, .. } => {
                if let Some(reference) = reference {
                    self.value_state_values(ctx, reference, uses);
                    return;
                }
                let name = self.scene.ir_arena.strings.get(name_id).to_string();
                if (name.starts_with("%AM") || name.contains("$build"))
                    && let Some(arrow) = self.find_arrow_method(ctx.class, &name)
                {
                    self.method_state_by_method(ctx.class, arrow, uses);
                }
            }
            _ => {}
        }
    }

    fn local_state_values(&mut self, ctx: &StateValueContext<'_>, local_value: ValueId, local: &LocalData, uses: &mut HashSet<String>) {
        if crate::base::ir::local_str(&self.scene.ir_arena.strings, local) == "this" {
            return;
        }
        if let Some(method) = find_method_of_type(self.scene, local.type_id) {
            self.method_state_by_method(ctx.class, method, uses);
            return;
        }
        self.object_used_state_values(ctx.class, ctx.state_fields, ctx.method, local.type_id, uses, ctx.at);
        if crate::base::ir::local_str(&self.scene.ir_arena.strings, local).starts_with("%AM") || crate::base::ir::local_str(&self.scene.ir_arena.strings, local).contains("$build") {
            if let Some(arrow) = self.find_arrow_method(ctx.class, crate::base::ir::local_str(&self.scene.ir_arena.strings, local)) {
                self.method_state_by_method(ctx.class, arrow, uses);
                return;
            }
        }
        let declaring = self.declaring_stmt_of(ctx.method, local_value, ctx.at);
        if let Some(stmt) = declaring {
            if let StmtKind::Assign { right, .. } = self.scene.ir_arena.stmt(stmt).kind.clone()
                && let ValueData::InstanceFieldRef { field, .. } = self.scene.ir_arena.value(right)
                && let Some(name) = field_name_of(self.scene, field)
                && let Some(target) = find_method_by_name(self.scene, ctx.class, &name)
            {
                self.method_state_by_method(ctx.class, target, uses);
            }
            if !ctx.whole_method {
                let nested = self.stmt_state_values(ctx.class, ctx.method, stmt, ctx.whole_method);
                uses.extend(nested);
            }
        }
    }

    fn method_state_values(&mut self, class: &ArkClass, signature: Option<&MethodSignature>, uses: &mut HashSet<String>) {
        let Some(signature) = signature else {
            return;
        };
        let Some(method) = find_method_by_signature(self.scene, signature) else {
            return;
        };
        self.method_state_by_method(class, method, uses);
    }

    fn method_state_by_method(&mut self, class: &ArkClass, method: ArkMethod, uses: &mut HashSet<String>) {
        let key = method_key(&self.scene.registry, &method);
        if let Some(cached) = self.method_state.get(&key) {
            uses.extend(cached.iter().cloned());
            return;
        }
        if !self.computing_methods.insert(key.clone()) {
            return;
        }
        let mut collected: HashSet<String> = HashSet::new();
        if let Some(stmt_ids) = self.method_stmts(&method) {
            for stmt in stmt_ids {
                let nested = self.stmt_state_values(class, &key, stmt, true);
                collected.extend(nested);
            }
        }
        self.computing_methods.remove(&key);
        self.method_state.insert(key, collected.clone());
        uses.extend(collected);
    }

    pub(super) fn method_stmts(&self, method: &ArkMethod) -> Option<Vec<StmtId>> {
        let body = method.get_body()?;
        let cfg_id = body.get_cfg()?;
        let cfg = self.scene.cfgs.get(cfg_id as usize)?;
        Some(cfg.blocks.iter().flat_map(|block| block.stmts.iter().copied()).collect())
    }

    pub(super) fn object_used_state_values(&mut self, class: &ArkClass, state_fields: &HashSet<String>, method: &str, type_id: u32, uses: &mut HashSet<String>, at: Option<StmtId>) {
        let Some(object_class) = class_of_type(self.scene, type_id) else {
            return;
        };
        let map = self.object_literal_map(&object_class, &mut HashSet::new(), method);
        let mut pending: Vec<ObjValue> = map.into_iter().map(|(_, value)| value).collect();
        while let Some(value) = pending.pop() {
            match value {
                ObjValue::Nested(inner) => pending.extend(inner.into_iter().map(|(_, value)| value)),
                ObjValue::Value(value_id) => {
                    let ctx = StateValueContext {
                        class,
                        state_fields,
                        method,
                        whole_method: false,
                        at,
                    };
                    let data = self.scene.ir_arena.value(value_id).clone();
                    self.object_data_state_values(&ctx, data, value_id, uses);
                }
            }
        }
    }

    fn object_data_state_values(&mut self, ctx: &StateValueContext<'_>, data: ValueData, value_id: ValueId, uses: &mut HashSet<String>) {
        match data {
            ValueData::InstanceFieldRef { base, field, .. } => {
                self.value_state_values(ctx, base, uses);
                if let Some(name) = field_name_of(self.scene, &field)
                    && ctx.state_fields.contains(&name)
                {
                    uses.insert(name);
                }
            }
            ValueData::NormalBinopExpr { binop } | ValueData::ConditionExpr { binop } => {
                self.value_state_values(ctx, binop.op1, uses);
                self.value_state_values(ctx, binop.op2, uses);
            }
            _ => {
                self.value_state_values(ctx, value_id, uses);
            }
        }
    }

    pub(super) fn object_literal_map(&mut self, class: &ArkClass, visited: &mut HashSet<i32>, method: &str) -> Vec<(String, ObjValue)> {
        if class.get_category() != crate::model::ark_class::class_category::OBJECT {
            return Vec::new();
        }
        let class_id = class.get_class_sig_id();
        let cache_key = (class_id, method.to_string());
        if let Some(cached) = self.object_literals.get(&cache_key) {
            return cached.clone();
        }
        if !visited.insert(class_id) {
            return Vec::new();
        }
        let mut map: Vec<(String, ObjValue)> = Vec::new();
        for field in class.get_fields(&self.scene.registry) {
            let initializer = field.get_initializer();
            let Some(&stmt_id) = initializer.last() else {
                continue;
            };
            let StmtKind::Assign { right, .. } = self.scene.ir_arena.stmt(stmt_id.into()).kind.clone() else {
                continue;
            };
            let value = if matches!(self.scene.ir_arena.value(right), ValueData::Local(_)) {
                self.backtrace(method, right)
            } else {
                right
            };
            map.push((field.get_name(&self.scene.registry), self.object_value(value, visited, method)));
        }
        for index in 0..self.scene.ir_arena.stmts.len() {
            let stmt = StmtId::new(index as u32).expect("statement id is valid");
            if !self.stmt_owner.get(&stmt).map(|owner| owner == method).unwrap_or(false) {
                continue;
            }
            let StmtKind::Assign { left, right } = self.scene.ir_arena.stmt(stmt).kind else {
                continue;
            };
            let ValueData::InstanceFieldRef { base, field, .. } = self.scene.ir_arena.value(left) else {
                continue;
            };
            let Some(name) = field_name_of(self.scene, field) else {
                continue;
            };
            let Some(base_type) = value_type_id(self.scene, *base) else {
                continue;
            };
            let Some(base_class) = class_of_type(self.scene, base_type) else {
                continue;
            };
            if base_class.get_class_sig_id() != class_id {
                continue;
            }
            let value = if matches!(self.scene.ir_arena.value(right), ValueData::Local(_)) {
                self.backtrace(method, right)
            } else {
                right
            };
            if map.iter().any(|(key, _)| key == &name) {
                continue;
            }
            let entry = self.object_value(value, visited, method);
            map.push((name, entry));
        }
        visited.remove(&class_id);
        self.object_literals.insert(cache_key, map.clone());
        map
    }

    fn object_value(&mut self, value: ValueId, visited: &mut HashSet<i32>, method: &str) -> ObjValue {
        match self.scene.ir_arena.value(value).clone() {
            ValueData::NewExpr { class_type_id } => match class_of_type(self.scene, class_type_id) {
                Some(sub_class) => ObjValue::Nested(self.object_literal_map(&sub_class, visited, method)),
                None => ObjValue::Value(value),
            },
            _ => ObjValue::Value(value),
        }
    }

    pub(super) fn backtrace(&self, method: &str, value: ValueId) -> ValueId {
        let mut current = value;
        let mut guard = 0;
        loop {
            guard += 1;
            if guard > 32 {
                return current;
            }
            let ValueData::Local(_) = self.scene.ir_arena.value(current) else {
                return current;
            };
            let Some(stmt_id) = self.declaring_stmt_of(method, current, None) else {
                return current;
            };
            let StmtKind::Assign { right, .. } = self.scene.ir_arena.stmt(stmt_id).kind else {
                return current;
            };
            match self.scene.ir_arena.value(right) {
                ValueData::Local(_) => current = right,
                ValueData::ArrayRef { base, .. } if matches!(self.scene.ir_arena.value(*base), ValueData::Local(_)) => current = *base,
                _ => return right,
            }
        }
    }

    pub(super) fn build_tree(&mut self, class: &ArkClass, method: Option<&ArkMethod>, builder_root: bool) -> Option<BuiltTree> {
        let key = match method {
            Some(method) => TreeKey::Method(method_key(&self.scene.registry, method), builder_root),
            None => TreeKey::Class(class.get_class_sig_id()),
        };
        if self.building.contains(&key) {
            return None;
        }
        if let Some(cached) = self.trees.get(&key) {
            return Some(cached.clone());
        }
        self.building.insert(key.clone());
        let render = match method {
            Some(method) => Some(method.clone()),
            None => class.get_method_with_name(&self.scene.registry, BUILD_FUNCTION),
        };
        let current_method_key = render.as_ref().map(|render| method_key(&self.scene.registry, render)).unwrap_or_default();
        let mut builder = TreeBuilder::new(self, class.clone(), current_method_key);
        if let Some(method) = method {
            if builder_root {
                let node = new_typed_node(COMPONENT_BUILDER, ViewTreeNodeType::Builder);
                node.borrow_mut().signature_text = Some(signature_text_of_method(builder.ctx.scene, method));
                node.borrow_mut().builder = Some(method.get_name(&builder.ctx.scene.registry));
                builder.push(node);
            }
        }
        if let Some(render) = render {
            if let Some(cfg) = render.get_body().and_then(|body| body.get_cfg()) {
                builder.build_cfg(cfg);
            }
        }
        let built = BuiltTree {
            root: builder.root.clone()?,
            state_values: builder.state_values,
            contains_builder_param: builder.contains_builder_param,
        };
        self.building.remove(&key);
        self.trees.insert(key, built.clone());
        Some(built)
    }
}
