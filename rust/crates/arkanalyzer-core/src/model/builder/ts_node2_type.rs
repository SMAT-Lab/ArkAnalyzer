use crate::base::r#type::{LiteralValue, TypeData};
use crate::common::registry::Registry;
use crate::common::type_inference::BUILTIN_OBJECT;
use crate::model::builder::builder_utils::{build_type_from_pre_str, handle_qualified_name};
use arkanalyzer_parser::ast::{Arena, NodeId};
use arkanalyzer_parser::utilities::{get_text, is_qualified_name_kind};
use indexmap::IndexMap;

pub enum TypeContextKind {
    Method,
    Class,
    Field,
}

pub struct TypeBuildContext<'a> {
    pub kind: TypeContextKind,
    pub method_generics: Option<&'a [u32]>,
    pub class_generics: &'a [u32],
    pub declaring_file_id: i32,
    pub declaring_namespace_sig_id: Option<i32>,
    pub declaring_method: Option<(String, String)>,
    pub declaring_class_sig_id: i32,
    pub declaring_key: u32,
    pub alias_map: Option<&'a IndexMap<String, u32>>,
    pub type_literal_generics: &'a [u32],
    pub object_as_unknown: bool,
}

impl<'a> TypeBuildContext<'a> {
    pub fn class(class_generics: &'a [u32]) -> Self {
        Self {
            kind: TypeContextKind::Class,
            method_generics: None,
            class_generics,
            declaring_file_id: 0,
            declaring_namespace_sig_id: None,
            declaring_method: None,
            declaring_class_sig_id: 0,
            declaring_key: 0,
            alias_map: None,
            type_literal_generics: &[],
            object_as_unknown: false,
        }
    }
    pub fn method(method_generics: &'a [u32], class_generics: &'a [u32]) -> Self {
        Self {
            kind: TypeContextKind::Method,
            method_generics: Some(method_generics),
            class_generics,
            declaring_file_id: 0,
            declaring_namespace_sig_id: None,
            declaring_method: None,
            declaring_class_sig_id: 0,
            declaring_key: 0,
            alias_map: None,
            type_literal_generics: &[],
            object_as_unknown: false,
        }
    }
    pub fn field(class_generics: &'a [u32]) -> Self {
        Self {
            kind: TypeContextKind::Field,
            method_generics: None,
            class_generics,
            declaring_file_id: 0,
            declaring_namespace_sig_id: None,
            declaring_method: None,
            declaring_class_sig_id: 0,
            declaring_key: 0,
            alias_map: None,
            type_literal_generics: &[],
            object_as_unknown: false,
        }
    }
    pub fn with_declaring(mut self, file_id: i32, ns: Option<i32>) -> Self {
        self.declaring_file_id = file_id;
        self.declaring_namespace_sig_id = ns;
        self
    }
    pub fn with_method_suffix(mut self, class_name: &str, method_name: &str) -> Self {
        self.declaring_method = Some((class_name.to_string(), method_name.to_string()));
        self
    }
    pub fn with_class_sig_id(mut self, id: i32) -> Self {
        self.declaring_class_sig_id = id;
        self
    }
    pub fn with_declaring_key(mut self, key: u32) -> Self {
        self.declaring_key = key;
        self
    }
    pub fn with_alias_map(mut self, map: &'a IndexMap<String, u32>) -> Self {
        self.alias_map = Some(map);
        self
    }
    pub fn with_type_literal_generics(mut self, generics: &'a [u32]) -> Self {
        self.type_literal_generics = generics;
        self
    }
    pub fn with_object_as_unknown(mut self, v: bool) -> Self {
        self.object_as_unknown = v;
        self
    }
}

fn lookup_generic_in(reg: &Registry, ids: &[u32], name: &str) -> Option<u32> {
    for &id in ids {
        if let Some(TypeData::Generic { name: n, .. }) = reg.type_canonicalizer.get(id) {
            if n == name {
                return Some(id);
            }
        }
    }
    None
}

pub(crate) fn lookup_generic_type_by_name(reg: &Registry, ctx: &TypeBuildContext, name: &str) -> Option<u32> {
    match ctx.kind {
        TypeContextKind::Method => {
            if let Some(mg) = ctx.method_generics {
                if let Some(id) = lookup_generic_in(reg, mg, name) {
                    return Some(id);
                }
            }
            lookup_generic_in(reg, ctx.class_generics, name)
        }
        TypeContextKind::Class | TypeContextKind::Field => lookup_generic_in(reg, ctx.class_generics, name),
    }
}

