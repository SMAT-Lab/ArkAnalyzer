use arkanalyzer_core::base::r#type::{type_to_string, TypeData};
use arkanalyzer_core::common::registry::Registry;
use arkanalyzer_core::model::builder::ts_node2_type::{build_generic_type, build_type_parameters, ts_node2_type, TypeBuildContext};
use serde_json::{json, Value};

fn make_generics(reg: &mut Registry, names: &Value) -> Vec<u32> {
    names.as_array().map(|a| a.iter().enumerate().map(|(i, n)| reg.generic_type_id(n.as_str().unwrap(), None, None, i as u32)).collect()).unwrap_or_default()
}

fn parse_src(src: &str) -> (arkanalyzer_parser::ast::Arena, arkanalyzer_parser::ast::NodeId, Vec<u16>) {
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, Vec::new(), String::new(), String::new(), Vec::new());
    let utf16: Vec<u16> = src.encode_utf16().collect();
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
        match o["op"].as_str().unwrap() {
            "generic" => {
                let src = format!("type __X = {};", o["annot"].as_str().unwrap());
                let (arena, stmt, utf16) = parse_src(&src);
                let node = arena.get(stmt).node_field("type").unwrap();
                let type_id = ts_node2_type(&mut reg, &arena, node, &utf16, &ctx, None);
                let result = build_generic_type(&mut reg, type_id, &ctx);
                let t = reg.type_canonicalizer.get(result).unwrap_or(TypeData::Unknown);
                out.push(json!({"str": type_to_string(&reg, result), "unclear": t.is_unclear(&reg)}));
            }
            "typeparams" => {
                let src = o["src"].as_str().unwrap();
                let (arena, stmt, utf16) = parse_src(src);
                let tp_nodes = if o["methodMember"].is_null() {
                    arena.get(stmt).nodes_field("typeParameters")
                } else {
                    let member_name = o["methodMember"].as_str().unwrap();
                    let members = arena.get(stmt).nodes_field("members");
                    let member = members.iter().find(|&&m| {
                        arena.get(m).node_field("name").map(|n| arena.get(n).str_field("escapedText") == Some(member_name)).unwrap_or(false)
                    }).unwrap();
                    arena.get(*member).nodes_field("typeParameters")
                };
                let generics = build_type_parameters(&mut reg, &arena, &tp_nodes, &utf16, &ctx);
                let strs: Vec<String> = generics.iter().map(|&id| type_to_string(&reg, id)).collect();
                out.push(json!(strs));
            }
            other => panic!("unknown op {}", other),
        }
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}