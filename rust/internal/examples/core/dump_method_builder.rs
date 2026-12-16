use arkanalyzer_core::base::position::build_line_starts;
use arkanalyzer_core::base::r#type::type_to_string;
use arkanalyzer_core::common::registry::Registry;
use arkanalyzer_core::model::ark_signature::ClassSignature;
use arkanalyzer_core::model::builder::method_builder::{build_method_name, build_nested_method_name, build_parameters, build_return_type};
use arkanalyzer_core::model::builder::ts_node2_type::TypeBuildContext;
use indexmap::IndexMap;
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

fn param_snap(reg: &Registry, p: &arkanalyzer_core::model::ark_signature::MethodParameter) -> Value {
    let elems = |es: &[arkanalyzer_core::model::ark_signature::BindingPatternParameter]| -> Vec<Value> {
        es.iter().map(|e| json!({"propertyName": e.property_name, "name": e.name, "optional": e.optional})).collect()
    };
    json!({
        "name": p.name,
        "type": type_to_string(reg, p.type_id),
        "optional": p.optional,
        "rest": p.rest_flag,
        "obj": elems(&p.obj_elements),
        "arr": elems(&p.array_elements),
    })
}

fn main() {
    let ops_path = std::env::args().nth(1).unwrap();
    let ops: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&ops_path).unwrap()).unwrap();
    let mut reg = Registry::new();
    let mut out: Vec<Value> = Vec::new();
    for o in &ops {
        match o["op"].as_str().unwrap() {
            "params" => {
                let class_generics = make_generics(&mut reg, &o["classGenericNames"]);
                let ctx = TypeBuildContext::method(&[], &class_generics);
                let src = o["src"].as_str().unwrap();
                let (arena, stmt, utf16) = parse_src(src);
                let line_starts = build_line_starts(&utf16);
                let member_name = o["member"].as_str().unwrap();
                let members = arena.get(stmt).nodes_field("members");
                let member = *members.iter().find(|&&m| arena.get(m).node_field("name").map(|n| arena.get(n).str_field("escapedText") == Some(member_name)).unwrap_or(false)).unwrap();
                let params = arena.get(member).nodes_field("parameters");
                let mut positions = IndexMap::new();
                let result = build_parameters(&mut reg, &arena, &params, &utf16, &ctx, &line_starts, &mut positions);
                let snaps: Vec<Value> = result.iter().map(|p| param_snap(&reg, p)).collect();
                let pos: Vec<Value> = positions.iter().map(|(k, v)| json!([k, v.get_first_line(), v.get_first_col(), v.get_last_line(), v.get_last_col()])).collect();
                out.push(json!({"params": snaps, "positions": pos}));
            }
            "returnType" => {
                let class_generics = make_generics(&mut reg, &o["classGenericNames"]);
                let ctx = TypeBuildContext::method(&[], &class_generics);
                let cls_sig = ClassSignature::new("C", 1, None);
                let src = o["src"].as_str().unwrap();
                let (arena, stmt, utf16) = parse_src(src);
                let members = arena.get(stmt).nodes_field("members");
                let mut results = Vec::new();
                for m in members {
                    let name = arena.get(m).node_field("name").map(|n| arena.get(n).str_field("escapedText").unwrap_or("").to_string()).unwrap_or_default();
                    let type_node = arena.get(m).node_field("type");
                    let id = build_return_type(&mut reg, &arena, type_node, &utf16, &ctx, Some(&cls_sig), Some(class_generics.clone()));
                    results.push(json!({"name": name, "str": type_to_string(&reg, id)}));
                }
                out.push(json!(results));
            }
            "nested" => {
                let cases = o["cases"].as_array().unwrap();
                let results: Vec<String> = cases.iter().map(|c| build_nested_method_name(c[0].as_str().unwrap(), c[1].as_str().unwrap())).collect();
                out.push(json!(results));
            }
            "methodName" => {
                let src = o["src"].as_str().unwrap();
                let (arena, stmt, utf16) = parse_src(src);
                let member_name = o["member"].as_str().unwrap();
                let members = arena.get(stmt).nodes_field("members");
                let member = *members.iter().find(|&&m| arena.get(m).node_field("name").map(|n| arena.get(n).str_field("escapedText") == Some(member_name)).unwrap_or(false)).unwrap();
                let mut counter = o["counter"].as_u64().unwrap_or(0) as u32;
                let declaring = o["declaring"].as_str();
                let name = build_method_name(&arena, member, &utf16, &mut counter, declaring);
                out.push(json!({"name": name, "counter": counter}));
            }
            other => panic!("unknown op {}", other),
        }
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}