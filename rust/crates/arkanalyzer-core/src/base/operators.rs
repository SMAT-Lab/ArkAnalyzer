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

pub mod unary_operator {
    pub const NEG: &str = "-";
    pub const BITWISE_NOT: &str = "~";
    pub const LOGICAL_NOT: &str = "!";
    pub const ADDR: &str = "&";
    pub const DEREF: &str = "*";
}

/// Closed set stored on `UnopExpr`. Only the three tokens that lowering writes.
/// `ADDR` and `DEREF` stay string constants; nothing stores them on a value.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOperator {
    Neg,
    BitwiseNot,
    LogicalNot,
}

impl UnaryOperator {
    pub fn as_str(self) -> &'static str {
        match self {
            UnaryOperator::Neg => unary_operator::NEG,
            UnaryOperator::BitwiseNot => unary_operator::BITWISE_NOT,
            UnaryOperator::LogicalNot => unary_operator::LOGICAL_NOT,
        }
    }
}

impl std::fmt::Display for UnaryOperator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

pub mod normal_binary_operator {
    pub const NULLISH_COALESCING: &str = "??";
    pub const EXPONENTIATION: &str = "**";
    pub const DIVISION: &str = "/";
    pub const ADDITION: &str = "+";
    pub const SUBTRACTION: &str = "-";
    pub const MULTIPLICATION: &str = "*";
    pub const REMAINDER: &str = "%";
    pub const LEFT_SHIFT: &str = "<<";
    pub const RIGHT_SHIFT: &str = ">>";
    pub const UNSIGNED_RIGHT_SHIFT: &str = ">>>";
    pub const BITWISE_AND: &str = "&";
    pub const BITWISE_OR: &str = "|";
    pub const BITWISE_XOR: &str = "^";
    pub const LOGICAL_AND: &str = "&&";
    pub const LOGICAL_OR: &str = "||";
}

pub mod relational_binary_operator {
    pub const LESS_THAN: &str = "<";
    pub const LESS_THAN_OR_EQUAL: &str = "<=";
    pub const GREATER_THAN: &str = ">";
    pub const GREATER_THAN_OR_EQUAL: &str = ">=";
    pub const EQUALITY: &str = "==";
    pub const INEQUALITY: &str = "!=";
    pub const STRICT_EQUALITY: &str = "===";
    pub const STRICT_INEQUALITY: &str = "!==";
    pub const IS_PROPERTY_OF: &str = "in";
}

pub fn token_to_unary_operator(token: u16) -> Option<UnaryOperator> {
    match token {
        40 => Some(UnaryOperator::Neg),
        54 => Some(UnaryOperator::BitwiseNot),
        53 => Some(UnaryOperator::LogicalNot),
        _ => None,
    }
}

pub fn compound_assignment_token_to_binary_operator(token: u16) -> Option<BinaryOperator> {
    match token {
        77 => Some(BinaryOperator::NullishCoalescing),
        67 => Some(BinaryOperator::Exponentiation),
        68 => Some(BinaryOperator::Division),
        64 => Some(BinaryOperator::Addition),
        65 => Some(BinaryOperator::Subtraction),
        66 => Some(BinaryOperator::Multiplication),
        69 => Some(BinaryOperator::Remainder),
        70 => Some(BinaryOperator::LeftShift),
        71 => Some(BinaryOperator::RightShift),
        72 => Some(BinaryOperator::UnsignedRightShift),
        73 => Some(BinaryOperator::BitwiseAnd),
        74 => Some(BinaryOperator::BitwiseOr),
        78 => Some(BinaryOperator::BitwiseXor),
        76 => Some(BinaryOperator::LogicalAnd),
        75 => Some(BinaryOperator::LogicalOr),
        _ => None,
    }
}

/// Closed set stored on `BinopExprData`. `as_str` is the same text IR printing used
/// when the operator was a `&'static str`, so dumps stay byte-identical.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOperator {
    NullishCoalescing,
    Exponentiation,
    Division,
    Addition,
    Subtraction,
    Multiplication,
    Remainder,
    LeftShift,
    RightShift,
    UnsignedRightShift,
    BitwiseAnd,
    BitwiseOr,
    BitwiseXor,
    LogicalAnd,
    LogicalOr,
    LessThan,
    LessThanOrEqual,
    GreaterThan,
    GreaterThanOrEqual,
    Equality,
    Inequality,
    StrictEquality,
    StrictInequality,
    IsPropertyOf,
}

