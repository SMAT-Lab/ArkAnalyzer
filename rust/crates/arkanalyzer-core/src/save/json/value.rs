// Copyright (c) 2026 Huawei Device Co., Ltd.
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use super::obj;
use super::signatures::class_signature;
use super::signatures::field_signature;
use super::signatures::field_signature_value;
use super::signatures::invoke_signature;
use super::signatures::method_signature;
use super::signatures::method_signature_value;
use crate::base::ir::IrArena;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::r#type::LiteralValue;
use crate::base::r#type::TypeData;
use crate::base::r#type::type_to_string;
use crate::graph::cfg::Cfg;
use crate::registry::Registry;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;
use std::collections::HashSet;

pub(super) fn serialize_stmt(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, id: u32) -> Value {
    let stmt = arena.stmt(id.into());
    match stmt.kind {
        StmtKind::Assign { left, right } => obj(vec![
            ("_", json!("AssignStmt")),
            ("left", serialize_value(reg, arena, left.into())),
            ("right", serialize_value(reg, arena, right.into())),
        ]),
        StmtKind::Invoke { invoke_expr } => obj(vec![("_", json!("CallStmt")), ("expr", serialize_value(reg, arena, invoke_expr.into()))]),
        StmtKind::If { condition_expr } => obj(vec![("_", json!("IfStmt")), ("condition", serialize_value(reg, arena, condition_expr.into()))]),
        StmtKind::ReturnVoid => obj(vec![("_", json!("ReturnVoidStmt"))]),
        StmtKind::Return { op } => obj(vec![("_", json!("ReturnStmt")), ("arg", serialize_value(reg, arena, op.into()))]),
        StmtKind::Throw { op } => obj(vec![("_", json!("ThrowStmt")), ("arg", serialize_value(reg, arena, op.into()))]),
        StmtKind::AliasTypeDefine(_) => json!({
            "kind": "ArkAliasTypeDefineStmt",
            "text": arena.stmt_to_string(reg, id.into(), string_type_id),
        }),
        _ => {
            let _ = cfgs;
            json!({"kind": "UnhandledStmt", "text": arena.stmt_to_string(reg, id.into(), string_type_id)})
        }
    }
}

fn serialize_value(reg: &Registry, arena: &IrArena, id: u32) -> Value {
    let value = arena.value(id.into());
    match value {
        ValueData::Local(local) => obj(vec![
            ("_", json!("Local")),
            ("name", json!(crate::base::ir::local_str(&arena.strings, local))),
            ("type", serialize_type(reg, arena, local.type_id, &mut HashSet::new())),
        ]),
        ValueData::Constant(constant) => obj(vec![
            ("_", json!("Constant")),
            ("value", json!(constant.get_value(&arena.strings))),
            ("type", serialize_type(reg, arena, constant.get_type_id(), &mut HashSet::new())),
        ]),
        ValueData::ArrayRef { .. } => serialize_array_ref_value(reg, arena, value),
        ValueData::InstanceFieldRef { base, field, .. } => obj(vec![
            ("_", json!("InstanceFieldRef")),
            ("instance", serialize_value(reg, arena, (*base).into())),
            ("field", field_signature_value(reg, arena, &field_signature(reg, field.get_field_sig_id(), field.temp_sig()))),
        ]),
        ValueData::StaticFieldRef { field } => obj(vec![
            ("_", json!("StaticFieldRef")),
            ("field", field_signature_value(reg, arena, &field_signature(reg, field.get_field_sig_id(), field.temp_sig()))),
        ]),
        ValueData::ParameterRef { index, param_type_id } => obj(vec![
            ("_", json!("ParameterRef")),
            ("index", json!(index)),
            ("type", serialize_type(reg, arena, *param_type_id, &mut HashSet::new())),
        ]),
        ValueData::ThisRef { type_id } => obj(vec![("_", json!("ThisRef")), ("type", serialize_type(reg, arena, *type_id, &mut HashSet::new()))]),
        ValueData::CaughtExceptionRef { type_id } => obj(vec![("_", json!("CaughtExceptionRef")), ("type", serialize_type(reg, arena, *type_id, &mut HashSet::new()))]),
        ValueData::ClosureFieldRef { .. } => serialize_closure_field_ref_value(reg, arena, value),
        ValueData::GlobalRef { .. } => serialize_global_ref_value(reg, arena, value),
        ValueData::InstanceInvokeExpr { .. } => serialize_instance_invoke_value(reg, arena, value),
        ValueData::StaticInvokeExpr { .. } => serialize_static_invoke_value(reg, arena, value),
        ValueData::PtrInvokeExpr { .. } => serialize_ptr_invoke_value(reg, arena, value),
        ValueData::ConditionExpr { .. } => serialize_condition_expr_value(reg, arena, value),
        ValueData::NormalBinopExpr { .. } => serialize_normal_binop_value(reg, arena, value),
        ValueData::UnopExpr { op, operator, .. } => obj(vec![("_", json!("UnopExpr")), ("op", json!(operator.as_str())), ("arg", serialize_value(reg, arena, (*op).into()))]),
        ValueData::NewExpr { class_type_id } => obj(vec![("_", json!("NewExpr")), ("classType", serialize_type(reg, arena, *class_type_id, &mut HashSet::new()))]),
        ValueData::NewArrayExpr { .. } => serialize_new_array_value(reg, arena, value),
        ValueData::DeleteExpr { field } => obj(vec![("_", json!("DeleteExpr")), ("arg", serialize_value(reg, arena, (*field).into()))]),
        ValueData::AwaitExpr { promise } => obj(vec![("_", json!("AwaitExpr")), ("arg", serialize_value(reg, arena, (*promise).into()))]),
        ValueData::YieldExpr { yield_value } => obj(vec![("_", json!("YieldExpr")), ("arg", serialize_value(reg, arena, (*yield_value).into()))]),
        ValueData::TypeOfExpr { op } => obj(vec![("_", json!("TypeOfExpr")), ("arg", serialize_value(reg, arena, (*op).into()))]),
        ValueData::InstanceOfExpr { .. } => serialize_instance_of_value(reg, arena, value),
        ValueData::CastExpr { .. } => serialize_cast_value(reg, arena, value),
        ValueData::PhiExpr(_) => serialize_phi_value(reg, arena, value),
    }
}

