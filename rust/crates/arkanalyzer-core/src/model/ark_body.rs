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

use crate::base::ir::{IrArena, SharedStr, StringIntern, ValueData};
use crate::base::trap::Trap;
use crate::registry::Registry;
use indexmap::IndexMap;

#[derive(Clone, Debug, Default)]
pub struct ArkBody {
    /// Entries reference the owning arena's interned local name ids.
    pub locals: LocalMap,
    pub used_globals: Option<Box<IndexMap<SharedStr, u32>>>,
    pub cfg: Option<u32>,
    pub alias_type_map: Option<Box<IndexMap<String, (u32, u32)>>>,
    pub traps: Option<Box<Vec<Trap>>>,
}

#[derive(Clone, Debug, Default)]
pub struct LocalMap {
    /// `(name id in IrArena.strings, local value id)` pairs.
    entries: Vec<(u32, u32)>,
}

impl LocalMap {
    pub fn new() -> Self {
        Self { entries: Vec::new() }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            entries: Vec::with_capacity(capacity),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[doc(alias = "isEmpty")]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.entries.capacity()
    }

    pub fn shrink_to_fit(&mut self) {
        self.entries.shrink_to_fit();
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn values(&self) -> impl Iterator<Item = &u32> + '_ {
        self.entries.iter().map(|(_, value)| value)
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut u32> + '_ {
        self.entries.iter_mut().map(|(_, value)| value)
    }

    pub fn get(&self, strings: &StringIntern, name: &str) -> Option<&u32> {
        let name_id = strings.find(name)?;
        self.get_by_name_id(name_id)
    }

    #[doc(alias = "getMut")]
    pub fn get_mut(&mut self, strings: &StringIntern, name: &str) -> Option<&mut u32> {
        let name_id = strings.find(name)?;
        self.entries.iter_mut().find(|(key, _)| *key == name_id).map(|(_, value)| value)
    }

    pub fn contains_key(&self, strings: &StringIntern, name: &str) -> bool {
        strings.find(name).is_some_and(|name_id| self.entries.iter().any(|(key, _)| *key == name_id))
    }

    #[doc(alias = "getByNameID")]
    pub fn get_by_name_id(&self, name_id: u32) -> Option<&u32> {
        self.entries.iter().find(|(key, _)| *key == name_id).map(|(_, value)| value)
    }

    pub fn insert(&mut self, name_id: u32, value: u32) -> Option<u32> {
        if let Some((_, existing)) = self.entries.iter_mut().find(|(key, _)| *key == name_id) {
            return Some(std::mem::replace(existing, value));
        }
        self.entries.push((name_id, value));
        None
    }

    pub fn insert_name(&mut self, strings: &mut StringIntern, name: &str, value: u32) -> Option<u32> {
        let name_id = strings.intern(name);
        self.insert(name_id, value)
    }

    pub fn shift_remove(&mut self, strings: &StringIntern, name: &str) -> Option<u32> {
        let name_id = strings.find(name)?;
        let index = self.entries.iter().position(|(key, _)| *key == name_id)?;
        Some(self.entries.remove(index).1)
    }

    pub fn iter<'a>(&'a self, strings: &'a StringIntern) -> impl Iterator<Item = (&'a str, &'a u32)> + 'a {
        self.entries.iter().map(move |(name_id, value)| (strings.get(*name_id), value))
    }

    pub fn iter_mut<'a>(&'a mut self, strings: &'a StringIntern) -> impl Iterator<Item = (&'a str, &'a mut u32)> + 'a {
        self.entries.iter_mut().map(move |(name_id, value)| (strings.get(*name_id), value))
    }

    pub fn keys<'a>(&'a self, strings: &'a StringIntern) -> impl Iterator<Item = &'a str> + 'a {
        self.entries.iter().map(move |(name_id, _)| strings.get(*name_id))
    }

    pub(crate) fn allocated_bytes(&self) -> u64 {
        self.entries.capacity() as u64 * std::mem::size_of::<(u32, u32)>() as u64
    }
}

/// Rebuild a builder-owned name map so each entry references an interned local name.
pub fn share_local_names(arena: &mut IrArena, locals: IndexMap<String, u32>) -> LocalMap {
    let mut map = LocalMap::with_capacity(locals.len());
    for (name, id) in locals {
        let name_id = match arena.value(id.into()) {
            ValueData::Local(local) => Some(local.name_id),
            _ => None,
        };
        let name_id = match name_id {
            Some(name_id) if arena.strings.get(name_id) == name => name_id,
            _ => arena.strings.intern(&name),
        };
        map.insert(name_id, id);
    }
    map
}

