use crate::base::constant::Constant;
use crate::model::ark_signature::MethodSignature;

pub type ValueId = u32;
pub type StmtId = u32;

#[derive(Clone, Debug)]
pub struct LocalData {
    pub name: String,
    pub type_id: u32,
    pub original_value: Option<ValueId>,
    pub declaring_stmt: Option<StmtId>,
    pub used_stmts: Vec<StmtId>,
    pub const_flag: bool,
}

#[derive(Clone, Debug)]
pub struct FieldRefData {
    pub field_sig_id: i32,
    pub temp_field_sig_id: Option<u32>,
    pub real_generic_type_ids: Option<Vec<u32>>,
    pub instantiated_type_id: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct InvokeExprData {
    pub signature: Option<MethodSignature>,
    pub method_sig_id: i32,
    pub temp_method_sig_id: Option<u32>,
    pub method_name: Option<String>,
    pub args: Vec<ValueId>,
    pub real_generic_type_ids: Option<Box<Vec<u32>>>,
    pub instantiated_type_id: Option<u32>,
    pub spread_flags: Option<Box<Vec<bool>>>,
}

#[derive(Clone, Debug)]
pub struct BinopExprData {
    pub op1: ValueId,
    pub op2: ValueId,
    pub operator: String,
    pub type_id: u32,
}

#[derive(Clone, Debug)]
pub enum ValueData {
    Local(LocalData),
    Constant(Constant),
    ArrayRef { base: ValueId, index: ValueId },
    InstanceFieldRef { base: ValueId, field: FieldRefData, dynamic: bool },
    StaticFieldRef { field: FieldRefData },
    ParameterRef { index: u32, param_type_id: u32 },
    ThisRef { type_id: u32 },
    CaughtExceptionRef { type_id: u32 },
    ClosureFieldRef { base: ValueId, field_name: String, type_id: u32 },
    GlobalRef { name: String, reference: Option<ValueId>, used_stmts: Vec<StmtId> },
    InstanceInvokeExpr { base: ValueId, invoke: InvokeExprData },
    StaticInvokeExpr { invoke: InvokeExprData },
    PtrInvokeExpr { ptr: ValueId, invoke: InvokeExprData },
    ConditionExpr { binop: BinopExprData },
    NormalBinopExpr { binop: BinopExprData },
    NewExpr { class_type_id: u32 },
    NewArrayExpr { base_type_id: u32, size: ValueId, from_literal: bool },
    DeleteExpr { field: ValueId },
    AwaitExpr { promise: ValueId },
    YieldExpr { yield_value: ValueId },
    TypeOfExpr { op: ValueId },
    InstanceOfExpr { op: ValueId, check_type_id: u32 },
    CastExpr { op: ValueId, type_id: u32 },
    PhiExpr { args: Vec<ValueId>, arg_to_block: Vec<(ValueId, u32)> },
    UnopExpr { op: ValueId, operator: String, type_id: u32 },
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    Assign {
        left: ValueId,
        right: ValueId,
    },
    Invoke {
        invoke_expr: ValueId,
    },
    If {
        condition_expr: ValueId,
    },
    Return {
        op: ValueId,
    },
    ReturnVoid,
    Throw {
        op: ValueId,
    },
    Dummy {
        marker: String,
    },
    AliasTypeDefine {
        alias_type_id: u32,
        right_type_id: u32,
        modifiers: u32,
        import_rhs: Option<String>,
    },
}

#[derive(Clone, Debug, Default)]
pub struct StmtCommon {
    pub origin_full_position: Option<crate::base::position::FullPosition>,
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub common: StmtCommon,
    pub kind: StmtKind,
}

#[derive(Default)]
pub struct IrArena {
    pub values: Vec<ValueData>,
    pub stmts: Vec<Stmt>,
}

impl IrArena {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_value(&mut self, v: ValueData) -> ValueId {
        let id = self.values.len() as ValueId;
        self.values.push(v);
        id
    }

    pub fn add_stmt(&mut self, kind: StmtKind) -> StmtId {
        let id = self.stmts.len() as StmtId;
        self.stmts.push(Stmt { common: StmtCommon::default(), kind });
        id
    }

