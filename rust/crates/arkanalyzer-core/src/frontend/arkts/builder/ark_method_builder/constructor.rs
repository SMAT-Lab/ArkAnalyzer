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

use super::declaration::invoke_method_name;
use super::lookup::class_is_library;
use super::lookup::resolve_super_class;
use crate::base::ir::InvokeExprData;
use crate::base::ir::IrArena;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::names::source::CONSTRUCTOR_NAME;
use crate::base::position::FullPosition;
use crate::frontend::arkts::builder::method_builder::check_and_update_method;
use crate::graph::cfg::BasicBlock;
use crate::graph::cfg::Cfg;
use crate::model::ark_body::ArkBody;
use crate::model::ark_class::ArkClass;
use crate::model::ark_class::class_category;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::MethodSignature;
use crate::model::ark_signature::MethodSubSignature;
use crate::registry::Registry;
use indexmap::IndexMap;

pub fn need_default_constructor(reg: &Registry, cls: &ArkClass, is_library: bool) -> bool {
    cls.get_method_with_name(reg, CONSTRUCTOR_NAME).is_none()
        && (cls.get_category() == class_category::CLASS || cls.get_category() == class_category::OBJECT)
        && !cls.is_default_ark_class(reg)
        && !is_library
        && !cls.is_declare()
}

pub fn add_init_in_constructor(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut [Cfg], ctor: &ArkMethod, cls: &ArkClass) {
    let Some(body) = ctor.get_body() else {
        return;
    };
    let Some(&this_local) = body.get_locals().get(&ir_arena.strings, "this") else {
        return;
    };
    let Some(cfg_id) = body.get_cfg() else {
        return;
    };
    let Some(instance_init_sig_id) = cls.instance_init_method_sig_id else {
        return;
    };
    let Some(instance_init_sig) = reg.method_sig_canonicalizer.get(instance_init_sig_id as usize) else {
        return;
    };
    let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&instance_init_sig);
    let args = ir_arena.intern_invoke_args(&[]);
    let invoke_expr = ir_arena.add_value(ValueData::InstanceInvokeExpr {
        base: this_local.into(),
        invoke: Box::new(InvokeExprData {
            signature: None,
            method_name: None,
            method_sig_id,
            temp_method_sig_id,
            args,
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: None,
        }),
    });
    let init_stmt = ir_arena.add_stmt(StmtKind::Invoke { invoke_expr });
    let cfg = &mut cfgs[cfg_id as usize];
    let Some(starting_block) = cfg.get_starting_block(ir_arena) else {
        return;
    };
    let stmts = cfg.blocks[starting_block.get() as usize].stmts.clone();
    let index = constructor_insert_index(reg, ir_arena, &stmts);
    cfg.blocks[starting_block.get() as usize].stmts.insert(index, init_stmt);
    cfg.update_stmt_to_block(ir_arena, starting_block, &[init_stmt]);
    insert_parameter_property_assignments(
        ir_arena,
        cfg,
        &ParameterPropertyAssignment {
            reg,
            cls,
            body,
            this_local,
            starting_block,
            index,
        },
    );
}

fn constructor_insert_index(reg: &Registry, ir_arena: &IrArena, stmts: &[crate::base::ir::StmtId]) -> usize {
    let mut index = 0;
    for &s in stmts {
        let skip = match &ir_arena.stmt(s).kind {
            StmtKind::Invoke { invoke_expr } => match ir_arena.value(*invoke_expr) {
                ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } => {
                    invoke.method_sig_id >= 0
                        && reg
                            .method_sig_canonicalizer
                            .get(invoke.method_sig_id as usize)
                            .map(|sig| sig.method_sub_signature.method_name == CONSTRUCTOR_NAME)
                            .unwrap_or(false)
                }
                _ => false,
            },
            StmtKind::Assign { right, .. } => matches!(ir_arena.value(*right), ValueData::ParameterRef { .. } | ValueData::ThisRef { .. }),
            _ => false,
        };
        if skip {
            index += 1;
        } else {
            break;
        }
    }
    index
}

struct ParameterPropertyAssignment<'a> {
    reg: &'a Registry,
    cls: &'a ArkClass,
    body: &'a ArkBody,
    this_local: u32,
    starting_block: crate::base::ids::BlockId,
    index: usize,
}