/// Rebuild a builder-owned global map so each key is the interned local name.
pub fn share_global_names(arena: &mut IrArena, globals: &IndexMap<String, u32>) -> IndexMap<SharedStr, u32> {
    let mut shared = IndexMap::with_capacity(globals.len());
    for (name, value) in globals {
        shared.insert(arena.intern_shared(name), *value);
    }
    shared
}

impl ArkBody {
    pub fn new(locals: LocalMap, cfg: u32) -> Self {
        Self {
            locals,
            cfg: Some(cfg),
            ..Self::default()
        }
    }

    /// `locals` still owns its own `String` keys; they are interned into the arena.
    pub fn from_owned_names(arena: &mut IrArena, locals: IndexMap<String, u32>, cfg: u32) -> Self {
        Self::new(share_local_names(arena, locals), cfg)
    }

    pub fn apply_globals(&mut self, arena: &mut IrArena, globals: &IndexMap<String, u32>) {
        if globals.is_empty() {
            return;
        }
        for name in globals.keys() {
            self.locals.shift_remove(&arena.strings, name.as_str());
        }
        self.used_globals = Some(Box::new(share_global_names(arena, globals)));
    }

    #[doc(alias = "getLocals")]
    pub fn get_locals(&self) -> &LocalMap {
        &self.locals
    }
    pub fn add_local(&mut self, strings: &mut StringIntern, name: &str, local: u32) {
        self.locals.insert_name(strings, name, local);
    }
    #[doc(alias = "getCfg")]
    pub fn get_cfg(&self) -> Option<u32> {
        self.cfg
    }
    #[doc(alias = "setCfg")]
    pub fn set_cfg(&mut self, cfg: u32) {
        self.cfg = Some(cfg);
    }
    #[doc(alias = "getTraps")]
    pub fn get_traps(&self) -> Option<&[Trap]> {
        self.traps.as_deref().map(Vec::as_slice)
    }
    #[doc(alias = "setTraps")]
    pub fn set_traps(&mut self, traps: Vec<Trap>) {
        self.traps = if traps.is_empty() { None } else { Some(Box::new(traps)) };
    }
    #[doc(alias = "setAliasType")]
    pub fn set_alias_type(&mut self, name: &str, alias_type_id: u32, stmt: u32) {
        self.alias_type_map.get_or_insert_with(|| Box::new(IndexMap::new())).insert(name.to_string(), (alias_type_id, stmt));
    }

    pub fn clear_all_references(&mut self) {
        self.locals.clear();
        self.used_globals = None;
        self.cfg = None;
        self.alias_type_map = None;
        self.traps = None;
    }

