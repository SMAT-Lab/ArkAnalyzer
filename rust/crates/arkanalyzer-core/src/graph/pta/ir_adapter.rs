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

//! Adapter from the Rust IR arena to the PAG builder inputs.
//!
//! Converts `IrArena` values/statements into `PagValue`, `AssignStmtShape`, `AssignStmtInfo`
//! and `CallArg` so the ported PAG builder can run on the real IR. Type facts (function type,
//! collection class, field names) are injected because they live in the canonicalizer.

use crate::base::ir::{FieldRefData, IrArena, StmtId, StmtKind, ValueData, ValueId};

use super::pag::{PagNodeKind, PagValue, classify_node_kind};
use super::pag_builder::{AssignStmtInfo, AssignStmtShape, CallArg, StmtOperand};

pub struct IrAdapter<'a> {
    pub arena: &'a IrArena,
    pub is_function_type: &'a dyn Fn(u32) -> bool,
    pub field_name: &'a dyn Fn(&FieldRefData) -> String,
    pub is_collection_class: &'a dyn Fn(&str) -> bool,
    pub class_name_of_type: &'a dyn Fn(u32) -> Option<String>,
    pub local_aliases: Option<&'a std::collections::HashMap<u32, u32>>,
}

impl<'a> IrAdapter<'a> {
    pub fn value(&self, id: ValueId) -> Option<&ValueData> {
        self.arena.values.get(id.get() as usize)
    }

    pub fn pag_value(&self, id: ValueId) -> Option<PagValue> {
        let kind = match self.value(id)? {
            ValueData::Local(local) => Some(("local", local.name_id, 0u32, 0u32)),
            ValueData::Constant(constant) => Some(("const", constant.value_id(), 0, 0)),
            ValueData::ClosureFieldRef { field_name_id, .. } => Some(("closure", *field_name_id, 0, 0)),
            ValueData::GlobalRef { name_id, .. } => Some(("global", *name_id, 0, 0)),
            ValueData::InstanceFieldRef { base, field, .. } => Some(("ifield", 0, base.get(), field.get_field_sig_id() as u32)),
            ValueData::StaticFieldRef { field } => Some(("sfield", 0, 0, field.get_field_sig_id() as u32)),
            ValueData::ArrayRef { base, .. } => Some(("array", 0, base.get(), 0)),
            ValueData::NewExpr { .. } => Some(("new", 0, 0, 0)),
            ValueData::NewArrayExpr { .. } => Some(("newarray", 0, 0, 0)),
            ValueData::ParameterRef { index, .. } => Some(("param", *index, 0, 0)),
            ValueData::ThisRef { .. } => Some(("this", 0, 0, 0)),
            _ => None,
        }?;
        match kind.0 {
            "local" => {
                let aliased = self.local_aliases.and_then(|aliases| aliases.get(&id.get())).copied();
                let value_id = aliased.unwrap_or(id.into());
                let name_id = match aliased.and_then(|target| self.value(target.into())) {
                    Some(ValueData::Local(target_local)) => target_local.name_id,
                    _ => kind.1,
                };
                Some(PagValue::Local {
                    value_id,
                    name: self.arena.strings.get(name_id).to_string(),
                })
            }
            "const" => Some(PagValue::Constant {
                value_id: id.into(),
                text: self.arena.strings.get(kind.1).to_string(),
            }),
            "closure" => Some(PagValue::ClosureField {
                value_id: id.into(),
                field_name: self.arena.strings.get(kind.1).to_string(),
            }),
            "global" => (self.arena.strings.get(kind.1) == "globalThis").then_some(PagValue::GlobalThis { value_id: id.into() }),
            "ifield" => {
                let field = match self.value(id) {
                    Some(ValueData::InstanceFieldRef { field, .. }) => field,
                    _ => return None,
                };
                Some(PagValue::InstanceField {
                    value_id: id.into(),
                    base_value_id: kind.2,
                    field_key: (self.field_name)(field),
                })
            }
            "sfield" => {
                let field = match self.value(id) {
                    Some(ValueData::StaticFieldRef { field }) => field,
                    _ => return None,
                };
                Some(PagValue::StaticField {
                    value_id: id.into(),
                    field_key: (self.field_name)(field),
                })
            }
            "array" => Some(PagValue::ArrayRef {
                value_id: id.into(),
                base_value_id: kind.2,
            }),
            "new" => Some(PagValue::NewExpr { value_id: id.into() }),
            "newarray" => Some(PagValue::NewArrayExpr { value_id: id.into() }),
            "param" => Some(PagValue::Parameter { value_id: id.into(), index: kind.1 }),
            "this" => Some(PagValue::ThisRef { value_id: id.into() }),
            _ => None,
        }
    }

