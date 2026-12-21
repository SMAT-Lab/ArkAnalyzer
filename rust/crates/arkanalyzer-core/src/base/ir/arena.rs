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

use super::model::AliasTypeDefineData;
use super::model::InvokeArgsSpan;
use super::model::InvokeExprData;
use super::model::LocalData;
use super::model::Stmt;
use super::model::StmtCommon;
use super::model::StmtKind;
use super::model::ValueData;
use super::position_index::InvokePositionIndex;
use super::shared::SharedStr;
use super::shared::StringIntern;
use crate::base::constant::Constant;
use crate::base::ids::BlockId;
use crate::base::ids::StmtId;
use crate::base::ids::ValueId;
use crate::base::position::FullPosition;
use crate::base::position::LineCol;
use std::collections::HashMap;

/// One in-place inference rewrite of a value's operand shape. Statements holding the
/// value keep their packed position record; `ir_utils::reconcile_operand_positions` later
/// splices those records the way mainline `IRUtils.adjustOperandOriginalPositions` splices
/// them after `Stmt.replaceUse`/`replaceDef`.
#[derive(Clone, Copy)]
pub struct OperandShapeChange {
    pub value: ValueId,
    pub old_uses: u32,
    pub new_uses: u32,
    pub old_tag: u8,
    pub new_tag: u8,
}

pub struct IrArena {
    pub values: Vec<ValueData>,
    pub stmts: Vec<Stmt>,
    /// Argument values of invoke expressions. `InvokeExprData::args` spans into this pool.
    pub invoke_args: Vec<ValueId>,
    /// Local/GlobalRef "used statements" live out of line so the value enum stays small;
    /// nothing populates them today (NAPI getUsedStmts returns an empty list).
    pub used_stmts: std::collections::HashMap<ValueId, Box<Vec<StmtId>>>,
    /// SSA-renamed locals point back at the definition they replaced; empty unless SSA runs.
    pub local_original_values: HashMap<ValueId, ValueId>,
    pub strings: StringIntern,
    /// Invoke-expression source spans collected during lowering, in insertion order.
    /// `finalize_operand_positions` folds them into `invoke_position_index`.
    pub pending_invoke_positions: Vec<(ValueId, FullPosition)>,
    /// Compact invoke-span lookup: a bitset over value ids plus one `FullPosition` per set
    /// bit. `None` until `finalize_operand_positions` runs.
    pub invoke_position_index: Option<InvokePositionIndex>,
    /// Arena-wide compressed operand position records; see `base::ir::operand_positions`.
    /// Slot 0 is reserved so a zero offset can mean "no positions".
    pub operand_positions: Vec<u8>,
    /// Per-statement `(byte offset << 6) | logical word count`; 0 means the statement carries
    /// no operand positions. `u32::MAX` marks entries whose offset lives in `stmt_operand_spill`;
    /// a count of 63 marks counts that live in `operand_positions_count_overflow`.
    pub stmt_operand_entries: Vec<u32>,
    /// Word counts that do not fit in the 6-bit entry field.
    pub operand_positions_count_overflow: HashMap<StmtId, u32>,
    /// Offset/count pairs for statements whose byte offset does not fit in the 26-bit entry field.
    pub stmt_operand_spill: HashMap<StmtId, (u32, u32)>,
    /// Value-shape rewrites recorded by inference; drained by `reconcile_operand_positions`.
    pub operand_shape_rewrites: Vec<OperandShapeChange>,
    /// Payloads of `StmtKind::AliasTypeDefine` statements, indexed by the variant's id.
    pub alias_type_defines: Vec<AliasTypeDefineData>,
}

impl Default for IrArena {
    fn default() -> Self {
        Self {
            values: Vec::new(),
            stmts: Vec::new(),
            invoke_args: Vec::new(),
            used_stmts: std::collections::HashMap::new(),
            local_original_values: HashMap::new(),
            strings: StringIntern::default(),
            pending_invoke_positions: Vec::new(),
            invoke_position_index: None,
            // Slot 0 is reserved so offset 0 can mean "no operand positions".
            operand_positions: vec![0u8],
            stmt_operand_entries: Vec::new(),
            operand_positions_count_overflow: HashMap::new(),
            stmt_operand_spill: HashMap::new(),
            operand_shape_rewrites: Vec::new(),
            alias_type_defines: Vec::new(),
        }
    }
}

