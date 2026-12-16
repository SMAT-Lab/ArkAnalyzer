use std::collections::HashSet;

use serde_json::{Map, Value, json};

use crate::base::ir::{IrArena, StmtKind, ValueData};
use crate::base::r#type::{LiteralValue, TypeData, type_to_string};
use crate::common::consts::{UNKNOWN_CLASS_NAME, UNKNOWN_FILE_NAME, UNKNOWN_PROJECT_NAME};
use crate::common::registry::Registry;
use crate::graph::cfg::{BasicBlock, Cfg};
use crate::model::ark_body::ArkBody;
use crate::model::ark_class::ArkClass;
use crate::model::ark_export::ExportInfo;
use crate::model::ark_field::ArkField;
use crate::model::ark_file::ArkFile;
use crate::model::ark_import::ImportInfo;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_namespace::ArkNamespace;
use crate::model::ark_signature::{ClassSignature, FieldSignature, MethodSignature, MethodSubSignature};
use crate::scene::Scene;

pub fn dump_file_to_json(scene: &mut Scene, file: &ArkFile) -> String {
    let string_type_id = scene.registry.string_type_id();
    let value = serialize_file(&scene.registry, &scene.ir_arena, &scene.cfgs, string_type_id, file);
    serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_string())
}

pub fn dump_scene_to_json(scene: &mut Scene) -> String {
    let string_type_id = scene.registry.string_type_id();
    let files = scene
        .get_files()
        .iter()
        .map(|file| serialize_file(&scene.registry, &scene.ir_arena, &scene.cfgs, string_type_id, file))
        .collect();
    let sdk_files = scene
        .get_sdk_files()
        .iter()
        .map(|file| serialize_file(&scene.registry, &scene.ir_arena, &scene.cfgs, string_type_id, file))
        .collect();
    let value = obj(vec![("files", Value::Array(files)), ("sdkFiles", Value::Array(sdk_files))]);
    serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_string())
}

fn obj(entries: Vec<(&str, Value)>) -> Value {
    let mut map = Map::new();
    for (key, value) in entries {
        map.insert(key.to_string(), value);
    }
    Value::Object(map)
}

fn opt(map: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        map.insert(key.to_string(), value);
    }
}

fn serialize_file(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, file: &ArkFile) -> Value {
    obj(vec![
        ("signature", file_signature(reg, file.get_file_sig_id())),
        (
            "namespaces",
            Value::Array(file.get_namespaces(reg).iter().map(|ns| serialize_namespace(reg, arena, cfgs, string_type_id, ns)).collect()),
        ),
        (
            "classes",
            Value::Array(file.get_classes(reg).iter().map(|class| serialize_class(reg, arena, cfgs, string_type_id, class)).collect()),
        ),
        ("importInfos", Value::Array(file.get_import_infos().iter().map(serialize_import).collect())),
        ("exportInfos", Value::Array(file.get_export_infos().iter().map(serialize_export).collect())),
    ])
}

fn serialize_namespace(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, namespace: &ArkNamespace) -> Value {
    let mut map = Map::new();
    map.insert("signature".to_string(), namespace_signature(reg, namespace.get_namespace_sig_id()));
    map.insert(
        "classes".to_string(),
        Value::Array(namespace.get_classes(reg).iter().map(|class| serialize_class(reg, arena, cfgs, string_type_id, class)).collect()),
    );
    map.insert(
        "namespaces".to_string(),
        Value::Array(namespace.get_namespaces(reg).iter().map(|child| serialize_namespace(reg, arena, cfgs, string_type_id, child)).collect()),
    );
    Value::Object(map)
}