pub fn js_parse_float(s: &str) -> f64 {
    let t = s.trim_start();
    let (sign, rest) = if let Some(r) = t.strip_prefix('-') {
        (-1.0, r)
    } else if let Some(r) = t.strip_prefix('+') {
        (1.0, r)
    } else {
        (1.0, t)
    };
    if rest.starts_with("Infinity") {
        return sign * f64::INFINITY;
    }
    let bytes = rest.as_bytes();
    let mut end = 0usize;
    let mut seen_digit = false;
    let mut seen_dot = false;
    let mut seen_exp = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_digit() {
            seen_digit = true;
            i += 1;
            end = i;
        } else if c == b'.' && !seen_dot && !seen_exp {
            seen_dot = true;
            i += 1;
        } else if (c == b'e' || c == b'E') && seen_digit && !seen_exp {
            let mut j = i + 1;
            if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
                j += 1;
            }
            let mut exp_digit = false;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                exp_digit = true;
                j += 1;
            }
            if exp_digit {
                seen_exp = true;
                i = j;
                end = j;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    if !seen_digit {
        return f64::NAN;
    }
    match rest[..end].parse::<f64>() {
        Ok(v) => sign * v,
        Err(_) => f64::NAN,
    }
}

pub fn resolve_literal_type_node(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16]) -> u32 {
    let literal = arena.get(node).node_field("literal").unwrap();
    let ln = arena.get(literal);
    match ln.kind {
        105 => reg.type_canonicalizer.get_or_create_id(&TypeData::Null, false),
        111 => reg.literal_type_id(LiteralValue::Bool(true)),
        96 => reg.literal_type_id(LiteralValue::Bool(false)),
        8 => {
            let txt = ln.str_field("text").unwrap_or("");
            reg.literal_type_id(LiteralValue::Number(js_parse_float(txt)))
        }
        225 => {
            let txt = get_text(arena, literal, text);
            reg.literal_type_id(LiteralValue::Number(js_parse_float(&txt)))
        }
        _ => {
            let txt = get_text(arena, literal, text);
            reg.literal_type_id(LiteralValue::Str(txt))
        }
    }
}

