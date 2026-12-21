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

//! Direct value-flow graph, the Rust port of mainline `src/VFG/DVFG.ts` and
//! `src/VFG/builder/DVFGBuilder.ts`.
//!
//! Nodes are keyed by statement; edges are deduplicated def-to-use pairs derived from
//! statement-level reaching definitions. Field references are grouped by field signature
//! (formal id, falling back to the temporary signature id); other values are grouped by
//! value identity. [`DvfgBuilder`] mirrors the mainline builder over a [`Scene`], and
//! [`build_dvfg`] / [`build_for_method`] are the convenience entry points.
//!
//! Mainline `DVFG` carries a `CallGraph` only for `getCG()`; the Rust graph does not
//! store one because the Rust call graph is a different model and the builder never
//! reads it. Mainline `getEdgeNum()` stays zero (its `addDVFGEdge` never increments
//! `edgeNum`); [`Dvfg::edge_count`] reports the edges actually stored. Statement node
//! ids follow Rust CFG block order, which can differ from the TypeScript block order on
//! the same method even when every edge and reaching-definition set matches.
use crate::base::ir::{IrArena, StmtId, StmtKind, ValueData, ValueId};
use crate::dataflow::reaching_def::ReachingDefResult;
use crate::graph::cfg::BlockId;
use crate::model::ark_method::ArkMethod;
use crate::scene::Scene;
use std::collections::{HashMap, HashSet};

const COMMON_EDGE_KIND: u8 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum DvfgNodeKind {
    Assign = 0,
    Copy = 1,
    Write = 2,
    Load = 3,
    Addr = 4,
    If = 5,
    ActualParm = 6,
    FormalParm = 7,
    ActualRet = 8,
    FormalRet = 9,
    Unary = 10,
    Binary = 11,
    Normal = 12,
}

