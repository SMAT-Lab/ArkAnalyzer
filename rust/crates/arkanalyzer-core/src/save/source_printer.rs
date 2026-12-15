use crate::base::r#type::type_to_string;
use crate::common::registry::Registry;
use crate::model::ark_class::ArkClass;
use crate::model::ark_field::ArkField;
use crate::model::ark_file::ArkFile;
use crate::model::ark_import::ImportInfo;
use crate::model::ark_method::ArkMethod;
use crate::model::ark_namespace::ArkNamespace;
use crate::scene::Scene;

const INDENT: &str = "  ";

fn type_to_source(reg: &Registry, type_id: u32) -> String {
    use crate::base::r#type::TypeData;
    match reg.type_canonicalizer.get(type_id) {
        Some(TypeData::Class { temp_sig_id, .. }) => {
            if let Some(temp_id) = temp_sig_id {
                if let Some(signature) = reg.temp_class_sig_canonicalizer.get(temp_id as usize) {
                    return signature.class_name.clone();
                }
            }
            let fallback = type_to_string(reg, type_id);
            let last_segment = fallback.rsplit(['.', '/', ':']).find(|segment| !segment.trim().is_empty()).unwrap_or("").trim().to_string();
            if last_segment.is_empty() { String::new() } else { last_segment }
        }
        Some(TypeData::Array { base_type_id, dimension, .. }) => {
            let element = type_to_source(reg, base_type_id);
            if element.is_empty() {
                String::new()
            } else {
                format!("{element}{}", "[]".repeat(dimension.max(1) as usize))
            }
        }
        Some(TypeData::Generic { name, .. }) => name.clone(),
        Some(TypeData::Union { type_ids, .. }) => type_ids.iter().map(|&id| type_to_source(reg, id)).filter(|text| !text.is_empty()).collect::<Vec<String>>().join(" | "),
        _ => type_to_string(reg, type_id),
    }
}

fn render_imports(file: &ArkFile) -> String {
    let mut out = String::new();
    let mut grouped: indexmap::IndexMap<String, Vec<ImportInfo>> = indexmap::IndexMap::new();
    for info in file.get_import_infos() {
        let from = info.get_from().unwrap_or("").to_string();
        grouped.entry(from).or_default().push(info);
    }
    for (from, infos) in grouped {
        if from.is_empty() {
            continue;
        }
        let mut default_local = String::new();
        let mut namespace_local = String::new();
        let mut named: Vec<String> = Vec::new();
        for info in &infos {
            let origin = info.get_origin_name();
            let local = info.get_import_clause_name().to_string();
            match info.get_import_type() {
                "NamespaceImport" => namespace_local = local,
                "Identifier" => default_local = local,
                _ => {
                    if origin == local {
                        named.push(origin);
                    } else {
                        named.push(format!("{origin} as {local}"));
                    }
                }
            }
        }
        let mut clause = String::new();
        if !default_local.is_empty() {
            clause.push_str(&default_local);
        }
        if !namespace_local.is_empty() {
            if !clause.is_empty() {
                clause.push_str(", ");
            }
            clause.push_str(&format!("* as {namespace_local}"));
        }
        if !named.is_empty() {
            if !clause.is_empty() {
                clause.push_str(", ");
            }
            clause.push_str(&format!("{{ {} }}", named.join(", ")));
        }
        if clause.is_empty() {
            continue;
        }
        out.push_str(&format!("import {clause} from '{from}';\n"));
    }
    out
}

fn render_export_lines(file: &ArkFile) -> String {
    let mut lines: Vec<String> = Vec::new();
    for info in file.get_export_infos() {
        let clause = info.get_export_clause_name();
        if clause.starts_with(crate::common::ts_const::TEMP_EXPORT_ALL_PREFIX) || info.base.is_export() {
            continue;
        }
        let before = info.get_name_before_as();
        let body = match before {
            Some(name) if name != clause => format!("export {{ {} as {} }};", name, clause),
            _ => format!("export {{ {clause} }};"),
        };
        match info.get_from() {
            Some(from) => lines.push(format!("{body} from '{from}';").replace(" };", " }")),
            None => lines.push(body),
        }
    }
    lines.join("\n")
}

