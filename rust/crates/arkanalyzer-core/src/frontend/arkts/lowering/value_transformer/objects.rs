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

use super::LoweringEnv;
use super::ValueAndStmts;
use super::ValueTransformer;
use super::expressions::more_than_one_address;
use super::lookup::find_class_signature_by_name;
use super::lookup::find_class_signature_by_prefix;
use super::lookup::find_class_signature_scoped;
use super::lookup::namespace_candidate_ids;
use super::lookup::value_type_id_with_reg;
use crate::base::ir::FieldRefData;
use crate::base::ir::InvokeExprData;
use crate::base::ir::IrArena;
use crate::base::ir::SharedMethodSignature;
use crate::base::ir::StmtId;
use crate::base::ir::StmtKind;
use crate::base::ir::ValueData;
use crate::base::ir::ValueId;
use crate::base::names::source::CONSTRUCTOR_NAME;
use crate::base::r#type::TypeData;
use crate::frontend::arkts::builder::AstView;
use crate::frontend::arkts::builder::ClassTarget;
use crate::frontend::arkts::builder::MethodNames;
use crate::frontend::arkts::builder::ark_class_builder::build_class_expression_to_ark_class;
use crate::frontend::arkts::builder::ark_class_builder::build_init_method;
use crate::frontend::arkts::builder::ark_class_builder::build_object_literal_to_ark_class;
use crate::frontend::arkts::builder::ark_method_builder::ensure_default_constructor;
use crate::frontend::arkts::builder::ark_signature_builder::ArkSignatureBuilder;
use crate::graph::cfg::Cfg;
use crate::model::ark_class::ArkClass;
use crate::model::ark_signature::ClassSignature;
use crate::model::ark_signature::MethodSignature;
use crate::model::ark_signature::MethodSubSignature;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;
use arkanalyzer_parser::utilities::get_text;

struct NewConstructorPlan {
    constructor_sig: MethodSignature,
    method_sig_id: i32,
    temp_method_sig_id: Option<u32>,
    ctor_class_sig_id: i32,
    ctor_temp_sig_id: Option<u32>,
}

