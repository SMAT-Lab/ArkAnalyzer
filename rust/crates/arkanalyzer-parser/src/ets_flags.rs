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
pub struct EtsFlags(pub u32);

impl EtsFlags {
    pub const NONE: EtsFlags = EtsFlags(0);
    pub const STRUCT_CONTEXT: EtsFlags = EtsFlags(2);
    pub const ETS_EXTEND_COMPONENTS_CONTEXT: EtsFlags = EtsFlags(4);
    pub const ETS_STYLES_COMPONENTS_CONTEXT: EtsFlags = EtsFlags(8);
    pub const ETS_BUILD_CONTEXT: EtsFlags = EtsFlags(16);
    pub const ETS_BUILDER_CONTEXT: EtsFlags = EtsFlags(32);
    pub const ETS_STATE_STYLES_CONTEXT: EtsFlags = EtsFlags(64);
    pub const ETS_COMPONENTS_CONTEXT: EtsFlags = EtsFlags(128);
    pub const ETS_NEW_EXPRESSION_CONTEXT: EtsFlags = EtsFlags(256);
    pub const UI_CALLBACK_CONTEXT: EtsFlags = EtsFlags(512);
    pub const SYNTAX_COMPONENT_CONTEXT: EtsFlags = EtsFlags(1024);
    pub const SYNTAX_DATA_SOURCE_CONTEXT: EtsFlags = EtsFlags(2048);
    pub const NO_ETS_COMPONENT_CONTEXT: EtsFlags = EtsFlags(4096);
}

impl std::ops::BitOr for EtsFlags {
    type Output = EtsFlags;
    fn bitor(self, rhs: EtsFlags) -> EtsFlags {
        EtsFlags(self.0 | rhs.0)
    }
}
impl std::ops::BitAnd for EtsFlags {
    type Output = EtsFlags;
    fn bitand(self, rhs: EtsFlags) -> EtsFlags {
        EtsFlags(self.0 & rhs.0)
    }
}
impl std::ops::BitOrAssign for EtsFlags {
    fn bitor_assign(&mut self, rhs: EtsFlags) {
        self.0 |= rhs.0;
    }
}
impl std::ops::BitAndAssign for EtsFlags {
    fn bitand_assign(&mut self, rhs: EtsFlags) {
        self.0 &= rhs.0;
    }
}
