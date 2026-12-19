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

use crate::base::ir::{IrArena, StmtKind};
use crate::base::names::source::TEMP_EXPORT_ALL_PREFIX;
use crate::base::position::FullPosition;
use crate::base::r#type::type_to_string;
use crate::graph::cfg::Cfg;
use crate::model::ark_base_model::modifiers2string_array;
use crate::model::ark_class::{ArkClass, class_category};
use crate::model::ark_export::{ExportInfo, export_type};
use crate::model::ark_field::{ArkField, field_category};
use crate::model::ark_file::ArkFile;
use crate::model::ark_import::{ImportInfo, import_type};
use crate::model::ark_method::ArkMethod;
use crate::model::ark_namespace::ArkNamespace;
use crate::registry::Registry;
use crate::scene::Scene;
use indexmap::IndexMap;

struct CodeBuffer {
    output: String,
    indent: String,
}

impl CodeBuffer {
    fn new(indent: &str) -> Self {
        Self {
            output: String::new(),
            indent: indent.to_string(),
        }
    }
    fn write(&mut self, s: &str) {
        self.output.push_str(s);
    }
    fn write_line(&mut self, s: &str) {
        self.output.push_str(s);
        self.output.push('\n');
    }
    fn write_space(&mut self, s: &str) {
        if !s.is_empty() {
            self.output.push_str(s);
            self.output.push(' ');
        }
    }
    fn write_indent(&mut self) {
        self.output.push_str(&self.indent);
    }
    fn inc_indent(&mut self) {
        self.indent.push_str("  ");
    }
    fn dec_indent(&mut self) {
        if self.indent.len() >= 2 {
            self.indent.truncate(self.indent.len() - 2);
        }
    }
}

fn modifiers_to_string(modifiers: u32) -> String {
    modifiers2string_array(modifiers).join(" ")
}

fn class_origin_type_to_string(category: u32) -> &'static str {
    match category {
        class_category::CLASS => "class",
        class_category::STRUCT => "struct",
        class_category::INTERFACE => "interface",
        class_category::ENUM => "enum",
        class_category::TYPE_LITERAL => "typeliteral",
        class_category::OBJECT => "object",
        _ => "class",
    }
}

fn resolve_method_name(name: &str) -> String {
    if name == "_Constructor" {
        return "constructor".to_string();
    }
    if let Some(rest) = name.strip_prefix("Get-") {
        return format!("get {}", rest);
    }
    if let Some(rest) = name.strip_prefix("Set-") {
        return format!("set {}", rest);
    }
    name.to_string()
}

#[doc(alias = "dumpFileToIr")]
pub fn dump_file_to_ir(scene: &mut Scene, ark_file: &ArkFile) -> String {
    let string_type_id = scene.registry.string_type_id();
    dump_file_to_ir_with(scene, ark_file, string_type_id)
}

/// IR dump that takes a read-only scene; the caller supplies the precomputed string type id.
#[doc(alias = "dumpFileToIrWith")]
pub fn dump_file_to_ir_with(scene: &Scene, ark_file: &ArkFile, string_type_id: u32) -> String {
    let reg = &scene.registry;
    let mut items: Vec<(i32, i32, String)> = Vec::new();
    for (line, dumped) in dump_imports(&ark_file.get_import_infos()) {
        items.push((line, 0, dumped));
    }
    for ns in ark_file.get_namespaces(reg) {
        let line = ns.origin_full_positions.first().map(|p| p.get_first_line()).unwrap_or(0);
        let dumped = dump_namespace(reg, &scene.ir_arena, &scene.cfgs, string_type_id, &ns, "");
        items.push((line, 0, dumped));
    }
    for cls in ark_file.get_classes(reg) {
        let line = cls.get_origin_full_position().map(|p| p.get_first_line()).unwrap_or(0);
        let dumped = dump_class(reg, &scene.ir_arena, &scene.cfgs, string_type_id, &cls, "");
        let priority = if cls.get_category() == class_category::TYPE_LITERAL { 0 } else { 1 };
        items.push((line, priority, dumped));
    }
    for info in ark_file.get_export_infos() {
        if info.get_from().is_some() && info.get_export_clause_name().starts_with(TEMP_EXPORT_ALL_PREFIX) {
            continue;
        }
        let line = info.get_origin_full_position().get_first_line();
        let dumped = dump_export(reg, &info, "");
        items.push((line, 0, dumped));
    }
    items.sort_by_key(|(line, seq, _)| (*line, *seq));
    let mut out = String::new();
    for (_, _, dumped) in items {
        out.push_str(&dumped);
    }
    out
}

