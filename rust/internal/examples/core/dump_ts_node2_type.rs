use arkanalyzer_core::base::r#type::type_to_string;
use arkanalyzer_core::common::registry::Registry;
use arkanalyzer_core::model::builder::ts_node2_type::{ts_node2_type, TypeBuildContext};
use serde_json::{json, Value};

fn make_generics(reg: &mut Registry, names: &Value) -> Vec<u32> {
    names.as_array().map(|a| a.iter().enumerate().map(|(i, n)| reg.generic_type_id(n.as_str().unwrap(), None, None, i as u32)).collect()).unwrap_or_default()
}

fn snap(reg: &Registry, id: u32) -> Value {
    let t = reg.type_canonicalizer.get(id).unwrap_or(arkanalyzer_core::base::r#type::TypeData::Unknown);
    json!({"str": type_to_string(reg, id), "unclear": t.is_unclear(reg)})
}

fn parse_first_stmt(path_text: &str) -> (arkanalyzer_parser::ast::Arena, arkanalyzer_parser::ast::NodeId, Vec<u16>) {
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", path_text, 99, 3, Vec::new(), String::new(), String::new(), Vec::new());
    let utf16: Vec<u16> = path_text.encode_utf16().collect();
    let stmt = arena.children(root)[0];
    (arena, stmt, utf16)
}

fn main() {
    let ops_path = std::env::args().nth(1).unwrap();
    let ops: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&ops_path).unwrap()).unwrap();
    let mut reg = Registry::new();
    let mut out: Vec<Value> = Vec::new();
    for o in &ops {
        let spec = &o["spec"];
        let class_generics = make_generics(&mut reg, &spec["classGenericNames"]);
        let method_generics = make_generics(&mut reg, &spec["methodGenericNames"]);
        let kind = spec["kind"].as_str().unwrap();
        let ctx = match kind {
            "class" => TypeBuildContext::class(&class_generics),
            "method" => TypeBuildContext::method(&method_generics, &class_generics),
            _ => TypeBuildContext::field(&class_generics),
        };
        let text = o["text"].as_str().unwrap();
        match o["op"].as_str().unwrap() {
            "annot" => {
                let src = format!("type __X = {};", text);
                let (arena, stmt, utf16) = parse_first_stmt(&src);
                let node = arena.get(stmt).node_field("type").unwrap();
                let id = ts_node2_type(&mut reg, &arena, node, &utf16, &ctx, None);
                out.push(snap(&reg, id));
            }
            "typeparam" => {
                let src = format!("class __C<{}> {{}}", text);
                let (arena, stmt, utf16) = parse_first_stmt(&src);
                let node = arena.get(stmt).nodes_field("typeParameters")[0];
                let index = o["index"].as_u64().unwrap() as u32;
                let id = ts_node2_type(&mut reg, &arena, node, &utf16, &ctx, Some(index));
                out.push(snap(&reg, id));
            }
            other => panic!("unknown op {}", other),
        }
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}