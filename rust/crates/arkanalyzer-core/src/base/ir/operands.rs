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

use crate::base::ir::{IrArena, OperandShapeChange, StmtId, ValueData, ValueId};
use crate::base::position::{FullPosition, LineCol};

pub const OPERAND_SHAPE_REF: u8 = 1;
pub const OPERAND_SHAPE_INVOKE: u8 = 2;
pub const OPERAND_SHAPE_STATIC_FIELD: u8 = 4;
pub const OPERAND_SHAPE_INSTANCE_FIELD: u8 = 8;
pub const OPERAND_SHAPE_ARRAY_REF: u8 = 16;

/// Value kind families that mainline `IRUtils.computeOperandPositionSplice` distinguishes.
fn operand_shape_tag(value: &ValueData) -> u8 {
    match value {
        ValueData::ArrayRef { .. } => OPERAND_SHAPE_REF | OPERAND_SHAPE_ARRAY_REF,
        ValueData::InstanceFieldRef { .. } => OPERAND_SHAPE_REF | OPERAND_SHAPE_INSTANCE_FIELD,
        ValueData::StaticFieldRef { .. } => OPERAND_SHAPE_REF | OPERAND_SHAPE_STATIC_FIELD,
        ValueData::ParameterRef { .. } | ValueData::ThisRef { .. } | ValueData::CaughtExceptionRef { .. } | ValueData::ClosureFieldRef { .. } | ValueData::GlobalRef { .. } => OPERAND_SHAPE_REF,
        ValueData::InstanceInvokeExpr { .. } | ValueData::StaticInvokeExpr { .. } | ValueData::PtrInvokeExpr { .. } => OPERAND_SHAPE_INVOKE,
        _ => 0,
    }
}

/// Flattened operand count `IrArena::value_uses` appends for `id` (self excluded), without allocating.
pub fn value_uses_len(arena: &IrArena, id: ValueId) -> u32 {
    match arena.value(id) {
        ValueData::Local(_)
        | ValueData::Constant(_)
        | ValueData::ParameterRef { .. }
        | ValueData::ThisRef { .. }
        | ValueData::CaughtExceptionRef { .. }
        | ValueData::ClosureFieldRef { .. }
        | ValueData::StaticFieldRef { .. }
        | ValueData::NewExpr { .. } => 0,
        ValueData::ArrayRef { base, index } => 2 + value_uses_len(arena, *base) + value_uses_len(arena, *index),
        ValueData::InstanceFieldRef { base, .. } => 1 + value_uses_len(arena, *base),
        ValueData::GlobalRef { reference, .. } => reference.map_or(0, |reference| value_uses_len(arena, reference)),
        ValueData::InstanceInvokeExpr { base, invoke } => {
            let args = arena.invoke_args_of(invoke);
            1 + value_uses_len(arena, *base) + args.len() as u32 + args.iter().map(|&arg| value_uses_len(arena, arg)).sum::<u32>()
        }
        ValueData::StaticInvokeExpr { invoke } => {
            let args = arena.invoke_args_of(invoke);
            args.len() as u32 + args.iter().map(|&arg| value_uses_len(arena, arg)).sum::<u32>()
        }
        ValueData::PtrInvokeExpr { invoke, .. } => {
            let args = arena.invoke_args_of(invoke);
            1 + args.len() as u32 + args.iter().map(|&arg| value_uses_len(arena, arg)).sum::<u32>()
        }
        ValueData::ConditionExpr { binop } | ValueData::NormalBinopExpr { binop } => 2 + value_uses_len(arena, binop.op1) + value_uses_len(arena, binop.op2),
        ValueData::NewArrayExpr { size, .. } => 1 + value_uses_len(arena, *size),
        ValueData::DeleteExpr { field } => 1 + value_uses_len(arena, *field),
        ValueData::AwaitExpr { promise } => 1 + value_uses_len(arena, *promise),
        ValueData::YieldExpr { yield_value } => 1 + value_uses_len(arena, *yield_value),
        ValueData::TypeOfExpr { op } | ValueData::InstanceOfExpr { op, .. } | ValueData::CastExpr { op, .. } | ValueData::UnopExpr { op, .. } => 1 + value_uses_len(arena, *op),
        ValueData::PhiExpr(phi) => phi.args.len() as u32,
    }
}