fn insert_parameter_property_assignments(ir_arena: &mut IrArena, cfg: &mut Cfg, context: &ParameterPropertyAssignment<'_>) {
    let mut offset = 1usize;
    for field in context.cls.get_fields(context.reg) {
        if field.get_category() != crate::model::ark_field::field_category::PARAMETER_PROPERTY {
            continue;
        }
        let name = field.get_name(context.reg);
        let Some(&parameter) = context.body.get_locals().get(&ir_arena.strings, name.as_str()) else {
            continue;
        };
        let field_sig_id = field.get_field_sig_id();
        let field_type = field.get_type_id(context.reg);
        let field_ref = ir_arena.add_value(ValueData::InstanceFieldRef {
            base: context.this_local.into(),
            field: crate::base::ir::FieldRefData::new(field_sig_id, None, Some(crate::base::ids::TypeId::from(field_type))),
        });
        let assign = ir_arena.add_stmt(StmtKind::Assign {
            left: field_ref,
            right: parameter.into(),
        });
        ir_arena.set_stmt_operand_original_positions(assign, &[FullPosition::DEFAULT, FullPosition::DEFAULT, FullPosition::DEFAULT]);
        if field.get_question_token() && cfg.blocks.len() > 1 {
            let last = cfg.blocks.len() - 1;
            cfg.blocks[last].stmts.insert(0, assign);
            let last_block = crate::base::ids::BlockId::new(last as u32).expect("block id is valid");
            cfg.update_stmt_to_block(ir_arena, last_block, &[assign]);
        } else {
            cfg.blocks[context.starting_block.get() as usize].stmts.insert(context.index + offset, assign);
            cfg.update_stmt_to_block(ir_arena, context.starting_block, &[assign]);
            offset += 1;
        }
    }
}

pub fn replace_super_2_constructor(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut [Cfg], ctor: &ArkMethod, cls: &ArkClass) {
    if ctor.get_name(reg) != CONSTRUCTOR_NAME {
        return;
    }
    let body = match ctor.get_body() {
        Some(b) => b,
        None => return,
    };
    let this_local = match body.get_locals().get(&ir_arena.strings, "this") {
        Some(&id) => id,
        None => return,
    };
    let cfg_id = match body.get_cfg() {
        Some(id) => id as usize,
        None => return,
    };
    let starting_block = match cfgs[cfg_id].get_starting_block(ir_arena) {
        Some(b) => b.get() as usize,
        None => return,
    };
    let stmts = cfgs[cfg_id].blocks[starting_block].stmts.clone();
    let mut super_stmt: Option<(crate::base::ir::StmtId, crate::base::ir::ValueId)> = None;
    for &s in &stmts {
        if let StmtKind::Invoke { invoke_expr } = &ir_arena.stmt(s).kind {
            let method_name = match ir_arena.value(*invoke_expr) {
                ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } => invoke_method_name(reg, invoke),
                _ => None,
            };
            if method_name.as_deref() == Some(crate::base::names::source::SUPER_NAME) {
                super_stmt = Some((s, *invoke_expr));
                break;
            }
        }
    }
    let (super_stmt_id, old_invoke) = match super_stmt {
        Some(x) => x,
        None => return,
    };
    let super_class = match resolve_super_class(reg, cls) {
        Some(c) => c,
        None => return,
    };
    let super_ctor = match super_class.get_method_with_name(reg, CONSTRUCTOR_NAME) {
        Some(m) => m,
        None => return,
    };
    let super_sig = match super_ctor.get_signature(reg) {
        Some(s) => s.clone(),
        None => return,
    };
    let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&super_sig);
    let args = match ir_arena.value(old_invoke) {
        ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } => invoke.args,
        _ => Default::default(),
    };
    let new_invoke = ir_arena.add_value(ValueData::InstanceInvokeExpr {
        base: this_local.into(),
        invoke: Box::new(InvokeExprData {
            signature: None,
            method_name: None,
            method_sig_id,
            temp_method_sig_id,
            args,
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: None,
        }),
    });
    crate::base::ir::operands::adjust_operand_original_positions(ir_arena, super_stmt_id, old_invoke, new_invoke);
    ir_arena.transfer_invoke_position(old_invoke, new_invoke);
    ir_arena.stmt_mut(super_stmt_id).kind = StmtKind::Invoke { invoke_expr: new_invoke };
}

#[doc(alias = "buildDefaultConstructor")]
pub fn build_default_constructor(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, cls: &mut ArkClass) -> bool {
    let mut visited = std::collections::HashSet::new();
    ensure_super_constructors(reg, ir_arena, cfgs, cls, &mut visited);
    build_default_constructor_body(reg, ir_arena, cfgs, cls)
}