    pub fn clone_stmt(&mut self, id: StmtId) -> StmtId {
        let new_id = self.stmts.len() as StmtId;
        let cloned = self.stmts[id as usize].clone();
        self.stmts.push(cloned);
        new_id
    }

    pub fn value(&self, id: ValueId) -> &ValueData {
        &self.values[id as usize]
    }

    pub fn value_mut(&mut self, id: ValueId) -> &mut ValueData {
        &mut self.values[id as usize]
    }

    pub fn stmt(&self, id: StmtId) -> &Stmt {
        &self.stmts[id as usize]
    }

    pub fn stmt_mut(&mut self, id: StmtId) -> &mut Stmt {
        &mut self.stmts[id as usize]
    }

    pub fn value_uses(&self, id: ValueId, acc: &mut Vec<ValueId>) {
        match self.value(id) {
            ValueData::Local(_)
            | ValueData::Constant(_)
            | ValueData::ParameterRef { .. }
            | ValueData::ThisRef { .. }
            | ValueData::CaughtExceptionRef { .. }
            | ValueData::ClosureFieldRef { .. }
            | ValueData::StaticFieldRef { .. }
            | ValueData::NewExpr { .. } => {}
            ValueData::ArrayRef { base, index } => {
                acc.push(*base);
                self.value_uses(*base, acc);
                acc.push(*index);
                self.value_uses(*index, acc);
            }
            ValueData::InstanceFieldRef { base, .. } => {
                acc.push(*base);
                self.value_uses(*base, acc);
            }
            ValueData::GlobalRef { reference, .. } => {
                if let Some(r) = reference {
                    self.value_uses(*r, acc);
                }
            }
            ValueData::InstanceInvokeExpr { base, invoke } => {
                acc.push(*base);
                self.value_uses(*base, acc);
                for &arg in &invoke.args {
                    acc.push(arg);
                }
                for &arg in &invoke.args {
                    self.value_uses(arg, acc);
                }
            }
            ValueData::StaticInvokeExpr { invoke } => {
                for &arg in &invoke.args {
                    acc.push(arg);
                }
                for &arg in &invoke.args {
                    self.value_uses(arg, acc);
                }
            }
            ValueData::PtrInvokeExpr { ptr, invoke } => {
                acc.push(*ptr);
                self.value_uses(*ptr, acc);
                for &arg in &invoke.args {
                    acc.push(arg);
                }
                for &arg in &invoke.args {
                    self.value_uses(arg, acc);
                }
            }
            ValueData::ConditionExpr { binop } | ValueData::NormalBinopExpr { binop } => {
                acc.push(binop.op1);
                self.value_uses(binop.op1, acc);
                acc.push(binop.op2);
                self.value_uses(binop.op2, acc);
            }
            ValueData::NewArrayExpr { size, .. } => {
                acc.push(*size);
                self.value_uses(*size, acc);
            }
            ValueData::DeleteExpr { field } => {
                acc.push(*field);
                self.value_uses(*field, acc);
            }
            ValueData::AwaitExpr { promise } => {
                acc.push(*promise);
                self.value_uses(*promise, acc);
            }
            ValueData::YieldExpr { yield_value } => {
                acc.push(*yield_value);
                self.value_uses(*yield_value, acc);
            }
            ValueData::TypeOfExpr { op } | ValueData::InstanceOfExpr { op, .. } | ValueData::CastExpr { op, .. } | ValueData::UnopExpr { op, .. } => {
                acc.push(*op);
                self.value_uses(*op, acc);
            }
            ValueData::PhiExpr { args, .. } => {
                for &arg in args {
                    acc.push(arg);
                }
            }
        }
    }

    pub fn stmt_uses(&self, id: StmtId, acc: &mut Vec<ValueId>) {
        match &self.stmt(id).kind {
            StmtKind::Assign { left, right } => {
                self.value_uses(*left, acc);
                acc.push(*right);
                self.value_uses(*right, acc);
            }
            StmtKind::Invoke { invoke_expr } => {
                acc.push(*invoke_expr);
                self.value_uses(*invoke_expr, acc);
            }
            StmtKind::If { condition_expr } => {
                acc.push(*condition_expr);
                self.value_uses(*condition_expr, acc);
            }
            StmtKind::Return { op } | StmtKind::Throw { op } => {
                acc.push(*op);
                self.value_uses(*op, acc);
            }
            StmtKind::ReturnVoid => {}
            StmtKind::Dummy { .. } => {}
            StmtKind::AliasTypeDefine { .. } => {}
        }
    }

