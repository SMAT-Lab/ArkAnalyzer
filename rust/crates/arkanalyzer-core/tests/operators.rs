use arkanalyzer_core::base::operators::{is_relational_operator, token_to_binary_operator, token_to_unary_operator};

#[test]
fn unary_operator_mapping() {
    assert_eq!(token_to_unary_operator(40), Some("-"));
    assert_eq!(token_to_unary_operator(54), Some("~"));
    assert_eq!(token_to_unary_operator(53), Some("!"));
    assert_eq!(token_to_unary_operator(39), None);
}

#[test]
fn binary_operator_mapping() {
    assert_eq!(token_to_binary_operator(39), Some("+"));
    assert_eq!(token_to_binary_operator(40), Some("-"));
    assert_eq!(token_to_binary_operator(41), Some("*"));
    assert_eq!(token_to_binary_operator(43), Some("/"));
    assert_eq!(token_to_binary_operator(42), Some("**"));
    assert_eq!(token_to_binary_operator(60), Some("??"));
    assert_eq!(token_to_binary_operator(49), Some(">>>"));
    assert_eq!(token_to_binary_operator(55), Some("&&"));
    assert_eq!(token_to_binary_operator(56), Some("||"));
    assert_eq!(token_to_binary_operator(36), Some("==="));
    assert_eq!(token_to_binary_operator(37), Some("!=="));
    assert_eq!(token_to_binary_operator(29), Some("<"));
    assert_eq!(token_to_binary_operator(33), Some(">="));
    assert_eq!(token_to_binary_operator(102), None);
}

#[test]
fn relational_classification() {
    assert!(is_relational_operator("==="));
    assert!(is_relational_operator("<"));
    assert!(is_relational_operator("in"));
    assert!(!is_relational_operator("+"));
    assert!(!is_relational_operator("&&"));
}