fn serialize_class(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, class: &ArkClass) -> Value {
    let mut map = Map::new();
    map.insert("signature".to_string(), class_signature(reg, class.get_class_sig_id(), None));
    map.insert("modifiers".to_string(), json!(class.get_modifiers()));
    map.insert(
        "decorators".to_string(),
        Value::Array(class.get_decorators().iter().map(|decorator| json!({"kind": decorator.get_kind()})).collect()),
    );
    opt(
        &mut map,
        "typeParameters",
        class
            .get_generic_type_ids()
            .map(|ids| Value::Array(ids.iter().map(|&id| serialize_type(reg, arena, id, &mut HashSet::new())).collect())),
    );
    map.insert("category".to_string(), json!(class.get_category()));
    map.insert("superClassName".to_string(), json!(class.get_super_class_name()));
    map.insert("implementedInterfaceNames".to_string(), json!(class.get_implemented_interface_names()));
    map.insert(
        "fields".to_string(),
        Value::Array(class.get_fields(reg).iter().map(|field| serialize_field(reg, arena, field)).collect()),
    );
    map.insert(
        "methods".to_string(),
        Value::Array(class.get_methods(reg, true).iter().map(|method| serialize_method(reg, arena, cfgs, string_type_id, method)).collect()),
    );
    Value::Object(map)
}

fn serialize_field(reg: &Registry, arena: &IrArena, field: &ArkField) -> Value {
    obj(vec![
        ("signature", field_signature_value(reg, arena, field.get_signature(reg))),
        ("modifiers", json!(field.get_modifiers())),
        (
            "decorators",
            Value::Array(field.get_decorators().iter().map(|decorator| json!({"kind": decorator.get_kind()})).collect()),
        ),
        ("questionToken", json!(field.get_question_token())),
        ("exclamationToken", json!(field.get_exclamation_token())),
    ])
}

fn serialize_method(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, method: &ArkMethod) -> Value {
    let mut map = Map::new();
    map.insert(
        "signature".to_string(),
        method
            .get_signature(reg)
            .map(|sig| method_signature_value(reg, arena, sig))
            .unwrap_or_else(|| stub_method_signature(reg, arena)),
    );
    map.insert("modifiers".to_string(), json!(method.get_modifiers()));
    map.insert(
        "decorators".to_string(),
        Value::Array(method.get_decorators().iter().map(|decorator| json!({"kind": decorator.get_kind()})).collect()),
    );
    opt(
        &mut map,
        "typeParameters",
        method
            .get_generic_type_ids()
            .map(|ids| Value::Array(ids.iter().map(|&id| serialize_type(reg, arena, id, &mut HashSet::new())).collect())),
    );
    opt(&mut map, "body", method.get_body().map(|body| serialize_body(reg, arena, cfgs, string_type_id, body)));
    Value::Object(map)
}

fn serialize_body(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, body: &ArkBody) -> Value {
    let locals = body.get_locals().values().map(|&id| serialize_local(reg, arena, id)).collect();
    let mut map = Map::new();
    map.insert("locals".to_string(), Value::Array(locals));
    map.insert(
        "cfg".to_string(),
        body.get_cfg()
            .map(|id| serialize_cfg(reg, arena, cfgs, string_type_id, &cfgs[id as usize]))
            .unwrap_or_else(|| json!({"blocks": []})),
    );
    Value::Object(map)
}

fn serialize_cfg(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, cfg: &Cfg) -> Value {
    let creation_order: Vec<u32> = cfg.get_blocks().iter().map(|&id| cfg.blocks[id as usize].id.max(0) as u32).collect();
    let mut blocks: Vec<&BasicBlock> = cfg.get_blocks().iter().map(|&id| &cfg.blocks[id as usize]).collect();
    blocks.sort_by_key(|block| block.id);
    let id_of = |index: u32| -> u32 { cfg.blocks.get(index as usize).map(|block| block.id.max(0) as u32).unwrap_or(index) };
    let blocks: Vec<Value> = blocks
        .iter()
        .map(|block| {
            let successors: Vec<u32> = block.successor_blocks.iter().map(|&index| id_of(index)).collect();
            let predecessors: Vec<u32> = block.predecessor_blocks.iter().map(|&index| id_of(index)).collect();
            obj(vec![
                ("id", json!(block.id)),
                ("successors", json!(successors)),
                ("predecessors", json!(predecessors)),
                ("stmts", Value::Array(block.stmts.iter().map(|&id| serialize_stmt(reg, arena, cfgs, string_type_id, id)).collect())),
            ])
        })
        .collect();
    let _ = cfgs;
    if reg.emit_block_order {
        json!({ "blocks": blocks, "blockOrder": creation_order })
    } else {
        json!({ "blocks": blocks })
    }
}

