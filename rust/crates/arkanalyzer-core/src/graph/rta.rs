use crate::base::ir::{StmtKind, ValueData};
use crate::base::r#type::TypeData;
use crate::common::consts::{INSTANCE_INIT_METHOD_NAME, STATIC_INIT_METHOD_NAME};
use crate::common::ts_const::CONSTRUCTOR_NAME;
use crate::graph::call_graph::{CallEdgeKind, CallGraph, CallGraphNodeKind, build_call_graph};
use crate::model::ark_class::class_category;
use crate::scene::Scene;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RtaEdge {
    pub caller: i32,
    pub callee: i32,
    pub stmt: u32,
}

#[derive(Clone, Debug, Default)]
pub struct RtaResult {
    pub instantiated_classes: Vec<String>,
    pub virtual_edges: Vec<RtaEdge>,
}

impl RtaResult {
    pub fn has_virtual_edge(&self, caller: i32, callee: i32) -> bool {
        self.virtual_edges.iter().any(|edge| edge.caller == caller && edge.callee == callee)
    }
}

#[derive(Clone, Debug)]
pub struct RtaOptions {
    pub entries: Vec<i32>,
    pub whole_project: bool,
}

impl RtaOptions {
    pub fn whole_project() -> Self {
        Self {
            entries: Vec::new(),
            whole_project: true,
        }
    }

    pub fn from_entries(entries: Vec<i32>) -> Self {
        Self { entries, whole_project: false }
    }
}