    pub fn stmt_def(&self, id: StmtId) -> Option<ValueId> {
        match &self.stmt(id).kind {
            StmtKind::Assign { left, .. } => Some(*left),
            _ => None,
        }
    }

    pub fn stmt_is_branch(&self, id: StmtId) -> bool {
        matches!(&self.stmt(id).kind, StmtKind::If { .. })
    }

    pub fn stmt_expected_successor_count(&self, id: StmtId) -> u32 {
        match &self.stmt(id).kind {
            StmtKind::If { .. } => 2,
            StmtKind::Return { .. } | StmtKind::ReturnVoid => 0,
            _ => 1,
        }
    }

    pub fn value_to_string(&self, reg: &crate::common::registry::Registry, id: ValueId, string_type_id: u32) -> String {
        use crate::base::r#type::type_to_string;
        match self.value(id) {
            ValueData::Local(l) => l.name.clone(),
            ValueData::Constant(c) => c.to_string_with(string_type_id),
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
            ValueData::ClosureFieldRef { base, field_name, .. } => format!("{}.{}", self.value_to_string(reg, *base, string_type_id), field_name),
            ValueData::GlobalRef { name, .. } => name.clone(),
            ValueData::InstanceInvokeExpr { base, invoke } => {
                let base_string = self.value_to_string(reg, *base, string_type_id);
                let signature = method_sig_string(reg, invoke);
                format!("instanceinvoke {}.<{}>{}", base_string, signature, self.args_to_string(reg, invoke, string_type_id))
            }
            ValueData::StaticInvokeExpr { invoke } => {
                format!("staticinvoke <{}>{}", method_sig_string(reg, invoke), self.args_to_string(reg, invoke, string_type_id))
            }
            ValueData::PtrInvokeExpr { ptr, invoke } => {
                let ptr_name = match self.value(*ptr) {
                    ValueData::Local(l) => l.name.clone(),
                    ValueData::InstanceFieldRef { base, field, .. } => format!("{}.{}", self.value_to_string(reg, *base, string_type_id), field_ref_name(reg, field)),
                    ValueData::StaticFieldRef { field } => field_ref_name(reg, field),
                    _ => self.value_to_string(reg, *ptr, string_type_id),
                };
                format!("ptrinvoke {}<{}>{}", ptr_name, method_sig_string(reg, invoke), self.args_to_string(reg, invoke, string_type_id))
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
                    Some(crate::base::r#type::TypeData::UnclearReference { name, .. }) => crate::base::r#type::class_string_by_name(reg, &name).unwrap_or_else(|| type_to_string(reg, *check_type_id)),
                    _ => type_to_string(reg, *check_type_id),
                };
                format!("{} instanceof {}", self.value_to_string(reg, *op, string_type_id), check)
            }
            ValueData::CastExpr { op, type_id } => format!("<{}>{}", type_to_string(reg, *type_id), self.value_to_string(reg, *op, string_type_id)),
            ValueData::PhiExpr { args, .. } => {
                let parts: Vec<String> = args.iter().map(|&a| self.value_to_string(reg, a, string_type_id)).collect();
                format!("phi({})", parts.join(", "))
            }
            ValueData::UnopExpr { op, operator, .. } => format!("{}{}", operator, self.value_to_string(reg, *op, string_type_id)),
        }
    }

    fn args_to_string(&self, reg: &crate::common::registry::Registry, invoke: &InvokeExprData, string_type_id: u32) -> String {
        let mut strs: Vec<String> = Vec::new();
        strs.push("(".to_string());
        if !invoke.args.is_empty() {
            for (i, &arg) in invoke.args.iter().enumerate() {
                if let Some(flags) = &invoke.spread_flags {
                    if flags.get(i).copied().unwrap_or(false) {
                        strs.push("...".to_string());
                    }
                }
                strs.push(self.value_to_string(reg, arg, string_type_id));
                strs.push(", ".to_string());
            }
            strs.pop();
        }
        strs.push(")".to_string());
        strs.join("")
    }