fn serialize_stmt(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, id: u32) -> Value {
    let stmt = arena.stmt(id);
    match stmt.kind {
        StmtKind::Assign { left, right } => obj(vec![
            ("_", json!("AssignStmt")),
            ("left", serialize_value(reg, arena, left)),
            ("right", serialize_value(reg, arena, right)),
        ]),
        StmtKind::Invoke { invoke_expr } => obj(vec![("_", json!("CallStmt")), ("expr", serialize_value(reg, arena, invoke_expr))]),
        StmtKind::If { condition_expr } => obj(vec![("_", json!("IfStmt")), ("condition", serialize_value(reg, arena, condition_expr))]),
        StmtKind::ReturnVoid => obj(vec![("_", json!("ReturnVoidStmt"))]),
        StmtKind::Return { op } => obj(vec![("_", json!("ReturnStmt")), ("arg", serialize_value(reg, arena, op))]),
        StmtKind::Throw { op } => obj(vec![("_", json!("ThrowStmt")), ("arg", serialize_value(reg, arena, op))]),
        _ => {
            let _ = cfgs;
            json!({"kind": "UnhandledStmt", "text": arena.stmt_to_string(reg, id, string_type_id)})
        }
    }
}

fn serialize_value(reg: &Registry, arena: &IrArena, id: u32) -> Value {
    match arena.value(id) {
        ValueData::Local(local) => obj(vec![
            ("_", json!("Local")),
            ("name", json!(local.name)),
            ("type", serialize_type(reg, arena, local.type_id, &mut HashSet::new())),
        ]),
        ValueData::Constant(constant) => obj(vec![
            ("_", json!("Constant")),
            ("value", json!(constant.get_value())),
            ("type", serialize_type(reg, arena, constant.get_type_id(), &mut HashSet::new())),
        ]),
        ValueData::ArrayRef { base, index } => obj(vec![
            ("_", json!("ArrayRef")),
            ("array", serialize_value(reg, arena, *base)),
            ("index", serialize_value(reg, arena, *index)),
            ("type", unknown_type()),
        ]),
        ValueData::InstanceFieldRef { base, field, .. } => obj(vec![
            ("_", json!("InstanceFieldRef")),
            ("instance", serialize_value(reg, arena, *base)),
            ("field", field_signature_value(reg, arena, &field_signature(reg, field.field_sig_id, field.temp_field_sig_id))),
        ]),
        ValueData::StaticFieldRef { field } => obj(vec![
            ("_", json!("StaticFieldRef")),
            ("field", field_signature_value(reg, arena, &field_signature(reg, field.field_sig_id, field.temp_field_sig_id))),
        ]),
        ValueData::ParameterRef { index, param_type_id } => obj(vec![
            ("_", json!("ParameterRef")),
            ("index", json!(index)),
            ("type", serialize_type(reg, arena, *param_type_id, &mut HashSet::new())),
        ]),
        ValueData::ThisRef { type_id } => obj(vec![("_", json!("ThisRef")), ("type", serialize_type(reg, arena, *type_id, &mut HashSet::new()))]),
        ValueData::CaughtExceptionRef { type_id } => obj(vec![("_", json!("CaughtExceptionRef")), ("type", serialize_type(reg, arena, *type_id, &mut HashSet::new()))]),
        ValueData::ClosureFieldRef { base, field_name, type_id } => {
            let base_local = match arena.value(*base) {
                ValueData::Local(local) => obj(vec![("name", json!(local.name)), ("type", serialize_type(reg, arena, local.type_id, &mut HashSet::new()))]),
                _ => obj(vec![("name", json!("")), ("type", unknown_type())]),
            };
            obj(vec![
                ("_", json!("ClosureFieldRef")),
                ("base", base_local),
                ("fieldName", json!(field_name)),
                ("type", serialize_type(reg, arena, *type_id, &mut HashSet::new())),
            ])
        }
        ValueData::GlobalRef { name, reference, .. } => obj(vec![
            ("_", json!("GlobalRef")),
            ("name", json!(name)),
            ("ref", reference.map(|id| serialize_value(reg, arena, id)).unwrap_or(Value::Null)),
        ]),
        ValueData::InstanceInvokeExpr { base, invoke } => obj(vec![
            ("_", json!("InstanceCallExpr")),
            ("instance", serialize_value(reg, arena, *base)),
            ("method", method_signature_value(reg, arena, &invoke_signature(reg, invoke))),
            ("args", Value::Array(invoke.args.iter().map(|&arg| serialize_value(reg, arena, arg)).collect())),
        ]),
        ValueData::StaticInvokeExpr { invoke } => obj(vec![
            ("_", json!("StaticCallExpr")),
            ("method", method_signature_value(reg, arena, &invoke_signature(reg, invoke))),
            ("args", Value::Array(invoke.args.iter().map(|&arg| serialize_value(reg, arena, arg)).collect())),
        ]),
        ValueData::PtrInvokeExpr { ptr, invoke } => obj(vec![
            ("_", json!("PtrCallExpr")),
            ("ptr", serialize_value(reg, arena, *ptr)),
            ("method", method_signature_value(reg, arena, &invoke_signature(reg, invoke))),
            ("args", Value::Array(invoke.args.iter().map(|&arg| serialize_value(reg, arena, arg)).collect())),
        ]),
        ValueData::ConditionExpr { binop } => obj(vec![
            ("_", json!("ConditionExpr")),
            ("op", json!(binop.operator)),
            ("left", serialize_value(reg, arena, binop.op1)),
            ("right", serialize_value(reg, arena, binop.op2)),
            ("type", serialize_type(reg, arena, binop.type_id, &mut HashSet::new())),
        ]),
        ValueData::NormalBinopExpr { binop } => obj(vec![
            ("_", json!("BinopExpr")),
            ("op", json!(binop.operator)),
            ("left", serialize_value(reg, arena, binop.op1)),
            ("right", serialize_value(reg, arena, binop.op2)),
        ]),
        ValueData::UnopExpr { op, operator, .. } => obj(vec![("_", json!("UnopExpr")), ("op", json!(operator)), ("arg", serialize_value(reg, arena, *op))]),
        ValueData::NewExpr { class_type_id } => obj(vec![("_", json!("NewExpr")), ("classType", serialize_type(reg, arena, *class_type_id, &mut HashSet::new()))]),
        ValueData::NewArrayExpr { base_type_id, size, .. } => obj(vec![
            ("_", json!("NewArrayExpr")),
            ("elementType", serialize_type(reg, arena, *base_type_id, &mut HashSet::new())),
            ("size", serialize_value(reg, arena, *size)),
        ]),
        ValueData::DeleteExpr { field } => obj(vec![("_", json!("DeleteExpr")), ("arg", serialize_value(reg, arena, *field))]),
        ValueData::AwaitExpr { promise } => obj(vec![("_", json!("AwaitExpr")), ("arg", serialize_value(reg, arena, *promise))]),
        ValueData::YieldExpr { yield_value } => obj(vec![("_", json!("YieldExpr")), ("arg", serialize_value(reg, arena, *yield_value))]),
        ValueData::TypeOfExpr { op } => obj(vec![("_", json!("TypeOfExpr")), ("arg", serialize_value(reg, arena, *op))]),
        ValueData::InstanceOfExpr { op, check_type_id } => obj(vec![
            ("_", json!("InstanceOfExpr")),
            ("arg", serialize_value(reg, arena, *op)),
            ("checkType", serialize_type(reg, arena, *check_type_id, &mut HashSet::new())),
        ]),
        ValueData::CastExpr { op, type_id } => obj(vec![
            ("_", json!("CastExpr")),
            ("arg", serialize_value(reg, arena, *op)),
            ("type", serialize_type(reg, arena, *type_id, &mut HashSet::new())),
        ]),
        ValueData::PhiExpr { args, arg_to_block } => obj(vec![
            ("_", json!("PhiExpr")),
            ("args", Value::Array(args.iter().map(|&arg| serialize_value(reg, arena, arg)).collect())),
            ("blocks", Value::Array(arg_to_block.iter().map(|(_, block)| json!(block)).collect())),
            ("type", unknown_type()),
        ]),
    }
}

