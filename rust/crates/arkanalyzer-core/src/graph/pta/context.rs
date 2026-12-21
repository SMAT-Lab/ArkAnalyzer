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

//! Contexts and context selection for the context-sensitive pointer analysis.
//!
//! Ported from `src/callgraph/pointerAnalysis/context/`. The TypeScript version
//! models each context kind as a subclass; here the kind is a field, which keeps
//! the same observable behavior (`toString` joins element ids with `-`, and the
//! k-limited factories prepend and truncate exactly like the original).
//!
//! `dump` is not ported: it only writes debug files and needs call-graph text.

use indexmap::IndexMap;
use std::fmt;

pub type ContextId = i32;
pub type ContextElemId = u32;

/// Context id used when a selector cannot compute a context.
pub const DUMMY_CID: ContextId = 0;
/// Shared context id for container element/field nodes.
pub const CONTAINER_ELEMENT_CID: ContextId = -2;
/// Sentinel object id meaning "no object".
pub const EMPTY_ID: i32 = -1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContextKind {
    CallSite,
    Object,
    Func,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    kind: ContextKind,
    elems: Vec<ContextElemId>,
}

impl Context {
    pub fn new(kind: ContextKind, elems: Vec<ContextElemId>) -> Self {
        Self { kind, elems }
    }

    pub fn new_empty(kind: ContextKind) -> Self {
        Self::new(kind, Vec::new())
    }

    pub fn new_k_limited(old: &Context, elem: ContextElemId, k: usize) -> Self {
        let mut elems = Vec::new();
        if k > 0 {
            elems.push(elem);
            if old.elems.len() < k {
                elems.extend_from_slice(&old.elems);
            } else {
                elems.extend_from_slice(&old.elems[..k - 1]);
            }
        }
        Self::new(old.kind, elems)
    }

    pub fn k_limited(ctx: &Context, k: usize) -> Self {
        if ctx.elems.len() <= k {
            return Self::new(ctx.kind, ctx.elems.clone());
        }
        Self::new(ctx.kind, ctx.elems[..k].to_vec())
    }

    pub fn kind(&self) -> ContextKind {
        self.kind
    }

    pub fn length(&self) -> usize {
        self.elems.len()
    }

    pub fn get(&self, index: usize) -> Option<ContextElemId> {
        self.elems.get(index).copied()
    }

    pub fn elems(&self) -> &[ContextElemId] {
        &self.elems
    }

    #[doc(alias = "isEmpty")]
    pub fn is_empty(&self) -> bool {
        self.elems.is_empty()
    }

    pub fn append(&self, call_site_id: u32, element_id: i32, k: usize, manager: &mut ContextItemManager) -> Context {
        let item_id = match self.kind {
            ContextKind::CallSite => manager.get_or_create_call_site_item(call_site_id, element_id),
            ContextKind::Object => manager.get_or_create_object_item(element_id),
            ContextKind::Func => manager.get_or_create_func_item(element_id),
        };
        Self::new_k_limited(self, item_id, k)
    }
}

impl fmt::Display for Context {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let elems: Vec<String> = self.elems.iter().map(|elem| elem.to_string()).collect();
        write!(formatter, "{}", elems.join("-"))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContextItem {
    CallSite { id: ContextElemId, call_site_id: u32, callee_func_id: i32 },
    Object { id: ContextElemId, node_id: i32 },
    Func { id: ContextElemId, func_id: i32 },
}

impl ContextItem {
    pub fn id(&self) -> ContextElemId {
        match self {
            ContextItem::CallSite { id, .. } | ContextItem::Object { id, .. } | ContextItem::Func { id, .. } => *id,
        }
    }

