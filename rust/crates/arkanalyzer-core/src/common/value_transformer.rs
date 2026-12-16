#![allow(clippy::too_many_arguments)]

use crate::base::constant::Constant;
use crate::base::ir::{BinopExprData, FieldRefData, InvokeExprData, IrArena, StmtId, StmtKind, ValueData, ValueId};
use crate::base::operators::{compound_assignment_token_to_binary_operator, is_relational_operator, token_to_binary_operator, token_to_unary_operator};
use crate::base::position::FullPosition;
use crate::base::r#type::TypeData;
use crate::common::registry::Registry;
use crate::common::ts_const::CONSTRUCTOR_NAME;
use crate::graph::cfg::Cfg;
use crate::model::ark_class::{ArkClass, class_category};
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::{ClassSignature, FieldSignature, MethodSignature, MethodSubSignature};
use crate::model::builder::ark_class_builder::build_class_expression_to_ark_class;
use crate::model::builder::ark_class_builder::build_init_method;
use crate::model::builder::ark_class_builder::build_object_literal_to_ark_class;
use crate::model::builder::ark_method_builder::ensure_default_constructor;
use crate::model::builder::ark_method_builder::{build_ark_method_signature_from_class, build_callable_method};
use crate::model::builder::ark_signature_builder::ArkSignatureBuilder;
use crate::model::builder::method_builder::full_position_from_node;
use crate::model::builder::ts_node2_type::{TypeBuildContext, ts_node2_type};
use arkanalyzer_parser::ast::{Arena, NodeId};
use arkanalyzer_parser::utilities::get_text;
use indexmap::IndexMap;

pub struct ValueAndStmts {
    pub value: ValueId,
    pub positions: Vec<FullPosition>,
    pub stmts: Vec<StmtId>,
}

impl ValueAndStmts {
    pub fn new(value: ValueId, positions: Vec<FullPosition>) -> Self {
        Self { value, positions, stmts: Vec::new() }
    }
}

pub struct CallArgs {
    pub arg_values: Vec<ValueId>,
    pub arg_positions: Vec<FullPosition>,
    pub spread_flags: Option<Vec<bool>>,
    pub real_generic_type_ids: Option<Vec<u32>>,
}

pub fn is_compound_assignment_operator(token: u16) -> bool {
    matches!(token, 64..=78)
}

fn is_empty_string_const(arena: &IrArena, v: ValueId) -> bool {
    match arena.value(v) {
        ValueData::Constant(c) => c.get_value().is_empty(),
        _ => false,
    }
}

pub fn more_than_one_address(value: &ValueData) -> bool {
    matches!(
        value,
        ValueData::ConditionExpr { .. }
            | ValueData::NormalBinopExpr { .. }
            | ValueData::InstanceInvokeExpr { .. }
            | ValueData::StaticInvokeExpr { .. }
            | ValueData::PtrInvokeExpr { .. }
            | ValueData::InstanceFieldRef { .. }
            | ValueData::StaticFieldRef { .. }
            | ValueData::ArrayRef { .. }
            | ValueData::CastExpr { .. }
            | ValueData::UnopExpr { .. }
    )
}

pub fn literal_node_to_value(reg: &mut Registry, arena: &Arena, node: NodeId, text: &[u16]) -> Option<Constant> {
    let n = arena.get(node);
    let constant = match n.kind {
        8 => Constant::number(&get_text(arena, node, text), reg.number_type_id()),
        9 => {
            let raw = n.str_field("text").unwrap_or("");
            let stripped = raw.strip_suffix('n').unwrap_or(raw);
            Constant::big_int(stripped, reg.type_canonicalizer.get_or_create_id(&TypeData::BigInt, false))
        }
        10 => Constant::string(n.str_field("text").unwrap_or(""), reg.string_type_id()),
        13 => Constant::new(n.str_field("text").unwrap_or(""), reg.builtin_class_type_id(crate::common::type_inference::BUILTIN_REGEXP)),
        14 => Constant::string(n.str_field("text").unwrap_or(""), reg.string_type_id()),
        105 | 106 => Constant::new("null", reg.type_canonicalizer.get_or_create_id(&TypeData::Null, false)),
        157 => Constant::new("undefined", reg.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false)),
        111 | 112 => Constant::boolean(true, reg.boolean_type_id()),
        96 | 97 => Constant::boolean(false, reg.boolean_type_id()),
        _ => return None,
    };
    Some(constant)
}

pub struct ValueTransformer {
    pub locals: IndexMap<String, ValueId>,
    pub this_local: ValueId,
    pub temp_local_no: u32,
    pub globals: Option<IndexMap<String, ValueId>>,
    pub line_starts: std::rc::Rc<Vec<u32>>,
    pub conditional_operator_no: u32,
    pub declaring_class: Option<ArkClass>,
    pub declaring_method_name: Option<String>,
    pub nested_function_names: std::collections::HashSet<String>,
    pub declaring_method_sig_id: Option<u32>,
    pub alias_map: IndexMap<String, u32>,
    pub pending_nested: Vec<(ArkMethod, Cfg)>,
    pub pending_nested_classes: Vec<(ArkClass, Vec<Cfg>)>,
    pub in_builder_method: bool,
    pub defer_callable_bodies: bool,
    pub deferred_bodies: Vec<(NodeId, ArkMethod, u32)>,
    pub builder_context_flag: bool,
    pub builder_arg_index: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct EnumFieldInfo {
    pub last_field_name: String,
    pub cur_value: f64,
    pub is_cur_value_valid: bool,
}

impl Default for EnumFieldInfo {
    fn default() -> Self {
        Self {
            last_field_name: String::new(),
            cur_value: 0.0,
            is_cur_value_valid: true,
        }
    }
}

fn format_enum_number(v: f64) -> String {
    if v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{}", v) }
}

impl ValueTransformer {
    pub fn new(arena: &mut IrArena, this_type_id: u32) -> Self {
        let this_local = arena.add_value(ValueData::Local(crate::base::ir::LocalData {
            name: "this".to_string(),
            type_id: this_type_id,
            original_value: None,
            declaring_stmt: None,
            used_stmts: Vec::new(),
            const_flag: false,
        }));
        let mut locals = IndexMap::new();
        locals.insert("this".to_string(), this_local);
        Self {
            locals,
            this_local,
            temp_local_no: 0,
            globals: None,
            line_starts: std::rc::Rc::new(Vec::new()),
            conditional_operator_no: 0,
            declaring_class: None,
            declaring_method_name: None,
            nested_function_names: std::collections::HashSet::new(),
            declaring_method_sig_id: None,
            alias_map: IndexMap::new(),
            pending_nested: Vec::new(),
            pending_nested_classes: Vec::new(),
            in_builder_method: false,
            defer_callable_bodies: false,
            deferred_bodies: Vec::new(),
            builder_context_flag: false,
            builder_arg_index: None,
        }
    }

    pub fn set_model_context(&mut self, declaring_class: ArkClass, declaring_method_name: Option<String>) {
        self.declaring_class = Some(declaring_class);
        self.declaring_method_name = declaring_method_name;
    }

    pub(crate) fn restore_model_context(&mut self, arena: &IrArena, reg: &mut Registry) {
        if self.declaring_class.is_some() && self.declaring_method_name.is_some() {
            return;
        }
        if let Some(sig_id) = self.declaring_method_sig_id {
            if let Some(sig) = reg.method_sig_canonicalizer.get(sig_id as usize) {
                if self.declaring_method_name.is_none() {
                    self.declaring_method_name = Some(sig.method_sub_signature.method_name.clone());
                }
                if self.declaring_class.is_none() {
                    self.declaring_class = declaring_class_from_method_signature(reg, &sig);
                }
            }
        }
        if self.declaring_class.is_none() {
            self.declaring_class = declaring_class_from_this(arena, reg, self.this_local);
        }
        if self.declaring_class.is_none() {
            self.declaring_class = Some(unknown_declaring_class(reg));
        }
    }

    pub fn drain_pending_nested(&mut self) -> Vec<(ArkMethod, Cfg)> {
        std::mem::take(&mut self.pending_nested)
    }

    pub fn drain_pending_nested_classes(&mut self) -> Vec<(ArkClass, Vec<Cfg>)> {
        std::mem::take(&mut self.pending_nested_classes)
    }

    pub fn drain_deferred_bodies(&mut self) -> Vec<(NodeId, ArkMethod, u32)> {
        std::mem::take(&mut self.deferred_bodies)
    }

    pub fn callable_node_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        self.restore_model_context(arena, reg);
        let mut cls = match self.declaring_class.take() {
            Some(c) => c,
            None => unknown_declaring_class(reg),
        };
        let this_type_id = match arena.value(self.this_local) {
            ValueData::Local(l) => l.type_id,
            _ => 0,
        };
        let outer_method_sig_id = if self.declaring_method_name.as_deref() == Some(crate::common::consts::DEFAULT_ARK_METHOD_NAME) {
            None
        } else {
            self.declaring_method_sig_id
        };
        if self.defer_callable_bodies {
            let mut mtd = build_ark_method_signature_from_class(reg, ast, node, text, &mut cls, self.declaring_method_name.as_deref());
            mtd.outer_method_sig_id = outer_method_sig_id;
            self.declaring_class = Some(cls);
            let name = mtd.get_name(reg);
            let func_type_id = mtd.get_signature(reg).cloned().map(|s| reg.function_type_id(&s, None)).unwrap_or_else(|| reg.unknown_type_id());
            let callable_value = self.add_new_local(arena, &name, func_type_id);
            let position = self.node_position(ast, node, text);
            self.deferred_bodies.push((node, mtd, this_type_id));
            return ValueAndStmts::new(callable_value, vec![position]);
        }
        let (method, body_cfg, _globals, nested, nested_classes) = build_callable_method(
            reg,
            arena,
            ast,
            node,
            text,
            &mut cls,
            this_type_id,
            self.declaring_method_name.as_deref(),
            outer_method_sig_id,
            self.builder_context_flag,
        );
        self.declaring_class = Some(cls);
        let name = method.get_name(reg);
        let sig = method.get_signature(reg).cloned();
        let func_type_id = match sig {
            Some(s) => reg.function_type_id(&s, None),
            None => reg.unknown_type_id(),
        };
        let callable_value = self.add_new_local(arena, &name, func_type_id);
        let position = self.node_position(ast, node, text);
        let body_cfg = body_cfg.unwrap_or_else(Cfg::new);
        if self.declaring_method_name.as_deref() == Some(crate::common::consts::DEFAULT_ARK_METHOD_NAME) {
            self.pending_nested.push((method, body_cfg));
            self.pending_nested.extend(nested);
        } else {
            self.pending_nested.extend(nested);
            self.pending_nested.push((method, body_cfg));
        }
        self.pending_nested_classes.extend(nested_classes);
        ValueAndStmts::new(callable_value, vec![position])
    }

