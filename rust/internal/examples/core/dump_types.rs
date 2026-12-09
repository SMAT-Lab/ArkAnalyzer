use arkanalyzer_core::base::r#type::{LiteralValue, TypeData};
use arkanalyzer_core::common::registry::Registry;
use arkanalyzer_core::model::ark_signature::ClassSignature;
use serde_json::{json, Value};

fn kind_name(t: &TypeData) -> &'static str {
    match t {
        TypeData::Any => "AnyType",
        TypeData::Unknown => "UnknownType",
        TypeData::Boolean => "BooleanType",
        TypeData::Number => "NumberType",
        TypeData::BigInt => "BigIntType",
        TypeData::String => "StringType",
        TypeData::Null => "NullType",
        TypeData::Undefined => "UndefinedType",
        TypeData::Void => "VoidType",
        TypeData::Never => "NeverType",
        TypeData::Literal { .. } => "LiteralType",
        TypeData::UnclearReference { .. } => "UnclearReferenceType",
        TypeData::Union { .. } => "UnionType",
        TypeData::Intersection { .. } => "IntersectionType",
        TypeData::Array { .. } => "ArrayType",
        TypeData::Tuple { .. } => "TupleType",
        TypeData::Class { .. } => "ClassType",
        TypeData::Generic { .. } => "GenericType",
        TypeData::Function { .. } => "FunctionType",
        TypeData::Closure { .. } => "ClosureType",
        TypeData::Keyof { .. } => "KeyofTypeExpr",
        TypeData::TypeQuery { .. } => "TypeQueryExpr",
        TypeData::AliasType { .. } => "AliasTypeExpr",
        TypeData::LexicalEnv { .. } => "LexicalEnvType",
    }
}

fn ids_of(v: &Value) -> Vec<u32> {
    v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect()
}

fn opt_ids(v: &Value) -> Option<Vec<u32>> {
    if v.is_null() { None } else { Some(ids_of(v)) }
}

fn opt_bool(v: &Value) -> Option<bool> {
    if v.is_null() { None } else { Some(v.as_bool().unwrap()) }
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let ops: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut reg = Registry::new();
    let mut out: Vec<Value> = Vec::new();
    for o in ops.as_array().unwrap() {
        let op = o["op"].as_str().unwrap();
        let r = match op {
            "numberID" => json!(reg.number_type_id()),
            "stringID" => json!(reg.string_type_id()),
            "booleanID" => json!(reg.boolean_type_id()),
            "anyID" => json!(reg.any_type_id()),
            "unknownID" => json!(reg.unknown_type_id()),
            "literalTrueID" => json!(reg.literal_type_id(LiteralValue::Bool(true))),
            "literalFalseID" => json!(reg.literal_type_id(LiteralValue::Bool(false))),
            "get" => {
                let id = o["id"].as_u64().unwrap() as u32;
                match reg.type_canonicalizer.get(id) {
                    None => Value::Null,
                    Some(t) => json!(kind_name(&t)),
                }
            }
            "array" => {
                let base = o["base"].as_u64().unwrap() as u32;
                let dim = o["dim"].as_u64().unwrap() as u32;
                json!(reg.array_type_id(base, dim, opt_bool(&o["readonly"])))
            }
            "union" => {
                let ids = ids_of(&o["ids"]);
                let curr = o["curr"].as_u64().unwrap() as u32;
                json!(reg.union_type_id(&ids, curr))
            }
            "intersection" => json!(reg.intersection_type_id(&ids_of(&o["ids"]))),
            "tuple" => json!(reg.tuple_type_id(&ids_of(&o["ids"]), opt_bool(&o["readonly"]))),
            "getExistingTuple" => {
                let ids = ids_of(&o["ids"]);
                let unclear = ids.iter().any(|&id| arkanalyzer_core::utils::type_utils::is_unclear(id));
                let td = TypeData::Tuple { type_ids: ids, readonly_flag: opt_bool(&o["readonly"]) };
                match reg.type_canonicalizer.get_existing_id(&td, unclear) {
                    None => Value::Null,
                    Some(id) => json!(id),
                }
            }
            "literal" => {
                let v = &o["value"];
                let lit = if v.is_string() {
                    LiteralValue::Str(v.as_str().unwrap().to_string())
                } else if v.is_boolean() {
                    LiteralValue::Bool(v.as_bool().unwrap())
                } else {
                    LiteralValue::Number(v.as_f64().unwrap())
                };
                json!(reg.literal_type_id(lit))
            }
            "unclearRef" => {
                let name = o["name"].as_str().unwrap();
                json!(reg.unclear_reference_type_id(name, opt_ids(&o["ids"])))
            }
            "internClassSig" => {
                let name = o["name"].as_str().unwrap();
                let file_id = o["fileId"].as_i64().unwrap() as i32;
                let ns_id = if o["nsId"].is_null() { None } else { Some(o["nsId"].as_i64().unwrap() as i32) };
                let sig = ClassSignature::new(name, file_id, ns_id);
                reg.class_sig_canonicalizer.get_or_create_id(&sig);
                json!(reg.class_sig_canonicalizer.get_existing_id(&sig))
            }
            "classType" => {
                let name = o["name"].as_str().unwrap();
                let file_id = o["fileId"].as_i64().unwrap() as i32;
                let ns_id = if o["nsId"].is_null() { None } else { Some(o["nsId"].as_i64().unwrap() as i32) };
                let sig = ClassSignature::new(name, file_id, ns_id);
                if !sig.is_unclear() {
                    reg.class_sig_canonicalizer.get_or_create_id(&sig);
                }
                json!(reg.class_type_id(&sig, opt_ids(&o["ids"])))
            }
            "size" => json!(reg.type_canonicalizer.size()),
            "formalSize" => json!(reg.type_canonicalizer.formal_size()),
            "tempSize" => json!(reg.type_canonicalizer.temp_size()),
            "resetUseCounts" => {
                reg.type_canonicalizer.reset_use_counts();
                Value::Null
            }
            "addUse" => {
                reg.type_canonicalizer.add_use(o["id"].as_u64().unwrap() as u32);
                Value::Null
            }
            "getUseCount" => json!(reg.type_canonicalizer.get_use_count(o["id"].as_u64().unwrap() as u32)),
            "sweepTemp" => json!(reg.type_canonicalizer.sweep_temp()),
            _ => panic!("bad op {op}"),
        };
        out.push(r);
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}