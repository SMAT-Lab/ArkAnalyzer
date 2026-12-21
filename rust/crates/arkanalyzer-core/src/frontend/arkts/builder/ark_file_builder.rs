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

use crate::base::ir::IrArena;
use crate::base::names::synthetic::{DEFAULT_ARK_CLASS_NAME, DEFAULT_ARK_METHOD_NAME};
use crate::base::position::{FullPosition, build_line_starts};
use crate::frontend::arkts::builder::ark_class_builder::build_normal_ark_class;
use crate::frontend::arkts::builder::ark_export_builder::{
    build_export_assignment, build_export_declaration, build_export_info, build_export_type_alias_declaration, build_export_variable_statement, is_exported,
};
use crate::frontend::arkts::builder::ark_import_builder::build_import_info;
use crate::frontend::arkts::builder::ark_method_builder::{build_ark_method_signature_from_class, build_deferred_method_body};
use crate::frontend::arkts::builder::ark_namespace_builder::{NamespaceSource, NsParent, build_and_collect_namespace};
use crate::frontend::arkts::builder::method_builder::full_position_from_node;
use crate::frontend::arkts::builder::{AstView, ClassTarget};
use crate::graph::cfg::Cfg;
use crate::model::ark_base_model::modifier_type;
use crate::model::ark_class::{ArkClass, class_category};
use crate::model::ark_export::{ExportRef, export_type};
use crate::model::ark_field::ArkField;
use crate::model::ark_file::{ArkFile, language};
use crate::model::ark_method::ArkMethod;
use crate::model::ark_signature::{ClassSignature, FieldSignature, MethodSignature, MethodSubSignature};
use crate::registry::Registry;
use arkanalyzer_parser::ast::{Arena, NodeId};

fn gen_default_ark_class(reg: &mut Registry, ark_file: &mut ArkFile) {
    let mut cls = ArkClass::new(ark_file.get_file_sig_id(), None);
    cls.set_signature(reg, &ClassSignature::new(DEFAULT_ARK_CLASS_NAME, ark_file.get_file_sig_id(), None));
    cls.set_category(class_category::CLASS);
    let sub = MethodSubSignature::new(DEFAULT_ARK_METHOD_NAME, Vec::new(), reg.unknown_type_id(), true);
    let sig = MethodSignature::new(cls.get_class_sig_id(), sub, None);
    let mut default_method = ArkMethod::new(cls.get_class_sig_id());
    default_method.set_implementation_signature(reg, sig);
    default_method.set_impl_origin_full_position(FullPosition::DEFAULT);
    cls.default_method_sig_id = default_method.get_method_sig_id();
    cls.add_method(reg, &default_method);
    ark_file.set_default_class_id(cls.get_class_sig_id());
    reg.register_class(cls.get_class_sig_id(), cls.clone());
    ark_file.add_ark_class(&cls);
    reg.record_file_class_add(ark_file.get_file_sig_id(), cls.get_class_sig_id());
}

#[doc(alias = "buildArkFile")]
pub fn build_ark_file(reg: &mut Registry, ir_arena: &mut IrArena, cfgs: &mut Vec<Cfg>, ast_view: AstView<'_>, root: NodeId, ark_file: &mut ArkFile, this_type_id: u32) {
    let AstView { ast, text } = ast_view;
    reg.abort_project_file = false;
    gen_default_ark_class(reg, ark_file);
    let line_starts = build_line_starts(text);
    let mut import_temp = 0u32;
    let mut export_temp = 0u32;
    let statements = ast.get(root).nodes_field("statements");
    let mut deferred_functions: Vec<(NodeId, ArkMethod)> = Vec::new();
    let is_declaration_file = ark_file.absolute_file_path.ends_with(".d.ts") || ark_file.absolute_file_path.ends_with(".d.ets");
    {
        let mut context = FileBuildContext {
            reg: &mut *reg,
            ir_arena: &mut *ir_arena,
            cfgs: &mut *cfgs,
            ast_view,
            line_starts: &line_starts,
            ark_file: &mut *ark_file,
            this_type_id,
            import_temp: &mut import_temp,
            export_temp: &mut export_temp,
            deferred_functions: &mut deferred_functions,
        };
        preregister_top_level_classes(&mut context, &statements, is_declaration_file);
        for &child in &statements {
            if context.reg.abort_project_file {
                return;
            }
            if process_top_level_statement(&mut context, child) {
                return;
            }
        }
    }
    for &child in &statements {
        if ast.get(child).kind == 244 {
            build_file_variable_fields(reg, ast, child, text, ark_file);
        }
    }
    for &child in &statements {
        if ast.get(child).kind == 268 {
            build_global_type_alias(reg, ast, child, text, ark_file.get_file_sig_id(), None);
        }
    }
    if !deferred_functions.is_empty() {
        if reg.defer_function_bodies {
            reg.deferred_function_bodies.extend(deferred_functions);
        } else if let Some(mut default_cls) = ark_file.get_default_class(reg) {
            let bodies_started = std::time::Instant::now();
            for (node, mut mtd) in deferred_functions {
                build_deferred_method_body(reg, ir_arena, cfgs, ast_view, node, ClassTarget { cls: &mut default_cls, this_type_id }, &mut mtd);
            }
            crate::dfx::build_counters::add("build.fn_body", bodies_started.elapsed().as_nanos() as u64);
            reg.register_class(default_class_sig_id(&default_cls), default_cls.clone());
        }
    }
    let exports_started = std::time::Instant::now();
    resolve_export_declaration_types(reg, ark_file);
    crate::dfx::build_counters::add("build.exports", exports_started.elapsed().as_nanos() as u64);
}