fn serialize_local(reg: &Registry, arena: &IrArena, id: u32) -> Value {
    match arena.value(id) {
        ValueData::Local(local) => obj(vec![("name", json!(local.name)), ("type", serialize_type(reg, arena, local.type_id, &mut HashSet::new()))]),
        _ => obj(vec![("name", json!("")), ("type", unknown_type())]),
    }
}

fn serialize_type(reg: &Registry, arena: &IrArena, id: u32, seen: &mut HashSet<u32>) -> Value {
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
        TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        } => {
            let mut fields = vec![("signature", class_signature(reg, class_sig_id, temp_sig_id))];
            if let Some(ids) = real_generic_type_ids {
                fields.push(("typeParameters", types(reg, arena, &ids, seen)));
            }
            polymorphic("ClassType", fields)
        }
        TypeData::UnclearReference { name, real_generic_type_ids } => {
            let mut fields = vec![("name", json!(name))];
            if let Some(ids) = real_generic_type_ids {
                if !ids.is_empty() {
                    fields.push(("typeParameters", Value::Array(ids.iter().map(|&id| serialize_type(reg, arena, id, seen)).collect())));
                }
            }
            polymorphic("UnclearReferenceType", fields)
        }
        TypeData::Generic {
            name, default_type_id, constraint_id, ..
        } => {
            let mut fields = vec![("name", json!(name))];
            if let Some(id) = constraint_id {
                fields.push(("constraint", serialize_type(reg, arena, id, seen)));
            }
            if let Some(id) = default_type_id {
                fields.push(("defaultType", serialize_type(reg, arena, id, seen)));
            }
            polymorphic("GenericType", fields)
        }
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
        } => {
            let mut fields = vec![("signature", method_signature_value(reg, arena, &method_signature(reg, method_sig_id, temp_sig_id)))];
            if let Some(ids) = real_generic_type_ids {
                fields.push(("typeParameters", types(reg, arena, &ids, seen)));
            }
            polymorphic("FunctionType", fields)
        }
        TypeData::AliasType {
            method_sig_id,
            alias_name,
            original_type_id,
            ..
        } => {
            let signature = obj(vec![
                ("name", json!(alias_name)),
                ("method", method_signature_value(reg, arena, &method_signature(reg, method_sig_id as i32, None))),
            ]);
            polymorphic(
                "AliasType",
                vec![
                    ("name", json!(alias_name)),
                    ("originalType", serialize_type(reg, arena, original_type_id, seen)),
                    ("signature", signature),
                ],
            )
        }
        TypeData::LexicalEnv { method_sig_id, closures, .. } => {
            let closures = closures.iter().map(|(_, value_id)| serialize_local(reg, arena, *value_id)).collect();
            polymorphic(
                "LexicalEnvType",
                vec![
                    ("method", method_signature_value(reg, arena, &method_signature(reg, method_sig_id, None))),
                    ("closures", Value::Array(closures)),
                ],
            )
        }
        _ => json!({"kind": "UnhandledType", "text": type_to_string(reg, id)}),
    }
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

