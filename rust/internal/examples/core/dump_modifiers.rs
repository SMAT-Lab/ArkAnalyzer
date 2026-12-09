use arkanalyzer_core::model::ark_base_model::{modifier_kind2_enum, modifiers2string_array};
use serde_json::{json, Value};

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let ops: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut out: Vec<Value> = Vec::new();
    for o in ops.as_array().unwrap() {
        let op = o["op"].as_str().unwrap();
        let r = match op {
            "mod2str" => json!(modifiers2string_array(o["modifiers"].as_u64().unwrap() as u32)),
            "kind2enum" => json!(modifier_kind2_enum(o["kind"].as_u64().unwrap() as u16)),
            _ => panic!("bad op {op}"),
        };
        out.push(r);
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}