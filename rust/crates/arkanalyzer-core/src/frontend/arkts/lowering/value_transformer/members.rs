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

use super::ValueAndStmts;
use super::ValueTransformer;
use super::expressions::more_than_one_address;
use super::literals::identifier_text;
use super::lookup::class_field_type_by_name;
use super::lookup::class_type_name;
use super::lookup::find_class_signature_scoped;
use super::lookup::namespace_candidate_ids;
use super::lookup::value_type_id_with_reg;
use crate::base::ir::FieldRefData;
use crate::base::ir::IrArena;
use crate::base::ir::ValueData;
use crate::base::r#type::TypeData;
use crate::frontend::arkts::builder::ark_signature_builder::ArkSignatureBuilder;
use crate::model::ark_signature::ClassSignature;
use crate::model::ark_signature::FieldSignature;
use crate::model::ark_signature::MethodSignature;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;

impl ValueTransformer {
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
        if let Some(c) = crate::frontend::arkts::builder::ark_method_builder::find_class_in_file(reg, file, name) {
            return Some(c);
        }
        if let Some(c) = self.resolve_exported_class(reg, file, name, visited) {
            return Some(c);
        }
        self.resolve_imported_class_from_file(reg, file, name, visited)
    }

    fn resolve_exported_class(&self, reg: &Registry, file: &crate::model::ark_file::ArkFile, name: &str, visited: &mut std::collections::HashSet<i32>) -> Option<crate::model::ark_class::ArkClass> {
        let info = file.get_export_info(name)?;
        if let Some(crate::model::ark_export::ExportRef::Class(cid)) = info.ark_export.as_ref()
            && let Some(c) = reg.class_sig_canonicalizer.get_model(*cid as usize)
        {
            return Some(c.clone());
        }
        let from = info.get_from()?;
        let target = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(reg, file, from)?;
        self.resolve_class_through_exports(reg, &target, &info.get_origin_name(), visited)
    }

    fn resolve_imported_class_from_file(
        &self,
        reg: &Registry,
        file: &crate::model::ark_file::ArkFile,
        name: &str,
        visited: &mut std::collections::HashSet<i32>,
    ) -> Option<crate::model::ark_class::ArkClass> {
        let info = file.get_import_info(name)?;
        let from = info.get_from()?;
        let target = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(reg, file, from)?;
        if info.is_default() {
            return crate::frontend::arkts::builder::ark_method_builder::find_default_export_class(reg, &target);
        }
        self.resolve_class_through_exports(reg, &target, &info.get_origin_name(), visited)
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
            if let Some(namespace) = self.namespace_from_export_info(reg, target, &info) {
                return Some(namespace);
            }
        }
        for import in target.get_import_infos() {
            if import.get_import_clause_name() != name {
                continue;
            }
            if let Some(namespace) = self.namespace_from_import_info(reg, target, &import) {
                return Some(namespace);
            }
        }
        None
    }

    fn namespace_from_export_info(&self, reg: &Registry, target: &crate::model::ark_file::ArkFile, info: &crate::model::ark_export::ExportInfo) -> Option<crate::model::ark_namespace::ArkNamespace> {
        if let Some(crate::model::ark_export::ExportRef::Namespace(nid)) = info.ark_export.as_ref()
            && let Some(namespace) = reg.namespace_sig_canonicalizer.get_model(*nid as usize)
        {
            return Some(namespace.clone());
        }
        let from = info.get_from()?;
        let next = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(reg, target, from)?;
        self.resolve_exported_namespace(reg, &next, &info.get_origin_name())
    }

    fn namespace_from_import_info(&self, reg: &Registry, target: &crate::model::ark_file::ArkFile, import: &crate::model::ark_import::ImportInfo) -> Option<crate::model::ark_namespace::ArkNamespace> {
        let from = import.get_from()?;
        let next = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(reg, target, from)?;
        let origin = import.get_origin_name();
        if let Some(namespace) = next.get_namespaces(reg).into_iter().find(|namespace| namespace.get_name(reg) == origin) {
            return Some(namespace);
        }
        next.get_export_infos()
            .into_iter()
            .filter(|export| export.is_default())
            .find_map(|export| next.get_namespaces(reg).into_iter().find(|namespace| namespace.get_name(reg) == export.get_origin_name()))
    }

    pub(super) fn resolve_namespace_member_default_class(&self, reg: &Registry, namespace_alias: &str) -> Option<crate::model::ark_class::ArkClass> {
        let cls = self.declaring_class.as_ref()?;
        let file = reg.file_sig_canonicalizer.get_model(cls.get_declaring_file_id().max(0) as usize)?;
        let info = file.get_import_info(namespace_alias)?;
        let from = info.get_from()?.to_string();
        let tag = info.get_import_type_tag();
        let origin = info.get_origin_name().to_string();
        let target_id = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file_id(reg, file.get_absolute_file_path(), &from)?;
        let target = reg.file_sig_canonicalizer.get_model(target_id)?;
        if tag == crate::model::ark_import::import_type::NAMESPACE_IMPORT {
            return target.get_default_class(reg);
        }
        self.resolve_exported_namespace(reg, target, &origin)?.get_default_class(reg)
    }

    fn resolve_imported_namespace(&self, reg: &Registry, namespace_alias: &str) -> Option<crate::model::ark_namespace::ArkNamespace> {
        let cls = self.declaring_class.as_ref()?;
        let file = reg.file_sig_canonicalizer.get_model(cls.get_declaring_file_id().max(0) as usize)?;
        let info = file.get_import_info(namespace_alias)?;
        let from = info.get_from()?.to_string();
        let origin = info.get_origin_name().to_string();
        let target_id = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file_id(reg, file.get_absolute_file_path(), &from)?;
        let target = reg.file_sig_canonicalizer.get_model(target_id)?;
        if let Some(namespace) = self.resolve_exported_namespace(reg, target, &origin) {
            return Some(namespace);
        }
        target.get_namespaces(reg).into_iter().find(|namespace| namespace.get_name(reg) == origin)
    }

    pub(super) fn resolve_namespace_member_class(&self, reg: &Registry, namespace_alias: &str, member: &str) -> Option<crate::model::ark_class::ArkClass> {
        if let Some(cls) = self.declaring_class.as_ref() {
            let file = reg.file_sig_canonicalizer.get_model(cls.get_declaring_file_id().max(0) as usize)?;
            if let Some(info) = file.get_import_info(namespace_alias)
                && info.get_import_type_tag() == crate::model::ark_import::import_type::NAMESPACE_IMPORT
            {
                return self.resolve_namespace_import_member(reg, file, info, member);
            }
        }
        self.resolve_imported_namespace(reg, namespace_alias)?
            .get_classes(reg)
            .into_iter()
            .find(|class| class.get_name(reg) == member)
    }

    fn resolve_namespace_import_member(
        &self,
        reg: &Registry,
        file: &crate::model::ark_file::ArkFile,
        info: &crate::model::ark_import::ImportInfo,
        member: &str,
    ) -> Option<crate::model::ark_class::ArkClass> {
        let from = info.get_from()?.to_string();
        let target_id = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file_id(reg, file.get_absolute_file_path(), &from)?;
        let target = reg.file_sig_canonicalizer.get_model(target_id)?;
        self.resolve_class_through_exports(reg, target, member, &mut std::collections::HashSet::new())
    }

    pub(super) fn resolve_imported_class(&self, reg: &Registry, name: &str) -> Option<crate::model::ark_class::ArkClass> {
        let cls = self.declaring_class.as_ref()?;
        let file_id = cls.get_declaring_file_id();
        if file_id < 0 {
            return None;
        }
        let file = reg.file_sig_canonicalizer.get_model(file_id as usize)?;
        let info = file.get_import_info(name)?;
        let from = info.get_from()?;
        let target_file = crate::frontend::arkts::builder::ark_method_builder::resolve_import_file(reg, file, from)?;
        let target_cls = if info.is_default() {
            crate::frontend::arkts::builder::ark_method_builder::find_default_export_class(reg, &target_file)
        } else {
            self.resolve_class_through_exports(reg, &target_file, &info.get_origin_name(), &mut std::collections::HashSet::new())
        };
        if target_cls.is_some() {
            return target_cls;
        }
        None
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
        let field_name = identifier_text(ast, name_node, text);
        let mut field_ref_positions = vec![self.node_position(ast, node, text)];
        field_ref_positions.extend(positions);

        let is_builtin_object = matches!(
            arena.value(value),
            ValueData::Local(l) if crate::base::ir::local_str(&arena.strings, l) == crate::registry::type_ids::BUILTIN_OBJECT
        );
        if is_builtin_object {
            return self.builtin_object_property_value(arena, reg, &field_name, field_ref_positions[0], stmts);
        }
        let base_name = match arena.value(value) {
            ValueData::Local(l) => crate::base::ir::local_str(&arena.strings, l),
            _ => "",
        };
        let base_type_id = match arena.value(value) {
            ValueData::Local(l) => l.type_id,
            _ => 0,
        };
        let field_sig = self.resolve_property_access_field_signature(reg, base_name, base_type_id, &field_name);
        let (field_sig_id, temp_field_sig_id) = reg.route_field_signature(&field_sig);
        let field = FieldRefData::new(field_sig_id, temp_field_sig_id.map(Into::into), None);
        if field_sig.static_flag {
            let field_ref = arena.add_value(ValueData::StaticFieldRef { field });
            return ValueAndStmts {
                value: field_ref,
                positions: vec![field_ref_positions[0]],
                stmts,
            };
        }
        let field_ref = arena.add_value(ValueData::InstanceFieldRef { base: value, field });
        ValueAndStmts {
            value: field_ref,
            positions: field_ref_positions,
            stmts,
        }
    }

    fn builtin_object_property_value(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        field_name: &str,
        position: crate::base::position::FullPosition,
        stmts: Vec<crate::base::ir::StmtId>,
    ) -> ValueAndStmts {
        self.locals.shift_remove(crate::registry::type_ids::BUILTIN_OBJECT);
        let object_sig = Self::builtin_constructor_signature(reg, crate::registry::type_ids::BUILTIN_OBJECT)
            .unwrap_or_else(|| crate::registry::type_ids::builtin_class_signature(crate::registry::type_ids::BUILTIN_OBJECT));
        let (class_sig_id, temp_sig_id) = reg.route_class_signature(&object_sig);
        let object_class = reg.class_sig_canonicalizer.get_model(class_sig_id.max(0) as usize).cloned();
        let declared_field_sig = object_class
            .and_then(|class| class.get_field_with_name(reg, field_name).or_else(|| class.get_static_field_with_name(reg, field_name)))
            .map(|field| field.get_signature(reg).clone());
        let field_sig = declared_field_sig.unwrap_or_else(|| FieldSignature::new_class(field_name, class_sig_id, reg.unknown_type_id(), true, temp_sig_id));
        let (field_sig_id, temp_field_sig_id) = reg.route_field_signature(&field_sig);
        let field = FieldRefData::new(field_sig_id, temp_field_sig_id.map(Into::into), None);
        let field_ref = arena.add_value(ValueData::StaticFieldRef { field });
        ValueAndStmts {
            value: field_ref,
            positions: vec![position],
            stmts,
        }
    }

    fn resolve_property_access_field_signature(&mut self, reg: &mut Registry, base_name: &str, base_type_id: u32, field_name: &str) -> FieldSignature {
        let mut field_sig = FieldSignature::new_class(field_name, 0, reg.unknown_type_id(), false, None);
        if let Some(signature) = Self::iterator_result_signature_by_type_string(reg, field_name, base_type_id) {
            field_sig = signature;
        }
        let class_sig_id_from_name = if base_type_id == 0 { self.class_signature_id_from_name(reg, base_name) } else { None };
        if base_type_id == 0 && class_sig_id_from_name.is_none() {
            if let Some(signature) = Self::find_namespace_static_field(reg, base_name, field_name) {
                field_sig = signature;
            }
        }
        if let Some(class_sig_id) = class_sig_id_from_name {
            if let Some(signature) = Self::static_or_instance_field_signature(reg, field_name, class_sig_id) {
                field_sig = signature;
            }
        }
        if let Some(TypeData::Class { class_sig_id, .. }) = reg.type_canonicalizer.get(base_type_id)
            && class_sig_id >= 0
        {
            field_sig = Self::field_signature_from_class(reg, field_name, class_sig_id, field_sig);
        }
        if let Some(signature) = Self::iterator_result_signature_by_class_name(reg, field_name, base_type_id) {
            field_sig = signature;
        }
        field_sig
    }

    fn static_or_instance_field_signature(reg: &mut Registry, field_name: &str, class_sig_id: i32) -> Option<FieldSignature> {
        for static_flag in [true, false] {
            let probe = FieldSignature::new_class(field_name, class_sig_id, reg.unknown_type_id(), static_flag, None);
            let id = reg.field_sig_canonicalizer.get_existing_id(&probe);
            if id < 0 {
                continue;
            }
            if let Some(f) = reg.field_sig_canonicalizer.get_model(id as usize) {
                let mut field_sig = f.get_signature(reg).clone();
                field_sig.static_flag = f.is_static();
                return Some(field_sig);
            }
        }
        None
    }

    fn field_signature_from_class(reg: &mut Registry, field_name: &str, class_sig_id: i32, fallback: FieldSignature) -> FieldSignature {
        let probe = FieldSignature::new_class(field_name, class_sig_id, reg.unknown_type_id(), false, None);
        let id = reg.field_sig_canonicalizer.get_existing_id(&probe);
        if id >= 0 {
            if let Some(f) = reg.field_sig_canonicalizer.get_model(id as usize) {
                return f.get_signature(reg).clone();
            }
            return fallback;
        }
        probe
    }

    fn class_signature_id_from_name(&mut self, reg: &mut Registry, base_name: &str) -> Option<i32> {
        let declaring_file_id = self.declaring_class.as_ref().map(|class| class.get_declaring_file_id()).unwrap_or(0);
        let declaring_namespace_id = self.declaring_class.as_ref().and_then(|class| class.get_declaring_namespace_sig_id());
        find_class_signature_scoped(reg, base_name, declaring_file_id, declaring_namespace_id)
            .or_else(|| self.resolve_imported_class(reg, base_name).map(|class| class.get_signature(reg).clone()))
            .map(|signature| reg.class_sig_canonicalizer.get_or_create_id(&signature) as i32)
    }

    fn iterator_result_signature_by_type_string(reg: &mut Registry, field_name: &str, base_type_id: u32) -> Option<FieldSignature> {
        if !matches!(field_name, "done" | "value") || !crate::base::r#type::type_to_string(reg, base_type_id).contains("IteratorResult") {
            return None;
        }
        Self::iterator_result_signature(reg, field_name)
    }

    fn iterator_result_signature_by_class_name(reg: &mut Registry, field_name: &str, base_type_id: u32) -> Option<FieldSignature> {
        if !matches!(field_name, "done" | "value") || class_type_name(reg, base_type_id).as_deref() != Some("IteratorResult") {
            return None;
        }
        Self::iterator_result_signature(reg, field_name)
    }

    fn iterator_result_signature(reg: &mut Registry, field_name: &str) -> Option<FieldSignature> {
        let target = if field_name == "done" { "IteratorReturnResult" } else { "IteratorYieldResult" };
        if let Some(crate::registry::SdkGlobal::Class(class_id)) = crate::sdk::get_sdk_global(reg, target) {
            Some(FieldSignature::new_class(field_name, class_id, reg.unknown_type_id(), false, None))
        } else {
            None
        }
    }

    pub(super) fn builtin_constructor_signature(reg: &Registry, class_name: &str) -> Option<ClassSignature> {
        let constructor_name = format!("{class_name}Constructor");
        match crate::sdk::get_sdk_global(reg, &constructor_name) {
            Some(crate::registry::SdkGlobal::Class(class_id)) => reg.class_sig_canonicalizer.get(class_id as usize),
            _ => None,
        }
    }

    fn find_namespace_static_field(reg: &mut Registry, namespace_name: &str, member: &str) -> Option<FieldSignature> {
        for id in namespace_candidate_ids(reg, namespace_name) {
            let id = id as usize;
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

    pub(super) fn find_namespace_member_construct_signature(reg: &mut Registry, qualified: &str) -> Option<MethodSignature> {
        let (namespace_name, member) = qualified.rsplit_once('.')?;
        for id in namespace_candidate_ids(reg, namespace_name) {
            let id = id as usize;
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

    pub fn element_access_expression_to_value_and_stmts(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, node: NodeId, text: &[u16]) -> ValueAndStmts {
        let n = ast.get(node);
        let expression = n.node_field("expression").unwrap();
        let argument_expression = n.node_field("argumentExpression").unwrap();
        let base_inner = self.ts_node_to_value_and_stmts(arena, reg, ast, expression, text);
        let mut stmts = base_inner.stmts;
        let mut base_value = base_inner.value;
        let mut base_positions = base_inner.positions;
        let mut base_type_id = value_type_id_with_reg(arena, reg, base_value);
        if base_type_id == 0
            && let ValueData::InstanceFieldRef { field, .. } = arena.value(base_value)
            && let Some(field_type_id) = class_field_type_by_name(reg, field)
        {
            base_type_id = field_type_id;
        }
        let base_materialized = !matches!(arena.value(base_value), ValueData::Local(_));
        if base_materialized {
            let (v, p) = self.generate_assign_stmt_for_value_into(arena, base_value, &base_positions, &mut stmts);
            base_value = v;
            base_positions = p;
            if base_type_id != 0
                && let ValueData::Local(l) = arena.value_mut(base_value)
                && l.type_id == 0
            {
                l.type_id = base_type_id;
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
        let is_array_or_string = matches!(reg.type_canonicalizer.get_ref(base_type_id), Some(TypeData::Array { .. }) | Some(TypeData::String));
        let element_expr = if is_array_or_string {
            let index_value = match arena.value(argument_value) {
                ValueData::Constant(constant) if base_materialized && matches!(reg.type_canonicalizer.get_ref(constant.get_type_id()), Some(TypeData::String)) => {
                    let name = constant.get_value(&arena.strings).to_string();
                    self.locals.get(name.as_str()).copied().unwrap_or(argument_value)
                }
                _ => argument_value,
            };
            arena.add_value(ValueData::ArrayRef { base: base_value, index: index_value })
        } else {
            let str_id = reg.string_type_id();
            let field_name = match arena.value(argument_value) {
                ValueData::Constant(constant) if matches!(reg.type_canonicalizer.get_ref(constant.get_type_id()), Some(TypeData::String)) => constant.get_value(&arena.strings).to_string(),
                _ => arena.value_to_string(reg, argument_value, str_id),
            };
            let declaring_class_id = Self::declaring_class_id_for_field(reg, base_type_id);
            let field_sig = match declaring_class_id {
                Some(class_sig_id) => crate::model::ark_signature::FieldSignature::new_class(&field_name, class_sig_id, reg.unknown_type_id(), false, None),
                None => ArkSignatureBuilder::build_field_signature_from_field_name(&field_name, false),
            };
            let (field_sig_id, temp_field_sig_id) = reg.route_field_signature(&field_sig);
            let mut field = FieldRefData::new(field_sig_id, temp_field_sig_id.map(Into::into), None);
            field.set_dynamic(true);
            arena.add_value(ValueData::InstanceFieldRef { base: base_value, field })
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

    fn declaring_class_id_for_field(reg: &Registry, base_type_id: u32) -> Option<i32> {
        let pick = |type_id: u32| -> Option<i32> {
            match reg.type_canonicalizer.get(type_id) {
                Some(TypeData::Class { class_sig_id, .. }) if class_sig_id > 0 => Some(class_sig_id),
                Some(TypeData::UnclearReference { name, .. }) => match crate::sdk::get_sdk_global(reg, &name) {
                    Some(crate::registry::SdkGlobal::Class(class_id)) => Some(class_id),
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
    }
}