fn file_signature(reg: &Registry, id: i32) -> Value {
    if id < 0 {
        return json!({"projectName": UNKNOWN_PROJECT_NAME, "fileName": UNKNOWN_FILE_NAME});
    }
    reg.file_sig_canonicalizer
        .get(id as usize)
        .map(|sig| json!({"projectName": sig.project_name, "fileName": sig.file_name}))
        .unwrap_or_else(|| json!({"projectName": UNKNOWN_PROJECT_NAME, "fileName": UNKNOWN_FILE_NAME}))
}

fn namespace_signature(reg: &Registry, id: i32) -> Value {
    if id < 0 {
        return json!({"name": "%unk", "declaringFile": file_signature(reg, 0)});
    }
    let Some(sig) = reg.namespace_sig_canonicalizer.get(id as usize) else {
        return json!({"name": "%unk", "declaringFile": file_signature(reg, 0)});
    };
    let mut map = Map::new();
    map.insert("name".to_string(), json!(sig.namespace_name));
    map.insert("declaringFile".to_string(), file_signature(reg, sig.declaring_file_sig_id));
    opt(&mut map, "declaringNamespace", sig.declaring_namespace_sig_id.map(|id| namespace_signature(reg, id)));
    Value::Object(map)
}

fn class_signature(reg: &Registry, id: i32, temp_id: Option<u32>) -> Value {
    if id >= 0 {
        if let Some(sig) = reg.class_sig_canonicalizer.get(id as usize) {
            return class_signature_value(reg, &sig);
        }
    }
    if let Some(temp_id) = temp_id {
        if let Some(sig) = reg.temp_class_sig_canonicalizer.get(temp_id as usize) {
            return class_signature_value(reg, &sig);
        }
    }
    class_signature_value(reg, &ClassSignature::new(UNKNOWN_CLASS_NAME, 0, None))
}