fn serialize_array_ref_value(reg: &Registry, arena: &IrArena, value: &ValueData) -> Value {
    let ValueData::ArrayRef { base, index } = value else {
        return Value::Null;
    };
    // TS `ArkArrayRef.getType()` = the array's element type (and StringType for a
    // string receiver), not a fixed unknown.
    let base_type = crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(arena, reg, *base);
    let element_type = match reg.type_canonicalizer.get_ref(base_type) {
        Some(TypeData::Array { base_type_id, .. }) => *base_type_id,
        Some(TypeData::String) => base_type,
        _ => 0,
    };
    let type_value = if element_type == 0 {
        unknown_type()
    } else {
        serialize_type(reg, arena, element_type, &mut HashSet::new())
    };
    obj(vec![
        ("_", json!("ArrayRef")),
        ("array", serialize_value(reg, arena, (*base).into())),
        ("index", serialize_value(reg, arena, (*index).into())),
        ("type", type_value),
    ])
}

fn serialize_closure_field_ref_value(reg: &Registry, arena: &IrArena, value: &ValueData) -> Value {
    let ValueData::ClosureFieldRef { base, field_name_id, type_id } = value else {
        return Value::Null;
    };
    let field_name_id = *field_name_id;
    let base_id = *base;
    let type_id = *type_id;
    let base_local = match arena.value(base_id) {
        ValueData::Local(local) => {
            let name_id = local.name_id;
            let local_type = local.type_id;
            obj(vec![("name", json!(arena.strings.get(name_id))), ("type", serialize_type(reg, arena, local_type, &mut HashSet::new()))])
        }
        _ => obj(vec![("name", json!("")), ("type", unknown_type())]),
    };
    obj(vec![
        ("_", json!("ClosureFieldRef")),
        ("base", base_local),
        ("fieldName", json!(arena.strings.get(field_name_id))),
        ("type", serialize_type(reg, arena, type_id, &mut HashSet::new())),
    ])
}

fn serialize_global_ref_value(reg: &Registry, arena: &IrArena, value: &ValueData) -> Value {
    let ValueData::GlobalRef { name_id, reference } = value else {
        return Value::Null;
    };
    obj(vec![
        ("_", json!("GlobalRef")),
        ("name", json!(arena.strings.get(*name_id))),
        (
            "ref",
            match reference {
                Some(reference) => serialize_value(reg, arena, (*reference).into()),
                None => Value::Null,
            },
        ),
    ])
}