impl DvfgNodeKind {
    pub fn as_u8(self) -> u8 {
        self as u8
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DvfgNode {
    id: usize,
    kind: DvfgNodeKind,
    stmt: StmtId,
}

impl DvfgNode {
    #[doc(alias = "getID")]
    pub fn get_id(&self) -> usize {
        self.id
    }

    #[doc(alias = "getKind")]
    pub fn get_kind(&self) -> DvfgNodeKind {
        self.kind
    }

    #[doc(alias = "getStmt")]
    pub fn get_stmt(&self) -> StmtId {
        self.stmt
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DvfgEdge {
    src: usize,
    dst: usize,
    kind: u8,
}

impl DvfgEdge {
    #[doc(alias = "getSrcID")]
    pub fn get_src_id(&self) -> usize {
        self.src
    }

    #[doc(alias = "getDstID")]
    pub fn get_dst_id(&self) -> usize {
        self.dst
    }

    #[doc(alias = "getKind")]
    pub fn get_kind(&self) -> u8 {
        self.kind
    }
}

#[derive(Clone, Debug, Default)]
pub struct Dvfg {
    nodes: Vec<DvfgNode>,
    stmt_to_node: HashMap<StmtId, usize>,
    edges: Vec<DvfgEdge>,
    outgoing: Vec<Vec<usize>>,
    incoming: Vec<Vec<usize>>,
    edge_keys: HashSet<(usize, usize, u8)>,
}

impl Dvfg {
    pub fn new() -> Self {
        Self::default()
    }

    #[doc(alias = "getGraphName")]
    pub fn get_graph_name(&self) -> &'static str {
        "Direct-VFG"
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    #[doc(alias = "getNodes")]
    pub fn get_nodes(&self) -> &[DvfgNode] {
        &self.nodes
    }

    #[doc(alias = "getEdges")]
    pub fn get_edges(&self) -> &[DvfgEdge] {
        &self.edges
    }

    #[doc(alias = "getNode")]
    pub fn get_node(&self, id: usize) -> Option<&DvfgNode> {
        self.nodes.get(id)
    }

    #[doc(alias = "getNodeIdByStmt")]
    pub fn get_node_id_by_stmt(&self, stmt: StmtId) -> Option<usize> {
        self.stmt_to_node.get(&stmt).copied()
    }

    #[doc(alias = "getOrNewNode")]
    pub fn get_or_new_node(&mut self, arena: &IrArena, stmt: StmtId) -> usize {
        if let Some(&id) = self.stmt_to_node.get(&stmt) {
            return id;
        }
        let kind = if matches!(arena.stmt(stmt).kind, StmtKind::Assign { .. }) {
            DvfgNodeKind::Assign
        } else {
            DvfgNodeKind::Normal
        };
        self.add_node(stmt, kind)
    }

    pub fn add_node(&mut self, stmt: StmtId, kind: DvfgNodeKind) -> usize {
        let id = self.nodes.len();
        self.nodes.push(DvfgNode { id, kind, stmt });
        self.outgoing.push(Vec::new());
        self.incoming.push(Vec::new());
        self.stmt_to_node.insert(stmt, id);
        id
    }

    pub fn add_edge(&mut self, src: usize, dst: usize) -> bool {
        if src >= self.nodes.len() || dst >= self.nodes.len() {
            return false;
        }
        if !self.edge_keys.insert((src, dst, COMMON_EDGE_KIND)) {
            return false;
        }
        let edge_id = self.edges.len();
        self.edges.push(DvfgEdge { src, dst, kind: COMMON_EDGE_KIND });
        self.outgoing[src].push(edge_id);
        self.incoming[dst].push(edge_id);
        true
    }

    #[doc(alias = "hasEdge")]
    pub fn has_edge(&self, src: usize, dst: usize) -> bool {
        self.edge_keys.contains(&(src, dst, COMMON_EDGE_KIND))
    }

    #[doc(alias = "getOutgoingEdges")]
    pub fn get_outgoing_edges(&self, node: usize) -> Vec<&DvfgEdge> {
        self.outgoing.get(node).into_iter().flatten().map(|&edge| &self.edges[edge]).collect()
    }

    #[doc(alias = "getIncomingEdges")]
    pub fn get_incoming_edges(&self, node: usize) -> Vec<&DvfgEdge> {
        self.incoming.get(node).into_iter().flatten().map(|&edge| &self.edges[edge]).collect()
    }

    #[doc(alias = "dumpDot")]
    pub fn dump_dot(&self, scene: &Scene) -> String {
        let title = self.get_graph_name();
        let mut out = format!("digraph \"{title}\" {{\n\n\tlabel=\"{title}\";\n\n");
        for node in &self.nodes {
            let stmt = scene.ir_arena.stmt_to_string(&scene.registry, node.stmt, 0);
            let label = escape_dot(&format!("ID: {}\n{}", node.id, stmt));
            out.push_str(&format!("\tNode{} [shape=recode,shape=box,label=\"{}\"];\n", node.id, label));
            for edge in self.get_outgoing_edges(node.id) {
                out.push_str(&format!("\tNode{} -> Node{}[color=black]\n", edge.src, edge.dst));
            }
        }
        out.push_str("}\n\n");
        out
    }
}

fn escape_dot(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut index = 0;
    while index < chars.len() {
        let current = chars[index];
        match current {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("  "),
            '\\' => match chars.get(index + 1).copied() {
                Some('l') => out.push('\\'),
                Some('|') | Some('{') | Some('}') => {
                    index += 2;
                    continue;
                }
                _ => out.push_str("\\\\"),
            },
            '{' | '}' | '<' | '>' | '|' | '"' => {
                out.push('\\');
                out.push(current);
            }
            _ => out.push(current),
        }
        index += 1;
    }
    out
}

pub struct DvfgBuilder<'a> {
    dvfg: &'a mut Dvfg,
    scene: &'a Scene,
}

impl<'a> DvfgBuilder<'a> {
    pub fn new(dvfg: &'a mut Dvfg, scene: &'a Scene) -> Self {
        Self { dvfg, scene }
    }

    pub fn build(&mut self) {
        for method in self.scene.get_methods() {
            if method.get_body().and_then(|body| body.get_cfg()).is_some() {
                self.build_for_method(&method);
            }
        }
    }

    #[doc(alias = "buildForMethod")]
    pub fn build_for_method(&mut self, method: &ArkMethod) {
        let Some(cfg_id) = method.get_body().and_then(|body| body.get_cfg()) else {
            return;
        };
        let Some(cfg) = self.scene.cfgs.get(cfg_id as usize) else {
            return;
        };
        let arena = &self.scene.ir_arena;
        let solution = ReachingDefResult::compute_statement_level(arena, &self.scene.registry, cfg);
        let ordered = ReachingDefResult::statement_ids(cfg);
        let definition_map = build_definition_map(arena, &ordered);
        for (index, &reach) in ordered.iter().enumerate() {
            let block = BlockId::new(u32::try_from(index).expect("statement count exceeds u32")).expect("block id is valid");
            let reaching = solution.get_in(block);
            let used_values = statement_used_values(arena, reach);
            for used in used_values {
                add_used_value_edges(&mut *self.dvfg, arena, used, reach, &reaching, &definition_map);
            }
        }
    }

    #[doc(alias = "getOrNewNode")]
    pub fn get_or_new_node(&mut self, stmt: StmtId) -> usize {
        self.dvfg.get_or_new_node(&self.scene.ir_arena, stmt)
    }

    pub fn dvfg(&self) -> &Dvfg {
        self.dvfg
    }
}

fn add_used_value_edges(dvfg: &mut Dvfg, arena: &IrArena, used: ValueId, reach: StmtId, reaching: &HashSet<StmtId>, definition_map: &HashMap<DefinitionKey, Vec<StmtId>>) {
    let key = definition_key(arena, used);
    let Some(definitions) = definition_map.get(&key) else {
        return;
    };
    for &definition in definitions {
        if !reaching.contains(&definition) {
            continue;
        }
        let src = dvfg.get_or_new_node(arena, definition);
        let dst = dvfg.get_or_new_node(arena, reach);
        dvfg.add_edge(src, dst);
    }
}

#[doc(alias = "buildDvfg")]
pub fn build_dvfg(scene: &Scene) -> Dvfg {
    let mut graph = Dvfg::new();
    DvfgBuilder::new(&mut graph, scene).build();
    graph
}

#[doc(alias = "buildForMethod")]
pub fn build_for_method(scene: &Scene, method: &ArkMethod) -> Dvfg {
    let mut graph = Dvfg::new();
    DvfgBuilder::new(&mut graph, scene).build_for_method(method);
    graph
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum FieldKey {
    Formal(i32),
    Temporary(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum DefinitionKey {
    Value(ValueId),
    Field(FieldKey),
}

fn definition_key(arena: &IrArena, value: ValueId) -> DefinitionKey {
    let field = match arena.value(value) {
        ValueData::InstanceFieldRef { field, .. } | ValueData::StaticFieldRef { field } => field,
        _ => return DefinitionKey::Value(value),
    };
    if field.get_field_sig_id() >= 0 {
        DefinitionKey::Field(FieldKey::Formal(field.get_field_sig_id()))
    } else if let Some(temp) = field.temp_sig() {
        DefinitionKey::Field(FieldKey::Temporary(temp.get()))
    } else {
        DefinitionKey::Value(value)
    }
}

fn build_definition_map(arena: &IrArena, ordered: &[StmtId]) -> HashMap<DefinitionKey, Vec<StmtId>> {
    let mut definitions: HashMap<DefinitionKey, Vec<StmtId>> = HashMap::new();
    for &stmt in ordered {
        let Some(def) = arena.stmt_def(stmt) else {
            continue;
        };
        definitions.entry(definition_key(arena, def)).or_default().push(stmt);
    }
    definitions
}

fn statement_used_values(arena: &IrArena, stmt: StmtId) -> Vec<ValueId> {
    let mut values = Vec::new();
    match &arena.stmt(stmt).kind {
        StmtKind::Assign { right, .. } => used_values(arena, *right, &mut values),
        StmtKind::Invoke { invoke_expr } => used_values(arena, *invoke_expr, &mut values),
        StmtKind::If { condition_expr } => used_values(arena, *condition_expr, &mut values),
        StmtKind::Return { op } | StmtKind::Throw { op } => used_values(arena, *op, &mut values),
        StmtKind::ReturnVoid | StmtKind::Dummy { .. } | StmtKind::AliasTypeDefine(_) => {}
    }
    values
}

fn used_values(arena: &IrArena, value: ValueId, out: &mut Vec<ValueId>) {
    match arena.value(value) {
        ValueData::Constant(_) => {}
        ValueData::InstanceInvokeExpr { invoke, .. } | ValueData::StaticInvokeExpr { invoke } | ValueData::PtrInvokeExpr { invoke, .. } => {
            for &arg in arena.invoke_args_of(invoke) {
                used_values(arena, arg, out);
            }
        }
        ValueData::ConditionExpr { .. }
        | ValueData::NormalBinopExpr { .. }
        | ValueData::NewExpr { .. }
        | ValueData::NewArrayExpr { .. }
        | ValueData::DeleteExpr { .. }
        | ValueData::AwaitExpr { .. }
        | ValueData::YieldExpr { .. }
        | ValueData::TypeOfExpr { .. }
        | ValueData::InstanceOfExpr { .. }
        | ValueData::CastExpr { .. }
        | ValueData::PhiExpr(_)
        | ValueData::UnopExpr { .. } => {
            let mut uses = Vec::new();
            get_uses(arena, value, &mut uses);
            for used in uses {
                used_values(arena, used, out);
            }
        }
        _ => out.push(value),
    }
}

fn get_uses(arena: &IrArena, value: ValueId, out: &mut Vec<ValueId>) {
    match arena.value(value) {
        ValueData::ArrayRef { base, index } => {
            out.push(*base);
            get_uses(arena, *base, out);
            out.push(*index);
            get_uses(arena, *index, out);
        }
        ValueData::InstanceFieldRef { base, .. } => {
            out.push(*base);
            get_uses(arena, *base, out);
        }
        ValueData::GlobalRef { reference: Some(reference), .. } => {
            get_uses(arena, *reference, out);
        }
        ValueData::GlobalRef { reference: None, .. } => {}
        ValueData::InstanceInvokeExpr { base, invoke } => {
            out.push(*base);
            get_uses(arena, *base, out);
            let args = arena.invoke_args_of(invoke);
            for &arg in args {
                out.push(arg);
            }
            for &arg in args {
                get_uses(arena, arg, out);
            }
        }
        ValueData::StaticInvokeExpr { invoke } => {
            let args = arena.invoke_args_of(invoke);
            for &arg in args {
                out.push(arg);
            }
            for &arg in args {
                get_uses(arena, arg, out);
            }
        }
        ValueData::PtrInvokeExpr { ptr, invoke } => {
            out.push(*ptr);
            let args = arena.invoke_args_of(invoke);
            for &arg in args {
                out.push(arg);
            }
            for &arg in args {
                get_uses(arena, arg, out);
            }
        }
        ValueData::ConditionExpr { binop } | ValueData::NormalBinopExpr { binop } => {
            out.push(binop.op1);
            get_uses(arena, binop.op1, out);
            out.push(binop.op2);
            get_uses(arena, binop.op2, out);
        }
        ValueData::NewArrayExpr { size, .. } => {
            out.push(*size);
            get_uses(arena, *size, out);
        }
        ValueData::DeleteExpr { field } => {
            out.push(*field);
            get_uses(arena, *field, out);
        }
        ValueData::AwaitExpr { promise } => {
            out.push(*promise);
            get_uses(arena, *promise, out);
        }
        ValueData::YieldExpr { yield_value } => {
            out.push(*yield_value);
            get_uses(arena, *yield_value, out);
        }
        ValueData::TypeOfExpr { op } | ValueData::InstanceOfExpr { op, .. } | ValueData::CastExpr { op, .. } | ValueData::UnopExpr { op, .. } => {
            out.push(*op);
            get_uses(arena, *op, out);
        }
        ValueData::PhiExpr(phi) => {
            out.extend(phi.args.iter().copied());
        }
        _ => {}
    }
}