impl IrArena {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn invoke_args(&self, span: InvokeArgsSpan) -> &[ValueId] {
        &self.invoke_args[span.range()]
    }

    pub fn invoke_args_mut(&mut self, span: InvokeArgsSpan) -> &mut [ValueId] {
        &mut self.invoke_args[span.range()]
    }

    pub fn invoke_args_of(&self, invoke: &InvokeExprData) -> &[ValueId] {
        self.invoke_args(invoke.args)
    }

    pub fn intern_invoke_args(&mut self, args: &[ValueId]) -> InvokeArgsSpan {
        let start = self.invoke_args.len() as u32;
        self.invoke_args.extend_from_slice(args);
        InvokeArgsSpan { start, len: args.len() as u32 }
    }

    fn append_operand_positions_record(&mut self, words: &[LineCol]) -> usize {
        let offset = self.operand_positions.len();
        super::operand_positions::encode_words(words, &mut self.operand_positions);
        offset
    }

    fn set_stmt_operand_entry(&mut self, stmt: StmtId, offset: usize, word_count: usize) {
        let entry = super::operand_positions::pack_stmt_operand_entry(stmt, offset, word_count, &mut self.operand_positions_count_overflow, &mut self.stmt_operand_spill);
        self.stmt_operand_entries[stmt.get() as usize] = entry;
    }

    fn stmt_operand_entry(&self, stmt: StmtId) -> (usize, usize) {
        super::operand_positions::unpack_stmt_operand_entry(stmt, self.stmt_operand_entries[stmt.get() as usize], &self.operand_positions_count_overflow, &self.stmt_operand_spill)
    }

    /// Lowering entry point: append a packed record to the arena-wide operand positions pool.
    #[doc(alias = "setStmtOperandOriginalPositions")]
    pub fn set_stmt_operand_original_positions(&mut self, stmt: StmtId, positions: &[FullPosition]) {
        let offset = self.operand_positions.len();
        super::operand_positions::encode_pairs_iter(positions.iter().map(|position| (position.get_first_packed(), position.get_last_packed())), &mut self.operand_positions);
        let word_count = positions.len() * 2;
        self.set_stmt_operand_entry(stmt, offset, word_count);
    }

    #[doc(alias = "setStmtOperandOriginalPositionsOptional")]
    pub fn set_stmt_operand_original_positions_optional(&mut self, stmt: StmtId, positions: &[Option<FullPosition>]) {
        let offset = self.operand_positions.len();
        super::operand_positions::encode_pairs_iter(
            positions.iter().map(|position| match position {
                Some(position) => (position.get_first_packed(), position.get_last_packed()),
                None => (FullPosition::DEFAULT_PACKED[0], FullPosition::DEFAULT_PACKED[1]),
            }),
            &mut self.operand_positions,
        );
        let word_count = positions.len() * 2;
        self.set_stmt_operand_entry(stmt, offset, word_count);
    }

    #[doc(alias = "setStmtOperandOriginalPositionsPacked")]
    pub fn set_stmt_operand_original_positions_packed(&mut self, stmt: StmtId, packed: Vec<LineCol>) {
        let offset = self.append_operand_positions_record(&packed);
        self.set_stmt_operand_entry(stmt, offset, packed.len());
    }

    pub fn clear_operand_original_positions(&mut self, stmt: StmtId) {
        self.set_stmt_operand_entry(stmt, 0, 0);
    }

    /// Byte offset of the statement's compressed record in `operand_positions`; 0 when absent.
    pub fn operand_positions_offset(&self, stmt: StmtId) -> usize {
        self.stmt_operand_entry(stmt).0
    }

    fn operand_positions_words(&self, stmt: StmtId) -> Option<Vec<LineCol>> {
        let (offset, word_count) = self.stmt_operand_entry(stmt);
        if offset == 0 {
            return None;
        }
        let mut words = Vec::new();
        super::operand_positions::decode_words(&self.operand_positions, offset, word_count, &mut words)?;
        Some(words)
    }

