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

//! CFG and basic block bindings.

use napi_derive::napi;

use arkanalyzer_core::graph::cfg::BasicBlock;

use crate::error::{guard, not_found};
use crate::shared::{SharedScene, with_scene_ref};

#[napi(object)]
pub struct BlockDto {
    pub id: u32,
    pub stmts: Vec<u32>,
    pub predecessors: Vec<u32>,
    pub successors: Vec<u32>,
}

fn block_summary(block_id: u32, block: &BasicBlock) -> BlockDto {
    BlockDto {
        id: block_id,
        stmts: block.stmts.iter().map(|stmt| stmt.get()).collect(),
        predecessors: block.predecessor_blocks.iter().map(|block| block.get()).collect(),
        successors: block.successor_blocks.iter().map(|block| block.get()).collect(),
    }
}

#[napi]
pub struct NativeCfg {
    pub(crate) scene: SharedScene,
    pub(crate) cfg_id: u32,
}

#[napi]
impl NativeCfg {
    #[napi(getter)]
    pub fn id(&self) -> u32 {
        self.cfg_id
    }

    #[napi(js_name = "getBlocks")]
    pub fn get_blocks(&self) -> napi::Result<Vec<NativeBlock>> {
        let scene_handle = self.scene.clone();
        let cfg_id = self.cfg_id;
        guard("cfg.getBlocks", move || {
            with_scene_ref(&scene_handle, |scene| {
                let cfg = scene.cfgs.get(cfg_id as usize).ok_or_else(|| not_found(format!("cfg not found: {cfg_id}")))?;
                Ok(cfg
                    .get_blocks()
                    .map(|block_id| NativeBlock {
                        scene: scene_handle.clone(),
                        cfg_id,
                        id: block_id.into(),
                    })
                    .collect())
            })
        })
    }

    #[napi(js_name = "getBlockSummaries")]
    pub fn get_block_summaries(&self) -> napi::Result<Vec<BlockDto>> {
        let scene = self.scene.clone();
        let cfg_id = self.cfg_id;
        guard("cfg.getBlockSummaries", move || {
            with_scene_ref(&scene, |scene| {
                let cfg = scene.cfgs.get(cfg_id as usize).ok_or_else(|| not_found(format!("cfg not found: {cfg_id}")))?;
                Ok(cfg.get_blocks().map(|block_id| block_summary(block_id.into(), cfg.block(block_id))).collect())
            })
        })
    }

    #[napi(js_name = "getStmts")]
    pub fn get_stmts(&self) -> napi::Result<Vec<crate::api::ir::NativeStmt>> {
        let scene_handle = self.scene.clone();
        let cfg_id = self.cfg_id;
        guard("cfg.getStmts", move || {
            with_scene_ref(&scene_handle, |scene| {
                let cfg = scene.cfgs.get(cfg_id as usize).ok_or_else(|| not_found(format!("cfg not found: {cfg_id}")))?;
                Ok(cfg
                    .get_stmts()
                    .into_iter()
                    .map(|stmt_id| crate::api::ir::NativeStmt {
                        scene: scene_handle.clone(),
                        id: stmt_id.into(),
                    })
                    .collect())
            })
        })
    }

    #[napi(js_name = "getStartingBlock")]
    pub fn get_starting_block(&self) -> napi::Result<Option<u32>> {
        let scene = self.scene.clone();
        let cfg_id = self.cfg_id;
        guard("cfg.getStartingBlock", move || {
            with_scene_ref(&scene, |scene| {
                let cfg = scene.cfgs.get(cfg_id as usize).ok_or_else(|| not_found(format!("cfg not found: {cfg_id}")))?;
                Ok(cfg.get_starting_block(&scene.ir_arena).map(|block| block.get()))
            })
        })
    }
}

#[napi]
pub struct NativeBlock {
    pub(crate) scene: SharedScene,
    pub(crate) cfg_id: u32,
    pub(crate) id: u32,
}

#[napi]
impl NativeBlock {
    #[napi(getter)]
    pub fn id(&self) -> u32 {
        self.id
    }

    #[napi(js_name = "getStmts")]
    pub fn get_stmts(&self) -> napi::Result<Vec<crate::api::ir::NativeStmt>> {
        let scene_handle = self.scene.clone();
        let cfg_id = self.cfg_id;
        let block_id = self.id;
        guard("block.getStmts", move || {
            with_scene_ref(&scene_handle, |scene| {
                let cfg = scene.cfgs.get(cfg_id as usize).ok_or_else(|| not_found(format!("cfg not found: {cfg_id}")))?;
                let block = cfg.blocks.get(block_id as usize).ok_or_else(|| not_found(format!("block not found: {block_id}")))?;
                Ok(block
                    .stmts
                    .iter()
                    .map(|&stmt_id| crate::api::ir::NativeStmt {
                        scene: scene_handle.clone(),
                        id: stmt_id.into(),
                    })
                    .collect())
            })
        })
    }

    #[napi(js_name = "getPredecessors")]
    pub fn get_predecessors(&self) -> napi::Result<Vec<u32>> {
        let scene = self.scene.clone();
        let cfg_id = self.cfg_id;
        let block_id = self.id;
        guard("block.getPredecessors", move || {
            with_scene_ref(&scene, |scene| {
                let cfg = scene.cfgs.get(cfg_id as usize).ok_or_else(|| not_found(format!("cfg not found: {cfg_id}")))?;
                let block = cfg.blocks.get(block_id as usize).ok_or_else(|| not_found(format!("block not found: {block_id}")))?;
                Ok(block.predecessor_blocks.iter().map(|block| block.get()).collect())
            })
        })
    }

    #[napi(js_name = "getSuccessors")]
    pub fn get_successors(&self) -> napi::Result<Vec<u32>> {
        let scene = self.scene.clone();
        let cfg_id = self.cfg_id;
        let block_id = self.id;
        guard("block.getSuccessors", move || {
            with_scene_ref(&scene, |scene| {
                let cfg = scene.cfgs.get(cfg_id as usize).ok_or_else(|| not_found(format!("cfg not found: {cfg_id}")))?;
                let block = cfg.blocks.get(block_id as usize).ok_or_else(|| not_found(format!("block not found: {block_id}")))?;
                Ok(block.successor_blocks.iter().map(|block| block.get()).collect())
            })
        })
    }
}
