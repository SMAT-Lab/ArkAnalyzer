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

use arkanalyzer_core::base::ir::{IrArena, StmtKind};
use arkanalyzer_core::frontend::arkts::builder::{AstView, DeclaringMethod};
use arkanalyzer_core::graph::cfg::Cfg;
use arkanalyzer_core::registry::Registry;

fn build_body(src: &str) -> (Registry, IrArena, Option<Cfg>) {
    let mut reg = Registry::new();
    let mut arena = IrArena::new();
    let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let func_node = ast.children(root)[0];
    let cfg = arkanalyzer_core::frontend::arkts::builder::body_builder::build_method_body(
        &mut arena,
        &mut reg,
        AstView { ast: &ast, text: &utf16 },
        func_node,
        &[],
        0,
        DeclaringMethod { sig_id: None, class: None },
    )
    .map(|(cfg, _, _, _, _)| cfg);
    (reg, arena, cfg)
}

#[test]
fn method_body_linear() {
    let (_reg, _arena, cfg) = build_body("function f() { const x = 5; return x; }");
    assert!(cfg.is_some());
    let cfg = cfg.unwrap();
    assert_eq!(cfg.blocks.len(), 1);
    assert_eq!(cfg.block(0).stmts.len(), 3);
}

#[test]
fn method_body_empty_block() {
    let (_reg, arena, cfg) = build_body("function f() { }");
    assert!(cfg.is_some());
    let cfg = cfg.unwrap();
    assert_eq!(cfg.blocks.len(), 1);
    assert_eq!(cfg.block(0).stmts.len(), 2);
    let stmts = &cfg.block(0).stmts;
    assert!(matches!(arena.stmt(*stmts.last().unwrap()).kind, StmtKind::ReturnVoid));
}

#[test]
fn method_body_if_else() {
    let (_reg, _arena, cfg) = build_body("function f() { if (c) { a = 1; } else { a = 2; } return a; }");
    assert!(cfg.is_some());
    let cfg = cfg.unwrap();
    assert_eq!(cfg.blocks.len(), 4);
}