struct FileBuildContext<'a> {
    reg: &'a mut Registry,
    ir_arena: &'a mut IrArena,
    cfgs: &'a mut Vec<Cfg>,
    ast_view: AstView<'a>,
    line_starts: &'a [u32],
    ark_file: &'a mut ArkFile,
    this_type_id: u32,
    import_temp: &'a mut u32,
    export_temp: &'a mut u32,
    deferred_functions: &'a mut Vec<(NodeId, ArkMethod)>,
}

fn preregister_top_level_classes(context: &mut FileBuildContext<'_>, statements: &[NodeId], is_declaration_file: bool) {
    // Pre-register top-level class signatures so bodies built earlier in the file can resolve a
    // class declared later in the same file (`new MyDataSource()` before `class MyDataSource`).
    // Declaration files rely on interface/class merging and must keep the normal registration order.
    if is_declaration_file {
        return;
    }
    for &child in statements {
        if !matches!(context.ast_view.ast.get(child).kind, 264 | 267 | 269 | 265) {
            continue;
        }
        let Some(name_node) = context.ast_view.ast.get(child).node_field("name") else {
            continue;
        };
        let Some(name) = context.ast_view.ast.get(name_node).str_field("escapedText") else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let signature = crate::model::ark_signature::ClassSignature::new(name, context.ark_file.get_file_sig_id(), None);
        let id = context.reg.class_sig_canonicalizer.get_or_create_id(&signature) as i32;
        let entry = context.reg.class_sig_name_index.entry(name.to_string()).or_default();
        if !entry.contains(&id) {
            entry.push(id);
        }
    }
}

fn process_top_level_statement(context: &mut FileBuildContext<'_>, child: NodeId) -> bool {
    let kind = context.ast_view.ast.get(child).kind;
    match kind {
        264 | 267 | 269 | 265 => process_top_level_class(context, child),
        174 | 263 => {
            process_top_level_function(context, child);
            false
        }
        270 => process_top_level_namespace(context, child),
        275 | 274 => {
            process_top_level_import(context, child);
            false
        }
        281 => {
            process_top_level_export_declaration(context, child);
            false
        }
        280 => {
            process_top_level_export_assignment(context, child);
            false
        }
        244 => {
            process_top_level_export_variable(context, child);
            false
        }
        268 => {
            process_top_level_export_type_alias(context, child);
            false
        }
        245 => {
            process_top_level_static_mark(context, child);
            false
        }
        _ => false,
    }
}

fn process_top_level_export_declaration(context: &mut FileBuildContext<'_>, child: NodeId) {
    for info in build_export_declaration(
        context.ast_view.ast,
        child,
        context.ast_view.text,
        context.line_starts,
        context.ark_file.get_file_sig_id(),
        context.export_temp,
        context.ir_arena,
    ) {
        context.ark_file.add_export_info(info);
    }
}

fn process_top_level_export_variable(context: &mut FileBuildContext<'_>, child: NodeId) {
    if !is_exported(context.ast_view.ast, child) {
        return;
    }
    for info in build_export_variable_statement(
        context.ast_view.ast,
        child,
        context.ast_view.text,
        context.line_starts,
        context.ark_file.get_file_sig_id(),
        None,
        context.ir_arena,
    ) {
        context.ark_file.add_export_info(info);
    }
}