/// Replace a value in place, recording any operand-shape change so statement position
/// records can be spliced after inference. Mirrors mainline inference creating a fresh
/// value and calling `Stmt.replaceUse`/`replaceDef` (the Rust port keeps one `ValueId`).
pub fn rewrite_value_operands(arena: &mut IrArena, index: usize, new_value: ValueData) {
    let id = ValueId::from(index as u32);
    let old_uses = value_uses_len(arena, id);
    let old_tag = operand_shape_tag(arena.value(id));
    arena.values[index] = new_value;
    let new_uses = value_uses_len(arena, id);
    let new_tag = operand_shape_tag(arena.value(id));
    if shape_change_needs_splice(old_uses, new_uses, old_tag, new_tag) {
        arena.operand_shape_rewrites.push(OperandShapeChange {
            value: id,
            old_uses,
            new_uses,
            old_tag,
            new_tag,
        });
    }
}

fn shape_change_needs_splice(old_uses: u32, new_uses: u32, old_tag: u8, new_tag: u8) -> bool {
    if old_tag & OPERAND_SHAPE_REF != 0 && new_tag & OPERAND_SHAPE_REF != 0 {
        if new_tag & OPERAND_SHAPE_STATIC_FIELD != 0 {
            return old_uses > new_uses;
        }
        if old_tag & OPERAND_SHAPE_STATIC_FIELD != 0 {
            return new_uses > old_uses;
        }
        if old_tag & OPERAND_SHAPE_INSTANCE_FIELD != 0 && new_tag & OPERAND_SHAPE_ARRAY_REF != 0 {
            return new_uses > old_uses;
        }
        return old_tag & OPERAND_SHAPE_ARRAY_REF != 0 && new_tag & OPERAND_SHAPE_INSTANCE_FIELD != 0 && old_uses > new_uses;
    }
    old_tag & OPERAND_SHAPE_INVOKE != 0 && new_tag & OPERAND_SHAPE_INVOKE != 0 && old_uses.abs_diff(new_uses) == 1
}

fn is_abstract_ref(value: &ValueData) -> bool {
    matches!(
        value,
        ValueData::ArrayRef { .. }
            | ValueData::InstanceFieldRef { .. }
            | ValueData::StaticFieldRef { .. }
            | ValueData::ParameterRef { .. }
            | ValueData::ThisRef { .. }
            | ValueData::CaughtExceptionRef { .. }
            | ValueData::ClosureFieldRef { .. }
            | ValueData::GlobalRef { .. }
    )
}

fn is_invoke_expr(value: &ValueData) -> bool {
    matches!(value, ValueData::InstanceInvokeExpr { .. } | ValueData::StaticInvokeExpr { .. } | ValueData::PtrInvokeExpr { .. })
}

/// Mainline `IRUtils.findOperandIdx`: operands are ordered `[def, ...uses]`.
pub fn find_operand_idx(arena: &IrArena, stmt: StmtId, operand: ValueId) -> i32 {
    let mut next = 0i32;
    if let Some(def) = arena.stmt_def(stmt) {
        if def == operand {
            return 0;
        }
        next = 1;
    }
    let mut uses = Vec::new();
    arena.stmt_uses(stmt, &mut uses);
    for use_value in uses {
        if use_value == operand {
            return next;
        }
        next += 1;
    }
    -1
}

fn def_use_count(arena: &IrArena, stmt: StmtId) -> i32 {
    let mut uses = Vec::new();
    arena.stmt_uses(stmt, &mut uses);
    uses.len() as i32 + i32::from(arena.stmt_def(stmt).is_some())
}

fn uses_count(arena: &IrArena, value: ValueId) -> i32 {
    let mut uses = Vec::new();
    arena.value_uses(value, &mut uses);
    uses.len() as i32
}

