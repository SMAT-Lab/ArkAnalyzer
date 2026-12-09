use arkanalyzer_core::utils::int_map::IntMap;
use arkanalyzer_core::utils::packed_sparse_map::PackedSparseMap;
use serde_json::{json, Value};

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let ops: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut im = IntMap::new(8, 4);
    let mut psm = PackedSparseMap::new(2, 1024);
    let mut counter = 0i32;
    let mut out: Vec<Value> = Vec::new();
    for o in ops.as_array().unwrap() {
        let m = o["m"].as_str().unwrap();
        if m == "int" {
            let op = o["op"].as_str().unwrap();
            let key = o["key"].as_u64().unwrap() as usize;
            let value = o["value"].as_i64().unwrap() as i32;
            let r = match op {
                "add" => {
                    im.add(key, value);
                    Value::Null
                }
                "contains" => json!(im.contains(key, value)),
                "addUnique" => json!(im.add_unique(key, value)),
                "getAsArray" => json!(im.get_as_array(key)),
                "has" => json!(im.has(key)),
                _ => panic!("bad op {op}"),
            };
            out.push(r);
        } else {
            let owner = o["owner"].as_u64().unwrap() as usize;
            let key = o["key"].as_i64().unwrap() as i32;
            let r = psm.get_or_insert(owner, key, || {
                counter += 1;
                counter
            });
            out.push(json!(r));
        }
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}