    pub fn object_literal_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let file_id = self.declaring_class.as_ref().map(|c| c.get_declaring_file_id()).unwrap_or(0);
        let this_type_id = match arena.value(self.this_local) {
            ValueData::Local(l) => l.type_id,
            _ => 0,
        };
        let ns_id = self.declaring_class.as_ref().and_then(|c| c.get_declaring_namespace_sig_id());
        let mut anon = ArkClass::new(file_id, ns_id);
        let mut local_cfgs: Vec<Cfg> = Vec::new();
        let decl_class_name = self.declaring_class.as_ref().map(|c| c.get_name(reg));
        build_object_literal_to_ark_class(
            reg,
            arena,
            &mut local_cfgs,
            ast,
            node,
            text,
            &mut anon,
            this_type_id,
            decl_class_name.as_deref(),
            self.declaring_method_name.as_deref(),
        );
        let anon_sig = anon.get_signature(reg).clone();
        let anon_type_id = reg.class_type_id(&anon_sig, None);
        if let Some(init_sig_id) = anon.instance_init_method_sig_id {
            let anon_vt = ValueTransformer::new(arena, this_type_id);
            build_init_method(reg, arena, &mut local_cfgs, init_sig_id, Vec::new(), anon_vt.locals, anon_vt.this_local, anon_type_id);
        }
        ensure_default_constructor(reg, arena, &mut local_cfgs, &mut anon);
        let new_expr = arena.add_value(ValueData::NewExpr { class_type_id: anon_type_id });
        let mut stmts = Vec::new();
        let position = self.node_position(ast, node, text);
        let (new_local, new_positions) = self.generate_assign_stmt_for_value_into(arena, new_expr, &[position], &mut stmts);
        let ctor_sig = anon.get_method_with_name(reg, CONSTRUCTOR_NAME).and_then(|m| m.get_signature(reg).cloned());
        let ctor_sig = ctor_sig.unwrap_or_else(|| MethodSignature::new(0, MethodSubSignature::new(CONSTRUCTOR_NAME, Vec::new(), reg.unknown_type_id(), false), None));
        let (ctor_sig_id, ctor_temp_id) = reg.route_method_signature(&ctor_sig);
        let invoke = InvokeExprData {
            signature: Some(ctor_sig.clone()),
            method_name: Some("constructor".to_string()),
            method_sig_id: ctor_sig_id,
            temp_method_sig_id: ctor_temp_id,
            args: Vec::new(),
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: None,
        };
        let ctor_invoke = arena.add_value(ValueData::InstanceInvokeExpr { base: new_local, invoke });
        stmts.push(arena.add_stmt(StmtKind::Assign { left: new_local, right: ctor_invoke }));
        let properties = ast.get(node).nodes_field("properties");
        let nested_class_insert_idx = self.pending_nested_classes.len();
        for &prop in &properties {
            self.process_object_literal_property_init(reg, arena, ast, prop, text, &mut anon, new_local, &mut stmts);
        }
        self.pending_nested_classes.insert(nested_class_insert_idx, (anon, local_cfgs));
        ValueAndStmts {
            value: new_local,
            positions: new_positions,
            stmts,
        }
    }

    pub fn class_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let file_id = self.declaring_class.as_ref().map(|c| c.get_declaring_file_id()).unwrap_or(0);
        let this_type_id = match arena.value(self.this_local) {
            ValueData::Local(l) => l.type_id,
            _ => 0,
        };
        let ns_id = self.declaring_class.as_ref().and_then(|c| c.get_declaring_namespace_sig_id());
        let mut anon = ArkClass::new(file_id, ns_id);
        let mut local_cfgs: Vec<Cfg> = Vec::new();
        let decl_class_name = self.declaring_class.as_ref().map(|c| c.get_name(reg));
        build_class_expression_to_ark_class(
            reg,
            arena,
            &mut local_cfgs,
            ast,
            node,
            text,
            &mut anon,
            this_type_id,
            decl_class_name.as_deref(),
            self.declaring_method_name.as_deref(),
        );
        let anon_sig = anon.get_signature(reg).clone();
        let anon_type_id = reg.class_type_id(&anon_sig, None);
        ensure_default_constructor(reg, arena, &mut local_cfgs, &mut anon);
        let value = self.add_new_local(arena, &anon_sig.class_name, anon_type_id);
        self.pending_nested_classes.push((anon, local_cfgs));
        ValueAndStmts {
            value,
            positions: vec![self.node_position(ast, node, text)],
            stmts: Vec::new(),
        }
    }

    pub fn tagged_template_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let Some(tag_node) = n.node_field("tag") else {
            return ValueAndStmts::new(self.undefined_const(arena, reg), vec![FullPosition::DEFAULT]);
        };
        let Some(template) = n.node_field("template") else {
            return ValueAndStmts::new(self.undefined_const(arena, reg), vec![FullPosition::DEFAULT]);
        };
        let tag = self.ts_node_to_value_and_stmts(arena, reg, ast, tag_node, text);
        let mut stmts = tag.stmts;
        let tag_name = match arena.value(tag.value) {
            ValueData::Local(local) => local.name.clone(),
            ValueData::GlobalRef { name, .. } => name.clone(),
            _ => String::new(),
        };
        let mut cooked: Vec<String> = Vec::new();
        if let Some(head) = ast.get(template).node_field("head") {
            cooked.push(cook_template_literal(&arkanalyzer_parser::utilities::get_text(ast, head, text), true, false));
        }
        let mut expressions = Vec::new();
        for span in ast.get(template).nodes_field("templateSpans") {
            if let Some(expression) = ast.get(span).node_field("expression") {
                let expression_value = self.ts_node_to_single_address_value_and_stmts(arena, reg, ast, expression, text);
                stmts.extend(expression_value.stmts);
                expressions.push(expression_value.value);
            }
            if let Some(literal) = ast.get(span).node_field("literal") {
                let kind = ast.get(literal).kind;
                let raw = arkanalyzer_parser::utilities::get_text(ast, literal, text);
                cooked.push(cook_template_literal(&raw, false, kind == 17));
            }
        }
        let string_type = reg.string_type_id();
        let string_values: Vec<ValueId> = cooked.iter().map(|value| arena.add_value(ValueData::Constant(Constant::string(value, string_type)))).collect();
        let string_count = string_values.len();
        let string_size = arena.add_value(ValueData::Constant(Constant::number(&string_count.to_string(), reg.number_type_id())));
        let position = self.node_position(ast, node, text);
        let strings = self.generate_array_expr_and_stmts(arena, reg, string_type, string_size, string_count, &string_values, &[], stmts, position, true);
        let mut stmts = strings.stmts;
        let any_type = reg.any_type_id();
        let expression_count = expressions.len();
        let expression_size = arena.add_value(ValueData::Constant(Constant::number(&expression_count.to_string(), reg.number_type_id())));
        let expression_array = self.generate_array_expr_and_stmts(arena, reg, any_type, expression_size, expression_count, &expressions, &[], stmts, position, true);
        stmts = expression_array.stmts;
        let any_array = reg.array_type_id(any_type, 1, None);
        let parameters = vec![
            crate::model::ark_signature::MethodParameter {
                name: String::new(),
                type_id: any_type,
                optional: false,
                rest_flag: false,
                obj_elements: Vec::new(),
                array_elements: Vec::new(),
            },
            crate::model::ark_signature::MethodParameter {
                name: String::new(),
                type_id: any_array,
                optional: false,
                rest_flag: false,
                obj_elements: Vec::new(),
                array_elements: Vec::new(),
            },
        ];
        let mut signature = ArkSignatureBuilder::build_method_signature_from_method_name(&tag_name, false);
        signature.method_sub_signature = crate::model::ark_signature::MethodSubSignature::new(&tag_name, parameters, any_type, false);
        let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&signature);
        let invoke = InvokeExprData {
            signature: Some(signature),
            method_name: Some(tag_name),
            method_sig_id,
            temp_method_sig_id,
            args: vec![strings.value, expression_array.value],
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: None,
        };
        let invoke_value = arena.add_value(ValueData::StaticInvokeExpr { invoke });
        ValueAndStmts {
            value: invoke_value,
            positions: vec![position],
            stmts,
        }
    }

    pub fn template_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let kind = ast.get(node).kind;
        let mut stmts = Vec::new();
        let mut string_text_values: Vec<ValueId> = Vec::new();
        let mut placeholder_values: Vec<ValueId> = Vec::new();
        if kind == 14 {
            let s = get_text(ast, node, text);
            let v = arena.add_value(ValueData::Constant(Constant::string(&s, reg.string_type_id())));
            string_text_values.push(v);
        } else {
            let head = ast.get(node).node_field("head").unwrap();
            let head_raw = ast.get(head).str_field("rawText").unwrap_or("").to_string();
            let hv = arena.add_value(ValueData::Constant(Constant::string(&head_raw, reg.string_type_id())));
            string_text_values.push(hv);
            let spans = ast.get(node).nodes_field("templateSpans");
            for span in spans {
                let expr = ast.get(span).node_field("expression").unwrap();
                let expr_result = self.ts_node_to_value_and_stmts(arena, reg, ast, expr, text);
                stmts.extend(expr_result.stmts);
                let mut expr_value = expr_result.value;
                if more_than_one_address(arena.value(expr_value)) {
                    let (v, _) = self.generate_assign_stmt_for_value_into(arena, expr_value, &expr_result.positions, &mut stmts);
                    expr_value = v;
                }
                placeholder_values.push(expr_value);
                let literal = ast.get(span).node_field("literal").unwrap();
                let lit_raw = ast.get(literal).str_field("rawText").unwrap_or("").to_string();
                let lv = arena.add_value(ValueData::Constant(Constant::string(&lit_raw, reg.string_type_id())));
                string_text_values.push(lv);
            }
        }
        let object_sig = crate::common::type_inference::builtin_class_signature(crate::common::type_inference::BUILTIN_OBJECT);
        let (obj_sig_id, obj_temp_id) = reg.route_class_signature(&object_sig);
        let to_string_sub = MethodSubSignature::new("toString", Vec::new(), reg.string_type_id(), false);
        let to_string_sig = MethodSignature::new(obj_sig_id, to_string_sub, obj_temp_id);
        let (ts_sig_id, ts_temp_id) = reg.route_method_signature(&to_string_sig);
        let mut placeholder_string_locals: Vec<ValueId> = Vec::new();
        for &pv in &placeholder_values {
            let mut placeholder = pv;
            if !matches!(arena.value(placeholder), ValueData::Local(_)) {
                let (v, _) = self.generate_assign_stmt_for_value_into(arena, placeholder, &[FullPosition::DEFAULT], &mut stmts);
                placeholder = v;
            }
            let invoke = InvokeExprData {
                signature: Some(to_string_sig.clone()),
                method_name: None,
                method_sig_id: ts_sig_id,
                temp_method_sig_id: ts_temp_id,
                args: Vec::new(),
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            };
            let to_string_expr = arena.add_value(ValueData::InstanceInvokeExpr { base: placeholder, invoke });
            let (ps_local, _) = self.generate_assign_stmt_for_value_into(arena, to_string_expr, &[FullPosition::DEFAULT], &mut stmts);
            if let ValueData::Local(l) = arena.value_mut(ps_local) {
                l.type_id = reg.string_type_id();
            }
            placeholder_string_locals.push(ps_local);
        }
        let mut template_parts: Vec<ValueId> = Vec::new();
        for i in 0..placeholder_string_locals.len() {
            if !is_empty_string_const(arena, string_text_values[i]) {
                template_parts.push(string_text_values[i]);
            }
            template_parts.push(placeholder_string_locals[i]);
        }
        let last = string_text_values[string_text_values.len() - 1];
        if !is_empty_string_const(arena, last) {
            template_parts.push(last);
        }
        if template_parts.is_empty() {
            let v = arena.add_value(ValueData::Constant(Constant::string("", reg.string_type_id())));
            return ValueAndStmts {
                value: v,
                positions: vec![FullPosition::DEFAULT],
                stmts,
            };
        }
        let mut curr = template_parts[0];
        for &part in &template_parts[1..] {
            let binop = BinopExprData {
                op1: curr,
                op2: part,
                operator: crate::base::operators::normal_binary_operator::ADDITION.to_string(),
                type_id: reg.string_type_id(),
            };
            let binop_expr = arena.add_value(ValueData::NormalBinopExpr { binop });
            let (combination, _) = self.generate_assign_stmt_for_value_into(arena, binop_expr, &[FullPosition::DEFAULT], &mut stmts);
            curr = combination;
        }
        ValueAndStmts {
            value: curr,
            positions: vec![FullPosition::DEFAULT],
            stmts,
        }
    }

    fn process_object_literal_property_init(
        &mut self,
        reg: &mut Registry,
        arena: &mut IrArena,
        ast: &Arena,
        prop: NodeId,
        text: &[u16],
        anon: &mut ArkClass,
        object_local: ValueId,
        stmts: &mut Vec<StmtId>,
    ) {
        let kind = ast.get(prop).kind;
        let (field_name, value_node) = if kind == 305 {
            let name_node = match ast.get(prop).node_field("name") {
                Some(n) => n,
                None => return,
            };
            let name_kind = ast.get(name_node).kind;
            let fname = if name_kind == 79 {
                ast.get(name_node).str_field("escapedText").unwrap_or("").to_string()
            } else if name_kind == 10 {
                ast.get(name_node).str_field("text").unwrap_or("").to_string()
            } else if name_kind == 8 {
                get_text(ast, name_node, text)
            } else {
                return;
            };
            match ast.get(prop).node_field("initializer") {
                Some(v) => (fname, v),
                None => return,
            }
        } else if kind == 306 {
            let name_node = match ast.get(prop).node_field("name") {
                Some(n) => n,
                None => return,
            };
            let fname = ast.get(name_node).str_field("escapedText").unwrap_or("").to_string();
            (fname, name_node)
        } else {
            return;
        };
        let field = match anon.get_field_with_name(reg, &field_name) {
            Some(f) => f,
            None => return,
        };
        let field_sig = field.get_signature(reg).clone();
        let init_result = self.ts_node_to_value_and_stmts(arena, reg, ast, value_node, text);
        stmts.extend(init_result.stmts);
        let mut init_value = init_result.value;
        let init_type = value_type_id_with_reg(arena, reg, init_value);
        if more_than_one_address(arena.value(init_value)) {
            let (v, _) = self.generate_assign_stmt_for_value_into(arena, init_value, &init_result.positions, stmts);
            init_value = v;
        }
        let (field_sig_id, temp_field_sig_id) = reg.route_field_signature(&field_sig);
        if field.get_type_id(reg) == reg.unknown_type_id() && init_type != reg.unknown_type_id() {
            if field_sig_id >= 0 {
                if let Some(fsig) = reg.field_sig_canonicalizer.get_mut(field_sig_id as usize) {
                    fsig.type_id = init_type;
                }
            } else if let Some(temp_id) = temp_field_sig_id {
                if let Some(fsig) = reg.temp_field_sig_canonicalizer.get_mut(temp_id as usize) {
                    fsig.type_id = init_type;
                }
            }
        }
        let field_ref_data = FieldRefData {
            field_sig_id,
            temp_field_sig_id,
            real_generic_type_ids: None,
            instantiated_type_id: None,
        };
        let field_ref = arena.add_value(ValueData::InstanceFieldRef {
            base: object_local,
            field: field_ref_data,
            dynamic: false,
        });
        stmts.push(arena.add_stmt(StmtKind::Assign { left: field_ref, right: init_value }));
    }

    pub fn field_initializer_to_stmts(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        ast: &Arena,
        field_sig: &FieldSignature,
        init_node: NodeId,
        text: &[u16],
        stmts: &mut Vec<StmtId>,
        field_origin_position: Option<FullPosition>,
    ) {
        let start_len = stmts.len();
        let init_result = self.ts_node_to_value_and_stmts(arena, reg, ast, init_node, text);
        stmts.extend(init_result.stmts);
        let mut init_value = init_result.value;
        if more_than_one_address(arena.value(init_value)) {
            let (v, _) = self.generate_assign_stmt_for_value_into(arena, init_value, &init_result.positions, stmts);
            init_value = v;
        }
        let (field_sig_id, temp_field_sig_id) = reg.route_field_signature(field_sig);
        let init_type_id = value_type_id(arena, init_value);
        let new_type_id = if field_sig.type_id == reg.unknown_type_id() {
            init_type_id
        } else {
            unify_declared_type_with_initializer(reg, field_sig.type_id, init_type_id)
        };
        if new_type_id != field_sig.type_id && field_sig_id > 0 {
            if let Some(fs) = reg.field_sig_canonicalizer.get_mut(field_sig_id as usize) {
                fs.type_id = new_type_id;
            }
        }
        let field_ref_data = FieldRefData {
            field_sig_id,
            temp_field_sig_id,
            real_generic_type_ids: None,
            instantiated_type_id: None,
        };
        let is_static = field_sig.static_flag || (field_sig_id >= 0 && reg.field_sig_canonicalizer.get_model(field_sig_id as usize).map(|field| field.is_static()).unwrap_or(false));
        let field_ref = if is_static {
            arena.add_value(ValueData::StaticFieldRef { field: field_ref_data })
        } else {
            arena.add_value(ValueData::InstanceFieldRef {
                base: self.this_local,
                field: field_ref_data,
                dynamic: false,
            })
        };
        stmts.push(arena.add_stmt(StmtKind::Assign { left: field_ref, right: init_value }));
        for &s in &stmts[start_len..] {
            if arena.stmt(s).common.origin_full_position.is_none() {
                arena.stmt_mut(s).common.origin_full_position = field_origin_position;
            }
        }
    }

    pub fn enum_member_to_stmts(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        ast: &Arena,
        field_sig: &FieldSignature,
        field_name: &str,
        init_node: Option<NodeId>,
        text: &[u16],
        stmts: &mut Vec<StmtId>,
        field_origin_position: Option<FullPosition>,
        enum_info: &mut EnumFieldInfo,
    ) {
        let start_len = stmts.len();
        let init_value = if let Some(init_node) = init_node {
            let init_result = self.ts_node_to_value_and_stmts(arena, reg, ast, init_node, text);
            stmts.extend(init_result.stmts);
            let mut v = init_result.value;
            if more_than_one_address(arena.value(v)) {
                let (nv, _) = self.generate_assign_stmt_for_value_into(arena, v, &init_result.positions, stmts);
                v = nv;
            }
            let number_value = match arena.value(v) {
                ValueData::Constant(c) if c.get_type_id() == reg.number_type_id() => Some(c.get_value().to_string()),
                _ => None,
            };
            if let Some(nv) = number_value {
                enum_info.cur_value = nv.parse::<f64>().unwrap_or(0.0) + 1.0;
                enum_info.is_cur_value_valid = true;
            } else {
                enum_info.last_field_name = field_name.to_string();
                enum_info.is_cur_value_valid = false;
            }
            v
        } else if enum_info.is_cur_value_valid {
            let v = arena.add_value(ValueData::Constant(Constant::number(&format_enum_number(enum_info.cur_value), reg.number_type_id())));
            enum_info.cur_value += 1.0;
            v
        } else {
            let last_local = self.add_new_local(arena, &enum_info.last_field_name, reg.unknown_type_id());
            let one = arena.add_value(ValueData::Constant(Constant::number("1", reg.number_type_id())));
            let binop = BinopExprData {
                op1: last_local,
                op2: one,
                operator: crate::base::operators::normal_binary_operator::ADDITION.to_string(),
                type_id: reg.unknown_type_id(),
            };
            let v = arena.add_value(ValueData::NormalBinopExpr { binop });
            enum_info.last_field_name = field_name.to_string();
            v
        };
        let mut field_sig = field_sig.clone();
        let init_type_id = value_type_id_with_reg(arena, reg, init_value);
        if init_type_id == reg.number_type_id() || init_type_id == reg.string_type_id() {
            field_sig.type_id = init_type_id;
        }
        let (field_sig_id, temp_field_sig_id) = reg.route_field_signature(&field_sig);
        let field_ref = arena.add_value(ValueData::InstanceFieldRef {
            base: self.this_local,
            field: FieldRefData {
                field_sig_id,
                temp_field_sig_id,
                real_generic_type_ids: None,
                instantiated_type_id: Some(init_type_id),
            },
            dynamic: false,
        });
        stmts.push(arena.add_stmt(StmtKind::Assign { left: field_ref, right: init_value }));
        for &s in &stmts[start_len..] {
            if arena.stmt(s).common.origin_full_position.is_none() {
                arena.stmt_mut(s).common.origin_full_position = field_origin_position;
            }
        }
    }

    pub fn set_line_starts(&mut self, line_starts: std::rc::Rc<Vec<u32>>) {
        self.line_starts = line_starts;
    }

    fn node_position(&self, ast: &Arena, node: NodeId, text: &[u16]) -> FullPosition {
        if self.line_starts.is_empty() {
            FullPosition::DEFAULT
        } else {
            full_position_from_node(ast, node, text, &self.line_starts)
        }
    }

    pub fn add_new_local(&mut self, arena: &mut IrArena, name: &str, type_id: u32) -> ValueId {
        let local = arena.add_value(ValueData::Local(crate::base::ir::LocalData {
            name: name.to_string(),
            type_id,
            original_value: None,
            declaring_stmt: None,
            used_stmts: Vec::new(),
            const_flag: false,
        }));
        self.locals.insert(name.to_string(), local);
        local
    }

    pub fn get_or_create_local(&mut self, arena: &mut IrArena, reg: &mut crate::common::registry::Registry, name: &str, type_id: u32) -> ValueId {
        if let Some(&local) = self.locals.get(name) {
            return local;
        }
        let type_id = self
            .declaring_class
            .as_ref()
            .and_then(|class| reg.file_scope_types.get(&class.declaring_file_id))
            .and_then(|types| types.get(name).copied())
            .unwrap_or(type_id);
        let local = self.add_new_local(arena, name, type_id);
        self.globals.get_or_insert_with(IndexMap::new).insert(name.to_string(), local);
        local
    }

    pub fn generate_temp_local(&mut self, arena: &mut IrArena, type_id: u32) -> ValueId {
        let name = format!("%{}", self.temp_local_no);
        self.temp_local_no += 1;
        let local = arena.add_value(ValueData::Local(crate::base::ir::LocalData {
            name: name.clone(),
            type_id,
            original_value: None,
            declaring_stmt: None,
            used_stmts: Vec::new(),
            const_flag: false,
        }));
        self.locals.insert(name, local);
        local
    }

    pub fn generate_assign_stmt_for_value_into(&mut self, arena: &mut IrArena, value: ValueId, positions: &[FullPosition], stmts: &mut Vec<StmtId>) -> (ValueId, Vec<FullPosition>) {
        let type_id = value_type_id(arena, value);
        let left_op = self.generate_temp_local(arena, type_id);
        if positions.is_empty() {
            return (left_op, Vec::new());
        }
        let left_op_position = positions[0];
        stmts.push(arena.add_stmt(StmtKind::Assign { left: left_op, right: value }));
        (left_op, vec![left_op_position])
    }

    pub fn handle_expression_value_with_temp_var_if_needed(&mut self, arena: &mut IrArena, value: ValueId, positions: Vec<FullPosition>, stmts: &mut Vec<StmtId>) -> (ValueId, Vec<FullPosition>) {
        if more_than_one_address(arena.value(value)) {
            return self.generate_assign_stmt_for_value_into(arena, value, &positions, stmts);
        }
        (value, positions)
    }

    pub fn literal_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Option<ValueAndStmts> {
        let constant = literal_node_to_value(reg, ast, node, text)?;
        let value = arena.add_value(ValueData::Constant(constant));
        Some(ValueAndStmts::new(value, vec![self.node_position(ast, node, text)]))
    }

    pub fn this_expression_to_value_and_stmts(&self, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        ValueAndStmts::new(self.this_local, vec![self.node_position(ast, node, text)])
    }

    pub fn identifier_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], variable_def_flag: bool) -> ValueAndStmts {
        let name = ast.get(node).str_field("escapedText").unwrap_or("");
        let value = if name == "undefined" {
            arena.add_value(ValueData::Constant(Constant::new("undefined", reg.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false))))
        } else if variable_def_flag {
            match self.locals.get(name) {
                Some(&local) => local,
                None => self.add_new_local(arena, name, reg.unknown_type_id()),
            }
        } else {
            self.get_or_create_local(arena, reg, name, reg.unknown_type_id())
        };
        ValueAndStmts::new(value, vec![self.node_position(ast, node, text)])
    }

    fn resolve_class_through_exports(
        &self,
        reg: &Registry,
        file: &crate::model::ark_file::ArkFile,
        name: &str,
        visited: &mut std::collections::HashSet<i32>,
    ) -> Option<crate::model::ark_class::ArkClass> {
        if !visited.insert(file.get_file_sig_id()) {
            return None;
        }
        if let Some(c) = crate::model::builder::ark_method_builder::find_class_in_file(reg, file, name) {
            return Some(c);
        }
        for info in file.get_export_infos() {
            if info.get_export_clause_name() == name {
                if let Some(crate::model::ark_export::ExportRef::Class(cid)) = info.ark_export.as_ref() {
                    if let Some(c) = reg.class_sig_canonicalizer.get_model(*cid as usize) {
                        return Some(c.clone());
                    }
                }
                if let Some(from) = info.get_from() {
                    if let Some(target) = crate::model::builder::ark_method_builder::resolve_import_file(reg, file, from) {
                        if let Some(c) = self.resolve_class_through_exports(reg, &target, &info.get_origin_name(), visited) {
                            return Some(c);
                        }
                    }
                }
            }
        }
        for info in file.get_import_infos() {
            if info.get_import_clause_name() == name {
                if let Some(from) = info.get_from() {
                    if let Some(target) = crate::model::builder::ark_method_builder::resolve_import_file(reg, file, from) {
                        let target_cls = if info.is_default() {
                            crate::model::builder::ark_method_builder::find_default_export_class(reg, &target)
                        } else {
                            self.resolve_class_through_exports(reg, &target, &info.get_origin_name(), visited)
                        };
                        if target_cls.is_some() {
                            return target_cls;
                        }
                    }
                }
            }
        }
        None
    }

    fn resolve_exported_namespace(&self, reg: &Registry, target: &crate::model::ark_file::ArkFile, name: &str) -> Option<crate::model::ark_namespace::ArkNamespace> {
        for namespace in target.get_namespaces(reg) {
            if namespace.get_name(reg) == name {
                return Some(namespace);
            }
        }
        for info in target.get_export_infos() {
            if info.get_export_clause_name() != name {
                continue;
            }
            if let Some(crate::model::ark_export::ExportRef::Namespace(nid)) = info.ark_export.as_ref() {
                if let Some(namespace) = reg.namespace_sig_canonicalizer.get_model(*nid as usize) {
                    return Some(namespace.clone());
                }
            }
            if let Some(from) = info.get_from() {
                if let Some(next) = crate::model::builder::ark_method_builder::resolve_import_file(reg, target, from) {
                    if let Some(namespace) = self.resolve_exported_namespace(reg, &next, &info.get_origin_name()) {
                        return Some(namespace);
                    }
                }
            }
        }
        for import in target.get_import_infos() {
            if import.get_import_clause_name() != name {
                continue;
            }
            let Some(from) = import.get_from() else {
                continue;
            };
            let Some(next) = crate::model::builder::ark_method_builder::resolve_import_file(reg, target, from) else {
                continue;
            };
            for namespace in next.get_namespaces(reg) {
                if namespace.get_name(reg) == import.get_origin_name() {
                    return Some(namespace);
                }
            }
            for export in next.get_export_infos() {
                if !export.is_default() {
                    continue;
                }
                for namespace in next.get_namespaces(reg) {
                    if namespace.get_name(reg) == export.get_origin_name() {
                        return Some(namespace);
                    }
                }
            }
        }
        None
    }

    fn resolve_namespace_member_default_class(&self, reg: &Registry, namespace_alias: &str) -> Option<crate::model::ark_class::ArkClass> {
        let cls = self.declaring_class.as_ref()?;
        let (declaring_path, matched) = {
            let file = reg.file_sig_canonicalizer.get_model(cls.get_declaring_file_id().max(0) as usize)?;
            let matched: Vec<(String, u32, String)> = file
                .import_infos
                .values()
                .filter(|info| info.get_import_clause_name() == namespace_alias)
                .filter_map(|info| Some((info.get_from()?.to_string(), info.get_import_type_tag(), info.get_origin_name())))
                .collect();
            (file.get_absolute_file_path().to_string(), matched)
        };
        for (from, tag, origin) in matched {
            let Some(target_id) = crate::model::builder::ark_method_builder::resolve_import_file_id(reg, &declaring_path, &from) else {
                continue;
            };
            let Some(target) = reg.file_sig_canonicalizer.get_model(target_id) else {
                continue;
            };
            if tag == crate::model::ark_import::import_type::NAMESPACE_IMPORT {
                return target.get_default_class(reg);
            }
            if let Some(namespace) = self.resolve_exported_namespace(reg, target, &origin) {
                return namespace.get_default_class(reg);
            }
        }
        None
    }

    fn resolve_imported_namespace(&self, reg: &Registry, namespace_alias: &str) -> Option<crate::model::ark_namespace::ArkNamespace> {
        let cls = self.declaring_class.as_ref()?;
        let (declaring_path, matched) = {
            let file = reg.file_sig_canonicalizer.get_model(cls.get_declaring_file_id().max(0) as usize)?;
            let matched: Vec<(String, String)> = file
                .import_infos
                .values()
                .filter(|info| info.get_import_clause_name() == namespace_alias)
                .filter_map(|info| Some((info.get_from()?.to_string(), info.get_origin_name())))
                .collect();
            (file.get_absolute_file_path().to_string(), matched)
        };
        for (from, origin) in matched {
            let Some(target_id) = crate::model::builder::ark_method_builder::resolve_import_file_id(reg, &declaring_path, &from) else {
                continue;
            };
            let Some(target) = reg.file_sig_canonicalizer.get_model(target_id) else {
                continue;
            };
            if let Some(namespace) = self.resolve_exported_namespace(reg, target, &origin) {
                return Some(namespace);
            }
            if let Some(namespace) = target.get_namespaces(reg).into_iter().find(|namespace| namespace.get_name(reg) == origin) {
                return Some(namespace);
            }
        }
        None
    }

    fn resolve_namespace_member_class(&self, reg: &Registry, namespace_alias: &str, member: &str) -> Option<crate::model::ark_class::ArkClass> {
        self.resolve_imported_namespace(reg, namespace_alias)?
            .get_classes(reg)
            .into_iter()
            .find(|class| class.get_name(reg) == member)
    }

    fn resolve_imported_class(&self, reg: &Registry, name: &str) -> Option<crate::model::ark_class::ArkClass> {
        let cls = self.declaring_class.as_ref()?;
        let file_id = cls.get_declaring_file_id();
        if file_id < 0 {
            return None;
        }
        let file = reg.file_sig_canonicalizer.get_model(file_id as usize)?;
        for info in file.get_import_infos() {
            if info.get_import_clause_name() != name {
                continue;
            }
            let from = info.get_from()?;
            let target_file = crate::model::builder::ark_method_builder::resolve_import_file(reg, file, from);
            let target_file = target_file?;
            let target_cls = if info.is_default() {
                crate::model::builder::ark_method_builder::find_default_export_class(reg, &target_file)
            } else {
                self.resolve_class_through_exports(reg, &target_file, &info.get_origin_name(), &mut std::collections::HashSet::new())
            };
            if target_cls.is_some() {
                return target_cls;
            }
        }
        None
    }

    fn is_custom_view_call(&self, reg: &Registry, callee_name: &str) -> bool {
        if reg.custom_component_map.contains_key(callee_name) {
            return true;
        }
        self.resolve_imported_class(reg, callee_name).map(|c| c.has_component_decorator()).unwrap_or(false)
    }

    pub fn binary_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let op_token = n.node_field("operatorToken").unwrap();
        let op_kind = ast.get(op_token).kind;
        let left = n.node_field("left").unwrap();
        let right = n.node_field("right").unwrap();
        if op_kind == 63 {
            let unknown = reg.unknown_type_id();
            return self.assignment_to_value_and_stmts(arena, reg, ast, left, Some(right), text, false, false, unknown);
        }
        if is_compound_assignment_operator(op_kind) {
            return self.compound_assignment_to_value_and_stmts(arena, reg, ast, node, text);
        }
        let binary_position = self.node_position(ast, node, text);
        let mut stmts = Vec::new();
        let left_result = self.ts_node_to_single_address_value_and_stmts(arena, reg, ast, left, text);
        stmts.extend(left_result.stmts);
        if op_kind == 103 {
            let right_text = get_text(ast, right, text);
            let check_type_id = reg.unclear_reference_type_id(&right_text, None);
            let expr = arena.add_value(ValueData::InstanceOfExpr { op: left_result.value, check_type_id });
            let mut inst_positions = vec![binary_position];
            inst_positions.extend(left_result.positions);
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, expr, &inst_positions, &mut stmts);
            if let ValueData::Local(l) = arena.value_mut(v) {
                if l.type_id == 0 {
                    l.type_id = reg.boolean_type_id();
                }
            }
            return ValueAndStmts { value: v, positions: p, stmts };
        }
        let right_result = self.ts_node_to_single_address_value_and_stmts(arena, reg, ast, right, text);
        stmts.extend(right_result.stmts);
        if op_kind == 27 {
            return ValueAndStmts {
                value: right_result.value,
                positions: vec![binary_position],
                stmts,
            };
        }
        let (value, positions) = match token_to_binary_operator(op_kind) {
            Some(op) => {
                let op_str = op.to_string();
                let type_id = binop_type_id(reg, arena, left_result.value, right_result.value, &op_str);
                let binop = BinopExprData {
                    op1: left_result.value,
                    op2: right_result.value,
                    operator: op_str,
                    type_id,
                };
                let v = if is_relational_operator(op) {
                    arena.add_value(ValueData::ConditionExpr { binop })
                } else {
                    arena.add_value(ValueData::NormalBinopExpr { binop })
                };
                let mut pos = vec![binary_position];
                pos.extend(left_result.positions);
                pos.extend(right_result.positions);
                (v, pos)
            }
            None => {
                let v = arena.add_value(ValueData::Constant(Constant::new("undefined", reg.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false))));
                (v, vec![binary_position, binary_position])
            }
        };
        ValueAndStmts { value, positions, stmts }
    }

    pub fn property_access_expression_to_value(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let expression = n.node_field("expression").unwrap();
        let name_node = n.node_field("name").unwrap();
        let inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        let mut stmts = inner.stmts;
        let mut value = inner.value;
        let mut positions = inner.positions;
        if more_than_one_address(arena.value(value)) {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, value, &positions, &mut stmts);
            value = v;
            positions = p;
        }
        if !matches!(arena.value(value), ValueData::Local(_)) {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, value, &positions, &mut stmts);
            value = v;
            positions = p;
        }
        let field_name = get_text(ast, name_node, text);
        let mut field_ref_positions = vec![self.node_position(ast, node, text)];
        field_ref_positions.extend(positions);

        let base_name = match arena.value(value) {
            ValueData::Local(l) => l.name.clone(),
            _ => String::new(),
        };
        if base_name == crate::common::type_inference::BUILTIN_OBJECT {
            self.locals.shift_remove(&base_name);
            let object_sig = Self::builtin_constructor_signature(reg, crate::common::type_inference::BUILTIN_OBJECT)
                .unwrap_or_else(|| crate::common::type_inference::builtin_class_signature(crate::common::type_inference::BUILTIN_OBJECT));
            let (class_sig_id, temp_sig_id) = reg.route_class_signature(&object_sig);
            let object_class = reg.class_sig_canonicalizer.get_model(class_sig_id.max(0) as usize).cloned();
            let declared_field_sig = object_class
                .and_then(|class| class.get_field_with_name(reg, &field_name).or_else(|| class.get_static_field_with_name(reg, &field_name)))
                .map(|field| field.get_signature(reg).clone());
            let field_sig = declared_field_sig.unwrap_or_else(|| FieldSignature::new_class(&field_name, class_sig_id, reg.unknown_type_id(), true, temp_sig_id));
            let (field_sig_id, temp_field_sig_id) = reg.route_field_signature(&field_sig);
            let field = FieldRefData {
                field_sig_id,
                temp_field_sig_id,
                real_generic_type_ids: None,
                instantiated_type_id: None,
            };
            let field_ref = arena.add_value(ValueData::StaticFieldRef { field });
            return ValueAndStmts {
                value: field_ref,
                positions: field_ref_positions,
                stmts,
            };
        }

        let base_type_id = match arena.value(value) {
            ValueData::Local(l) => l.type_id,
            _ => 0,
        };
        let mut field_sig = FieldSignature::new_class(&field_name, 0, reg.unknown_type_id(), false, None);
        if matches!(field_name.as_str(), "done" | "value") && crate::base::r#type::type_to_string(reg, base_type_id).contains("IteratorResult") {
            let target = if field_name == "done" { "IteratorReturnResult" } else { "IteratorYieldResult" };
            if let Some(crate::common::registry::SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(reg, target) {
                field_sig = FieldSignature::new_class(&field_name, class_id, reg.unknown_type_id(), false, None);
            }
        }
        let class_sig_id_from_name = if base_type_id == 0 { find_class_sig_id_by_name(reg, &base_name) } else { None };
        if base_type_id == 0 && class_sig_id_from_name.is_none() {
            if let Some(signature) = Self::find_namespace_static_field(reg, &base_name, &field_name) {
                field_sig = signature;
            }
        }
        if let Some(class_sig_id) = class_sig_id_from_name {
            for static_flag in [true, false] {
                let probe = FieldSignature::new_class(&field_name, class_sig_id, reg.unknown_type_id(), static_flag, None);
                let id = reg.field_sig_canonicalizer.get_existing_id(&probe);
                if id >= 0 {
                    if let Some(f) = reg.field_sig_canonicalizer.get_model(id as usize) {
                        field_sig = f.get_signature(reg).clone();
                        field_sig.static_flag = f.is_static();
                        break;
                    }
                }
            }
        }
        if let Some(TypeData::Class { class_sig_id, .. }) = reg.type_canonicalizer.get(base_type_id) {
            if class_sig_id >= 0 {
                let probe = FieldSignature::new_class(&field_name, class_sig_id, reg.unknown_type_id(), false, None);
                let id = reg.field_sig_canonicalizer.get_existing_id(&probe);
                if id >= 0 {
                    if let Some(f) = reg.field_sig_canonicalizer.get_model(id as usize) {
                        field_sig = f.get_signature(reg).clone();
                    }
                } else {
                    field_sig = FieldSignature::new_class(&field_name, class_sig_id, reg.unknown_type_id(), false, None);
                }
            }
        }
        if matches!(field_name.as_str(), "done" | "value") && class_type_name(reg, base_type_id).as_deref() == Some("IteratorResult") {
            let target = if field_name == "done" { "IteratorReturnResult" } else { "IteratorYieldResult" };
            if let Some(crate::common::registry::SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(reg, target) {
                field_sig = FieldSignature::new_class(&field_name, class_id, reg.unknown_type_id(), false, None);
            }
        }
        let (field_sig_id, temp_field_sig_id) = reg.route_field_signature(&field_sig);
        let field = FieldRefData {
            field_sig_id,
            temp_field_sig_id,
            real_generic_type_ids: None,
            instantiated_type_id: None,
        };
        let field_ref = if field_sig.static_flag {
            arena.add_value(ValueData::StaticFieldRef { field })
        } else {
            arena.add_value(ValueData::InstanceFieldRef { base: value, field, dynamic: false })
        };
        ValueAndStmts {
            value: field_ref,
            positions: field_ref_positions,
            stmts,
        }
    }

    pub fn ets_component_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let expr = n.node_field("expression").unwrap();
        let component_name = ast.get(expr).str_field("escapedText").unwrap_or("").to_string();
        let mut stmts = Vec::new();
        let args = self.parse_arguments(arena, reg, ast, &n.nodes_field("arguments"), text, &mut stmts);
        if crate::model::builder::ark_signature_builder::is_ets_system_component(&component_name) {
            self.generate_system_component_stmt(arena, reg, ast, &component_name, args, node, text, stmts)
        } else {
            self.generate_custom_view_stmt(arena, reg, ast, &component_name, args, node, text, stmts)
        }
    }

    fn generate_system_component_stmt(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        ast: &Arena,
        component_name: &str,
        args: crate::common::value_transformer::CallArgs,
        node: NodeId,
        text: &[u16],
        mut stmts: Vec<StmtId>,
    ) -> ValueAndStmts {
        let position = self.node_position(ast, node, text);
        let (create_sig_id, create_temp_id) = Self::component_method_sig(reg, component_name, crate::model::builder::ark_signature_builder::COMPONENT_CREATE_FUNCTION);
        let create_invoke = arena.add_value(ValueData::StaticInvokeExpr {
            invoke: InvokeExprData {
                signature: None,
                method_name: None,
                method_sig_id: create_sig_id,
                temp_method_sig_id: create_temp_id,
                args: args.arg_values.clone(),
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: args.spread_flags.clone().map(Box::new),
            },
        });
        let mut create_positions = vec![position];
        create_positions.extend(args.arg_positions.iter().copied());
        let (component_value, component_positions) = self.generate_assign_stmt_for_value_into(arena, create_invoke, &create_positions, &mut stmts);
        if let Some(body) = ast.get(node).node_field("body") {
            for &stmt_node in &ast.get(body).nodes_field("statements") {
                stmts.extend(self.builder_stmt_to_stmts(arena, reg, ast, stmt_node, text));
            }
        }
        let (pop_sig_id, pop_temp_id) = Self::component_method_sig(reg, component_name, crate::model::builder::ark_signature_builder::COMPONENT_POP_FUNCTION);
        let pop_invoke = arena.add_value(ValueData::StaticInvokeExpr {
            invoke: InvokeExprData {
                signature: None,
                method_name: None,
                method_sig_id: pop_sig_id,
                temp_method_sig_id: pop_temp_id,
                args: Vec::new(),
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            },
        });
        stmts.push(arena.add_stmt(StmtKind::Invoke { invoke_expr: pop_invoke }));
        ValueAndStmts {
            value: component_value,
            positions: component_positions,
            stmts,
        }
    }

    pub fn builder_stmt_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        match ast.get(node).kind {
            245 => {
                let expr_node = ast.get(node).node_field("expression").unwrap();
                let result = self.ts_node_to_value_and_stmts(arena, reg, ast, expr_node, text);
                let mut stmts = result.stmts;
                if matches!(
                    arena.value(result.value),
                    ValueData::InstanceInvokeExpr { .. } | ValueData::StaticInvokeExpr { .. } | ValueData::PtrInvokeExpr { .. }
                ) {
                    stmts.push(arena.add_stmt(StmtKind::Invoke { invoke_expr: result.value }));
                } else if crate::common::ir_transformer::should_generate_extra_assign_stmt(ast, expr_node) {
                    self.generate_assign_stmt_for_value_into(arena, result.value, &result.positions, &mut stmts);
                }
                self.rewrite_repeat_in_stmts(arena, reg, &mut stmts);
                stmts
            }
            246 => self.builder_if_to_stmts(arena, reg, ast, node, text),
            242 => {
                let mut stmts = Vec::new();
                for &s in &ast.get(node).nodes_field("statements") {
                    stmts.extend(self.builder_stmt_to_stmts(arena, reg, ast, s, text));
                }
                stmts
            }
            254 => {
                let mut stmts = Vec::new();
                match ast.get(node).node_field("expression") {
                    Some(expr) => {
                        let result = self.ts_node_to_value_and_stmts(arena, reg, ast, expr, text);
                        stmts.extend(result.stmts);
                        let (value, _) = self.handle_expression_value_with_temp_var_if_needed(arena, result.value, result.positions, &mut stmts);
                        stmts.push(arena.add_stmt(StmtKind::Return { op: value }));
                    }
                    None => stmts.push(arena.add_stmt(StmtKind::ReturnVoid)),
                }
                stmts
            }
            _ => Vec::new(),
        }
    }

    fn builder_if_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let mut stmts = Vec::new();
        let condition = ast.get(node).node_field("expression").unwrap();
        stmts.extend(self.builder_logical_expr_to_stmts(arena, reg, ast, condition, text, 0));
        let then_node = ast.get(node).node_field("thenStatement").unwrap();
        stmts.extend(self.builder_stmt_to_stmts(arena, reg, ast, then_node, text));
        if let Some(else_node) = ast.get(node).node_field("elseStatement") {
            stmts.push(self.generate_builder_if_branch(arena, reg, 1));
            stmts.extend(self.builder_stmt_to_stmts(arena, reg, ast, else_node, text));
        }
        stmts.push(self.generate_component_pop_stmt(arena, reg, crate::model::builder::ark_signature_builder::COMPONENT_IF));
        stmts
    }

    fn builder_condition_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> Vec<StmtId> {
        let result = self.condition_to_value_and_stmts(arena, reg, ast, node, text);
        let mut stmts = result.stmts;
        let (condition_local, condition_positions) = self.generate_assign_stmt_for_value_into(arena, result.value, &result.positions, &mut stmts);
        let position = condition_positions.first().copied().unwrap_or(FullPosition::DEFAULT);
        let (_, create_stmts) = self.generate_component_creation_stmts(arena, reg, crate::model::builder::ark_signature_builder::COMPONENT_IF, &[condition_local], &[position], position);
        stmts.extend(create_stmts);
        stmts.push(self.generate_builder_if_branch(arena, reg, 0));
        stmts
    }

    fn builder_logical_expr_to_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], depth: u32) -> Vec<StmtId> {
        let mut expr = node;
        if ast.get(expr).kind == 217 {
            expr = ast.get(expr).node_field("expression").unwrap();
        }
        if ast.get(expr).kind == 227 {
            let op_token = ast.get(expr).node_field("operatorToken").unwrap();
            let op_kind = ast.get(op_token).kind;
            if op_kind == 55 || op_kind == 56 {
                let left = ast.get(expr).node_field("left").unwrap();
                let right = ast.get(expr).node_field("right").unwrap();
                let mut stmts = self.builder_logical_expr_to_stmts(arena, reg, ast, left, text, depth + 1);
                let signal = if op_kind == 55 {
                    crate::common::ir_transformer::DUMMY_IF_OPERATOR_AND_SIGNAL
                } else {
                    crate::common::ir_transformer::DUMMY_IF_OPERATOR_OR_SIGNAL
                };
                stmts.push(arena.add_stmt(StmtKind::Dummy {
                    marker: format!("{}{}", signal, depth),
                }));
                stmts.extend(self.builder_logical_expr_to_stmts(arena, reg, ast, right, text, depth + 1));
                stmts.push(arena.add_stmt(StmtKind::Dummy {
                    marker: format!("{}{}", crate::common::ir_transformer::DUMMY_IF_OPERATOR_END, depth),
                }));
                return stmts;
            }
        }
        self.builder_condition_to_stmts(arena, reg, ast, expr, text)
    }

    fn generate_custom_view_stmt(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        ast: &Arena,
        component_name: &str,
        args: crate::common::value_transformer::CallArgs,
        node: NodeId,
        text: &[u16],
        mut stmts: Vec<StmtId>,
    ) -> ValueAndStmts {
        let position = self.node_position(ast, node, text);
        let declaring_file_id = self.declaring_class.as_ref().map(|class| class.get_declaring_file_id()).unwrap_or(0);
        let declaring_namespace_id = self.declaring_class.as_ref().and_then(|class| class.get_declaring_namespace_sig_id());
        let class_sig = if let Some(signature) = find_class_signature_scoped(reg, component_name, declaring_file_id, declaring_namespace_id) {
            signature
        } else if let Some(imported) = self.resolve_imported_class(reg, component_name) {
            imported.get_signature(reg).clone()
        } else if class_exists_in_file(reg, declaring_file_id, component_name) {
            crate::model::ark_signature::ClassSignature::new(component_name, declaring_file_id, declaring_namespace_id)
        } else {
            crate::model::ark_signature::ClassSignature::new(component_name, 0, None)
        };
        let (class_sig_id, class_temp_id) = reg.route_class_signature(&class_sig);
        let class_type_id = reg.class_type_id(&class_sig, None);
        let new_expr = arena.add_value(ValueData::NewExpr { class_type_id });
        let (new_local, new_positions) = self.generate_assign_stmt_for_value_into(arena, new_expr, &[position], &mut stmts);
        let ctor_sub = MethodSubSignature::new(crate::common::ts_const::CONSTRUCTOR_NAME, Vec::new(), reg.unknown_type_id(), false);
        let declared_ctor = reg
            .class_sig_canonicalizer
            .get_model(class_sig_id.max(0) as usize)
            .and_then(|class| class.get_method_with_name(reg, crate::common::ts_const::CONSTRUCTOR_NAME))
            .and_then(|method| method.get_signature(reg).cloned());
        let ctor_sig = declared_ctor.unwrap_or_else(|| MethodSignature::new(class_sig_id, ctor_sub, class_temp_id));
        let (ctor_sig_id, ctor_temp_id) = reg.route_method_signature(&ctor_sig);
        let ctor_invoke = arena.add_value(ValueData::InstanceInvokeExpr {
            base: new_local,
            invoke: InvokeExprData {
                signature: Some(ctor_sig.clone()),
                method_name: Some(crate::common::ts_const::CONSTRUCTOR_NAME.to_string()),
                method_sig_id: ctor_sig_id,
                temp_method_sig_id: ctor_temp_id,
                args: args.arg_values.clone(),
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: args.spread_flags.clone().map(Box::new),
            },
        });
        stmts.push(arena.add_stmt(StmtKind::Assign { left: new_local, right: ctor_invoke }));
        let new_pos = new_positions.first().copied().unwrap_or(FullPosition::DEFAULT);
        let mut create_args = vec![new_local];
        let mut create_arg_positions = vec![new_pos];
        if let Some(builder_node) = ast.get(node).node_field("builder") {
            let builder_result = self.callable_node_to_value_and_stmts(arena, reg, ast, builder_node, text);
            create_args.push(builder_result.value);
            create_arg_positions.push(builder_result.positions.first().copied().unwrap_or(FullPosition::DEFAULT));
        }
        let (view_value, view_positions, create_stmts) = self.generate_component_creation_stmts_full(
            arena,
            reg,
            crate::model::builder::ark_signature_builder::COMPONENT_CUSTOMVIEW,
            &create_args,
            &create_arg_positions,
            position,
        );
        stmts.extend(create_stmts);
        stmts.push(self.generate_component_pop_stmt(arena, reg, crate::model::builder::ark_signature_builder::COMPONENT_CUSTOMVIEW));
        ValueAndStmts {
            value: view_value,
            positions: view_positions,
            stmts,
        }
    }

    fn generate_component_creation_stmts_full(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        component_name: &str,
        args: &[ValueId],
        arg_positions: &[FullPosition],
        position: FullPosition,
    ) -> (ValueId, Vec<FullPosition>, Vec<StmtId>) {
        let (create_sig_id, create_temp_id) = Self::component_method_sig(reg, component_name, crate::model::builder::ark_signature_builder::COMPONENT_CREATE_FUNCTION);
        let create_invoke = arena.add_value(ValueData::StaticInvokeExpr {
            invoke: InvokeExprData {
                signature: None,
                method_name: None,
                method_sig_id: create_sig_id,
                temp_method_sig_id: create_temp_id,
                args: args.to_vec(),
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            },
        });
        let mut positions = vec![position];
        positions.extend(arg_positions.iter().copied());
        let mut stmts = Vec::new();
        let (value, value_positions) = self.generate_assign_stmt_for_value_into(arena, create_invoke, &positions, &mut stmts);
        (value, value_positions, stmts)
    }

    fn generate_component_creation_stmts(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        component_name: &str,
        args: &[ValueId],
        arg_positions: &[FullPosition],
        position: FullPosition,
    ) -> (ValueId, Vec<StmtId>) {
        let (create_sig_id, create_temp_id) = Self::component_method_sig(reg, component_name, crate::model::builder::ark_signature_builder::COMPONENT_CREATE_FUNCTION);
        let create_invoke = arena.add_value(ValueData::StaticInvokeExpr {
            invoke: InvokeExprData {
                signature: None,
                method_name: None,
                method_sig_id: create_sig_id,
                temp_method_sig_id: create_temp_id,
                args: args.to_vec(),
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            },
        });
        let mut positions = vec![position];
        positions.extend(arg_positions.iter().copied());
        let mut stmts = Vec::new();
        let (value, _) = self.generate_assign_stmt_for_value_into(arena, create_invoke, &positions, &mut stmts);
        (value, stmts)
    }

    fn generate_builder_if_branch(&mut self, arena: &mut IrArena, reg: &mut Registry, index: u32) -> StmtId {
        let (branch_sig_id, branch_temp_id) = Self::component_method_sig(
            reg,
            crate::model::builder::ark_signature_builder::COMPONENT_IF,
            crate::model::builder::ark_signature_builder::COMPONENT_BRANCH_FUNCTION,
        );
        let index_const = arena.add_value(ValueData::Constant(Constant::number(&index.to_string(), reg.number_type_id())));
        let branch_invoke = arena.add_value(ValueData::StaticInvokeExpr {
            invoke: InvokeExprData {
                signature: None,
                method_name: None,
                method_sig_id: branch_sig_id,
                temp_method_sig_id: branch_temp_id,
                args: vec![index_const],
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            },
        });
        arena.add_stmt(StmtKind::Invoke { invoke_expr: branch_invoke })
    }

    fn generate_component_pop_stmt(&mut self, arena: &mut IrArena, reg: &mut Registry, component_name: &str) -> StmtId {
        let (pop_sig_id, pop_temp_id) = Self::component_method_sig(reg, component_name, crate::model::builder::ark_signature_builder::COMPONENT_POP_FUNCTION);
        let pop_invoke = arena.add_value(ValueData::StaticInvokeExpr {
            invoke: InvokeExprData {
                signature: None,
                method_name: None,
                method_sig_id: pop_sig_id,
                temp_method_sig_id: pop_temp_id,
                args: Vec::new(),
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            },
        });
        arena.add_stmt(StmtKind::Invoke { invoke_expr: pop_invoke })
    }

    fn invoke_method_name(reg: &Registry, invoke: &InvokeExprData) -> Option<String> {
        if invoke.method_sig_id >= 0 {
            if let Some(sig) = reg.method_sig_canonicalizer.get(invoke.method_sig_id as usize) {
                return Some(sig.method_sub_signature.method_name.clone());
            }
        }
        if let Some(temp_id) = invoke.temp_method_sig_id {
            if let Some(sig) = reg.temp_method_sig_canonicalizer.get(temp_id as usize) {
                return Some(sig.method_sub_signature.method_name.clone());
            }
            let formal_id = reg.temp_method_sig_canonicalizer.get_replacement(temp_id as usize);
            if formal_id != -1 {
                if let Some(sig) = reg.method_sig_canonicalizer.get(formal_id as usize) {
                    return Some(sig.method_sub_signature.method_name.clone());
                }
            }
        }
        None
    }

    pub fn rewrite_repeat_in_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, stmts: &mut Vec<StmtId>) {
        let mut has_repeat = false;
        let snapshot: Vec<StmtId> = stmts.clone();
        for &s in &snapshot {
            if let StmtKind::Assign { left, right } = arena.stmt(s).kind {
                if let ValueData::StaticInvokeExpr { invoke } = arena.value(right) {
                    if Self::invoke_method_name(reg, invoke).as_deref() == Some(crate::model::builder::ark_signature_builder::COMPONENT_REPEAT) {
                        let (create_sig_id, create_temp_id) = Self::component_method_sig(
                            reg,
                            crate::model::builder::ark_signature_builder::COMPONENT_REPEAT,
                            crate::model::builder::ark_signature_builder::COMPONENT_CREATE_FUNCTION,
                        );
                        let new_invoke = arena.add_value(ValueData::StaticInvokeExpr {
                            invoke: InvokeExprData {
                                signature: None,
                                method_name: None,
                                method_sig_id: create_sig_id,
                                temp_method_sig_id: create_temp_id,
                                args: invoke.args.clone(),
                                real_generic_type_ids: None,
                                instantiated_type_id: None,
                                spread_flags: invoke.spread_flags.clone(),
                            },
                        });
                        arena.stmt_mut(s).kind = StmtKind::Assign { left, right: new_invoke };
                        has_repeat = true;
                    }
                }
            }
        }
        if has_repeat {
            stmts.push(self.generate_component_pop_stmt(arena, reg, crate::model::builder::ark_signature_builder::COMPONENT_REPEAT));
        }
    }

    fn component_method_sig(reg: &mut Registry, component_name: &str, method_name: &str) -> (i32, Option<u32>) {
        if method_name == crate::model::builder::ark_signature_builder::COMPONENT_POP_FUNCTION {
            if let Some(crate::common::registry::SdkGlobal::Class(common_cid)) = crate::sdk::get_sdk_global(reg, "CommonMethod") {
                if let Some(common_cls) = reg.class_sig_canonicalizer.get_model(common_cid as usize).cloned() {
                    if let Some(m) = common_cls.get_method_with_name(reg, method_name) {
                        if let Some(common_sig) = m.get_signature(reg).cloned() {
                            let common_class_sig = common_cls.get_signature(reg).clone();
                            let class_sig = crate::model::ark_signature::ClassSignature::new(component_name, common_class_sig.declaring_file_sig_id, common_class_sig.declaring_namespace_sig_id);
                            let alias_id = reg.class_sig_canonicalizer.get_or_create_id(&class_sig) as i32;
                            let origin_cid = reg.class_sig_canonicalizer.get_existing_id(&common_class_sig);
                            if origin_cid != -1 {
                                if let Some(origin_model) = reg.class_sig_canonicalizer.get_model(origin_cid as usize).cloned() {
                                    reg.class_sig_canonicalizer.set_model(alias_id as usize, origin_model);
                                }
                            }
                            let sig = MethodSignature::new(alias_id, common_sig.method_sub_signature.clone(), None);
                            let alias_mid = reg.method_sig_canonicalizer.get_or_create_id(&sig) as i32;
                            let origin_mid = reg.method_sig_canonicalizer.get_existing_id(&common_sig);
                            if origin_mid != -1 {
                                if let Some(origin_mmodel) = reg.method_sig_canonicalizer.get_model(origin_mid as usize).cloned() {
                                    reg.method_sig_canonicalizer.set_model(alias_mid as usize, origin_mmodel);
                                }
                            }
                            return (alias_mid, None);
                        }
                    }
                }
            }
        }
        let class_sig = crate::model::ark_signature::ClassSignature::new(component_name, 0, None);
        let (decl_id, temp_id) = reg.route_class_signature(&class_sig);
        let sub = MethodSubSignature::new(method_name, Vec::new(), 0, false);
        let sig = MethodSignature::new(decl_id, sub, temp_id);
        reg.route_method_signature(&sig)
    }

    pub fn parse_arguments(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, argument_nodes: &[NodeId], text: &[u16], stmts: &mut Vec<StmtId>) -> CallArgs {
        let mut arg_values = Vec::new();
        let mut arg_positions = Vec::new();
        let mut spread_flags = Vec::new();
        for (i, &arg) in argument_nodes.iter().enumerate() {
            spread_flags.push(ast.get(arg).kind == 231);
            let prev_flag = self.builder_context_flag;
            if self.builder_arg_index == Some(i) {
                self.builder_context_flag = true;
            }
            let result = self.ts_node_to_single_address_value_and_stmts(arena, reg, ast, arg, text);
            self.builder_context_flag = prev_flag;
            stmts.extend(result.stmts);
            arg_values.push(result.value);
            arg_positions.push(result.positions.first().copied().unwrap_or(FullPosition::DEFAULT));
        }
        let spread_flags = if spread_flags.iter().all(|&f| !f) { None } else { Some(spread_flags) };
        CallArgs {
            arg_values,
            arg_positions,
            spread_flags,
            real_generic_type_ids: None,
        }
    }

    pub fn call_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let callee = n.node_field("expression").unwrap();
        let argument_nodes = n.nodes_field("arguments");
        let mut stmts = Vec::new();
        let mut callee_peek = callee;
        while ast.get(callee_peek).kind == 217 {
            callee_peek = ast.get(callee_peek).node_field("expression").unwrap();
        }
        let prev_builder_arg_index = self.builder_arg_index;
        self.builder_arg_index = None;
        if ast.get(callee_peek).kind == 79 {
            let cn = ast.get(callee_peek).str_field("escapedText").unwrap_or("");
            if cn == "ForEach" || cn == "LazyForEach" {
                self.builder_arg_index = Some(1);
            }
        }
        let mut args = self.parse_arguments(arena, reg, ast, &argument_nodes, text, &mut stmts);
        self.builder_arg_index = prev_builder_arg_index;
        if n.field("typeArguments").is_some() {
            args.real_generic_type_ids = Some(n.nodes_field("typeArguments").iter().map(|&ta| self.resolve_type_node(arena, reg, ast, ta, text)).collect());
        }
        let invoke_position = self.node_position(ast, node, text);
        let mut callee_node = callee;
        while ast.get(callee_node).kind == 217 {
            callee_node = ast.get(callee_node).node_field("expression").unwrap();
        }
        if ast.get(callee_node).kind == 79 {
            let callee_name = ast.get(callee_node).str_field("escapedText").unwrap_or("");
            if callee_name == "ForEach" || callee_name == "LazyForEach" {
                return self.generate_system_component_stmt(arena, reg, ast, callee_name, args, node, text, stmts);
            }
            if self.is_custom_view_call(reg, callee_name) {
                return self.generate_custom_view_stmt(arena, reg, ast, callee_name, args, node, text, stmts);
            }
        }
        let (value, positions) = if ast.get(callee_node).kind == 211 {
            self.property_access_callee_to_invoke(arena, reg, ast, callee_node, &args, invoke_position, text, &mut stmts)
        } else if ast.get(callee_node).kind == 212 {
            self.element_access_callee_to_invoke(arena, reg, ast, callee_node, &args, invoke_position, text, &mut stmts)
        } else {
            let callee_result = self.ts_node_to_value_and_stmts(arena, reg, ast, callee, text);
            stmts.extend(callee_result.stmts);
            if matches!(arena.value(callee_result.value), ValueData::Local(_)) {
                self.handle_local_invoke(arena, reg, callee_result.value, &args, invoke_position, &mut stmts)
            } else {
                self.handle_default_invoke(arena, reg, callee_result.value, &callee_result.positions, &args, invoke_position, &mut stmts)
            }
        };
        ValueAndStmts { value, positions, stmts }
    }

    fn handle_local_invoke(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        callee_value: ValueId,
        args: &CallArgs,
        invoke_position: FullPosition,
        stmts: &mut Vec<StmtId>,
    ) -> (ValueId, Vec<FullPosition>) {
        let callee_name = match arena.value(callee_value) {
            ValueData::Local(l) => l.name.clone(),
            _ => String::new(),
        };
        let is_global = self.globals.as_ref().map(|g| g.contains_key(&callee_name)).unwrap_or(false);
        let callee_is_function = match arena.value(callee_value) {
            ValueData::Local(l) => matches!(reg.type_canonicalizer.get(l.type_id), Some(crate::base::r#type::TypeData::Function { .. })),
            _ => false,
        };
        let is_ptr_invoke = !is_global || callee_is_function || callee_name == "import";
        let nested_signature = self.declaring_method_name.as_ref().and_then(|declaring| {
            let class = self.declaring_class.as_ref()?;
            if class.get_name(reg) == crate::common::consts::DEFAULT_ARK_CLASS_NAME {
                return None;
            }
            let nested_name = crate::model::builder::method_builder::build_nested_method_name(&callee_name, declaring);
            class.get_method_with_name(reg, &nested_name)?.get_signature(reg).cloned()
        });
        let call_args = args.arg_values.clone();
        let method_sig = match nested_signature {
            Some(signature) => signature,
            None => {
                let fallback = ArkSignatureBuilder::build_method_signature_from_method_name(&callee_name, false);
                let current_class = self.declaring_class.as_ref();
                let current_is_default = current_class.map(|class| class.get_name(reg) == crate::common::consts::DEFAULT_ARK_CLASS_NAME).unwrap_or(true);
                let is_local_nested = self.nested_function_names.contains(&callee_name);
                match (current_class, self.declaring_method_name.as_deref()) {
                    (Some(class), Some(declaring)) if is_local_nested && !current_is_default => {
                        let nested_name = crate::model::builder::method_builder::build_nested_method_name(&callee_name, declaring);
                        let mut parameters = Vec::new();
                        for (index, &arg) in args.arg_values.iter().enumerate() {
                            parameters.push(crate::model::ark_signature::MethodParameter {
                                name: format!("parameter{index}"),
                                type_id: crate::common::value_transformer::value_type_id_with_reg(arena, reg, arg),
                                optional: false,
                                rest_flag: false,
                                obj_elements: Vec::new(),
                                array_elements: Vec::new(),
                            });
                        }
                        let sub = crate::model::ark_signature::MethodSubSignature::new(&nested_name, parameters, reg.unknown_type_id(), false);
                        crate::model::ark_signature::MethodSignature::new(class.get_class_sig_id(), sub, None)
                    }
                    _ => fallback,
                }
            }
        };
        let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&method_sig);
        let invoke = InvokeExprData {
            signature: Some(method_sig.clone()),
            method_name: Some(callee_name.clone()),
            method_sig_id,
            temp_method_sig_id,
            args: call_args,
            real_generic_type_ids: args.real_generic_type_ids.clone().map(Box::new),
            instantiated_type_id: None,
            spread_flags: args.spread_flags.clone().map(Box::new),
        };
        let invoke_expr = if is_ptr_invoke {
            arena.add_value(ValueData::PtrInvokeExpr { ptr: callee_value, invoke })
        } else {
            arena.add_value(ValueData::StaticInvokeExpr { invoke })
        };
        let mut positions = vec![invoke_position];
        positions.extend(args.arg_positions.iter().copied());
        let _ = stmts;
        (invoke_expr, positions)
    }

    fn handle_default_invoke(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        callee_value: ValueId,
        callee_positions: &[FullPosition],
        args: &CallArgs,
        invoke_position: FullPosition,
        stmts: &mut Vec<StmtId>,
    ) -> (ValueId, Vec<FullPosition>) {
        let (new_callee, _) = self.generate_assign_stmt_for_value_into(arena, callee_value, callee_positions, stmts);
        let callee_name = match arena.value(new_callee) {
            ValueData::Local(l) => l.name.clone(),
            _ => String::new(),
        };
        let method_sig = ArkSignatureBuilder::build_method_signature_from_method_name(&callee_name, false);
        let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&method_sig);
        let invoke = InvokeExprData {
            signature: Some(method_sig.clone()),
            method_name: Some(callee_name.clone()),
            method_sig_id,
            temp_method_sig_id,
            args: args.arg_values.clone(),
            real_generic_type_ids: args.real_generic_type_ids.clone().map(Box::new),
            instantiated_type_id: None,
            spread_flags: args.spread_flags.clone().map(Box::new),
        };
        let invoke_expr = arena.add_value(ValueData::PtrInvokeExpr { ptr: new_callee, invoke });
        let mut positions = vec![invoke_position];
        positions.extend(args.arg_positions.iter().copied());
        (invoke_expr, positions)
    }

    fn property_access_callee_to_invoke(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        ast: &Arena,
        pa_node: NodeId,
        args: &CallArgs,
        invoke_position: FullPosition,
        text: &[u16],
        stmts: &mut Vec<StmtId>,
    ) -> (ValueId, Vec<FullPosition>) {
        let n = ast.get(pa_node);
        let expression = n.node_field("expression").unwrap();
        let name_node = n.node_field("name").unwrap();
        let base_inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        stmts.extend(base_inner.stmts);
        let mut base_local = base_inner.value;
        let mut base_positions = base_inner.positions;
        let is_simple_local = matches!(arena.value(base_local), ValueData::Local(_)) && !more_than_one_address(arena.value(base_local));
        if !is_simple_local {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, base_local, &base_positions, stmts);
            base_local = v;
            base_positions = p;
        }
        let method_name = get_text(ast, name_node, text);
        let base_name = match arena.value(base_local) {
            ValueData::Local(l) => l.name.clone(),
            _ => String::new(),
        };
        let sub = MethodSubSignature::new(&method_name, Vec::new(), reg.unknown_type_id(), false);
        if base_name == crate::common::ts_const::SUPER_NAME {
            if let Some(class) = self.declaring_class.clone() {
                let super_name = class.get_super_class_name();
                let base = super_name.split('<').next().unwrap_or(&super_name).to_string();
                if !base.is_empty() {
                    if let Some(mut signature) = find_method_signature_by_class_and_name(reg, &base, &method_name) {
                        let class_id = signature.declaring_class_sig_id;
                        signature.declaring_class_temp_sig_id = None;
                        let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&signature);
                        let _ = class_id;
                        let invoke = InvokeExprData {
                            signature: Some(signature),
                            method_name: Some(method_name.clone()),
                            method_sig_id,
                            temp_method_sig_id,
                            args: args.arg_values.clone(),
                            real_generic_type_ids: args.real_generic_type_ids.clone().map(Box::new),
                            instantiated_type_id: None,
                            spread_flags: args.spread_flags.clone().map(Box::new),
                        };
                        let v = arena.add_value(ValueData::InstanceInvokeExpr { base: base_local, invoke });
                        return (v, vec![invoke_position]);
                    }
                }
            }
        }
        let (invoke_expr, mut positions) = if base_name == crate::common::type_inference::BUILTIN_OBJECT {
            self.locals.shift_remove(&base_name);
            let object_sig = Self::builtin_constructor_signature(reg, crate::common::type_inference::BUILTIN_OBJECT)
                .unwrap_or_else(|| crate::common::type_inference::builtin_class_signature(crate::common::type_inference::BUILTIN_OBJECT));
            let (class_sig_id, temp_sig_id) = reg.route_class_signature(&object_sig);
            let object_ctor_sig = reg
                .class_sig_canonicalizer
                .get_model(class_sig_id.max(0) as usize)
                .and_then(|class| class.get_static_method_with_name(reg, &method_name))
                .and_then(|method| method.get_signature(reg).cloned());
            let msig = object_ctor_sig.unwrap_or_else(|| MethodSignature::new(class_sig_id, sub, temp_sig_id));
            let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&msig);
            let invoke = InvokeExprData {
                signature: Some(msig.clone()),
                method_name: Some(method_name.clone()),
                method_sig_id,
                temp_method_sig_id,
                args: args.arg_values.clone(),
                real_generic_type_ids: args.real_generic_type_ids.clone().map(Box::new),
                instantiated_type_id: None,
                spread_flags: args.spread_flags.clone().map(Box::new),
            };
            let v = arena.add_value(ValueData::StaticInvokeExpr { invoke });
            (v, vec![invoke_position])
        } else {
            let mut msig = MethodSignature::new(0, sub, None);
            let base_type_id = value_type_id(arena, base_local);
            let base_class = match reg.type_canonicalizer.get(base_type_id) {
                Some(TypeData::Class { class_sig_id, .. }) if class_sig_id > 0 => reg.class_sig_canonicalizer.get_model(class_sig_id as usize).cloned(),
                _ => self.declaring_class.clone(),
            };
            if let Some(base_class) = base_class {
                if let Some(field) = base_class.get_field_with_name(reg, &method_name) {
                    let field_type_id = field.get_type_id(reg);
                    let function_signature = match reg.type_canonicalizer.get(field_type_id) {
                        Some(TypeData::Function { method_sig_id, temp_sig_id, .. }) => {
                            let direct = if method_sig_id >= 0 { reg.method_sig_canonicalizer.get(method_sig_id as usize) } else { None };
                            direct.or_else(|| temp_sig_id.and_then(|id| reg.temp_method_sig_canonicalizer.get(id as usize)))
                        }
                        _ => None,
                    };
                    if let Some(mut signature) = function_signature {
                        signature.declaring_class_temp_sig_id = None;
                        let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&signature);
                        let invoke = InvokeExprData {
                            signature: Some(signature),
                            method_name: Some(method_name.clone()),
                            method_sig_id,
                            temp_method_sig_id,
                            args: args.arg_values.clone(),
                            real_generic_type_ids: args.real_generic_type_ids.clone().map(Box::new),
                            instantiated_type_id: None,
                            spread_flags: args.spread_flags.clone().map(Box::new),
                        };
                        let field_value = arena.add_value(ValueData::InstanceFieldRef {
                            base: base_local,
                            field: crate::base::ir::FieldRefData {
                                field_sig_id: field.get_field_sig_id(),
                                temp_field_sig_id: None,
                                real_generic_type_ids: None,
                                instantiated_type_id: None,
                            },
                            dynamic: false,
                        });
                        let v = arena.add_value(ValueData::PtrInvokeExpr { ptr: field_value, invoke });
                        return (v, vec![invoke_position]);
                    }
                }
            }
            let base_class_sig_id = match reg.type_canonicalizer.get(base_type_id) {
                Some(TypeData::Class { class_sig_id, .. }) => Some(class_sig_id),
                _ => None,
            };
            if let Some(base_class_sig_id) = base_class_sig_id {
                let same_class = self.declaring_class.as_ref().map(|c| c.get_class_sig_id() == base_class_sig_id).unwrap_or(false);
                if same_class {
                    let candidate = reg
                        .class_sig_canonicalizer
                        .get_model(base_class_sig_id as usize)
                        .and_then(|cls| cls.method_name_index.get(&method_name).and_then(|ids| if ids.len() == 1 { Some(ids[0].get()) } else { None }));
                    if let Some(id) = candidate {
                        if let Some(m) = reg.method_sig_canonicalizer.get_model(id as usize) {
                            if m.get_declare_sig_ids().is_none() && m.implement_sig_id.is_some() {
                                if let Some(sig) = m.get_signature(reg) {
                                    msig = sig.clone();
                                }
                            }
                        }
                    }
                }
            }
            let named_class_sig: Option<MethodSignature> = {
                let mut wanted: Vec<String> = Vec::new();
                match reg.type_canonicalizer.get(base_type_id) {
                    Some(TypeData::Class { class_sig_id, temp_sig_id, .. }) => {
                        if class_sig_id > 0 {
                            if let Some(signature) = reg.class_sig_canonicalizer.get(class_sig_id as usize) {
                                wanted.push(signature.class_name.clone());
                            }
                        } else if let Some(temp_id) = temp_sig_id {
                            if let Some(signature) = reg.temp_class_sig_canonicalizer.get(temp_id as usize) {
                                wanted.push(signature.class_name.clone());
                            }
                        }
                    }
                    Some(TypeData::UnclearReference { name, .. }) => wanted.push(name.clone()),
                    _ => {}
                }
                wanted.push(base_name.clone());
                let mut candidates: Vec<String> = Vec::new();
                for name in wanted {
                    if name.is_empty() {
                        continue;
                    }
                    if !candidates.contains(&name) {
                        candidates.push(name.clone());
                    }
                    let ctor = format!("{name}Constructor");
                    if !candidates.contains(&ctor) {
                        candidates.push(ctor);
                    }
                }
                let mut found: Option<MethodSignature> = None;
                for candidate in candidates {
                    if let Some(signature) = find_method_across_named_classes(reg, &candidate, &method_name) {
                        found = Some(signature);
                        break;
                    }
                }
                found
            };
            if let Some(mut signature) = named_class_sig {
                signature.declaring_class_temp_sig_id = None;
                let (fn_id, fn_temp) = reg.route_method_signature(&signature);
                let invoke = InvokeExprData {
                    signature: Some(signature),
                    method_name: Some(method_name.clone()),
                    method_sig_id: fn_id,
                    temp_method_sig_id: fn_temp,
                    args: args.arg_values.clone(),
                    real_generic_type_ids: args.real_generic_type_ids.clone().map(Box::new),
                    instantiated_type_id: None,
                    spread_flags: args.spread_flags.clone().map(Box::new),
                };
                let v = arena.add_value(ValueData::InstanceInvokeExpr { base: base_local, invoke });
                let mut pos = vec![invoke_position];
                pos.extend(base_positions);
                return (v, pos);
            }
            let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&msig);
            let invoke = InvokeExprData {
                signature: Some(msig.clone()),
                method_name: Some(method_name.clone()),
                method_sig_id,
                temp_method_sig_id,
                args: args.arg_values.clone(),
                real_generic_type_ids: args.real_generic_type_ids.clone().map(Box::new),
                instantiated_type_id: None,
                spread_flags: args.spread_flags.clone().map(Box::new),
            };
            if let Some(default_class) = self.resolve_namespace_member_default_class(reg, &base_name) {
                let arg_count = args.arg_values.len();
                let mut method = default_class
                    .get_method_with_name(reg, &method_name)
                    .or_else(|| default_class.get_static_method_with_name(reg, &method_name));
                let matches_arity = |candidate: &crate::model::ark_method::ArkMethod| {
                    candidate
                        .get_signature(reg)
                        .map(|signature| signature.method_sub_signature.parameters.len() == arg_count)
                        .unwrap_or(false)
                };
                if method.as_ref().map(|candidate| !matches_arity(candidate)).unwrap_or(false) {
                    if let Some(candidate) = default_class
                        .get_methods(reg, true)
                        .into_iter()
                        .find(|candidate| candidate.get_name(reg) == method_name && matches_arity(candidate))
                    {
                        method = Some(candidate);
                    }
                }
                let mut chosen_signature = method.as_ref().and_then(|candidate| candidate.get_signature(reg).cloned());
                if chosen_signature.as_ref().map(|signature| signature.method_sub_signature.parameters.len() != arg_count).unwrap_or(false) {
                    let mut declare_signatures: Vec<MethodSignature> = method
                        .as_ref()
                        .and_then(|candidate| candidate.get_declare_sig_ids())
                        .map(|ids| ids.iter().filter_map(|id| reg.method_sig_canonicalizer.get(*id as usize)).collect())
                        .unwrap_or_default();
                    declare_signatures.sort_by_key(|signature| signature.method_sub_signature.parameters.len());
                    chosen_signature = declare_signatures
                        .iter()
                        .find(|signature| {
                            let parameters = &signature.method_sub_signature.parameters;
                            parameters.len() >= arg_count && parameters[arg_count..].iter().all(|parameter| parameter.optional)
                        })
                        .cloned()
                        .or_else(|| declare_signatures.iter().find(|signature| signature.method_sub_signature.parameters.len() >= arg_count).cloned());
                }
                if let Some(mut signature) = chosen_signature {
                    signature.declaring_class_sig_id = default_class.get_class_sig_id();
                    signature.declaring_class_temp_sig_id = None;
                    let (fn_id, fn_temp) = reg.route_method_signature(&signature);
                    let invoke = InvokeExprData {
                        signature: Some(signature),
                        method_name: Some(method_name.clone()),
                        method_sig_id: fn_id,
                        temp_method_sig_id: fn_temp,
                        args: args.arg_values.clone(),
                        real_generic_type_ids: args.real_generic_type_ids.clone().map(Box::new),
                        instantiated_type_id: None,
                        spread_flags: args.spread_flags.clone().map(Box::new),
                    };
                    let v = arena.add_value(ValueData::StaticInvokeExpr { invoke });
                    return (v, vec![invoke_position]);
                }
            }
            if let Some(target) = self.resolve_namespace_member_class(reg, &base_name, &method_name) {
                if let Some(ctor) = target
                    .get_method_with_name(reg, crate::common::ts_const::CONSTRUCTOR_NAME)
                    .and_then(|method| method.get_signature(reg).cloned())
                {
                    let (ctor_id, ctor_temp) = reg.route_method_signature(&ctor);
                    let invoke = InvokeExprData {
                        signature: Some(ctor.clone()),
                        method_name: Some(crate::common::ts_const::CONSTRUCTOR_NAME.to_string()),
                        method_sig_id: ctor_id,
                        temp_method_sig_id: ctor_temp,
                        args: args.arg_values.clone(),
                        real_generic_type_ids: args.real_generic_type_ids.clone().map(Box::new),
                        instantiated_type_id: None,
                        spread_flags: args.spread_flags.clone().map(Box::new),
                    };
                    let v = arena.add_value(ValueData::InstanceInvokeExpr { base: base_local, invoke });
                    let mut pos = vec![invoke_position];
                    pos.extend(base_positions);
                    return (v, pos);
                }
            }
            let static_target = msig.declaring_class_sig_id > 0
                && reg
                    .class_sig_canonicalizer
                    .get_model(msig.declaring_class_sig_id as usize)
                    .map(|class| class.is_default_ark_class(reg))
                    .unwrap_or(false);
            if static_target {
                let v = arena.add_value(ValueData::StaticInvokeExpr { invoke });
                return (v, vec![invoke_position]);
            }
            let v = arena.add_value(ValueData::InstanceInvokeExpr { base: base_local, invoke });
            let mut pos = vec![invoke_position];
            pos.extend(base_positions);
            (v, pos)
        };
        positions.extend(args.arg_positions.iter().copied());
        (invoke_expr, positions)
    }

    fn element_access_callee_to_invoke(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        ast: &Arena,
        ea_node: NodeId,
        args: &CallArgs,
        invoke_position: FullPosition,
        text: &[u16],
        stmts: &mut Vec<StmtId>,
    ) -> (ValueId, Vec<FullPosition>) {
        let n = ast.get(ea_node);
        let expression = n.node_field("expression").unwrap();
        let argument = n.node_field("argumentExpression").unwrap();
        let base_inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        stmts.extend(base_inner.stmts);
        let mut base_local = base_inner.value;
        let mut base_positions = base_inner.positions;
        let is_simple_local = matches!(arena.value(base_local), ValueData::Local(_)) && !more_than_one_address(arena.value(base_local));
        if !is_simple_local {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, base_local, &base_positions, stmts);
            base_local = v;
            base_positions = p;
        }
        let base_type_id = match arena.value(base_local) {
            ValueData::Local(l) => l.type_id,
            _ => 0,
        };
        let is_array_or_string = matches!(reg.type_canonicalizer.get(base_type_id), Some(TypeData::Array { .. }) | Some(TypeData::String));
        let method_name = if is_array_or_string {
            // The TS transformer materialises the index argument (consuming a temp id) and then drops
            // the assignment for Array/String callees. Keeping the counter step keeps temp ids aligned.
            let arg_inner = self.ts_node_to_value_and_stmts(arena, reg, ast, argument, text);
            stmts.extend(arg_inner.stmts);
            if more_than_one_address(arena.value(arg_inner.value)) {
                self.generate_assign_stmt_for_value_into(arena, arg_inner.value, &arg_inner.positions, stmts);
                stmts.pop();
            }
            get_text(ast, argument, text)
        } else {
            let arg_inner = self.ts_node_to_value_and_stmts(arena, reg, ast, argument, text);
            stmts.extend(arg_inner.stmts);
            let str_id = reg.string_type_id();
            arena.value_to_string(reg, arg_inner.value, str_id)
        };
        let sub = MethodSubSignature::new(&method_name, Vec::new(), reg.unknown_type_id(), false);
        let msig = MethodSignature::new(0, sub, None);
        let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&msig);
        let invoke = InvokeExprData {
            signature: None,
            method_name: Some(method_name.clone()),
            method_sig_id,
            temp_method_sig_id,
            args: args.arg_values.clone(),
            real_generic_type_ids: args.real_generic_type_ids.clone().map(Box::new),
            instantiated_type_id: None,
            spread_flags: args.spread_flags.clone().map(Box::new),
        };
        let v = arena.add_value(ValueData::InstanceInvokeExpr { base: base_local, invoke });
        let mut positions = vec![invoke_position];
        positions.extend(base_positions);
        positions.extend(args.arg_positions.iter().copied());
        (v, positions)
    }

    pub(crate) fn undefined_const(&self, arena: &mut IrArena, reg: &mut Registry) -> ValueId {
        arena.add_value(ValueData::Constant(Constant::new("undefined", reg.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false))))
    }

    pub fn resolve_type_node(&self, arena: &IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> u32 {
        if ast.get(node).kind == 150 {
            return reg.unknown_type_id();
        }
        if ast.get(node).kind == 183 {
            if let Some(type_name) = ast.get(node).node_field("typeName") {
                let tn = ast.get(type_name);
                if tn.kind == 79 {
                    let name = tn.str_field("escapedText").unwrap_or("");
                    if name != crate::common::type_inference::BUILTIN_OBJECT && !self.alias_map.contains_key(name) {
                        if let Some(&local) = self.locals.get(name) {
                            return value_type_id(arena, local);
                        }
                    }
                }
            }
        }
        let mut ctx = TypeBuildContext::method(&[], &[]).with_alias_map(&self.alias_map).with_object_as_unknown(true);
        if let Some(cls) = self.declaring_class.as_ref() {
            ctx = ctx
                .with_class_sig_id(cls.get_class_sig_id())
                .with_declaring(cls.get_declaring_file_id(), cls.get_declaring_namespace_sig_id());
        }
        ts_node2_type(reg, ast, node, text, &ctx, None)
    }

    pub fn prefix_unary_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let operand = n.node_field("operand").unwrap();
        let op_kind = n.int_field("operator").unwrap_or(0) as u16;
        let mut stmts = Vec::new();
        let origin = self.ts_node_to_value_and_stmts(arena, reg, ast, operand, text);
        stmts.extend(origin.stmts.clone());
        let (operand_value, operand_positions) = if more_than_one_address(arena.value(origin.value)) {
            self.generate_assign_stmt_for_value_into(arena, origin.value, &origin.positions, &mut stmts)
        } else {
            (origin.value, origin.positions.clone())
        };
        let prefix_position = self.node_position(ast, node, text);
        if op_kind == 45 || op_kind == 46 {
            let binary_operator = if op_kind == 45 {
                crate::base::operators::normal_binary_operator::ADDITION
            } else {
                crate::base::operators::normal_binary_operator::SUBTRACTION
            };
            let one = arena.add_value(ValueData::Constant(Constant::number("1", reg.number_type_id())));
            let binop = BinopExprData {
                op1: operand_value,
                op2: one,
                operator: binary_operator.to_string(),
                type_id: reg.unknown_type_id(),
            };
            let binop_expr = arena.add_value(ValueData::NormalBinopExpr { binop });
            stmts.push(arena.add_stmt(StmtKind::Assign {
                left: operand_value,
                right: binop_expr,
            }));
            if operand_value != origin.value {
                stmts.push(arena.add_stmt(StmtKind::Assign {
                    left: origin.value,
                    right: operand_value,
                }));
            }
            return ValueAndStmts {
                value: origin.value,
                positions: origin.positions.clone(),
                stmts,
            };
        }
        if op_kind == 39 {
            return ValueAndStmts {
                value: operand_value,
                positions: operand_positions,
                stmts,
            };
        }
        match token_to_unary_operator(op_kind) {
            Some(op) => {
                let op_str = op.to_string();
                let type_id = value_type_id_with_reg(arena, reg, origin.value);
                let unop = arena.add_value(ValueData::UnopExpr {
                    op: operand_value,
                    operator: op_str,
                    type_id,
                });
                let mut positions = vec![prefix_position];
                positions.extend(operand_positions);
                ValueAndStmts { value: unop, positions, stmts }
            }
            None => {
                let v = self.undefined_const(arena, reg);
                ValueAndStmts {
                    value: v,
                    positions: vec![FullPosition::DEFAULT],
                    stmts,
                }
            }
        }
    }

    fn generate_assignment_for_postfix_operator(
        &mut self,
        arena: &mut IrArena,
        ast: &Arena,
        node: NodeId,
        origin_operand_value: ValueId,
        origin_operand_positions: &[FullPosition],
        stmts: &mut Vec<StmtId>,
    ) -> Option<ValueId> {
        let mut parent = ast.get(node).parent;
        let mut parent_child = node;
        while let Some(p) = parent {
            if ast.get(p).kind == 217 {
                parent_child = p;
                parent = ast.get(p).parent;
            } else {
                break;
            }
        }
        let mut should_skip_assignment = false;
        if let Some(p) = parent {
            let pkind = ast.get(p).kind;
            if pkind == 245 {
                should_skip_assignment = true;
            }
            if pkind == 249 && ast.get(p).node_field("condition") != Some(parent_child) {
                should_skip_assignment = true;
            }
        }
        if !should_skip_assignment {
            let (temp_value, _) = self.generate_assign_stmt_for_value_into(arena, origin_operand_value, origin_operand_positions, stmts);
            return Some(temp_value);
        }
        None
    }

    pub fn postfix_unary_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let operand = ast.get(node).node_field("operand").unwrap();
        let op_kind = ast.get(node).int_field("operator").unwrap_or(0) as u16;
        let mut stmts = Vec::new();
        let origin = self.ts_node_to_value_and_stmts(arena, reg, ast, operand, text);
        stmts.extend(origin.stmts.clone());
        let (operand_value, operand_positions) = if more_than_one_address(arena.value(origin.value)) {
            self.generate_assign_stmt_for_value_into(arena, origin.value, &origin.positions, &mut stmts)
        } else {
            (origin.value, origin.positions.clone())
        };
        let _ = operand_positions;
        if op_kind == 45 || op_kind == 46 {
            let mut return_value = self.generate_assignment_for_postfix_operator(arena, ast, node, origin.value, &origin.positions, &mut stmts);
            let binary_operator = if op_kind == 45 {
                crate::base::operators::normal_binary_operator::ADDITION
            } else {
                crate::base::operators::normal_binary_operator::SUBTRACTION
            };
            let one = arena.add_value(ValueData::Constant(Constant::number("1", reg.number_type_id())));
            let binop = BinopExprData {
                op1: operand_value,
                op2: one,
                operator: binary_operator.to_string(),
                type_id: reg.unknown_type_id(),
            };
            let binop_expr = arena.add_value(ValueData::NormalBinopExpr { binop });
            stmts.push(arena.add_stmt(StmtKind::Assign {
                left: operand_value,
                right: binop_expr,
            }));
            if operand_value != origin.value {
                stmts.push(arena.add_stmt(StmtKind::Assign {
                    left: origin.value,
                    right: operand_value,
                }));
            }
            if return_value.is_none() {
                return_value = Some(origin.value);
            }
            return ValueAndStmts {
                value: return_value.unwrap(),
                positions: origin.positions.clone(),
                stmts,
            };
        }
        let v = self.undefined_const(arena, reg);
        ValueAndStmts {
            value: v,
            positions: vec![FullPosition::DEFAULT],
            stmts,
        }
    }

    pub fn conditional_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        if self.in_builder_method {
            return self.builder_conditional_expression_to_value_and_stmts(arena, reg, ast, node, text);
        }
        let mut stmts = Vec::new();
        let index = self.conditional_operator_no;
        self.conditional_operator_no += 1;
        let condition = ast.get(node).node_field("condition").unwrap();
        let cond_result = self.condition_to_value_and_stmts(arena, reg, ast, condition, text);
        stmts.extend(cond_result.stmts);
        stmts.push(arena.add_stmt(StmtKind::If { condition_expr: cond_result.value }));
        stmts.push(arena.add_stmt(StmtKind::Dummy {
            marker: format!("{}{}", crate::common::ir_transformer::DUMMY_CONDITIONAL_OPERATOR_IF_TRUE_STMT, index),
        }));
        let when_true = ast.get(node).node_field("whenTrue").unwrap();
        let true_result = self.ts_node_to_value_and_stmts(arena, reg, ast, when_true, text);
        stmts.extend(true_result.stmts);
        let result_local = self.generate_temp_local(arena, reg.unknown_type_id());
        let result_position = true_result.positions.first().copied().unwrap_or(FullPosition::DEFAULT);
        stmts.push(arena.add_stmt(StmtKind::Assign {
            left: result_local,
            right: true_result.value,
        }));
        stmts.push(arena.add_stmt(StmtKind::Dummy {
            marker: format!("{}{}", crate::common::ir_transformer::DUMMY_CONDITIONAL_OPERATOR_IF_FALSE_STMT, index),
        }));
        let when_false = ast.get(node).node_field("whenFalse").unwrap();
        let false_result = self.ts_node_to_value_and_stmts(arena, reg, ast, when_false, text);
        stmts.extend(false_result.stmts);
        stmts.push(arena.add_stmt(StmtKind::Assign {
            left: result_local,
            right: false_result.value,
        }));
        let false_type = value_type_id_with_reg(arena, reg, false_result.value);
        if let ValueData::Local(local) = arena.value_mut(result_local) {
            if local.type_id == 0 {
                local.type_id = false_type;
            }
        }
        stmts.push(arena.add_stmt(StmtKind::Dummy {
            marker: format!("{}{}", crate::common::ir_transformer::DUMMY_CONDITIONAL_OPERATOR_END_STMT, index),
        }));
        ValueAndStmts {
            value: result_local,
            positions: vec![result_position],
            stmts,
        }
    }

    fn builder_conditional_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let mut stmts = Vec::new();
        let condition = ast.get(node).node_field("condition").unwrap();
        let cond_result = self.condition_to_value_and_stmts(arena, reg, ast, condition, text);
        stmts.extend(cond_result.stmts);
        let (condition_local, condition_positions) = self.generate_assign_stmt_for_value_into(arena, cond_result.value, &cond_result.positions, &mut stmts);
        let position = condition_positions.first().copied().unwrap_or(FullPosition::DEFAULT);
        let (_, create_stmts) = self.generate_component_creation_stmts(arena, reg, crate::model::builder::ark_signature_builder::COMPONENT_IF, &[condition_local], &[position], position);
        stmts.extend(create_stmts);
        stmts.push(self.generate_builder_if_branch(arena, reg, 0));
        let when_true = ast.get(node).node_field("whenTrue").unwrap();
        let true_result = self.ts_node_to_value_and_stmts(arena, reg, ast, when_true, text);
        stmts.extend(true_result.stmts);
        let result_local = self.generate_temp_local(arena, reg.unknown_type_id());
        let result_position = true_result.positions.first().copied().unwrap_or(FullPosition::DEFAULT);
        stmts.push(arena.add_stmt(StmtKind::Assign {
            left: result_local,
            right: true_result.value,
        }));
        stmts.push(self.generate_builder_if_branch(arena, reg, 1));
        let when_false = ast.get(node).node_field("whenFalse").unwrap();
        let false_result = self.ts_node_to_value_and_stmts(arena, reg, ast, when_false, text);
        stmts.extend(false_result.stmts);
        stmts.push(arena.add_stmt(StmtKind::Assign {
            left: result_local,
            right: false_result.value,
        }));
        let false_type = value_type_id_with_reg(arena, reg, false_result.value);
        if let ValueData::Local(local) = arena.value_mut(result_local) {
            if local.type_id == 0 {
                local.type_id = false_type;
            }
        }
        stmts.push(self.generate_component_pop_stmt(arena, reg, crate::model::builder::ark_signature_builder::COMPONENT_IF));
        ValueAndStmts {
            value: result_local,
            positions: vec![result_position],
            stmts,
        }
    }

    pub fn await_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let expression = ast.get(node).node_field("expression").unwrap();
        let mut stmts = Vec::new();
        let inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        stmts.extend(inner.stmts);
        let (promise_value, promise_positions) = if more_than_one_address(arena.value(inner.value)) {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, inner.value, &inner.positions, &mut stmts);
            let promise_type_id = value_type_id_with_reg(arena, reg, inner.value);
            if let ValueData::Local(l) = arena.value_mut(v) {
                l.type_id = promise_type_id;
            }
            (v, p)
        } else {
            (inner.value, inner.positions)
        };
        let await_expr = arena.add_value(ValueData::AwaitExpr { promise: promise_value });
        let mut positions = vec![self.node_position(ast, node, text)];
        positions.extend(promise_positions);
        ValueAndStmts { value: await_expr, positions, stmts }
    }

    pub fn yield_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let mut stmts = Vec::new();
        let (yield_value, yield_positions) = match ast.get(node).node_field("expression") {
            Some(expression) => {
                let inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
                stmts.extend(inner.stmts);
                (inner.value, inner.positions)
            }
            None => (self.undefined_const(arena, reg), vec![FullPosition::DEFAULT]),
        };
        let yield_expr = arena.add_value(ValueData::YieldExpr { yield_value });
        let mut positions = vec![self.node_position(ast, node, text)];
        positions.extend(yield_positions);
        ValueAndStmts { value: yield_expr, positions, stmts }
    }

    pub fn delete_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let expression = ast.get(node).node_field("expression").unwrap();
        let inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        let delete_expr = arena.add_value(ValueData::DeleteExpr { field: inner.value });
        let mut positions = vec![self.node_position(ast, node, text)];
        positions.extend(inner.positions);
        ValueAndStmts {
            value: delete_expr,
            positions,
            stmts: inner.stmts,
        }
    }

    pub fn void_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let expression = ast.get(node).node_field("expression").unwrap();
        let mut stmts = Vec::new();
        let inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        stmts.extend(inner.stmts);
        self.generate_assign_stmt_for_value_into(arena, inner.value, &inner.positions, &mut stmts);
        let v = self.undefined_const(arena, reg);
        ValueAndStmts {
            value: v,
            positions: vec![FullPosition::DEFAULT],
            stmts,
        }
    }

    pub fn type_of_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let expression = ast.get(node).node_field("expression").unwrap();
        let inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        let type_of_expr = arena.add_value(ValueData::TypeOfExpr { op: inner.value });
        let mut positions = vec![self.node_position(ast, node, text)];
        positions.extend(inner.positions);
        ValueAndStmts {
            value: type_of_expr,
            positions,
            stmts: inner.stmts,
        }
    }

    pub fn as_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], materialize: bool) -> ValueAndStmts {
        let n = ast.get(node);
        let expression = n.node_field("expression").unwrap();
        let type_node = n.node_field("type").unwrap();
        let mut stmts = Vec::new();
        let inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        stmts.extend(inner.stmts);
        let (expr_value, expr_positions) = if materialize && more_than_one_address(arena.value(inner.value)) {
            self.generate_assign_stmt_for_value_into(arena, inner.value, &inner.positions, &mut stmts)
        } else {
            (inner.value, inner.positions)
        };
        let type_id = self.resolve_type_node(arena, reg, ast, type_node, text);
        let cast_expr = arena.add_value(ValueData::CastExpr { op: expr_value, type_id });
        let mut positions = vec![self.node_position(ast, node, text)];
        positions.extend(expr_positions);
        ValueAndStmts { value: cast_expr, positions, stmts }
    }

    fn new_array_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let mut base_type_id = reg.unknown_type_id();
        let type_args = n.nodes_field("typeArguments");
        if !type_args.is_empty() {
            let arg_type_id = self.resolve_type_node(arena, reg, ast, type_args[0], text);
            if arg_type_id != reg.any_type_id() && arg_type_id != reg.unknown_type_id() {
                base_type_id = arg_type_id;
            }
        }
        let mut stmts = Vec::new();
        let argument_nodes = n.nodes_field("arguments");
        let args = self.parse_arguments(arena, reg, ast, &argument_nodes, text, &mut stmts);
        let arg_values = args.arg_values;
        let arg_positions = args.arg_positions;
        let arguments_length = arg_values.len();
        let mut array_length_value = arena.add_value(ValueData::Constant(Constant::number(&arguments_length.to_string(), reg.number_type_id())));
        let mut array_length = arguments_length;
        if arguments_length == 1 {
            let first_arg_type_id = value_type_id(arena, arg_values[0]);
            if first_arg_type_id == reg.number_type_id() || first_arg_type_id == reg.unknown_type_id() {
                array_length_value = arg_values[0];
                array_length = 0;
            }
        }
        if base_type_id == reg.unknown_type_id() {
            if arguments_length > 1 {
                let first_arg_type_id = value_type_id(arena, arg_values[0]);
                if first_arg_type_id != reg.unknown_type_id() {
                    base_type_id = first_arg_type_id;
                }
            } else {
                base_type_id = reg.any_type_id();
            }
        }
        let new_array_position = self.node_position(ast, node, text);
        self.generate_array_expr_and_stmts(
            arena,
            reg,
            base_type_id,
            array_length_value,
            array_length,
            &arg_values,
            &arg_positions,
            stmts,
            new_array_position,
            false,
        )
    }

    fn builtin_constructor_signature(reg: &Registry, class_name: &str) -> Option<ClassSignature> {
        let constructor_name = format!("{class_name}Constructor");
        match crate::sdk::get_sdk_global(reg, &constructor_name) {
            Some(crate::common::registry::SdkGlobal::Class(class_id)) => reg.class_sig_canonicalizer.get(class_id as usize),
            _ => None,
        }
    }

    fn find_namespace_static_field(reg: &mut Registry, namespace_name: &str, member: &str) -> Option<FieldSignature> {
        let count = reg.namespace_sig_canonicalizer.size();
        for id in 0..count {
            let Some(namespace_sig) = reg.namespace_sig_canonicalizer.get(id) else {
                continue;
            };
            if namespace_sig.namespace_name != namespace_name {
                continue;
            }
            let Some(namespace) = reg.namespace_sig_canonicalizer.get_model(id).cloned() else {
                continue;
            };
            let Some(default_class) = reg.class_sig_canonicalizer.get_model(namespace.default_class_sig_id.max(0) as usize).cloned() else {
                continue;
            };
            let Some(field) = default_class.get_static_field_with_name(reg, member) else {
                continue;
            };
            let signature = field.get_signature(reg).clone();
            if signature.static_flag {
                return Some(signature);
            }
        }
        None
    }

    fn find_namespace_member_construct_signature(reg: &mut Registry, qualified: &str) -> Option<MethodSignature> {
        let (namespace_name, member) = qualified.rsplit_once('.')?;
        let count = reg.namespace_sig_canonicalizer.size();
        for id in 0..count {
            let Some(namespace_sig) = reg.namespace_sig_canonicalizer.get(id) else {
                continue;
            };
            if namespace_sig.namespace_name != namespace_name {
                continue;
            }
            let Some(namespace) = reg.namespace_sig_canonicalizer.get_model(id).cloned() else {
                continue;
            };
            let Some(default_class) = reg.class_sig_canonicalizer.get_model(namespace.default_class_sig_id.max(0) as usize).cloned() else {
                continue;
            };
            let Some(field) = default_class.get_static_field_with_name(reg, member) else {
                continue;
            };
            let field_type_id = field.get_type_id(reg);
            let Some(TypeData::Class { class_sig_id, .. }) = reg.type_canonicalizer.get(field_type_id) else {
                continue;
            };
            let Some(type_class) = reg.class_sig_canonicalizer.get_model(class_sig_id.max(0) as usize) else {
                continue;
            };
            let Some(method) = type_class.get_method_with_name(reg, "construct-signature") else {
                continue;
            };
            if let Some(signature) = method.get_signature(reg) {
                return Some(signature.clone());
            }
        }
        None
    }

    pub fn new_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let expression = n.node_field("expression").unwrap();
        let class_name = if ast.get(expression).kind == 232 {
            match ast.get(expression).node_field("name") {
                Some(name_node) => ast.get(name_node).str_field("escapedText").unwrap_or("").to_string(),
                None => get_text(ast, expression, text),
            }
        } else {
            get_text(ast, expression, text)
        };
        if class_name == crate::common::type_inference::BUILTIN_ARRAY {
            return self.new_array_expression_to_value_and_stmts(arena, reg, ast, node, text);
        }
        if ast.get(expression).kind == 232 {
            let class_result = self.class_expression_to_value_and_stmts(arena, reg, ast, expression, text);
            let class_type_id = value_type_id_with_reg(arena, reg, class_result.value);
            let mut stmts = class_result.stmts;
            let new_expr = arena.add_value(ValueData::NewExpr { class_type_id });
            let position = self.node_position(ast, node, text);
            let (new_local, new_positions) = self.generate_assign_stmt_for_value_into(arena, new_expr, &[position], &mut stmts);
            let ctor_sub = MethodSubSignature::new(crate::common::ts_const::CONSTRUCTOR_NAME, Vec::new(), reg.unknown_type_id(), false);
            let (class_sig_id, class_temp_id) = match reg.type_canonicalizer.get(class_type_id) {
                Some(TypeData::Class { class_sig_id, temp_sig_id, .. }) => (class_sig_id, temp_sig_id),
                _ => (-1, None),
            };
            let declared_ctor = reg
                .class_sig_canonicalizer
                .get_model(class_sig_id.max(0) as usize)
                .and_then(|class| class.get_method_with_name(reg, crate::common::ts_const::CONSTRUCTOR_NAME))
                .and_then(|method| method.get_signature(reg).cloned());
            let ctor_sig = declared_ctor.unwrap_or_else(|| MethodSignature::new(class_sig_id, ctor_sub, class_temp_id));
            let (ctor_id, ctor_temp) = reg.route_method_signature(&ctor_sig);
            let ctor_invoke = arena.add_value(ValueData::InstanceInvokeExpr {
                base: new_local,
                invoke: InvokeExprData {
                    signature: Some(ctor_sig),
                    method_name: Some(crate::common::ts_const::CONSTRUCTOR_NAME.to_string()),
                    method_sig_id: ctor_id,
                    temp_method_sig_id: ctor_temp,
                    args: Vec::new(),
                    real_generic_type_ids: None,
                    instantiated_type_id: None,
                    spread_flags: None,
                },
            });
            stmts.push(arena.add_stmt(StmtKind::Assign { left: new_local, right: ctor_invoke }));
            let mut positions = vec![position];
            positions.extend(new_positions);
            return ValueAndStmts { value: new_local, positions, stmts };
        }
        let mut stmts = Vec::new();
        let real_generic_type_ids: Option<Vec<u32>> = if n.field("typeArguments").is_some() {
            Some(n.nodes_field("typeArguments").iter().map(|&ta| self.resolve_type_node(arena, reg, ast, ta, text)).collect())
        } else {
            None
        };
        let is_object = class_name == crate::common::type_inference::BUILTIN_OBJECT;
        let declaring_file_id = self.declaring_class.as_ref().map(|class| class.get_declaring_file_id()).unwrap_or(0);
        let declaring_namespace_id = self.declaring_class.as_ref().and_then(|class| class.get_declaring_namespace_sig_id());
        let sdk_class_sig = match crate::sdk::get_sdk_global(reg, &class_name) {
            Some(crate::common::registry::SdkGlobal::Class(class_id)) => reg.class_sig_canonicalizer.get(class_id as usize),
            _ => class_name
                .rsplit('.')
                .next()
                .filter(|segment| *segment != class_name)
                .and_then(|segment| match crate::sdk::get_sdk_global(reg, segment) {
                    Some(crate::common::registry::SdkGlobal::Class(class_id)) => reg.class_sig_canonicalizer.get(class_id as usize),
                    _ => None,
                }),
        };
        let nested_class_name = self.declaring_class.as_ref().and_then(|class| {
            self.declaring_method_name
                .as_ref()
                .map(|method| format!("{}{}{}-{}", class_name, crate::common::consts::ANONYMOUS_CLASS_DELIMITER, class.get_name(reg), method))
        });
        let nested_class_sig = nested_class_name
            .as_deref()
            .and_then(|name| find_class_signature_by_name(reg, name))
            .or_else(|| find_class_signature_by_prefix(reg, &format!("{}{}", class_name, crate::common::consts::ANONYMOUS_CLASS_DELIMITER)));
        let local_class_sig = self.locals.get(&class_name).and_then(|value_id| match arena.value(*value_id) {
            ValueData::Local(local) => match reg.type_canonicalizer.get(local.type_id) {
                Some(TypeData::Class { class_sig_id, temp_sig_id, .. }) => {
                    if class_sig_id > 0 {
                        reg.class_sig_canonicalizer.get(class_sig_id as usize)
                    } else {
                        temp_sig_id.and_then(|id| reg.temp_class_sig_canonicalizer.get(id as usize))
                    }
                }
                _ => None,
            },
            _ => None,
        });
        let local_namespace_sig = if class_name.contains('.') {
            let mut segments: Vec<&str> = class_name.split('.').collect();
            let member = segments.pop().unwrap_or("");
            let mut parent: Option<i32> = None;
            let mut found_namespace = None;
            for segment in segments {
                let mut next = None;
                for id in 0..reg.namespace_sig_canonicalizer.size() {
                    let Some(namespace) = reg.namespace_sig_canonicalizer.get_model(id) else {
                        continue;
                    };
                    if namespace.declaring_file_id != declaring_file_id || namespace.get_name(reg) != segment {
                        continue;
                    }
                    if namespace.declaring_namespace_sig_id != parent {
                        continue;
                    }
                    next = Some(id as i32);
                    break;
                }
                found_namespace = next;
                parent = next;
                if found_namespace.is_none() {
                    break;
                }
            }
            found_namespace.and_then(|id| reg.namespace_sig_canonicalizer.get_model(id as usize)).and_then(|namespace| {
                namespace
                    .get_classes(reg)
                    .into_iter()
                    .find(|class| class.get_name(reg) == member)
                    .and_then(|class| reg.class_sig_canonicalizer.get(class.get_class_sig_id() as usize))
            })
        } else {
            None
        };
        let namespace_member_sig = class_name.split_once('.').and_then(|(alias, member)| {
            self.resolve_namespace_member_class(reg, alias, member)
                .and_then(|class| reg.class_sig_canonicalizer.get(class.get_class_sig_id() as usize))
        });
        let class_sig = if is_object {
            crate::common::type_inference::builtin_class_signature(crate::common::type_inference::BUILTIN_OBJECT)
        } else if let Some(signature) = sdk_class_sig {
            signature
        } else if let Some(signature) = local_class_sig {
            signature
        } else if let Some(signature) = nested_class_sig {
            signature
        } else if let Some(signature) = local_namespace_sig {
            signature
        } else if let Some(signature) = namespace_member_sig {
            signature
        } else if let Some(imported) = self.resolve_imported_class(reg, &class_name) {
            reg.class_sig_canonicalizer
                .get(imported.get_class_sig_id() as usize)
                .unwrap_or_else(|| ClassSignature::new(&class_name, 0, None))
        } else if let Some(signature) = find_class_signature_scoped(reg, &class_name, declaring_file_id, declaring_namespace_id) {
            signature
        } else {
            ClassSignature::new(&class_name, 0, None)
        };
        let class_type_id = if is_object {
            reg.builtin_class_type_id(crate::common::type_inference::BUILTIN_OBJECT)
        } else {
            reg.class_type_id(&class_sig, real_generic_type_ids)
        };
        let class_sig_id = reg.class_sig_canonicalizer.get_or_create_id(&class_sig) as i32;
        let temp_sig_id = None;
        let new_expr = arena.add_value(ValueData::NewExpr { class_type_id });
        let new_position = self.node_position(ast, node, text);
        let (new_local, new_local_positions) = self.generate_assign_stmt_for_value_into(arena, new_expr, &[new_position], &mut stmts);
        let ctor_class_name = format!("{class_name}Constructor");
        let ctor_class_sig = match crate::sdk::get_sdk_global(reg, &ctor_class_name) {
            Some(crate::common::registry::SdkGlobal::Class(class_id)) => reg.class_sig_canonicalizer.get(class_id as usize),
            _ => None,
        };
        let ctor_base_sig = if class_sig.class_name != class_name {
            find_class_signature_by_name(reg, &class_name).unwrap_or_else(|| class_sig.clone())
        } else {
            class_sig.clone()
        };
        let (class_sig_id, temp_sig_id) = if ctor_base_sig.class_name != class_sig.class_name {
            reg.route_class_signature(&ctor_base_sig)
        } else {
            (class_sig_id, temp_sig_id)
        };
        let (ctor_class_sig_id, ctor_temp_sig_id) = if let Some(signature) = ctor_class_sig {
            reg.route_class_signature(&signature)
        } else {
            (class_sig_id, temp_sig_id)
        };
        let ctor_sub = ArkSignatureBuilder::build_method_sub_signature_from_method_name(CONSTRUCTOR_NAME, false);
        let declared_ctor_sig = if ctor_class_sig_id >= 0 {
            let direct = reg
                .class_sig_canonicalizer
                .get_model(ctor_class_sig_id as usize)
                .and_then(|class| class.get_method_with_name(reg, "construct-signature").or_else(|| class.get_method_with_name(reg, "constructor")))
                .and_then(|method| method.get_signature(reg).cloned());
            direct.or_else(|| {
                let ctor_class_name = reg.class_sig_canonicalizer.get_model(ctor_class_sig_id as usize)?.get_name(reg);
                (0..reg.class_sig_canonicalizer.size()).find_map(|id| {
                    let class = reg.class_sig_canonicalizer.get_model(id)?;
                    if class.get_name(reg) != ctor_class_name {
                        return None;
                    }
                    class.get_method_with_name(reg, "construct-signature").and_then(|method| method.get_signature(reg).cloned())
                })
            })
        } else {
            None
        };
        let constructor_sig = declared_ctor_sig
            .or_else(|| Self::find_namespace_member_construct_signature(reg, &class_name))
            .unwrap_or_else(|| MethodSignature::new(ctor_class_sig_id, ctor_sub, ctor_temp_sig_id));
        let (mut method_sig_id, mut temp_method_sig_id) = reg.route_method_signature(&constructor_sig);
        let argument_nodes = n.nodes_field("arguments");
        let args = self.parse_arguments(arena, reg, ast, &argument_nodes, text, &mut stmts);
        let mut constructor_sig = constructor_sig;
        if class_name == "RegExp" && !args.arg_values.is_empty() {
            let mut sub = constructor_sig.method_sub_signature.clone();
            sub.parameters = args
                .arg_values
                .iter()
                .enumerate()
                .map(|(index, value)| crate::model::ark_signature::MethodParameter {
                    name: if index == 0 { "pattern" } else { "flags" }.to_string(),
                    type_id: crate::common::value_transformer::value_type_id_with_reg(arena, reg, *value),
                    optional: index > 0,
                    rest_flag: false,
                    obj_elements: Vec::new(),
                    array_elements: Vec::new(),
                })
                .collect();
            constructor_sig = MethodSignature::new(ctor_class_sig_id, sub, ctor_temp_sig_id);
            let routed = reg.route_method_signature(&constructor_sig);
            method_sig_id = routed.0;
            temp_method_sig_id = routed.1;
        }
        let invoke = InvokeExprData {
            signature: Some(constructor_sig.clone()),
            method_name: Some("constructor".to_string()),
            method_sig_id,
            temp_method_sig_id,
            args: args.arg_values.clone(),
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: args.spread_flags.clone().map(Box::new),
        };
        let instance_invoke = arena.add_value(ValueData::InstanceInvokeExpr { base: new_local, invoke });
        stmts.push(arena.add_stmt(StmtKind::Assign {
            left: new_local,
            right: instance_invoke,
        }));
        let mut positions = vec![new_local_positions[0], new_local_positions[0]];
        positions.extend(new_local_positions);
        positions.extend(args.arg_positions);
        ValueAndStmts { value: new_local, positions, stmts }
    }

    pub fn array_destructuring_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], is_const: bool) -> ValueAndStmts {
        let mut stmts = Vec::new();
        let array_temp = self.generate_temp_local(arena, reg.unknown_type_id());
        let whole_position = self.node_position(ast, node, text);
        let is_binding = ast.get(node).kind == 207;
        let elements = ast.get(node).nodes_field("elements");
        for (i, &element) in elements.iter().enumerate() {
            let ek = ast.get(element).kind;
            if ek == 233 {
                continue;
            }
            let is_spread = ek == 231;
            let is_rest_binding = ek == 208 && ast.get(element).node_field("dotDotDotToken").is_some();
            if is_spread || is_rest_binding {
                let node_inside_rest = if is_spread {
                    ast.get(element).node_field("expression").unwrap()
                } else {
                    ast.get(element).node_field("name").unwrap()
                };
                let inside_kind = ast.get(node_inside_rest).kind;
                let target_local;
                let mut stmts_inside_rest = Vec::new();
                if inside_kind == 207 || inside_kind == 209 {
                    let r = self.array_destructuring_to_value_and_stmts(arena, reg, ast, node_inside_rest, text, is_const);
                    target_local = r.value;
                    stmts_inside_rest = r.stmts;
                } else {
                    let element_name = get_text(ast, node_inside_rest, text);
                    target_local = if ek == 208 {
                        self.add_new_local(arena, &element_name, reg.unknown_type_id())
                    } else {
                        self.get_or_create_local(arena, reg, &element_name, reg.unknown_type_id())
                    };
                }
                let array_sig = crate::common::type_inference::builtin_class_signature(crate::common::type_inference::BUILTIN_ARRAY);
                let (array_sig_id, array_temp_id) = reg.route_class_signature(&array_sig);
                let slice_sub = MethodSubSignature::new("slice", Vec::new(), reg.unknown_type_id(), false);
                let slice_sig = MethodSignature::new(array_sig_id, slice_sub, array_temp_id);
                let (slice_sig_id, slice_temp_id) = reg.route_method_signature(&slice_sig);
                let index_value = arena.add_value(ValueData::Constant(Constant::number(&i.to_string(), reg.number_type_id())));
                let invoke = InvokeExprData {
                    signature: Some(slice_sig.clone()),
                    method_name: None,
                    method_sig_id: slice_sig_id,
                    temp_method_sig_id: slice_temp_id,
                    args: vec![index_value],
                    real_generic_type_ids: None,
                    instantiated_type_id: None,
                    spread_flags: None,
                };
                let slice_invoke = arena.add_value(ValueData::InstanceInvokeExpr { base: array_temp, invoke });
                stmts.push(arena.add_stmt(StmtKind::Assign {
                    left: target_local,
                    right: slice_invoke,
                }));
                stmts.extend(stmts_inside_rest);
            } else {
                let index_value = arena.add_value(ValueData::Constant(Constant::number(&i.to_string(), reg.number_type_id())));
                let array_ref = arena.add_value(ValueData::ArrayRef { base: array_temp, index: index_value });
                let item_name = get_text(ast, element, text);
                let target_local = if is_binding {
                    let l = self.add_new_local(arena, &item_name, reg.unknown_type_id());
                    if let ValueData::Local(ld) = arena.value_mut(l) {
                        ld.const_flag = is_const;
                    }
                    l
                } else {
                    self.get_or_create_local(arena, reg, &item_name, reg.unknown_type_id())
                };
                stmts.push(arena.add_stmt(StmtKind::Assign { left: target_local, right: array_ref }));
            }
        }
        ValueAndStmts {
            value: array_temp,
            positions: vec![whole_position],
            stmts,
        }
    }

    pub fn object_destructuring_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], is_const: bool) -> ValueAndStmts {
        let mut stmts = Vec::new();
        let object_temp = self.generate_temp_local(arena, reg.unknown_type_id());
        let left_position = self.node_position(ast, node, text);
        let is_binding = ast.get(node).kind == 206;
        let elements = if is_binding {
            ast.get(node).nodes_field("elements")
        } else {
            ast.get(node).nodes_field("properties")
        };
        for &element in &elements {
            let ek = ast.get(element).kind;
            let (field_name, target_name) = if ek == 208 {
                let name_node = ast.get(element).node_field("name").unwrap();
                let target = get_text(ast, name_node, text);
                let field = match ast.get(element).node_field("propertyName") {
                    Some(pn) => get_text(ast, pn, text),
                    None => target.clone(),
                };
                (field, target)
            } else if ek == 305 {
                let name_node = ast.get(element).node_field("name").unwrap();
                let init_node = ast.get(element).node_field("initializer").unwrap();
                (get_text(ast, name_node, text), get_text(ast, init_node, text))
            } else if ek == 306 {
                let name_node = ast.get(element).node_field("name").unwrap();
                let n = get_text(ast, name_node, text);
                (n.clone(), n)
            } else {
                continue;
            };
            let field_sig = FieldSignature::new_class(&field_name, 0, reg.unknown_type_id(), false, None);
            let (field_sig_id, temp_field_sig_id) = reg.route_field_signature(&field_sig);
            let field = FieldRefData {
                field_sig_id,
                temp_field_sig_id,
                real_generic_type_ids: None,
                instantiated_type_id: None,
            };
            let field_ref = arena.add_value(ValueData::InstanceFieldRef {
                base: object_temp,
                field,
                dynamic: false,
            });
            let target_local = if is_binding {
                let l = self.add_new_local(arena, &target_name, reg.unknown_type_id());
                if let ValueData::Local(ld) = arena.value_mut(l) {
                    ld.const_flag = is_const;
                }
                l
            } else {
                self.get_or_create_local(arena, reg, &target_name, reg.unknown_type_id())
            };
            stmts.push(arena.add_stmt(StmtKind::Assign { left: target_local, right: field_ref }));
        }
        ValueAndStmts {
            value: object_temp,
            positions: vec![left_position],
            stmts,
        }
    }

    pub fn assignment_to_value_and_stmts(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        ast: &Arena,
        left_node: NodeId,
        right_node: Option<NodeId>,
        text: &[u16],
        variable_def_flag: bool,
        is_const: bool,
        declaration_type_id: u32,
    ) -> ValueAndStmts {
        let left_kind = ast.get(left_node).kind;
        let destructuring = matches!(left_kind, 206 | 207 | 209 | 210);
        let left_result = match left_kind {
            207 | 209 => self.array_destructuring_to_value_and_stmts(arena, reg, ast, left_node, text, is_const),
            206 | 210 => self.object_destructuring_to_value_and_stmts(arena, reg, ast, left_node, text, is_const),
            79 => self.identifier_to_value_and_stmts(arena, reg, ast, left_node, text, variable_def_flag),
            _ => self.ts_node_to_value_and_stmts(arena, reg, ast, left_node, text),
        };
        if variable_def_flag {
            if let ValueData::Local(l) = arena.value_mut(left_result.value) {
                l.const_flag = is_const;
                l.type_id = declaration_type_id;
            }
        }
        let (mut right_value, mut right_positions, mut stmts) = match right_node {
            Some(rn) => {
                let rr = self.ts_node_to_value_and_stmts(arena, reg, ast, rn, text);
                (rr.value, rr.positions, rr.stmts)
            }
            None => (self.undefined_const(arena, reg), vec![FullPosition::DEFAULT], Vec::new()),
        };
        if more_than_one_address(arena.value(left_result.value)) && more_than_one_address(arena.value(right_value)) {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, right_value, &right_positions, &mut stmts);
            right_value = v;
            right_positions = p;
        }
        if matches!(arena.value(left_result.value), ValueData::Local(_)) {
            let left_type_id = match arena.value(left_result.value) {
                ValueData::Local(l) => l.type_id,
                _ => 0,
            };
            let right_type_id = value_type_id_with_reg(arena, reg, right_value);
            let unknown_id = reg.unknown_type_id();
            let undefined_id = reg.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false);
            let declared = if left_type_id == unknown_id && right_type_id != unknown_id && right_type_id != undefined_id {
                right_type_id
            } else {
                left_type_id
            };
            let unified = unify_declared_type_with_initializer(reg, declared, right_type_id);
            if unified != left_type_id {
                if let ValueData::Local(l) = arena.value_mut(left_result.value) {
                    l.type_id = unified;
                }
            }
            if let (Some(declared_sig_id), Some(actual_sig_id)) = (function_method_id_of_type(reg, declaration_type_id), function_method_id_of_type(reg, right_type_id)) {
                if declared_sig_id != actual_sig_id {
                    let declared_params = reg
                        .method_sig_canonicalizer
                        .get(declared_sig_id as usize)
                        .map(|signature| signature.method_sub_signature.parameters.clone())
                        .unwrap_or_default();
                    if !declared_params.is_empty() {
                        if let Some(actual) = reg.method_sig_canonicalizer.get_mut(actual_sig_id as usize) {
                            for (index, parameter) in actual.method_sub_signature.parameters.iter_mut().enumerate() {
                                if let Some(declared_parameter) = declared_params.get(index) {
                                    if parameter.type_id == unknown_id || parameter.type_id == 0 {
                                        parameter.type_id = declared_parameter.type_id;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if self.declaring_method_name.as_deref() == Some(crate::common::consts::DEFAULT_ARK_METHOD_NAME) {
                let unknown_id = reg.unknown_type_id();
                let name = match arena.value(left_result.value) {
                    ValueData::Local(l) => Some(l.name.clone()),
                    _ => None,
                };
                if let (Some(file_id), Some(name)) = (self.declaring_class.as_ref().map(|class| class.declaring_file_id), name) {
                    if unified != unknown_id && unified != 0 {
                        reg.file_scope_types.entry(file_id).or_default().insert(name, unified);
                    }
                }
            }
        }
        let assign_stmt = arena.add_stmt(StmtKind::Assign {
            left: left_result.value,
            right: right_value,
        });
        if variable_def_flag {
            if let Some(&p) = left_result.positions.first() {
                arena.stmt_mut(assign_stmt).common.origin_full_position = Some(p);
            }
        }
        if destructuring {
            stmts.push(assign_stmt);
            stmts.extend(left_result.stmts);
        } else {
            let mut ordered = Vec::with_capacity(left_result.stmts.len() + stmts.len() + 1);
            ordered.extend(left_result.stmts);
            ordered.extend(stmts);
            ordered.push(assign_stmt);
            stmts = ordered;
        }
        let _ = right_positions;
        ValueAndStmts {
            value: left_result.value,
            positions: left_result.positions,
            stmts,
        }
    }

    pub fn variable_declaration_list_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let is_const = ast.get(node).flags & 2 != 0;
        let mut stmts = Vec::new();
        for decl in ast.get(node).nodes_field("declarations") {
            let r = self.variable_declaration_to_value_and_stmts(arena, reg, ast, decl, text, is_const);
            stmts.extend(r.stmts);
        }
        let v = self.undefined_const(arena, reg);
        ValueAndStmts {
            value: v,
            positions: vec![FullPosition::DEFAULT],
            stmts,
        }
    }

    pub fn variable_declaration_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], is_const: bool) -> ValueAndStmts {
        let n = ast.get(node);
        let left_node = n.node_field("name").unwrap();
        let right_node = n.node_field("initializer");
        let declaration_type_id = match n.node_field("type") {
            Some(t) => self.resolve_type_node(arena, reg, ast, t, text),
            None => reg.unknown_type_id(),
        };
        self.assignment_to_value_and_stmts(arena, reg, ast, left_node, right_node, text, true, is_const, declaration_type_id)
    }

    pub fn compound_assignment_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let op_token = n.node_field("operatorToken").unwrap();
        let op_kind = ast.get(op_token).kind;
        let left = n.node_field("left").unwrap();
        let right = n.node_field("right").unwrap();
        let mut stmts = Vec::new();
        let left_orig = self.ts_node_to_value_and_stmts(arena, reg, ast, left, text);
        stmts.extend(left_orig.stmts);
        let is_field_ref = matches!(arena.value(left_orig.value), ValueData::InstanceFieldRef { .. } | ValueData::StaticFieldRef { .. });
        let (left_value, left_positions) = if is_field_ref {
            let temp = self.generate_temp_local(arena, reg.unknown_type_id());
            stmts.push(arena.add_stmt(StmtKind::Assign { left: temp, right: left_orig.value }));
            (temp, vec![left_orig.positions[0]])
        } else {
            (left_orig.value, left_orig.positions.clone())
        };
        let right_result = self.ts_node_to_single_address_value_and_stmts(arena, reg, ast, right, text);
        stmts.extend(right_result.stmts);
        if let Some(op) = compound_assignment_token_to_binary_operator(op_kind) {
            let binop = BinopExprData {
                op1: left_value,
                op2: right_result.value,
                operator: op.to_string(),
                type_id: reg.unknown_type_id(),
            };
            let expr_value = arena.add_value(ValueData::NormalBinopExpr { binop });
            let assign_target = if is_field_ref { left_orig.value } else { left_value };
            stmts.push(arena.add_stmt(StmtKind::Assign {
                left: assign_target,
                right: expr_value,
            }));
        }
        let _ = left_positions;
        ValueAndStmts {
            value: left_orig.value,
            positions: left_orig.positions,
            stmts,
        }
    }

    pub fn condition_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let mut stmts = Vec::new();
        let inner = self.ts_node_to_value_and_stmts(arena, reg, ast, node, text);
        stmts.extend(inner.stmts);
        let mut condition_value = inner.value;
        let mut condition_positions = inner.positions;
        if matches!(arena.value(condition_value), ValueData::ConditionExpr { .. }) {
            return ValueAndStmts {
                value: condition_value,
                positions: condition_positions,
                stmts,
            };
        }
        if more_than_one_address(arena.value(condition_value)) {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, condition_value, &condition_positions, &mut stmts);
            condition_value = v;
            condition_positions = p;
        }
        let zero = arena.add_value(ValueData::Constant(Constant::number("0", reg.number_type_id())));
        let binop = BinopExprData {
            op1: condition_value,
            op2: zero,
            operator: crate::base::operators::relational_binary_operator::INEQUALITY.to_string(),
            type_id: reg.unknown_type_id(),
        };
        let condition_expr = arena.add_value(ValueData::ConditionExpr { binop });
        let mut positions = vec![condition_positions[0]];
        positions.extend(condition_positions);
        positions.push(FullPosition::DEFAULT);
        ValueAndStmts {
            value: condition_expr,
            positions,
            stmts,
        }
    }

    pub fn array_literal_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let elements = ast.get(node).nodes_field("elements");
        let array_length = elements.len();
        let mut stmts = Vec::new();
        let mut element_values = Vec::new();
        let mut element_types = Vec::new();
        let mut element_positions = Vec::new();
        let mut first_spread_idx: i32 = -1;
        for (i, &elem) in elements.iter().enumerate() {
            if ast.get(elem).kind == 231 && first_spread_idx == -1 {
                first_spread_idx = i as i32;
            }
            let r = self.ts_node_to_single_address_value_and_stmts(arena, reg, ast, elem, text);
            stmts.extend(r.stmts);
            element_types.push(value_type_id_with_reg(arena, reg, r.value));
            element_values.push(r.value);
            element_positions.push(r.positions.first().copied().unwrap_or(FullPosition::DEFAULT));
        }
        let whole_position = self.node_position(ast, node, text);
        if first_spread_idx != -1 {
            let fs = first_spread_idx as usize;
            if fs == 0 {
                let method_name = if array_length == 1 { "slice" } else { "concat" };
                let args = if array_length == 1 { Vec::new() } else { element_values[1..].to_vec() };
                let (sig_id, temp_id) = self.build_array_method_signature(reg, method_name);
                let invoke = InvokeExprData {
                    signature: None,
                    method_name: None,
                    method_sig_id: sig_id,
                    temp_method_sig_id: temp_id,
                    args,
                    real_generic_type_ids: None,
                    instantiated_type_id: None,
                    spread_flags: None,
                };
                let invoke_expr = arena.add_value(ValueData::InstanceInvokeExpr { base: element_values[0], invoke });
                let mut positions = vec![whole_position];
                positions.extend(element_positions.iter().copied());
                return ValueAndStmts { value: invoke_expr, positions, stmts };
            }
            let begin = self.generate_array_expr_from_literal(arena, reg, &element_values, &element_types, &element_positions, whole_position, 0, fs, stmts);
            let (sig_id, temp_id) = self.build_array_method_signature(reg, "concat");
            let invoke = InvokeExprData {
                signature: None,
                method_name: None,
                method_sig_id: sig_id,
                temp_method_sig_id: temp_id,
                args: element_values[fs..].to_vec(),
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            };
            let invoke_expr = arena.add_value(ValueData::InstanceInvokeExpr { base: begin.value, invoke });
            let mut positions = vec![whole_position, begin.positions[0]];
            positions.extend(element_positions[fs..].iter().copied());
            return ValueAndStmts {
                value: invoke_expr,
                positions,
                stmts: begin.stmts,
            };
        }
        self.generate_array_expr_from_literal(arena, reg, &element_values, &element_types, &element_positions, whole_position, 0, array_length, stmts)
    }

    fn build_array_method_signature(&self, reg: &mut Registry, method_name: &str) -> (i32, Option<u32>) {
        if let Some(crate::common::registry::SdkGlobal::Class(cid)) = crate::sdk::get_sdk_global(reg, crate::common::type_inference::BUILTIN_ARRAY) {
            let sig_opt = {
                let cls = reg.class_sig_canonicalizer.get_model(cid as usize);
                cls.and_then(|c| c.get_method_with_name(reg, method_name)).and_then(|m| m.get_signature(reg).cloned())
            };
            if let Some(sig) = sig_opt {
                return reg.route_method_signature(&sig);
            }
        }
        let array_sig = crate::common::type_inference::builtin_class_signature(crate::common::type_inference::BUILTIN_ARRAY);
        let (array_sig_id, array_temp_id) = reg.route_class_signature(&array_sig);
        let sub = MethodSubSignature::new(method_name, Vec::new(), reg.unknown_type_id(), false);
        let sig = MethodSignature::new(array_sig_id, sub, array_temp_id);
        reg.route_method_signature(&sig)
    }

    fn generate_array_expr_from_literal(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        element_values: &[ValueId],
        element_types: &[u32],
        element_positions: &[FullPosition],
        whole_position: FullPosition,
        start: usize,
        end: usize,
        stmts: Vec<StmtId>,
    ) -> ValueAndStmts {
        let unknown_element = reg.unknown_type_id();
        let mut defines: std::collections::HashMap<ValueId, ValueId> = std::collections::HashMap::new();
        for &stmt_id in &stmts {
            if let StmtKind::Assign { left, right } = &arena.stmt(stmt_id).kind {
                if matches!(arena.value(*left), ValueData::Local(_)) {
                    defines.entry(*left).or_insert(*right);
                }
            }
        }
        let mut unique: Vec<u32> = Vec::new();
        for (offset, &t) in element_types[start..end].iter().enumerate() {
            let mut element_type = t;
            let mut value = element_values[start + offset];
            for _ in 0..4 {
                let Some(&next) = defines.get(&value) else {
                    break;
                };
                value = next;
            }
            if let ValueData::StaticFieldRef { field } = arena.value(value) {
                let class_id = if field.field_sig_id >= 0 {
                    reg.field_sig_canonicalizer.get(field.field_sig_id as usize).and_then(|signature| signature.declaring_class_sig_id)
                } else {
                    field
                        .temp_field_sig_id
                        .and_then(|id| reg.temp_field_sig_canonicalizer.get(id as usize))
                        .and_then(|signature| signature.declaring_class_sig_id)
                };
                if let Some(class_id) = class_id {
                    if let Some(class) = reg.class_sig_canonicalizer.get_model(class_id.max(0) as usize) {
                        if class.get_category() == crate::model::ark_class::class_category::ENUM {
                            element_type = unknown_element;
                        }
                    }
                }
            }
            if !unique.contains(&element_type) {
                unique.push(element_type);
            }
        }
        let base_type_id = if unique.is_empty() {
            reg.any_type_id()
        } else if unique.len() == 1 {
            unique[0]
        } else {
            let unknown = reg.unknown_type_id();
            reg.union_type_id(&unique, unknown)
        };
        let length = end - start;
        let length_value = arena.add_value(ValueData::Constant(Constant::number(&length.to_string(), reg.number_type_id())));
        self.generate_array_expr_and_stmts(
            arena,
            reg,
            base_type_id,
            length_value,
            length,
            &element_values[start..end],
            &element_positions[start..end],
            stmts,
            whole_position,
            true,
        )
    }

    fn generate_array_expr_and_stmts(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        base_type_id: u32,
        length_value: ValueId,
        array_length: usize,
        initializer_values: &[ValueId],
        _initializer_positions: &[FullPosition],
        mut stmts: Vec<StmtId>,
        new_array_position: FullPosition,
        from_literal: bool,
    ) -> ValueAndStmts {
        let new_array_expr = arena.add_value(ValueData::NewArrayExpr {
            base_type_id,
            size: length_value,
            from_literal,
        });
        let (array_local, array_local_positions) = self.generate_assign_stmt_for_value_into(arena, new_array_expr, &[new_array_position, FullPosition::DEFAULT], &mut stmts);
        let array_type = reg.array_type_id(base_type_id, 1, None);
        if let ValueData::Local(l) = arena.value_mut(array_local) {
            l.type_id = array_type;
        }
        for (i, &init) in initializer_values.iter().enumerate().take(array_length) {
            let index_value = arena.add_value(ValueData::Constant(Constant::number(&i.to_string(), reg.number_type_id())));
            let array_ref = arena.add_value(ValueData::ArrayRef {
                base: array_local,
                index: index_value,
            });
            stmts.push(arena.add_stmt(StmtKind::Assign { left: array_ref, right: init }));
        }
        ValueAndStmts {
            value: array_local,
            positions: array_local_positions,
            stmts,
        }
    }

    pub fn element_access_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let expression = n.node_field("expression").unwrap();
        let argument_expression = n.node_field("argumentExpression").unwrap();
        let base_inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        let mut stmts = base_inner.stmts;
        let mut base_value = base_inner.value;
        let mut base_positions = base_inner.positions;
        let mut base_type_id = value_type_id_with_reg(arena, reg, base_value);
        if base_type_id == 0 {
            if let ValueData::InstanceFieldRef { field, .. } = arena.value(base_value) {
                if let Some(field_type_id) = class_field_type_by_name(reg, field) {
                    base_type_id = field_type_id;
                }
            }
        }
        if !matches!(arena.value(base_value), ValueData::Local(_)) {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, base_value, &base_positions, &mut stmts);
            base_value = v;
            base_positions = p;
            if base_type_id != 0 {
                if let ValueData::Local(l) = arena.value_mut(base_value) {
                    if l.type_id == 0 {
                        l.type_id = base_type_id;
                    }
                }
            }
        }
        let arg_inner = self.ts_node_to_value_and_stmts(arena, reg, ast, argument_expression, text);
        stmts.extend(arg_inner.stmts);
        let mut argument_value = arg_inner.value;
        let mut arg_positions = arg_inner.positions;
        if more_than_one_address(arena.value(argument_value)) {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, argument_value, &arg_positions, &mut stmts);
            argument_value = v;
            arg_positions = p;
        }
        let is_array_or_string = matches!(reg.type_canonicalizer.get(base_type_id), Some(TypeData::Array { .. }) | Some(TypeData::String));
        let element_expr = if is_array_or_string {
            arena.add_value(ValueData::ArrayRef {
                base: base_value,
                index: argument_value,
            })
        } else {
            let str_id = reg.string_type_id();
            let field_name = match arena.value(argument_value) {
                ValueData::Constant(constant) if matches!(reg.type_canonicalizer.get(constant.get_type_id()), Some(TypeData::String)) => constant.get_value().to_string(),
                _ => arena.value_to_string(reg, argument_value, str_id),
            };
            let declaring_class_id = {
                let pick = |type_id: u32| -> Option<i32> {
                    match reg.type_canonicalizer.get(type_id) {
                        Some(TypeData::Class { class_sig_id, .. }) if class_sig_id > 0 => Some(class_sig_id),
                        Some(TypeData::UnclearReference { name, .. }) => match crate::sdk::get_sdk_global(reg, &name) {
                            Some(crate::common::registry::SdkGlobal::Class(class_id)) => Some(class_id),
                            _ => None,
                        },
                        _ => None,
                    }
                };
                match reg.type_canonicalizer.get(base_type_id) {
                    Some(TypeData::Union { type_ids, .. }) => type_ids.iter().find_map(|id| pick(*id)),
                    Some(TypeData::Class { .. }) => pick(base_type_id),
                    _ => None,
                }
            };
            let field_sig = match declaring_class_id {
                Some(class_sig_id) => crate::model::ark_signature::FieldSignature::new_class(&field_name, class_sig_id, reg.unknown_type_id(), false, None),
                None => ArkSignatureBuilder::build_field_signature_from_field_name(&field_name, false),
            };
            let (field_sig_id, temp_field_sig_id) = reg.route_field_signature(&field_sig);
            let field = FieldRefData {
                field_sig_id,
                temp_field_sig_id,
                real_generic_type_ids: None,
                instantiated_type_id: None,
            };
            arena.add_value(ValueData::InstanceFieldRef {
                base: base_value,
                field,
                dynamic: true,
            })
        };
        let mut positions = vec![self.node_position(ast, node, text)];
        positions.extend(base_positions);
        positions.extend(arg_positions);
        ValueAndStmts {
            value: element_expr,
            positions,
            stmts,
        }
    }

    pub fn ts_node_to_single_address_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let mut result = self.ts_node_to_value_and_stmts(arena, reg, ast, node, text);
        let mut stmts = std::mem::take(&mut result.stmts);
        let orig_type = value_type_id_with_reg(arena, reg, result.value);
        let (value, positions) = self.handle_expression_value_with_temp_var_if_needed(arena, result.value, result.positions, &mut stmts);
        if value != result.value && orig_type != 0 {
            if let ValueData::Local(l) = arena.value_mut(value) {
                if l.type_id == 0 {
                    l.type_id = orig_type;
                }
            }
        }
        result.value = value;
        result.positions = positions;
        result.stmts = stmts;
        result
    }

    pub fn ts_node_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let kind = ast.get(node).kind;
        match kind {
            227 => self.binary_expression_to_value_and_stmts(arena, reg, ast, node, text),
            213 => self.call_expression_to_value_and_stmts(arena, reg, ast, node, text),
            220 => self.ets_component_expression_to_value_and_stmts(arena, reg, ast, node, text),
            262 => self.variable_declaration_list_to_value_and_stmts(arena, reg, ast, node, text),
            214 => self.new_expression_to_value_and_stmts(arena, reg, ast, node, text),
            209 => self.array_literal_expression_to_value_and_stmts(arena, reg, ast, node, text),
            211 => self.property_access_expression_to_value(arena, reg, ast, node, text),
            212 => self.element_access_expression_to_value_and_stmts(arena, reg, ast, node, text),
            225 => self.prefix_unary_expression_to_value_and_stmts(arena, reg, ast, node, text),
            226 => self.postfix_unary_expression_to_value_and_stmts(arena, reg, ast, node, text),
            228 => self.conditional_expression_to_value_and_stmts(arena, reg, ast, node, text),
            219 | 218 => self.callable_node_to_value_and_stmts(arena, reg, ast, node, text),
            210 => self.object_literal_expression_to_value_and_stmts(arena, reg, ast, node, text),
            232 => self.class_expression_to_value_and_stmts(arena, reg, ast, node, text),
            229 => self.template_expression_to_value_and_stmts(arena, reg, ast, node, text),
            215 => self.tagged_template_expression_to_value_and_stmts(arena, reg, ast, node, text),
            224 => self.await_expression_to_value_and_stmts(arena, reg, ast, node, text),
            230 => self.yield_expression_to_value_and_stmts(arena, reg, ast, node, text),
            221 => self.delete_expression_to_value_and_stmts(arena, reg, ast, node, text),
            223 => self.void_expression_to_value_and_stmts(arena, reg, ast, node, text),
            222 => self.type_of_expression_to_value_and_stmts(arena, reg, ast, node, text),
            235 => self.as_expression_to_value_and_stmts(arena, reg, ast, node, text, true),
            216 => self.as_expression_to_value_and_stmts(arena, reg, ast, node, text, false),
            236 => {
                let inner = ast.get(node).node_field("expression").unwrap();
                self.ts_node_to_value_and_stmts(arena, reg, ast, inner, text)
            }
            79 => self.identifier_to_value_and_stmts(arena, reg, ast, node, text, false),
            217 | 231 => {
                let inner = ast.get(node).node_field("expression").unwrap();
                self.ts_node_to_value_and_stmts(arena, reg, ast, inner, text)
            }
            109 => self.this_expression_to_value_and_stmts(ast, node, text),
            _ => {
                if let Some(vs) = self.literal_to_value_and_stmts(arena, reg, ast, node, text) {
                    return vs;
                }
                let name = get_text(ast, node, text);
                let value = self.get_or_create_local(arena, reg, &name, reg.unknown_type_id());
                ValueAndStmts::new(value, vec![self.node_position(ast, node, text)])
            }
        }
    }

    pub fn prebuild_stmts(&mut self, arena: &mut IrArena, parameters: &[(String, u32)]) -> Vec<StmtId> {
        let mut stmts = Vec::new();
        for (index, (name, type_id)) in parameters.iter().enumerate() {
            let param_ref = arena.add_value(ValueData::ParameterRef {
                index: index as u32,
                param_type_id: *type_id,
            });
            let local = self.add_new_local(arena, name, *type_id);
            stmts.push(arena.add_stmt(StmtKind::Assign { left: local, right: param_ref }));
        }
        let this_type = match arena.value(self.this_local) {
            ValueData::Local(l) => l.type_id,
            _ => 0,
        };
        let this_ref = arena.add_value(ValueData::ThisRef { type_id: this_type });
        stmts.push(arena.add_stmt(StmtKind::Assign {
            left: self.this_local,
            right: this_ref,
        }));
        stmts
    }
}

