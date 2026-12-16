use crate::base::ir::{FieldRefData, InvokeExprData, LocalData, StmtId, StmtKind, ValueData, ValueId};
use crate::base::r#type::TypeData;
use crate::common::registry::Registry;
use crate::graph::ets_component::is_container_component;
use crate::graph::view_tree::{
    COMPONENT_BEHAVIOR, COMPONENT_BUILDER, COMPONENT_BUILDER_PARAM, COMPONENT_CUSTOMVIEW, COMPONENT_IF, COMPONENT_IF_BRANCH, COMPONENT_REPEAT, TransferValue, ViewTree, ViewTreeNode, ViewTreeNodeType,
    clone_subtree, new_typed_node,
};
use crate::model::ark_class::ArkClass;
use crate::model::ark_field::ArkField;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::{ClassSignature, MethodSignature};
use crate::scene::Scene;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

const CREATE_FUNCTION: &str = "create";
const BRANCH_FUNCTION: &str = "branch";
const POP_FUNCTION: &str = "pop";
const BUILD_FUNCTION: &str = "build";
const FOR_EACH: &str = "ForEach";
const LAZY_FOR_EACH: &str = "LazyForEach";

const STATE_DECORATORS: [&str; 15] = [
    "State",
    "Prop",
    "Link",
    "StorageProp",
    "StorageLink",
    "Provide",
    "Consume",
    "ObjectLink",
    "LocalStorageLink",
    "LocalStorageProp",
    "Local",
    "Param",
    "Event",
    "Provider",
    "Consumer",
];

const BEHAVIOR_KEYS: [&str; 7] = ["tabBar", "navDestination", "bindContextMenu", "bindMenu", "bindContentCover", "bindSheet", "bindPopup"];

const SPECIAL_CONTAINERS: [&str; 4] = [COMPONENT_IF, COMPONENT_IF_BRANCH, COMPONENT_CUSTOMVIEW, COMPONENT_REPEAT];

fn is_container(name: &str) -> bool {
    is_container_component(name) || SPECIAL_CONTAINERS.contains(&name) || name == COMPONENT_BUILDER
}

fn has_state_decorator(field: &ArkField) -> bool {
    field.get_decorators().iter().any(|decorator| STATE_DECORATORS.contains(&decorator.kind.as_str()))
}

fn has_decorator(field: &ArkField, kind: &str) -> bool {
    field.get_decorators().iter().any(|decorator| decorator.kind == kind)
}

fn has_method_decorator(method: &ArkMethod, kind: &str) -> bool {
    method.get_decorators().iter().any(|decorator| decorator.kind == kind || decorator.content == kind)
}

fn method_name_of(invoke: &InvokeExprData) -> Option<String> {
    invoke
        .method_name
        .clone()
        .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.clone()))
}

fn class_name_of(scene: &Scene, invoke: &InvokeExprData) -> Option<String> {
    let signature = invoke.signature.as_ref()?;
    let formal = if signature.declaring_class_sig_id > 0 {
        scene
            .registry
            .class_sig_canonicalizer
            .get(signature.declaring_class_sig_id as usize)
            .map(|class| class.class_name.clone())
    } else {
        None
    };
    let name = formal.filter(|name| !name.starts_with('%')).or_else(|| {
        signature
            .declaring_class_temp_sig_id
            .and_then(|temp_id| scene.registry.temp_class_sig_canonicalizer.get(temp_id as usize).map(|sig| sig.class_name.clone()))
    })?;
    if name.is_empty() || name.starts_with('%') {
        return None;
    }
    Some(name)
}

fn field_name_of(scene: &Scene, field: &FieldRefData) -> Option<String> {
    if field.field_sig_id >= 0 {
        scene.registry.field_sig_canonicalizer.get(field.field_sig_id as usize).map(|signature| signature.field_name.clone())
    } else {
        field
            .temp_field_sig_id
            .and_then(|temp_id| scene.registry.temp_field_sig_canonicalizer.get(temp_id as usize).map(|signature| signature.field_name.clone()))
    }
}

