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

use super::model::PagEdgeKind;
use super::model::PagNodeKind;
use super::model::PagValue;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IntraProceduralEdge {
    pub src: PagValue,
    pub dst: PagValue,
    pub src_kind: PagNodeKind,
    pub dst_kind: PagNodeKind,
    pub kind: PagEdgeKind,
    pub stmt: u32,
    pub src_is_static_field: bool,
    pub dst_is_static_field: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InterProceduralEdge {
    pub src: PagValue,
    pub dst: PagValue,
    pub kind: PagEdgeKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CallSiteKey {
    pub caller: i32,
    pub callee: i32,
    pub stmt: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DynCallSiteKey {
    pub caller: i32,
    pub stmt: u32,
}
