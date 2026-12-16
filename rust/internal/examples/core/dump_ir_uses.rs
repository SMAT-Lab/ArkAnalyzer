use arkanalyzer_core::base::constant::Constant;
use arkanalyzer_core::base::ir::{BinopExprData, FieldRefData, InvokeExprData, IrArena, LocalData, StmtKind, ValueData};
use arkanalyzer_core::common::registry::Registry;
use arkanalyzer_core::model::ark_signature::{ClassSignature, FieldSignature, MethodSignature, MethodSubSignature};
use serde_json::{json, Value};
use std::collections::HashMap;

fn local(name: &str) -> ValueData {
    ValueData::Local(LocalData { name: name.to_string(), type_id: 0, original_value: None, declaring_stmt: None, used_stmts: Vec::new(), const_flag: false })
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let ops: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut reg = Registry::new();
    let num_id = reg.number_type_id();
    let class_sig = ClassSignature::new("C", 1, None);
    let class_sig_id = reg.class_sig_canonicalizer.get_or_create_id(&class_sig) as i32;
    let field_sig = FieldSignature::new_class("f", class_sig_id, num_id, false, None);
    reg.field_sig_canonicalizer.get_or_create_id(&field_sig);
    let method_sig = MethodSignature::new(class_sig_id, MethodSubSignature::new("m", Vec::new(), num_id, false), None);
    reg.method_sig_canonicalizer.get_or_create_id(&method_sig);
    let class_type_id = reg.class_type_id(&class_sig, None);
    let string_type_id = reg.string_type_id();
    let mut arena = IrArena::new();
    let mut vlabel: HashMap<String, u32> = HashMap::new();
    let mut vname: Vec<String> = Vec::new();
    let mut slabel: HashMap<String, u32> = HashMap::new();

    let mut add_v = |arena: &mut IrArena, vname: &mut Vec<String>, vlabel: &mut HashMap<String, u32>, name: &str, v: ValueData| {
        let id = arena.add_value(v);
        vlabel.insert(name.to_string(), id);
        vname.push(name.to_string());
        id
    };

    let a = add_v(&mut arena, &mut vname, &mut vlabel, "a", local("a"));
    let b = add_v(&mut arena, &mut vname, &mut vlabel, "b", local("b"));
    let i = add_v(&mut arena, &mut vname, &mut vlabel, "i", local("i"));
    let c = add_v(&mut arena, &mut vname, &mut vlabel, "c", local("c"));
    let th = add_v(&mut arena, &mut vname, &mut vlabel, "this", local("this"));
    let k5 = add_v(&mut arena, &mut vname, &mut vlabel, "k5", ValueData::Constant(Constant::number("5", 3)));
    let arr = add_v(&mut arena, &mut vname, &mut vlabel, "arr", ValueData::ArrayRef { base: a, index: i });
    let field = FieldRefData { field_sig_id: 1, temp_field_sig_id: None, real_generic_type_ids: None, instantiated_type_id: None };
    let fld = add_v(&mut arena, &mut vname, &mut vlabel, "fld", ValueData::InstanceFieldRef { base: th, field, dynamic: false });
    let _p0 = add_v(&mut arena, &mut vname, &mut vlabel, "p0", ValueData::ParameterRef { index: 0, param_type_id: 3 });

    let inv = InvokeExprData { method_sig_id: 1, temp_method_sig_id: None, args: vec![a, b], real_generic_type_ids: None, instantiated_type_id: None, spread_flags: None };
    let sinv = add_v(&mut arena, &mut vname, &mut vlabel, "sinv", ValueData::StaticInvokeExpr { invoke: inv.clone() });
    let inv2 = InvokeExprData { method_sig_id: 1, temp_method_sig_id: None, args: vec![a, k5], real_generic_type_ids: None, instantiated_type_id: None, spread_flags: None };
    let iinv = add_v(&mut arena, &mut vname, &mut vlabel, "iinv", ValueData::InstanceInvokeExpr { base: th, invoke: inv2 });
    let binop = add_v(&mut arena, &mut vname, &mut vlabel, "binop", ValueData::NormalBinopExpr { binop: BinopExprData { op1: a, op2: b, operator: "+".to_string(), type_id: 0 } });
    let cond = add_v(&mut arena, &mut vname, &mut vlabel, "cond", ValueData::ConditionExpr { binop: BinopExprData { op1: a, op2: b, operator: "<".to_string(), type_id: 0 } });
    let _new = add_v(&mut arena, &mut vname, &mut vlabel, "new", ValueData::NewExpr { class_type_id });
    let _newarr = add_v(&mut arena, &mut vname, &mut vlabel, "newarr", ValueData::NewArrayExpr { base_type_id: num_id, size: a, from_literal: false });
    let _del = add_v(&mut arena, &mut vname, &mut vlabel, "del", ValueData::DeleteExpr { field: fld });
    let _await = add_v(&mut arena, &mut vname, &mut vlabel, "await", ValueData::AwaitExpr { promise: a });
    let _yield = add_v(&mut arena, &mut vname, &mut vlabel, "yield", ValueData::YieldExpr { yield_value: a });
    let _typeof = add_v(&mut arena, &mut vname, &mut vlabel, "typeof", ValueData::TypeOfExpr { op: a });
    let _instanceof = add_v(&mut arena, &mut vname, &mut vlabel, "instanceof", ValueData::InstanceOfExpr { op: a, check_type_id: class_type_id });
    let _cast = add_v(&mut arena, &mut vname, &mut vlabel, "cast", ValueData::CastExpr { op: a, type_id: num_id });
    let _phi = add_v(&mut arena, &mut vname, &mut vlabel, "phi", ValueData::PhiExpr { args: vec![a, b], arg_to_block: Vec::new() });
    let _unop = add_v(&mut arena, &mut vname, &mut vlabel, "unop", ValueData::UnopExpr { op: a, operator: "!".to_string(), type_id: num_id });

    let assign1 = arena.add_stmt(StmtKind::Assign { left: a, right: b });
    slabel.insert("assign1".to_string(), assign1);
    let assign2 = arena.add_stmt(StmtKind::Assign { left: arr, right: c });
    slabel.insert("assign2".to_string(), assign2);
    let assign3 = arena.add_stmt(StmtKind::Assign { left: fld, right: k5 });
    slabel.insert("assign3".to_string(), assign3);
    let ret = arena.add_stmt(StmtKind::Return { op: a });
    slabel.insert("ret".to_string(), ret);
    let ret_void = arena.add_stmt(StmtKind::ReturnVoid);
    slabel.insert("retVoid".to_string(), ret_void);
    let throw = arena.add_stmt(StmtKind::Throw { op: b });
    slabel.insert("throw".to_string(), throw);
    let invoke_stmt = arena.add_stmt(StmtKind::Invoke { invoke_expr: sinv });
    slabel.insert("invokeStmt".to_string(), invoke_stmt);
    let if_stmt = arena.add_stmt(StmtKind::If { condition_expr: cond });
    slabel.insert("ifStmt".to_string(), if_stmt);
    let assign4 = arena.add_stmt(StmtKind::Assign { left: a, right: binop });
    slabel.insert("assign4".to_string(), assign4);

    let mut out: Vec<Value> = Vec::new();
    for o in ops.as_array().unwrap() {
        let op = o["op"].as_str().unwrap();
        let name = o["name"].as_str().unwrap();
        let r = match op {
            "valueUses" => {
                let id = vlabel[name];
                let mut acc = Vec::new();
                arena.value_uses(id, &mut acc);
                json!(acc.iter().map(|&id| vname[id as usize].clone()).collect::<Vec<_>>())
            }
            "stmtUses" => {
                let id = slabel[name];
                let mut acc = Vec::new();
                arena.stmt_uses(id, &mut acc);
                json!(acc.iter().map(|&id| vname[id as usize].clone()).collect::<Vec<_>>())
            }
            "stmtDef" => {
                let id = slabel[name];
                match arena.stmt_def(id) {
                    None => Value::Null,
                    Some(v) => json!(vname[v as usize].clone()),
                }
            }
            "isBranch" => json!(arena.stmt_is_branch(slabel[name])),
            "succCount" => json!(arena.stmt_expected_successor_count(slabel[name])),
            "stmtStr" => json!(arena.stmt_to_string(&reg, slabel[name], string_type_id)),
            "valueStr" => json!(arena.value_to_string(&reg, vlabel[name], string_type_id)),
            _ => panic!("bad op {op}"),
        };
        out.push(r);
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}