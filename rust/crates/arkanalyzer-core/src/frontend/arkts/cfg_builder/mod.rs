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

mod blocks;
mod conditionals;
mod loops;
mod statement_graph;
mod switch;
mod try_finally;

use crate::base::ir::IrArena;
use crate::frontend::arkts::lowering::ir_transformer::IrTransformer;
use crate::graph::cfg::BasicBlock;
use crate::graph::cfg::Cfg;
use crate::model::ark_class::ArkClass;
use crate::registry::Registry;
use arkanalyzer_parser::ast::Arena;
use arkanalyzer_parser::ast::NodeId;
use indexmap::IndexSet;

pub type SBId = u32;

pub type BBId = u32;

#[derive(Clone, Debug)]
pub struct StmtBuilder {
    pub type_tag: String,
    pub code: String,
    pub ast_node: Option<NodeId>,
    pub scope_id: u32,
    pub next: Option<SBId>,
    pub lasts: IndexSet<SBId>,
    pub next_t: Option<SBId>,
    pub next_f: Option<SBId>,
    pub nexts: Vec<SBId>,
    pub block: Option<BBId>,
    pub walked: bool,
    pub index: u32,
    pub pass_times: u32,
    pub is_do_while: bool,
    pub has_do_while_body: bool,
    pub try_first: Option<SBId>,
    pub catch_statement: Option<SBId>,
    pub finally_statement: Option<SBId>,
    pub try_exit: Option<SBId>,
    pub catch_error: String,
    pub after_switch: Option<SBId>,
    pub after_final: Option<SBId>,
    pub do_statement: Option<SBId>,
    pub switch_cases: Vec<SBId>,
    pub switch_case_positions: Vec<crate::base::position::FullPosition>,
    pub switch_case_labels: Vec<String>,
    pub switch_default: Option<SBId>,
    pub ast_is_case: bool,
}

impl StmtBuilder {
    fn new(type_tag: &str, code: String, ast_node: Option<NodeId>, scope_id: u32) -> Self {
        Self {
            type_tag: type_tag.to_string(),
            code,
            ast_node,
            scope_id,
            next: None,
            lasts: IndexSet::new(),
            next_t: None,
            next_f: None,
            nexts: Vec::new(),
            block: None,
            walked: false,
            index: 0,
            pass_times: 0,
            is_do_while: false,
            has_do_while_body: false,
            try_first: None,
            catch_statement: None,
            finally_statement: None,
            try_exit: None,
            catch_error: String::new(),
            after_switch: None,
            after_final: None,
            do_statement: None,
            switch_cases: Vec::new(),
            switch_case_positions: Vec::new(),
            switch_case_labels: Vec::new(),
            switch_default: None,
            ast_is_case: false,
        }
    }

    #[doc(alias = "isCondition")]
    pub fn is_condition(&self) -> bool {
        self.type_tag == "ifStatement" || self.type_tag == "loopStatement" || self.type_tag == "catchOrNot"
    }
    #[doc(alias = "isSwitch")]
    pub fn is_switch(&self) -> bool {
        self.type_tag == "switchStatement"
    }
    #[doc(alias = "isTry")]
    pub fn is_try(&self) -> bool {
        self.type_tag == "tryStatement"
    }
}

#[derive(Clone, Debug)]
pub struct BlockBuilder {
    pub id: BBId,
    pub stmts: Vec<SBId>,
    pub nexts: Vec<BBId>,
    pub lasts: Vec<BBId>,
}

pub struct CfgBuilder {
    pub stmts: Vec<StmtBuilder>,
    pub blocks: Vec<BlockBuilder>,
    pub entry: SBId,
    pub exit: SBId,
    pub exits: Vec<SBId>,
    pub loop_stack: Vec<SBId>,
    pub break_stack: Vec<SBId>,
    pub statement_array: Vec<SBId>,
    pub scopes_count: u32,
    pub empty_body: bool,
    pub declaring_method_sig_id: Option<u32>,
    pub alias_declaring_method_sig_id: Option<u32>,
    pub line_starts: std::rc::Rc<Vec<u32>>,
    pub in_builder_method: bool,
    pub nested_methods: Vec<(crate::model::ark_method::ArkMethod, Cfg)>,
    pub nested_classes: Vec<(crate::model::ark_class::ArkClass, Vec<Cfg>)>,
    pub ast_root: Option<NodeId>,
    pub declaring_class: Option<ArkClass>,
}

struct CfgBuildEnv<'a> {
    cfg: &'a mut Cfg,
    arena: &'a mut IrArena,
    reg: &'a mut Registry,
    it: &'a mut IrTransformer,
}