fn function_method_id_of_type(reg: &Registry, mut type_id: u32) -> Option<i32> {
    for _ in 0..4 {
        match reg.type_canonicalizer.get(type_id)? {
            TypeData::AliasType { original_type_id, .. } => type_id = original_type_id,
            TypeData::Function { method_sig_id, .. } | TypeData::Closure { method_sig_id, .. } if method_sig_id >= 0 => return Some(method_sig_id),
            _ => return None,
        }
    }
    None
}

fn declaring_class_from_method_signature(reg: &mut Registry, sig: &MethodSignature) -> Option<ArkClass> {
    if sig.declaring_class_sig_id > 0 {
        let class_id = sig.declaring_class_sig_id as usize;
        if let Some(cls) = reg.class_sig_canonicalizer.get_model(class_id).cloned() {
            return Some(cls);
        }
        if let Some(class_sig) = reg.class_sig_canonicalizer.get(class_id) {
            return Some(class_from_signature(reg, &class_sig));
        }
    }
    let temp_id = sig.declaring_class_temp_sig_id?;
    let replacement = reg.temp_class_sig_canonicalizer.get_replacement(temp_id as usize);
    if replacement > 0 {
        if let Some(cls) = reg.class_sig_canonicalizer.get_model(replacement as usize).cloned() {
            return Some(cls);
        }
        if let Some(class_sig) = reg.class_sig_canonicalizer.get(replacement as usize) {
            return Some(class_from_signature(reg, &class_sig));
        }
    }
    let class_sig = reg.temp_class_sig_canonicalizer.get(temp_id as usize)?;
    Some(class_from_signature(reg, &class_sig))
}