fn class_signature_value(reg: &Registry, sig: &ClassSignature) -> Value {
    let mut map = Map::new();
    map.insert("name".to_string(), json!(sig.class_name));
    map.insert("declaringFile".to_string(), file_signature(reg, sig.declaring_file_sig_id));
    opt(&mut map, "declaringNamespace", sig.declaring_namespace_sig_id.map(|id| namespace_signature(reg, id)));
    Value::Object(map)
}

fn field_signature_value(reg: &Registry, arena: &IrArena, sig: &FieldSignature) -> Value {
    let declaring = if let Some(id) = sig.declaring_class_sig_id {
        if id >= 0 {
            class_signature(reg, id, sig.declaring_class_temp_sig_id)
        } else {
            class_signature(reg, -1, sig.declaring_class_temp_sig_id)
        }
    } else if let Some(id) = sig.declaring_namespace_sig_id {
        namespace_signature(reg, id)
    } else {
        class_signature(reg, 0, None)
    };
    obj(vec![
        ("declaringClass", declaring),
        ("name", json!(sig.field_name)),
        ("type", serialize_type(reg, arena, sig.type_id, &mut HashSet::new())),
    ])
}

fn field_signature(reg: &Registry, id: i32, temp_id: Option<u32>) -> FieldSignature {
    if id > 0 {
        if let Some(sig) = reg.field_sig_canonicalizer.get(id as usize) {
            return sig;
        }
    }
    if let Some(temp_id) = temp_id {
        if let Some(sig) = reg.temp_field_sig_canonicalizer.get(temp_id as usize) {
            return sig;
        }
    }
    FieldSignature::new_class("", 0, 0, false, None)
}

fn invoke_signature(reg: &Registry, invoke: &crate::base::ir::InvokeExprData) -> MethodSignature {
    if let Some(signature) = &invoke.signature {
        if !signature.method_sub_signature.method_name.is_empty() {
            return signature.clone();
        }
    }
    method_signature(reg, invoke.method_sig_id, invoke.temp_method_sig_id)
}

pub fn method_signature_json(scene: &Scene, id: i32, temp_id: Option<u32>) -> String {
    let signature = method_signature(&scene.registry, id, temp_id);
    method_signature_value(&scene.registry, &scene.ir_arena, &signature).to_string()
}

fn method_signature(reg: &Registry, id: i32, temp_id: Option<u32>) -> MethodSignature {
    if id >= 0 {
        if let Some(sig) = reg.method_sig_canonicalizer.get(id as usize) {
            return sig;
        }
    }
    if let Some(temp_id) = temp_id {
        if let Some(sig) = reg.temp_method_sig_canonicalizer.get(temp_id as usize) {
            return sig;
        }
    }
    MethodSignature::new(0, MethodSubSignature::new("", Vec::new(), 0, false), None)
}