struct CfgArena<'a> {
    cfg: &'a mut Cfg,
    arena: &'a mut IrArena,
}

#[derive(Clone, Copy)]
struct TryBlocks<'a> {
    try_bfs: &'a [u32],
    try_tails: &'a [u32],
    catch_bfs: &'a [u32],
    catch_tails: &'a [u32],
}

#[derive(Clone, Copy)]
struct FinallyBlocks<'a> {
    finally_bfs: &'a [u32],
    finally_tails: &'a [u32],
    finally_end: Option<u32>,
}

struct FinallyInputs<'a> {
    finally_cfg: u32,
    after_finally_block: Option<u32>,
    finally_region: Option<&'a std::collections::HashSet<u32>>,
    source_blocks: &'a std::collections::HashSet<u32>,
}

impl Default for CfgBuilder {
    fn default() -> Self {
        Self::new()
    }
}

struct CfgSource<'a> {
    ast: &'a Arena,
    text: &'a [u16],
    parameters: &'a [(String, u32)],
    params_position: &'a indexmap::IndexMap<String, crate::base::position::FullPosition>,
}

struct CfgBlockBuild {
    active: Vec<BBId>,
    stable_to_cfg: std::collections::HashMap<BBId, u32>,
    cfg: Cfg,
    loop_condition_cfg_blocks: Vec<(u32, SBId)>,
    switch_cfg_blocks: Vec<(u32, SBId)>,
    switch_values: std::collections::HashMap<SBId, Vec<crate::frontend::arkts::lowering::value_transformer::ValueAndStmts>>,
    try_cfg_blocks: Vec<(u32, SBId)>,
}

struct CfgRebuildData<'a> {
    it: &'a mut IrTransformer,
    stable_to_cfg: &'a mut std::collections::HashMap<BBId, u32>,
    loop_condition_cfg_blocks: &'a [(u32, SBId)],
    switch_cfg_blocks: &'a [(u32, SBId)],
    switch_values: &'a std::collections::HashMap<SBId, Vec<crate::frontend::arkts::lowering::value_transformer::ValueAndStmts>>,
    try_cfg_blocks: &'a [(u32, SBId)],
}

struct CfgBlockContext<'a, 'src> {
    it: &'a mut IrTransformer,
    arena: &'a mut IrArena,
    reg: &'a mut Registry,
    source: &'a CfgSource<'src>,
    switch_values: &'a mut std::collections::HashMap<SBId, Vec<crate::frontend::arkts::lowering::value_transformer::ValueAndStmts>>,
    cfg_idx: u32,
    stable: BBId,
}

impl CfgBuilder {
    #[doc(alias = "buildCfg")]
    pub fn build_cfg(
        &mut self,
        arena: &mut IrArena,
        reg: &mut Registry,
        ast: &Arena,
        text: &[u16],
        parameters: &[(String, u32)],
        this_type_id: u32,
    ) -> (Cfg, indexmap::IndexMap<String, u32>, indexmap::IndexMap<String, u32>) {
        let mut it = self.new_cfg_transformer(arena, reg, ast, text, this_type_id);
        let params_position = match self.ast_root {
            Some(root) => crate::frontend::arkts::builder::method_builder::params_positions_from_node(ast, root, text, &self.line_starts),
            None => indexmap::IndexMap::new(),
        };
        let source = CfgSource {
            ast,
            text,
            parameters,
            params_position: &params_position,
        };
        let CfgBlockBuild {
            active,
            mut stable_to_cfg,
            mut cfg,
            loop_condition_cfg_blocks,
            switch_cfg_blocks,
            switch_values,
            try_cfg_blocks,
        } = self.build_cfg_blocks(&mut it, arena, reg, source);
        self.link_cfg_blocks(&mut cfg, &active, &stable_to_cfg);
        let mut rebuild_data = CfgRebuildData {
            it: &mut it,
            stable_to_cfg: &mut stable_to_cfg,
            loop_condition_cfg_blocks: &loop_condition_cfg_blocks,
            switch_cfg_blocks: &switch_cfg_blocks,
            switch_values: &switch_values,
            try_cfg_blocks: &try_cfg_blocks,
        };
        self.rebuild_cfg_blocks(&mut cfg, arena, reg, ast, &mut rebuild_data);
        Self::prune_and_sort_cfg(&mut cfg, arena);
        self.nested_methods = it.vt.drain_pending_nested();
        self.nested_classes = it.vt.drain_pending_nested_classes();
        let globals: indexmap::IndexMap<String, u32> = it
            .vt
            .globals
            .as_ref()
            .map(|globals| globals.iter().map(|(name, id)| (name.clone(), id.get())).collect())
            .unwrap_or_default();
        Self::assign_cfg_local_declaring_stmts(&cfg, arena, &globals);
        cfg.shrink_block_vecs();
        let locals = it.vt.locals.iter().map(|(name, id)| (name.clone(), id.get())).collect();
        (cfg, locals, globals)
    }

