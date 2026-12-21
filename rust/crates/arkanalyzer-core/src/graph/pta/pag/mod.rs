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

//! Pointer assignment graph (PAG) for the pointer analysis.
//!
//! Ported from `src/callgraph/pointerAnalysis/Pag.ts`. Node ids are `usize` and are
//! allocated by `Pag` starting at 1 (the TypeScript version uses `nodeNum + 1`).
//! Value factory dispatch (which `Value` becomes which node kind) stays in the
//! builder layer; this module owns the graph, the edge side effects and the points-to
//! sets, so the builder port can be validated against the same behavior.

mod edges;
mod func;
mod model;
mod node;
mod store;

pub use edges::{CallSiteKey, DynCallSiteKey, InterProceduralEdge, IntraProceduralEdge};
pub use func::{FuncPag, InterFuncPag};
pub use model::{ContainerNodeData, EdgeSets, FieldNodeData, FuncNodeData, LocalNodeData, PagEdge, PagEdgeKind, PagError, PagNode, PagNodeData, PagNodeId, PagNodeKind, PagValue, ThisRefNodeData};
pub use node::{classify_node_kind, initial_data_for};
pub use store::Pag;

#[cfg(test)]
mod tests;