    #[doc(alias = "getOperandOriginalPositions")]
    pub fn get_operand_original_positions(&self, stmt: StmtId) -> Option<Vec<FullPosition>> {
        let words = self.operand_positions_words(stmt)?;
        Some(words.chunks_exact(2).map(|pair| FullPosition::from_packed(pair[0], pair[1])).collect())
    }

    #[doc(alias = "getOperandOriginalPosition")]
    pub fn get_operand_original_position(&self, stmt: StmtId, index: usize) -> Option<FullPosition> {
        let packed = self.get_operand_original_position_packed(stmt, index)?;
        Some(FullPosition::from_packed(packed[0], packed[1]))
    }

    #[doc(alias = "getOperandOriginalPositionPacked")]
    pub fn get_operand_original_position_packed(&self, stmt: StmtId, index: usize) -> Option<[LineCol; 2]> {
        let words = self.operand_positions_words(stmt)?;
        let packed = words.get(index * 2..index * 2 + 2)?;
        Some([packed[0], packed[1]])
    }

    pub fn copy_operand_positions_packed(&self, stmt: StmtId) -> Option<Vec<LineCol>> {
        self.operand_positions_words(stmt)
    }

    #[doc(alias = "getOperandPositionsPackedWordCount")]
    pub fn get_operand_positions_packed_word_count(&self, stmt: StmtId) -> i32 {
        let (offset, word_count) = self.stmt_operand_entry(stmt);
        if offset == 0 {
            return -1;
        }
        word_count as i32
    }

    /// Mainline `Stmt.trySpliceOperandPositionsPackedInPool`: a shrink is written in place
    /// inside the statement's own record so sibling records stay untouched.
    pub fn try_splice_operand_positions_packed_in_pool(&mut self, stmt: StmtId, start: usize, delete_word_count: usize, insert_word_count: usize) -> bool {
        let (offset, word_count) = self.stmt_operand_entry(stmt);
        if offset == 0 {
            return false;
        }
        if insert_word_count > delete_word_count {
            return false;
        }
        if delete_word_count == 0 && insert_word_count == 0 {
            return true;
        }
        let Some(end) = start.checked_add(delete_word_count) else {
            return false;
        };
        if end > word_count {
            return false;
        }
        let mut words = Vec::new();
        let Some(record_end) = super::operand_positions::decode_words(&self.operand_positions, offset, word_count, &mut words) else {
            return false;
        };
        let record_bytes = record_end - offset;
        words.splice(start..end, std::iter::repeat_n(0 as LineCol, insert_word_count));
        let mut encoded = Vec::new();
        super::operand_positions::encode_words(&words, &mut encoded);
        if encoded.len() > record_bytes {
            return false;
        }
        self.operand_positions[offset..offset + encoded.len()].copy_from_slice(&encoded);
        let new_word_count = word_count - delete_word_count + insert_word_count;
        self.set_stmt_operand_entry(stmt, offset, new_word_count);
        true
    }

    pub fn add_value(&mut self, v: ValueData) -> ValueId {
        let index = u32::try_from(self.values.len()).expect("value arena exceeds u32");
        let id = ValueId::new(index).expect("value arena is full");
        self.values.push(v);
        id
    }

    pub fn intern_shared(&mut self, text: &str) -> SharedStr {
        let id = self.strings.intern(text);
        self.strings.get_shared(id)
    }

    pub fn add_named_local(&mut self, name: &str, type_id: u32) -> ValueId {
        let name_id = self.strings.intern(name);
        self.add_value(ValueData::Local(LocalData::new(name_id, type_id)))
    }

    pub fn local_original_value(&self, local: ValueId) -> Option<ValueId> {
        self.local_original_values.get(&local).copied()
    }

    #[doc(alias = "setLocalOriginalValue")]
    pub fn set_local_original_value(&mut self, local: ValueId, original: Option<ValueId>) {
        match original {
            Some(original) => {
                self.local_original_values.insert(local, original);
            }
            None => {
                self.local_original_values.remove(&local);
            }
        }
    }

    pub fn add_constant(&mut self, text: &str, type_id: u32) -> ValueId {
        let constant = Constant::new(&mut self.strings, text, type_id);
        self.add_value(ValueData::Constant(constant))
    }