fn declaring_class_from_this(arena: &IrArena, reg: &mut Registry, this_local: ValueId) -> Option<ArkClass> {
    let mut type_id = match arena.value(this_local) {
        ValueData::Local(local) => local.type_id,
        _ => return None,
    };
    for _ in 0..4 {
        let (class_sig_id, temp_sig_id) = match reg.type_canonicalizer.get(type_id) {
            Some(TypeData::AliasType { original_type_id, .. }) => {
                type_id = original_type_id;
                continue;
            }
            Some(TypeData::Class { class_sig_id, temp_sig_id, .. }) => (class_sig_id, temp_sig_id),
            _ => return None,
        };
        if class_sig_id > 0 {
            if let Some(cls) = reg.class_sig_canonicalizer.get_model(class_sig_id as usize).cloned() {
                return Some(cls);
            }
            if let Some(class_sig) = reg.class_sig_canonicalizer.get(class_sig_id as usize) {
                return Some(class_from_signature(reg, &class_sig));
            }
        }
        if let Some(temp_id) = temp_sig_id {
            if let Some(class_sig) = reg.temp_class_sig_canonicalizer.get(temp_id as usize) {
                return Some(class_from_signature(reg, &class_sig));
            }
        }
        return None;
    }
    None
}

fn class_from_signature(reg: &mut Registry, class_sig: &ClassSignature) -> ArkClass {
    let mut cls = ArkClass::new(class_sig.declaring_file_sig_id, class_sig.declaring_namespace_sig_id);
    cls.set_signature(reg, class_sig);
    cls.set_category(class_category::CLASS);
    cls
}