    pub fn signature(&self) -> String {
        match self {
            ContextItem::CallSite { call_site_id, callee_func_id, .. } => format!("CS:{call_site_id}-{callee_func_id}"),
            ContextItem::Object { node_id, .. } => format!("OBJ:{node_id}"),
            ContextItem::Func { func_id, .. } => format!("FUNC:{func_id}"),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ContextItemManager {
    item_to_id: IndexMap<String, ContextElemId>,
    id_to_item: IndexMap<ContextElemId, ContextItem>,
    next_item_id: ContextElemId,
}

impl ContextItemManager {
    pub fn new() -> Self {
        Self::default()
    }

    fn get_or_create(&mut self, signature: String, create: impl FnOnce(ContextElemId) -> ContextItem) -> ContextElemId {
        if let Some(id) = self.item_to_id.get(&signature) {
            return *id;
        }
        let id = self.next_item_id;
        self.next_item_id += 1;
        self.item_to_id.insert(signature, id);
        self.id_to_item.insert(id, create(id));
        id
    }

    #[doc(alias = "getOrCreateCallSiteItem")]
    pub fn get_or_create_call_site_item(&mut self, call_site_id: u32, callee_func_id: i32) -> ContextElemId {
        let signature = format!("CS:{call_site_id}-{callee_func_id}");
        self.get_or_create(signature, |id| ContextItem::CallSite { id, call_site_id, callee_func_id })
    }

    #[doc(alias = "getOrCreateObjectItem")]
    pub fn get_or_create_object_item(&mut self, node_id: i32) -> ContextElemId {
        let signature = format!("OBJ:{node_id}");
        self.get_or_create(signature, |id| ContextItem::Object { id, node_id })
    }

    #[doc(alias = "getOrCreateFuncItem")]
    pub fn get_or_create_func_item(&mut self, func_id: i32) -> ContextElemId {
        let signature = format!("FUNC:{func_id}");
        self.get_or_create(signature, |id| ContextItem::Func { id, func_id })
    }

    #[doc(alias = "getItem")]
    pub fn get_item(&self, id: ContextElemId) -> Option<&ContextItem> {
        self.id_to_item.get(&id)
    }

    pub fn signature(&self, id: ContextElemId) -> Option<String> {
        self.get_item(id).map(ContextItem::signature)
    }

    pub fn len(&self) -> usize {
        self.id_to_item.len()
    }

    #[doc(alias = "isEmpty")]
    pub fn is_empty(&self) -> bool {
        self.id_to_item.is_empty()
    }
}

#[derive(Clone, Debug, Default)]
pub struct ContextCache {
    context_list: Vec<Context>,
    context_to_id: IndexMap<String, ContextId>,
}

impl ContextCache {
    pub fn new() -> Self {
        Self::default()
    }

    #[doc(alias = "getOrNewContextID")]
    pub fn get_or_new_context_id(&mut self, context: &Context) -> ContextId {
        let key = context.to_string();
        if let Some(id) = self.context_to_id.get(&key) {
            return *id;
        }
        let id = self.context_list.len() as ContextId;
        self.context_list.push(context.clone());
        self.context_to_id.insert(key, id);
        id
    }

    pub fn update_context(&mut self, id: ContextId, new_context: &Context, old_context: &Context) -> bool {
        if id < 0 {
            return false;
        }
        let index = id as usize;
        if self.context_list.len() < index {
            return false;
        }
        if index == self.context_list.len() {
            self.context_list.push(new_context.clone());
        } else {
            self.context_list[index] = new_context.clone();
        }
        self.context_to_id.shift_remove(&old_context.to_string());
        self.context_to_id.insert(new_context.to_string(), id);
        true
    }

    #[doc(alias = "getContextID")]
    pub fn get_context_id(&self, context: &Context) -> Option<ContextId> {
        self.context_to_id.get(&context.to_string()).copied()
    }

    #[doc(alias = "getContext")]
    pub fn get_context(&self, id: ContextId) -> Option<&Context> {
        if id < 0 {
            return None;
        }
        self.context_list.get(id as usize)
    }

    #[doc(alias = "getContextList")]
    pub fn get_context_list(&self) -> &[Context] {
        &self.context_list
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallSiteRef {
    pub id: u32,
    pub callee_func_id: Option<i32>,
}

pub trait ContextSelector {
    fn select_context(&mut self, caller_context_id: ContextId, call_site: CallSiteRef, obj: i32, callee: i32) -> ContextId;
    fn empty_context(&mut self, id: i32) -> ContextId;
    fn get_context_id(&mut self, context: &Context) -> ContextId;
    fn cache(&self) -> &ContextCache;
    fn manager(&self) -> &ContextItemManager;
}

#[derive(Clone, Debug)]
pub struct KCallSiteContextSelector {
    k: usize,
    ctx_cache: ContextCache,
    ctx_manager: ContextItemManager,
}

impl KCallSiteContextSelector {
    pub fn new(k: usize) -> Self {
        Self {
            k,
            ctx_cache: ContextCache::new(),
            ctx_manager: ContextItemManager::new(),
        }
    }
}

impl ContextSelector for KCallSiteContextSelector {
    fn select_context(&mut self, caller_context_id: ContextId, call_site: CallSiteRef, _obj: i32, _callee: i32) -> ContextId {
        let Some(caller_context) = self.ctx_cache.get_context(caller_context_id).cloned() else {
            return DUMMY_CID;
        };
        let Some(callee_func_id) = call_site.callee_func_id else {
            return DUMMY_CID;
        };
        let callee_context = caller_context.append(call_site.id, callee_func_id, self.k, &mut self.ctx_manager);
        self.ctx_cache.get_or_new_context_id(&callee_context)
    }

    fn empty_context(&mut self, _id: i32) -> ContextId {
        let empty = Context::new_empty(ContextKind::CallSite);
        self.ctx_cache.get_or_new_context_id(&empty)
    }

    fn get_context_id(&mut self, context: &Context) -> ContextId {
        self.ctx_cache.get_or_new_context_id(context)
    }

    fn cache(&self) -> &ContextCache {
        &self.ctx_cache
    }

    fn manager(&self) -> &ContextItemManager {
        &self.ctx_manager
    }
}

#[derive(Clone, Debug)]
pub struct KObjContextSelector {
    k: usize,
    ctx_cache: ContextCache,
    ctx_manager: ContextItemManager,
}

impl KObjContextSelector {
    pub fn new(k: usize) -> Self {
        Self {
            k,
            ctx_cache: ContextCache::new(),
            ctx_manager: ContextItemManager::new(),
        }
    }
}

impl ContextSelector for KObjContextSelector {
    fn select_context(&mut self, caller_context_id: ContextId, _call_site: CallSiteRef, obj: i32, _callee: i32) -> ContextId {
        let Some(caller_context) = self.ctx_cache.get_context(caller_context_id).cloned() else {
            return DUMMY_CID;
        };
        if obj == EMPTY_ID {
            return caller_context_id;
        }
        let callee_context = caller_context.append(0, obj, self.k, &mut self.ctx_manager);
        self.ctx_cache.get_or_new_context_id(&callee_context)
    }

    fn empty_context(&mut self, _id: i32) -> ContextId {
        let empty = Context::new_empty(ContextKind::Object);
        self.ctx_cache.get_or_new_context_id(&empty)
    }

    fn get_context_id(&mut self, context: &Context) -> ContextId {
        self.ctx_cache.get_or_new_context_id(context)
    }

    fn cache(&self) -> &ContextCache {
        &self.ctx_cache
    }

    fn manager(&self) -> &ContextItemManager {
        &self.ctx_manager
    }
}

#[derive(Clone, Debug)]
pub struct KFuncContextSelector {
    k: usize,
    ctx_cache: ContextCache,
    ctx_manager: ContextItemManager,
}

impl KFuncContextSelector {
    pub fn new(k: usize) -> Self {
        Self {
            k,
            ctx_cache: ContextCache::new(),
            ctx_manager: ContextItemManager::new(),
        }
    }
}

impl ContextSelector for KFuncContextSelector {
    fn select_context(&mut self, caller_context_id: ContextId, _call_site: CallSiteRef, _obj: i32, func_id: i32) -> ContextId {
        let Some(caller_context) = self.ctx_cache.get_context(caller_context_id).cloned() else {
            return DUMMY_CID;
        };
        let callee_context = caller_context.append(0, func_id, self.k, &mut self.ctx_manager);
        self.ctx_cache.get_or_new_context_id(&callee_context)
    }

    fn empty_context(&mut self, func_id: i32) -> ContextId {
        let empty = Context::new_empty(ContextKind::Func);
        let callee_context = empty.append(0, func_id, self.k, &mut self.ctx_manager);
        self.ctx_cache.get_or_new_context_id(&callee_context)
    }

    fn get_context_id(&mut self, context: &Context) -> ContextId {
        self.ctx_cache.get_or_new_context_id(context)
    }

    fn cache(&self) -> &ContextCache {
        &self.ctx_cache
    }

    fn manager(&self) -> &ContextItemManager {
        &self.ctx_manager
    }
}

#[cfg(test)]
mod tests {
    use super::{CallSiteRef, Context, ContextCache, ContextItemManager, ContextKind, ContextSelector, DUMMY_CID, EMPTY_ID, KCallSiteContextSelector, KFuncContextSelector, KObjContextSelector};

    #[test]
    fn k_limited_factories_prepend_and_truncate() {
        let mut ctx = Context::new_empty(ContextKind::CallSite);
        assert_eq!(ctx.to_string(), "");
        ctx = Context::new_k_limited(&ctx, 10, 2);
        assert_eq!(ctx.to_string(), "10");
        ctx = Context::new_k_limited(&ctx, 11, 2);
        assert_eq!(ctx.to_string(), "11-10");
        ctx = Context::new_k_limited(&ctx, 12, 2);
        assert_eq!(ctx.to_string(), "12-11");
        assert_eq!(Context::k_limited(&ctx, 1).to_string(), "12");
        assert_eq!(Context::new_k_limited(&ctx, 9, 0).to_string(), "");
        assert_eq!(Context::new_k_limited(&ctx, 9, 1).to_string(), "9");
    }

    #[test]
    fn append_reuses_context_items() {
        let mut manager = ContextItemManager::new();
        let first = Context::new(ContextKind::CallSite, vec![]).append(100, 7, 2, &mut manager);
        let second = Context::new(ContextKind::CallSite, vec![]).append(100, 7, 2, &mut manager);
        assert_eq!(first, second);
        assert_eq!(first.to_string(), "0");
        assert_eq!(manager.len(), 1);
        assert_eq!(manager.signature(0).as_deref(), Some("CS:100-7"));
        let object = Context::new(ContextKind::Object, vec![]).append(0, 42, 2, &mut manager);
        assert_eq!(object.to_string(), "1");
        assert_eq!(manager.signature(1).as_deref(), Some("OBJ:42"));
        let func = Context::new(ContextKind::Func, vec![]).append(0, 7, 2, &mut manager);
        assert_eq!(func.to_string(), "2");
        assert_eq!(manager.signature(2).as_deref(), Some("FUNC:7"));
    }

    #[test]
    fn cache_dedupes_updates_and_looks_up() {
        let mut cache = ContextCache::new();
        let first = Context::new(ContextKind::CallSite, vec![1, 2]);
        assert_eq!(cache.get_or_new_context_id(&first), 0);
        assert_eq!(cache.get_or_new_context_id(&Context::new(ContextKind::CallSite, vec![1, 2])), 0);
        assert_eq!(cache.get_context_id(&first), Some(0));
        assert_eq!(cache.get_context(0).map(|ctx| ctx.to_string()), Some("1-2".to_string()));
        assert!(cache.update_context(0, &Context::new(ContextKind::CallSite, vec![3]), &first));
        assert_eq!(cache.get_context_id(&first), None);
        assert_eq!(cache.get_context_id(&Context::new(ContextKind::CallSite, vec![3])), Some(0));
        assert!(!cache.update_context(9, &first, &first));
        assert_eq!(cache.get_context(9).map(|ctx| ctx.to_string()), None);
    }

    #[test]
    fn call_site_selector_returns_dummy_on_missing_inputs() {
        let mut selector = KCallSiteContextSelector::new(2);
        let callee = CallSiteRef { id: 100, callee_func_id: Some(7) };
        let empty = selector.empty_context(7);
        assert_eq!(empty, 0);
        assert_eq!(selector.select_context(empty, callee, EMPTY_ID, 0), 1);
        assert_eq!(selector.select_context(1, callee, EMPTY_ID, 0), 2);
        // Context elements are context-item ids, so the same call site appends item 0 twice.
        assert_eq!(selector.cache().get_context(2).map(|ctx| ctx.to_string()), Some("0-0".to_string()));
        assert_eq!(selector.select_context(999, callee, EMPTY_ID, 0), DUMMY_CID);
        let no_callee = CallSiteRef { id: 101, callee_func_id: None };
        assert_eq!(selector.select_context(empty, no_callee, EMPTY_ID, 0), DUMMY_CID);
    }

    #[test]
    fn object_selector_short_circuits_the_empty_object() {
        let mut selector = KObjContextSelector::new(2);
        let empty = selector.empty_context(0);
        let call_site = CallSiteRef { id: 0, callee_func_id: None };
        assert_eq!(selector.select_context(empty, call_site, EMPTY_ID, 0), empty);
        let with_object = selector.select_context(empty, call_site, 42, 0);
        assert_eq!(selector.cache().get_context(with_object).map(|ctx| ctx.to_string()), Some("0".to_string()));
    }

    #[test]
    fn func_selector_appends_the_function_id() {
        let mut selector = KFuncContextSelector::new(2);
        let empty = selector.empty_context(7);
        assert_eq!(selector.cache().get_context(empty).map(|ctx| ctx.to_string()), Some("0".to_string()));
        let call_site = CallSiteRef { id: 0, callee_func_id: None };
        let next = selector.select_context(empty, call_site, EMPTY_ID, 8);
        assert_eq!(selector.cache().get_context(next).map(|ctx| ctx.to_string()), Some("1-0".to_string()));
        assert_eq!(selector.select_context(999, call_site, EMPTY_ID, 8), DUMMY_CID);
    }
}
