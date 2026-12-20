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
use arkanalyzer_core::base::r#type::type_to_string;
use arkanalyzer_core::frontend::arkts::builder::ark_class_builder::build_normal_ark_class;
use arkanalyzer_core::frontend::arkts::builder::{AstView, ClassTarget};
use arkanalyzer_core::graph::cfg::Cfg;
use arkanalyzer_core::model::ark_class::{ArkClass, class_category};
use arkanalyzer_core::registry::Registry;

#[test]
fn class_with_members() {
    let src = "class C { x: number; static y: string; foo(a: number): number { return a; } }";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let class_node = arena.children(root)[0];
    let mut reg = Registry::new();
    let mut cls = ArkClass::new(1, None);
    let mut ir_arena = IrArena::new();
    let mut cfgs: Vec<Cfg> = Vec::new();
    build_normal_ark_class(
        &mut reg,
        &mut ir_arena,
        &mut cfgs,
        AstView { ast: &arena, text: &utf16 },
        class_node,
        ClassTarget { cls: &mut cls, this_type_id: 0 },
    );
    assert_eq!(cls.get_name(&reg), "C");
    assert_eq!(cls.get_category(), class_category::CLASS);
    assert_eq!(cls.get_fields(&reg).len(), 2);
    let fx = cls.get_field_with_name(&mut reg, "x").unwrap();
    assert_eq!(type_to_string(&reg, fx.get_type_id(&reg)), "number");
    assert!(cls.get_static_field_with_name(&mut reg, "y").is_some());
    let fm = cls.get_method_with_name(&reg, "foo").unwrap();
    assert!(fm.get_implementation_signature(&reg).is_some());
    assert!(fm.get_body().is_some());
    assert_eq!(cfgs.len(), 3);
}

#[test]
fn interface_with_members() {
    let src = "interface I { x: number; foo(a: number): number; }";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let class_node = arena.children(root)[0];
    let mut reg = Registry::new();
    let mut cls = ArkClass::new(1, None);
    let mut ir_arena = IrArena::new();
    let mut cfgs: Vec<Cfg> = Vec::new();
    build_normal_ark_class(
        &mut reg,
        &mut ir_arena,
        &mut cfgs,
        AstView { ast: &arena, text: &utf16 },
        class_node,
        ClassTarget { cls: &mut cls, this_type_id: 0 },
    );
    assert_eq!(cls.get_name(&reg), "I");
    assert_eq!(cls.get_category(), class_category::INTERFACE);
    assert!(cls.get_field_with_name(&mut reg, "x").is_some());
    let fm = cls.get_method_with_name(&reg, "foo").unwrap();
    assert!(fm.get_declare_signatures(&reg).is_some());
    assert!(fm.get_implementation_signature(&reg).is_none());
    assert!(fm.get_body().is_none());
    assert_eq!(cfgs.len(), 0);
}

#[test]
fn type_predicate_return_type() {
    let src = "interface I { isArray(arg: any): arg is any[]; check(value: any): value is string; }";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let class_node = arena.children(root)[0];
    let mut reg = Registry::new();
    let mut cls = ArkClass::new(1, None);
    let mut ir_arena = IrArena::new();
    let mut cfgs: Vec<Cfg> = Vec::new();
    build_normal_ark_class(
        &mut reg,
        &mut ir_arena,
        &mut cfgs,
        AstView { ast: &arena, text: &utf16 },
        class_node,
        ClassTarget { cls: &mut cls, this_type_id: 0 },
    );
    assert_eq!(cls.get_fields(&reg).len(), 0);
    let fi = cls.get_method_with_name(&reg, "isArray").unwrap();
    assert!(fi.get_declare_signatures(&reg).is_some());
    assert_eq!(type_to_string(&reg, fi.get_return_type_id(&reg)), "FirstTypeNode");
    let fc = cls.get_method_with_name(&reg, "check").unwrap();
    assert_eq!(type_to_string(&reg, fc.get_return_type_id(&reg)), "FirstTypeNode");
    assert_eq!(cfgs.len(), 0);
}

#[test]
fn class_with_heritage() {
    let src = "class C extends Base implements IFoo, IBar { x: number; }";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let class_node = arena.children(root)[0];
    let mut reg = Registry::new();
    let mut cls = ArkClass::new(1, None);
    let mut ir_arena = IrArena::new();
    let mut cfgs: Vec<Cfg> = Vec::new();
    build_normal_ark_class(
        &mut reg,
        &mut ir_arena,
        &mut cfgs,
        AstView { ast: &arena, text: &utf16 },
        class_node,
        ClassTarget { cls: &mut cls, this_type_id: 0 },
    );
    assert_eq!(cls.get_super_class_name(), "Base");
    assert_eq!(cls.get_implemented_interface_names(), vec!["IFoo".to_string(), "IBar".to_string()]);
}