fn signature_text_of_class(scene: &Scene, class: &ArkClass) -> String {
    let file = scene.get_file(class.get_declaring_file_id());
    let project_name = file.as_ref().map(|file| file.get_project_name(&scene.registry)).unwrap_or_default();
    let file_name = file.as_ref().map(|file| file.get_name(&scene.registry)).unwrap_or_default();
    format!("@{project_name}/{file_name}: {}", class.get_name(&scene.registry))
}

fn signature_text_of_method(scene: &Scene, method: &ArkMethod) -> String {
    let declaring = method
        .get_declaring_class_id()
        .ge(&0)
        .then(|| scene.get_class(method.get_declaring_class_id()))
        .flatten()
        .map(|class| signature_text_of_class(scene, &class))
        .unwrap_or_default();
    format!("{declaring}.{}()", method.get_name(&scene.registry))
}

fn find_class_by_signature(scene: &Scene, class_sig_id: i32, temp_sig_id: Option<u32>) -> Option<ArkClass> {
    if class_sig_id >= 0 {
        if let Some(class) = scene.get_class(class_sig_id) {
            return Some(class);
        }
        if let Some(signature) = scene.registry.class_sig_canonicalizer.get(class_sig_id as usize) {
            if let Some(class) = find_class_by_signature_name(scene, &signature) {
                return Some(class);
            }
        }
    }
    let signature: ClassSignature = {
        let id = temp_sig_id?;
        scene.registry.temp_class_sig_canonicalizer.get(id as usize)?.clone()
    };
    find_class_by_signature_name(scene, &signature)
}

fn find_class_by_signature_name(scene: &Scene, signature: &ClassSignature) -> Option<ArkClass> {
    if let Some(namespace_id) = signature.declaring_namespace_sig_id {
        if let Some(namespace) = scene.get_namespace(namespace_id) {
            if let Some(class) = namespace.get_classes(&scene.registry).into_iter().find(|class| class.get_name(&scene.registry) == signature.class_name) {
                return Some(class);
            }
        }
    }
    find_class_by_name_in_file(scene, signature.declaring_file_sig_id, &signature.class_name)
}

fn find_class_by_name_in_file(scene: &Scene, file_sig_id: i32, name: &str) -> Option<ArkClass> {
    let file = scene.get_file(file_sig_id)?;
    let direct = file.get_classes(&scene.registry).into_iter().find(|class| class.get_name(&scene.registry) == name);
    if direct.is_some() {
        return direct;
    }
    for namespace in file.get_namespaces(&scene.registry) {
        if let Some(class) = namespace.get_classes(&scene.registry).into_iter().find(|class| class.get_name(&scene.registry) == name) {
            return Some(class);
        }
    }
    None
}

fn class_of_type(scene: &Scene, type_id: u32) -> Option<ArkClass> {
    match scene.registry.type_canonicalizer.get(type_id)? {
        TypeData::Class { class_sig_id, temp_sig_id, .. } => find_class_by_signature(scene, class_sig_id, temp_sig_id),
        TypeData::AliasType { original_type_id, .. } => class_of_type(scene, original_type_id),
        _ => None,
    }
}

fn find_method_of_invoke(scene: &Scene, invoke: &InvokeExprData) -> Option<ArkMethod> {
    if invoke.method_sig_id > 0 {
        if let Some(method) = scene.get_method(invoke.method_sig_id as u32) {
            return Some(method);
        }
    }
    let signature = invoke.signature.as_ref()?;
    find_method_by_signature(scene, signature)
}

fn find_method_of_type(scene: &Scene, type_id: u32) -> Option<ArkMethod> {
    let (method_sig_id, temp_sig_id) = match scene.registry.type_canonicalizer.get(type_id)? {
        TypeData::Function { method_sig_id, temp_sig_id, .. } | TypeData::Closure { method_sig_id, temp_sig_id, .. } => (method_sig_id, temp_sig_id),
        TypeData::AliasType { original_type_id, .. } => return find_method_of_type(scene, original_type_id),
        _ => return None,
    };
    if method_sig_id > 0 {
        if let Some(method) = scene.get_method(method_sig_id as u32) {
            return Some(method);
        }
    }
    let signature = temp_sig_id.and_then(|id| scene.registry.temp_method_sig_canonicalizer.get(id as usize))?;
    find_method_by_signature(scene, &signature)
}