fn class_header(reg: &Registry, class: &ArkClass) -> String {
    let mut header = String::new();
    if class.get_modifiers() & crate::model::ark_base_model::modifier_type::EXPORT != 0 {
        header.push_str("export ");
    }
    let keyword = match class.get_category() {
        crate::model::ark_class::class_category::INTERFACE => "interface",
        crate::model::ark_class::class_category::ENUM => "enum",
        crate::model::ark_class::class_category::STRUCT => "struct",
        _ => "class",
    };
    header.push_str(keyword);
    header.push(' ');
    header.push_str(&class.get_name(reg));
    if let Some(generics) = class.get_generic_type_ids() {
        if !generics.is_empty() {
            let names: Vec<String> = generics.iter().map(|&id| type_to_string(reg, id)).collect();
            header.push_str(&format!("<{}>", names.join(", ")));
        }
    }
    let super_name = class.get_super_class_name();
    if !super_name.is_empty() {
        header.push_str(&format!(" extends {super_name}"));
    }
    let interfaces = class.get_implemented_interface_names();
    if !interfaces.is_empty() {
        header.push_str(&format!(" implements {}", interfaces.join(", ")));
    }
    header
}

fn render_field(reg: &Registry, field: &ArkField) -> String {
    let mut line = String::new();
    let modifiers = field.get_modifiers();
    for (bit, text) in [
        (crate::model::ark_base_model::modifier_type::PUBLIC, "public"),
        (crate::model::ark_base_model::modifier_type::PRIVATE, "private"),
        (crate::model::ark_base_model::modifier_type::PROTECTED, "protected"),
        (crate::model::ark_base_model::modifier_type::STATIC, "static"),
    ] {
        if modifiers & bit != 0 {
            line.push_str(text);
            line.push(' ');
        }
    }
    line.push_str(&field.get_name(reg));
    let type_text = type_to_source(reg, field.get_type_id(reg));
    if !type_text.is_empty() {
        line.push_str(&format!(": {type_text}"));
    }
    line
}

fn render_method_signature(reg: &Registry, method: &ArkMethod, is_free_function: bool) -> Option<String> {
    let signature = method.get_signature(reg)?;
    let mut line = String::new();
    let modifiers = method.get_modifiers();
    if modifiers & crate::model::ark_base_model::modifier_type::EXPORT != 0 {
        line.push_str("export ");
    }
    if is_free_function {
        line.push_str("function ");
    }
    if modifiers & crate::model::ark_base_model::modifier_type::STATIC != 0 {
        line.push_str("static ");
    }
    if modifiers & crate::model::ark_base_model::modifier_type::ASYNC != 0 {
        line.push_str("async ");
    }
    let raw_name = &signature.method_sub_signature.method_name;
    if let Some(rest) = raw_name.strip_prefix("Get-") {
        line.push_str(&format!("get {rest}"));
    } else if let Some(rest) = raw_name.strip_prefix("Set-") {
        line.push_str(&format!("set {rest}"));
    } else {
        line.push_str(raw_name);
    }
    let params: Vec<String> = method
        .get_parameters(reg)
        .iter()
        .map(|parameter| {
            let name = parameter.name.clone();
            let type_text = type_to_source(reg, parameter.type_id);
            if type_text.is_empty() { name } else { format!("{name}: {type_text}") }
        })
        .collect();
    line.push_str(&format!("({})", params.join(", ")));
    let return_text = type_to_source(reg, signature.method_sub_signature.return_type_id);
    let is_constructor = signature.method_sub_signature.method_name == crate::common::ts_const::CONSTRUCTOR_NAME;
    if !is_constructor && !return_text.is_empty() && return_text != "void" {
        line.push_str(&format!(": {return_text}"));
    }
    Some(line)
}

fn render_body_block(scene: &Scene, method: &ArkMethod) -> String {
    let lines = render_method_body(scene, method);
    let mut out = String::new();
    for line in lines {
        out.push_str(&format!("{INDENT}{INDENT}{INDENT}{line}\n"));
    }
    out
}

fn render_class(scene: &Scene, class: &ArkClass) -> String {
    let reg = &scene.registry;
    let mut out = String::new();
    out.push_str(&format!("{}{} {{\n", INDENT, class_header(reg, class)));
    for field in class.get_fields(reg) {
        out.push_str(&format!("{INDENT}{INDENT}{}\n", render_field(reg, &field)));
    }
    for method in class.get_methods(reg, false) {
        if method.is_generated() {
            continue;
        }
        let Some(signature) = render_method_signature(reg, &method, false) else {
            continue;
        };
        if method.get_body().is_some() {
            out.push_str(&format!("{INDENT}{INDENT}{signature} {{\n"));
            out.push_str(&render_body_block(scene, &method));
            out.push_str(&format!("{INDENT}{INDENT}}}\n"));
        } else {
            out.push_str(&format!("{INDENT}{INDENT}{signature};\n"));
        }
    }
    out.push_str(&format!("{INDENT}}}\n"));
    out
}