    #[doc(alias = "getAliasTypeByName")]
    pub fn get_alias_type_by_name(&self, reg: &Registry, name: &str) -> Option<crate::base::r#type::TypeData> {
        let (alias_type_id, _) = self.alias_type_map.as_ref()?.get(name)?;
        reg.type_canonicalizer.get(*alias_type_id)
    }

    #[doc(alias = "getAliasTypeMapIDs")]
    pub fn get_alias_type_map_ids(&self) -> Option<&IndexMap<String, (u32, u32)>> {
        self.alias_type_map.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::ir::ValueId;

    fn name_id_of(arena: &IrArena, value_id: u32) -> u32 {
        match arena.value(ValueId::from(value_id)) {
            ValueData::Local(local) => local.name_id,
            _ => panic!("expected a local value: {value_id}"),
        }
    }

    #[test]
    fn applied_globals_keep_order_and_share_interned_name_storage() {
        let mut arena = IrArena::new();
        let global = arena.add_named_local("counter", 0);
        let local = arena.add_named_local("value", 0);
        let mut locals = IndexMap::new();
        locals.insert("value".to_string(), local.get());
        locals.insert("counter".to_string(), global.get());
        let mut globals = IndexMap::new();
        globals.insert("counter".to_string(), global.get());
        let mut body = ArkBody::from_owned_names(&mut arena, locals, 0);
        let interned_bytes = arena.strings.byte_len();
        body.apply_globals(&mut arena, &globals);
        assert_eq!(arena.strings.byte_len(), interned_bytes);
        assert!(!body.locals.contains_key(&arena.strings, "counter"));
        assert_eq!(body.locals.keys(&arena.strings).collect::<Vec<_>>(), vec!["value"]);
        assert_eq!(body.locals.get(&arena.strings, "value"), Some(&local.get()));
        let used = body.used_globals.as_deref().expect("used globals");
        assert_eq!(used.get("counter").copied(), Some(global.get()));
        assert_eq!(used.keys().map(|name| name.as_str()).collect::<Vec<_>>(), vec!["counter"]);
        let name_id = match arena.value(ValueId::from(global.get())) {
            ValueData::Local(local) => local.name_id,
            _ => panic!("global must stay a local"),
        };
        assert_eq!(used.keys().next().unwrap().as_str().as_ptr(), arena.strings.get_shared(name_id).as_str().as_ptr());
    }

    #[test]
    fn local_map_round_trips_name_ids_and_preserves_insertion_order() {
        let mut arena = IrArena::new();
        let first = arena.add_named_local("first", 0);
        let second = arena.add_named_local("second", 0);
        let first_name = name_id_of(&arena, first.get());
        let second_name = name_id_of(&arena, second.get());
        let mut map = LocalMap::with_capacity(3);
        assert_eq!(map.insert(first_name, first.get()), None);
        assert_eq!(map.insert(second_name, second.get()), None);
        assert_eq!(map.get(&arena.strings, "first"), Some(&first.get()));
        assert_eq!(map.get(&arena.strings, "second"), Some(&second.get()));
        assert_eq!(map.get(&arena.strings, "missing"), None);
        assert!(map.contains_key(&arena.strings, "first"));
        assert!(!map.contains_key(&arena.strings, "missing"));
        assert_eq!(map.keys(&arena.strings).collect::<Vec<_>>(), vec!["first", "second"]);
        assert_eq!(
            map.iter(&arena.strings).map(|(name, value)| (name, *value)).collect::<Vec<_>>(),
            vec![("first", first.get()), ("second", second.get())]
        );

        assert_eq!(map.insert(first_name, second.get()), Some(first.get()));
        assert_eq!(map.get(&arena.strings, "first"), Some(&second.get()));
        assert_eq!(map.keys(&arena.strings).collect::<Vec<_>>(), vec!["first", "second"]);
        *map.get_mut(&arena.strings, "first").expect("first") = first.get();

        let third = arena.add_named_local("third", 0);
        let third_name = name_id_of(&arena, third.get());
        assert_eq!(map.insert_name(&mut arena.strings, "third", third.get()), None);
        assert_eq!(arena.strings.find("third"), Some(third_name));
        assert_eq!(map.len(), 3);
        assert_eq!(map.values().copied().collect::<Vec<_>>(), vec![first.get(), second.get(), third.get()]);
        for (name, value) in map.iter_mut(&arena.strings) {
            if name == "third" {
                *value = second.get();
            }
        }
        assert_eq!(map.get(&arena.strings, "third"), Some(&second.get()));

        assert_eq!(map.shift_remove(&arena.strings, "second"), Some(second.get()));
        assert_eq!(map.keys(&arena.strings).collect::<Vec<_>>(), vec!["first", "third"]);
        assert_eq!(map.shift_remove(&arena.strings, "second"), None);
        assert_eq!(map.shift_remove(&arena.strings, "never interned"), None);

        let clone = map.clone();
        assert_eq!(
            clone.iter(&arena.strings).map(|(name, value)| (name.to_string(), *value)).collect::<Vec<_>>(),
            vec![("first".to_string(), first.get()), ("third".to_string(), second.get())]
        );
        assert_eq!(map.allocated_bytes(), map.capacity() as u64 * std::mem::size_of::<(u32, u32)>() as u64);
        assert_eq!(std::mem::size_of::<(u32, u32)>(), 8);

        map.clear();
        assert!(map.is_empty());
        map.shrink_to_fit();
        assert_eq!(map.capacity(), 0);
    }

    #[test]
    fn arena_name_lookup_matches_index_map_semantics() {
        let mut arena = IrArena::new();
        let alpha = arena.add_named_local("alpha", 0);
        let beta = arena.add_named_local("beta", 0);
        let mut locals = IndexMap::new();
        locals.insert("alpha".to_string(), alpha.get());
        locals.insert("beta".to_string(), beta.get());
        locals.insert("alias".to_string(), beta.get());
        let body = ArkBody::from_owned_names(&mut arena, locals.clone(), 0);
        let strings = &arena.strings;
        for (name, value) in &locals {
            assert_eq!(body.locals.get(strings, name), Some(value));
            assert!(body.locals.contains_key(strings, name));
        }
        assert_eq!(body.locals.get(strings, "missing"), None);
        assert_eq!(body.locals.get(strings, "alias").copied(), Some(beta.get()));
        assert_eq!(body.locals.get(strings, "beta").copied(), Some(beta.get()));
        assert_eq!(body.locals.keys(strings).collect::<Vec<_>>(), locals.keys().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(
            body.locals.iter(strings).map(|(name, value)| (name.to_string(), *value)).collect::<Vec<_>>(),
            locals.iter().map(|(name, value)| (name.clone(), *value)).collect::<Vec<_>>()
        );
        assert!(strings.find("alias").is_some());
        arena.strings.intern("late");
        assert_eq!(body.locals.get(&arena.strings, "late"), None);
    }
}
