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

use super::ports::ContextSelection;
use crate::graph::pta::context::CallSiteRef;
use crate::graph::pta::context::ContextId;
use crate::graph::pta::context::ContextSelector;
use crate::graph::pta::context::{KCallSiteContextSelector, KFuncContextSelector, KObjContextSelector};

fn select_with(selector: &mut impl ContextSelector, caller_cid: ContextId, call_site_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId {
    let call_site = CallSiteRef {
        id: call_site_stmt,
        callee_func_id: Some(callee_func_id as i32),
    };
    selector.select_context(caller_cid, call_site, obj_pt, callee_func_id as i32)
}

impl ContextSelection for KCallSiteContextSelector {
    fn select_context(&mut self, caller_cid: ContextId, call_site_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId {
        select_with(self, caller_cid, call_site_stmt, callee_func_id, obj_pt)
    }

    fn empty_context(&mut self, func_id: u32) -> ContextId {
        ContextSelector::empty_context(self, func_id as i32)
    }
}

impl ContextSelection for KObjContextSelector {
    fn select_context(&mut self, caller_cid: ContextId, call_site_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId {
        select_with(self, caller_cid, call_site_stmt, callee_func_id, obj_pt)
    }

    fn empty_context(&mut self, func_id: u32) -> ContextId {
        ContextSelector::empty_context(self, func_id as i32)
    }
}

impl ContextSelection for KFuncContextSelector {
    fn select_context(&mut self, caller_cid: ContextId, call_site_stmt: u32, callee_func_id: u32, obj_pt: i32) -> ContextId {
        select_with(self, caller_cid, call_site_stmt, callee_func_id, obj_pt)
    }

    fn empty_context(&mut self, func_id: u32) -> ContextId {
        ContextSelector::empty_context(self, func_id as i32)
    }
}
