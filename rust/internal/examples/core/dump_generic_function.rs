use arkanalyzer_core::base::r#type::{type_to_string, TypeData};
use arkanalyzer_core::common::registry::Registry;
use arkanalyzer_core::model::ark_signature::{ClassSignature, MethodParameter, MethodSignature, MethodSubSignature};
use arkanalyzer_core::utils::canonicalizer::CanonKey;
use serde_json::{json, Value};

fn snap(reg: &Registry, id: u32) -> Value {
    let t = reg.type_canonicalizer.get(id).unwrap_or(TypeData::Unknown);
    json!({"id": id, "str": type_to_string(reg, id), "unclear": t.is_unclear(reg), "hash": t.get_hash_code()})
}

fn param(name: &str, type_id: u32) -> MethodParameter {
    MethodParameter { name: name.to_string(), type_id, optional: false, rest_flag: false, ..Default::default() }
}

fn main() {
    let mut reg = Registry::new();
    let mut out: Vec<Value> = Vec::new();
    let num_id = reg.number_type_id();
    let str_id = reg.string_type_id();

    let gt = reg.generic_type_id("T", None, None, 0);
    out.push(snap(&reg, gt));
    let gt2 = reg.generic_type_id("T", None, None, 0);
    out.push(snap(&reg, gt2));
    let gu = reg.generic_type_id("U", Some(num_id), None, 1);
    out.push(snap(&reg, gu));
    let gv = reg.generic_type_id("V", None, Some(str_id), 0);
    out.push(snap(&reg, gv));
    let gw = reg.generic_type_id("W", Some(num_id), Some(str_id), 2);
    out.push(snap(&reg, gw));
    let gc = reg.generic_type_id("C", None, Some(gt), 0);
    out.push(snap(&reg, gc));
    let gd = reg.generic_type_id("D", Some(gt), None, 3);
    out.push(snap(&reg, gd));

    let sig_list = ClassSignature::new("List", 1, None);
    reg.class_sig_canonicalizer.get_or_create_id(&sig_list);
    let list_sig_id = reg.class_sig_canonicalizer.get_existing_id(&sig_list) as i32;
    let sub_add = MethodSubSignature::new("add", vec![param("x", num_id)], str_id, false);
    let msig_add = MethodSignature::new(list_sig_id, sub_add, None);
    reg.method_sig_canonicalizer.get_or_create_id(&msig_add);
    let f1 = reg.function_type_id(&msig_add, None);
    out.push(snap(&reg, f1));
    let f2 = reg.function_type_id(&msig_add, None);
    out.push(snap(&reg, f2));
    let f3 = reg.function_type_id(&msig_add, Some(vec![gt]));
    out.push(snap(&reg, f3));

    let sub_static = MethodSubSignature::new("create", vec![], num_id, true);
    let msig_static = MethodSignature::new(list_sig_id, sub_static, None);
    reg.method_sig_canonicalizer.get_or_create_id(&msig_static);
    let f4 = reg.function_type_id(&msig_static, None);
    out.push(snap(&reg, f4));

    let mk_unclear = |reg: &mut Registry| -> MethodSignature {
        let stub_sig = ClassSignature::new("Stub", 0, None);
        let temp_class_id = reg.temp_class_sig_canonicalizer.register(stub_sig) as u32;
        let sub_unclear = MethodSubSignature::new("m", vec![param("a", str_id)], num_id, false);
        MethodSignature::new(-1, sub_unclear, Some(temp_class_id))
    };
    let msig_unclear1 = mk_unclear(&mut reg);
    let f5 = reg.function_type_id(&msig_unclear1, None);
    out.push(snap(&reg, f5));
    let msig_unclear2 = mk_unclear(&mut reg);
    let f6 = reg.function_type_id(&msig_unclear2, None);
    out.push(snap(&reg, f6));

    println!("{}", serde_json::to_string(&out).unwrap());
}