pub(crate) fn ensure_super_constructors(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, cls: &ArkClass, visited: &mut std::collections::HashSet<i32>) {
    if visited.contains(&cls.get_class_sig_id()) {
        return;
    }
    visited.insert(cls.get_class_sig_id());
    let mut super_class = resolve_super_class(reg, cls);
    while let Some(sc) = super_class {
        if visited.contains(&sc.get_class_sig_id()) {
            break;
        }
        if sc.get_method_with_name(reg, CONSTRUCTOR_NAME).is_none() && need_default_constructor(reg, &sc, class_is_library(reg, &sc)) {
            let mut sc_mut = sc.clone();
            ensure_super_constructors(reg, ir_arena, cfgs, &sc_mut, visited);
            build_default_constructor_body(reg, ir_arena, cfgs, &mut sc_mut);
            reg.register_class(sc_mut.get_class_sig_id(), sc_mut);
        }
        super_class = resolve_super_class(reg, &sc);
    }
}

fn build_default_constructor_body(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, cls: &mut ArkClass) -> bool {
    let class_sig = cls.get_signature(reg).clone();
    let class_type_id = reg.class_type_id(&class_sig, None);
    let cid = cls.get_class_sig_id();
    let super_ctor = resolve_super_class(reg, cls).and_then(|sc| sc.get_method_with_name(reg, CONSTRUCTOR_NAME));
    let parameters = super_ctor.as_ref().map(|sc| sc.get_parameters(reg)).unwrap_or_default();
    let this_local = ir_arena.add_named_local("this", class_type_id);
    let this_ref = ir_arena.add_value(ValueData::ThisRef { type_id: class_type_id });
    let this_def = ir_arena.add_stmt(StmtKind::Assign { left: this_local, right: this_ref });
    let ret = ir_arena.add_stmt(StmtKind::Return { op: this_local });
    let mut block = BasicBlock::new();
    block.id = 0;
    let mut locals: IndexMap<String, u32> = IndexMap::new();
    // TS's `buildDefaultConstructor` seeds its `Set<Local>` with the `this` local before
    // adding the inherited parameters, so JSON locals keep `this` first.
    locals.insert("this".to_string(), this_local.into());
    let mut parameter_args = Vec::new();
    let mut first_stmt = this_def;
    for (index, p) in parameters.iter().enumerate() {
        let param_ref = ir_arena.add_value(ValueData::ParameterRef {
            index: index as u32,
            param_type_id: p.type_id,
        });
        let param_local = ir_arena.add_named_local(&p.name, p.type_id);
        let assign = ir_arena.add_stmt(StmtKind::Assign { left: param_local, right: param_ref });
        if index == 0 {
            first_stmt = assign;
        }
        block.add_stmt(assign);
        locals.insert(p.name.clone(), param_local.into());
        parameter_args.push(param_local);
    }
    block.add_stmt(this_def);
    if let Some(sc) = &super_ctor {
        if let Some(super_sig) = sc.get_signature(reg).cloned() {
            let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&super_sig);
            let args = ir_arena.intern_invoke_args(&parameter_args);
            let super_invoke = ir_arena.add_value(ValueData::InstanceInvokeExpr {
                base: this_local,
                invoke: Box::new(InvokeExprData {
                    signature: None,
                    method_name: None,
                    method_sig_id,
                    temp_method_sig_id,
                    args,
                    real_generic_type_ids: None,
                    instantiated_type_id: None,
                    spread_flags: None,
                }),
            });
            block.add_stmt(ir_arena.add_stmt(StmtKind::Invoke { invoke_expr: super_invoke }));
        }
    }
    block.add_stmt(ret);
    let mut cfg = Cfg::new();
    cfg.add_block(ir_arena, block);
    cfg.set_starting_stmt(first_stmt);
    let cfg_id = cfgs.len() as u32;
    cfgs.push(cfg);
    let sub = MethodSubSignature::new(CONSTRUCTOR_NAME, parameters, class_type_id, false);
    let sig = MethodSignature::new(cid, sub, None);
    let mut ctor = ArkMethod::new(cid);
    ctor.set_implementation_signature(reg, sig);
    ctor.set_generated(true);
    ctor.set_impl_origin_full_position(FullPosition::DEFAULT);
    let mut body = ArkBody::from_owned_names(ir_arena, locals, cfg_id);
    if let ValueData::Local(local) = ir_arena.value(this_local) {
        body.locals.insert(local.name_id, this_local.get());
    } else {
        body.add_local(&mut ir_arena.strings, "this", this_local.get());
    }
    ctor.set_body(body);
    check_and_update_method(reg, &mut ctor, cls);
    cls.add_method(reg, &ctor);
    true
}

pub fn ensure_default_constructor(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, cls: &mut ArkClass) -> bool {
    let category = cls.get_category();
    if cls.get_method_with_name(reg, CONSTRUCTOR_NAME).is_some() || (category != class_category::CLASS && category != class_category::OBJECT) || cls.is_default_ark_class(reg) || cls.is_declare() {
        return false;
    }
    build_default_constructor(reg, ir_arena, cfgs, cls)
}
