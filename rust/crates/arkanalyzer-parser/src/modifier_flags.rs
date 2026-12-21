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
pub struct ModifierFlags(pub u32);

impl ModifierFlags {
    pub const NONE: ModifierFlags = ModifierFlags(0);
    pub const EXPORT: ModifierFlags = ModifierFlags(1);
    pub const AMBIENT: ModifierFlags = ModifierFlags(2);
    pub const PUBLIC: ModifierFlags = ModifierFlags(4);
    pub const PRIVATE: ModifierFlags = ModifierFlags(8);
    pub const PROTECTED: ModifierFlags = ModifierFlags(16);
    pub const STATIC: ModifierFlags = ModifierFlags(32);
    pub const READONLY: ModifierFlags = ModifierFlags(64);
    pub const ACCESSOR: ModifierFlags = ModifierFlags(128);
    pub const ABSTRACT: ModifierFlags = ModifierFlags(256);
    pub const ASYNC: ModifierFlags = ModifierFlags(512);
    pub const DEFAULT: ModifierFlags = ModifierFlags(1024);
    pub const CONST: ModifierFlags = ModifierFlags(2048);
    pub const HAS_COMPUTED_JS_DOC_MODIFIERS: ModifierFlags = ModifierFlags(4096);
    pub const DEPRECATED: ModifierFlags = ModifierFlags(8192);
    pub const OVERRIDE: ModifierFlags = ModifierFlags(16384);
    pub const IN: ModifierFlags = ModifierFlags(32768);
    pub const OUT: ModifierFlags = ModifierFlags(65536);
    pub const DECORATOR: ModifierFlags = ModifierFlags(131072);
    pub const HAS_COMPUTED_FLAGS: ModifierFlags = ModifierFlags(536870912);
    pub const ACCESSIBILITY_MODIFIER: ModifierFlags = ModifierFlags(28);
    pub const PARAMETER_PROPERTY_MODIFIER: ModifierFlags = ModifierFlags(16476);
    pub const NON_PUBLIC_ACCESSIBILITY_MODIFIER: ModifierFlags = ModifierFlags(24);
    pub const TYPE_SCRIPT_MODIFIER: ModifierFlags = ModifierFlags(117086);
    pub const EXPORT_DEFAULT: ModifierFlags = ModifierFlags(1025);
    pub const ALL: ModifierFlags = ModifierFlags(258047);
    pub const MODIFIER: ModifierFlags = ModifierFlags(126975);
}

impl std::ops::BitOr for ModifierFlags {
    type Output = ModifierFlags;
    fn bitor(self, rhs: ModifierFlags) -> ModifierFlags {
        ModifierFlags(self.0 | rhs.0)
    }
}
impl std::ops::BitAnd for ModifierFlags {
    type Output = ModifierFlags;
    fn bitand(self, rhs: ModifierFlags) -> ModifierFlags {
        ModifierFlags(self.0 & rhs.0)
    }
}
impl std::ops::BitOrAssign for ModifierFlags {
    fn bitor_assign(&mut self, rhs: ModifierFlags) {
        self.0 |= rhs.0;
    }
}
impl std::ops::BitAndAssign for ModifierFlags {
    fn bitand_assign(&mut self, rhs: ModifierFlags) {
        self.0 &= rhs.0;
    }
}
