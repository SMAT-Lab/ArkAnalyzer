use arkanalyzer_core::base::r#type::type_to_string;
use arkanalyzer_core::common::registry::Registry;
use arkanalyzer_core::model::builder::builder_utils::{build_decorators, build_heritage_clauses, build_modifiers, build_type_from_pre_str, handle_property_access_expression, handle_qualified_name};
use arkanalyzer_parser::ast::{Arena, NodeId};
use arkanalyzer_parser::utilities::{can_have_modifiers, is_property_access_expression_kind, is_qualified_name_kind};
use serde_json::{json, Value};

fn parse_file(path: &str) -> (Arena, NodeId, Vec<u16>) {
    let text = std::fs::read_to_string(path).unwrap();
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options(path, &text, 99, 3, Vec::new(), String::new(), String::new(), Vec::new());
    let utf16: Vec<u16> = text.encode_utf16().collect();
    (arena, root, utf16)
}

fn collect(arena: &Arena, node: NodeId, pred: impl Fn(u16) -> bool + Copy, out: &mut Vec<NodeId>) {
    if pred(arena.get(node).kind) {
        out.push(node);
    }
    for child in arena.children(node) {
        collect(arena, child, pred, out);
    }
}

fn collect_heritage(arena: &Arena, node: NodeId, utf16: &[u16], out: &mut Vec<Value>) {
    let n = arena.get(node);
    if n.field("heritageClauses").is_some() {
        let clauses = build_heritage_clauses(arena, &n.nodes_field("heritageClauses"), utf16);
        let pairs: Vec<Value> = clauses.iter().map(|(k, v)| json!([k, v])).collect();
        out.push(json!({"pos": n.pos, "kind": n.kind, "clauses": pairs}));
    }
    for child in arena.children(node) {
        collect_heritage(arena, child, utf16, out);
    }
}

fn walk(arena: &Arena, node: NodeId, utf16: &[u16], out: &mut Vec<Value>) {
    if can_have_modifiers(arena.get(node).kind) {
        let n = arena.get(node);
        let decorators: Vec<Value> = build_decorators(arena, node, utf16)
            .iter()
            .map(|d| json!({"kind": d.kind, "content": d.content, "param": d.param}))
            .collect();
        out.push(json!({
            "pos": n.pos,
            "kind": n.kind,
            "modifiers": build_modifiers(arena, node),
            "decorators": decorators,
        }));
    }
    for child in arena.children(node) {
        walk(arena, child, utf16, out);
    }
}

fn main() {
    let ops_path = std::env::args().nth(1).unwrap();
    let ops: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&ops_path).unwrap()).unwrap();
    let mut reg = Registry::new();
    let mut out: Vec<Value> = Vec::new();
    for o in &ops {
        match o["op"].as_str().unwrap() {
            "preStr" => {
                let id = build_type_from_pre_str(&mut reg, o["preStr"].as_str().unwrap());
                out.push(json!(type_to_string(&reg, id)));
            }
            "nodes" => {
                let path = o["path"].as_str().unwrap();
                let (arena, root, utf16) = parse_file(path);
                let mut nodes = Vec::new();
                walk(&arena, root, &utf16, &mut nodes);
                out.push(json!(nodes));
            }
            "qualifiedNames" => {
                let path = o["path"].as_str().unwrap();
                let (arena, root, _utf16) = parse_file(path);
                let mut ids = Vec::new();
                collect(&arena, root, is_qualified_name_kind, &mut ids);
                let names: Vec<String> = ids.iter().map(|&id| handle_qualified_name(&arena, id)).collect();
                out.push(json!(names));
            }
            "propertyAccesses" => {
                let path = o["path"].as_str().unwrap();
                let (arena, root, _utf16) = parse_file(path);
                let mut ids = Vec::new();
                collect(&arena, root, is_property_access_expression_kind, &mut ids);
                let names: Vec<String> = ids.iter().map(|&id| handle_property_access_expression(&arena, id)).collect();
                out.push(json!(names));
            }
            "heritage" => {
                let path = o["path"].as_str().unwrap();
                let (arena, root, utf16) = parse_file(path);
                let mut result = Vec::new();
                collect_heritage(&arena, root, &utf16, &mut result);
                out.push(json!(result));
            }
            other => panic!("unknown op {}", other),
        }
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}