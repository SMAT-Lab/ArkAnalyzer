use arkanalyzer_core::base::position::build_line_starts;
use arkanalyzer_core::base::r#type::type_to_string;
use arkanalyzer_core::common::registry::Registry;
use arkanalyzer_core::model::ark_base_model::modifier_type;
use arkanalyzer_core::model::ark_signature::ClassSignature;
use arkanalyzer_core::model::builder::method_builder::build_method_signature;
use serde_json::{json, Value};

fn make_generics(reg: &mut Registry, names: &Value) -> Vec<u32> {
    names.as_array().map(|a| a.iter().enumerate().map(|(i, n)| reg.generic_type_id(n.as_str().unwrap(), None, None, i as u32)).collect()).unwrap_or_default()
}

fn main() {
    let ops_path = std::env::args().nth(1).unwrap();
    let ops: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&ops_path).unwrap()).unwrap();
    let mut reg = Registry::new();
    let mut out: Vec<Value> = Vec::new();
    for o in &ops {
        let class_generics = make_generics(&mut reg, &o["classGenericNames"]);
        let cls_sig = ClassSignature::new("C", 1, None);
        let cls_sig_id = reg.class_sig_canonicalizer.get_or_create_id(&cls_sig) as i32;
        let src = o["src"].as_str().unwrap();
        let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, Vec::new(), String::new(), String::new(), Vec::new());
        let utf16: Vec<u16> = src.encode_utf16().collect();
        let line_starts = build_line_starts(&utf16);
        let stmt = arena.children(root)[0];
        let member_name = o["member"].as_str().unwrap();
        let members = arena.get(stmt).nodes_field("members");
        let member = *members.iter().find(|&&m| arena.get(m).node_field("name").map(|n| arena.get(n).str_field("escapedText") == Some(member_name)).unwrap_or(false)).unwrap();
        let mut counter = 0u32;
        let build = build_method_signature(&mut reg, &arena, member, &utf16, &class_generics, cls_sig_id, None, &cls_sig, &mut counter, None, &line_starts);
        let generics: Vec<String> = build.generic_type_ids.iter().map(|&id| type_to_string(&reg, id)).collect();
        out.push(json!({
            "sig": build.signature.to_string_repr(&reg),
            "static": build.modifiers & modifier_type::STATIC != 0,
            "generics": generics,
            "impl": build.is_implementation,
        }));
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}