impl ValueTransformer {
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
            AstView { ast, text },
            node,
            ClassTarget { cls: &mut anon, this_type_id },
            MethodNames {
                class_name: decl_class_name.as_deref(),
                method_name: self.declaring_method_name.as_deref(),
            },
        );
        let anon_sig = anon.get_signature(reg).clone();
        let anon_type_id = reg.class_type_id(&anon_sig, None);
        if let Some(init_sig_id) = anon.instance_init_method_sig_id {
            let anon_vt = ValueTransformer::new(arena, this_type_id);
            build_init_method(reg, arena, &mut local_cfgs, init_sig_id, Vec::new(), anon_vt.this_local.get(), anon_type_id);
            // TS's `%instInit` `this` local keeps the enclosing class type (the anonymous
            // class is not registered yet when its ValueTransformer is created).
            reg.anon_init_this_types.insert(init_sig_id, this_type_id);
        }
        ensure_default_constructor(reg, arena, &mut local_cfgs, &mut anon);
        let new_expr = arena.add_value(ValueData::NewExpr { class_type_id: anon_type_id });
        let mut stmts = Vec::new();
        let position = self.node_position(ast, node, text);
        let (new_local, new_positions) = self.generate_assign_stmt_for_value_into(arena, new_expr, &[position], &mut stmts);
        let ctor_sig = anon.get_method_with_name(reg, CONSTRUCTOR_NAME).and_then(|m| m.get_signature(reg).cloned());
        let ctor_sig = ctor_sig.unwrap_or_else(|| MethodSignature::new(0, MethodSubSignature::new(CONSTRUCTOR_NAME, Vec::new(), reg.unknown_type_id(), false), None));
        let (ctor_sig_id, ctor_temp_id) = reg.route_method_signature(&ctor_sig);
        let args = arena.intern_invoke_args(&[]);
        let invoke = InvokeExprData {
            signature: Some(SharedMethodSignature::new(ctor_sig.clone())),
            method_name: Some(arena.intern_shared("constructor")),
            method_sig_id: ctor_sig_id,
            temp_method_sig_id: ctor_temp_id,
            args,
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: None,
        };
        let ctor_invoke = arena.add_value(ValueData::InstanceInvokeExpr {
            base: new_local,
            invoke: Box::new(invoke),
        });
        let mut assign_positions = vec![new_positions[0], new_positions[0]];
        assign_positions.extend(new_positions.iter().copied());
        let ctor_stmt = arena.add_stmt(StmtKind::Assign { left: new_local, right: ctor_invoke });
        arena.set_stmt_operand_original_positions(ctor_stmt, &assign_positions);
        stmts.push(ctor_stmt);
        let properties = ast.get(node).nodes_field("properties");
        let nested_class_insert_idx = self.pending_nested_classes.len();
        for &prop in &properties {
            self.process_object_literal_property_init(LoweringEnv { arena, reg, ast, text }, prop, &mut anon, new_local, &mut stmts);
        }
        self.pending_nested_classes.insert(nested_class_insert_idx, (anon, local_cfgs));
        ValueAndStmts {
            value: new_local,
            positions: assign_positions,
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
            AstView { ast, text },
            node,
            ClassTarget { cls: &mut anon, this_type_id },
            MethodNames {
                class_name: decl_class_name.as_deref(),
                method_name: self.declaring_method_name.as_deref(),
            },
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

    fn process_object_literal_property_init(&mut self, env: LoweringEnv<'_>, prop: NodeId, anon: &mut ArkClass, object_local: ValueId, stmts: &mut Vec<StmtId>) {
        let LoweringEnv { arena, reg, ast, text } = env;
        let kind = ast.get(prop).kind;
        let property_position = self.node_position(ast, prop, text);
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
        let mut field_sig = field.get_signature(reg).clone();
        let init_result = self.ts_node_to_value_and_stmts(arena, reg, ast, value_node, text);
        stmts.extend(init_result.stmts);
        let mut init_value = init_result.value;
        let mut init_positions = init_result.positions.clone();
        let init_type = value_type_id_with_reg(arena, reg, init_value);
        if more_than_one_address(arena.value(init_value)) {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, init_value, &init_result.positions, stmts);
            init_value = v;
            init_positions = p;
        }
        // Bake the initializer type into a temp signature before routing. Shared rows
        // compare `type_id`, so a later `get_mut` would retarget every field that
        // already points at that row.
        let bake_init_type = field.get_type_id(reg) == reg.unknown_type_id() && init_type != reg.unknown_type_id();
        if bake_init_type {
            field_sig.type_id = init_type;
        }
        let (field_sig_id, temp_field_sig_id) = reg.route_field_signature(&field_sig);
        if bake_init_type && field_sig_id >= 0 {
            if let Some(fsig) = reg.field_sig_canonicalizer.get_mut(field_sig_id as usize) {
                fsig.type_id = init_type;
            }
        }
        let field_ref_data = FieldRefData::new(field_sig_id, temp_field_sig_id.map(Into::into), None);
        let field_ref = arena.add_value(ValueData::InstanceFieldRef {
            base: object_local,
            field: field_ref_data,
        });
        let mut operand_positions = vec![property_position, property_position];
        operand_positions.extend(init_positions.iter().copied());
        let assign_stmt = arena.add_stmt(StmtKind::Assign { left: field_ref, right: init_value });
        arena.set_stmt_operand_original_positions(assign_stmt, &operand_positions);
        stmts.push(assign_stmt);
    }

    pub fn new_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let expression = n.node_field("expression").unwrap();
        let class_name = Self::new_expression_class_name(ast, node, text);
        if class_name == crate::registry::type_ids::BUILTIN_ARRAY {
            return self.new_array_expression_to_value_and_stmts(arena, reg, ast, node, text);
        }
        if ast.get(expression).kind == 232 {
            return self.new_class_expression_value(arena, reg, ast, node, expression, text);
        }
        let mut stmts = Vec::new();
        let real_generic_type_ids: Option<Vec<u32>> = if n.field("typeArguments").is_some() {
            Some(n.nodes_field("typeArguments").iter().map(|&ta| self.resolve_type_node(arena, reg, ast, ta, text)).collect())
        } else {
            None
        };
        let is_object = class_name == crate::registry::type_ids::BUILTIN_OBJECT;
        let class_sig = self.resolve_new_class_signature(arena, reg, &class_name, is_object);
        let class_type_id = if is_object {
            reg.builtin_class_type_id(crate::registry::type_ids::BUILTIN_OBJECT)
        } else {
            reg.class_type_id(&class_sig, real_generic_type_ids)
        };
        let class_sig_id = reg.class_sig_canonicalizer.get_or_create_id(&class_sig) as i32;
        let temp_sig_id = None;
        let new_expr = arena.add_value(ValueData::NewExpr { class_type_id });
        let new_position = self.node_position(ast, node, text);
        let (new_local, new_local_positions) = self.generate_assign_stmt_for_value_into(arena, new_expr, &[new_position], &mut stmts);
        let mut plan = self.resolve_new_constructor_plan(reg, &class_name, &class_sig, class_sig_id, temp_sig_id);
        let argument_nodes = n.nodes_field("arguments");
        let args = self.parse_arguments(arena, reg, ast, &argument_nodes, text, &mut stmts);
        if class_name == "RegExp" && !args.arg_values.is_empty() {
            let mut sub = plan.constructor_sig.method_sub_signature.clone();
            sub.parameters = args
                .arg_values
                .iter()
                .enumerate()
                .map(|(index, value)| crate::model::ark_signature::MethodParameter {
                    name: if index == 0 { "pattern" } else { "flags" }.to_string(),
                    type_id: crate::frontend::arkts::lowering::value_transformer::value_type_id_with_reg(arena, reg, *value),
                    optional: index > 0,
                    rest_flag: false,
                    obj_elements: Vec::new(),
                    array_elements: Vec::new(),
                })
                .collect();
            plan.constructor_sig = MethodSignature::new(plan.ctor_class_sig_id, sub, plan.ctor_temp_sig_id);
            let routed = reg.route_method_signature(&plan.constructor_sig);
            plan.method_sig_id = routed.0;
            plan.temp_method_sig_id = routed.1;
        }
        let invoke_args = arena.intern_invoke_args(&args.arg_values);
        let invoke = InvokeExprData {
            signature: Some(SharedMethodSignature::new(plan.constructor_sig.clone())),
            method_name: Some(arena.intern_shared("constructor")),
            method_sig_id: plan.method_sig_id,
            temp_method_sig_id: plan.temp_method_sig_id,
            args: invoke_args,
            real_generic_type_ids: None,
            instantiated_type_id: None,
            spread_flags: args.spread_flags.clone().map(Box::new),
        };
        let instance_invoke = arena.add_value(ValueData::InstanceInvokeExpr {
            base: new_local,
            invoke: Box::new(invoke),
        });
        let mut positions = vec![new_local_positions[0], new_local_positions[0]];
        positions.extend(new_local_positions);
        positions.extend(args.arg_positions);
        let assign_stmt = arena.add_stmt(StmtKind::Assign {
            left: new_local,
            right: instance_invoke,
        });
        arena.set_stmt_operand_original_positions(assign_stmt, &positions);
        stmts.push(assign_stmt);
        ValueAndStmts { value: new_local, positions, stmts }
    }

    fn new_expression_class_name(ast: &Arena, node: NodeId, text: &[u16]) -> String {
        let n = ast.get(node);
        let expression = n.node_field("expression").unwrap();
        if ast.get(expression).kind == 232 {
            match ast.get(expression).node_field("name") {
                Some(name_node) => ast.get(name_node).str_field("escapedText").unwrap_or("").to_string(),
                None => get_text(ast, expression, text),
            }
        } else {
            get_text(ast, expression, text)
        }
    }

    fn new_class_expression_value(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, expression: NodeId, text: &[u16]) -> ValueAndStmts {
        let class_result = self.class_expression_to_value_and_stmts(arena, reg, ast, expression, text);
        let class_type_id = value_type_id_with_reg(arena, reg, class_result.value);
        let mut stmts = class_result.stmts;
        let new_expr = arena.add_value(ValueData::NewExpr { class_type_id });
        let position = self.node_position(ast, node, text);
        let (new_local, new_positions) = self.generate_assign_stmt_for_value_into(arena, new_expr, &[position], &mut stmts);
        let ctor_sub = MethodSubSignature::new(crate::base::names::source::CONSTRUCTOR_NAME, Vec::new(), reg.unknown_type_id(), false);
        let (class_sig_id, class_temp_id) = match reg.type_canonicalizer.get(class_type_id) {
            Some(TypeData::Class { class_sig_id, temp_sig_id, .. }) => (class_sig_id, temp_sig_id),
            _ => (-1, None),
        };
        let declared_ctor = reg
            .class_sig_canonicalizer
            .get_model(class_sig_id.max(0) as usize)
            .and_then(|class| class.get_method_with_name(reg, crate::base::names::source::CONSTRUCTOR_NAME))
            .and_then(|method| method.get_signature(reg).cloned());
        let ctor_sig = declared_ctor.unwrap_or_else(|| MethodSignature::new(class_sig_id, ctor_sub, class_temp_id));
        let (ctor_id, ctor_temp) = reg.route_method_signature(&ctor_sig);
        let ctor_method_name = arena.intern_shared(crate::base::names::source::CONSTRUCTOR_NAME);
        let args = arena.intern_invoke_args(&[]);
        let ctor_invoke = arena.add_value(ValueData::InstanceInvokeExpr {
            base: new_local,
            invoke: Box::new(InvokeExprData {
                signature: Some(SharedMethodSignature::new(ctor_sig)),
                method_name: Some(ctor_method_name),
                method_sig_id: ctor_id,
                temp_method_sig_id: ctor_temp,
                args,
                real_generic_type_ids: None,
                instantiated_type_id: None,
                spread_flags: None,
            }),
        });
        stmts.push(arena.add_stmt(StmtKind::Assign { left: new_local, right: ctor_invoke }));
        let mut positions = vec![position];
        positions.extend(new_positions);
        ValueAndStmts { value: new_local, positions, stmts }
    }

    fn resolve_new_class_signature(&mut self, arena: &IrArena, reg: &mut Registry, class_name: &str, is_object: bool) -> ClassSignature {
        let declaring_file_id = self.declaring_class.as_ref().map(|class| class.get_declaring_file_id()).unwrap_or(0);
        let declaring_namespace_id = self.declaring_class.as_ref().and_then(|class| class.get_declaring_namespace_sig_id());
        let imported_dotted_prefix = class_name.split_once('.').is_some_and(|(prefix, _)| {
            self.declaring_class
                .as_ref()
                .map(|class| class.get_declaring_file_id())
                .filter(|file_id| *file_id > 0)
                .and_then(|file_id| reg.file_sig_canonicalizer.get_model(file_id as usize))
                .is_some_and(|file| file.get_import_info(prefix).is_some())
        });
        let sdk_class_sig = Self::resolve_new_sdk_class_signature(reg, class_name, imported_dotted_prefix);
        let local_class_sig = Self::resolve_new_local_class_signature(self, arena, reg, class_name);
        let local_namespace_sig = self.resolve_local_namespace_class_signature(reg, class_name, declaring_file_id);
        let namespace_member_sig = class_name.split_once('.').and_then(|(alias, member)| {
            self.resolve_namespace_member_class(reg, alias, member)
                .and_then(|class| reg.class_sig_canonicalizer.get(class.get_class_sig_id() as usize))
        });
        if is_object {
            return crate::registry::type_ids::builtin_class_signature(crate::registry::type_ids::BUILTIN_OBJECT);
        }
        if let Some(signature) = sdk_class_sig {
            return signature;
        }
        if let Some(signature) = local_class_sig {
            return signature;
        }
        if let Some(signature) = self.resolve_anonymous_class_signature(reg, class_name) {
            return signature;
        }
        if let Some(signature) = local_namespace_sig {
            return signature;
        }
        if let Some(signature) = namespace_member_sig {
            return signature;
        }
        if let Some(imported) = self.resolve_imported_class(reg, class_name) {
            return reg
                .class_sig_canonicalizer
                .get(imported.get_class_sig_id() as usize)
                .unwrap_or_else(|| ClassSignature::new(class_name, 0, None));
        }
        Self::resolve_component_or_scoped_class_signature(reg, class_name, declaring_file_id, declaring_namespace_id).unwrap_or_else(|| ClassSignature::new(class_name, 0, None))
    }

    fn resolve_new_sdk_class_signature(reg: &mut Registry, class_name: &str, imported_dotted_prefix: bool) -> Option<ClassSignature> {
        match crate::sdk::get_sdk_global(reg, class_name) {
            Some(crate::registry::SdkGlobal::Class(class_id)) => reg.class_sig_canonicalizer.get(class_id as usize),
            _ if imported_dotted_prefix => None,
            _ => class_name
                .rsplit('.')
                .next()
                .filter(|segment| *segment != class_name)
                .and_then(|segment| match crate::sdk::get_sdk_global(reg, segment) {
                    Some(crate::registry::SdkGlobal::Class(class_id)) => reg.class_sig_canonicalizer.get(class_id as usize),
                    _ => None,
                }),
        }
    }

    fn resolve_new_local_class_signature(&self, arena: &IrArena, reg: &mut Registry, class_name: &str) -> Option<ClassSignature> {
        let value_id = self.locals.get(class_name)?;
        let local = match arena.value(*value_id) {
            ValueData::Local(local) => local,
            _ => return None,
        };
        match reg.type_canonicalizer.get(local.type_id) {
            Some(TypeData::Class { class_sig_id, temp_sig_id, .. }) => {
                if class_sig_id > 0 {
                    reg.class_sig_canonicalizer.get(class_sig_id as usize)
                } else {
                    temp_sig_id.and_then(|id| reg.temp_class_sig_canonicalizer.get(id as usize))
                }
            }
            _ => None,
        }
    }

    fn resolve_anonymous_class_signature(&self, reg: &mut Registry, class_name: &str) -> Option<ClassSignature> {
        let signature = self.declaring_class.as_ref().and_then(|class| {
            let method = self.declaring_method_name.as_ref()?;
            let nested = format!("{}{}{}-{}", class_name, crate::base::names::synthetic::ANONYMOUS_CLASS_DELIMITER, class.get_name(reg), method);
            find_class_signature_by_name(reg, &nested)
        });
        signature.or_else(|| find_class_signature_by_prefix(reg, &format!("{}{}", class_name, crate::base::names::synthetic::ANONYMOUS_CLASS_DELIMITER)))
    }

    fn resolve_component_or_scoped_class_signature(reg: &mut Registry, class_name: &str, declaring_file_id: i32, declaring_namespace_id: Option<i32>) -> Option<ClassSignature> {
        if crate::frontend::arkts::builder::ark_signature_builder::is_ets_system_component(class_name) {
            // TS caches one component-stub ClassSignature per ArkUI component name, so every
            // same-named `new` shares a single stub type that the first resolution retires to
            // its class for all files. Mirror that outcome: component-named classes resolve to
            // the first class registered under the simple name, not the file-scoped class.
            return find_class_signature_by_name(reg, class_name);
        }
        find_class_signature_scoped(reg, class_name, declaring_file_id, declaring_namespace_id)
    }

    fn resolve_local_namespace_class_signature(&mut self, reg: &mut Registry, class_name: &str, declaring_file_id: i32) -> Option<ClassSignature> {
        if !class_name.contains('.') {
            return None;
        }
        let mut segments: Vec<&str> = class_name.split('.').collect();
        let member = segments.pop().unwrap_or("");
        let mut parent: Option<i32> = None;
        for segment in segments {
            let next = find_namespace_child(reg, segment, declaring_file_id, parent)?;
            parent = Some(next);
        }
        let namespace = reg.namespace_sig_canonicalizer.get_model(parent? as usize)?;
        namespace
            .get_classes(reg)
            .into_iter()
            .find(|class| class.get_name(reg) == member)
            .and_then(|class| reg.class_sig_canonicalizer.get(class.get_class_sig_id() as usize))
    }

    fn resolve_new_constructor_plan(&mut self, reg: &mut Registry, class_name: &str, class_sig: &ClassSignature, class_sig_id: i32, temp_sig_id: Option<u32>) -> NewConstructorPlan {
        let ctor_class_name = format!("{class_name}Constructor");
        let ctor_class_sig = match crate::sdk::get_sdk_global(reg, &ctor_class_name) {
            Some(crate::registry::SdkGlobal::Class(class_id)) => reg.class_sig_canonicalizer.get(class_id as usize),
            _ => None,
        };
        let ctor_base_sig = if class_sig.class_name != class_name {
            find_class_signature_by_name(reg, class_name).unwrap_or_else(|| class_sig.clone())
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
                find_constructor_signature_by_class_name(reg, &ctor_class_name)
            })
        } else {
            None
        };
        let constructor_sig = declared_ctor_sig
            .or_else(|| Self::find_namespace_member_construct_signature(reg, class_name))
            .unwrap_or_else(|| MethodSignature::new(ctor_class_sig_id, ctor_sub, ctor_temp_sig_id));
        let (method_sig_id, temp_method_sig_id) = reg.route_method_signature(&constructor_sig);
        NewConstructorPlan {
            constructor_sig,
            method_sig_id,
            temp_method_sig_id,
            ctor_class_sig_id,
            ctor_temp_sig_id,
        }
    }
}

fn find_namespace_child(reg: &Registry, segment: &str, declaring_file_id: i32, parent: Option<i32>) -> Option<i32> {
    for id in namespace_candidate_ids(reg, segment) {
        let Some(namespace) = reg.namespace_sig_canonicalizer.get_model(id as usize) else {
            continue;
        };
        if namespace.declaring_file_id != declaring_file_id {
            continue;
        }
        if namespace.declaring_namespace_sig_id != parent {
            continue;
        }
        return Some(id);
    }
    None
}

fn find_constructor_signature_by_class_name(reg: &Registry, class_name: &str) -> Option<MethodSignature> {
    let candidates: Vec<i32> = if reg.class_sig_name_index.is_empty() {
        (0..reg.class_sig_canonicalizer.size() as i32).collect()
    } else {
        reg.class_sig_name_index.get(class_name).cloned().unwrap_or_default()
    };
    candidates.into_iter().find_map(|id| {
        let class = reg.class_sig_canonicalizer.get_model(id as usize)?;
        if class.get_name(reg) != class_name {
            return None;
        }
        class.get_method_with_name(reg, "construct-signature").and_then(|method| method.get_signature(reg).cloned())
    })
}