fn signature_namespace(scene: &Scene, signature: &MethodSignature) -> Option<i32> {
    if signature.declaring_class_sig_id >= 0 {
        if let Some(class_signature) = scene.registry.class_sig_canonicalizer.get(signature.declaring_class_sig_id as usize) {
            if let Some(namespace) = class_signature.declaring_namespace_sig_id {
                return Some(namespace);
            }
        }
    }
    signature
        .declaring_class_temp_sig_id
        .and_then(|id| scene.registry.temp_class_sig_canonicalizer.get(id as usize))
        .and_then(|class_signature| class_signature.declaring_namespace_sig_id)
}

fn method_namespace(scene: &Scene, method: &ArkMethod) -> Option<i32> {
    scene.get_class(method.get_declaring_class_id()).and_then(|class| class.get_declaring_namespace_sig_id())
}

fn find_method_by_signature(scene: &Scene, signature: &MethodSignature) -> Option<ArkMethod> {
    let name = signature.method_sub_signature.method_name.clone();
    let class = find_class_by_signature(scene, signature.declaring_class_sig_id, signature.declaring_class_temp_sig_id);
    if let Some(class) = &class {
        if let Some(method) = class.get_method_with_name(&scene.registry, &name) {
            return Some(method);
        }
    }
    let preferred_namespace = signature_namespace(scene, signature);
    if let Some(namespace) = preferred_namespace {
        if let Some(method) = scene
            .get_methods()
            .into_iter()
            .filter(|method| method.get_name(&scene.registry) == name)
            .rfind(|method| method_namespace(scene, method) == Some(namespace))
        {
            return Some(method);
        }
    }
    let mut fallback: Option<ArkMethod> = None;
    for method in scene.get_methods() {
        if method.get_name(&scene.registry) != name {
            continue;
        }
        if let (Some(target), Some(candidate)) = (&class, scene.get_class(method.get_declaring_class_id())) {
            if candidate.get_declaring_file_id() != target.get_declaring_file_id() {
                continue;
            }
        }
        fallback = Some(method);
    }
    fallback
}

fn find_method_by_name(scene: &Scene, class: &ArkClass, name: &str) -> Option<ArkMethod> {
    if let Some(method) = class.get_method_with_name(&scene.registry, name) {
        return Some(method);
    }
    if let Some(namespace_id) = class.get_declaring_namespace_sig_id() {
        if let Some(namespace) = scene.get_namespace(namespace_id) {
            for candidate in namespace.get_classes(&scene.registry) {
                if let Some(method) = candidate.get_method_with_name(&scene.registry, name) {
                    return Some(method);
                }
            }
        }
    }
    let file_id = class.get_declaring_file_id();
    let mut fallback: Option<ArkMethod> = None;
    for method in scene.get_methods() {
        if method.get_name(&scene.registry) != name {
            continue;
        }
        let declaring = match scene.get_class(method.get_declaring_class_id()) {
            Some(declaring) => declaring,
            None => continue,
        };
        if declaring.get_declaring_file_id() != file_id {
            continue;
        }
        fallback = Some(method);
    }
    fallback.or_else(|| scene.get_methods().into_iter().rfind(|method| method.get_name(&scene.registry) == name))
}

fn value_type_id(scene: &Scene, value: ValueId) -> Option<u32> {
    match scene.ir_arena.value(value) {
        ValueData::Local(local) => Some(local.type_id),
        ValueData::ParameterRef { param_type_id, .. } => Some(*param_type_id),
        ValueData::NewExpr { class_type_id } => Some(*class_type_id),
        ValueData::GlobalRef { reference: Some(reference), .. } => value_type_id(scene, *reference),
        _ => None,
    }
}

fn value_name(scene: &Scene, value: ValueId) -> String {
    match scene.ir_arena.value(value) {
        ValueData::Local(local) => local.name.clone(),
        ValueData::GlobalRef { name, .. } => name.clone(),
        _ => String::new(),
    }
}