fn dump_imports(infos: &[ImportInfo]) -> Vec<(i32, String)> {
    let mut groups: IndexMap<String, Vec<ImportInfo>> = IndexMap::new();
    for info in infos {
        let key = format!("{}-{}", info.origin_full_position.get_first_line(), info.get_from().unwrap_or(""));
        groups.entry(key).or_default().push(info.clone());
    }
    let mut result = Vec::new();
    for (_, group) in groups {
        let line = group[0].origin_full_position.get_first_line();
        result.push((line, dump_import_group(&group)));
    }
    result
}

fn dump_import_group(infos: &[ImportInfo]) -> String {
    let mut buf = CodeBuffer::new("");
    let mut clause_names: Vec<String> = Vec::new();
    let mut named_imports: Vec<String> = Vec::new();
    for info in infos {
        match info.get_import_type_tag() {
            import_type::IDENTIFIER_IMPORT => clause_names.push(info.get_import_clause_name().to_string()),
            import_type::NAMED_IMPORTS_IMPORT => {
                if let Some(before) = info.get_name_before_as() {
                    named_imports.push(format!("{} as {}", before, info.get_import_clause_name()));
                } else {
                    named_imports.push(info.get_import_clause_name().to_string());
                }
            }
            import_type::NAMESPACE_IMPORT => clause_names.push(format!("* as {}", info.get_import_clause_name())),
            import_type::EQUALS_IMPORT => {
                buf.write_indent();
                buf.write_line(&format!("import {} =  require('{}');", info.get_import_clause_name(), info.get_from().unwrap_or("")));
            }
            _ => {
                buf.write_indent();
                buf.write_line(&format!("import '{}';", info.get_from().unwrap_or("")));
            }
        }
    }
    if !named_imports.is_empty() {
        clause_names.push(format!("{{{}}}", named_imports.join(", ")));
    }
    buf.write_indent();
    buf.write_line(&format!("import {} from '{}';", clause_names.join(", "), infos[0].get_from().unwrap_or("")));
    buf.output
}

fn dump_export(reg: &Registry, info: &ExportInfo, indent: &str) -> String {
    let from = info.get_from();
    let clause_type = info.get_export_clause_type();
    // TS prints `export {ns as default}` when the default export names a namespace declared
    // in the same file, even though its export clause type is LOCAL.
    let default_namespace = info.get_export_clause_name() == "default"
        && info
            .get_name_before_as()
            .map(|name| {
                reg.namespace_name_index
                    .get(name)
                    .map(|ids| {
                        ids.iter().any(|id| {
                            reg.namespace_sig_canonicalizer
                                .get_model((*id).max(0) as usize)
                                .map(|namespace| namespace.declaring_file_id == info.declaring_file_id)
                                .unwrap_or(false)
                        })
                    })
                    .unwrap_or(false)
            })
            .unwrap_or(false);
    if from.is_none() && !default_namespace && (info.base.is_export() || clause_type == export_type::LOCAL || clause_type == export_type::TYPE) {
        return String::new();
    }
    let mut buf = CodeBuffer::new(indent);
    let clause_name = info.get_export_clause_name();
    if clause_name.starts_with(TEMP_EXPORT_ALL_PREFIX) {
        buf.write_indent();
        buf.write("export *");
    } else if info.get_name_before_as() == Some("*") {
        buf.write_indent();
        buf.write(&format!("export * as {}", clause_name));
    } else if let Some(before) = info.get_name_before_as() {
        buf.write(&format!("export {{{} as {}}}", before, clause_name));
    } else {
        buf.write(&format!("export {{{}}}", clause_name));
    }
    if let Some(f) = from {
        buf.write(&format!(" from '{}'", f));
    }
    buf.write_line(";");
    buf.output
}