fn serialize_instance_invoke_value(reg: &Registry, arena: &IrArena, value: &ValueData) -> Value {
    let ValueData::InstanceInvokeExpr { base, invoke } = value else {
        return Value::Null;
    };
    obj(vec![
        ("_", json!("InstanceCallExpr")),
        ("instance", serialize_value(reg, arena, (*base).into())),
        ("method", method_signature_value(reg, arena, &invoke_signature(reg, invoke))),
        ("args", Value::Array(arena.invoke_args_of(invoke).iter().map(|&arg| serialize_value(reg, arena, arg.into())).collect())),
    ])
}

fn serialize_static_invoke_value(reg: &Registry, arena: &IrArena, value: &ValueData) -> Value {
    let ValueData::StaticInvokeExpr { invoke } = value else {
        return Value::Null;
    };
    obj(vec![
        ("_", json!("StaticCallExpr")),
        ("method", method_signature_value(reg, arena, &invoke_signature(reg, invoke))),
        ("args", Value::Array(arena.invoke_args_of(invoke).iter().map(|&arg| serialize_value(reg, arena, arg.into())).collect())),
    ])
}

fn serialize_ptr_invoke_value(reg: &Registry, arena: &IrArena, value: &ValueData) -> Value {
    let ValueData::PtrInvokeExpr { ptr, invoke } = value else {
        return Value::Null;
    };
    obj(vec![
        ("_", json!("PtrCallExpr")),
        ("ptr", serialize_value(reg, arena, (*ptr).into())),
        ("method", method_signature_value(reg, arena, &invoke_signature(reg, invoke))),
        ("args", Value::Array(arena.invoke_args_of(invoke).iter().map(|&arg| serialize_value(reg, arena, arg.into())).collect())),
    ])
}

fn serialize_condition_expr_value(reg: &Registry, arena: &IrArena, value: &ValueData) -> Value {
    let ValueData::ConditionExpr { binop } = value else {
        return Value::Null;
    };
    obj(vec![
        ("_", json!("ConditionExpr")),
        ("op", json!(binop.operator.as_str())),
        ("left", serialize_value(reg, arena, binop.op1.into())),
        ("right", serialize_value(reg, arena, binop.op2.into())),
        ("type", serialize_type(reg, arena, binop.type_id, &mut HashSet::new())),
    ])
}

fn serialize_normal_binop_value(reg: &Registry, arena: &IrArena, value: &ValueData) -> Value {
    let ValueData::NormalBinopExpr { binop } = value else {
        return Value::Null;
    };
    obj(vec![
        ("_", json!("BinopExpr")),
        ("op", json!(binop.operator.as_str())),
        ("left", serialize_value(reg, arena, binop.op1.into())),
        ("right", serialize_value(reg, arena, binop.op2.into())),
    ])
}

fn serialize_new_array_value(reg: &Registry, arena: &IrArena, value: &ValueData) -> Value {
    let ValueData::NewArrayExpr { base_type_id, size, .. } = value else {
        return Value::Null;
    };
    obj(vec![
        ("_", json!("NewArrayExpr")),
        ("elementType", serialize_type(reg, arena, *base_type_id, &mut HashSet::new())),
        ("size", serialize_value(reg, arena, (*size).into())),
    ])
}

fn serialize_instance_of_value(reg: &Registry, arena: &IrArena, value: &ValueData) -> Value {
    let ValueData::InstanceOfExpr { op, check_type_id } = value else {
        return Value::Null;
    };
    obj(vec![
        ("_", json!("InstanceOfExpr")),
        ("arg", serialize_value(reg, arena, (*op).into())),
        ("checkType", serialize_type(reg, arena, *check_type_id, &mut HashSet::new())),
    ])
}

fn serialize_cast_value(reg: &Registry, arena: &IrArena, value: &ValueData) -> Value {
    let ValueData::CastExpr { op, type_id } = value else {
        return Value::Null;
    };
    obj(vec![
        ("_", json!("CastExpr")),
        ("arg", serialize_value(reg, arena, (*op).into())),
        ("type", serialize_type(reg, arena, *type_id, &mut HashSet::new())),
    ])
}