fn unknown_declaring_class(reg: &mut Registry) -> ArkClass {
    let class_sig = ClassSignature::new(crate::common::consts::UNKNOWN_CLASS_NAME, 0, None);
    class_from_signature(reg, &class_sig)
}

fn unify_declared_type_with_initializer(reg: &mut Registry, declared_id: u32, initializer_id: u32) -> u32 {
    let declared = reg.type_canonicalizer.get(declared_id);
    let initializer = reg.type_canonicalizer.get(initializer_id);
    match (declared, initializer) {
        (
            Some(TypeData::Array {
                base_type_id: db,
                dimension: dd,
                readonly_flag: dr,
            }),
            Some(TypeData::Array { base_type_id: ib, dimension: id, .. }),
        ) if dd == id => {
            let unified = unify_declared_type_with_initializer(reg, db, ib);
            if unified != db { reg.array_type_id(unified, dd, dr) } else { declared_id }
        }
        (Some(TypeData::UnclearReference { name, real_generic_type_ids }), Some(TypeData::Class { class_sig_id, temp_sig_id, .. })) => {
            let no_generics = real_generic_type_ids.map(|v| v.is_empty()).unwrap_or(true);
            let class_name = if class_sig_id >= 0 {
                reg.class_sig_canonicalizer.get(class_sig_id as usize).map(|s| s.class_name.clone())
            } else if let Some(temp_id) = temp_sig_id {
                reg.temp_class_sig_canonicalizer.get(temp_id as usize).map(|s| s.class_name.clone())
            } else {
                None
            };
            if no_generics && class_name.as_deref() == Some(name.as_str()) {
                initializer_id
            } else {
                declared_id
            }
        }
        (
            Some(TypeData::Function { method_sig_id: declared_id_, .. }) | Some(TypeData::Closure { method_sig_id: declared_id_, .. }),
            Some(TypeData::Function { method_sig_id: initializer_id_, .. }) | Some(TypeData::Closure { method_sig_id: initializer_id_, .. }),
        ) => {
            if declared_id_ != initializer_id_ {
                initializer_id
            } else {
                declared_id
            }
        }
        _ => declared_id,
    }
}