fn process_top_level_export_type_alias(context: &mut FileBuildContext<'_>, child: NodeId) {
    if !is_exported(context.ast_view.ast, child) {
        return;
    }
    for info in build_export_type_alias_declaration(
        context.ast_view.ast,
        child,
        context.ast_view.text,
        context.line_starts,
        context.ark_file.get_file_sig_id(),
        context.ir_arena,
    ) {
        context.ark_file.add_export_info(info);
    }
}

fn process_top_level_static_mark(context: &mut FileBuildContext<'_>, child: NodeId) {
    let Some(expr) = context.ast_view.ast.get(child).node_field("expression") else {
        return;
    };
    if context.ast_view.ast.get(expr).kind == 10 && context.ast_view.ast.get(expr).str_field("text").unwrap_or("").trim() == crate::base::names::synthetic::ARKTS_STATIC_MARK {
        context.ark_file.set_language(language::ARKTS1_2);
    }
}

fn process_top_level_class(context: &mut FileBuildContext<'_>, child: NodeId) -> bool {
    let mut cls = ArkClass::new(context.ark_file.get_file_sig_id(), None);
    let class_started = std::time::Instant::now();
    build_normal_ark_class(
        context.reg,
        context.ir_arena,
        context.cfgs,
        context.ast_view,
        child,
        ClassTarget {
            cls: &mut cls,
            this_type_id: context.this_type_id,
        },
    );
    crate::dfx::build_counters::add("build.class", class_started.elapsed().as_nanos() as u64);
    if context.reg.abort_project_file {
        return true;
    }
    context.reg.register_class(cls.get_class_sig_id(), cls.clone());
    context.ark_file.add_ark_class(&cls);
    context.reg.record_file_class_add(context.ark_file.get_file_sig_id(), cls.get_class_sig_id());
    let mods = cls.get_modifiers();
    if mods & modifier_type::EXPORT != 0 {
        let origin = full_position_from_node(context.ast_view.ast, child, context.ast_view.text, context.line_starts);
        let name = cls.get_name(context.reg);
        context.ark_file.add_export_info(build_export_info(
            &name,
            export_type::CLASS,
            mods,
            Some(ExportRef::Class(cls.get_class_sig_id() as u32)),
            origin,
            context.ark_file.get_file_sig_id(),
            context.ir_arena,
        ));
    }
    false
}

fn process_top_level_function(context: &mut FileBuildContext<'_>, child: NodeId) {
    let mut default_cls = match context.ark_file.get_default_class(context.reg) {
        Some(c) => c,
        None => return,
    };
    let signature_started = std::time::Instant::now();
    let mtd = build_ark_method_signature_from_class(context.reg, context.ast_view.ast, child, context.ast_view.text, &mut default_cls, None);
    crate::dfx::build_counters::add("build.fn_sig", signature_started.elapsed().as_nanos() as u64);
    context.reg.register_class(default_cls.get_class_sig_id(), default_cls.clone());
    if is_exported(context.ast_view.ast, child) {
        if let Some(sig_id) = mtd.get_method_sig_id() {
            let mods = crate::frontend::arkts::builder::builder_utils::build_modifiers(context.ast_view.ast, child);
            let name = mtd.get_name(context.reg);
            let origin = full_position_from_node(context.ast_view.ast, child, context.ast_view.text, context.line_starts);
            context.ark_file.add_export_info(build_export_info(
                &name,
                export_type::METHOD,
                mods,
                Some(ExportRef::Method(sig_id)),
                origin,
                context.ark_file.get_file_sig_id(),
                context.ir_arena,
            ));
        }
    }
    context.deferred_functions.push((child, mtd));
}

fn process_top_level_namespace(context: &mut FileBuildContext<'_>, child: NodeId) -> bool {
    let namespace_started = std::time::Instant::now();
    build_and_collect_namespace(
        context.reg,
        context.ir_arena,
        context.cfgs,
        context.ast_view,
        child,
        NamespaceSource {
            line_starts: context.line_starts,
            this_type_id: context.this_type_id,
        },
        NsParent::File(context.ark_file),
    );
    crate::dfx::build_counters::add("build.namespace", namespace_started.elapsed().as_nanos() as u64);
    context.reg.abort_project_file
}

