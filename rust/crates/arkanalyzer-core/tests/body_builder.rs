use arkanalyzer_core::base::ir::{IrArena, StmtKind};
use arkanalyzer_core::common::registry::Registry;
use arkanalyzer_core::graph::cfg::Cfg;

fn build_body(src: &str) -> (Registry, IrArena, Option<Cfg>) {
    let mut reg = Registry::new();
    let mut arena = IrArena::new();
    let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options("t.ts", src, 99, 3, Vec::new(), String::new(), String::new(), Vec::new());
    let utf16: Vec<u16> = src.encode_utf16().collect();
    let func_node = ast.children(root)[0];
    let cfg = arkanalyzer_core::model::builder::body_builder::build_method_body(&mut arena, &mut reg, &ast, func_node, &utf16, &[], 0, None, None).map(|(cfg, _, _, _, _)| cfg);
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