    fn new_cfg_transformer(&mut self, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, text: &[u16], this_type_id: u32) -> IrTransformer {
        let mut it = IrTransformer::new(arena, this_type_id);
        if !self.line_starts.is_empty() {
            it.vt.set_line_starts(self.line_starts.clone());
        }
        it.vt.in_builder_method = self.in_builder_method;
        it.vt.declaring_method_sig_id = self.declaring_method_sig_id;
        it.vt.alias_declaring_method_sig_id = self.alias_declaring_method_sig_id;
        let context_started = std::time::Instant::now();
        if let Some(cls) = self.declaring_class.clone() {
            let method_name = self
                .declaring_method_sig_id
                .and_then(|sig_id| reg.method_sig_canonicalizer.get(sig_id as usize))
                .map(|sig| sig.method_sub_signature.method_name.to_string());
            it.vt.set_model_context(cls, method_name);
        } else {
            it.vt.restore_model_context(arena, reg);
        }
        crate::dfx::build_counters::add("cfg.model_context", context_started.elapsed().as_nanos() as u64);
        let prereg_started = std::time::Instant::now();
        if let Some(root) = self.ast_root {
            it.pre_register_local_classes(arena, reg, ast, root, text);
            it.collect_nested_function_names(ast, root);
        }
        crate::dfx::build_counters::add("cfg.pre_register", prereg_started.elapsed().as_nanos() as u64);
        it
    }

    fn build_cfg_blocks(&mut self, it: &mut IrTransformer, arena: &mut IrArena, reg: &mut Registry, source: CfgSource<'_>) -> CfgBlockBuild {
        let active: Vec<BBId> = self.blocks.iter().enumerate().filter(|(_, b)| !b.stmts.is_empty()).map(|(i, _)| i as BBId).collect();
        let mut stable_to_cfg: std::collections::HashMap<BBId, u32> = std::collections::HashMap::new();
        for (cfg_idx, &stable) in active.iter().enumerate() {
            stable_to_cfg.insert(stable, cfg_idx as u32);
        }
        let mut cfg = Cfg::new();
        let mut loop_condition_cfg_blocks: Vec<(u32, SBId)> = Vec::new();
        let mut switch_cfg_blocks: Vec<(u32, SBId)> = Vec::new();
        let mut switch_values: std::collections::HashMap<SBId, Vec<crate::frontend::arkts::lowering::value_transformer::ValueAndStmts>> = std::collections::HashMap::new();
        let mut try_cfg_blocks: Vec<(u32, SBId)> = Vec::new();
        let ir_loop_started = std::time::Instant::now();
        for (cfg_idx, &stable) in active.iter().enumerate() {
            let (bb, loop_sb, switch_sb, try_sb) = self.build_cfg_block(CfgBlockContext {
                it,
                arena,
                reg,
                source: &source,
                switch_values: &mut switch_values,
                cfg_idx: cfg_idx as u32,
                stable,
            });
            if let Some(loop_sb) = loop_sb {
                loop_condition_cfg_blocks.push((cfg_idx as u32, loop_sb));
            }
            if let Some(ssb) = switch_sb {
                switch_cfg_blocks.push((cfg_idx as u32, ssb));
            }
            if let Some(last_sb) = try_sb {
                try_cfg_blocks.push((cfg_idx as u32, last_sb));
            }
            cfg.add_block(arena, bb);
        }
        crate::dfx::build_counters::add("cfg.ir_loop", ir_loop_started.elapsed().as_nanos() as u64);
        CfgBlockBuild {
            active,
            stable_to_cfg,
            cfg,
            loop_condition_cfg_blocks,
            switch_cfg_blocks,
            switch_values,
            try_cfg_blocks,
        }
    }

