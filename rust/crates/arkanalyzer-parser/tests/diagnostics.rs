use arkanalyzer_parser::parse_with_full_options_result;

#[test]
fn invalid_source_exposes_diagnostics() {
    let result = parse_with_full_options_result("bad.ts", "class {", 99, 3, Vec::new(), String::new(), String::new(), Vec::new());
    assert!(!result.diagnostics.is_empty());
    assert_eq!(result.diagnostics[0].code, "E_SYNTAX");
    assert!(result.diagnostics[0].end >= result.diagnostics[0].start);
}

#[test]
fn valid_source_has_no_diagnostics() {
    let result = parse_with_full_options_result("good.ts", "class A { m(): void {} }", 99, 3, Vec::new(), String::new(), String::new(), Vec::new());
    assert!(result.diagnostics.is_empty());
}
