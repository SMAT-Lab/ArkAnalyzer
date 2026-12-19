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

use arkanalyzer_core::base::operators::{BinaryOperator, UnaryOperator, is_relational_operator, token_to_binary_operator, token_to_unary_operator};

#[test]
fn unary_operator_mapping() {
    assert_eq!(std::mem::size_of::<UnaryOperator>(), 1);
    assert_eq!(token_to_unary_operator(40).map(UnaryOperator::as_str), Some("-"));
    assert_eq!(token_to_unary_operator(54).map(UnaryOperator::as_str), Some("~"));
    assert_eq!(token_to_unary_operator(53).map(UnaryOperator::as_str), Some("!"));
    assert_eq!(token_to_unary_operator(39), None);
}

#[test]
fn binary_operator_mapping() {
    assert_eq!(token_to_binary_operator(39).map(BinaryOperator::as_str), Some("+"));
    assert_eq!(token_to_binary_operator(40).map(BinaryOperator::as_str), Some("-"));
    assert_eq!(token_to_binary_operator(41).map(BinaryOperator::as_str), Some("*"));
    assert_eq!(token_to_binary_operator(43).map(BinaryOperator::as_str), Some("/"));
    assert_eq!(token_to_binary_operator(42).map(BinaryOperator::as_str), Some("**"));
    assert_eq!(token_to_binary_operator(60).map(BinaryOperator::as_str), Some("??"));
    assert_eq!(token_to_binary_operator(49).map(BinaryOperator::as_str), Some(">>>"));
    assert_eq!(token_to_binary_operator(55).map(BinaryOperator::as_str), Some("&&"));
    assert_eq!(token_to_binary_operator(56).map(BinaryOperator::as_str), Some("||"));
    assert_eq!(token_to_binary_operator(36).map(BinaryOperator::as_str), Some("==="));
    assert_eq!(token_to_binary_operator(37).map(BinaryOperator::as_str), Some("!=="));
    assert_eq!(token_to_binary_operator(29).map(BinaryOperator::as_str), Some("<"));
    assert_eq!(token_to_binary_operator(33).map(BinaryOperator::as_str), Some(">="));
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