    pub fn add_bool_constant(&mut self, value: bool, type_id: u32) -> ValueId {
        let constant = Constant::boolean(&mut self.strings, value, type_id);
        self.add_value(ValueData::Constant(constant))
    }

    pub fn add_stmt(&mut self, kind: StmtKind) -> StmtId {
        let index = u32::try_from(self.stmts.len()).expect("statement arena exceeds u32");
        let id = StmtId::new(index).expect("statement arena is full");
        self.stmts.push(Stmt { common: StmtCommon::default(), kind });
        self.stmt_operand_entries.push(0);
        id
    }

    pub fn add_dummy_stmt(&mut self, marker: &str) -> StmtId {
        let marker = self.strings.intern(marker);
        self.add_stmt(StmtKind::Dummy { marker })
    }

    pub fn add_alias_type_define_stmt(&mut self, data: AliasTypeDefineData) -> StmtId {
        let index = u32::try_from(self.alias_type_defines.len()).expect("alias type define count exceeds u32");
        self.alias_type_defines.push(data);
        self.add_stmt(StmtKind::AliasTypeDefine(index))
    }

    pub fn stmt_dummy_marker(&self, id: StmtId) -> Option<&str> {
        match &self.stmt(id).kind {
            StmtKind::Dummy { marker } => Some(self.strings.get(*marker)),
            _ => None,
        }
    }

    pub fn alias_type_define(&self, id: StmtId) -> Option<&AliasTypeDefineData> {
        let index = match &self.stmt(id).kind {
            StmtKind::AliasTypeDefine(index) => *index,
            _ => return None,
        };
        self.alias_type_defines.get(index as usize)
    }

    pub fn alias_type_define_mut(&mut self, id: StmtId) -> Option<&mut AliasTypeDefineData> {
        let index = match &self.stmt(id).kind {
            StmtKind::AliasTypeDefine(index) => *index,
            _ => return None,
        };
        self.alias_type_defines.get_mut(index as usize)
    }

    pub fn clone_stmt(&mut self, id: StmtId) -> StmtId {
        let index = u32::try_from(self.stmts.len()).expect("statement arena exceeds u32");
        let new_id = StmtId::new(index).expect("statement arena is full");
        let mut cloned = self.stmts[id.get() as usize].clone();
        // A clone is a fresh statement; it joins a block when the owning CFG adds it.
        cloned.common.set_block(None);
        if let StmtKind::AliasTypeDefine(index) = &cloned.kind {
            let data = self.alias_type_defines[*index as usize].clone();
            let index = u32::try_from(self.alias_type_defines.len()).expect("alias type define count exceeds u32");
            self.alias_type_defines.push(data);
            cloned.kind = StmtKind::AliasTypeDefine(index);
        }
        // A clone gets its own copy of the packed words so mutating the clone cannot splice
        // the source's record.
        let (operand_offset, operand_word_count) = match self.operand_positions_words(id) {
            Some(words) => (self.append_operand_positions_record(&words), words.len()),
            None => (0, 0),
        };
        self.stmts.push(cloned);
        self.stmt_operand_entries.push(0);
        self.set_stmt_operand_entry(new_id, operand_offset, operand_word_count);
        new_id
    }

    pub fn value(&self, id: ValueId) -> &ValueData {
        &self.values[id.get() as usize]
    }

    pub fn value_mut(&mut self, id: ValueId) -> &mut ValueData {
        &mut self.values[id.get() as usize]
    }

    pub fn stmt(&self, id: StmtId) -> &Stmt {
        &self.stmts[id.get() as usize]
    }

    pub fn stmt_mut(&mut self, id: StmtId) -> &mut Stmt {
        &mut self.stmts[id.get() as usize]
    }

    /// Owning block of `id`, or `None` while the statement is not attached to a block.
    pub fn stmt_block(&self, id: StmtId) -> Option<BlockId> {
        self.stmt(id).common.block()
    }

    #[doc(alias = "setInvokeFullPosition")]
    pub fn set_invoke_full_position(&mut self, invoke: ValueId, position: FullPosition) {
        if let Some(index) = self.invoke_position_index.as_mut() {
            index.set(invoke, position);
            return;
        }
        self.pending_invoke_positions.push((invoke, position));
    }