fn method_signature_value(reg: &Registry, arena: &IrArena, sig: &MethodSignature) -> Value {
    let mut map = Map::new();
    map.insert("declaringClass".to_string(), class_signature(reg, sig.declaring_class_sig_id, sig.declaring_class_temp_sig_id));
    map.insert("name".to_string(), json!(sig.method_sub_signature.method_name));
    map.insert(
        "parameters".to_string(),
        Value::Array(
            sig.method_sub_signature
                .parameters
                .iter()
                .map(|parameter| {
                    obj(vec![
                        ("name", json!(parameter.name)),
                        ("type", serialize_type(reg, arena, parameter.type_id, &mut HashSet::new())),
                        ("isOptional", json!(parameter.optional)),
                        ("isRest", json!(parameter.rest_flag)),
                    ])
                })
                .collect(),
        ),
    );
    map.insert("returnType".to_string(), serialize_type(reg, arena, sig.method_sub_signature.return_type_id, &mut HashSet::new()));
    Value::Object(map)
}

fn stub_method_signature(reg: &Registry, arena: &IrArena) -> Value {
    method_signature_value(reg, arena, &MethodSignature::new(0, MethodSubSignature::new("", Vec::new(), 0, false), None))
}

fn serialize_import(info: &ImportInfo) -> Value {
    let mut map = Map::new();
    map.insert("importName".to_string(), json!(info.get_import_clause_name()));
    map.insert("importType".to_string(), json!(info.get_import_type()));
    opt(&mut map, "importFrom", info.get_from().map(|value| json!(value)));
    opt(&mut map, "nameBeforeAs", info.get_name_before_as().map(|value| json!(value)));
    map.insert("modifiers".to_string(), json!(info.base.get_modifiers()));
    Value::Object(map)
}

fn serialize_export(info: &ExportInfo) -> Value {
    let mut map = Map::new();
    map.insert("exportName".to_string(), json!(info.get_export_clause_name()));
    map.insert("exportType".to_string(), json!(info.get_export_clause_type()));
    opt(&mut map, "exportFrom", info.get_from().map(|value| json!(value)));
    opt(&mut map, "nameBeforeAs", info.get_name_before_as().map(|value| json!(value)));
    map.insert("modifiers".to_string(), json!(info.base.get_modifiers()));
    Value::Object(map)
}

#[derive(Clone, Debug)]
pub struct StmtPositionEntry {
    pub class_name: String,
    pub method_name: String,
    pub parameter_count: u32,
    pub block_index: u32,
    pub stmt_index: u32,
    pub first_line: u32,
    pub first_col: u32,
    pub last_line: u32,
    pub last_col: u32,
}

pub fn file_stmt_positions(scene: &Scene, file_sig_id: i32) -> Vec<StmtPositionEntry> {
    let reg = &scene.registry;
    let mut entries = Vec::new();
    for class_id in 0..reg.class_sig_canonicalizer.size() {
        let Some(class) = reg.class_sig_canonicalizer.get_model(class_id) else {
            continue;
        };
        if class.declaring_file_id != file_sig_id {
            continue;
        }
        let class_name = class.get_name(reg);
        for method in class.get_methods(reg, true) {
            let Some(cfg_id) = method.get_cfg_id() else {
                continue;
            };
            let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
                continue;
            };
            let Some(signature) = method.get_signature(reg) else {
                continue;
            };
            let method_name = signature.method_sub_signature.method_name.clone();
            let parameter_count = signature.method_sub_signature.parameters.len() as u32;
            for (block_index, block) in cfg.blocks.iter().enumerate() {
                for (stmt_index, stmt_id) in block.stmts.iter().enumerate() {
                    let Some(position) = scene.ir_arena.stmt(*stmt_id).common.origin_full_position.as_ref() else {
                        continue;
                    };
                    entries.push(StmtPositionEntry {
                        class_name: class_name.clone(),
                        method_name: method_name.clone(),
                        parameter_count,
                        block_index: block_index as u32,
                        stmt_index: stmt_index as u32,
                        first_line: position.get_first_line().max(0) as u32,
                        first_col: position.get_first_col().max(0) as u32,
                        last_line: position.get_last_line().max(0) as u32,
                        last_col: position.get_last_col().max(0) as u32,
                    });
                }
            }
        }
    }
    entries
}