fn find_class_signature_by_prefix(reg: &Registry, prefix: &str) -> Option<ClassSignature> {
    let size = reg.class_sig_canonicalizer.size();
    for id in 0..size {
        let Some(signature) = reg.class_sig_canonicalizer.get(id) else {
            continue;
        };
        if signature.class_name.starts_with(prefix) {
            return Some(signature);
        }
    }
    None
}

fn find_method_across_named_classes(reg: &Registry, class_name: &str, method_name: &str) -> Option<MethodSignature> {
    let key = (class_name.to_string(), method_name.to_string());
    let cached = METHOD_LOOKUP_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        sync_method_lookup_index(reg, &mut cache);
        cache.entries.get(&key).cloned()
    });
    if let Some(found) = cached {
        return found;
    }
    let found = find_method_across_named_classes_scan(reg, class_name, method_name);
    METHOD_LOOKUP_CACHE.with(|slot| {
        slot.borrow_mut().entries.insert((class_name.to_string(), method_name.to_string()), found.clone());
    });
    found
}

fn find_method_across_named_classes_scan(reg: &Registry, class_name: &str, method_name: &str) -> Option<MethodSignature> {
    if let Some(entries) = reg.sdk_global_map.get(class_name) {
        for entry in entries {
            if let crate::common::registry::SdkGlobal::Class(class_id) = entry {
                let Some(class) = reg.class_sig_canonicalizer.get_model(*class_id as usize) else {
                    continue;
                };
                let method = class.get_method_with_name(reg, method_name).or_else(|| class.get_static_method_with_name(reg, method_name));
                if let Some(signature) = method.and_then(|method| method.get_signature(reg).cloned()) {
                    return Some(signature);
                }
            }
        }
    }
    let ids = METHOD_LOOKUP_CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        sync_method_lookup_index(reg, &mut cache);
        cache.by_name.get(class_name).cloned().unwrap_or_default()
    });
    for id in ids {
        let Some(class) = reg.class_sig_canonicalizer.get_model(id) else {
            continue;
        };
        let method = class.get_method_with_name(reg, method_name).or_else(|| class.get_static_method_with_name(reg, method_name));
        if let Some(signature) = method.and_then(|method| method.get_signature(reg).cloned()) {
            return Some(signature);
        }
    }
    None
}