fn serialize_phi_value(reg: &Registry, arena: &IrArena, value: &ValueData) -> Value {
    let ValueData::PhiExpr(phi) = value else {
        return Value::Null;
    };
    obj(vec![
        ("_", json!("PhiExpr")),
        ("args", Value::Array(phi.args.iter().map(|&arg| serialize_value(reg, arena, arg.into())).collect())),
        ("blocks", Value::Array(phi.arg_to_block.iter().map(|(_, block)| json!(block.get())).collect())),
        ("type", unknown_type()),
    ])
}

pub(super) fn serialize_local(reg: &Registry, arena: &IrArena, id: u32) -> Value {
    match arena.value(id.into()) {
        ValueData::Local(local) => obj(vec![
            ("name", json!(crate::base::ir::local_str(&arena.strings, local))),
            ("type", serialize_type(reg, arena, local.type_id, &mut HashSet::new())),
        ]),
        _ => obj(vec![("name", json!("")), ("type", unknown_type())]),
    }
}

pub(super) fn serialize_type(reg: &Registry, arena: &IrArena, id: u32, seen: &mut HashSet<u32>) -> Value {
    if !seen.insert(id) {
        return unknown_type();
    }
    let type_data = match reg.type_canonicalizer.get(id) {
        Some(type_data) => type_data,
        None => return unknown_type(),
    };
    match type_data {
        TypeData::Any => polymorphic("AnyType", vec![]),
        TypeData::Unknown => unknown_type(),
        TypeData::Boolean => polymorphic("BooleanType", vec![]),
        TypeData::Number => polymorphic("NumberType", vec![]),
        TypeData::BigInt => polymorphic("BigIntType", vec![]),
        TypeData::String => polymorphic("StringType", vec![]),
        TypeData::Null => polymorphic("NullType", vec![]),
        TypeData::Undefined => polymorphic("UndefinedType", vec![]),
        TypeData::Void => polymorphic("VoidType", vec![]),
        TypeData::Never => polymorphic("NeverType", vec![]),
        TypeData::Literal { literal } => polymorphic("LiteralType", vec![("literal", literal_value(&literal))]),
        TypeData::Union { type_ids, .. } => polymorphic("UnionType", vec![("types", types(reg, arena, &type_ids, seen))]),
        TypeData::Intersection { type_ids } => polymorphic("IntersectionType", vec![("types", types(reg, arena, &type_ids, seen))]),
        TypeData::Tuple { type_ids, .. } => polymorphic("TupleType", vec![("types", types(reg, arena, &type_ids, seen))]),
        TypeData::Array { base_type_id, dimension, .. } => polymorphic("ArrayType", vec![("elementType", serialize_type(reg, arena, base_type_id, seen)), ("dimensions", json!(dimension))]),
        TypeData::Class { .. } => serialize_class_type(reg, arena, &type_data, seen),
        TypeData::UnclearReference { .. } => serialize_unclear_reference_type(reg, arena, &type_data, seen),
        TypeData::Generic { .. } => serialize_generic_type(reg, arena, &type_data, seen),
        TypeData::Function { .. } | TypeData::Closure { .. } => serialize_function_type(reg, arena, &type_data, seen),
        TypeData::AliasType { .. } => serialize_alias_type(reg, arena, &type_data, seen),
        TypeData::LexicalEnv { .. } => serialize_lexical_env_type(reg, arena, &type_data),
        TypeData::EnumValue { .. } => serialize_enum_value_type(reg, &type_data),
        _ => json!({"kind": "UnhandledType", "text": type_to_string(reg, id)}),
    }
}

fn serialize_class_type(reg: &Registry, arena: &IrArena, type_data: &TypeData, seen: &mut HashSet<u32>) -> Value {
    let TypeData::Class {
        class_sig_id,
        temp_sig_id,
        real_generic_type_ids,
        ..
    } = type_data
    else {
        return unknown_type();
    };
    let mut fields = vec![("signature", class_signature(reg, *class_sig_id, *temp_sig_id))];
    if let Some(ids) = real_generic_type_ids {
        fields.push(("typeParameters", types(reg, arena, ids, seen)));
    }
    polymorphic("ClassType", fields)
}

fn serialize_unclear_reference_type(reg: &Registry, arena: &IrArena, type_data: &TypeData, seen: &mut HashSet<u32>) -> Value {
    let TypeData::UnclearReference { name, real_generic_type_ids } = type_data else {
        return unknown_type();
    };
    let mut fields = vec![("name", json!(name.as_str()))];
    if let Some(ids) = real_generic_type_ids {
        if !ids.is_empty() {
            fields.push(("typeParameters", Value::Array(ids.iter().map(|&id| serialize_type(reg, arena, id, seen)).collect())));
        }
    }
    polymorphic("UnclearReferenceType", fields)
}