fn process_top_level_import(context: &mut FileBuildContext<'_>, child: NodeId) {
    for info in build_import_info(
        context.ast_view.ast,
        child,
        context.ast_view.text,
        context.line_starts,
        context.ark_file,
        context.import_temp,
        context.ir_arena,
    ) {
        context.ark_file.add_import_info(info);
    }
    if let Some(mut reg_file) = context.reg.file_sig_canonicalizer.get_model(context.ark_file.get_file_sig_id() as usize).cloned() {
        for info in context.ark_file.get_import_infos() {
            reg_file.add_import_info(info);
        }
        context.reg.register_file(context.ark_file.get_file_sig_id(), reg_file);
    }
}

fn process_top_level_export_assignment(context: &mut FileBuildContext<'_>, child: NodeId) {
    let is_export_equals = context.ast_view.ast.get(child).bool_field("isExportEquals");
    let plain_identifier = context
        .ast_view
        .ast
        .get(child)
        .node_field("expression")
        .map(|expr| context.ast_view.ast.get(expr).kind == 79)
        .unwrap_or(false);
    for mut info in build_export_assignment(
        context.ast_view.ast,
        child,
        context.ast_view.text,
        context.line_starts,
        context.ark_file.get_file_sig_id(),
        context.ir_arena,
    ) {
        if !is_export_equals && plain_identifier {
            info.set_export_clause_type(crate::model::ark_export::export_type::LOCAL);
        }
        if let Some(crate::model::ark_export::ExportRef::Local(name)) = info.ark_export.clone() {
            if let Some(import) = context.ark_file.get_import_infos().into_iter().find(|import| import.get_import_clause_name() == name) {
                info.name_before_as = Some(context.ir_arena.intern_shared(&import.get_origin_name()));
            }
        }
        context.ark_file.add_export_info(info);
    }
}

fn build_global_type_alias(reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16], declaring_file_id: i32, declaring_namespace_sig_id: Option<i32>) -> Option<u32> {
    let name = ast.get(node).node_field("name").map(|n| ast.get(n).str_field("escapedText").unwrap_or("").to_string())?;
    if name.is_empty() {
        return None;
    }
    let right_node = ast.get(node).node_field("type")?;
    if contains_type_literal(ast, right_node, 0) && !is_mapped_type_literal(ast, right_node) {
        return None;
    }
    let type_params = ast.get(node).nodes_field("typeParameters");
    for type_param in &type_params {
        for field in ["default", "constraint"] {
            if let Some(child) = ast.get(*type_param).node_field(field)
                && contains_type_literal(ast, child, 0)
            {
                return None;
            }
        }
    }
    let generic_ctx = crate::frontend::arkts::builder::ts_node2_type::TypeBuildContext::method(&[], &[])
        .with_declaring(declaring_file_id, declaring_namespace_sig_id)
        .with_builtin_object_stub(true);
    let generic_ids = crate::frontend::arkts::builder::ts_node2_type::build_type_parameters(reg, ast, &type_params, text, &generic_ctx);
    let mut ctx = crate::frontend::arkts::builder::ts_node2_type::TypeBuildContext::method(&generic_ids, &[])
        .with_declaring(declaring_file_id, declaring_namespace_sig_id)
        .with_object_as_unknown(true);
    if ast.get(right_node).kind == 187 {
        ctx = ctx.with_type_literal_generics(&generic_ids);
    }
    let original_type_id = if let Some(spec) = crate::frontend::arkts::builder::ts_node2_type::import_type_spec(ast, right_node, text) {
        reg.unclear_reference_type_id(&spec, None)
    } else {
        let type_id = crate::frontend::arkts::builder::ts_node2_type::ts_node2_type(reg, ast, right_node, text, &ctx, None);
        crate::frontend::arkts::builder::ts_node2_type::normalize_ir_keyword_types(reg, type_id)
    };
    let generic_opt = if generic_ids.is_empty() { None } else { Some(generic_ids) };
    let default_class_sig = crate::model::ark_signature::ClassSignature::new(crate::base::names::synthetic::DEFAULT_ARK_CLASS_NAME, declaring_file_id, None);
    let default_class_id = reg.class_sig_canonicalizer.get_existing_id(&default_class_sig);
    let method_sig_id = if default_class_id >= 0 {
        reg.class_sig_canonicalizer
            .get_model(default_class_id as usize)
            .and_then(|class| class.default_method_sig_id)
            .unwrap_or(0)
    } else {
        0
    };
    let alias_id = reg.alias_type_id(method_sig_id, &name, original_type_id, generic_opt, None);
    reg.type_alias_defs.entry(name).or_insert(crate::base::ids::TypeId::new(alias_id).expect("type id is valid"));
    Some(alias_id)
}