fn method_key(reg: &Registry, method: &ArkMethod) -> String {
    format!("{}#{}#{}", method.get_declaring_class_id(), method.get_name(reg), method.get_method_sig_id().unwrap_or(0))
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum TreeKey {
    Class(i32),
    Method(String, bool),
}

#[derive(Clone)]
struct BuiltTree {
    root: Rc<std::cell::RefCell<ViewTreeNode>>,
    state_values: HashMap<String, HashSet<String>>,
    contains_builder_param: bool,
}

#[derive(Clone)]
enum ObjValue {
    Value(ValueId),
    Nested(Vec<(String, ObjValue)>),
}

struct BuildContext<'s> {
    scene: &'s Scene,
    trees: HashMap<TreeKey, BuiltTree>,
    building: HashSet<TreeKey>,
    stmt_state: HashMap<(i32, StmtId), HashSet<String>>,
    computing_stmts: HashSet<(i32, StmtId)>,
    method_state: HashMap<String, HashSet<String>>,
    computing_methods: HashSet<String>,
    object_literals: HashMap<(i32, String), Vec<(String, ObjValue)>>,
    state_fields: HashMap<i32, HashSet<String>>,
    local_decl: HashMap<ValueId, StmtId>,
    assigns_of: HashMap<ValueId, Vec<StmtId>>,
    stmt_owner: HashMap<StmtId, String>,
    local_defs: HashMap<(String, String), Vec<StmtId>>,
    cfg_owner: HashMap<u32, String>,
}

