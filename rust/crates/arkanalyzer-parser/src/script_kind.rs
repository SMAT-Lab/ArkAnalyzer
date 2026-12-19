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
pub struct ScriptKind(pub u32);

impl ScriptKind {
    pub const UNKNOWN: ScriptKind = ScriptKind(0);
    pub const JS: ScriptKind = ScriptKind(1);
    pub const JSX: ScriptKind = ScriptKind(2);
    pub const TS: ScriptKind = ScriptKind(3);
    pub const TSX: ScriptKind = ScriptKind(4);
    pub const EXTERNAL: ScriptKind = ScriptKind(5);
    pub const JSON: ScriptKind = ScriptKind(6);
    pub const DEFERRED: ScriptKind = ScriptKind(7);
    pub const ETS: ScriptKind = ScriptKind(8);
}