    fn build_cfg_block(&mut self, context: CfgBlockContext<'_, '_>) -> (BasicBlock, Option<SBId>, Option<SBId>, Option<SBId>) {
        let CfgBlockContext {
            it,
            arena,
            reg,
            source,
            switch_values,
            cfg_idx,
            stable,
        } = context;
        let ast = source.ast;
        let text = source.text;
        let block = &self.blocks[stable as usize];
        let mut bb = BasicBlock::new();
        bb.id = cfg_idx as i32;
        if cfg_idx == 0 {
            let prebuild = it.vt.prebuild_stmts(arena, source.parameters, source.params_position);
            for stmt in prebuild {
                bb.add_stmt(stmt);
            }
        }
        let mut loop_sb: Option<SBId> = None;
        let mut switch_sb: Option<SBId> = None;
        for &sb_id in &block.stmts {
            let sb = &self.stmts[sb_id as usize];
            if sb.type_tag == "loopStatement" {
                loop_sb = Some(sb_id);
            }
            if sb.is_switch() {
                switch_sb = Some(sb_id);
                switch_values.extend(sb.ast_node.map(|node| (sb_id, it.switch_statement_to_value_and_stmts(arena, reg, ast, node, text))));
                continue;
            }
            let ast_node = if !sb.code.is_empty() { sb.ast_node } else { None };
            if ast_node.is_none() && sb.code.starts_with("return") {
                bb.add_stmt(self.generate_return_stmt(arena, reg, it));
            }
            if let Some(node) = ast_node {
                bb.stmts.extend(it.ts_node_to_stmts(arena, reg, ast, node, text));
            }
        }
        let try_sb = block.stmts.last().copied().filter(|&last_sb| self.stmts[last_sb as usize].is_try());
        (bb, loop_sb, switch_sb, try_sb)
    }

    fn rebuild_cfg_blocks(&mut self, cfg: &mut Cfg, arena: &mut IrArena, reg: &mut Registry, ast: &Arena, data: &mut CfgRebuildData<'_>) {
        let loop_condition_blocks: std::collections::HashSet<u32> = data.loop_condition_cfg_blocks.iter().map(|&(cfg_idx, _)| cfg_idx).collect();
        let rebuild_started = std::time::Instant::now();
        for &(cfg_idx, loop_sb) in data.loop_condition_cfg_blocks {
            self.rebuild_loop_block(cfg, arena, reg, cfg_idx, loop_sb, &loop_condition_blocks);
        }
        crate::dfx::build_counters::add("cfg.rebuild_loop", rebuild_started.elapsed().as_nanos() as u64);
        let switch_started = std::time::Instant::now();
        {
            let mut env = CfgBuildEnv {
                cfg: &mut *cfg,
                arena: &mut *arena,
                reg: &mut *reg,
                it: &mut *data.it,
            };
            self.rebuild_switch_blocks(&mut env, data.switch_cfg_blocks, data.stable_to_cfg, data.switch_values);
        }
        crate::dfx::build_counters::add("cfg.rebuild_switch", switch_started.elapsed().as_nanos() as u64);
        let cond_started = std::time::Instant::now();
        self.rebuild_conditional_blocks(cfg, arena);
        crate::dfx::build_counters::add("cfg.rebuild_cond", cond_started.elapsed().as_nanos() as u64);
        for v in data.stable_to_cfg.values_mut() {
            let mut cur = *v;
            while let Some(next) = cfg.block_remap.get(&crate::base::ids::BlockId::new(cur).expect("cfg block id is valid")) {
                cur = next.get();
            }
            *v = cur;
        }
        self.rebuild_if_blocks(cfg, arena);
        {
            let mut env = CfgBuildEnv {
                cfg: &mut *cfg,
                arena: &mut *arena,
                reg: &mut *reg,
                it: &mut *data.it,
            };
            self.rebuild_try_blocks(&mut env, data.try_cfg_blocks, data.stable_to_cfg, ast);
        }
        self.merge_loop_initial_blocks(cfg, arena);
        if let Some(head) = cfg.block(cfg.entry_block.get()).get_head() {
            cfg.set_starting_stmt(head);
        }
    }

    fn link_cfg_blocks(&self, cfg: &mut Cfg, active: &[BBId], stable_to_cfg: &std::collections::HashMap<BBId, u32>) {
        let links_started = std::time::Instant::now();
        for &stable in active {
            let cfg_idx = stable_to_cfg[&stable];
            let block = &self.blocks[stable as usize];
            self.link_block_neighbors(cfg, cfg_idx, block, stable_to_cfg);
        }
        crate::dfx::build_counters::add("cfg.links", links_started.elapsed().as_nanos() as u64);
    }