    #[doc(alias = "setInvokePositionPacked")]
    pub fn set_invoke_position_packed(&mut self, invoke: ValueId, start: LineCol, end: LineCol) {
        self.set_invoke_full_position(invoke, FullPosition::from_packed(start, end));
    }

    #[doc(alias = "getInvokeFullPosition")]
    pub fn get_invoke_full_position(&self, invoke: ValueId) -> Option<FullPosition> {
        if let Some(index) = &self.invoke_position_index {
            return index.get(invoke);
        }
        self.pending_invoke_positions.iter().rev().find(|(id, _)| *id == invoke).map(|(_, position)| *position)
    }

    #[doc(alias = "getInvokeStartPositionPacked")]
    pub fn get_invoke_start_position_packed(&self, invoke: ValueId) -> Option<LineCol> {
        self.get_invoke_full_position(invoke).map(|position| position.get_first_packed())
    }

    #[doc(alias = "getInvokeEndPositionPacked")]
    pub fn get_invoke_end_position_packed(&self, invoke: ValueId) -> Option<LineCol> {
        self.get_invoke_full_position(invoke).map(|position| position.get_last_packed())
    }

    /// Mainline `StmtUseReplacer.transferInvokeFullPosition`: carry the old invoke's span over
    /// to its replacement without materializing coordinates.
    pub fn transfer_invoke_position(&mut self, old_invoke: ValueId, new_invoke: ValueId) {
        if let Some(position) = self.get_invoke_full_position(old_invoke) {
            self.set_invoke_full_position(new_invoke, position);
        }
    }

    /// Fold the pending invoke spans into their compact index (sorted by value id, last
    /// write wins) and release spare operand position capacity. Safe to call more than once.
    pub fn finalize_operand_positions(&mut self) {
        self.operand_positions.shrink_to_fit();
        self.stmt_operand_entries.shrink_to_fit();
        self.operand_positions_count_overflow.shrink_to_fit();
        self.stmt_operand_spill.shrink_to_fit();
        if self.invoke_position_index.is_none() {
            self.pending_invoke_positions.sort_by_key(|(id, _)| *id);
            let mut deduped: Vec<(ValueId, FullPosition)> = Vec::with_capacity(self.pending_invoke_positions.len());
            for (id, position) in self.pending_invoke_positions.drain(..) {
                match deduped.last_mut() {
                    Some((last_id, last_position)) if *last_id == id => *last_position = position,
                    _ => deduped.push((id, position)),
                }
            }
            self.invoke_position_index = Some(InvokePositionIndex::build(&deduped));
            self.pending_invoke_positions = Vec::new();
        }
    }

    #[doc(alias = "getStmtInvokeFullPosition")]
    pub fn get_stmt_invoke_full_position(&self, stmt: StmtId) -> FullPosition {
        let invoke = match &self.stmt(stmt).kind {
            StmtKind::Invoke { invoke_expr } => Some(*invoke_expr),
            StmtKind::Assign { right, .. }
                if matches!(
                    self.value(*right),
                    ValueData::InstanceInvokeExpr { .. } | ValueData::StaticInvokeExpr { .. } | ValueData::PtrInvokeExpr { .. }
                ) =>
            {
                Some(*right)
            }
            _ => None,
        };
        invoke.and_then(|invoke| self.get_invoke_full_position(invoke)).unwrap_or(FullPosition::DEFAULT)
    }

    pub fn copy_operand_original_positions_from(&mut self, target: StmtId, source: StmtId) {
        let packed = self.operand_positions_words(source).unwrap_or_default();
        self.set_stmt_operand_original_positions_packed(target, packed);
    }

    #[doc(alias = "getOperandOriginalPositionOfOperand")]
    pub fn get_operand_original_position_of_operand(&self, stmt: StmtId, operand: ValueId) -> Option<FullPosition> {
        let index = crate::base::ir::operands::find_operand_idx(self, stmt, operand);
        if index < 0 {
            return None;
        }
        self.get_operand_original_position(stmt, index as usize)
    }