pub fn generate_default_positions_packed(count: usize) -> Vec<LineCol> {
    let mut packed = Vec::with_capacity(count * 2);
    for _ in 0..count {
        packed.extend_from_slice(&FullPosition::DEFAULT_PACKED);
    }
    packed
}

pub fn generate_default_positions(count: usize) -> Vec<FullPosition> {
    vec![FullPosition::DEFAULT; count]
}

struct OperandPositionSplice {
    splice_start: i32,
    delete_word_count: i32,
    insert_position_count: i32,
}

fn compute_operand_position_splice(arena: &IrArena, stmt: StmtId, old_value: ValueId, new_value: ValueId) -> Option<OperandPositionSplice> {
    let word_count = arena.get_operand_positions_packed_word_count(stmt);
    if word_count < 0 {
        return None;
    }
    let operand_original_position_size = word_count >> 1;
    let def_use_size = def_use_count(arena, stmt);
    let old_value_use_size = uses_count(arena, old_value);
    let new_value_use_size = uses_count(arena, new_value);
    let old_value_idx = find_operand_idx(arena, stmt, old_value);
    let base_value_offset = 1;
    let field_value_offset = 2;

    let mut splice = OperandPositionSplice {
        splice_start: -1,
        delete_word_count: 0,
        insert_position_count: 0,
    };

    let old_is_ref = is_abstract_ref(arena.value(old_value));
    let new_is_ref = is_abstract_ref(arena.value(new_value));
    if old_is_ref && new_is_ref {
        if matches!(arena.value(new_value), ValueData::StaticFieldRef { .. }) {
            splice.splice_start = 2 * (old_value_idx + base_value_offset);
            splice.delete_word_count = 2 * (old_value_use_size - new_value_use_size);
        } else if matches!(arena.value(old_value), ValueData::StaticFieldRef { .. }) {
            splice.splice_start = 2 * (old_value_idx + base_value_offset);
            splice.insert_position_count = new_value_use_size - old_value_use_size;
        }

        if matches!(arena.value(old_value), ValueData::InstanceFieldRef { .. }) && matches!(arena.value(new_value), ValueData::ArrayRef { .. }) {
            if operand_original_position_size == def_use_size {
                splice.splice_start = 2 * (old_value_idx + field_value_offset);
                splice.insert_position_count = new_value_use_size - old_value_use_size;
            }
        } else if matches!(arena.value(old_value), ValueData::ArrayRef { .. }) && matches!(arena.value(new_value), ValueData::InstanceFieldRef { .. }) {
            splice.splice_start = 2 * (old_value_idx + field_value_offset);
            splice.delete_word_count = 2 * (old_value_use_size - new_value_use_size);
        }
    } else if is_invoke_expr(arena.value(old_value)) && is_invoke_expr(arena.value(new_value)) {
        if old_value_use_size == new_value_use_size + 1 {
            splice.splice_start = 2 * (old_value_idx + base_value_offset);
            splice.delete_word_count = 2;
        } else if old_value_use_size == new_value_use_size - 1 {
            splice.splice_start = 2 * (old_value_idx + base_value_offset);
            splice.insert_position_count = 1;
        }
    }

    if splice.splice_start < 0 || (splice.delete_word_count <= 0 && splice.insert_position_count <= 0) {
        return None;
    }
    Some(splice)
}

fn splice_private_words(packed: &mut Vec<LineCol>, start: usize, delete_words: usize, insert_words: usize) {
    let start = start.min(packed.len());
    let end = start.saturating_add(delete_words).min(packed.len());
    let mut replacement = generate_default_positions_packed(insert_words / 2);
    if insert_words % 2 == 1 {
        replacement.push(FullPosition::DEFAULT_PACKED[0]);
    }
    packed.splice(start..end, replacement);
}

