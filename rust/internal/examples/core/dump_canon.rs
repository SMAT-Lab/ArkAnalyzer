use arkanalyzer_core::utils::canonicalizer::{CanonKey, Canonicalizer};
use serde_json::{json, Value};

#[derive(Clone)]
struct Item {
    hash: u32,
    value: i32,
}

impl CanonKey for Item {
    fn get_hash_code(&self) -> u32 {
        self.hash
    }
    fn equals(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let ops: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut c: Canonicalizer<Item> = Canonicalizer::new();
    let mut out: Vec<Value> = Vec::new();
    for o in ops.as_array().unwrap() {
        let op = o["op"].as_str().unwrap();
        let r = match op {
            "getId" => {
                let item = Item { hash: o["hash"].as_u64().unwrap() as u32, value: o["value"].as_i64().unwrap() as i32 };
                json!(c.get_id(&item))
            }
            "getExistingId" => {
                let item = Item { hash: o["hash"].as_u64().unwrap() as u32, value: o["value"].as_i64().unwrap() as i32 };
                json!(c.get_existing_id(&item))
            }
            "get" => {
                let id = o["id"].as_u64().unwrap() as usize;
                match c.get(id) {
                    None => Value::Null,
                    Some(v) => json!({"hash": v.hash, "value": v.value}),
                }
            }
            "removeAt" => {
                c.remove_at(o["id"].as_u64().unwrap() as usize);
                Value::Null
            }
            "size" => json!(c.size()),
            "getStats" => {
                let s = c.get_stats();
                json!({"size": s.size, "bucketCount": s.bucket_count, "collisionCount": s.collision_count, "maxChainLength": s.max_chain_length})
            }
            _ => panic!("bad op {op}"),
        };
        out.push(r);
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}