use arkanalyzer_core::model::ark_export::ExportInfo;
use arkanalyzer_core::model::ark_import::ImportInfo;
use serde_json::{json, Value};

fn opt_str(v: &Value) -> Option<String> {
    if v.is_null() { None } else { Some(v.as_str().unwrap().to_string()) }
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let ops: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut out: Vec<Value> = Vec::new();
    for o in ops.as_array().unwrap() {
        let op = o["op"].as_str().unwrap();
        let r = match op {
            "exportType" => {
                let mut e = ExportInfo::default();
                e.export_clause_name = "foo".to_string();
                e.set_export_clause_type(o["type"].as_u64().unwrap() as u32);
                json!(e.get_export_clause_type())
            }
            "exportOriginName" => {
                let mut e = ExportInfo::default();
                e.export_clause_name = o["clause"].as_str().unwrap().to_string();
                e.name_before_as = opt_str(&o["nameBeforeAs"]);
                json!(e.get_origin_name())
            }
            "exportIsDefault" => {
                let mut e = ExportInfo::default();
                e.export_clause_name = "foo".to_string();
                e.base.set_modifiers(o["modifiers"].as_u64().unwrap() as u32);
                e.export_from = opt_str(&o["from"]);
                e.name_before_as = opt_str(&o["nameBeforeAs"]);
                json!(e.is_default())
            }
            "importType" => {
                let mut i = ImportInfo::default();
                i.set_import_type_tag(o["type"].as_u64().unwrap() as u32);
                json!({"tag": i.get_import_type_tag(), "str": i.get_import_type()})
            }
            "importOriginName" => {
                let mut i = ImportInfo::default();
                i.import_clause_name = o["clause"].as_str().unwrap().to_string();
                i.name_before_as = opt_str(&o["nameBeforeAs"]);
                json!(i.get_origin_name())
            }
            "importIsDefault" => {
                let mut i = ImportInfo::default();
                i.set_import_type_tag(o["type"].as_u64().unwrap() as u32);
                i.name_before_as = opt_str(&o["nameBeforeAs"]);
                json!(i.is_default())
            }
            _ => panic!("bad op {op}"),
        };
        out.push(r);
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}