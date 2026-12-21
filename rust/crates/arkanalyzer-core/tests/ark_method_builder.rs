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
use arkanalyzer_core::frontend::arkts::builder::ark_method_builder::build_ark_method_from_class;
use arkanalyzer_core::frontend::arkts::builder::{AstView, ClassTarget};
use arkanalyzer_core::graph::cfg::Cfg;
use arkanalyzer_core::model::ark_class::{ArkClass, class_category};
use arkanalyzer_core::model::ark_signature::ClassSignature;
use arkanalyzer_core::registry::Registry;

#[test]
fn impl_method_with_body() {
    let src = "class C { foo(x: number): number { return x; } }";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let class_node = arena.children(root)[0];
    let members = arena.get(class_node).nodes_field("members");
    let method_node = members[0];
    let mut reg = Registry::new();
    let mut cls = ArkClass::new(1, None);
    cls.set_signature(&mut reg, &ClassSignature::new("C", 1, None));
    cls.set_category(class_category::CLASS);
    let mut ir_arena = IrArena::new();
    let mut cfgs: Vec<Cfg> = Vec::new();
    let mtd = build_ark_method_from_class(
        &mut reg,
        &mut ir_arena,
        &mut cfgs,
        AstView { ast: &arena, text: &utf16 },
        method_node,
        ClassTarget { cls: &mut cls, this_type_id: 0 },
        None,
    );
    assert!(mtd.get_implementation_signature(&reg).is_some());
    assert_eq!(mtd.get_name(&reg), "foo");
    assert!(mtd.get_body().is_some());
    assert_eq!(cfgs.len(), 1);
    assert_eq!(mtd.get_body().unwrap().get_cfg(), Some(0));
    assert!(cls.get_method_with_name(&reg, "foo").is_some());
    assert!(!cfgs[0].blocks.is_empty());
}

#[test]
fn declare_method_no_body() {
    let src = "interface I { foo(x: number): number; }";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let class_node = arena.children(root)[0];
    let members = arena.get(class_node).nodes_field("members");
    let method_node = members[0];
    let mut reg = Registry::new();
    let mut cls = ArkClass::new(1, None);
    cls.set_signature(&mut reg, &ClassSignature::new("I", 1, None));
    cls.set_category(class_category::INTERFACE);
    let mut ir_arena = IrArena::new();
    let mut cfgs: Vec<Cfg> = Vec::new();
    let mtd = build_ark_method_from_class(
        &mut reg,
        &mut ir_arena,
        &mut cfgs,
        AstView { ast: &arena, text: &utf16 },
        method_node,
        ClassTarget { cls: &mut cls, this_type_id: 0 },
        None,
    );
    assert!(mtd.get_declare_signatures(&reg).is_some());
    assert!(mtd.get_implementation_signature(&reg).is_none());
    assert!(mtd.get_body().is_none());
    assert_eq!(cfgs.len(), 0);
    assert_eq!(mtd.get_name(&reg), "foo");
}
