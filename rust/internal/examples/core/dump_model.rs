use arkanalyzer_core::model::ark_base_model::{modifier_type, modifiers2string_array};
use arkanalyzer_core::model::ark_class::ArkClass;
use arkanalyzer_core::model::ark_field::ArkField;
use serde_json::{json, Value};

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let ops: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut out: Vec<Value> = Vec::new();
    for o in ops.as_array().unwrap() {
        let op = o["op"].as_str().unwrap();
        let r = match op {
            "classCategory" => {
                let mut c = ArkClass::default();
                c.set_category(o["category"].as_u64().unwrap() as u32);
                json!(c.get_category())
            }
            "fieldCategory" => {
                let mut f = ArkField::default();
                f.set_category(o["category"].as_u64().unwrap() as u32);
                json!(f.get_category())
            }
            "fieldTokens" => {
                let mut f = ArkField::default();
                f.set_question_token(o["question"].as_bool().unwrap());
                f.set_exclamation_token(o["exclamation"].as_bool().unwrap());
                json!({"q": f.get_question_token(), "e": f.get_exclamation_token()})
            }
            "fieldModifiers" => {
                let mut f = ArkField::default();
                f.base.set_modifiers(o["modifiers"].as_u64().unwrap() as u32);
                json!({"mod": f.base.get_modifiers(), "isStatic": f.base.is_static(), "isReadonly": f.base.is_readonly(), "isExport": f.base.is_export(), "isDeclare": f.base.is_declare(), "strs": modifiers2string_array(f.base.get_modifiers())})
            }
            "fieldAddRemove" => {
                let mut f = ArkField::default();
                f.base.add_modifier(modifier_type::PUBLIC);
                f.base.add_modifier(modifier_type::STATIC);
                f.base.remove_modifier(modifier_type::PUBLIC);
                json!({"mod": f.base.get_modifiers(), "isStatic": f.base.is_static()})
            }
            _ => panic!("bad op {op}"),
        };
        out.push(r);
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}