fn sync_method_lookup_index(reg: &Registry, cache: &mut MethodLookupCache) {
    let token = reg.identity();
    let class_len = reg.class_sig_canonicalizer.size();
    let sdk_len = reg.sdk_global_map.len();
    if cache.token != token || sdk_len != cache.sdk_len || class_len < cache.class_len {
        cache.entries.clear();
        cache.by_name.clear();
        cache.token = token;
        cache.sdk_len = sdk_len;
        cache.class_len = 0;
    }
    if cache.class_len == class_len {
        return;
    }
    for id in cache.class_len..class_len {
        if let Some(class) = reg.class_sig_canonicalizer.get_model(id) {
            let name = class.get_signature(reg).class_name.clone();
            cache.by_name.entry(name).or_default().push(id);
        }
    }
    cache.entries.retain(|_, found| found.is_some());
    cache.class_len = class_len;
}

struct MethodLookupCache {
    token: u64,
    class_len: usize,
    sdk_len: usize,
    by_name: std::collections::HashMap<String, Vec<usize>>,
    entries: std::collections::HashMap<(String, String), Option<MethodSignature>>,
}

thread_local! {
    static METHOD_LOOKUP_CACHE: std::cell::RefCell<MethodLookupCache> = std::cell::RefCell::new(MethodLookupCache {
        token: 0,
        class_len: 0,
        sdk_len: 0,
        by_name: std::collections::HashMap::new(),
        entries: std::collections::HashMap::new(),
    });
}

