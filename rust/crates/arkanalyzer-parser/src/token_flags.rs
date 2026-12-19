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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TokenFlags(pub u32);

impl TokenFlags {
    pub const NONE: TokenFlags = TokenFlags(0);
    pub const PRECEDING_LINE_BREAK: TokenFlags = TokenFlags(1);
    pub const PRECEDING_JS_DOC_COMMENT: TokenFlags = TokenFlags(2);
    pub const UNTERMINATED: TokenFlags = TokenFlags(4);
    pub const EXTENDED_UNICODE_ESCAPE: TokenFlags = TokenFlags(8);
    pub const SCIENTIFIC: TokenFlags = TokenFlags(16);
    pub const OCTAL: TokenFlags = TokenFlags(32);
    pub const HEX_SPECIFIER: TokenFlags = TokenFlags(64);
    pub const BINARY_SPECIFIER: TokenFlags = TokenFlags(128);
    pub const OCTAL_SPECIFIER: TokenFlags = TokenFlags(256);
    pub const CONTAINS_SEPARATOR: TokenFlags = TokenFlags(512);
    pub const UNICODE_ESCAPE: TokenFlags = TokenFlags(1024);
    pub const CONTAINS_INVALID_ESCAPE: TokenFlags = TokenFlags(2048);
    pub const BINARY_OR_OCTAL_SPECIFIER: TokenFlags = TokenFlags(384);
    pub const NUMERIC_LITERAL_FLAGS: TokenFlags = TokenFlags(1008);
    pub const TEMPLATE_LITERAL_LIKE_FLAGS: TokenFlags = TokenFlags(2048);
}

impl std::ops::BitOr for TokenFlags {
    type Output = TokenFlags;
    fn bitor(self, rhs: TokenFlags) -> TokenFlags {
        TokenFlags(self.0 | rhs.0)
    }
}
impl std::ops::BitAnd for TokenFlags {
    type Output = TokenFlags;
    fn bitand(self, rhs: TokenFlags) -> TokenFlags {
        TokenFlags(self.0 & rhs.0)
    }
}
impl std::ops::BitOrAssign for TokenFlags {
    fn bitor_assign(&mut self, rhs: TokenFlags) {
        self.0 |= rhs.0;
    }
}
impl std::ops::BitAndAssign for TokenFlags {
    fn bitand_assign(&mut self, rhs: TokenFlags) {
        self.0 &= rhs.0;
    }
}
