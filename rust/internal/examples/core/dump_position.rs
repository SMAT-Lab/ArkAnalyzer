use arkanalyzer_core::base::position::{get_col_no, get_line_no, set_line_col, FullPosition, LineColPosition};
use serde_json::{json, Value};

fn starts(v: &Value) -> Vec<u32> {
    v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect()
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let ops: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut out: Vec<Value> = Vec::new();
    for o in ops.as_array().unwrap() {
        let op = o["op"].as_str().unwrap();
        let r = match op {
            "setLineCol" => json!(set_line_col(o["line"].as_u64().unwrap() as u32, o["col"].as_u64().unwrap() as u32)),
            "getLineNo" => json!(get_line_no(o["packed"].as_i64().unwrap() as i32)),
            "getColNo" => json!(get_col_no(o["packed"].as_i64().unwrap() as i32)),
            "lineColPos" => {
                let p = LineColPosition::new(o["line"].as_u64().unwrap() as u32, o["col"].as_u64().unwrap() as u32);
                json!({"line": p.get_line_no(), "col": p.get_col_no()})
            }
            "fullPos" => {
                let fp = FullPosition::new(
                    o["fl"].as_u64().unwrap() as u32,
                    o["fc"].as_u64().unwrap() as u32,
                    o["ll"].as_u64().unwrap() as u32,
                    o["lc"].as_u64().unwrap() as u32,
                );
                json!({"fl": fp.get_first_line(), "fc": fp.get_first_col(), "ll": fp.get_last_line(), "lc": fp.get_last_col()})
            }
            "buildLineCol" => {
                let ls = starts(&o["lineStarts"]);
                let p = LineColPosition::build_from_offsets(&ls, o["offset"].as_u64().unwrap() as u32);
                json!({"line": p.get_line_no(), "col": p.get_col_no()})
            }
            "buildFull" => {
                let ls = starts(&o["lineStarts"]);
                let fp = FullPosition::build_from_offsets(&ls, o["start"].as_u64().unwrap() as u32, o["end"].as_u64().unwrap() as u32);
                json!({"fl": fp.get_first_line(), "fc": fp.get_first_col(), "ll": fp.get_last_line(), "lc": fp.get_last_col()})
            }
            "merge" => {
                let left = FullPosition::new(1, 2, 3, 4);
                let right = FullPosition::new(5, 6, 7, 8);
                let m = FullPosition::merge(&left, &right);
                json!({"fl": m.get_first_line(), "fc": m.get_first_col(), "ll": m.get_last_line(), "lc": m.get_last_col()})
            }
            _ => panic!("bad op {op}"),
        };
        out.push(r);
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}