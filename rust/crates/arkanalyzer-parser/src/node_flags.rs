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
pub struct NodeFlags(pub u32);

impl NodeFlags {
    pub const NONE: NodeFlags = NodeFlags(0);
    pub const LET: NodeFlags = NodeFlags(1);
    pub const CONST: NodeFlags = NodeFlags(2);
    pub const NESTED_NAMESPACE: NodeFlags = NodeFlags(4);
    pub const SYNTHESIZED: NodeFlags = NodeFlags(8);
    pub const NAMESPACE: NodeFlags = NodeFlags(16);
    pub const OPTIONAL_CHAIN: NodeFlags = NodeFlags(32);
    pub const EXPORT_CONTEXT: NodeFlags = NodeFlags(64);
    pub const CONTAINS_THIS: NodeFlags = NodeFlags(128);
    pub const HAS_IMPLICIT_RETURN: NodeFlags = NodeFlags(256);
    pub const HAS_EXPLICIT_RETURN: NodeFlags = NodeFlags(512);
    pub const GLOBAL_AUGMENTATION: NodeFlags = NodeFlags(1024);
    pub const HAS_ASYNC_FUNCTIONS: NodeFlags = NodeFlags(2048);
    pub const DISALLOW_IN_CONTEXT: NodeFlags = NodeFlags(4096);
    pub const YIELD_CONTEXT: NodeFlags = NodeFlags(8192);
    pub const DECORATOR_CONTEXT: NodeFlags = NodeFlags(16384);
    pub const AWAIT_CONTEXT: NodeFlags = NodeFlags(32768);
    pub const DISALLOW_CONDITIONAL_TYPES_CONTEXT: NodeFlags = NodeFlags(65536);
    pub const THIS_NODE_HAS_ERROR: NodeFlags = NodeFlags(131072);
    pub const JAVA_SCRIPT_FILE: NodeFlags = NodeFlags(262144);
    pub const THIS_NODE_OR_ANY_SUB_NODES_HAS_ERROR: NodeFlags = NodeFlags(524288);
    pub const HAS_AGGREGATED_CHILD_DATA: NodeFlags = NodeFlags(1048576);
    pub const POSSIBLY_CONTAINS_DYNAMIC_IMPORT: NodeFlags = NodeFlags(2097152);
    pub const POSSIBLY_CONTAINS_IMPORT_META: NodeFlags = NodeFlags(4194304);
    pub const JS_DOC: NodeFlags = NodeFlags(8388608);
    pub const AMBIENT: NodeFlags = NodeFlags(16777216);
    pub const IN_WITH_STATEMENT: NodeFlags = NodeFlags(33554432);
    pub const JSON_FILE: NodeFlags = NodeFlags(67108864);
    pub const TYPE_CACHED: NodeFlags = NodeFlags(134217728);
    pub const DEPRECATED: NodeFlags = NodeFlags(268435456);
    pub const KIT_IMPORT_FLAGS: NodeFlags = NodeFlags(536870912);
    pub const ETS_CONTEXT: NodeFlags = NodeFlags(1073741824);
    pub const BLOCK_SCOPED: NodeFlags = NodeFlags(3);
    pub const REACHABILITY_CHECK_FLAGS: NodeFlags = NodeFlags(768);
    pub const REACHABILITY_AND_EMIT_FLAGS: NodeFlags = NodeFlags(2816);
    pub const CONTEXT_FLAGS: NodeFlags = NodeFlags(1124462592);
    pub const TYPE_EXCLUDES_FLAGS: NodeFlags = NodeFlags(40960);
    pub const PERMANENTLY_SET_INCREMENTAL_FLAGS: NodeFlags = NodeFlags(6291456);
}

impl std::ops::BitOr for NodeFlags {
    type Output = NodeFlags;
    fn bitor(self, rhs: NodeFlags) -> NodeFlags {
        NodeFlags(self.0 | rhs.0)
    }
}
impl std::ops::BitAnd for NodeFlags {
    type Output = NodeFlags;
    fn bitand(self, rhs: NodeFlags) -> NodeFlags {
        NodeFlags(self.0 & rhs.0)
    }
}
impl std::ops::BitOrAssign for NodeFlags {
    fn bitor_assign(&mut self, rhs: NodeFlags) {
        self.0 |= rhs.0;
    }
}
impl std::ops::BitAndAssign for NodeFlags {
    fn bitand_assign(&mut self, rhs: NodeFlags) {
        self.0 &= rhs.0;
    }
}
