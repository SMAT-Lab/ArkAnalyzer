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

use arkanalyzer_core::base::position::build_line_starts;
use arkanalyzer_core::frontend::arkts::builder::AstView;
use arkanalyzer_core::frontend::arkts::builder::method_builder::{MethodSignatureContext, build_method_signature, is_method_implementation};
use arkanalyzer_core::model::ark_signature::ClassSignature;
use arkanalyzer_core::registry::Registry;

fn setup(src: &str) -> (Registry, arkanalyzer_parser::ast::Arena, arkanalyzer_parser::ast::NodeId, Vec<u16>, Vec<u32>, i32, ClassSignature) {
    let mut reg = Registry::new();
    let cls_sig = ClassSignature::new("C", 1, None);
    let cls_sig_id = reg.class_sig_canonicalizer.get_or_create_id(&cls_sig) as i32;
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let line_starts = build_line_starts(&utf16);
    let stmt = arena.children(root)[0];
    (reg, arena, stmt, utf16, line_starts, cls_sig_id, cls_sig)
}

fn first_member(arena: &arkanalyzer_parser::ast::Arena, stmt: arkanalyzer_parser::ast::NodeId) -> arkanalyzer_parser::ast::NodeId {
    arena.get(stmt).nodes_field("members")[0]
}

#[test]
fn signature_instance_method() {
    let (mut reg, arena, stmt, utf16, line_starts, cls_id, cls_sig) = setup("class C { m(a: number, b?: string): number { return 0; } }");
    let member = first_member(&arena, stmt);
    let mut counter = 0u32;
    let build = build_method_signature(
        &mut reg,
        AstView { ast: &arena, text: &utf16 },
        member,
        MethodSignatureContext {
            class_generics: &[],
            declaring_class_sig_id: cls_id,
            declaring_class_temp_sig_id: None,
            declaring_class_sig: &cls_sig,
            anonymous_counter: &mut counter,
            declaring_method_name: None,
            line_starts: &line_starts,
        },
    );
    assert_eq!(build.signature.to_string_repr(&reg), "@%unk/%unk: C.m(number, string)");
    assert!(build.is_implementation);
    assert_eq!(build.modifiers & arkanalyzer_core::model::ark_base_model::modifier_type::STATIC, 0);
}

#[test]
fn signature_static_method() {
    let (mut reg, arena, stmt, utf16, line_starts, cls_id, cls_sig) = setup("class C { static s(x: string): void {} }");
    let member = first_member(&arena, stmt);
    let mut counter = 0u32;
    let build = build_method_signature(
        &mut reg,
        AstView { ast: &arena, text: &utf16 },
        member,
        MethodSignatureContext {
            class_generics: &[],
            declaring_class_sig_id: cls_id,
            declaring_class_temp_sig_id: None,
            declaring_class_sig: &cls_sig,
            anonymous_counter: &mut counter,
            declaring_method_name: None,
            line_starts: &line_starts,
        },
    );
    assert_eq!(build.signature.to_string_repr(&reg), "@%unk/%unk: C.[static]s(string)");
    assert_ne!(build.modifiers & arkanalyzer_core::model::ark_base_model::modifier_type::STATIC, 0);
}

#[test]
fn signature_method_generics() {
    let (mut reg, arena, stmt, utf16, line_starts, cls_id, cls_sig) = setup("class C { g<T>(x: T): T { return x; } }");
    let member = first_member(&arena, stmt);
    let mut counter = 0u32;
    let build = build_method_signature(
        &mut reg,
        AstView { ast: &arena, text: &utf16 },
        member,
        MethodSignatureContext {
            class_generics: &[],
            declaring_class_sig_id: cls_id,
            declaring_class_temp_sig_id: None,
            declaring_class_sig: &cls_sig,
            anonymous_counter: &mut counter,
            declaring_method_name: None,
            line_starts: &line_starts,
        },
    );
    assert_eq!(build.signature.to_string_repr(&reg), "@%unk/%unk: C.g(T)");
    assert_eq!(build.generic_type_ids.len(), 1);
}

#[test]
fn is_implementation_classification() {
    let (mut reg, arena, stmt, utf16, _ls, _id, _sig) = setup("class C { m() {} }");
    let member = first_member(&arena, stmt);
    assert!(is_method_implementation(&arena, member));
    let _ = &mut reg;
    let (arena2, root2) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", "interface I { m(): void; }", 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let stmt2 = arena2.children(root2)[0];
    let sig_member = arena2.get(stmt2).nodes_field("members")[0];
    assert!(!is_method_implementation(&arena2, sig_member));
    let _ = utf16;
}