#[derive(Clone, Debug, Default)]
pub struct RtaOutcome {
    pub call_graph: CallGraph,
    pub result: RtaResult,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum ClassKey {
    Real(i32),
    Temp(u32),
}

#[derive(Clone, Debug)]
struct BaseRef {
    key: Option<ClassKey>,
    name: String,
}

#[derive(Clone, Debug, Default)]
struct ClassInfo {
    names: HashMap<ClassKey, String>,
    categories: HashMap<ClassKey, u32>,
    bases_of: HashMap<ClassKey, Vec<BaseRef>>,
    children_of: HashMap<ClassKey, Vec<ClassKey>>,
    methods: HashMap<ClassKey, HashMap<String, Vec<(i32, usize)>>>,
    abstract_methods: HashSet<i32>,
    temp_to_real: HashMap<u32, ClassKey>,
    array_classes: Vec<ClassKey>,
}

struct PendingDispatch {
    caller: i32,
    declared: i32,
    stmt: u32,
    target_class: ClassKey,
    target_sig: i32,
}

fn class_name_of_type(scene: &Scene, type_id: u32) -> Option<String> {
    let TypeData::Class { class_sig_id, temp_sig_id, .. } = scene.registry.type_canonicalizer.get(type_id)? else {
        return None;
    };
    if let Some(temp_id) = temp_sig_id {
        if let Some(signature) = scene.registry.temp_class_sig_canonicalizer.get(temp_id as usize) {
            return Some(signature.class_name.clone());
        }
    }
    if class_sig_id > 0 {
        return scene.registry.class_sig_canonicalizer.get(class_sig_id as usize).map(|signature| signature.class_name.clone());
    }
    None
}

fn class_key_of_type(scene: &Scene, type_id: u32) -> Option<ClassKey> {
    let TypeData::Class { class_sig_id, temp_sig_id, .. } = scene.registry.type_canonicalizer.get(type_id)? else {
        return None;
    };
    if let Some(temp_id) = temp_sig_id {
        return Some(ClassKey::Temp(temp_id));
    }
    if class_sig_id > 0 {
        return Some(ClassKey::Real(class_sig_id));
    }
    None
}

fn class_key_of_class(class: &crate::model::ark_class::ArkClass) -> Option<ClassKey> {
    if class.class_sig_id > 0 {
        return Some(ClassKey::Real(class.class_sig_id));
    }
    None
}

fn base_name_of(heritage_name: &str) -> &str {
    match heritage_name.find('<') {
        Some(index) => &heritage_name[..index],
        None => heritage_name,
    }
}

fn is_constructor_like(method_name: &str) -> bool {
    method_name == CONSTRUCTOR_NAME || method_name == INSTANCE_INIT_METHOD_NAME || method_name == STATIC_INIT_METHOD_NAME
}

fn is_sdk_method(scene: &Scene, method_id: i32) -> bool {
    let Some(method) = scene.get_method(method_id as u32) else {
        return false;
    };
    let Some(class) = scene.get_class(method.declaring_class_id) else {
        return false;
    };
    class.declaring_file_id < scene.registry.first_project_file_sig_id()
}

fn normalize_key(info: &ClassInfo, key: ClassKey) -> ClassKey {
    match key {
        ClassKey::Temp(id) => *info.temp_to_real.get(&id).unwrap_or(&key),
        ClassKey::Real(_) => key,
    }
}

fn callee_identity(scene: &Scene, info: &ClassInfo, sig_id: i32) -> Option<(ClassKey, String, usize)> {
    let signature = scene.registry.method_sig_canonicalizer.get(sig_id as usize)?;
    let key = if let Some(temp_id) = signature.declaring_class_temp_sig_id {
        normalize_key(info, ClassKey::Temp(temp_id))
    } else if signature.declaring_class_sig_id > 0 {
        ClassKey::Real(signature.declaring_class_sig_id)
    } else {
        return None;
    };
    Some((key, signature.method_sub_signature.method_name.clone(), signature.method_sub_signature.parameters.len()))
}

#[allow(clippy::too_many_arguments)]
fn resolve_base(
    by_name: &HashMap<String, Vec<ClassKey>>,
    ns_of: &HashMap<ClassKey, Option<i32>>,
    file_of: &HashMap<ClassKey, i32>,
    ns_names: &HashMap<i32, String>,
    current_ns: Option<i32>,
    current_file: i32,
    ns_hint: Option<&str>,
    short_name: &str,
) -> Option<ClassKey> {
    let candidates = by_name.get(short_name)?;
    if candidates.len() == 1 {
        return Some(candidates[0]);
    }
    let mut filtered: Vec<ClassKey> = candidates.clone();
    if let Some(hint) = ns_hint {
        filtered.retain(|key| {
            ns_of
                .get(key)
                .and_then(|namespace| *namespace)
                .and_then(|namespace| ns_names.get(&namespace))
                .map(|name| name == hint)
                .unwrap_or(false)
        });
    }
    if filtered.len() > 1 {
        if let Some(namespace) = current_ns {
            let same_namespace: Vec<ClassKey> = filtered.iter().copied().filter(|key| ns_of.get(key) == Some(&Some(namespace))).collect();
            if same_namespace.len() == 1 {
                return Some(same_namespace[0]);
            }
            if !same_namespace.is_empty() {
                filtered = same_namespace;
            }
        }
    }
    if filtered.len() > 1 {
        let same_file: Vec<ClassKey> = filtered.iter().copied().filter(|key| file_of.get(key) == Some(&current_file)).collect();
        if same_file.len() == 1 {
            return Some(same_file[0]);
        }
    }
    if filtered.len() == 1 { Some(filtered[0]) } else { None }
}

fn build_class_info(scene: &Scene) -> ClassInfo {
    let mut info = ClassInfo::default();
    let mut ns_names: HashMap<i32, String> = HashMap::new();
    for namespace in scene.get_namespaces() {
        ns_names.insert(namespace.get_namespace_sig_id(), namespace.get_name(&scene.registry));
    }
    let mut classes = scene.get_all_classes();
    for file in scene.get_sdk_files() {
        classes.extend(file.get_classes(&scene.registry));
    }
    let mut by_name: HashMap<String, Vec<ClassKey>> = HashMap::new();
    let mut ns_of: HashMap<ClassKey, Option<i32>> = HashMap::new();
    let mut file_of: HashMap<ClassKey, i32> = HashMap::new();
    let mut metas: Vec<(ClassKey, String, Option<i32>, i32)> = Vec::new();
    for class in &classes {
        let Some(key) = class_key_of_class(class) else {
            continue;
        };
        let name = class.get_name(&scene.registry);
        by_name.entry(name.clone()).or_default().push(key);
        info.names.insert(key, name.clone());
        info.categories.insert(key, class.get_category());
        ns_of.insert(key, class.declaring_namespace_sig_id);
        file_of.insert(key, class.declaring_file_id);
        metas.push((key, name, class.declaring_namespace_sig_id, class.declaring_file_id));
    }
    let mut identity_by_qname: HashMap<String, ClassKey> = HashMap::new();
    let mut identity_by_short_file: HashMap<(String, i32), ClassKey> = HashMap::new();
    for (key, name, namespace, file) in &metas {
        identity_by_short_file.entry((name.clone(), *file)).or_insert(*key);
        if let Some(namespace_id) = namespace {
            if let Some(namespace_name) = ns_names.get(namespace_id) {
                identity_by_qname.entry(format!("{}.{}", namespace_name, name)).or_insert(*key);
            }
        }
    }
    for temp_id in 0..scene.registry.temp_class_sig_canonicalizer.len() {
        let Some(signature) = scene.registry.temp_class_sig_canonicalizer.get(temp_id) else {
            continue;
        };
        let short_name = match signature.class_name.rfind('.') {
            Some(dot) => &signature.class_name[dot + 1..],
            None => signature.class_name.as_str(),
        };
        let resolved = identity_by_qname
            .get(&signature.class_name)
            .copied()
            .or_else(|| identity_by_short_file.get(&(short_name.to_string(), signature.declaring_file_sig_id)).copied());
        if let Some(real) = resolved {
            info.temp_to_real.insert(temp_id as u32, real);
        }
    }
    let sdk_boundary = scene.registry.first_project_file_sig_id();
    for (key, name, _, file) in &metas {
        if name == "Array" && *file < sdk_boundary {
            info.array_classes.push(*key);
        }
    }
    info.array_classes.sort();
    info.array_classes.dedup();
    for (key, _, _, _) in &metas {
        let Some(class) = scene.get_class(match key {
            ClassKey::Real(id) => *id,
            ClassKey::Temp(_) => continue,
        }) else {
            continue;
        };
        let current_ns = *ns_of.get(key).unwrap_or(&None);
        let current_file = *file_of.get(key).unwrap_or(&-1);
        for heritage_name in class.heritage_classes.keys() {
            let trimmed = base_name_of(heritage_name);
            if trimmed.is_empty() {
                continue;
            }
            let (ns_hint, short_name) = match trimmed.rfind('.') {
                Some(dot) => (Some(trimmed[..dot].to_string()), &trimmed[dot + 1..]),
                None => (None, trimmed),
            };
            let resolved = resolve_base(&by_name, &ns_of, &file_of, &ns_names, current_ns, current_file, ns_hint.as_deref(), short_name);
            if let Some(base_key) = resolved {
                info.children_of.entry(base_key).or_default().push(*key);
            }
            info.bases_of.entry(*key).or_default().push(BaseRef {
                key: resolved,
                name: short_name.to_string(),
            });
        }
        for method in class.get_methods(&scene.registry, true) {
            let Some(sig_id) = method.get_method_sig_id() else {
                continue;
            };
            let name = method.get_name(&scene.registry);
            let arity = scene
                .registry
                .method_sig_canonicalizer
                .get(sig_id as usize)
                .map(|signature| signature.method_sub_signature.parameters.len())
                .unwrap_or(0);
            if method.base.is_abstract() {
                info.abstract_methods.insert(sig_id as i32);
            }
            info.methods.entry(*key).or_default().entry(name).or_default().push((sig_id as i32, arity));
        }
    }
    info
}

fn extends_or_implements(candidate: ClassKey, base: ClassKey, info: &ClassInfo) -> bool {
    if candidate == base {
        return true;
    }
    let base_name = info.names.get(&base).cloned();
    let mut stack = vec![candidate];
    let mut visited: HashSet<ClassKey> = HashSet::new();
    while let Some(current) = stack.pop() {
        if !visited.insert(current) {
            continue;
        }
        let Some(bases) = info.bases_of.get(&current) else {
            continue;
        };
        for base_ref in bases {
            match base_ref.key {
                Some(key) => {
                    if key == base {
                        return true;
                    }
                    stack.push(key);
                }
                None => {
                    if let Some(name) = &base_name {
                        if &base_ref.name == name {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

fn compute_descendants(base: ClassKey, info: &ClassInfo) -> Vec<ClassKey> {
    let mut out = vec![base];
    let mut seen: HashSet<ClassKey> = HashSet::new();
    seen.insert(base);
    let mut head = 0;
    while head < out.len() {
        let current = out[head];
        head += 1;
        let Some(children) = info.children_of.get(&current) else {
            continue;
        };
        for child in children {
            if seen.insert(*child) {
                out.push(*child);
            }
        }
    }
    for candidate in info.bases_of.keys() {
        if out.contains(candidate) {
            continue;
        }
        if extends_or_implements(*candidate, base, info) {
            out.push(*candidate);
        }
    }
    out.sort();
    out
}

fn instantiations_in_method(scene: &Scene, info: &ClassInfo, method_id: i32) -> Vec<ClassKey> {
    let mut keys: Vec<ClassKey> = Vec::new();
    let Some(method) = scene.get_method(method_id as u32) else {
        return keys;
    };
    let Some(body) = method.get_body() else {
        return keys;
    };
    let Some(cfg_id) = body.get_cfg() else {
        return keys;
    };
    let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
        return keys;
    };
    for block in &cfg.blocks {
        for &stmt_id in &block.stmts {
            let StmtKind::Assign { right, .. } = scene.ir_arena.stmt(stmt_id).kind else {
                continue;
            };
            match scene.ir_arena.value(right) {
                ValueData::NewExpr { class_type_id } => {
                    if let Some(key) = class_key_of_type(scene, *class_type_id) {
                        let key = normalize_key(info, key);
                        if !keys.contains(&key) {
                            keys.push(key);
                        }
                    }
                }
                ValueData::NewArrayExpr { .. } => {
                    for key in &info.array_classes {
                        if !keys.contains(key) {
                            keys.push(*key);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    keys
}

fn entry_method_ids(scene: &Scene) -> Vec<i32> {
    let mut ids: Vec<i32> = Vec::new();
    for method in scene.get_all_methods() {
        if let Some(sig_id) = method.get_method_sig_id() {
            if !ids.contains(&(sig_id as i32)) {
                ids.push(sig_id as i32);
            }
        }
    }
    ids
}

pub fn pick_entries(scene: &Scene) -> Vec<i32> {
    let mut mains: Vec<i32> = Vec::new();
    for method in scene.get_all_methods() {
        if method.get_name(&scene.registry) != "main" {
            continue;
        }
        if let Some(sig_id) = method.get_method_sig_id() {
            mains.push(sig_id as i32);
        }
    }
    if !mains.is_empty() {
        mains.sort();
        mains.dedup();
        return mains;
    }
    let mut fallback: Vec<i32> = Vec::new();
    for method in scene.get_all_methods() {
        if method.get_body().and_then(|body| body.get_cfg()).is_none() {
            continue;
        }
        if let Some(sig_id) = method.get_method_sig_id() {
            fallback.push(sig_id as i32);
        }
    }
    fallback.sort();
    fallback.dedup();
    fallback
}

fn edge_kind_for(info: &ClassInfo, class_key: ClassKey) -> CallEdgeKind {
    match info.categories.get(&class_key) {
        Some(&category) if category == class_category::INTERFACE => CallEdgeKind::Interface,
        _ => CallEdgeKind::Virtual,
    }
}

fn emit_pending(info: &ClassInfo, graph: &mut CallGraph, virtual_edges: &mut Vec<RtaEdge>, pending: &PendingDispatch) {
    let kind = edge_kind_for(info, pending.target_class);
    graph.add_call_site(pending.caller, pending.target_sig, pending.stmt, kind);
    if pending.target_sig != pending.declared {
        virtual_edges.push(RtaEdge {
            caller: pending.caller,
            callee: pending.target_sig,
            stmt: pending.stmt,
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum BindingNode {
    Param(i32, usize),
    Field(i32),
}

struct CallbackSite {
    node: BindingNode,
    subscriber: i32,
    stmt: u32,
}

#[derive(Default)]
struct CallbackEngine {
    targets: HashMap<BindingNode, Vec<i32>>,
    forwards: HashMap<BindingNode, Vec<BindingNode>>,
    sites: Vec<CallbackSite>,
}

impl CallbackEngine {
    fn add_target(&mut self, node: BindingNode, target: i32) -> Vec<(i32, i32, u32)> {
        let targets = self.targets.entry(node).or_default();
        if targets.contains(&target) {
            return Vec::new();
        }
        targets.push(target);
        let mut edges: Vec<(i32, i32, u32)> = Vec::new();
        for site in &self.sites {
            if site.node == node {
                edges.push((site.subscriber, target, site.stmt));
            }
        }
        let forwards: Vec<BindingNode> = self.forwards.get(&node).cloned().unwrap_or_default();
        for forward in forwards {
            edges.extend(self.add_target(forward, target));
        }
        edges
    }

    fn link(&mut self, source: BindingNode, dest: BindingNode) -> Vec<(i32, i32, u32)> {
        if source == dest {
            return Vec::new();
        }
        let forwards = self.forwards.entry(source).or_default();
        if forwards.contains(&dest) {
            return Vec::new();
        }
        forwards.push(dest);
        let existing: Vec<i32> = self.targets.get(&source).cloned().unwrap_or_default();
        let mut edges: Vec<(i32, i32, u32)> = Vec::new();
        for target in existing {
            edges.extend(self.add_target(dest, target));
        }
        edges
    }

    fn add_site(&mut self, node: BindingNode, subscriber: i32, stmt: u32) -> Vec<(i32, i32, u32)> {
        if self.sites.iter().any(|site| site.node == node && site.subscriber == subscriber && site.stmt == stmt) {
            return Vec::new();
        }
        self.sites.push(CallbackSite { node, subscriber, stmt });
        let targets: Vec<i32> = self.targets.get(&node).cloned().unwrap_or_default();
        targets.into_iter().map(|target| (subscriber, target, stmt)).collect()
    }
}

fn function_sig_of_type(scene: &Scene, type_id: u32) -> Option<i32> {
    match scene.registry.type_canonicalizer.get(type_id)? {
        TypeData::Function { method_sig_id, .. } | TypeData::Closure { method_sig_id, .. } => {
            if method_sig_id >= 0 {
                Some(method_sig_id)
            } else {
                None
            }
        }
        TypeData::AliasType { original_type_id, .. } => function_sig_of_type(scene, original_type_id),
        _ => None,
    }
}

fn lexical_offset(scene: &Scene, method_id: i32) -> usize {
    let Some(signature) = scene.registry.method_sig_canonicalizer.get(method_id as usize) else {
        return 0;
    };
    let Some(first) = signature.method_sub_signature.parameters.first() else {
        return 0;
    };
    match scene.registry.type_canonicalizer.get(first.type_id) {
        Some(TypeData::LexicalEnv { .. }) => 1,
        _ => 0,
    }
}

fn parameter_type_id(scene: &Scene, method_id: i32, arg_index: usize) -> Option<u32> {
    let signature = scene.registry.method_sig_canonicalizer.get(method_id as usize)?;
    let index = arg_index + lexical_offset(scene, method_id);
    signature.method_sub_signature.parameters.get(index).map(|parameter| parameter.type_id)
}

fn function_slot_sig(scene: &Scene, method_id: i32, arg_index: usize) -> Option<i32> {
    let type_id = parameter_type_id(scene, method_id, arg_index)?;
    function_sig_of_type(scene, type_id)
}

fn is_callback_class_type(scene: &Scene, type_id: u32) -> bool {
    let mut current = type_id;
    for _ in 0..8 {
        match scene.registry.type_canonicalizer.get(current) {
            Some(TypeData::AliasType { original_type_id, .. }) => current = original_type_id,
            _ => break,
        }
    }
    let Some(name) = class_name_of_type(scene, current) else {
        return false;
    };
    let short_name = match name.rfind('.') {
        Some(dot) => &name[dot + 1..],
        None => name.as_str(),
    };
    matches!(short_name, "Callback" | "AsyncCallback" | "ErrorCallback" | "Function")
}

fn local_def_map(scene: &Scene, method_id: i32) -> HashMap<String, u32> {
    let mut defs: HashMap<String, u32> = HashMap::new();
    let Some(method) = scene.get_method(method_id as u32) else {
        return defs;
    };
    let Some(cfg_id) = method.get_body().and_then(|body| body.get_cfg()) else {
        return defs;
    };
    let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
        return defs;
    };
    for block in &cfg.blocks {
        for &stmt_id in &block.stmts {
            let StmtKind::Assign { left, right } = scene.ir_arena.stmt(stmt_id).kind else {
                continue;
            };
            if let ValueData::Local(local) = scene.ir_arena.value(left) {
                defs.entry(local.name.clone()).or_insert(right);
            }
        }
    }
    defs
}

fn resolve_origin(scene: &Scene, cache: &mut HashMap<i32, HashMap<String, u32>>, method_id: i32, value_id: u32) -> Option<BindingNode> {
    let mut method = method_id;
    let mut current = value_id;
    for _ in 0..8 {
        match scene.ir_arena.value(current) {
            ValueData::ParameterRef { index, .. } => {
                let offset = lexical_offset(scene, method);
                let index = *index as usize;
                return if index >= offset { Some(BindingNode::Param(method, index - offset)) } else { None };
            }
            ValueData::InstanceFieldRef { field, .. } => return Some(BindingNode::Field(field.field_sig_id)),
            ValueData::ClosureFieldRef { field_name, .. } => {
                let owner = scene.get_method(method as u32).and_then(|method| method.outer_method_sig_id)? as i32;
                let captured = cache.entry(owner).or_insert_with(|| local_def_map(scene, owner)).get(field_name).copied()?;
                method = owner;
                current = captured;
            }
            ValueData::Local(local) => {
                let defined = cache.entry(method).or_insert_with(|| local_def_map(scene, method)).get(&local.name).copied()?;
                current = defined;
            }
            _ => return None,
        }
    }
    None
}

fn resolve_method_named(scene: &Scene, class_id: i32, name: &str) -> Option<i32> {
    if let Some(class) = scene.get_class(class_id) {
        for method in class.get_methods(&scene.registry, true) {
            if method.get_name(&scene.registry) == name {
                if let Some(sig_id) = method.get_method_sig_id() {
                    return Some(sig_id as i32);
                }
            }
        }
    }
    let mut hit: Option<i32> = None;
    for class in scene.get_all_classes() {
        for method in class.get_methods(&scene.registry, true) {
            if method.get_name(&scene.registry) != name {
                continue;
            }
            let Some(sig_id) = method.get_method_sig_id() else {
                continue;
            };
            let sig_id = sig_id as i32;
            if hit.is_some() && hit != Some(sig_id) {
                return None;
            }
            hit = Some(sig_id);
        }
    }
    hit
}

fn declared_class_name(scene: &Scene, sig_id: i32) -> Option<String> {
    let signature = scene.registry.method_sig_canonicalizer.get(sig_id as usize)?;
    if let Some(temp_id) = signature.declaring_class_temp_sig_id {
        return scene.registry.temp_class_sig_canonicalizer.get(temp_id as usize).map(|signature| signature.class_name.clone());
    }
    if signature.declaring_class_sig_id > 0 {
        return scene
            .registry
            .class_sig_canonicalizer
            .get(signature.declaring_class_sig_id as usize)
            .map(|signature| signature.class_name.clone());
    }
    None
}

fn is_container_non_invoking(class_name: &str, method_name: &str) -> bool {
    match class_name {
        "Array" => matches!(method_name, "push" | "unshift" | "splice" | "indexOf" | "lastIndexOf" | "includes"),
        "Map" | "WeakMap" => matches!(method_name, "set" | "get" | "has" | "delete"),
        "Set" | "WeakSet" => matches!(method_name, "add" | "has" | "delete"),
        _ => false,
    }
}

fn method_has_body(scene: &Scene, sig_id: i32) -> bool {
    scene.get_method(sig_id as u32).map(|method| method.get_body().is_some()).unwrap_or(false)
}

fn no_cfg_callback_target(scene: &Scene, caller_class_id: i32, value_id: u32, slot_sig: Option<i32>) -> Option<i32> {
    let ValueData::Local(local) = scene.ir_arena.value(value_id) else {
        return None;
    };
    if let Some(target) = resolve_method_named(scene, caller_class_id, &local.name) {
        if method_has_body(scene, target) {
            return Some(target);
        }
    }
    let typed = function_sig_of_type(scene, local.type_id)?;
    if Some(typed) == slot_sig || !method_has_body(scene, typed) {
        return None;
    }
    Some(typed)
}

fn resolve_function_value(scene: &Scene, class_id: i32, value_id: u32) -> Option<i32> {
    let ValueData::Local(local) = scene.ir_arena.value(value_id) else {
        return None;
    };
    if let Some(sig) = function_sig_of_type(scene, local.type_id) {
        return Some(sig);
    }
    resolve_method_named(scene, class_id, &local.name)
}

fn invoked_fields(scene: &Scene) -> HashSet<i32> {
    let mut fields: HashSet<i32> = HashSet::new();
    for class in scene.get_all_classes() {
        for method in class.get_methods(&scene.registry, true) {
            let Some(sig_id) = method.get_method_sig_id() else {
                continue;
            };
            let mut cache: HashMap<i32, HashMap<String, u32>> = HashMap::new();
            let Some(cfg_id) = method.get_body().and_then(|body| body.get_cfg()) else {
                continue;
            };
            let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
                continue;
            };
            for block in &cfg.blocks {
                for &stmt_id in &block.stmts {
                    let value_id = match scene.ir_arena.stmt(stmt_id).kind {
                        StmtKind::Invoke { invoke_expr } => invoke_expr,
                        StmtKind::Assign { right, .. } => right,
                        _ => continue,
                    };
                    if let ValueData::PtrInvokeExpr { ptr, .. } = scene.ir_arena.value(value_id) {
                        if let Some(BindingNode::Field(field)) = resolve_origin(scene, &mut cache, sig_id as i32, *ptr) {
                            fields.insert(field);
                        }
                    }
                }
            }
        }
    }
    fields
}

fn process_callbacks(scene: &Scene, method_id: i32, invoked: &HashSet<i32>, engine: &mut CallbackEngine) -> (Vec<(i32, i32, u32)>, HashSet<u32>) {
    let mut edges: Vec<(i32, i32, u32)> = Vec::new();
    let mut handled: HashSet<u32> = HashSet::new();
    let Some(method) = scene.get_method(method_id as u32) else {
        return (edges, handled);
    };
    let caller_class_id = method.declaring_class_id;
    let Some(cfg_id) = method.get_body().and_then(|body| body.get_cfg()) else {
        return (edges, handled);
    };
    let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
        return (edges, handled);
    };
    let mut defs_cache: HashMap<i32, HashMap<String, u32>> = HashMap::new();
    for block in &cfg.blocks {
        for &stmt_id in &block.stmts {
            let value_id = match scene.ir_arena.stmt(stmt_id).kind {
                StmtKind::Invoke { invoke_expr } => invoke_expr,
                StmtKind::Assign { right, .. } => right,
                _ => continue,
            };
            if let ValueData::StaticInvokeExpr { invoke } | ValueData::InstanceInvokeExpr { invoke, .. } = scene.ir_arena.value(value_id) {
                if invoke.method_sig_id < 0 {
                    if let Some(name) = &invoke.method_name {
                        let defined = {
                            let defs = defs_cache.entry(method_id).or_insert_with(|| local_def_map(scene, method_id));
                            defs.get(name).copied()
                        };
                        let origin = defined.and_then(|value_id| resolve_origin(scene, &mut defs_cache, method_id, value_id));
                        if let Some(node) = origin {
                            edges.extend(engine.add_site(node, method_id, stmt_id));
                            handled.insert(stmt_id);
                            continue;
                        }
                    }
                }
            }
            if let StmtKind::Assign { left, .. } = scene.ir_arena.stmt(stmt_id).kind {
                if let ValueData::InstanceFieldRef { field, .. } = scene.ir_arena.value(left) {
                    if invoked.contains(&field.field_sig_id) {
                        match resolve_origin(scene, &mut defs_cache, method_id, value_id) {
                            Some(origin) => edges.extend(engine.link(origin, BindingNode::Field(field.field_sig_id))),
                            None => {
                                if let Some(target) = resolve_function_value(scene, caller_class_id, value_id) {
                                    edges.extend(engine.add_target(BindingNode::Field(field.field_sig_id), target));
                                }
                            }
                        }
                        continue;
                    }
                }
            }
            match scene.ir_arena.value(value_id) {
                ValueData::PtrInvokeExpr { ptr, .. } => {
                    if let Some(node) = resolve_origin(scene, &mut defs_cache, method_id, *ptr) {
                        edges.extend(engine.add_site(node, method_id, stmt_id));
                    }
                }
                ValueData::StaticInvokeExpr { invoke } | ValueData::InstanceInvokeExpr { invoke, .. } => {
                    if invoke.method_sig_id < 0 {
                        continue;
                    }
                    let callee = invoke.method_sig_id;
                    let callee_has_body = scene.get_method(callee as u32).map(|method| method.get_body().is_some()).unwrap_or(false);
                    if !callee_has_body {
                        let class_name = declared_class_name(scene, callee).unwrap_or_default();
                        let method_name = invoke.method_name.clone().unwrap_or_default();
                        if !is_container_non_invoking(&class_name, &method_name) {
                            for (arg_index, arg_value) in invoke.args.iter().enumerate() {
                                let slot_sig = function_slot_sig(scene, callee, arg_index);
                                let callback_class_slot = parameter_type_id(scene, callee, arg_index).map(|type_id| is_callback_class_type(scene, type_id)).unwrap_or(false);
                                let arg_is_function = match scene.ir_arena.value(*arg_value) {
                                    ValueData::Local(local) => function_sig_of_type(scene, local.type_id).is_some() || is_callback_class_type(scene, local.type_id) || local.name.starts_with("%AM"),
                                    _ => false,
                                };
                                if slot_sig.is_none() && !callback_class_slot && !arg_is_function {
                                    continue;
                                }
                                if let Some(target) = no_cfg_callback_target(scene, caller_class_id, *arg_value, slot_sig) {
                                    edges.push((method_id, target, stmt_id));
                                }
                            }
                        }
                        continue;
                    }
                    for (arg_index, arg_value) in invoke.args.iter().enumerate() {
                        let slot_sig = function_slot_sig(scene, callee, arg_index);
                        let callback_class_slot = parameter_type_id(scene, callee, arg_index).map(|type_id| is_callback_class_type(scene, type_id)).unwrap_or(false);
                        if slot_sig.is_none() && !callback_class_slot {
                            continue;
                        }
                        let slot = BindingNode::Param(callee, arg_index);
                        match resolve_origin(scene, &mut defs_cache, method_id, *arg_value) {
                            Some(origin) => edges.extend(engine.link(origin, slot)),
                            None => {
                                let ValueData::Local(local) = scene.ir_arena.value(*arg_value) else {
                                    continue;
                                };
                                let typed = function_sig_of_type(scene, local.type_id);
                                let target = match typed {
                                    Some(sig) if Some(sig) != slot_sig => Some(sig),
                                    _ => resolve_method_named(scene, caller_class_id, &local.name),
                                };
                                if let Some(target) = target {
                                    edges.extend(engine.add_target(slot, target));
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    (edges, handled)
}

pub fn analyze_rta(scene: &Scene, static_graph: &CallGraph, options: &RtaOptions) -> RtaOutcome {
    let info = build_class_info(scene);
    let mut graph = CallGraph::new();
    for (id, node) in static_graph.get_nodes() {
        graph.add_node_with(*id, &node.signature, node.kind, node.is_sdk);
    }
    let entries = if options.whole_project { entry_method_ids(scene) } else { options.entries.clone() };
    graph.set_entries(entries.clone());

    let mut instantiated: HashSet<ClassKey> = HashSet::new();
    let mut instantiated_names: Vec<String> = Vec::new();
    let mut processed: HashSet<i32> = HashSet::new();
    let mut pending: Vec<PendingDispatch> = Vec::new();
    let mut virtual_edges: Vec<RtaEdge> = Vec::new();
    let mut queue: Vec<i32> = entries.clone();
    let mut descendant_cache: HashMap<ClassKey, Vec<ClassKey>> = HashMap::new();
    let mut callbacks = CallbackEngine::default();
    let invoked_field_ids = invoked_fields(scene);

    while let Some(method_id) = queue.pop() {
        if !processed.insert(method_id) {
            continue;
        }
        if is_sdk_method(scene, method_id) {
            continue;
        }
        let mut newly_instantiated: Vec<ClassKey> = Vec::new();
        for key in instantiations_in_method(scene, &info, method_id) {
            if instantiated.insert(key) {
                newly_instantiated.push(key);
                if let Some(name) = info.names.get(&key) {
                    instantiated_names.push(name.clone());
                }
            }
        }
        if !newly_instantiated.is_empty() {
            let mut still_pending: Vec<PendingDispatch> = Vec::new();
            for dispatch in pending.drain(..) {
                if newly_instantiated.contains(&dispatch.target_class) {
                    emit_pending(&info, &mut graph, &mut virtual_edges, &dispatch);
                    queue.push(dispatch.target_sig);
                } else {
                    still_pending.push(dispatch);
                }
            }
            pending = still_pending;
        }

        let (callback_edges, handled_stmts) = process_callbacks(scene, method_id, &invoked_field_ids, &mut callbacks);
        for site in static_graph.get_call_sites_of(method_id) {
            let Some((declaring_class, method_name, arity)) = callee_identity(scene, &info, site.callee) else {
                let unresolved = static_graph.get_node(site.callee).map(|node| node.kind == CallGraphNodeKind::Virtual).unwrap_or(false);
                if unresolved && !handled_stmts.contains(&site.stmt) {
                    graph.add_call_site(method_id, site.callee, site.stmt, site.kind);
                }
                continue;
            };
            if site.kind == CallEdgeKind::Direct || is_constructor_like(&method_name) {
                graph.add_call_site(method_id, site.callee, site.stmt, CallEdgeKind::Direct);
                queue.push(site.callee);
                continue;
            }
            let candidates = match descendant_cache.get(&declaring_class) {
                Some(cached) => cached.clone(),
                None => {
                    let computed = compute_descendants(declaring_class, &info);
                    descendant_cache.insert(declaring_class, computed.clone());
                    computed
                }
            };
            for candidate in candidates {
                let Some(methods) = info.methods.get(&candidate).and_then(|by_name| by_name.get(&method_name)) else {
                    continue;
                };
                for (target_sig, target_arity) in methods {
                    if *target_arity != arity {
                        continue;
                    }
                    if info.abstract_methods.contains(target_sig) {
                        continue;
                    }
                    let declared_sdk_target = *target_sig == site.callee && is_sdk_method(scene, site.callee);
                    if instantiated.contains(&candidate) || declared_sdk_target {
                        let kind = edge_kind_for(&info, candidate);
                        graph.add_call_site(method_id, *target_sig, site.stmt, kind);
                        if *target_sig != site.callee {
                            virtual_edges.push(RtaEdge {
                                caller: method_id,
                                callee: *target_sig,
                                stmt: site.stmt,
                            });
                        }
                        queue.push(*target_sig);
                    } else {
                        pending.push(PendingDispatch {
                            caller: method_id,
                            declared: site.callee,
                            stmt: site.stmt,
                            target_class: candidate,
                            target_sig: *target_sig,
                        });
                    }
                }
            }
        }

        for (subscriber, target, stmt) in callback_edges {
            let kind = match scene.get_method(target as u32) {
                Some(method) => match scene.get_class(method.declaring_class_id) {
                    Some(class) if class.get_category() == class_category::INTERFACE => CallEdgeKind::Interface,
                    _ => CallEdgeKind::Virtual,
                },
                None => CallEdgeKind::Virtual,
            };
            graph.add_call_site(subscriber, target, stmt, kind);
            virtual_edges.push(RtaEdge {
                caller: subscriber,
                callee: target,
                stmt,
            });
            queue.push(target);
        }
    }

    virtual_edges.sort_unstable_by_key(|edge| (edge.caller, edge.callee, edge.stmt));
    virtual_edges.dedup();
    instantiated_names.sort();
    instantiated_names.dedup();
    RtaOutcome {
        call_graph: graph,
        result: RtaResult {
            instantiated_classes: instantiated_names,
            virtual_edges,
        },
    }
}

pub fn run_rta(scene: &Scene, call_graph: &CallGraph) -> RtaResult {
    analyze_rta(scene, call_graph, &RtaOptions::whole_project()).result
}

pub fn build_rta_call_graph(scene: &Scene, options: &RtaOptions) -> CallGraph {
    let static_graph = build_call_graph(scene);
    analyze_rta(scene, &static_graph, options).call_graph
}

pub fn apply_rta(scene: &Scene, call_graph: &mut CallGraph, result: &RtaResult) {
    for edge in &result.virtual_edges {
        if call_graph.get_node(edge.callee).is_none() {
            let text = scene
                .get_method(edge.callee as u32)
                .and_then(|method| method.get_signature(&scene.registry))
                .map(|signature| signature.to_string_repr(&scene.registry))
                .unwrap_or_default();
            call_graph.add_node_with(edge.callee, &text, CallGraphNodeKind::Real, false);
        }
        let kind = match scene.get_method(edge.callee as u32) {
            Some(method) => match scene.get_class(method.declaring_class_id) {
                Some(class) if class.get_category() == class_category::INTERFACE => CallEdgeKind::Interface,
                _ => CallEdgeKind::Virtual,
            },
            None => CallEdgeKind::Virtual,
        };
        call_graph.add_call_site(edge.caller, edge.callee, edge.stmt, kind);
    }
}

pub fn collect_instantiated_classes(scene: &Scene) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for value in &scene.ir_arena.values {
        if let ValueData::NewExpr { class_type_id } = value {
            if let Some(name) = class_name_of_type(scene, *class_type_id) {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    names.sort();
    names
}

pub fn count_dispatch_sites(scene: &Scene) -> usize {
    let mut count = 0;
    for file in scene.get_files() {
        for class in file.get_classes(&scene.registry) {
            for method in class.get_methods(&scene.registry, true) {
                let Some(body) = method.get_body() else {
                    continue;
                };
                let Some(cfg_id) = body.get_cfg() else {
                    continue;
                };
                let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
                    continue;
                };
                for block in &cfg.blocks {
                    for &stmt_id in &block.stmts {
                        let value = match scene.ir_arena.stmt(stmt_id).kind {
                            StmtKind::Invoke { invoke_expr } => invoke_expr,
                            StmtKind::Assign { right, .. } => right,
                            _ => continue,
                        };
                        if let ValueData::InstanceInvokeExpr { invoke, .. } = scene.ir_arena.value(value) {
                            if invoke.method_sig_id < 0 {
                                count += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    count
}