fn find_method_signature_by_class_and_name(reg: &Registry, class_name: &str, method_name: &str) -> Option<MethodSignature> {
    if let Some(entries) = reg.sdk_global_map.get(class_name) {
        for entry in entries {
            if let crate::common::registry::SdkGlobal::Class(class_id) = entry {
                let Some(class) = reg.class_sig_canonicalizer.get_model(*class_id as usize) else {
                    continue;
                };
                let method = class.get_method_with_name(reg, method_name).or_else(|| class.get_static_method_with_name(reg, method_name));
                if let Some(signature) = method.and_then(|method| method.get_signature(reg).cloned()) {
                    return Some(signature);
                }
            }
        }
    }
    let size = reg.method_sig_canonicalizer.size();
    for id in 0..size {
        let Some(signature) = reg.method_sig_canonicalizer.get(id) else {
            continue;
        };
        if signature.method_sub_signature.method_name != method_name {
            continue;
        }
        let class_name_of = reg.class_sig_canonicalizer.get(signature.declaring_class_sig_id.max(0) as usize).map(|class| class.class_name.clone());
        if class_name_of.as_deref() == Some(class_name) {
            return Some(signature);
        }
    }
    None
}

fn find_class_signature_scoped(reg: &Registry, name: &str, file_id: i32, namespace_id: Option<i32>) -> Option<ClassSignature> {
    let size = reg.class_sig_canonicalizer.size();
    let mut same_file: Option<ClassSignature> = None;
    let mut any: Option<ClassSignature> = None;
    for id in 0..size {
        let Some(signature) = reg.class_sig_canonicalizer.get(id) else {
            continue;
        };
        if signature.class_name != name {
            continue;
        }
        if file_id > 0 && signature.declaring_file_sig_id == file_id && namespace_id.is_some() && signature.declaring_namespace_sig_id == namespace_id {
            return Some(signature);
        }
        if file_id > 0 && signature.declaring_file_sig_id == file_id && same_file.is_none() {
            same_file = Some(signature.clone());
        }
        if any.is_none() {
            any = Some(signature);
        }
    }
    same_file.or(any)
}

fn find_class_signature_by_name(reg: &Registry, name: &str) -> Option<ClassSignature> {
    let size = reg.class_sig_canonicalizer.size();
    for id in 0..size {
        let Some(signature) = reg.class_sig_canonicalizer.get(id) else {
            continue;
        };
        if signature.class_name == name {
            return Some(signature);
        }
    }
    None
}

fn class_exists_in_file(reg: &Registry, file_id: i32, name: &str) -> bool {
    let size = reg.class_sig_canonicalizer.size();
    for id in 0..size {
        let Some(class) = reg.class_sig_canonicalizer.get_model(id) else {
            continue;
        };
        if class.get_name(reg) == name && (file_id <= 0 || class.get_declaring_file_id() == file_id) {
            return true;
        }
    }
    false
}

fn find_class_sig_id_by_name(reg: &Registry, name: &str) -> Option<i32> {
    for id in 0..reg.class_sig_canonicalizer.size() {
        let Some(signature) = reg.class_sig_canonicalizer.get(id) else {
            continue;
        };
        if signature.class_name == name {
            return Some(id as i32);
        }
    }
    None
}

fn class_type_name(reg: &Registry, type_id: u32) -> Option<String> {
    match reg.type_canonicalizer.get(type_id)? {
        TypeData::Class { class_sig_id, temp_sig_id, .. } => {
            if class_sig_id > 0 {
                reg.class_sig_canonicalizer.get(class_sig_id as usize).map(|signature| signature.class_name.clone())
            } else {
                temp_sig_id
                    .and_then(|id| reg.temp_class_sig_canonicalizer.get(id as usize))
                    .map(|signature| signature.class_name.clone())
            }
        }
        _ => None,
    }
}

fn class_field_type_by_name(reg: &Registry, field: &FieldRefData) -> Option<u32> {
    let signature = if field.field_sig_id >= 0 {
        reg.field_sig_canonicalizer.get(field.field_sig_id as usize)
    } else {
        field.temp_field_sig_id.and_then(|id| reg.temp_field_sig_canonicalizer.get(id as usize))
    }?;
    let class_id = signature.declaring_class_sig_id.filter(|id| *id > 0)?;
    let class = reg.class_sig_canonicalizer.get_model(class_id as usize)?;
    class
        .get_fields(reg)
        .into_iter()
        .find(|candidate| candidate.get_name(reg) == signature.field_name)
        .map(|candidate| candidate.get_type_id(reg))
}

pub(crate) fn value_type_id(arena: &IrArena, value: ValueId) -> u32 {
    match arena.value(value) {
        ValueData::Local(l) => l.type_id,
        ValueData::Constant(c) => c.get_type_id(),
        ValueData::ParameterRef { param_type_id, .. } => *param_type_id,
        ValueData::ThisRef { type_id } | ValueData::CaughtExceptionRef { type_id } => *type_id,
        ValueData::NormalBinopExpr { binop } | ValueData::ConditionExpr { binop } => binop.type_id,
        ValueData::UnopExpr { type_id, .. } => *type_id,
        ValueData::CastExpr { type_id, .. } => *type_id,
        ValueData::NewExpr { class_type_id } => *class_type_id,
        _ => 0,
    }
}

pub(crate) fn value_type_id_with_reg(arena: &IrArena, reg: &Registry, value: ValueId) -> u32 {
    match arena.value(value) {
        ValueData::InstanceFieldRef { field, .. } | ValueData::StaticFieldRef { field } => {
            if let Some(tid) = field.instantiated_type_id {
                return tid;
            }
            if field.field_sig_id >= 0 {
                if let Some(sig) = reg.field_sig_canonicalizer.get(field.field_sig_id as usize) {
                    if sig.type_id != 0 {
                        return sig.type_id;
                    }
                    if let Some(class_sig_id) = sig.declaring_class_sig_id.filter(|id| *id >= 0) {
                        if let Some(class) = reg.class_sig_canonicalizer.get_model(class_sig_id as usize) {
                            if let Some(class_field) = class.get_fields(reg).into_iter().find(|candidate| candidate.get_name(reg) == sig.field_name) {
                                return class_field.get_type_id(reg);
                            }
                        }
                    }
                    return sig.type_id;
                }
            }
            if let Some(temp_id) = field.temp_field_sig_id {
                if let Some(sig) = reg.temp_field_sig_canonicalizer.get(temp_id as usize) {
                    return sig.type_id;
                }
            }
            0
        }
        ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => {
            if let Some(tid) = invoke.instantiated_type_id {
                return tid;
            }
            if invoke.method_sig_id >= 0 {
                if let Some(sig) = reg.method_sig_canonicalizer.get(invoke.method_sig_id as usize) {
                    return sig.method_sub_signature.return_type_id;
                }
            }
            if let Some(temp_id) = invoke.temp_method_sig_id {
                if let Some(sig) = reg.temp_method_sig_canonicalizer.get(temp_id as usize) {
                    return sig.method_sub_signature.return_type_id;
                }
            }
            0
        }
        ValueData::AwaitExpr { promise } => {
            let promise_type_id = value_type_id_with_reg(arena, reg, *promise);
            unwrap_promise_type_id(reg, promise_type_id)
        }
        ValueData::ArrayRef { base, .. } => {
            let bt = value_type_id_with_reg(arena, reg, *base);
            match reg.type_canonicalizer.get(bt) {
                Some(TypeData::Array { base_type_id, .. }) => base_type_id,
                Some(TypeData::String) => bt,
                _ => 0,
            }
        }
        _ => value_type_id(arena, value),
    }
}

fn unwrap_promise_type_id(reg: &Registry, type_id: u32) -> u32 {
    match reg.type_canonicalizer.get(type_id) {
        Some(TypeData::Class {
            class_sig_id,
            temp_sig_id,
            real_generic_type_ids,
            ..
        }) => {
            let class_name = if class_sig_id >= 0 {
                reg.class_sig_canonicalizer.get(class_sig_id as usize).map(|s| s.class_name.clone())
            } else if let Some(temp_id) = temp_sig_id {
                reg.temp_class_sig_canonicalizer.get(temp_id as usize).map(|s| s.class_name.clone())
            } else {
                None
            };
            if class_name.as_deref() == Some(crate::common::ts_const::PROMISE) {
                if let Some(&inner) = real_generic_type_ids.as_ref().and_then(|g| g.first()) {
                    return unwrap_promise_type_id(reg, inner);
                }
            }
            type_id
        }
        Some(TypeData::UnclearReference { name, real_generic_type_ids }) => {
            if name == crate::common::ts_const::PROMISE {
                if let Some(&inner) = real_generic_type_ids.as_ref().and_then(|g| g.first()) {
                    return unwrap_promise_type_id(reg, inner);
                }
            }
            type_id
        }
        _ => type_id,
    }
}

fn binop_type_id(reg: &mut Registry, arena: &IrArena, op1: ValueId, op2: ValueId, operator: &str) -> u32 {
    let string_id = reg.string_type_id();
    let number_id = reg.number_type_id();
    let boolean_id = reg.boolean_type_id();
    let bigint_id = reg.type_canonicalizer.get_or_create_id(&TypeData::BigInt, false);
    let null_id = reg.type_canonicalizer.get_or_create_id(&TypeData::Null, false);
    let undefined_id = reg.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false);
    let unknown_id = reg.unknown_type_id();
    let parse = |v: ValueId| -> u32 {
        let tid = value_type_id_with_reg(arena, reg, v);
        match reg.type_canonicalizer.get(tid) {
            Some(TypeData::Union { curr_type_id, .. }) => curr_type_id,
            _ => tid,
        }
    };
    let t1 = parse(op1);
    let t2 = parse(op2);
    match operator {
        "+" => {
            if t1 == string_id || t2 == string_id {
                string_id
            } else if t1 == number_id && t2 == number_id {
                number_id
            } else if t1 == bigint_id && t2 == bigint_id {
                bigint_id
            } else {
                unknown_id
            }
        }
        "-" | "*" | "/" | "%" | "**" => {
            if t1 == bigint_id || t2 == bigint_id {
                bigint_id
            } else {
                number_id
            }
        }
        "!=" | "!==" | "<" | ">" | "<=" | ">=" | "&&" | "||" | "==" | "===" | "in" => boolean_id,
        "&" | "|" | "^" | "<<" | ">>" => {
            if t1 == number_id && t2 == number_id {
                number_id
            } else if t1 == bigint_id && t2 == bigint_id {
                bigint_id
            } else {
                unknown_id
            }
        }
        ">>>" => {
            if t1 == number_id && t2 == number_id {
                number_id
            } else {
                unknown_id
            }
        }
        "??" => {
            if t1 == unknown_id || t1 == undefined_id || t1 == null_id {
                t2
            } else {
                t1
            }
        }
        _ => unknown_id,
    }
}

fn cook_template_literal(raw: &str, is_head: bool, is_tail: bool) -> String {
    let mut value = raw;
    if is_head {
        value = value.strip_prefix('`').unwrap_or(value);
    } else {
        value = value.strip_prefix('}').unwrap_or(value);
    }
    if is_tail {
        value = value.strip_suffix('`').unwrap_or(value);
    } else {
        value = value.strip_suffix("${").unwrap_or(value);
    }
    value.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::registry::Registry;

    #[test]
    fn template_literal_cooking() {
        assert_eq!(cook_template_literal("`raw text3, ${", true, false), "raw text3, ");
        assert_eq!(cook_template_literal("} raw text4 ${", false, false), " raw text4 ");
        assert_eq!(cook_template_literal("}.`", false, true), ".");
    }

    #[test]
    fn non_function_declared_type_is_kept() {
        let mut reg = Registry::default();
        let declared = reg.number_type_id();
        let initializer = reg.string_type_id();
        assert_eq!(unify_declared_type_with_initializer(&mut reg, declared, initializer), declared);
    }
}