fn render_namespace(scene: &Scene, namespace: &ArkNamespace) -> String {
    let reg = &scene.registry;
    let mut out = String::new();
    let mut header = String::new();
    if namespace.get_modifiers() & crate::model::ark_base_model::modifier_type::EXPORT != 0 {
        header.push_str("export ");
    }
    header.push_str(&format!("namespace {}", namespace.get_name(reg)));
    out.push_str(&format!("{INDENT}{header} {{\n"));
    for class in namespace.get_classes(reg) {
        out.push_str(&render_class(scene, &class));
    }
    for child in namespace.get_namespaces(reg) {
        out.push_str(&render_namespace(scene, &child));
    }
    out.push_str(&format!("{INDENT}}}\n"));
    out
}

pub fn dump_file_to_source(scene: &mut Scene, file: &ArkFile) -> String {
    let reg = &scene.registry;
    let mut out = String::new();
    out.push_str(&render_imports(file));
    for namespace in file.get_namespaces(reg) {
        out.push_str(&render_namespace(scene, &namespace));
    }
    for class in file.get_classes(reg) {
        if class.is_default_ark_class(reg) {
            for method in class.get_methods(reg, false) {
                let name = method.get_name(reg);
                if method.is_generated() || name == crate::common::consts::DEFAULT_ARK_CLASS_NAME || name.starts_with("%AC") || name.starts_with('%') {
                    continue;
                }
                let Some(signature) = render_method_signature(reg, &method, true) else {
                    continue;
                };
                if method.get_body().is_some() {
                    out.push_str(&format!("{signature} {{\n"));
                    let lines = render_method_body(scene, &method);
                    for line in lines {
                        out.push_str(&format!("{INDENT}{line}\n"));
                    }
                    out.push_str("}\n");
                } else {
                    out.push_str(&format!("{signature};\n"));
                }
            }
            continue;
        }
        if class.get_name(reg).starts_with("%AC") {
            continue;
        }
        out.push_str(&render_class(scene, &class));
    }
    let exports = render_export_lines(file);
    if !exports.is_empty() {
        out.push_str(&exports);
        out.push('\n');
    }
    out
}

pub fn dump_project_source(scene: &mut Scene) -> String {
    let files = scene.get_files();
    let mut out = String::new();
    for file in files {
        out.push_str(&format!("// {}\n", file.get_name(&scene.registry)));
        out.push_str(&dump_file_to_source(scene, &file));
        out.push('\n');
    }
    out
}

fn constant_to_source(scene: &Scene, constant: &crate::base::constant::Constant) -> String {
    use crate::base::r#type::TypeData;
    let is_string = matches!(scene.registry.type_canonicalizer.get(constant.get_type_id()), Some(TypeData::String));
    if is_string && !constant.get_value().starts_with('\'') && !constant.get_value().starts_with('"') {
        format!("'{}'", constant.get_value())
    } else {
        constant.get_value().to_string()
    }
}