impl<'s> BuildContext<'s> {
    fn new(scene: &'s Scene) -> Self {
        let mut local_decl: HashMap<ValueId, StmtId> = HashMap::new();
        let mut assigns_of: HashMap<ValueId, Vec<StmtId>> = HashMap::new();
        let mut stmt_owner: HashMap<StmtId, String> = HashMap::new();
        let mut local_defs: HashMap<(String, String), Vec<StmtId>> = HashMap::new();
        let mut cfg_owner: HashMap<u32, String> = HashMap::new();
        for method in scene.get_methods() {
            let key = method_key(&scene.registry, &method);
            let Some(cfg_id) = method.get_body().and_then(|body| body.get_cfg()) else {
                continue;
            };
            let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
                continue;
            };
            cfg_owner.entry(cfg_id).or_insert_with(|| key.clone());
            for block in &cfg.blocks {
                for &stmt in &block.stmts {
                    stmt_owner.entry(stmt).or_insert_with(|| key.clone());
                    if let StmtKind::Assign { left, .. } = scene.ir_arena.stmt(stmt).kind {
                        if let ValueData::Local(local) = scene.ir_arena.value(left) {
                            local_defs.entry((key.clone(), local.name.clone())).or_default().push(stmt);
                        }
                    }
                }
            }
        }
        for (index, stmt) in scene.ir_arena.stmts.iter().enumerate() {
            if let StmtKind::Assign { left, .. } = stmt.kind {
                if matches!(scene.ir_arena.value(left), ValueData::Local(_)) {
                    local_decl.entry(left).or_insert(index as StmtId);
                    assigns_of.entry(left).or_default().push(index as StmtId);
                }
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

    fn state_fields_of(&mut self, class: &ArkClass) -> HashSet<String> {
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

    fn declaring_stmt_of(&self, method: &str, value: ValueId, at: Option<StmtId>) -> Option<StmtId> {
        let ValueData::Local(local) = self.scene.ir_arena.value(value) else {
            return None;
        };
        let _ = at;
        if let Some(defs) = self.local_defs.get(&(method.to_string(), local.name.clone())) {
            if let Some(stmt) = defs.first() {
                return Some(*stmt);
            }
        }
        if let Some(stmt) = local.declaring_stmt {
            return Some(stmt);
        }
        self.local_decl.get(&value).copied()
    }

    fn find_arrow_method(&self, class: &ArkClass, name: &str) -> Option<ArkMethod> {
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

    fn stmt_state_values(&mut self, class: &ArkClass, method: &str, stmt: StmtId, whole_method: bool) -> HashSet<String> {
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
        for value in values {
            self.value_state_values(class, &state_fields, method, value, &mut uses, whole_method, Some(stmt));
        }
        self.computing_stmts.remove(&cache_key);
        if !whole_method {
            self.stmt_state.insert(cache_key, uses.clone());
        }
        uses
    }

    #[allow(clippy::too_many_arguments)]
    fn value_state_values(&mut self, class: &ArkClass, state_fields: &HashSet<String>, method: &str, value: ValueId, uses: &mut HashSet<String>, whole_method: bool, at: Option<StmtId>) {
        let data = self.scene.ir_arena.value(value).clone();
        match data {
            ValueData::InstanceFieldRef { field, .. } => {
                if let Some(name) = field_name_of(self.scene, &field) {
                    if state_fields.contains(&name) {
                        uses.insert(name);
                    }
                }
            }
            ValueData::ArrayRef { base, index } => {
                self.value_state_values(class, state_fields, method, base, uses, whole_method, at);
                self.value_state_values(class, state_fields, method, index, uses, whole_method, at);
            }
            ValueData::InstanceInvokeExpr { base, invoke } => {
                self.value_state_values(class, state_fields, method, base, uses, whole_method, at);
                for arg in &invoke.args {
                    self.value_state_values(class, state_fields, method, *arg, uses, whole_method, at);
                }
                self.method_state_values(class, invoke.signature.as_ref(), uses);
            }
            ValueData::StaticInvokeExpr { invoke } => {
                for arg in &invoke.args {
                    self.value_state_values(class, state_fields, method, *arg, uses, whole_method, at);
                }
            }
            ValueData::PtrInvokeExpr { ptr, invoke } => {
                self.value_state_values(class, state_fields, method, ptr, uses, whole_method, at);
                for arg in &invoke.args {
                    self.value_state_values(class, state_fields, method, *arg, uses, whole_method, at);
                }
            }
            ValueData::ConditionExpr { binop } | ValueData::NormalBinopExpr { binop } => {
                self.value_state_values(class, state_fields, method, binop.op1, uses, whole_method, at);
                self.value_state_values(class, state_fields, method, binop.op2, uses, whole_method, at);
            }
            ValueData::Local(local) => {
                self.local_state_values(class, state_fields, method, value, &local, uses, whole_method, at);
            }
            ValueData::GlobalRef { name, reference, .. } => {
                if let Some(reference) = reference {
                    self.value_state_values(class, state_fields, method, reference, uses, whole_method, at);
                } else if name.starts_with("%AM") || name.contains("$build") {
                    if let Some(arrow) = self.find_arrow_method(class, &name) {
                        self.method_state_by_method(class, arrow, uses);
                    }
                }
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn local_state_values(
        &mut self,
        class: &ArkClass,
        state_fields: &HashSet<String>,
        method: &str,
        local_value: ValueId,
        local: &LocalData,
        uses: &mut HashSet<String>,
        whole_method: bool,
        at: Option<StmtId>,
    ) {
        if local.name == "this" {
            return;
        }
        if let Some(method) = find_method_of_type(self.scene, local.type_id) {
            self.method_state_by_method(class, method, uses);
            return;
        }
        self.object_used_state_values(class, state_fields, method, local.type_id, uses, at);
        if local.name.starts_with("%AM") || local.name.contains("$build") {
            if let Some(arrow) = self.find_arrow_method(class, &local.name) {
                self.method_state_by_method(class, arrow, uses);
                return;
            }
        }
        let declaring = self.declaring_stmt_of(method, local_value, at);
        if let Some(stmt) = declaring {
            if let StmtKind::Assign { right, .. } = self.scene.ir_arena.stmt(stmt).kind.clone() {
                let reference_name = match self.scene.ir_arena.value(right) {
                    ValueData::InstanceFieldRef { field, .. } => field_name_of(self.scene, field),
                    _ => None,
                };
                if let Some(name) = reference_name {
                    if let Some(target) = find_method_by_name(self.scene, class, &name) {
                        self.method_state_by_method(class, target, uses);
                    }
                }
            }
            if !whole_method {
                let nested = self.stmt_state_values(class, method, stmt, whole_method);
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

    fn method_stmts(&self, method: &ArkMethod) -> Option<Vec<StmtId>> {
        let body = method.get_body()?;
        let cfg_id = body.get_cfg()?;
        let cfg = self.scene.cfgs.get(cfg_id as usize)?;
        Some(cfg.blocks.iter().flat_map(|block| block.stmts.iter().copied()).collect())
    }

    fn object_used_state_values(&mut self, class: &ArkClass, state_fields: &HashSet<String>, method: &str, type_id: u32, uses: &mut HashSet<String>, at: Option<StmtId>) {
        let Some(object_class) = class_of_type(self.scene, type_id) else {
            return;
        };
        let map = self.object_literal_map(&object_class, &mut HashSet::new(), method);
        let mut pending: Vec<ObjValue> = map.into_iter().map(|(_, value)| value).collect();
        while let Some(value) = pending.pop() {
            match value {
                ObjValue::Nested(inner) => pending.extend(inner.into_iter().map(|(_, value)| value)),
                ObjValue::Value(value_id) => {
                    let data = self.scene.ir_arena.value(value_id).clone();
                    match data {
                        ValueData::InstanceFieldRef { base, field, .. } => {
                            self.value_state_values(class, state_fields, method, base, uses, false, at);
                            if let Some(name) = field_name_of(self.scene, &field) {
                                if state_fields.contains(&name) {
                                    uses.insert(name);
                                }
                            }
                        }
                        ValueData::NormalBinopExpr { binop } | ValueData::ConditionExpr { binop } => {
                            self.value_state_values(class, state_fields, method, binop.op1, uses, false, at);
                            self.value_state_values(class, state_fields, method, binop.op2, uses, false, at);
                        }
                        _ => self.value_state_values(class, state_fields, method, value_id, uses, false, at),
                    }
                }
            }
        }
    }

    fn object_literal_map(&mut self, class: &ArkClass, visited: &mut HashSet<i32>, method: &str) -> Vec<(String, ObjValue)> {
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
            let StmtKind::Assign { right, .. } = self.scene.ir_arena.stmt(stmt_id).kind.clone() else {
                continue;
            };
            let value = if matches!(self.scene.ir_arena.value(right), ValueData::Local(_)) {
                self.backtrace(method, right)
            } else {
                right
            };
            map.push((field.get_name(&self.scene.registry), self.object_value(value, visited, method)));
        }
        {
            for stmt in 0..self.scene.ir_arena.stmts.len() as StmtId {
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

    fn backtrace(&self, method: &str, value: ValueId) -> ValueId {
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

    fn build_tree(&mut self, class: &ArkClass, method: Option<&ArkMethod>, builder_root: bool) -> Option<BuiltTree> {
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

struct TreeBuilder<'a, 's> {
    ctx: &'a mut BuildContext<'s>,
    render_class: ArkClass,
    current_method_key: String,
    stack: Vec<Rc<std::cell::RefCell<ViewTreeNode>>>,
    root: Option<Rc<std::cell::RefCell<ViewTreeNode>>>,
    state_values: HashMap<String, HashSet<String>>,
    contains_builder_param: bool,
}

impl<'a, 's> TreeBuilder<'a, 's> {
    fn new(ctx: &'a mut BuildContext<'s>, render_class: ArkClass, current_method_key: String) -> Self {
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

    fn push(&mut self, node: Rc<std::cell::RefCell<ViewTreeNode>>) {
        let parent = self.parent();
        node.borrow_mut().parent = parent.clone();
        self.stack.push(node.clone());
        match parent {
            None => self.root = Some(node),
            Some(parent) => parent.borrow_mut().children.push(node),
        }
    }

    fn pop(&mut self) {
        self.stack.pop();
    }

    fn top(&self) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        self.stack.last().cloned()
    }

    fn parent(&mut self) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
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

    fn build_cfg(&mut self, cfg_id: u32) {
        let Some(cfg) = self.ctx.scene.cfgs.get(cfg_id as usize) else {
            return;
        };
        let previous_method_key = self.current_method_key.clone();
        if let Some(owner) = self.ctx.cfg_owner.get(&cfg_id) {
            self.current_method_key = owner.clone();
        }
        let blocks: Vec<Vec<StmtId>> = cfg.blocks.iter().map(|block| block.stmts.clone()).collect();
        let mut local2node: HashMap<ValueId, Rc<std::cell::RefCell<ViewTreeNode>>> = HashMap::new();
        for stmts in blocks {
            for stmt in stmts {
                match self.ctx.scene.ir_arena.stmt(stmt).kind.clone() {
                    StmtKind::Assign { left, right } => {
                        self.parse_assign(&mut local2node, stmt, left, right);
                    }
                    StmtKind::Invoke { invoke_expr } => {
                        self.parse_invoke_stmt(&mut local2node, stmt, invoke_expr);
                    }
                    _ => {}
                }
            }
        }
        self.current_method_key = previous_method_key;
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
        let current = self.top();
        if let Some(current) = current {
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
        if let Some(&values) = invoke.args.first() {
            let method_key = self.current_method_key.clone();
            if let Some(declaring_stmt) = self.ctx.declaring_stmt_of(&method_key, values, Some(stmt)) {
                let class = self.render_class.clone();
                let fields = self.ctx.stmt_state_values(&class, &method_key, declaring_stmt, false);
                for field in fields {
                    self.add_state_value(&field, &node);
                }
            }
        }
        if let Some(&builder) = invoke.args.get(1) {
            if let Some(method) = value_type_id(self.ctx.scene, builder).and_then(|type_id| find_method_of_type(self.ctx.scene, type_id)) {
                if let Some(cfg) = method.get_body().and_then(|body| body.get_cfg()) {
                    self.build_cfg(cfg);
                }
            } else {
                let name = value_name(self.ctx.scene, builder);
                let mut fallback: Option<ArkMethod> = None;
                for method in self.ctx.scene.get_methods() {
                    if method.get_name(&self.ctx.scene.registry) == name {
                        fallback = Some(method);
                    }
                }
                if let Some(method) = fallback {
                    if let Some(cfg) = method.get_body().and_then(|body| body.get_cfg()) {
                        self.build_cfg(cfg);
                    }
                }
            }
        }
        Some(node)
    }

    fn repeat_creation(&mut self, stmt: StmtId, invoke: &InvokeExprData) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        let node = self.add_system_component_node(COMPONENT_REPEAT);
        if let Some(&arg) = invoke.args.first() {
            let method_key = self.current_method_key.clone();
            if let Some(declaring_stmt) = self.ctx.declaring_stmt_of(&method_key, arg, Some(stmt)) {
                let class = self.render_class.clone();
                let fields = self.ctx.stmt_state_values(&class, &method_key, declaring_stmt, false);
                for field in fields {
                    self.add_state_value(&field, &node);
                }
            }
        }
        Some(node)
    }

    fn water_flow_creation(&mut self, invoke: &InvokeExprData) -> Option<Rc<std::cell::RefCell<ViewTreeNode>>> {
        let node = self.add_system_component_node("WaterFlow");
        let Some(&object) = invoke.args.first() else {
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
        let &temp = invoke.args.first()?;
        let mut arg: Option<ValueId> = None;
        if let Some(stmts) = self.ctx.assigns_of.get(&temp).cloned() {
            for used in stmts {
                let StmtKind::Assign { right, .. } = self.ctx.scene.ir_arena.stmt(used).kind.clone() else {
                    continue;
                };
                if let ValueData::InstanceInvokeExpr { invoke: constructor, .. } = self.ctx.scene.ir_arena.value(right) {
                    if method_name_of(constructor).as_deref() == Some("constructor") {
                        arg = constructor.args.first().copied();
                        break;
                    }
                }
            }
        }
        let mut builder_method: Option<ArkMethod> = None;
        if let Some(&builder) = invoke.args.get(1) {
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

    fn prefer_namespace_builder(&self, method: ArkMethod) -> ArkMethod {
        let Some(namespace_id) = self.render_class.get_declaring_namespace_sig_id() else {
            return method;
        };
        if method_namespace(self.ctx.scene, &method) == Some(namespace_id) {
            return method;
        }
        let name = method.get_name(&self.ctx.scene.registry);
        if let Some(namespace) = self.ctx.scene.get_namespace(namespace_id) {
            for class in namespace.get_classes(&self.ctx.scene.registry) {
                if let Some(candidate) = class.get_method_with_name(&self.ctx.scene.registry, &name) {
                    if has_method_decorator(&candidate, COMPONENT_BUILDER) {
                        return candidate;
                    }
                }
            }
        }
        method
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
                for node_name in nodes {
                    self.state_values.entry(field.clone()).or_default().insert(node_name.clone());
                }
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
            if let Some(type_id) = value_type_id(self.ctx.scene, arg) {
                let render_class = self.render_class.clone();
                let state_fields = self.ctx.state_fields_of(&render_class);
                let method_key = self.current_method_key.clone();
                let mut uses: HashSet<String> = HashSet::new();
                self.ctx.object_used_state_values(&render_class, &state_fields, &method_key, type_id, &mut uses, None);
                let mut names: Vec<String> = uses.into_iter().collect();
                names.sort();
                for name in names {
                    self.add_state_value(&name, &node);
                }
            }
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
            let method_name = method_name_of(invoke).unwrap_or_default();
            if component.borrow().name == COMPONENT_REPEAT && method_name == "each" {
                if let Some(&arg) = invoke.args.first() {
                    if let Some(method) = value_type_id(self.ctx.scene, arg).and_then(|type_id| find_method_of_type(self.ctx.scene, type_id)) {
                        if let Some(cfg) = method.get_body().and_then(|body| body.get_cfg()) {
                            self.build_cfg(cfg);
                        }
                    }
                }
                self.pop();
            } else {
                self.add_stmt_to_node(&component, local2node, stmt);
            }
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
                ValueData::StaticInvokeExpr { invoke } => Some((0, invoke, false)),
                _ => None,
            },
            StmtKind::Invoke { invoke_expr } => match self.ctx.scene.ir_arena.value(invoke_expr).clone() {
                ValueData::InstanceInvokeExpr { base, invoke } => Some((base, invoke, true)),
                ValueData::StaticInvokeExpr { invoke } => Some((0, invoke, false)),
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
        let relation_values: Vec<u32> = invoke.args.clone();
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
                let first = invoke.args.first()?;
                let boolean = value_type_id(self.ctx.scene, *first)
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
        let arg = *invoke.args.get(index)?;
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
            if let Some(anonymous) = value_type_id(self.ctx.scene, arg).and_then(|type_id| class_of_type(self.ctx.scene, type_id)) {
                let method_key = self.current_method_key.clone();
                for (field_name, value) in self.ctx.object_literal_map(&anonymous, &mut HashSet::new(), &method_key) {
                    self.parse_object_literal_field(&field_name, value, target, &mut transfer);
                }
            }
        }
        if let Some(builder) = builder {
            for field in target.get_fields(&self.ctx.scene.registry) {
                if has_decorator(&field, COMPONENT_BUILDER_PARAM) {
                    transfer.push((field.get_name(&self.ctx.scene.registry), TransferValue::Builder(builder.get_name(&self.ctx.scene.registry))));
                }
            }
        }
        transfer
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
                } else if let Some(method) = find_method_by_name(self.ctx.scene, &self.render_class, &local.name) {
                    Some(method)
                } else {
                    let declaring = local.declaring_stmt.or_else(|| self.ctx.local_decl.get(&value).copied());
                    match declaring.map(|stmt| self.ctx.scene.ir_arena.stmt(stmt).kind.clone()) {
                        Some(StmtKind::Assign { right, .. }) => self.builder_method_of_reference(right),
                        _ => self.ctx.find_arrow_method(&self.render_class, &local.name),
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
            if let Some(candidate) = find_method_of_invoke(self.ctx.scene, &invoke) {
                if has_method_decorator(&candidate, COMPONENT_BUILDER) {
                    return Some(candidate);
                }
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

pub fn build_view_tree(scene: &Scene, class: &ArkClass) -> ViewTree {
    let mut ctx = BuildContext::new(scene);
    finish(ctx.build_tree(class, None, false))
}

pub fn build_view_tree_for_class(scene: &Scene, class: &ArkClass) -> ViewTree {
    build_view_tree(scene, class)
}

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