impl BinaryOperator {
    pub fn as_str(self) -> &'static str {
        match self {
            BinaryOperator::NullishCoalescing => normal_binary_operator::NULLISH_COALESCING,
            BinaryOperator::Exponentiation => normal_binary_operator::EXPONENTIATION,
            BinaryOperator::Division => normal_binary_operator::DIVISION,
            BinaryOperator::Addition => normal_binary_operator::ADDITION,
            BinaryOperator::Subtraction => normal_binary_operator::SUBTRACTION,
            BinaryOperator::Multiplication => normal_binary_operator::MULTIPLICATION,
            BinaryOperator::Remainder => normal_binary_operator::REMAINDER,
            BinaryOperator::LeftShift => normal_binary_operator::LEFT_SHIFT,
            BinaryOperator::RightShift => normal_binary_operator::RIGHT_SHIFT,
            BinaryOperator::UnsignedRightShift => normal_binary_operator::UNSIGNED_RIGHT_SHIFT,
            BinaryOperator::BitwiseAnd => normal_binary_operator::BITWISE_AND,
            BinaryOperator::BitwiseOr => normal_binary_operator::BITWISE_OR,
            BinaryOperator::BitwiseXor => normal_binary_operator::BITWISE_XOR,
            BinaryOperator::LogicalAnd => normal_binary_operator::LOGICAL_AND,
            BinaryOperator::LogicalOr => normal_binary_operator::LOGICAL_OR,
            BinaryOperator::LessThan => relational_binary_operator::LESS_THAN,
            BinaryOperator::LessThanOrEqual => relational_binary_operator::LESS_THAN_OR_EQUAL,
            BinaryOperator::GreaterThan => relational_binary_operator::GREATER_THAN,
            BinaryOperator::GreaterThanOrEqual => relational_binary_operator::GREATER_THAN_OR_EQUAL,
            BinaryOperator::Equality => relational_binary_operator::EQUALITY,
            BinaryOperator::Inequality => relational_binary_operator::INEQUALITY,
            BinaryOperator::StrictEquality => relational_binary_operator::STRICT_EQUALITY,
            BinaryOperator::StrictInequality => relational_binary_operator::STRICT_INEQUALITY,
            BinaryOperator::IsPropertyOf => relational_binary_operator::IS_PROPERTY_OF,
        }
    }

    #[doc(alias = "isRelational")]
    pub fn is_relational(self) -> bool {
        is_relational_operator(self.as_str())
    }
}

impl PartialEq<&str> for BinaryOperator {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<BinaryOperator> for &str {
    fn eq(&self, other: &BinaryOperator) -> bool {
        *self == other.as_str()
    }
}

impl std::fmt::Display for BinaryOperator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

pub fn token_to_binary_operator(token: u16) -> Option<BinaryOperator> {
    match token {
        60 => Some(BinaryOperator::NullishCoalescing),
        42 => Some(BinaryOperator::Exponentiation),
        43 => Some(BinaryOperator::Division),
        39 => Some(BinaryOperator::Addition),
        40 => Some(BinaryOperator::Subtraction),
        41 => Some(BinaryOperator::Multiplication),
        44 => Some(BinaryOperator::Remainder),
        47 => Some(BinaryOperator::LeftShift),
        48 => Some(BinaryOperator::RightShift),
        49 => Some(BinaryOperator::UnsignedRightShift),
        50 => Some(BinaryOperator::BitwiseAnd),
        51 => Some(BinaryOperator::BitwiseOr),
        52 => Some(BinaryOperator::BitwiseXor),
        55 => Some(BinaryOperator::LogicalAnd),
        56 => Some(BinaryOperator::LogicalOr),
        29 => Some(BinaryOperator::LessThan),
        32 => Some(BinaryOperator::LessThanOrEqual),
        31 => Some(BinaryOperator::GreaterThan),
        33 => Some(BinaryOperator::GreaterThanOrEqual),
        34 => Some(BinaryOperator::Equality),
        35 => Some(BinaryOperator::Inequality),
        36 => Some(BinaryOperator::StrictEquality),
        37 => Some(BinaryOperator::StrictInequality),
        _ => None,
    }
}

#[doc(alias = "isRelationalOperator")]
pub fn is_relational_operator(op: &str) -> bool {
    matches!(
        op,
        relational_binary_operator::LESS_THAN
            | relational_binary_operator::LESS_THAN_OR_EQUAL
            | relational_binary_operator::GREATER_THAN
            | relational_binary_operator::GREATER_THAN_OR_EQUAL
            | relational_binary_operator::EQUALITY
            | relational_binary_operator::INEQUALITY
            | relational_binary_operator::STRICT_EQUALITY
            | relational_binary_operator::STRICT_INEQUALITY
            | relational_binary_operator::IS_PROPERTY_OF
    )
}