fn render_invoke_source(scene: &Scene, invoke: &crate::base::ir::InvokeExprData, base: Option<String>, temps: &std::collections::HashMap<u32, String>) -> String {
    let reg = &scene.registry;
    let method_name = invoke
        .method_name
        .clone()
        .or_else(|| invoke.signature.as_ref().map(|signature| signature.method_sub_signature.method_name.clone()))
        .unwrap_or_default();
    let callee = if let Some(base) = base {
        format!("{base}.{method_name}")
    } else {
        let class_name = invoke
            .signature
            .as_ref()
            .map(|signature| {
                reg.class_sig_canonicalizer
                    .get(signature.declaring_class_sig_id.max(0) as usize)
                    .map(|class| class.class_name.clone())
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        if class_name.is_empty() || class_name == crate::common::consts::DEFAULT_ARK_CLASS_NAME {
            method_name
        } else {
            format!("{class_name}.{method_name}")
        }
    };
    let args: Vec<String> = invoke.args.iter().map(|&arg| render_value_source(scene, arg, temps)).collect();
    format!("{callee}({})", args.join(", "))
}

fn render_value_source(scene: &Scene, value_id: u32, temps: &std::collections::HashMap<u32, String>) -> String {
    use crate::base::ir::ValueData;
    if let Some(text) = temps.get(&value_id) {
        return text.clone();
    }
    match scene.ir_arena.value(value_id) {
        ValueData::Local(local) => local.name.clone(),
        ValueData::Constant(constant) => constant_to_source(scene, constant),
        ValueData::ThisRef { .. } => "this".to_string(),
        ValueData::ParameterRef { .. } => format!("parameter{value_id}"),
        ValueData::ArrayRef { base, index } => {
            format!("{}[{}]", render_value_source(scene, *base, temps), render_value_source(scene, *index, temps))
        }
        ValueData::InstanceFieldRef { base, field, .. } => {
            let name = field_name_source(scene, field);
            format!("{}.{}", render_value_source(scene, *base, temps), name)
        }
        ValueData::StaticFieldRef { field } => {
            let name = field_name_source(scene, field);
            let class_name = field_declaring_class_name(scene, field);
            if class_name.is_empty() { name } else { format!("{class_name}.{name}") }
        }
        ValueData::InstanceInvokeExpr { base, invoke } => {
            let base_text = render_value_source(scene, *base, temps);
            render_invoke_source(scene, invoke, Some(base_text), temps)
        }
        ValueData::StaticInvokeExpr { invoke } => render_invoke_source(scene, invoke, None, temps),
        ValueData::PtrInvokeExpr { ptr, invoke } => {
            let ptr_text = render_value_source(scene, *ptr, temps);
            render_invoke_source(scene, invoke, Some(ptr_text), temps)
        }
        ValueData::ConditionExpr { binop } | ValueData::NormalBinopExpr { binop } => {
            format!("{} {} {}", render_value_source(scene, binop.op1, temps), binop.operator, render_value_source(scene, binop.op2, temps))
        }
        ValueData::UnopExpr { op, operator, .. } => format!("{operator}{}", render_value_source(scene, *op, temps)),
        ValueData::NewExpr { class_type_id } => format!("new {}()", type_to_source(&scene.registry, *class_type_id)),
        ValueData::NewArrayExpr { base_type_id, size, .. } => {
            format!("new Array<{}>({})", type_to_source(&scene.registry, *base_type_id), render_value_source(scene, *size, temps))
        }
        ValueData::CastExpr { op, type_id } => {
            format!("{} as {}", render_value_source(scene, *op, temps), type_to_source(&scene.registry, *type_id))
        }
        ValueData::TypeOfExpr { op } => format!("typeof {}", render_value_source(scene, *op, temps)),
        ValueData::InstanceOfExpr { op, check_type_id } => {
            format!("{} instanceof {}", render_value_source(scene, *op, temps), type_to_source(&scene.registry, *check_type_id))
        }
        ValueData::AwaitExpr { promise } => format!("await {}", render_value_source(scene, *promise, temps)),
        ValueData::YieldExpr { yield_value } => format!("yield {}", render_value_source(scene, *yield_value, temps)),
        ValueData::ClosureFieldRef { base, field_name, .. } => format!("{}.{}", render_value_source(scene, *base, temps), field_name),
        ValueData::PhiExpr { args, .. } => {
            let rendered: Vec<String> = args.iter().map(|&arg| render_value_source(scene, arg, temps)).collect();
            format!("phi({})", rendered.join(", "))
        }
        ValueData::GlobalRef { name, .. } => name.clone(),
        _ => String::new(),
    }
}

fn field_name_source(scene: &Scene, field: &crate::base::ir::FieldRefData) -> String {
    if field.field_sig_id >= 0 {
        if let Some(signature) = scene.registry.field_sig_canonicalizer.get(field.field_sig_id as usize) {
            return signature.field_name.clone();
        }
    }
    if let Some(temp_id) = field.temp_field_sig_id {
        if let Some(signature) = scene.registry.temp_field_sig_canonicalizer.get(temp_id as usize) {
            return signature.field_name.clone();
        }
    }
    String::new()
}

fn field_declaring_class_name(scene: &Scene, field: &crate::base::ir::FieldRefData) -> String {
    let class_sig_id = if field.field_sig_id >= 0 {
        scene
            .registry
            .field_sig_canonicalizer
            .get(field.field_sig_id as usize)
            .and_then(|signature| signature.declaring_class_sig_id)
    } else if let Some(temp_id) = field.temp_field_sig_id {
        scene.registry.temp_field_sig_canonicalizer.get(temp_id as usize).and_then(|signature| signature.declaring_class_sig_id)
    } else {
        None
    };
    class_sig_id
        .and_then(|class_id| scene.registry.class_sig_canonicalizer.get(class_id.max(0) as usize))
        .map(|class| class.class_name.clone())
        .unwrap_or_default()
}

fn render_method_body(scene: &Scene, method: &ArkMethod) -> Vec<String> {
    let Some(body) = method.get_body() else {
        return Vec::new();
    };
    let Some(cfg_id) = body.get_cfg() else {
        return Vec::new();
    };
    let Some(cfg) = scene.cfgs.get(cfg_id as usize) else {
        return Vec::new();
    };
    let mut emitter = BodyEmitter {
        scene,
        cfg,
        temps: std::collections::HashMap::new(),
        visited: std::collections::HashSet::new(),
        handled_traps: std::collections::HashSet::new(),
        handled_try_regions: std::collections::HashSet::new(),
        last_block: None,
        lines: Vec::new(),
    };
    let start = cfg.get_starting_block().unwrap_or(cfg.entry_block.get());
    emitter.emit_region(start, &std::collections::HashSet::new(), 0);
    emitter.lines
}

fn block_ids(blocks: &[crate::base::ids::BlockId]) -> Vec<u32> {
    blocks.iter().map(|block| block.get()).collect()
}

struct BodyEmitter<'a> {
    scene: &'a Scene,
    cfg: &'a crate::graph::cfg::Cfg,
    temps: std::collections::HashMap<u32, String>,
    visited: std::collections::HashSet<u32>,
    handled_traps: std::collections::HashSet<usize>,
    handled_try_regions: std::collections::HashSet<usize>,
    last_block: Option<u32>,
    lines: Vec<String>,
}

impl<'a> BodyEmitter<'a> {
    fn push(&mut self, depth: usize, line: String) {
        self.lines.push(format!("{}{}", INDENT.repeat(depth), line));
    }

    fn emit_stmts(&mut self, block: u32, depth: usize) -> Option<String> {
        use crate::base::ir::StmtKind;
        let mut condition_expr: Option<u32> = None;
        let mut stmts: Vec<u32> = self.cfg.blocks[block as usize].stmts.clone();
        let last_is_if = stmts.last().map(|&id| matches!(self.scene.ir_arena.stmt(id).kind, StmtKind::If { .. })).unwrap_or(false);
        if last_is_if {
            let id = stmts.pop().expect("if statement");
            if let StmtKind::If { condition_expr: expr } = self.scene.ir_arena.stmt(id).kind {
                condition_expr = Some(expr);
            }
        }
        for stmt_id in stmts {
            self.emit_stmt(stmt_id, depth);
        }
        condition_expr.and_then(|expr| {
            let rendered = render_value_source(self.scene, expr, &self.temps);
            if rendered.is_empty() { None } else { Some(rendered) }
        })
    }

    fn emit_stmt(&mut self, stmt_id: u32, depth: usize) {
        use crate::base::ir::StmtKind;
        match &self.scene.ir_arena.stmt(stmt_id).kind {
            StmtKind::Assign { left, right } => {
                if matches!(self.scene.ir_arena.value(*right), crate::base::ir::ValueData::ParameterRef { .. }) {
                    return;
                }
                let is_this_alias = matches!(self.scene.ir_arena.value(*left), crate::base::ir::ValueData::Local(local) if local.name == "this")
                    && matches!(self.scene.ir_arena.value(*right), crate::base::ir::ValueData::ThisRef { .. });
                if is_this_alias {
                    self.temps.insert(*left, "this".to_string());
                    return;
                }
                let right_text = render_value_source(self.scene, *right, &self.temps);
                if right_text.is_empty() {
                    return;
                }
                match self.scene.ir_arena.value(*left) {
                    crate::base::ir::ValueData::Local(local) if local.name.starts_with(crate::common::consts::TEMP_LOCAL_PREFIX) => {
                        self.temps.insert(*left, right_text);
                    }
                    crate::base::ir::ValueData::Local(local) => {
                        self.push(depth, format!("{} = {};", local.name, right_text));
                    }
                    _ => {
                        let left_text = render_value_source(self.scene, *left, &self.temps);
                        if !left_text.is_empty() {
                            self.push(depth, format!("{left_text} = {right_text};"));
                        }
                    }
                }
            }
            StmtKind::Invoke { invoke_expr } => {
                let text = render_value_source(self.scene, *invoke_expr, &self.temps);
                if !text.is_empty() {
                    self.push(depth, format!("{text};"));
                }
            }
            StmtKind::Return { op } => {
                let text = render_value_source(self.scene, *op, &self.temps);
                self.push(depth, if text.is_empty() { "return;".to_string() } else { format!("return {text};") });
            }
            StmtKind::ReturnVoid => self.push(depth, "return;".to_string()),
            StmtKind::Throw { op } => {
                let text = render_value_source(self.scene, *op, &self.temps);
                self.push(depth, format!("throw {text};"));
            }
            _ => {}
        }
    }

    fn region_head(&self, blocks: &[u32]) -> Option<u32> {
        let inside: std::collections::HashSet<u32> = blocks.iter().copied().collect();
        blocks
            .iter()
            .copied()
            .find(|block| self.cfg.blocks[*block as usize].predecessor_blocks.iter().all(|predecessor| !inside.contains(predecessor)))
            .or_else(|| blocks.iter().copied().min())
    }

    fn region_exit(&self, blocks: &[u32]) -> Option<u32> {
        let inside: std::collections::HashSet<u32> = blocks.iter().copied().collect();
        let mut exits: std::collections::HashSet<u32> = std::collections::HashSet::new();
        for &block in blocks {
            for &successor in &self.cfg.blocks[block as usize].successor_blocks {
                if !inside.contains(&successor) {
                    exits.insert(successor);
                }
            }
        }
        if exits.len() == 1 {
            return exits.into_iter().next();
        }
        let empty = std::collections::HashSet::new();
        exits.iter().copied().find(|candidate| exits.iter().all(|other| self.reaches(*other, *candidate, &empty)))
    }

    fn catch_variable(&self, blocks: &[u32]) -> Option<String> {
        for &block in blocks {
            for &stmt in &self.cfg.blocks[block as usize].stmts {
                if let crate::base::ir::StmtKind::Assign { left, right } = self.scene.ir_arena.stmt(stmt).kind {
                    if matches!(self.scene.ir_arena.value(right), crate::base::ir::ValueData::CaughtExceptionRef { .. }) {
                        if let crate::base::ir::ValueData::Local(local) = self.scene.ir_arena.value(left) {
                            return Some(local.name.clone());
                        }
                    }
                }
            }
        }
        None
    }

    fn emit_finally_at(&mut self, block: u32, depth: usize) -> Option<Option<u32>> {
        let index = self
            .cfg
            .try_regions
            .iter()
            .enumerate()
            .filter(|(index, region)| !self.handled_try_regions.contains(index) && !region.finally_blocks.is_empty())
            .find(|(_, region)| self.region_head(&block_ids(&region.try_blocks)) == Some(block))
            .map(|(index, _)| index)?;
        let region = self.cfg.try_regions[index].clone();
        let try_blocks = block_ids(&region.try_blocks);
        let catch_blocks = block_ids(&region.catch_blocks);
        let finally_blocks = block_ids(&region.finally_blocks);
        let exit = region.exit.map(|exit| exit.get());
        let catch_head = if catch_blocks.is_empty() { None } else { self.region_head(&catch_blocks) };
        let finally_head = self.region_head(&finally_blocks);
        if let Some(trap_index) = self.cfg.traps.iter().position(|trap| trap.get_try_blocks() == try_blocks.as_slice()) {
            self.handled_traps.insert(trap_index);
        }
        self.handled_try_regions.insert(index);
        let mut exit_stop = std::collections::HashSet::new();
        if let Some(exit) = exit {
            exit_stop.insert(exit);
        }
        let mut try_stop = exit_stop.clone();
        if let Some(catch) = catch_head {
            try_stop.insert(catch);
        }
        if let Some(finally) = finally_head {
            try_stop.insert(finally);
        }
        self.push(depth, "try {".to_string());
        self.emit_region(block, &try_stop, depth + 1);
        if let Some(catch) = catch_head {
            match self.catch_variable(&catch_blocks) {
                Some(variable) => self.push(depth, format!("}} catch ({variable}) {{")),
                None => self.push(depth, "} catch {".to_string()),
            }
            let mut catch_stop = exit_stop.clone();
            if let Some(finally) = finally_head {
                catch_stop.insert(finally);
            }
            self.emit_region(catch, &catch_stop, depth + 1);
        }
        self.push(depth, "} finally {".to_string());
        if let Some(finally) = finally_head {
            self.emit_region(finally, &exit_stop, depth + 1);
        }
        self.push(depth, "}".to_string());
        Some(exit)
    }

    fn emit_switch_at(&mut self, block: u32, depth: usize) -> Option<Option<u32>> {
        let index = self.cfg.switches.iter().position(|region| region.head.get() == block)?;
        let region = self.cfg.switches[index].clone();
        let expression = render_value_source(self.scene, region.expression.get(), &self.temps);
        let exit = region.exit.map(|exit| exit.get());
        let default = region.default.map(|default| default.get());
        let cases: Vec<(String, u32)> = region.cases.iter().map(|(label, case)| (label.clone(), case.get())).collect();
        self.push(depth, format!("switch ({expression}) {{"));
        let mut stop: std::collections::HashSet<u32> = cases.iter().map(|(_, case)| *case).collect();
        if let Some(default) = default {
            stop.insert(default);
        }
        if let Some(exit) = exit {
            stop.insert(exit);
        }
        for (label, case_block) in &cases {
            if self.visited.contains(case_block) {
                continue;
            }
            self.push(depth + 1, format!("{label}:"));
            let mut case_stop = stop.clone();
            case_stop.remove(case_block);
            self.emit_region(*case_block, &case_stop, depth + 2);
            self.emit_break_for(depth + 2, exit);
        }
        if let Some(default) = default {
            if !self.visited.contains(&default) {
                self.push(depth + 1, "default:".to_string());
                let mut default_stop = stop.clone();
                default_stop.remove(&default);
                self.emit_region(default, &default_stop, depth + 2);
            }
        }
        self.push(depth, "}".to_string());
        Some(exit)
    }

    fn emit_break_for(&mut self, depth: usize, exit: Option<u32>) {
        let (Some(exit), Some(block)) = (exit, self.last_block) else {
            return;
        };
        let successors = &self.cfg.blocks[block as usize].successor_blocks;
        if successors.as_slice() != [exit] {
            return;
        }
        let last_stmt = self.cfg.blocks[block as usize].stmts.last().copied();
        if let Some(stmt) = last_stmt {
            if matches!(
                self.scene.ir_arena.stmt(stmt).kind,
                crate::base::ir::StmtKind::Return { .. } | crate::base::ir::StmtKind::ReturnVoid | crate::base::ir::StmtKind::Throw { .. }
            ) {
                return;
            }
        }
        self.push(depth, "break;".to_string());
    }

    fn emit_trap_at(&mut self, block: u32, depth: usize) -> Option<Option<u32>> {
        let index = self
            .cfg
            .traps
            .iter()
            .enumerate()
            .filter(|(index, trap)| !self.handled_traps.contains(index) && trap.get_try_blocks().contains(&block))
            .max_by_key(|(_, trap)| trap.get_try_blocks().len())
            .map(|(index, _)| index)?;
        if self.handled_traps.contains(&index) {
            return None;
        }
        let try_blocks = self.cfg.traps[index].get_try_blocks().to_vec();
        if self.region_head(&try_blocks) != Some(block) {
            return None;
        }
        let catch_blocks = self.cfg.traps[index].get_catch_blocks().to_vec();
        let catch_head = self.region_head(&catch_blocks)?;
        let mut region: Vec<u32> = try_blocks.clone();
        region.extend(catch_blocks.iter().copied());
        let exit = self.region_exit(&region);
        let mut try_stop = std::collections::HashSet::new();
        if let Some(exit) = exit {
            try_stop.insert(exit);
        }
        try_stop.insert(catch_head);
        let mut catch_stop = std::collections::HashSet::new();
        if let Some(exit) = exit {
            catch_stop.insert(exit);
        }
        self.handled_traps.insert(index);
        self.push(depth, "try {".to_string());
        self.emit_region(block, &try_stop, depth + 1);
        match self.catch_variable(&catch_blocks) {
            Some(variable) => self.push(depth, format!("}} catch ({variable}) {{")),
            None => self.push(depth, "} catch {".to_string()),
        }
        self.emit_region(catch_head, &catch_stop, depth + 1);
        self.push(depth, "}".to_string());
        Some(exit)
    }

    fn emit_region(&mut self, entry: u32, stop: &std::collections::HashSet<u32>, depth: usize) {
        let mut current = entry;
        loop {
            if self.visited.contains(&current) || stop.contains(&current) {
                return;
            }
            if let Some(exit) = self.emit_finally_at(current, depth) {
                match exit {
                    Some(exit) => {
                        current = exit;
                        continue;
                    }
                    None => return,
                }
            }
            if let Some(exit) = self.emit_trap_at(current, depth) {
                match exit {
                    Some(exit) => {
                        current = exit;
                        continue;
                    }
                    None => return,
                }
            }
            if let Some(exit) = self.emit_switch_at(current, depth) {
                match exit {
                    Some(exit) => {
                        current = exit;
                        continue;
                    }
                    None => return,
                }
            }
            self.visited.insert(current);
            self.last_block = Some(current);
            let condition = self.emit_stmts(current, depth);
            let successors = self.cfg.blocks[current as usize].successor_blocks.clone();
            if let Some(condition) = condition {
                let (next_t, next_f) = match successors.len() {
                    0 => return,
                    1 => (successors[0], successors[0]),
                    _ => (successors[0], successors[1]),
                };
                let merge = self.find_merge(next_t, next_f, stop);
                if next_t != next_f {
                    let loops_through_true = self.reaches(next_t, current, stop);
                    let loops_through_false = self.reaches(next_f, current, stop);
                    if loops_through_true != loops_through_false {
                        let (body, exit, negate) = if loops_through_true { (next_t, next_f, false) } else { (next_f, next_t, true) };
                        if !self.visited.contains(&body) {
                            let mut loop_stop = stop.clone();
                            loop_stop.insert(current);
                            let condition = if negate { format!("!({condition})") } else { condition };
                            self.push(depth, format!("while ({condition}) {{"));
                            self.emit_region(body, &loop_stop, depth + 1);
                            self.push(depth, "}".to_string());
                            current = exit;
                            continue;
                        }
                    }
                }
                let mut branch_stop = stop.clone();
                if let Some(merge) = merge {
                    branch_stop.insert(merge);
                }
                self.push(depth, format!("if ({condition}) {{"));
                self.emit_region(next_t, &branch_stop, depth + 1);
                self.push(depth, "}".to_string());
                if next_f != next_t && merge.map(|merge| merge != next_f).unwrap_or(true) {
                    self.push(depth, "else {".to_string());
                    self.emit_region(next_f, &branch_stop, depth + 1);
                    self.lines.push("}".to_string());
                }
                match merge {
                    Some(merge) => current = merge,
                    None => return,
                }
                continue;
            }
            if successors.len() != 1 {
                return;
            }
            current = successors[0];
        }
    }

    fn find_merge(&self, next_t: u32, next_f: u32, stop: &std::collections::HashSet<u32>) -> Option<u32> {
        if next_t == next_f {
            return Some(next_t);
        }
        let reachable_t = self.reachable(next_t, stop);
        let mut queue = std::collections::VecDeque::new();
        queue.push_back(next_f);
        let mut seen: std::collections::HashSet<u32> = std::collections::HashSet::new();
        while let Some(block) = queue.pop_front() {
            if !seen.insert(block) {
                continue;
            }
            if reachable_t.contains(&block) {
                return Some(block);
            }
            for successor in self.cfg.blocks[block as usize].successor_blocks.iter().copied() {
                if !stop.contains(&successor) {
                    queue.push_back(successor);
                }
            }
        }
        None
    }

    fn reaches(&self, from: u32, target: u32, stop: &std::collections::HashSet<u32>) -> bool {
        let mut stack = vec![from];
        let mut seen: std::collections::HashSet<u32> = std::collections::HashSet::new();
        while let Some(block) = stack.pop() {
            if block == target {
                return true;
            }
            if !seen.insert(block) || stop.contains(&block) {
                continue;
            }
            for successor in self.cfg.blocks[block as usize].successor_blocks.iter().copied() {
                stack.push(successor);
            }
        }
        false
    }

    fn reachable(&self, entry: u32, stop: &std::collections::HashSet<u32>) -> std::collections::HashSet<u32> {
        let mut result: std::collections::HashSet<u32> = std::collections::HashSet::new();
        let mut stack = vec![entry];
        while let Some(block) = stack.pop() {
            if !result.insert(block) || stop.contains(&block) {
                continue;
            }
            for successor in self.cfg.blocks[block as usize].successor_blocks.iter().copied() {
                stack.push(successor);
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::ir::{LocalData, ValueData};

    #[test]
    fn phi_expr_renders_arguments() {
        let mut scene = Scene::new();
        let a = scene.ir_arena.add_value(ValueData::Local(LocalData {
            name: "a".to_string(),
            type_id: 0,
            original_value: None,
            declaring_stmt: None,
            used_stmts: Vec::new(),
            const_flag: false,
        }));
        let b = scene.ir_arena.add_value(ValueData::Local(LocalData {
            name: "b".to_string(),
            type_id: 0,
            original_value: None,
            declaring_stmt: None,
            used_stmts: Vec::new(),
            const_flag: false,
        }));
        let phi = scene.ir_arena.add_value(ValueData::PhiExpr {
            args: vec![a, b],
            arg_to_block: Vec::new(),
        });
        let rendered = render_value_source(&scene, phi, &std::collections::HashMap::new());
        assert_eq!(rendered, "phi(a, b)");
    }
}