fn serialize_generic_type(reg: &Registry, arena: &IrArena, type_data: &TypeData, seen: &mut HashSet<u32>) -> Value {
    let TypeData::Generic {
        name, default_type_id, constraint_id, ..
    } = type_data
    else {
        return unknown_type();
    };
    let mut fields = vec![("name", json!(name.as_str()))];
    if let Some(id) = constraint_id {
        fields.push(("constraint", serialize_type(reg, arena, *id, seen)));
    }
    if let Some(id) = default_type_id {
        fields.push(("defaultType", serialize_type(reg, arena, *id, seen)));
    }
    polymorphic("GenericType", fields)
}

fn serialize_function_type(reg: &Registry, arena: &IrArena, type_data: &TypeData, seen: &mut HashSet<u32>) -> Value {
    let (method_sig_id, temp_sig_id, real_generic_type_ids) = match type_data {
        TypeData::Function {
            method_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        }
        | TypeData::Closure {
            method_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        } => (method_sig_id, temp_sig_id, real_generic_type_ids),
        _ => return unknown_type(),
    };
    let mut fields = vec![("signature", method_signature_value(reg, arena, &method_signature(reg, *method_sig_id, *temp_sig_id)))];
    if let Some(ids) = real_generic_type_ids {
        fields.push(("typeParameters", types(reg, arena, ids, seen)));
    }
    polymorphic("FunctionType", fields)
}

fn serialize_alias_type(reg: &Registry, arena: &IrArena, type_data: &TypeData, seen: &mut HashSet<u32>) -> Value {
    let TypeData::AliasType {
        method_sig_id,
        alias_name,
        original_type_id,
        ..
    } = type_data
    else {
        return unknown_type();
    };
    let signature = obj(vec![
        ("name", json!(alias_name)),
        ("method", method_signature_value(reg, arena, &method_signature(reg, *method_sig_id as i32, None))),
    ]);
    polymorphic(
        "AliasType",
        vec![
            ("name", json!(alias_name)),
            ("originalType", serialize_type(reg, arena, *original_type_id, seen)),
            ("signature", signature),
        ],
    )
}

fn serialize_lexical_env_type(reg: &Registry, arena: &IrArena, type_data: &TypeData) -> Value {
    let TypeData::LexicalEnv { method_sig_id, closures, .. } = type_data else {
        return unknown_type();
    };
    let closures = closures.iter().map(|(_, value_id)| serialize_local(reg, arena, *value_id)).collect();
    polymorphic(
        "LexicalEnvType",
        vec![
            ("method", method_signature_value(reg, arena, &method_signature(reg, *method_sig_id, None))),
            ("closures", Value::Array(closures)),
        ],
    )
}

fn serialize_enum_value_type(reg: &Registry, type_data: &TypeData) -> Value {
    let TypeData::EnumValue { field_sig_id, temp_field_sig_id } = type_data else {
        return unknown_type();
    };
    let signature = field_signature(reg, *field_sig_id, temp_field_sig_id.map(Into::into));
    let declaring = class_signature(reg, signature.declaring_class_sig_id.unwrap_or(-1), signature.declaring_class_temp_sig_id);
    polymorphic("EnumValueType", vec![("signature", declaring), ("name", json!(signature.field_name))])
}

fn types(reg: &Registry, arena: &IrArena, ids: &[u32], seen: &mut HashSet<u32>) -> Value {
    Value::Array(ids.iter().map(|&id| serialize_type(reg, arena, id, seen)).collect())
}

fn polymorphic(kind: &str, fields: Vec<(&str, Value)>) -> Value {
    let mut map = Map::new();
    map.insert("_".to_string(), json!(kind));
    for (key, value) in fields {
        map.insert(key.to_string(), value);
    }
    Value::Object(map)
}

fn unknown_type() -> Value {
    polymorphic("UnknownType", vec![])
}

fn literal_value(literal: &LiteralValue) -> Value {
    match literal {
        LiteralValue::Str(value) => json!(value),
        LiteralValue::Number(value) => json!(value),
        LiteralValue::Bool(value) => json!(value),
    }
}
