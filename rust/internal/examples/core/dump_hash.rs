use arkanalyzer_core::utils::hash_utils::{hash_combine_optional_u32, hash_combine_u32, hash_string32_units};
use serde_json::Value;

fn units_of(v: &Value) -> Vec<u16> {
    v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u16).collect()
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let cases: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut out = Vec::new();
    for c in cases.as_array().unwrap() {
        let op = c["op"].as_str().unwrap();
        let r = match op {
            "str" => hash_string32_units(&units_of(&c["units"])),
            "combine" => hash_combine_u32(c["seed"].as_u64().unwrap() as u32, c["value"].as_u64().unwrap() as u32),
            "optU32" => {
                let seed = c["seed"].as_u64().unwrap() as u32;
                let v = if c["value"].is_null() { None } else { Some(c["value"].as_u64().unwrap() as u32) };
                hash_combine_optional_u32(seed, v)
            }
            "optStr" => {
                let seed = c["seed"].as_u64().unwrap() as u32;
                if c["units"].is_null() {
                    hash_combine_u32(seed, 0)
                } else {
                    let u = units_of(&c["units"]);
                    if u.is_empty() {
                        hash_combine_u32(seed, 0)
                    } else {
                        hash_combine_u32(hash_combine_u32(seed, 1), hash_string32_units(&u))
                    }
                }
            }
            _ => panic!("bad op {op}"),
        };
        out.push(r);
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}