    pub fn stmt_to_string(&self, reg: &crate::common::registry::Registry, id: StmtId, string_type_id: u32) -> String {
        match &self.stmt(id).kind {
            StmtKind::Assign { left, right } => {
                format!("{} = {}", self.value_to_string(reg, *left, string_type_id), self.value_to_string(reg, *right, string_type_id))
            }
            StmtKind::Invoke { invoke_expr } => self.value_to_string(reg, *invoke_expr, string_type_id),
            StmtKind::If { condition_expr } => format!("if {}", self.value_to_string(reg, *condition_expr, string_type_id)),
            StmtKind::Return { op } => format!("return {}", self.value_to_string(reg, *op, string_type_id)),
            StmtKind::ReturnVoid => "return".to_string(),
            StmtKind::Throw { op } => format!("throw {}", self.value_to_string(reg, *op, string_type_id)),
            StmtKind::Dummy { marker } => marker.clone(),
            StmtKind::AliasTypeDefine {
                alias_type_id,
                right_type_id,
                modifiers,
                import_rhs,
            } => {
                let rhs = match import_rhs {
                    Some(text) => text.clone(),
                    None => crate::base::r#type::type_to_string(reg, *right_type_id),
                };
                let mut s = format!("type {} = {}", crate::base::r#type::type_to_string(reg, *alias_type_id), rhs);
                if modifiers & crate::model::ark_base_model::modifier_type::DECLARE != 0 {
                    s = format!("declare {}", s);
                }
                if modifiers & crate::model::ark_base_model::modifier_type::EXPORT != 0 {
                    s = format!("export {}", s);
                }
                s
            }
        }
    }
}

fn field_sig_string(reg: &crate::common::registry::Registry, field: &FieldRefData) -> String {
    if field.field_sig_id > 0 {
        if let Some(sig) = reg.field_sig_canonicalizer.get(field.field_sig_id as usize) {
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
                if let Some(crate::common::registry::SdkGlobal::Class(target_id)) = crate::sdk::get_sdk_global(reg, target) {
                    if let Some(target_sig) = reg.class_sig_canonicalizer.get(target_id as usize) {
                        let resolved = crate::model::ark_signature::FieldSignature::new_class(&sig.field_name, target_id, sig.type_id, sig.static_flag, None);
                        let _ = target_sig;
                        return resolved.to_string_repr(reg);
                    }
                }
            }
            return sig.to_string_repr(reg);
        }
    }
    if let Some(temp_id) = field.temp_field_sig_id {
        if let Some(sig) = reg.temp_field_sig_canonicalizer.get(temp_id as usize) {
            return sig.to_string_repr(reg);
        }
        let formal_id = reg.temp_field_sig_canonicalizer.get_replacement(temp_id as usize);
        if formal_id != -1 {
            if let Some(sig) = reg.field_sig_canonicalizer.get(formal_id as usize) {
                return sig.to_string_repr(reg);
            }
        }
    }
    String::new()
}

fn field_ref_name(reg: &crate::common::registry::Registry, field: &FieldRefData) -> String {
    if field.field_sig_id > 0 {
        if let Some(sig) = reg.field_sig_canonicalizer.get(field.field_sig_id as usize) {
            return sig.field_name.clone();
        }
    }
    if let Some(temp_id) = field.temp_field_sig_id {
        if let Some(sig) = reg.temp_field_sig_canonicalizer.get(temp_id as usize) {
            return sig.field_name.clone();
        }
        let formal_id = reg.temp_field_sig_canonicalizer.get_replacement(temp_id as usize);
        if formal_id != -1 {
            if let Some(sig) = reg.field_sig_canonicalizer.get(formal_id as usize) {
                return sig.field_name.clone();
            }
        }
    }
    String::new()
}

fn method_sig_string(reg: &crate::common::registry::Registry, invoke: &InvokeExprData) -> String {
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
