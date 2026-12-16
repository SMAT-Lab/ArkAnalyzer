pub mod unary_operator {
    pub const NEG: &str = "-";
    pub const BITWISE_NOT: &str = "~";
    pub const LOGICAL_NOT: &str = "!";
    pub const ADDR: &str = "&";
    pub const DEREF: &str = "*";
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

pub fn token_to_unary_operator(token: u16) -> Option<&'static str> {
    match token {
        40 => Some(unary_operator::NEG),
        54 => Some(unary_operator::BITWISE_NOT),
        53 => Some(unary_operator::LOGICAL_NOT),
        _ => None,
    }
}

pub fn compound_assignment_token_to_binary_operator(token: u16) -> Option<&'static str> {
    match token {
        77 => Some(normal_binary_operator::NULLISH_COALESCING),
        67 => Some(normal_binary_operator::EXPONENTIATION),
        68 => Some(normal_binary_operator::DIVISION),
        64 => Some(normal_binary_operator::ADDITION),
        65 => Some(normal_binary_operator::SUBTRACTION),
        66 => Some(normal_binary_operator::MULTIPLICATION),
        69 => Some(normal_binary_operator::REMAINDER),
        70 => Some(normal_binary_operator::LEFT_SHIFT),
        71 => Some(normal_binary_operator::RIGHT_SHIFT),
        72 => Some(normal_binary_operator::UNSIGNED_RIGHT_SHIFT),
        73 => Some(normal_binary_operator::BITWISE_AND),
        74 => Some(normal_binary_operator::BITWISE_OR),
        78 => Some(normal_binary_operator::BITWISE_XOR),
        76 => Some(normal_binary_operator::LOGICAL_AND),
        75 => Some(normal_binary_operator::LOGICAL_OR),
        _ => None,
    }
}

pub fn token_to_binary_operator(token: u16) -> Option<&'static str> {
    match token {
        60 => Some(normal_binary_operator::NULLISH_COALESCING),
        42 => Some(normal_binary_operator::EXPONENTIATION),
        43 => Some(normal_binary_operator::DIVISION),
        39 => Some(normal_binary_operator::ADDITION),
        40 => Some(normal_binary_operator::SUBTRACTION),
        41 => Some(normal_binary_operator::MULTIPLICATION),
        44 => Some(normal_binary_operator::REMAINDER),
        47 => Some(normal_binary_operator::LEFT_SHIFT),
        48 => Some(normal_binary_operator::RIGHT_SHIFT),
        49 => Some(normal_binary_operator::UNSIGNED_RIGHT_SHIFT),
        50 => Some(normal_binary_operator::BITWISE_AND),
        51 => Some(normal_binary_operator::BITWISE_OR),
        52 => Some(normal_binary_operator::BITWISE_XOR),
        55 => Some(normal_binary_operator::LOGICAL_AND),
        56 => Some(normal_binary_operator::LOGICAL_OR),
        29 => Some(relational_binary_operator::LESS_THAN),
        32 => Some(relational_binary_operator::LESS_THAN_OR_EQUAL),
        31 => Some(relational_binary_operator::GREATER_THAN),
        33 => Some(relational_binary_operator::GREATER_THAN_OR_EQUAL),
        34 => Some(relational_binary_operator::EQUALITY),
        35 => Some(relational_binary_operator::INEQUALITY),
        36 => Some(relational_binary_operator::STRICT_EQUALITY),
        37 => Some(relational_binary_operator::STRICT_INEQUALITY),
        _ => None,
    }
}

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