fn build_type_from_type_reference(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext) -> u32 {
    let n = arena.get(node);
    let real_generic_type_ids: Option<Vec<u32>> = if n.field("typeArguments").is_some() {
        Some(n.nodes_field("typeArguments").iter().map(|&a| ts_node2_type(reg, arena, a, text, ctx, None)).collect())
    } else {
        None
    };
    let type_name = n.node_field("typeName").unwrap();
    let tn = arena.get(type_name);
    if is_qualified_name_kind(tn.kind) {
        let name = handle_qualified_name(arena, type_name);
        reg.unclear_reference_type_id(&name, real_generic_type_ids)
    } else {
        let name = tn.str_field("escapedText").unwrap_or("").to_string();
        if name == BUILTIN_OBJECT {
            if let Some(crate::common::registry::SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(reg, BUILTIN_OBJECT) {
                if let Some(class) = reg.class_sig_canonicalizer.get_model(class_id as usize).cloned() {
                    let signature = class.get_signature(reg).clone();
                    return reg.class_type_id(&signature, real_generic_type_ids);
                }
            }
            return reg.builtin_class_type_id(BUILTIN_OBJECT);
        }
        if let Some(gid) = lookup_generic_type_by_name(reg, ctx, &name) {
            return gid;
        }
        if let Some(map) = ctx.alias_map {
            if let Some(&def_id) = map.get(&name) {
                let reals = real_generic_type_ids.unwrap_or_default();
                if reals.is_empty() {
                    return def_id;
                }
                if let Some(TypeData::AliasType {
                    method_sig_id,
                    alias_name,
                    original_type_id,
                    generic_type_ids,
                    ..
                }) = reg.type_canonicalizer.get(def_id)
                {
                    let mut reals = reals;
                    let generic_ids: Vec<u32> = generic_type_ids.clone().unwrap_or_default();
                    for &generic_id in generic_ids.get(reals.len()..).unwrap_or_default() {
                        let default_type_id = match reg.type_canonicalizer.get(generic_id) {
                            Some(TypeData::Generic { default_type_id, .. }) => default_type_id.unwrap_or_else(|| reg.unknown_type_id()),
                            _ => reg.unknown_type_id(),
                        };
                        reals.push(default_type_id);
                    }
                    let mut visited = Vec::new();
                    let substituted = crate::base::r#type::replace_type_with_real(reg, original_type_id, Some(&reals), &mut visited);
                    return reg.alias_type_id(method_sig_id, &alias_name, substituted, Some(generic_ids), Some(reals));
                }
                return def_id;
            }
        }
        if let Some(type_id) = resolve_imported_class_type(reg, ctx, &name, real_generic_type_ids.clone()) {
            return type_id;
        }
        if let Some(type_id) = resolve_namespace_class_type(reg, ctx, &name, real_generic_type_ids.clone()) {
            return type_id;
        }
        if let Some(crate::common::registry::SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(reg, &name) {
            if let Some(class) = reg.class_sig_canonicalizer.get_model(class_id as usize).cloned() {
                if name == crate::common::type_inference::BUILTIN_ARRAY {
                    if let Some(&element_type_id) = real_generic_type_ids.as_ref().and_then(|reals| reals.first()) {
                        return reg.array_type_id(element_type_id, 1, None);
                    }
                }
                let signature = class.get_signature(reg).clone();
                return reg.class_type_id(&signature, real_generic_type_ids);
            }
        }
        let default_class_context = ctx.declaring_class_sig_id >= 0
            && reg
                .class_sig_canonicalizer
                .get_model(ctx.declaring_class_sig_id as usize)
                .map(|class| class.get_name(reg) == crate::common::consts::DEFAULT_ARK_CLASS_NAME)
                .unwrap_or(false);
        if ctx.declaring_file_id >= 0 && default_class_context {
            let mut found = None;
            for class_id in 0..reg.class_sig_canonicalizer.size() {
                let Some(class) = reg.class_sig_canonicalizer.get_model(class_id) else {
                    continue;
                };
                if class.declaring_file_id == ctx.declaring_file_id && class.get_name(reg) == name {
                    found = Some(class.clone());
                    break;
                }
            }
            if let Some(class) = found {
                let signature = class.get_signature(reg).clone();
                return reg.class_type_id(&signature, real_generic_type_ids.clone());
            }
        }
        reg.unclear_reference_type_id(&name, real_generic_type_ids)
    }
}

fn resolve_imported_class_type(reg: &mut Registry, ctx: &TypeBuildContext, name: &str, real_generic_type_ids: Option<Vec<u32>>) -> Option<u32> {
    if ctx.declaring_file_id <= 0 {
        return None;
    }
    let file = reg.file_sig_canonicalizer.get_model(ctx.declaring_file_id as usize)?.clone();
    for info in file.get_import_infos() {
        if info.get_import_clause_name() != name {
            continue;
        }
        let from = info.get_from()?;
        let target_file = crate::model::builder::ark_method_builder::resolve_import_file(reg, &file, from)?;
        let target = if info.is_default() {
            crate::model::builder::ark_method_builder::find_default_export_class(reg, &target_file)
        } else {
            let origin = info.get_origin_name();
            crate::model::builder::ark_method_builder::find_class_in_file(reg, &target_file, &origin)
        };
        let class = target?;
        let signature = reg.class_sig_canonicalizer.get(class.get_class_sig_id() as usize)?;
        let reals = pad_class_type_arguments(reg, &signature, real_generic_type_ids);
        return Some(reg.class_type_id(&signature, reals));
    }
    None
}

fn build_type_from_union_or_intersection(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext) -> u32 {
    let n = arena.get(node);
    let ids: Vec<u32> = n.nodes_field("types").iter().map(|&t| ts_node2_type(reg, arena, t, text, ctx, None)).collect();
    if n.kind == 192 { reg.union_type_id(&ids, 0) } else { reg.intersection_type_id(&ids) }
}

fn build_type_from_type_parameter(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext, index: Option<u32>) -> u32 {
    let n = arena.get(node);
    let name_node = n.node_field("name").unwrap();
    let name = arena.get(name_node).str_field("escapedText").unwrap_or("").to_string();
    let default_type_id = n.node_field("default").map(|d| ts_node2_type(reg, arena, d, text, ctx, None));
    let constraint_id = n.node_field("constraint").map(|c| ts_node2_type(reg, arena, c, text, ctx, None));
    reg.generic_type_id(&name, default_type_id, constraint_id, index.unwrap_or(0))
}

fn syntax_kind_name(kind: u16) -> &'static str {
    match kind {
        132 => "AnyKeyword",
        149 => "NumberKeyword",
        153 => "StringKeyword",
        135 => "BooleanKeyword",
        115 => "VoidKeyword",
        145 => "NeverKeyword",
        162 => "BigIntKeyword",
        157 => "UndefinedKeyword",
        105 => "NullKeyword",
        159 => "UnknownKeyword",
        154 => "SymbolKeyword",
        197 => "ThisType",
        150 => "ObjectKeyword",
        109 => "ThisKeyword",
        182 => "FirstTypeNode",
        205 => "LastTypeNode",
        _ => "Unknown",
    }
}

pub fn ts_node2_type(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext, generic_index: Option<u32>) -> u32 {
    let n = arena.get(node);
    match n.kind {
        183 => build_type_from_type_reference(reg, arena, node, text, ctx),
        192 | 193 => build_type_from_union_or_intersection(reg, arena, node, text, ctx),
        201 => resolve_literal_type_node(reg, arena, node, text),
        167 => build_type_from_type_parameter(reg, arena, node, text, ctx, generic_index),
        189 => {
            let ids: Vec<u32> = n.nodes_field("elements").iter().map(|&e| ts_node2_type(reg, arena, e, text, ctx, None)).collect();
            reg.tuple_type_id(&ids, None)
        }
        188 => {
            let elem = n.node_field("elementType").unwrap();
            let base = ts_node2_type(reg, arena, elem, text, ctx, None);
            reg.array_type_id(base, 1, None)
        }
        196 => {
            let inner = n.node_field("type").unwrap();
            ts_node2_type(reg, arena, inner, text, ctx, None)
        }
        150 => {
            if ctx.object_as_unknown {
                reg.unknown_type_id()
            } else {
                reg.unclear_reference_type_id("object", None)
            }
        }
        187 => build_type_from_type_literal(reg, arena, node, text, ctx),
        184 => build_type_from_function_type(reg, arena, node, text, ctx),
        198 => build_type_from_type_operator(reg, arena, node, text, ctx),
        186 => build_type_from_type_query(reg, arena, node, text, ctx),
        202 => {
            let inner = n.node_field("type").unwrap();
            ts_node2_type(reg, arena, inner, text, ctx, None)
        }
        185 => reg.unknown_type_id(),
        _ => build_type_from_pre_str(reg, syntax_kind_name(n.kind)),
    }
}

fn build_type_from_type_operator(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext) -> u32 {
    let operator = arena.get(node).int_field("operator").unwrap_or(0);
    let type_node = arena.get(node).node_field("type").unwrap();
    let type_id = ts_node2_type(reg, arena, type_node, text, ctx, None);
    match operator {
        147 => match reg.type_canonicalizer.get(type_id) {
            Some(TypeData::Array { base_type_id, dimension, .. }) => reg.array_type_id(base_type_id, dimension, Some(true)),
            Some(TypeData::Tuple { type_ids, .. }) => reg.tuple_type_id(&type_ids, Some(true)),
            _ => type_id,
        },
        142 => reg.keyof_type_id(type_id),
        158 => reg.unknown_type_id(),
        _ => reg.unknown_type_id(),
    }
}

fn build_type_from_type_query(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext) -> u32 {
    let n = arena.get(node);
    let expr_name = n.node_field("exprName").unwrap();
    let en = arena.get(expr_name);
    let (op_is_local, op_name) = if is_qualified_name_kind(en.kind) {
        let left = en.node_field("left").unwrap();
        if get_text(arena, left, text) == "this" {
            let right = en.node_field("right").unwrap();
            (false, format!("this.{}", get_text(arena, right, text)))
        } else {
            (true, get_text(arena, expr_name, text))
        }
    } else {
        (true, en.str_field("escapedText").unwrap_or("").to_string())
    };
    let generic_type_ids: Option<Vec<u32>> = if n.field("typeArguments").is_some() {
        Some(n.nodes_field("typeArguments").iter().map(|&a| ts_node2_type(reg, arena, a, text, ctx, None)).collect())
    } else {
        None
    };
    let mut generic_type_ids = generic_type_ids;
    let op_name = if op_is_local && ctx.declaring_file_id > 0 {
        let mut found = None;
        for class_id in 0..reg.class_sig_canonicalizer.size() {
            let Some(class) = reg.class_sig_canonicalizer.get_model(class_id) else {
                continue;
            };
            if class.get_name(reg) == op_name && class.get_declaring_file_id() == ctx.declaring_file_id {
                found = Some(class.get_signature(reg).to_string_repr(reg));
                break;
            }
        }
        if found.is_none() {
            for class_id in 0..reg.class_sig_canonicalizer.size() {
                let Some(class) = reg.class_sig_canonicalizer.get_model(class_id).cloned() else {
                    continue;
                };
                if class.get_declaring_file_id() != ctx.declaring_file_id {
                    continue;
                }
                let Some(method) = class.get_method_with_name(reg, &op_name) else {
                    continue;
                };
                let Some(method_signature) = method.get_signature(reg).cloned() else {
                    continue;
                };
                let reals = generic_type_ids.clone().unwrap_or_default();
                let generic_text = if reals.is_empty() {
                    String::new()
                } else {
                    format!("<{}>", reals.iter().map(|&id| crate::base::r#type::type_to_string(reg, id)).collect::<Vec<_>>().join(", "))
                };
                let params: Vec<String> = method_signature
                    .method_sub_signature
                    .parameters
                    .iter()
                    .map(|parameter| match reg.type_canonicalizer.get(parameter.type_id) {
                        Some(crate::base::r#type::TypeData::Generic { index, .. }) => reals
                            .get(index as usize)
                            .map(|&real| crate::base::r#type::type_to_string(reg, real))
                            .unwrap_or_else(|| crate::base::r#type::type_to_string(reg, parameter.type_id)),
                        _ => crate::base::r#type::type_to_string(reg, parameter.type_id),
                    })
                    .collect();
                found = Some(format!("{}.{}{}({})", class.get_signature(reg).to_string_repr(reg), op_name, generic_text, params.join(", ")));
                generic_type_ids = None;
                break;
            }
        }
        found.unwrap_or(op_name)
    } else {
        op_name
    };
    reg.type_query_type_id(op_is_local, &op_name, ctx.declaring_key, generic_type_ids)
}

fn build_type_from_type_literal(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext) -> u32 {
    let file_id = ctx.declaring_file_id;
    let ns = ctx.declaring_namespace_sig_id;
    let num = reg.next_anonymous_class_number(file_id, ns);
    let name = format!("{}{}", crate::common::consts::ANONYMOUS_CLASS_PREFIX, num);
    let mut cls = crate::model::ark_class::ArkClass::new(file_id, ns);
    crate::model::builder::ark_class_builder::build_type_literal_to_ark_class(reg, arena, node, text, &mut cls, &name, ctx.type_literal_generics);
    let line_starts = crate::base::position::build_line_starts(text);
    let origin = if arena.get(node).pos == 0 && arena.get(node).end == 0 {
        crate::base::position::FullPosition::build_from_offsets(&line_starts, 0, 0)
    } else {
        crate::model::builder::method_builder::full_position_from_node(arena, node, text, &line_starts)
    };
    cls.set_origin_full_position(origin);
    reg.register_class(cls.get_class_sig_id(), cls.clone());
    let mut wired = false;
    if let Some(ns_id) = ns {
        if ns_id >= 0 {
            if let Some(mut ns_model) = reg.namespace_sig_canonicalizer.get_model(ns_id as usize).cloned() {
                ns_model.add_ark_class(&cls);
                reg.register_namespace(ns_id, ns_model);
            } else if cls.get_class_sig_id() >= 0 {
                reg.pending_ns_class_ids.entry(ns_id).or_default().push(cls.get_class_sig_id() as u32);
            }
            wired = true;
        }
    }
    if !wired && file_id > 0 {
        if let Some(mut file) = reg.file_sig_canonicalizer.get_model(file_id as usize).cloned() {
            file.add_ark_class(&cls);
            reg.register_file(file_id, file);
        }
    }
    let sig = cls.get_signature(reg).clone();
    reg.class_type_id(&sig, None)
}

fn build_type_from_function_type(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16], ctx: &TypeBuildContext) -> u32 {
    let class_sig_id = ctx.declaring_class_sig_id;
    let mut cls = if class_sig_id > 0 {
        match reg.class_sig_canonicalizer.get_model(class_sig_id as usize).cloned() {
            Some(c) => c,
            None => {
                let mut c = crate::model::ark_class::ArkClass::new(ctx.declaring_file_id, ctx.declaring_namespace_sig_id);
                if let Some(sig) = reg.class_sig_canonicalizer.get_ref(class_sig_id as usize).cloned() {
                    c.set_signature(reg, &sig);
                    reg.register_class(class_sig_id, c.clone());
                }
                c
            }
        }
    } else {
        crate::model::ark_class::ArkClass::new(ctx.declaring_file_id, ctx.declaring_namespace_sig_id)
    };
    let mut ir_arena = crate::base::ir::IrArena::new();
    let mut cfgs: Vec<crate::graph::cfg::Cfg> = Vec::new();
    let mtd = crate::model::builder::ark_method_builder::build_ark_method_from_class(reg, &mut ir_arena, &mut cfgs, arena, node, text, &mut cls, 0, None);
    if class_sig_id > 0 {
        reg.register_class(cls.get_class_sig_id(), cls.clone());
    }
    match mtd.get_signature(reg).cloned() {
        Some(s) => reg.function_type_id(&s, None),
        None => reg.unknown_type_id(),
    }
}

pub fn build_type_parameters(reg: &mut Registry, arena: &Arena, type_params: &[NodeId], text: &[u16], ctx: &TypeBuildContext) -> Vec<u32> {
    let mut generic_types = Vec::new();
    let index = match ctx.kind {
        TypeContextKind::Method => ctx.class_generics.len() as u32,
        _ => 0,
    };
    for (offset, &tp) in type_params.iter().enumerate() {
        let id = ts_node2_type(reg, arena, tp, text, ctx, Some(index + offset as u32));
        if matches!(reg.type_canonicalizer.get(id), Some(TypeData::Generic { .. })) {
            generic_types.push(id);
        }
    }
    generic_types
}

fn replace_unclear_generic_type(reg: &mut Registry, type_id: u32, ctx: &TypeBuildContext) -> u32 {
    let t = match reg.type_canonicalizer.get(type_id) {
        Some(t) => t,
        None => return type_id,
    };
    if let TypeData::UnclearReference { name, real_generic_type_ids } = t {
        if let Some(gid) = lookup_generic_type_by_name(reg, ctx, &name) {
            return gid;
        }
        match real_generic_type_ids {
            None => type_id,
            Some(ids) => {
                let mut new_ids = ids.clone();
                for id in &mut new_ids {
                    if matches!(reg.type_canonicalizer.get(*id), Some(TypeData::UnclearReference { .. })) {
                        *id = replace_unclear_generic_type(reg, *id, ctx);
                    }
                }
                reg.unclear_reference_type_id(&name, Some(new_ids))
            }
        }
    } else {
        type_id
    }
}

pub fn build_generic_type(reg: &mut Registry, type_id: u32, ctx: &TypeBuildContext) -> u32 {
    let t = reg.type_canonicalizer.get(type_id).unwrap_or(TypeData::Unknown);
    match t {
        TypeData::UnclearReference { .. } => replace_unclear_generic_type(reg, type_id, ctx),
        TypeData::Union { type_ids, curr_type_id } => {
            let mut member_ids = type_ids.clone();
            for id in &mut member_ids {
                if matches!(reg.type_canonicalizer.get(*id), Some(TypeData::UnclearReference { .. })) {
                    *id = replace_unclear_generic_type(reg, *id, ctx);
                }
            }
            reg.union_type_id(&member_ids, curr_type_id)
        }
        TypeData::Tuple { type_ids, readonly_flag } => {
            let mut member_ids = type_ids.clone();
            for id in &mut member_ids {
                if matches!(reg.type_canonicalizer.get(*id), Some(TypeData::UnclearReference { .. })) {
                    *id = replace_unclear_generic_type(reg, *id, ctx);
                }
            }
            reg.tuple_type_id(&member_ids, readonly_flag)
        }
        TypeData::Array {
            base_type_id,
            dimension,
            readonly_flag,
        } => {
            if matches!(reg.type_canonicalizer.get(base_type_id), Some(TypeData::UnclearReference { .. })) {
                let new_base = replace_unclear_generic_type(reg, base_type_id, ctx);
                reg.array_type_id(new_base, dimension, readonly_flag)
            } else {
                type_id
            }
        }
        TypeData::Function { method_sig_id, temp_sig_id, .. } => {
            let formal_from_temp = temp_sig_id.map(|t| reg.temp_method_sig_canonicalizer.get_replacement(t as usize)).unwrap_or(-1);
            let ret_id = if method_sig_id >= 0 {
                reg.method_sig_canonicalizer.get(method_sig_id as usize).map(|s| s.method_sub_signature.return_type_id)
            } else if formal_from_temp >= 0 {
                reg.method_sig_canonicalizer.get(formal_from_temp as usize).map(|s| s.method_sub_signature.return_type_id)
            } else if let Some(t) = temp_sig_id {
                reg.temp_method_sig_canonicalizer.get(t as usize).map(|s| s.method_sub_signature.return_type_id)
            } else {
                None
            };
            if let Some(ret_id) = ret_id {
                if matches!(reg.type_canonicalizer.get(ret_id), Some(TypeData::UnclearReference { .. })) {
                    let new_ret = replace_unclear_generic_type(reg, ret_id, ctx);
                    if method_sig_id >= 0 {
                        if let Some(s) = reg.method_sig_canonicalizer.get_mut(method_sig_id as usize) {
                            s.method_sub_signature.return_type_id = new_ret;
                        }
                    } else if formal_from_temp >= 0 {
                        if let Some(s) = reg.method_sig_canonicalizer.get_mut(formal_from_temp as usize) {
                            s.method_sub_signature.return_type_id = new_ret;
                        }
                    } else if let Some(t) = temp_sig_id {
                        if let Some(s) = reg.temp_method_sig_canonicalizer.get_mut(t as usize) {
                            s.method_sub_signature.return_type_id = new_ret;
                        }
                    }
                }
            }
            type_id
        }
        _ => type_id,
    }
}

fn resolve_namespace_class_type(reg: &mut Registry, ctx: &TypeBuildContext, name: &str, real_generic_type_ids: Option<Vec<u32>>) -> Option<u32> {
    let namespace_id = ctx.declaring_namespace_sig_id?;
    if namespace_id < 0 {
        return None;
    }
    let candidates = reg
        .class_ns_name_index
        .get(&(crate::base::ids::NamespaceId::new(namespace_id), name.to_string()))
        .cloned()
        .unwrap_or_default();
    for id in candidates {
        let Some(signature) = reg.class_sig_canonicalizer.get(id.get().max(0) as usize) else {
            continue;
        };
        let signature = signature.clone();
        let reals = pad_class_type_arguments(reg, &signature, real_generic_type_ids);
        return Some(reg.class_type_id(&signature, reals));
    }
    None
}

fn pad_class_type_arguments(reg: &mut Registry, signature: &crate::model::ark_signature::ClassSignature, real_generic_type_ids: Option<Vec<u32>>) -> Option<Vec<u32>> {
    let mut reals = real_generic_type_ids?;
    let class_id = reg.class_sig_canonicalizer.get_existing_id(signature);
    let class = if class_id >= 0 { reg.class_sig_canonicalizer.get_model(class_id as usize).cloned() } else { None };
    let Some(generic_ids) = class.and_then(|class| class.get_generic_type_ids().map(|ids| ids.to_vec())) else {
        return Some(reals);
    };
    for &generic_id in generic_ids.get(reals.len()..).unwrap_or_default() {
        let default_type_id = match reg.type_canonicalizer.get(generic_id) {
            Some(TypeData::Generic { default_type_id, .. }) => default_type_id.unwrap_or_else(|| reg.unknown_type_id()),
            _ => reg.unknown_type_id(),
        };
        reals.push(default_type_id);
    }
    Some(reals)
}