fn apply_operand_position_splice(arena: &mut IrArena, stmt: StmtId, splice: &OperandPositionSplice) {
    let start = splice.splice_start.max(0) as usize;
    let delete_words = splice.delete_word_count.max(0) as usize;
    let insert_words = (splice.insert_position_count.max(0) as usize) * 2;
    if arena.try_splice_operand_positions_packed_in_pool(stmt, start, delete_words, insert_words) {
        return;
    }
    let Some(mut packed) = arena.copy_operand_positions_packed(stmt) else {
        return;
    };
    splice_private_words(&mut packed, start, delete_words, insert_words);
    arena.set_stmt_operand_original_positions_packed(stmt, packed);
}

/// Mainline `IRUtils.adjustOperandOriginalPositions`: splice a pooled statement in place when
/// the operand count change makes room, otherwise materialize the private array and splice it.
pub fn adjust_operand_original_positions(arena: &mut IrArena, stmt: StmtId, old_value: ValueId, new_value: ValueId) {
    let Some(splice) = compute_operand_position_splice(arena, stmt, old_value, new_value) else {
        return;
    };
    apply_operand_position_splice(arena, stmt, &splice);
}

struct RecordedPositionSplice {
    start_word: usize,
    delete_words: usize,
    insert_words: usize,
}

fn splice_for_recorded_change(old_index: i64, change: &OperandShapeChange, word_count: i32, def_use_size: i64) -> Option<RecordedPositionSplice> {
    let base_value_offset = 1i64;
    let field_value_offset = 2i64;
    let old_uses = change.old_uses as i64;
    let new_uses = change.new_uses as i64;
    let mut start = -1i64;
    let mut delete_words = 0i64;
    let mut insert_positions = 0i64;
    if change.old_tag & OPERAND_SHAPE_REF != 0 && change.new_tag & OPERAND_SHAPE_REF != 0 {
        if change.new_tag & OPERAND_SHAPE_STATIC_FIELD != 0 {
            start = old_index + base_value_offset;
            delete_words = 2 * (old_uses - new_uses);
        } else if change.old_tag & OPERAND_SHAPE_STATIC_FIELD != 0 {
            start = old_index + base_value_offset;
            insert_positions = new_uses - old_uses;
        }
        if change.old_tag & OPERAND_SHAPE_INSTANCE_FIELD != 0 && change.new_tag & OPERAND_SHAPE_ARRAY_REF != 0 {
            if i64::from(word_count >> 1) == def_use_size {
                start = old_index + field_value_offset;
                insert_positions = new_uses - old_uses;
            }
        } else if change.old_tag & OPERAND_SHAPE_ARRAY_REF != 0 && change.new_tag & OPERAND_SHAPE_INSTANCE_FIELD != 0 {
            start = old_index + field_value_offset;
            delete_words = 2 * (old_uses - new_uses);
        }
    } else if change.old_tag & OPERAND_SHAPE_INVOKE != 0 && change.new_tag & OPERAND_SHAPE_INVOKE != 0 {
        if old_uses == new_uses + 1 {
            start = old_index + base_value_offset;
            delete_words = 2;
        } else if old_uses == new_uses - 1 {
            start = old_index + base_value_offset;
            insert_positions = 1;
        }
    }
    if start < 0 || (delete_words <= 0 && insert_positions <= 0) {
        return None;
    }
    Some(RecordedPositionSplice {
        start_word: start.max(0) as usize * 2,
        delete_words: delete_words.max(0) as usize,
        insert_words: insert_positions.max(0) as usize * 2,
    })
}

fn find_change(changes: &[OperandShapeChange], value: ValueId) -> Option<&OperandShapeChange> {
    changes.binary_search_by_key(&value, |change| change.value).ok().map(|index| &changes[index])
}

struct RecordedChangeContext<'a> {
    arena: &'a IrArena,
    operands: &'a [ValueId],
    changes: &'a [OperandShapeChange],
    old_operand_count: i64,
    word_count: i32,
}