#[test]
fn interface_with_heritage() {
    let src = "interface I extends IBase, IBase2 { x: number; }";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let class_node = arena.children(root)[0];
    let mut reg = Registry::new();
    let mut cls = ArkClass::new(1, None);
    let mut ir_arena = IrArena::new();
    let mut cfgs: Vec<Cfg> = Vec::new();
    build_normal_ark_class(
        &mut reg,
        &mut ir_arena,
        &mut cfgs,
        AstView { ast: &arena, text: &utf16 },
        class_node,
        ClassTarget { cls: &mut cls, this_type_id: 0 },
    );
    assert_eq!(cls.get_super_class_name(), "IBase");
    assert_eq!(cls.get_implemented_interface_names(), Vec::<String>::new());
}

#[test]
fn class_init_methods() {
    let src = "class C { x: number; }";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let class_node = arena.children(root)[0];
    let mut reg = Registry::new();
    let mut cls = ArkClass::new(1, None);
    let mut ir_arena = IrArena::new();
    let mut cfgs: Vec<Cfg> = Vec::new();
    build_normal_ark_class(
        &mut reg,
        &mut ir_arena,
        &mut cfgs,
        AstView { ast: &arena, text: &utf16 },
        class_node,
        ClassTarget { cls: &mut cls, this_type_id: 0 },
    );
    assert!(cls.instance_init_method_sig_id.is_some());
    assert!(cls.static_init_method_sig_id.is_some());
    let names: Vec<String> = cls.get_methods(&reg, true).iter().map(|m| m.get_name(&reg)).collect();
    assert!(names.contains(&"%instInit".to_string()));
    assert!(names.contains(&"%statInit".to_string()));
}

#[test]
fn field_initializer_ir() {
    let src = "class C { x: number = 5; }";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let class_node = arena.children(root)[0];
    let mut reg = Registry::new();
    let mut cls = ArkClass::new(1, None);
    let mut ir_arena = IrArena::new();
    let mut cfgs: Vec<Cfg> = Vec::new();
    build_normal_ark_class(
        &mut reg,
        &mut ir_arena,
        &mut cfgs,
        AstView { ast: &arena, text: &utf16 },
        class_node,
        ClassTarget { cls: &mut cls, this_type_id: 0 },
    );
    assert_eq!(cfgs.len(), 2);
    let inst_id = cls.instance_init_method_sig_id.unwrap();
    let inst = reg.method_sig_canonicalizer.get_model(inst_id as usize).unwrap();
    let body = inst.get_body().unwrap();
    let cfg_id = body.get_cfg().unwrap();
    assert_eq!(cfgs[cfg_id as usize].get_stmts().len(), 3);
}

#[test]
fn static_block_arrow_function_keeps_declaring_class_context() {
    let src = "class C { static { const f = () => 1; } }";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let class_node = arena.children(root)[0];
    let mut reg = Registry::new();
    let mut cls = ArkClass::new(1, None);
    let mut ir_arena = IrArena::new();
    let mut cfgs: Vec<Cfg> = Vec::new();
    build_normal_ark_class(
        &mut reg,
        &mut ir_arena,
        &mut cfgs,
        AstView { ast: &arena, text: &utf16 },
        class_node,
        ClassTarget { cls: &mut cls, this_type_id: 0 },
    );
    let arrow = cls
        .get_methods(&reg, true)
        .into_iter()
        .find(|method| method.get_name(&reg).starts_with("%AM"))
        .expect("static block arrow method should be built");
    assert!(arrow.get_body().is_some());
    assert_eq!(arrow.get_declaring_class_id(), cls.get_class_sig_id());
    assert!(arrow.get_name(&reg).contains("%statBlock0"));
}

#[test]
fn enum_member_arrow_function_keeps_declaring_class_context() {
    let src = "enum E { A = (() => 1)() }";
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let class_node = arena.children(root)[0];
    let mut reg = Registry::new();
    let mut cls = ArkClass::new(1, None);
    let mut ir_arena = IrArena::new();
    let mut cfgs: Vec<Cfg> = Vec::new();
    build_normal_ark_class(
        &mut reg,
        &mut ir_arena,
        &mut cfgs,
        AstView { ast: &arena, text: &utf16 },
        class_node,
        ClassTarget { cls: &mut cls, this_type_id: 0 },
    );
    let arrow = cls
        .get_methods(&reg, true)
        .into_iter()
        .find(|method| method.get_name(&reg).starts_with("%AM"))
        .expect("enum member arrow method should be built");
    assert!(arrow.get_body().is_some());
    assert_eq!(arrow.get_declaring_class_id(), cls.get_class_sig_id());
    assert!(arrow.get_name(&reg).contains("%statInit"));
}
