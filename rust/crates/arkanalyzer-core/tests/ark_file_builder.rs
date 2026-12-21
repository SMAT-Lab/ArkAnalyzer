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

use arkanalyzer_core::base::ir::IrArena;
use arkanalyzer_core::frontend::arkts::builder::AstView;
use arkanalyzer_core::frontend::arkts::builder::ark_file_builder::build_ark_file;
use arkanalyzer_core::graph::cfg::Cfg;
use arkanalyzer_core::model::ark_class::ArkClass;
use arkanalyzer_core::model::ark_file::{ArkFile, language};
use arkanalyzer_core::registry::Registry;

fn find_class_by_name(reg: &Registry, ark_file: &ArkFile, name: &str) -> Option<ArkClass> {
    for &id in ark_file.get_top_class_sig_ids() {
        if let Some(c) = reg.class_sig_canonicalizer.get_model(id as usize) {
            if c.get_name(reg) == name {
                return Some(c.clone());
            }
        }
    }
    None
}

#[test]
fn file_with_classes() {
    let src = "class A { x: number; } class B { foo(): void {} }";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let mut reg = Registry::new();
    let mut ark_file = ArkFile::new(language::TYPESCRIPT);
    ark_file.file_sig_id = 1;
    let mut ir_arena = IrArena::new();
    let mut cfgs: Vec<Cfg> = Vec::new();
    build_ark_file(&mut reg, &mut ir_arena, &mut cfgs, AstView { ast: &arena, text: &utf16 }, root, &mut ark_file, 0);
    assert!(ark_file.get_default_class_id() >= 0);
    assert_eq!(ark_file.get_top_class_sig_ids().len(), 3);
    let dc = ark_file.get_default_class(&reg).unwrap();
    assert_eq!(dc.get_name(&reg), "%dflt");
    let default_method = dc.get_method_with_name(&reg, "%dflt").expect("default method");
    assert_eq!(default_method.get_impl_origin_full_position(), Some(arkanalyzer_core::base::position::FullPosition::DEFAULT));
    let ca = find_class_by_name(&reg, &ark_file, "A").unwrap();
    assert!(ca.get_field_with_name(&mut reg, "x").is_some());
    let cb = find_class_by_name(&reg, &ark_file, "B").unwrap();
    let mb = cb.get_method_with_name(&reg, "foo").unwrap();
    assert!(mb.get_body().is_some());
    assert_eq!(cfgs.len(), 5);
}

#[test]
fn file_with_function_and_static_mark() {
    let src = "\"use static\"; function top(): number { return 1; }";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let mut reg = Registry::new();
    let mut ark_file = ArkFile::new(language::TYPESCRIPT);
    ark_file.file_sig_id = 1;
    let mut ir_arena = IrArena::new();
    let mut cfgs: Vec<Cfg> = Vec::new();
    build_ark_file(&mut reg, &mut ir_arena, &mut cfgs, AstView { ast: &arena, text: &utf16 }, root, &mut ark_file, 0);
    assert_eq!(ark_file.get_language(), language::ARKTS1_2);
    let dc = ark_file.get_default_class(&reg).unwrap();
    assert!(dc.get_method_with_name(&reg, "top").is_some());
    let mt = dc.get_method_with_name(&reg, "top").unwrap();
    assert!(mt.get_body().is_some());
    assert_eq!(cfgs.len(), 1);
}