fn walk_recorded_changes(ctx: &RecordedChangeContext<'_>, start: usize, end: usize, mut compensation: i64, splices: &mut Vec<RecordedPositionSplice>) -> i64 {
    let mut index = start;
    while index < end {
        let value = ctx.operands[index];
        let new_uses = i64::from(value_uses_len(ctx.arena, value));
        let next = index + 1 + new_uses as usize;
        if let Some(change) = find_change(ctx.changes, value) {
            let old_index = index as i64 + compensation;
            if let Some(splice) = splice_for_recorded_change(old_index, change, ctx.word_count, ctx.old_operand_count) {
                splices.push(splice);
            }
            let child_compensation = compensation + i64::from(change.old_uses) - i64::from(change.new_uses);
            compensation = walk_recorded_changes(ctx, index + 1, next, child_compensation, splices);
        } else {
            compensation = walk_recorded_changes(ctx, index + 1, next, compensation, splices);
        }
        index = next;
    }
    compensation
}

fn change_in_bitset(present: &[u64], value: ValueId) -> bool {
    let index = value.get() as usize;
    present.get(index >> 6).is_some_and(|bits| bits & (1u64 << (index & 63)) != 0)
}

/// Apply the recorded in-place value rewrites to the operand-position records of every
/// statement holding a rewritten value, mirroring mainline `StmtUseReplacer` /
/// `StmtDefReplacer` calling `IRUtils.adjustOperandOriginalPositions` after each replacement.
pub fn reconcile_operand_positions(arena: &mut IrArena) {
    let mut changes = std::mem::take(&mut arena.operand_shape_rewrites);
    if changes.is_empty() {
        return;
    }
    changes.sort_by_key(|change| change.value);
    let mut write = 0usize;
    for read in 0..changes.len() {
        if read > 0 && changes[read].value == changes[write - 1].value {
            changes[write - 1].new_uses = changes[read].new_uses;
            changes[write - 1].new_tag = changes[read].new_tag;
        } else {
            if write != read {
                changes[write] = changes[read];
            }
            write += 1;
        }
    }
    changes.truncate(write);
    let mut present = vec![0u64; arena.values.len().div_ceil(64)];
    for change in &changes {
        let index = change.value.get() as usize;
        present[index >> 6] |= 1u64 << (index & 63);
    }
    let mut operands: Vec<ValueId> = Vec::new();
    let mut uses: Vec<ValueId> = Vec::new();
    let mut splices: Vec<RecordedPositionSplice> = Vec::new();
    for stmt_index in 0..arena.stmts.len() {
        let stmt = StmtId::from(stmt_index as u32);
        let word_count = arena.get_operand_positions_packed_word_count(stmt);
        if word_count < 0 {
            continue;
        }
        uses.clear();
        let def = arena.stmt_def(stmt);
        arena.stmt_uses(stmt, &mut uses);
        let has_change = def.is_some_and(|def| change_in_bitset(&present, def)) || uses.iter().any(|value| change_in_bitset(&present, *value));
        if !has_change {
            continue;
        }
        operands.clear();
        if let Some(def) = def {
            operands.push(def);
        }
        operands.extend_from_slice(&uses);
        let flat_len = operands.len() as i64;
        let old_operand_count = flat_len
            + operands
                .iter()
                .filter_map(|value| find_change(&changes, *value))
                .map(|change| i64::from(change.old_uses) - i64::from(value_uses_len(arena, change.value)))
                .sum::<i64>();
        splices.clear();
        let ctx = RecordedChangeContext {
            arena,
            operands: &operands,
            changes: &changes,
            old_operand_count,
            word_count,
        };
        walk_recorded_changes(&ctx, 0, operands.len(), 0, &mut splices);
        splices.sort_by_key(|splice| std::cmp::Reverse(splice.start_word));
        for splice in splices.drain(..) {
            apply_position_word_splice(arena, stmt, splice.start_word, splice.delete_words, splice.insert_words);
        }
    }
}

fn apply_position_word_splice(arena: &mut IrArena, stmt: StmtId, start_word: usize, delete_words: usize, insert_words: usize) {
    if arena.try_splice_operand_positions_packed_in_pool(stmt, start_word, delete_words, insert_words) {
        return;
    }
    let Some(mut packed) = arena.copy_operand_positions_packed(stmt) else {
        return;
    };
    splice_private_words(&mut packed, start_word, delete_words, insert_words);
    arena.set_stmt_operand_original_positions_packed(stmt, packed);
}