    fn is_global_this(&self, id: ValueId) -> bool {
        let bits = match self.value(id) {
            Some(ValueData::Local(local)) => Some((local.name_id, local.get_declaring_stmt())),
            _ => None,
        };
        let Some((name_id, declaring_stmt)) = bits else {
            return false;
        };
        self.arena.strings.get(name_id) == "globalThis" && declaring_stmt.is_none()
    }

    fn local_is_function_type(&self, id: ValueId) -> bool {
        match self.value(id) {
            Some(ValueData::Local(local)) => local.get_declaring_stmt().is_none() && (self.is_function_type)(local.type_id),
            _ => false,
        }
    }

    fn field_is_function_type(&self, field: &FieldRefData) -> bool {
        field.instantiated_type().map(|type_id| (self.is_function_type)(type_id.get())).unwrap_or(false)
    }

    pub fn node_kind(&self, id: ValueId) -> Option<PagNodeKind> {
        let value = self.pag_value(id)?;
        let is_function = self.local_is_function_type(id)
            || match self.value(id) {
                Some(ValueData::InstanceFieldRef { field, .. } | ValueData::StaticFieldRef { field }) => self.field_is_function_type(field),
                _ => false,
            };
        Some(classify_node_kind(&value, is_function, self.is_global_this(id), false))
    }

    pub fn container_class(&self, id: ValueId) -> Option<String> {
        match self.value(id)? {
            ValueData::NewExpr { class_type_id } => {
                let class_name = (self.class_name_of_type)(*class_type_id)?;
                (self.is_collection_class)(&class_name).then_some(class_name)
            }
            ValueData::NewArrayExpr { .. } => Some("lib.es5.d.ts: Array".to_string()),
            _ => None,
        }
    }

    pub fn operand(&self, id: ValueId) -> StmtOperand {
        let local_bits = match self.value(id) {
            Some(ValueData::Local(local)) => Some((local.name_id, local.type_id, local.get_declaring_stmt().is_some())),
            _ => None,
        };
        if let Some((name_id, type_id, has_declaring_stmt)) = local_bits {
            return StmtOperand::Local {
                name: self.arena.strings.get(name_id).to_string(),
                is_function_type: (self.is_function_type)(type_id),
                has_declaring_stmt,
            };
        }
        match self.value(id) {
            Some(ValueData::InstanceFieldRef { field, .. }) => StmtOperand::InstanceField {
                is_function_type: self.field_is_function_type(field),
            },
            Some(ValueData::StaticFieldRef { field }) => StmtOperand::StaticField {
                is_function_type: self.field_is_function_type(field),
            },
            Some(ValueData::ArrayRef { .. }) => StmtOperand::ArrayRef,
            Some(ValueData::ParameterRef { .. }) => StmtOperand::Parameter,
            Some(ValueData::ThisRef { .. }) => StmtOperand::ThisRef,
            Some(ValueData::ClosureFieldRef { .. }) => StmtOperand::ClosureField { is_function_type: false },
            Some(ValueData::NewExpr { .. }) => StmtOperand::NewExpr,
            Some(ValueData::NewArrayExpr { .. }) => StmtOperand::NewArrayExpr,
            Some(ValueData::Constant(_)) => StmtOperand::Constant,
            _ => StmtOperand::Other,
        }
    }

    pub fn assign_stmt_info(&self, stmt: StmtId) -> Option<AssignStmtInfo> {
        let kind = &self.arena.stmts.get(stmt.get() as usize)?.kind;
        let StmtKind::Assign { left, right } = kind else {
            return None;
        };
        let left_value = self.pag_value(*left)?;
        let right_value = self.pag_value(*right)?;
        let left_kind = self.node_kind(*left)?;
        let right_kind = self.node_kind(*right)?;
        let shape = AssignStmtShape::new(self.operand(*left), self.operand(*right));
        Some(AssignStmtInfo::new(stmt.into(), left_value, right_value, left_kind, right_kind, shape))
    }

    pub fn assign_left(&self, stmt: StmtId) -> Option<(PagValue, PagNodeKind)> {
        let StmtKind::Assign { left, .. } = &self.arena.stmts.get(stmt.get() as usize)?.kind else {
            return None;
        };
        Some((self.pag_value(*left)?, self.node_kind(*left)?))
    }

