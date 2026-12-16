use arkanalyzer_core::base::r#type::{type_to_string, LiteralValue, TypeData};
use arkanalyzer_core::common::registry::Registry;
use arkanalyzer_core::model::ark_signature::{ClassSignature, FileSignature};
use serde_json::{json, Value};

fn ids_of(v: &Value) -> Vec<u32> {
    v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect()
}
fn opt_ids(v: &Value) -> Option<Vec<u32>> {
    if v.is_null() { None } else { Some(ids_of(v)) }
}
fn opt_bool(v: &Value) -> Option<bool> {
    if v.is_null() { None } else { Some(v.as_bool().unwrap()) }
}

fn singleton(reg: &mut Registry, name: &str) -> u32 {
    let td = match name {
        "any" => TypeData::Any,
        "unknown" => TypeData::Unknown,
        "number" => TypeData::Number,
        "string" => TypeData::String,
        "boolean" => TypeData::Boolean,
        "bigint" => TypeData::BigInt,
        "null" => TypeData::Null,
        "undefined" => TypeData::Undefined,
        "void" => TypeData::Void,
        "never" => TypeData::Never,
        _ => panic!("bad singleton {name}"),
    };
    let unclear = matches!(td, TypeData::Unknown);
    reg.type_canonicalizer.get_or_create_id(&td, unclear)
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let ops: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut reg = Registry::new();
    let mut out: Vec<Value> = Vec::new();
    for o in ops.as_array().unwrap() {
        let op = o["op"].as_str().unwrap();
        let r = match op {
            "singleton" => {
                let id = singleton(&mut reg, o["name"].as_str().unwrap());
                json!(type_to_string(&reg, id))
            }
            "literal" => {
                let v = &o["value"];
                let lit = if v.is_string() { LiteralValue::Str(v.as_str().unwrap().to_string()) } else if v.is_boolean() { LiteralValue::Bool(v.as_bool().unwrap()) } else { LiteralValue::Number(v.as_f64().unwrap()) };
                let id = reg.literal_type_id(lit);
                json!(type_to_string(&reg, id))
            }
            "array" => {
                let id = reg.array_type_id(o["base"].as_u64().unwrap() as u32, o["dim"].as_u64().unwrap() as u32, opt_bool(&o["readonly"]));
                json!(type_to_string(&reg, id))
            }
            "union" => {
                let id = reg.union_type_id(&ids_of(&o["ids"]), 0);
                json!(type_to_string(&reg, id))
            }
            "intersection" => {
                let id = reg.intersection_type_id(&ids_of(&o["ids"]));
                json!(type_to_string(&reg, id))
            }
            "tuple" => {
                let id = reg.tuple_type_id(&ids_of(&o["ids"]), opt_bool(&o["readonly"]));
                json!(type_to_string(&reg, id))
            }
            "unclearRef" => {
                let id = reg.unclear_reference_type_id(o["name"].as_str().unwrap(), opt_ids(&o["ids"]));
                json!(type_to_string(&reg, id))
            }
            "classType" => {
                let sig = ClassSignature::new(o["name"].as_str().unwrap(), o["fileId"].as_i64().unwrap() as i32, if o["nsId"].is_null() { None } else { Some(o["nsId"].as_i64().unwrap() as i32) });
                if !sig.is_unclear() {
                    reg.class_sig_canonicalizer.get_or_create_id(&sig);
                }
                let id = reg.class_type_id(&sig, opt_ids(&o["ids"]));
                json!(type_to_string(&reg, id))
            }
            "fileSig" => {
                let f = FileSignature::new(o["project"].as_str().unwrap(), o["file"].as_str().unwrap());
                json!(f.to_string_repr())
            }
            "classSig" => {
                let sig = ClassSignature::new(o["name"].as_str().unwrap(), o["fileId"].as_i64().unwrap() as i32, if o["nsId"].is_null() { None } else { Some(o["nsId"].as_i64().unwrap() as i32) });
                json!(sig.to_string_repr(&reg))
            }
            _ => panic!("bad op {op}"),
        };
        out.push(r);
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}