    fn link_block_neighbors(&self, cfg: &mut Cfg, cfg_idx: u32, block: &BlockBuilder, stable_to_cfg: &std::collections::HashMap<BBId, u32>) {
        for &succ in &block.nexts {
            if let Some(&succ_cfg) = stable_to_cfg.get(&succ) {
                cfg.block_mut(cfg_idx).add_successor_block(succ_cfg.into());
            }
        }
        for &pred in &block.lasts {
            if let Some(&pred_cfg) = stable_to_cfg.get(&pred) {
                cfg.block_mut(cfg_idx).add_predecessor_block(pred_cfg.into());
            }
        }
    }

    fn prune_and_sort_cfg(cfg: &mut Cfg, arena: &mut IrArena) {
        let empty_blocks: Vec<_> = (1..cfg.blocks.len())
            .map(|index| crate::base::ids::BlockId::new(index as u32).expect("cfg block id is valid"))
            .filter(|block| !cfg.removed_blocks.contains(block) && cfg.block(*block).stmts.is_empty())
            .collect();
        for e in empty_blocks {
            let preds = cfg.block(e).predecessor_blocks.clone();
            let succs = cfg.block(e).successor_blocks.clone();
            for &p in &preds {
                cfg.block_mut(p).remove_successor_block(e);
                add_missing_successors(cfg, p, &succs);
            }
            for &s in &succs {
                cfg.block_mut(s).remove_predecessor_block(e);
                add_missing_predecessors(cfg, s, &preds);
            }
            cfg.prune_basic_block(e);
        }
        cfg.topological_sort_block_order(arena);
        let mut next_id = 0i32;
        for bid in 0..cfg.blocks.len() {
            if cfg.removed_blocks.contains(&crate::base::ids::BlockId::new(bid as u32).expect("cfg block id is valid")) {
                continue;
            }
            cfg.blocks[bid].id = next_id;
            next_id += 1;
        }
    }

    fn assign_cfg_local_declaring_stmts(cfg: &Cfg, arena: &mut IrArena, globals: &indexmap::IndexMap<String, u32>) {
        // TS's Cfg construction records the defining statement of every assigned local
        // (skipping captured globals). Several passes (e.g. the if(!x) condition rewrite)
        // rely on Local.declaringStmt.
        for block in &cfg.blocks {
            for &stmt_id in &block.stmts {
                assign_local_declaring_stmt(arena, globals, stmt_id);
            }
        }
    }

    pub fn new() -> Self {
        let mut stmts = Vec::new();
        let entry = 0;
        stmts.push(StmtBuilder::new("entry", String::new(), None, 0));
        let exit = 1;
        stmts.push(StmtBuilder::new("exit", "return;".to_string(), None, 0));
        Self {
            stmts,
            blocks: Vec::new(),
            entry,
            exit,
            exits: Vec::new(),
            loop_stack: Vec::new(),
            break_stack: Vec::new(),
            statement_array: Vec::new(),
            scopes_count: 0,
            empty_body: false,
            declaring_method_sig_id: None,
            alias_declaring_method_sig_id: None,
            line_starts: std::rc::Rc::new(Vec::new()),
            in_builder_method: false,
            nested_methods: Vec::new(),
            nested_classes: Vec::new(),
            ast_root: None,
            declaring_class: None,
        }
    }
}

fn add_missing_successors(cfg: &mut Cfg, block: crate::base::ids::BlockId, succs: &crate::graph::cfg::EdgeList) {
    for &succ in succs {
        if !cfg.block(block).successor_blocks.contains(&succ) {
            cfg.block_mut(block).add_successor_block(succ);
        }
    }
}

fn add_missing_predecessors(cfg: &mut Cfg, block: crate::base::ids::BlockId, preds: &crate::graph::cfg::EdgeList) {
    for &pred in preds {
        if !cfg.block(block).predecessor_blocks.contains(&pred) {
            cfg.block_mut(block).add_predecessor_block(pred);
        }
    }
}

fn assign_local_declaring_stmt(arena: &mut IrArena, globals: &indexmap::IndexMap<String, u32>, stmt_id: crate::base::ir::StmtId) {
    let left = match &arena.stmt(stmt_id).kind {
        crate::base::ir::StmtKind::Assign { left, .. } => *left,
        _ => return,
    };
    let crate::base::ir::ValueData::Local(local) = arena.value(left) else {
        return;
    };
    if globals.contains_key(crate::base::ir::local_str(&arena.strings, local)) || local.get_declaring_stmt().is_some() {
        return;
    }
    if let crate::base::ir::ValueData::Local(local) = arena.value_mut(left) {
        local.set_declaring_stmt(Some(stmt_id));
    }
}