pub fn field_initializer_json(scene: &mut Scene, field_sig_id: i32) -> Option<String> {
    let field = scene.registry.field_sig_canonicalizer.get_model(field_sig_id.max(0) as usize)?.clone();
    if field.get_initializer().is_empty() {
        return None;
    }
    let string_type_id = scene.registry.string_type_id();
    let stmts: Vec<Value> = field
        .get_initializer()
        .iter()
        .map(|&id| serialize_stmt(&scene.registry, &scene.ir_arena, &scene.cfgs, string_type_id, id))
        .collect();
    let body = json!({
        "locals": [],
        "cfg": { "blocks": [ { "id": 0, "successors": [], "predecessors": [], "stmts": stmts } ] },
    });
    Some(body.to_string())
}

fn jsdoc_value(metadata: Option<&crate::model::ark_metadata::ArkMetadata>) -> Option<serde_json::Value> {
    let blocks = match metadata?.get(crate::model::ark_metadata::ArkMetadataKind::JsDoc)? {
        crate::model::ark_metadata::ArkMetadataType::JsDoc(blocks) => blocks,
        _ => return None,
    };
    let values: Vec<serde_json::Value> = blocks
        .iter()
        .map(|block| {
            serde_json::json!({
                "description": block.description,
                "params": block.params.iter().map(|param| serde_json::json!({
                    "name": param.name,
                    "type": param.type_,
                    "description": param.description,
                })).collect::<Vec<_>>(),
                "tags": block.tags.iter().map(|tag| serde_json::json!({
                    "name": tag.name,
                    "description": tag.description,
                })).collect::<Vec<_>>(),
                "returns": block.returns.iter().map(|item| serde_json::json!({
                    "type": item.type_,
                    "description": item.description,
                })).collect::<Vec<_>>(),
                "throws": block.throws.iter().map(|item| serde_json::json!({
                    "type": item.type_,
                    "description": item.description,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    Some(serde_json::Value::Array(values))
}

pub fn file_jsdoc_json(scene: &Scene, file_sig_id: i32) -> String {
    let reg = &scene.registry;
    let mut entries: Vec<serde_json::Value> = Vec::new();
    for namespace_id in 0..reg.namespace_sig_canonicalizer.size() {
        let Some(namespace) = reg.namespace_sig_canonicalizer.get_model(namespace_id) else {
            continue;
        };
        if namespace.declaring_file_id != file_sig_id {
            continue;
        }
        if let Some(jsdoc) = jsdoc_value(namespace.base.metadata.as_ref()) {
            entries.push(serde_json::json!({
                "kind": "namespace",
                "name": namespace.get_name(reg),
                "jsdoc": jsdoc,
            }));
        }
    }
    for class_id in 0..reg.class_sig_canonicalizer.size() {
        let Some(class) = reg.class_sig_canonicalizer.get_model(class_id) else {
            continue;
        };
        if class.declaring_file_id != file_sig_id {
            continue;
        }
        if let Some(jsdoc) = jsdoc_value(class.base.metadata.as_ref()) {
            let namespace = class
                .declaring_namespace_sig_id
                .and_then(|id| reg.namespace_sig_canonicalizer.get_model(id as usize))
                .map(|namespace| namespace.get_name(reg));
            entries.push(serde_json::json!({
                "kind": "class",
                "name": class.get_name(reg),
                "namespace": namespace,
                "jsdoc": jsdoc,
            }));
        }
        for method in class.get_methods(reg, true) {
            let Some(jsdoc) = jsdoc_value(method.base.metadata.as_ref()) else {
                continue;
            };
            let Some(signature) = method.get_signature(reg) else {
                continue;
            };
            entries.push(serde_json::json!({
                "kind": "method",
                "className": class.get_name(reg),
                "namespace": class
                    .declaring_namespace_sig_id
                    .and_then(|id| reg.namespace_sig_canonicalizer.get_model(id as usize))
                    .map(|namespace| namespace.get_name(reg)),
                "name": signature.method_sub_signature.method_name,
                "parameterCount": signature.method_sub_signature.parameters.len(),
                "jsdoc": jsdoc,
            }));
        }
    }
    serde_json::Value::Array(entries).to_string()
}
