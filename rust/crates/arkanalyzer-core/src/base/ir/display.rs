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

use super::arena::IrArena;
use super::model::FieldRefData;
use super::model::InvokeExprData;
use super::model::StmtKind;
use super::model::ValueData;
use crate::base::ids::StmtId;
use crate::base::ids::ValueId;

fn class_generic_suffix(reg: &crate::registry::Registry, name: &str) -> String {
    for id in 0..reg.class_sig_canonicalizer.size() {
        let Some(class_sig) = reg.class_sig_canonicalizer.get(id) else {
            continue;
        };
        if class_sig.class_name != name || class_sig.declaring_file_sig_id <= 0 {
            continue;
        }
        let Some(class) = reg.class_sig_canonicalizer.get_model(id) else {
            continue;
        };
        let Some(generics) = class.get_generic_type_ids() else {
            continue;
        };
        if generics.is_empty() {
            return String::new();
        }
        let parts: Vec<String> = generics.iter().map(|&generic| crate::base::r#type::type_to_string(reg, generic)).collect();
        return format!("<{}>", parts.join(", "));
    }
    String::new()
}

fn is_namespace_default_static_field(reg: &crate::registry::Registry, sig: &crate::model::ark_signature::FieldSignature) -> bool {
    if !sig.static_flag || sig.type_id != reg.unknown_type_id() {
        return false;
    }
    let Some(class_id) = sig.declaring_class_sig_id.filter(|id| *id > 0) else {
        return false;
    };
    let Some(class_sig) = reg.class_sig_canonicalizer.get(class_id as usize) else {
        return false;
    };
    class_sig.class_name == crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME
        && class_sig.declaring_namespace_sig_id.is_some()
        && reg
            .class_sig_canonicalizer
            .get_model(class_id as usize)
            .is_some_and(|class| !class.get_fields(reg).iter().any(|declared| declared.get_name(reg) == sig.field_name))
        && !class_sig
            .declaring_namespace_sig_id
            .and_then(|ns_id| reg.namespace_sig_canonicalizer.get_model(ns_id as usize))
            .is_some_and(|ns| ns.get_namespaces(reg).iter().any(|child| child.get_name(reg) == sig.field_name))
}

fn class_sig_for_temp_field(reg: &crate::registry::Registry, sig: &crate::model::ark_signature::FieldSignature) -> String {
    sig.declaring_class_sig_id
        .filter(|id| *id > 0)
        .and_then(|class_id| reg.class_sig_canonicalizer.get(class_id as usize))
        .map(|class_sig| class_sig.to_string_repr(reg))
        .unwrap_or_default()
}

fn field_sig_string(reg: &crate::registry::Registry, field: &FieldRefData) -> String {
    if field.get_field_sig_id() > 0
        && let Some(sig) = reg.field_sig_canonicalizer.get(field.get_field_sig_id() as usize)
    {
        if let Some(target) = match (sig.declaring_class_sig_id, sig.field_name.as_str()) {
            (Some(class_id), "done") if class_id > 0 => reg
                .class_sig_canonicalizer
                .get(class_id as usize)
                .and_then(|class| (class.class_name == "IteratorResult").then_some("IteratorReturnResult")),
            (Some(class_id), "value") if class_id > 0 => reg
                .class_sig_canonicalizer
                .get(class_id as usize)
                .and_then(|class| (class.class_name == "IteratorResult").then_some("IteratorYieldResult")),
            _ => None,
        } {
            if let Some(crate::registry::SdkGlobal::Class(target_id)) = crate::sdk::get_sdk_global(reg, target)
                && reg.class_sig_canonicalizer.get(target_id as usize).is_some()
            {
                let resolved = crate::model::ark_signature::FieldSignature::new_class(&sig.field_name, target_id, sig.type_id, sig.static_flag, None);
                return resolved.to_string_repr(reg);
            }
        }
        return sig.to_string_repr(reg);
    }
    if let Some(temp_id) = field.temp_sig()
        && let Some(sig) = reg.temp_field_sig_canonicalizer.get(temp_id.get() as usize)
    {
        // TS prints a synthetic static field on a namespace default class with the
        // `%dflt` class name (`functionType.%dflt.[static]name`), unlike declared
        // fields where the namespace name alone is used.
        if is_namespace_default_static_field(reg, &sig) {
            return format!(
                "{}.{}",
                class_sig_for_temp_field(reg, &sig),
                sig.to_string_repr(reg).rsplit_once('.').map(|(_, name)| name).unwrap_or(&sig.field_name)
            );
        }
        return sig.to_string_repr(reg);
    }
    if let Some(temp_id) = field.temp_sig() {
        let formal_id = reg.temp_field_sig_canonicalizer.get_replacement(temp_id.get() as usize);
        if formal_id != -1
            && let Some(sig) = reg.field_sig_canonicalizer.get(formal_id as usize)
        {
            return sig.to_string_repr(reg);
        }
    }
    String::new()
}

fn field_ref_name(reg: &crate::registry::Registry, field: &FieldRefData) -> String {
    if field.get_field_sig_id() > 0 {
        if let Some(sig) = reg.field_sig_canonicalizer.get(field.get_field_sig_id() as usize) {
            return sig.field_name.clone();
        }
    }
    if let Some(temp_id) = field.temp_sig() {
        if let Some(sig) = reg.temp_field_sig_canonicalizer.get(temp_id.get() as usize) {
            return sig.field_name.clone();
        }
        let formal_id = reg.temp_field_sig_canonicalizer.get_replacement(temp_id.get() as usize);
        if formal_id != -1 {
            if let Some(sig) = reg.field_sig_canonicalizer.get(formal_id as usize) {
                return sig.field_name.clone();
            }
        }
    }
    String::new()
}

fn method_sig_string(reg: &crate::registry::Registry, invoke: &InvokeExprData) -> String {
    if let Some(signature) = &invoke.signature {
        let formal = signature.declaring_class_sig_id > 0;
        let id_class = reg
            .method_sig_canonicalizer
            .get(invoke.method_sig_id.max(0) as usize)
            .map(|stored| stored.declaring_class_sig_id)
            .unwrap_or(-1);
        if formal && id_class != signature.declaring_class_sig_id {
            let value = signature.to_string_repr(reg);
            if !value.is_empty() {
                return value;
            }
        }
    }
    if invoke.method_sig_id >= 0 {
        if let Some(sig) = reg.method_sig_canonicalizer.get(invoke.method_sig_id as usize) {
            if !sig.method_sub_signature.method_name.is_empty() {
                return sig.to_string_repr(reg);
            }
        }
    }
    if let Some(temp_id) = invoke.temp_method_sig_id {
        if let Some(sig) = reg.temp_method_sig_canonicalizer.get(temp_id as usize) {
            return sig.to_string_repr(reg);
        }
        let formal_id = reg.temp_method_sig_canonicalizer.get_replacement(temp_id as usize);
        if formal_id != -1 {
            if let Some(sig) = reg.method_sig_canonicalizer.get(formal_id as usize) {
                return sig.to_string_repr(reg);
            }
        }
    }
    if let Some(signature) = &invoke.signature {
        let value = signature.to_string_repr(reg);
        if !value.is_empty() {
            return value;
        }
    }
    String::new()
}

impl IrArena {
    pub fn value_to_string(&self, reg: &crate::registry::Registry, id: ValueId, string_type_id: u32) -> String {
        use crate::base::r#type::type_to_string;
        let local_name = match self.value(id) {
            ValueData::Local(l) => Some(l.name_id),
            _ => None,
        };
        if let Some(name_id) = local_name {
            return self.strings.get(name_id).to_string();
        }
        let constant = match self.value(id) {
            ValueData::Constant(c) => Some((c.value_id(), c.get_type_id())),
            _ => None,
        };
        if let Some((value_id, type_id)) = constant {
            let text = self.strings.get(value_id);
            return if type_id == string_type_id { format!("'{text}'") } else { text.to_string() };
        }
        let closure = match self.value(id) {
            ValueData::ClosureFieldRef { base, field_name_id, .. } => Some((*base, *field_name_id)),
            _ => None,
        };
        if let Some((base, field_name_id)) = closure {
            return format!("{}.{}", self.value_to_string(reg, base, string_type_id), self.strings.get(field_name_id));
        }
        let global_name = match self.value(id) {
            ValueData::GlobalRef { name_id, .. } => Some(*name_id),
            _ => None,
        };
        if let Some(name_id) = global_name {
            return self.strings.get(name_id).to_string();
        }
        match self.value(id) {
            ValueData::Local(_) | ValueData::Constant(_) | ValueData::ClosureFieldRef { .. } | ValueData::GlobalRef { .. } => String::new(),
            ValueData::ArrayRef { base, index } => {
                format!("{}[{}]", self.value_to_string(reg, *base, string_type_id), self.value_to_string(reg, *index, string_type_id))
            }
            ValueData::InstanceFieldRef { base, field, .. } => {
                format!("{}.<{}>", self.value_to_string(reg, *base, string_type_id), field_sig_string(reg, field))
            }
            ValueData::StaticFieldRef { field } => field_sig_string(reg, field),
            ValueData::ParameterRef { index, param_type_id } => format!("parameter{}: {}", index, type_to_string(reg, *param_type_id)),
            ValueData::ThisRef { type_id } => format!("this: {}", type_to_string(reg, *type_id)),
            ValueData::CaughtExceptionRef { type_id } => format!("caughtexception: {}", type_to_string(reg, *type_id)),
            ValueData::InstanceInvokeExpr { base, invoke } => {
                let base_string = self.value_to_string(reg, *base, string_type_id);
                let signature = method_sig_string(reg, invoke);
                format!("instanceinvoke {}.<{}>{}", base_string, signature, self.args_to_string(reg, invoke, string_type_id))
            }
            ValueData::StaticInvokeExpr { invoke } => {
                format!("staticinvoke <{}>{}", method_sig_string(reg, invoke), self.args_to_string(reg, invoke, string_type_id))
            }
            ValueData::PtrInvokeExpr { ptr, invoke } => {
                let ptr_id = *ptr;
                let signature = method_sig_string(reg, invoke);
                let args = self.args_to_string(reg, invoke, string_type_id);
                format!("ptrinvoke {}<{}>{}", self.ptr_base_string(reg, ptr_id, string_type_id), signature, args)
            }
            ValueData::ConditionExpr { binop } | ValueData::NormalBinopExpr { binop } => {
                format!(
                    "{} {} {}",
                    self.value_to_string(reg, binop.op1, string_type_id),
                    binop.operator,
                    self.value_to_string(reg, binop.op2, string_type_id)
                )
            }
            ValueData::NewExpr { class_type_id } => format!("new {}", type_to_string(reg, *class_type_id)),
            ValueData::NewArrayExpr { base_type_id, size, .. } => {
                format!("newarray ({})[{}]", type_to_string(reg, *base_type_id), self.value_to_string(reg, *size, string_type_id))
            }
            ValueData::DeleteExpr { field } => format!("delete {}", self.value_to_string(reg, *field, string_type_id)),
            ValueData::AwaitExpr { promise } => format!("await {}", self.value_to_string(reg, *promise, string_type_id)),
            ValueData::YieldExpr { yield_value } => format!("yield {}", self.value_to_string(reg, *yield_value, string_type_id)),
            ValueData::TypeOfExpr { op } => format!("typeof {}", self.value_to_string(reg, *op, string_type_id)),
            ValueData::InstanceOfExpr { op, check_type_id } => {
                let check = match reg.type_canonicalizer.get(*check_type_id) {
                    Some(crate::base::r#type::TypeData::UnclearReference { name, .. }) => crate::base::r#type::class_string_by_name(reg, &name)
                        .map(|class| format!("{}{}", class, class_generic_suffix(reg, &name)))
                        .unwrap_or_else(|| type_to_string(reg, *check_type_id)),
                    _ => type_to_string(reg, *check_type_id),
                };
                format!("{} instanceof {}", self.value_to_string(reg, *op, string_type_id), check)
            }
            ValueData::CastExpr { op, type_id } => format!("<{}>{}", type_to_string(reg, *type_id), self.value_to_string(reg, *op, string_type_id)),
            ValueData::PhiExpr(phi) => {
                let parts: Vec<String> = phi.args.iter().map(|&a| self.value_to_string(reg, a, string_type_id)).collect();
                format!("phi({})", parts.join(", "))
            }
            ValueData::UnopExpr { op, operator, .. } => format!("{}{}", operator, self.value_to_string(reg, *op, string_type_id)),
        }
    }

    fn ptr_base_string(&self, reg: &crate::registry::Registry, id: ValueId, string_type_id: u32) -> String {
        let local_name = match self.value(id) {
            ValueData::Local(local) => Some(local.name_id),
            _ => None,
        };
        if let Some(name_id) = local_name {
            return self.strings.get(name_id).to_string();
        }
        match self.value(id) {
            ValueData::InstanceFieldRef { base, field, .. } => format!("{}.{}", self.value_to_string(reg, *base, string_type_id), field_ref_name(reg, field)),
            ValueData::StaticFieldRef { field } => field_ref_name(reg, field),
            _ => self.value_to_string(reg, id, string_type_id),
        }
    }

    fn args_to_string(&self, reg: &crate::registry::Registry, invoke: &InvokeExprData, string_type_id: u32) -> String {
        let mut strs: Vec<String> = Vec::new();
        strs.push("(".to_string());
        for (i, &arg) in self.invoke_args_of(invoke).iter().enumerate() {
            if invoke.spread_flags.as_ref().and_then(|flags| flags.get(i)).copied().unwrap_or(false) {
                strs.push("...".to_string());
            }
            strs.push(self.value_to_string(reg, arg, string_type_id));
            strs.push(", ".to_string());
        }
        if !self.invoke_args_of(invoke).is_empty() {
            strs.pop();
        }
        strs.push(")".to_string());
        strs.join("")
    }

    pub fn stmt_to_string(&self, reg: &crate::registry::Registry, id: StmtId, string_type_id: u32) -> String {
        match &self.stmt(id).kind {
            StmtKind::Assign { left, right } => {
                format!("{} = {}", self.value_to_string(reg, *left, string_type_id), self.value_to_string(reg, *right, string_type_id))
            }
            StmtKind::Invoke { invoke_expr } => self.value_to_string(reg, *invoke_expr, string_type_id),
            StmtKind::If { condition_expr } => format!("if {}", self.value_to_string(reg, *condition_expr, string_type_id)),
            StmtKind::Return { op } => format!("return {}", self.value_to_string(reg, *op, string_type_id)),
            StmtKind::ReturnVoid => "return".to_string(),
            StmtKind::Throw { op } => format!("throw {}", self.value_to_string(reg, *op, string_type_id)),
            StmtKind::Dummy { marker } => self.strings.get(*marker).to_string(),
            StmtKind::AliasTypeDefine(index) => {
                let data = &self.alias_type_defines[*index as usize];
                let rhs = if data.import_rhs == 0 {
                    crate::base::r#type::type_to_string(reg, data.right_type_id)
                } else {
                    self.strings.get(data.import_rhs - 1).to_string()
                };
                let mut s = format!("type {} = {}", crate::base::r#type::type_to_string(reg, data.alias_type_id), rhs);
                if data.modifiers & crate::model::ark_base_model::modifier_type::DECLARE != 0 {
                    s = format!("declare {}", s);
                }
                if data.modifiers & crate::model::ark_base_model::modifier_type::EXPORT != 0 {
                    s = format!("export {}", s);
                }
                s
            }
        }
    }
}
