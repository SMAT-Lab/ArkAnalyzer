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

//! Typed identifiers for scene-owned storage.
//!
//! The newtypes are deliberately thin (no `Deref` to the raw id) so that a
//! function taking a `TypeId` cannot be called with a statement id by mistake.

use std::marker::PhantomData;
use std::num::NonZeroU32;

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct RawId(NonZeroU32);

impl RawId {
    const fn new(index: u32) -> Option<Self> {
        let Some(raw) = index.checked_add(1) else {
            return None;
        };
        let Some(raw) = NonZeroU32::new(raw) else {
            return None;
        };
        Some(Self(raw))
    }

    const fn get(self) -> u32 {
        self.0.get() - 1
    }
}

#[repr(transparent)]
pub struct Id<T> {
    raw: RawId,
    _kind: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    pub const fn new(index: u32) -> Option<Self> {
        let Some(raw) = RawId::new(index) else {
            return None;
        };
        Some(Self { raw, _kind: PhantomData })
    }

    pub const fn get(self) -> u32 {
        self.raw.get()
    }
}

impl<T> From<u32> for Id<T> {
    fn from(index: u32) -> Self {
        Self::new(index).expect("invalid id")
    }
}

impl<T> From<Id<T>> for u32 {
    fn from(id: Id<T>) -> Self {
        id.get()
    }
}

impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Id<T> {}

impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<T> Eq for Id<T> {}

impl<T> PartialOrd for Id<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for Id<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.raw.cmp(&other.raw)
    }
}

impl<T> std::hash::Hash for Id<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.raw.hash(state);
    }
}

impl<T> std::fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Id").field(&self.get()).finish()
    }
}

pub enum ValueTag {}
pub enum StmtTag {}
pub enum BlockTag {}
pub enum CfgTag {}
pub enum FileTag {}
pub enum ClassTag {}
pub enum FieldTag {}
pub enum NamespaceTag {}
pub enum MethodTag {}
pub enum FieldGenericTag {}
pub enum TempFieldSigTag {}

pub type ValueId = Id<ValueTag>;
pub type StmtId = Id<StmtTag>;
pub type BlockId = Id<BlockTag>;
pub type CfgId = Id<CfgTag>;
pub type FileId = Id<FileTag>;
pub type ClassId = Id<ClassTag>;
pub type FieldId = Id<FieldTag>;
pub type NamespaceId = Id<NamespaceTag>;
pub type MethodId = Id<MethodTag>;
pub type FieldGenericId = Id<FieldGenericTag>;
pub type TempFieldSigId = Id<TempFieldSigTag>;

/// Allocates a process-unique identity for a CFG.
///
/// `CfgId` is the ownership handle stored on `BasicBlock::cfg`. It is deliberately
/// independent of the storage slot (`Scene::cfgs` index): a `Cfg` is built before it
/// is pushed into a scene and nested classes may be wired more than once.
pub fn fresh_cfg_id() -> CfgId {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let index = NEXT.fetch_add(1, Ordering::Relaxed);
    CfgId::new(index).expect("cfg id space exhausted")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeKind {
    Unclear,
    Formal,
    Temp,
}

#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TypeId(RawId);

impl TypeId {
    pub const fn new(raw: u32) -> Option<Self> {
        if raw >= crate::base::names::synthetic::TEMP_TYPE_BASE * 2 {
            return None;
        }
        let Some(raw) = RawId::new(raw) else {
            return None;
        };
        Some(Self(raw))
    }

    pub const fn get(self) -> u32 {
        self.0.get()
    }

    pub const fn kind(self) -> TypeKind {
        let raw = self.get();
        if raw == 0 {
            TypeKind::Unclear
        } else if raw < crate::base::names::synthetic::TEMP_TYPE_BASE {
            TypeKind::Formal
        } else {
            TypeKind::Temp
        }
    }

    pub const fn is_formal(self) -> bool {
        matches!(self.kind(), TypeKind::Formal)
    }

    pub const fn is_temp(self) -> bool {
        matches!(self.kind(), TypeKind::Temp)
    }

    pub const fn is_unclear(self) -> bool {
        matches!(self.kind(), TypeKind::Unclear | TypeKind::Temp)
    }
}

impl From<u32> for TypeId {
    fn from(raw: u32) -> Self {
        Self::new(raw).expect("invalid type id")
    }
}

impl From<TypeId> for u32 {
    fn from(id: TypeId) -> Self {
        id.get()
    }
}

pub trait IntoTypeId {
    fn into_type_id(self) -> Option<TypeId>;
}

impl IntoTypeId for TypeId {
    fn into_type_id(self) -> Option<TypeId> {
        Some(self)
    }
}

impl IntoTypeId for &TypeId {
    fn into_type_id(self) -> Option<TypeId> {
        Some(*self)
    }
}

impl IntoTypeId for u32 {
    fn into_type_id(self) -> Option<TypeId> {
        TypeId::new(self)
    }
}

impl Default for TypeId {
    fn default() -> Self {
        Self::new(0).expect("zero is a valid type id")
    }
}

impl std::fmt::Debug for TypeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("TypeId").field(&self.get()).finish()
    }
}