pub(crate) fn is_mapped_type_literal(ast: &Arena, node: NodeId) -> bool {
    ast.get(node).kind == 187
        && ast
            .get(node)
            .nodes_field("members")
            .iter()
            .any(|&member| ast.get(member).node_field("name").map(|name| ast.get(name).kind == 166).unwrap_or(false))
}

fn contains_type_literal(ast: &Arena, node: NodeId, depth: usize) -> bool {
    if depth > 8 {
        return true;
    }
    let current = ast.get(node);
    if current.kind == 187 {
        return true;
    }
    for (_, value) in &current.fields {
        match value {
            arkanalyzer_parser::ast::FieldValue::Node(Some(child)) => {
                if contains_type_literal(ast, *child, depth + 1) {
                    return true;
                }
            }
            arkanalyzer_parser::ast::FieldValue::Nodes(children) if children.iter().any(|child| contains_type_literal(ast, *child, depth + 1)) => {
                return true;
            }
            _ => {}
        }
    }
    false
}

fn default_class_sig_id(cls: &crate::model::ark_class::ArkClass) -> i32 {
    cls.get_class_sig_id()
}

fn resolve_export_declaration_types(reg: &mut Registry, ark_file: &mut crate::model::ark_file::ArkFile) {
    let infos = ark_file.get_export_infos();
    for mut info in infos {
        if info.get_export_clause_type() != crate::model::ark_export::export_type::UNKNOWN {
            continue;
        }
        let Some(from) = info.get_from().map(|value| value.to_string()) else {
            let origin = info.get_origin_name();
            if let Some(target) = crate::frontend::arkts::builder::ark_method_builder::find_class_in_file(reg, ark_file, &origin) {
                info.ark_export = Some(crate::model::ark_export::ExportRef::Class(target.get_class_sig_id() as u32));
                info.set_export_clause_type(crate::model::ark_export::export_type::CLASS);
                ark_file.add_export_info(info);
            } else if info.base.get_modifiers() & crate::model::ark_base_model::modifier_type::TYPE != 0 {
                info.set_export_clause_type(crate::model::ark_export::export_type::TYPE);
                ark_file.add_export_info(info);
            }
            continue;
        };
        let Some(target) = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(reg, ark_file, &from) else {
            continue;
        };
        let origin = info.get_origin_name();
        if let Some(class) = crate::frontend::arkts::builder::ark_method_builder::find_class_in_file(reg, &target, &origin) {
            info.ark_export = Some(crate::model::ark_export::ExportRef::Class(class.get_class_sig_id() as u32));
            info.set_export_clause_type(crate::model::ark_export::export_type::CLASS);
            ark_file.add_export_info(info);
        }
    }
}

fn build_file_variable_fields(reg: &mut Registry, ast: &Arena, statement: NodeId, text: &[u16], ark_file: &ArkFile) {
    if reg.building_project_file {
        return;
    }
    let Some(mut default_cls) = ark_file.get_default_class(reg) else {
        return;
    };
    let Some(list) = ast.get(statement).node_field("declarationList") else {
        return;
    };
    let class_sig_id = default_cls.get_class_sig_id();
    for declaration in ast.get(list).nodes_field("declarations") {
        let Some(name_node) = ast.get(declaration).node_field("name") else {
            continue;
        };
        if ast.get(name_node).kind != 79 {
            continue;
        }
        let name = ast.get(name_node).str_field("escapedText").unwrap_or("").to_string();
        if name.is_empty() {
            continue;
        }
        let type_id = match ast.get(declaration).node_field("type") {
            Some(type_node) => {
                let scope = [class_sig_id.max(0) as u32];
                let mut ctx = crate::frontend::arkts::builder::ts_node2_type::TypeBuildContext::class(&scope).with_declaring(ark_file.get_file_sig_id(), None);
                ctx.declaring_class_sig_id = class_sig_id;
                crate::frontend::arkts::builder::ts_node2_type::ts_node2_type(reg, ast, type_node, text, &ctx, None)
            }
            None => reg.unknown_type_id(),
        };
        let field_sig = FieldSignature::new_class(&name, class_sig_id, type_id, true, None);
        let mut field = ArkField::new(class_sig_id);
        field.set_signature(reg, &field_sig);
        default_cls.add_field(&field);
    }
    reg.register_class(class_sig_id, default_cls);
}