fn dump_namespace(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, ns: &ArkNamespace, indent: &str) -> String {
    let mut buf = CodeBuffer::new(indent);
    buf.write_indent();
    buf.write_space(&modifiers_to_string(ns.get_modifiers()));
    buf.write_line(&format!("namespace {} {{", ns.get_name(reg)));
    buf.inc_indent();
    let inner_indent = buf.indent.clone();
    let mut items: Vec<(i32, String)> = Vec::new();
    for cls in ns.get_classes(reg) {
        let line = cls.get_origin_full_position().map(|p| p.get_first_line()).unwrap_or(0);
        items.push((line, dump_class(reg, arena, cfgs, string_type_id, &cls, &inner_indent)));
    }
    for child_ns in ns.get_namespaces(reg) {
        let line = child_ns.origin_full_positions.first().map(|p| p.get_first_line()).unwrap_or(0);
        items.push((line, dump_namespace(reg, arena, cfgs, string_type_id, &child_ns, &inner_indent)));
    }
    for info in ns.get_export_infos() {
        let line = info.get_origin_full_position().get_first_line();
        items.push((line, dump_export(reg, &info, &inner_indent)));
    }
    items.sort_by_key(|(line, _)| *line);
    for (_, dumped) in items {
        buf.write(&dumped);
    }
    buf.dec_indent();
    buf.write_indent();
    buf.write_line("}");
    buf.output
}

fn dump_class(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, cls: &ArkClass, indent: &str) -> String {
    let mut buf = CodeBuffer::new(indent);
    for d in cls.get_decorators() {
        buf.write_indent();
        buf.write_line(&d.to_string_repr());
    }
    buf.write_indent();
    buf.write_space(&modifiers_to_string(cls.get_modifiers()));
    buf.write(&format!("{} ", class_origin_type_to_string(cls.get_category())));
    buf.write(&cls.get_name(reg));
    if let Some(gids) = cls.get_generic_type_ids() {
        if !gids.is_empty() {
            let strs: Vec<String> = gids.iter().map(|&id| type_to_string(reg, id)).collect();
            buf.write(&format!("<{}>", strs.join(", ")));
        }
    }
    let super_name = cls.get_super_class_name();
    if !super_name.is_empty() && !cls.has_component_decorator() {
        buf.write(&format!(" extends {}", super_name));
    }
    let impls = cls.get_implemented_interface_names();
    if !impls.is_empty() {
        buf.write(&format!(" implements {}", impls.join(", ")));
    }
    buf.write_line(" {");
    buf.inc_indent();
    let inner_indent = buf.indent.clone();

    let mut fields: Vec<(i32, String)> = Vec::new();
    for f in cls.get_fields(reg) {
        let line = f.get_origin_full_position().get_first_line();
        fields.push((line, dump_field(reg, &f, &inner_indent)));
    }
    fields.sort_by_key(|(line, _)| *line);
    let mut methods: Vec<(i32, String)> = Vec::new();
    for m in cls.get_methods(reg, true) {
        let line = method_get_line(reg, arena, cfgs, &m);
        methods.push((line, dump_method(reg, arena, cfgs, string_type_id, &m, &inner_indent)));
    }
    methods.sort_by_key(|(line, _)| *line);

    let mut is_first_method = true;
    let mut has_field = false;
    for (_, dumped) in &fields {
        has_field = true;
        buf.write(dumped);
    }
    for (_, dumped) in &methods {
        if !is_first_method || has_field {
            buf.write_line("");
        } else {
            is_first_method = false;
        }
        buf.write(dumped);
    }
    buf.dec_indent();
    buf.write_indent();
    buf.write_line("}");
    buf.output
}

fn dump_field(reg: &Registry, field: &ArkField, indent: &str) -> String {
    let mut buf = CodeBuffer::new(indent);
    for d in field.get_decorators() {
        buf.write_indent();
        buf.write_line(&d.to_string_repr());
    }
    buf.write_indent();
    let category = field.get_category();
    if category != field_category::ENUM_MEMBER {
        buf.write_space(&modifiers_to_string(field.get_modifiers()));
    }
    buf.write(&field.get_name(reg));
    if field.get_question_token() {
        buf.write("?");
    }
    if field.get_exclamation_token() {
        buf.write("!");
    }
    let type_id = field.get_type_id(reg);
    if type_id != 0 && category != field_category::ENUM_MEMBER {
        buf.write(&format!(": {}", type_to_string(reg, type_id)));
    }
    if category == field_category::ENUM_MEMBER {
        buf.write_line(",");
    } else {
        buf.write_line("");
    }
    buf.output
}