    pub fn call_arg(&self, id: ValueId) -> Option<CallArg> {
        let value = self.pag_value(id)?;
        let kind = self.node_kind(id)?;
        Some(CallArg {
            value,
            kind,
            is_constant: matches!(self.value(id), Some(ValueData::Constant(_))),
            is_expression: matches!(
                self.value(id),
                Some(
                    ValueData::InstanceInvokeExpr { .. }
                        | ValueData::StaticInvokeExpr { .. }
                        | ValueData::PtrInvokeExpr { .. }
                        | ValueData::NormalBinopExpr { .. }
                        | ValueData::ConditionExpr { .. }
                        | ValueData::CastExpr { .. }
                        | ValueData::UnopExpr { .. }
                        | ValueData::AwaitExpr { .. }
                        | ValueData::TypeOfExpr { .. }
                )
            ),
        })
    }

    pub fn invoke_args(&self, stmt: StmtId) -> Vec<ValueId> {
        let Some(stmt) = self.arena.stmts.get(stmt.get() as usize) else {
            return Vec::new();
        };
        match &stmt.kind {
            StmtKind::Invoke { invoke_expr } => match self.value(*invoke_expr) {
                Some(ValueData::InstanceInvokeExpr { invoke, .. }) | Some(ValueData::StaticInvokeExpr { invoke }) | Some(ValueData::PtrInvokeExpr { invoke, .. }) => {
                    self.arena.invoke_args_of(invoke).to_vec()
                }
                _ => Vec::new(),
            },
            StmtKind::Assign { right, .. } => match self.value(*right) {
                Some(ValueData::InstanceInvokeExpr { invoke, .. }) | Some(ValueData::StaticInvokeExpr { invoke }) | Some(ValueData::PtrInvokeExpr { invoke, .. }) => {
                    self.arena.invoke_args_of(invoke).to_vec()
                }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::IrAdapter;
    use crate::base::ir::{FieldRefData, IrArena, StmtKind, ValueData, ValueId};

    fn add_local(arena: &mut IrArena, name: &str, type_id: u32) -> ValueId {
        arena.add_named_local(name, type_id)
    }

    fn field(field_sig_id: i32) -> FieldRefData {
        FieldRefData::new(field_sig_id, None, Some(crate::base::ids::TypeId::from(9)))
    }

    fn adapter<'a>(arena: &'a IrArena, is_function_type: &'a dyn Fn(u32) -> bool) -> IrAdapter<'a> {
        IrAdapter {
            arena,
            is_function_type,
            field_name: &|field| format!("Obj.f{}", field.get_field_sig_id()),
            is_collection_class: &|name| name.ends_with("Set") || name.ends_with("Array"),
            class_name_of_type: &|type_id| Some(format!("Cls{type_id}")),
            local_aliases: None,
        }
    }

    #[test]
    fn converts_ir_values_to_pag_values_and_kinds() {
        let mut arena = IrArena::new();
        let local_value = add_local(&mut arena, "a", 1);
        let function_local = add_local(&mut arena, "cb", 2);
        let constant = arena.add_constant("1", 3);
        let param = arena.add_value(ValueData::ParameterRef { index: 0, param_type_id: 4 });
        let this_ref = arena.add_value(ValueData::ThisRef { type_id: 5 });
        let array_ref = arena.add_value(ValueData::ArrayRef { base: local_value, index: constant });
        let instance_field = arena.add_value(ValueData::InstanceFieldRef { base: local_value, field: field(7) });
        let static_field = arena.add_value(ValueData::StaticFieldRef { field: field(8) });
        let new_expr = arena.add_value(ValueData::NewExpr { class_type_id: 10 });
        let field_name_id = arena.strings.intern("captured");
        let closure_field = arena.add_value(ValueData::ClosureFieldRef {
            base: local_value,
            field_name_id,
            type_id: 11,
        });
        let is_function = |type_id: u32| type_id == 2 || type_id == 9;
        let adapter = adapter(&arena, &is_function);

        assert_eq!(
            adapter.pag_value(local_value),
            Some(super::PagValue::Local {
                value_id: local_value.into(),
                name: "a".to_string()
            })
        );
        assert_eq!(adapter.node_kind(local_value), Some(super::PagNodeKind::LocalVar));
        assert_eq!(adapter.node_kind(function_local), Some(super::PagNodeKind::Function));
        assert_eq!(adapter.node_kind(constant), Some(super::PagNodeKind::LocalVar));
        assert_eq!(adapter.node_kind(param), Some(super::PagNodeKind::Param));
        assert_eq!(adapter.node_kind(this_ref), Some(super::PagNodeKind::ThisRef));
        assert_eq!(adapter.node_kind(array_ref), Some(super::PagNodeKind::LocalVar));
        assert_eq!(adapter.node_kind(instance_field), Some(super::PagNodeKind::Function));
        assert_eq!(adapter.node_kind(static_field), Some(super::PagNodeKind::Function));
        assert_eq!(adapter.node_kind(new_expr), Some(super::PagNodeKind::HeapObj));
        assert!(matches!(adapter.pag_value(closure_field), Some(super::PagValue::ClosureField { .. })));
    }

    #[test]
    fn classifies_collection_new_expressions() {
        let mut arena = IrArena::new();
        let set_new = arena.add_value(ValueData::NewExpr { class_type_id: 20 });
        let plain_new = arena.add_value(ValueData::NewExpr { class_type_id: 21 });
        let array_literal = arena.add_value(ValueData::NewArrayExpr {
            base_type_id: 3,
            size: ValueId::from(0),
            from_literal: true,
        });
        let adapter = IrAdapter {
            arena: &arena,
            is_function_type: &|_| false,
            field_name: &|_| String::new(),
            is_collection_class: &|name| name.ends_with("Set"),
            class_name_of_type: &|type_id| Some(if type_id == 20 { "lib.es2015.collection.d.ts: Set".to_string() } else { "Foo".to_string() }),
            local_aliases: None,
        };
        assert_eq!(adapter.container_class(set_new), Some("lib.es2015.collection.d.ts: Set".to_string()));
        assert_eq!(adapter.container_class(plain_new), None);
        assert_eq!(adapter.container_class(array_literal), Some("lib.es5.d.ts: Array".to_string()));
    }

    #[test]
    fn converts_assign_statements_and_operands() {
        let mut arena = IrArena::new();
        let a = add_local(&mut arena, "a", 1);
        let b = add_local(&mut arena, "b", 1);
        let new_expr = arena.add_value(ValueData::NewExpr { class_type_id: 30 });
        let field_ref = arena.add_value(ValueData::InstanceFieldRef { base: a, field: field(9) });
        let copy_stmt = arena.add_stmt(StmtKind::Assign { left: b, right: a });
        let new_stmt = arena.add_stmt(StmtKind::Assign { left: a, right: new_expr });
        let load_stmt = arena.add_stmt(StmtKind::Assign { left: b, right: field_ref });
        let adapter = adapter(&arena, &|_| false);

        let copy = adapter.assign_stmt_info(copy_stmt).expect("copy");
        assert_eq!(copy.shape, super::AssignStmtShape::new(adapter.operand(b), adapter.operand(a)));
        assert_eq!(copy.left_kind, super::PagNodeKind::LocalVar);
        let new_info = adapter.assign_stmt_info(new_stmt).expect("new");
        assert_eq!(new_info.shape, super::AssignStmtShape::new(adapter.operand(a), super::StmtOperand::NewExpr));
        let load = adapter.assign_stmt_info(load_stmt).expect("load");
        assert!(matches!(load.shape.right, super::StmtOperand::InstanceField { .. }));
        assert_eq!(load.right_kind, super::PagNodeKind::RefVar);
    }

    #[test]
    fn converts_invoke_arguments_and_call_args() {
        let mut arena = IrArena::new();
        let this_arg = add_local(&mut arena, "thisArg", 1);
        let constant = arena.add_constant("x", 2);
        let args = arena.intern_invoke_args(&[this_arg, constant]);
        let invoke = arena.add_value(ValueData::InstanceInvokeExpr {
            base: this_arg,
            invoke: Box::new(crate::base::ir::InvokeExprData {
                signature: None,
                method_sig_id: 5,
                temp_method_sig_id: None,
                method_name: Some(crate::base::ir::SharedStr::from("call")),
                args,
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            }),
        });
        let invoke_stmt = arena.add_stmt(StmtKind::Invoke { invoke_expr: invoke });
        let adapter = adapter(&arena, &|_| false);
        assert_eq!(adapter.invoke_args(invoke_stmt), vec![this_arg, constant]);
        let arg = adapter.call_arg(constant).expect("call arg");
        assert!(arg.is_constant);
        assert!(!arg.is_expression);
        let this = adapter.call_arg(this_arg).expect("this arg");
        assert!(!this.is_constant);
    }
}