    pub fn value_uses(&self, id: ValueId, acc: &mut Vec<ValueId>) {
        match self.value(id) {
            ValueData::Local(_)
            | ValueData::Constant(_)
            | ValueData::ParameterRef { .. }
            | ValueData::ThisRef { .. }
            | ValueData::CaughtExceptionRef { .. }
            | ValueData::ClosureFieldRef { .. }
            | ValueData::StaticFieldRef { .. }
            | ValueData::NewExpr { .. } => {}
            ValueData::ArrayRef { base, index } => {
                acc.push(*base);
                self.value_uses(*base, acc);
                acc.push(*index);
                self.value_uses(*index, acc);
            }
            ValueData::InstanceFieldRef { base, .. } => {
                acc.push(*base);
                self.value_uses(*base, acc);
            }
            ValueData::GlobalRef { reference, .. } => {
                if let Some(reference) = *reference {
                    self.value_uses(reference, acc);
                }
            }
            ValueData::InstanceInvokeExpr { base, invoke } => {
                acc.push(*base);
                self.value_uses(*base, acc);
                let args = self.invoke_args_of(invoke);
                for &arg in args {
                    acc.push(arg);
                }
                for &arg in args {
                    self.value_uses(arg, acc);
                }
            }
            ValueData::StaticInvokeExpr { invoke } => {
                let args = self.invoke_args_of(invoke);
                for &arg in args {
                    acc.push(arg);
                }
                for &arg in args {
                    self.value_uses(arg, acc);
                }
            }
            ValueData::PtrInvokeExpr { ptr, invoke } => {
                acc.push(*ptr);
                let args = self.invoke_args_of(invoke);
                for &arg in args {
                    acc.push(arg);
                }
                for &arg in args {
                    self.value_uses(arg, acc);
                }
            }
            ValueData::ConditionExpr { binop } | ValueData::NormalBinopExpr { binop } => {
                acc.push(binop.op1);
                self.value_uses(binop.op1, acc);
                acc.push(binop.op2);
                self.value_uses(binop.op2, acc);
            }
            ValueData::NewArrayExpr { size, .. } => {
                acc.push(*size);
                self.value_uses(*size, acc);
            }
            ValueData::DeleteExpr { field } => {
                acc.push(*field);
                self.value_uses(*field, acc);
            }
            ValueData::AwaitExpr { promise } => {
                acc.push(*promise);
                self.value_uses(*promise, acc);
            }
            ValueData::YieldExpr { yield_value } => {
                acc.push(*yield_value);
                self.value_uses(*yield_value, acc);
            }
            ValueData::TypeOfExpr { op } | ValueData::InstanceOfExpr { op, .. } | ValueData::CastExpr { op, .. } | ValueData::UnopExpr { op, .. } => {
                acc.push(*op);
                self.value_uses(*op, acc);
            }
            ValueData::PhiExpr(phi) => {
                for &arg in phi.args.iter() {
                    acc.push(arg);
                }
            }
        }
    }

    pub fn stmt_uses(&self, id: StmtId, acc: &mut Vec<ValueId>) {
        match &self.stmt(id).kind {
            StmtKind::Assign { left, right } => {
                self.value_uses(*left, acc);
                acc.push(*right);
                self.value_uses(*right, acc);
            }
            StmtKind::Invoke { invoke_expr } => {
                acc.push(*invoke_expr);
                self.value_uses(*invoke_expr, acc);
            }
            StmtKind::If { condition_expr } => {
                acc.push(*condition_expr);
                self.value_uses(*condition_expr, acc);
            }
            StmtKind::Return { op } | StmtKind::Throw { op } => {
                acc.push(*op);
                self.value_uses(*op, acc);
            }
            StmtKind::ReturnVoid => {}
            StmtKind::Dummy { .. } => {}
            StmtKind::AliasTypeDefine(_) => {}
        }
    }

    pub fn stmt_def(&self, id: StmtId) -> Option<ValueId> {
        match &self.stmt(id).kind {
            StmtKind::Assign { left, .. } => Some(*left),
            _ => None,
        }
    }

    pub fn stmt_is_branch(&self, id: StmtId) -> bool {
        matches!(&self.stmt(id).kind, StmtKind::If { .. })
    }

    pub fn stmt_expected_successor_count(&self, id: StmtId) -> u32 {
        match &self.stmt(id).kind {
            StmtKind::If { .. } => 2,
            StmtKind::Return { .. } | StmtKind::ReturnVoid => 0,
            _ => 1,
        }
    }
}