fn method_get_line(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], method: &ArkMethod) -> i32 {
    let line = method.get_impl_origin_full_position().map(|p| p.get_first_line()).unwrap_or(0);
    if line > 0 {
        return line;
    }
    if let Some(body) = method.get_body()
        && let Some(cfg_id) = body.get_cfg()
    {
        let cfg = &cfgs[cfg_id as usize];
        for s in cfg.iter_stmts().rev() {
            if let Some(p) = cfg_stmt_origin_position(arena, s)
                && p.get_first_line() > 0
            {
                return p.get_first_line();
            }
        }
    }
    let _ = reg;
    line
}

fn cfg_stmt_origin_position(arena: &IrArena, s: crate::base::ir::StmtId) -> Option<FullPosition> {
    arena.stmt(s).common.get_origin_full_position()
}

fn dump_method(reg: &Registry, arena: &IrArena, cfgs: &[Cfg], string_type_id: u32, method: &ArkMethod, indent: &str) -> String {
    let mut buf = CodeBuffer::new(indent);
    for d in method.get_decorators() {
        buf.write_indent();
        buf.write_line(&d.to_string_repr());
    }
    buf.write_indent();
    buf.write(&method_proto_to_string(reg, method));
    let body = match method.get_body() {
        Some(b) => b,
        None => {
            buf.write_line("");
            return buf.output;
        }
    };
    buf.write_line(" {");
    buf.inc_indent();
    if let Some(cfg_id) = body.get_cfg() {
        dump_cfg_into(&mut buf, reg, arena, &cfgs[cfg_id as usize], string_type_id);
    }
    buf.dec_indent();
    buf.write_indent();
    buf.write_line("}");
    buf.output
}

fn method_proto_to_string(reg: &Registry, method: &ArkMethod) -> String {
    let mut code = String::new();
    let mods = modifiers_to_string(method.get_modifiers());
    if !mods.is_empty() {
        code.push_str(&mods);
        code.push(' ');
    }
    if method.get_asterisk_token() {
        code.push_str("* ");
    }
    code.push_str(&resolve_method_name(&method.get_name(reg)));
    if let Some(gids) = method.get_generic_type_ids() {
        if !gids.is_empty() {
            let strs: Vec<String> = gids.iter().map(|&id| type_to_string(reg, id)).collect();
            code.push_str(&format!("<{}>", strs.join(", ")));
        }
    }
    let params: Vec<String> = method
        .get_parameters(reg)
        .iter()
        .map(|p| {
            let mut s = if p.rest_flag { format!("...{}", p.name) } else { p.name.clone() };
            if p.optional {
                s.push('?');
            }
            s.push_str(&format!(": {}", type_to_string(reg, p.type_id)));
            s
        })
        .collect();
    code.push_str(&format!("({})", params.join(", ")));
    code.push_str(&format!(": {}", type_to_string(reg, method.get_return_type_id(reg))));
    code
}

fn dump_cfg_into(buf: &mut CodeBuffer, reg: &Registry, arena: &IrArena, cfg: &Cfg, string_type_id: u32) {
    let mut is_first = true;
    for bid in &cfg.block_order {
        if !is_first {
            buf.write_line("");
        }
        let block = &cfg.blocks[bid.get() as usize];
        buf.write_indent();
        buf.write_line(&format!("label{}:", block.id));
        buf.inc_indent();
        let succ = &block.successor_blocks;
        if succ.len() == 1 {
            for &s in &block.stmts {
                buf.write_indent();
                buf.write_line(&arena.stmt_to_string(reg, s, string_type_id));
            }
            buf.write_indent();
            buf.write_line(&format!("goto label{}", cfg.blocks[succ[0].get() as usize].id));
        } else if succ.len() == 2 {
            dump_conditional_block(buf, reg, arena, cfg, block, string_type_id);
        } else {
            for &s in &block.stmts {
                buf.write_indent();
                buf.write_line(&arena.stmt_to_string(reg, s, string_type_id));
            }
        }
        buf.dec_indent();
        is_first = false;
    }
}

fn dump_conditional_block(buf: &mut CodeBuffer, reg: &Registry, arena: &IrArena, cfg: &Cfg, block: &crate::graph::cfg::BasicBlock, string_type_id: u32) {
    for &s in &block.stmts {
        buf.write_indent();
        if matches!(arena.stmt(s).kind, StmtKind::If { .. }) {
            buf.write_line(&format!(
                "{} goto label{} label{}",
                arena.stmt_to_string(reg, s, string_type_id),
                cfg.blocks[block.successor_blocks[0].get() as usize].id,
                cfg.blocks[block.successor_blocks[1].get() as usize].id
            ));
        } else {
            buf.write_line(&arena.stmt_to_string(reg, s, string_type_id));
        }
    }
}

#[doc(alias = "dumpFileToDot")]
pub fn dump_file_to_dot(scene: &mut Scene, ark_file: &ArkFile) -> String {
    let string_type_id = scene.registry.string_type_id();
    dump_file_to_dot_with(scene, ark_file, string_type_id)
}

/// DOT dump that takes a read-only scene; the caller supplies the precomputed string type id.
#[doc(alias = "dumpFileToDotWith")]
pub fn dump_file_to_dot_with(scene: &Scene, ark_file: &ArkFile, string_type_id: u32) -> String {
    let mut out = String::new();
    out.push_str(&format!("digraph \"{}\" {{\n", dot_escape(&ark_file.get_name(&scene.registry))));
    for namespace in ark_file.get_namespaces(&scene.registry) {
        dump_namespace_dot(scene, string_type_id, &namespace, &mut out);
    }
    for class in ark_file.get_classes(&scene.registry) {
        dump_class_dot(scene, string_type_id, &class, &mut out);
    }
    out.push_str("}\n");
    out
}

fn dump_namespace_dot(scene: &Scene, string_type_id: u32, namespace: &ArkNamespace, out: &mut String) {
    for class in namespace.get_classes(&scene.registry) {
        dump_class_dot(scene, string_type_id, &class, out);
    }
    for child in namespace.get_namespaces(&scene.registry) {
        dump_namespace_dot(scene, string_type_id, &child, out);
    }
}

fn dump_class_dot(scene: &Scene, string_type_id: u32, class: &ArkClass, out: &mut String) {
    for method in class.get_methods(&scene.registry, false) {
        dump_method_dot(scene, string_type_id, &method, out);
    }
}

fn dump_method_dot(scene: &Scene, string_type_id: u32, method: &ArkMethod, out: &mut String) {
    let signature = method.get_signature(&scene.registry).map(|signature| signature.to_string_repr(&scene.registry)).unwrap_or_default();
    let prefix = format!("Node{}", string_hash_code(&signature));
    out.push_str(&format!("subgraph \"cluster_{}\" {{\n", dot_escape(&signature)));
    out.push_str(&format!("  label=\"{}\";\n", dot_escape(&signature)));
    let cfg_id = match method.get_body().and_then(|body| body.get_cfg()) {
        Some(id) => id,
        None => {
            out.push_str("}\n");
            return;
        }
    };
    let cfg = &scene.cfgs[cfg_id as usize];
    let mut names = std::collections::HashMap::new();
    for (index, block_id) in cfg.get_blocks().enumerate() {
        let block = &cfg.blocks[block_id.get() as usize];
        let name = format!("{prefix}{index}");
        names.insert(block_id, name.clone());
        out.push_str(&format!("  {} [label=\"{}\"];\n", name, dot_block_label(scene, string_type_id, block)));
    }
    for block_id in cfg.get_blocks() {
        let block = &cfg.blocks[block_id.get() as usize];
        let Some(from) = names.get(&block_id) else { continue };
        for &successor in &block.successor_blocks {
            if let Some(to) = names.get(&successor) {
                out.push_str(&format!("  {from} -> {to};\n"));
            }
        }
        if let Some(exceptional) = block.exceptional_successor_blocks() {
            for to in exceptional.iter().filter_map(|successor| names.get(successor)) {
                out.push_str(&format!("  {from} -> {to}[style=\"dotted\"];\n"));
            }
        }
    }
    out.push_str("}\n");
}

fn dot_block_label(scene: &Scene, string_type_id: u32, block: &crate::graph::cfg::BasicBlock) -> String {
    let mut parts = vec![format!("id:{}", block.id)];
    for &stmt_id in &block.stmts {
        parts.push(scene.ir_arena.stmt_to_string(&scene.registry, stmt_id, string_type_id).replace('"', "\\\""));
    }
    parts.join("\n      ")
}

fn dot_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}

fn string_hash_code(value: &str) -> u32 {
    let hash: i64 = value.encode_utf16().map(|code| code as i64).sum();
    hash.unsigned_abs() as u32
}
