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

use super::shared::SharedMethodSignature;
use super::shared::SharedStr;
use crate::base::constant::Constant;
use crate::base::ids::BlockId;
use crate::base::ids::StmtId;
use crate::base::ids::TempFieldSigId;
use crate::base::ids::TypeId;
use crate::base::ids::ValueId;
use crate::base::operators::BinaryOperator;
use crate::base::operators::UnaryOperator;
use crate::base::position::FullPosition;
use crate::base::position::LineCol;
use crate::base::position::LineColPosition;

#[derive(Clone, Debug)]
pub struct LocalData {
    pub name_id: u32,
    pub type_id: u32,
    /// Low 31 bits hold the declaring statement id + 1 (0 = none); the top bit is the const flag.
    origin_and_const: u32,
}

impl LocalData {
    const CONST_FLAG: u32 = 1 << 31;
    const STMT_MASK: u32 = Self::CONST_FLAG - 1;

    pub fn new(name_id: u32, type_id: u32) -> Self {
        Self {
            name_id,
            type_id,
            origin_and_const: 0,
        }
    }

    #[doc(alias = "getDeclaringStmt")]
    pub fn get_declaring_stmt(&self) -> Option<StmtId> {
        let raw = self.origin_and_const & Self::STMT_MASK;
        if raw == 0 { None } else { StmtId::new(raw - 1) }
    }

    #[doc(alias = "setDeclaringStmt")]
    pub fn set_declaring_stmt(&mut self, stmt: Option<StmtId>) {
        let raw = match stmt {
            Some(stmt) => {
                let raw = stmt.get() + 1;
                assert!(raw <= Self::STMT_MASK, "local declaring statement id exceeds the 31-bit slot");
                raw
            }
            None => 0,
        };
        self.origin_and_const = (self.origin_and_const & Self::CONST_FLAG) | raw;
    }

    #[doc(alias = "getConstFlag")]
    pub fn get_const_flag(&self) -> bool {
        self.origin_and_const & Self::CONST_FLAG != 0
    }

    #[doc(alias = "setConstFlag")]
    pub fn set_const_flag(&mut self, flag: bool) {
        if flag {
            self.origin_and_const |= Self::CONST_FLAG;
        } else {
            self.origin_and_const &= Self::STMT_MASK;
        }
    }
}

#[derive(Clone, Debug)]
pub struct FieldRefData {
    /// Bit 31 selects the temp signature table, bit 30 is the dynamic-access flag, and the low
    /// 30 bits hold the id (`NO_TEMP_SIG` marks a temp slot that is absent).
    sig_and_flags: u32,
    pub instantiated_type_id: Option<TypeId>,
}

impl FieldRefData {
    const TEMP_SIG_BIT: u32 = 1 << 31;
    const DYNAMIC_BIT: u32 = 1 << 30;
    const SIG_ID_MASK: u32 = Self::DYNAMIC_BIT - 1;
    const NO_TEMP_SIG: u32 = Self::SIG_ID_MASK;

    pub fn new(field_sig_id: i32, temp_field_sig_id: Option<TempFieldSigId>, instantiated_type_id: Option<TypeId>) -> Self {
        let mut field = Self {
            sig_and_flags: 0,
            instantiated_type_id,
        };
        field.set_field_sig_id(field_sig_id);
        field.set_temp_sig(temp_field_sig_id);
        field
    }

    #[doc(alias = "getFieldSignature")]
    pub fn get_field_sig_id(&self) -> i32 {
        if self.sig_and_flags & Self::TEMP_SIG_BIT == 0 {
            (self.sig_and_flags & Self::SIG_ID_MASK) as i32
        } else {
            -1
        }
    }

    #[doc(alias = "setFieldSignature")]
    pub fn set_field_sig_id(&mut self, id: i32) {
        let dynamic = self.sig_and_flags & Self::DYNAMIC_BIT;
        if id >= 0 {
            assert!(id as u32 <= Self::SIG_ID_MASK, "field signature id exceeds the 30-bit slot");
            self.sig_and_flags = dynamic | id as u32;
        } else {
            let temp = self.temp_sig();
            self.sig_and_flags = dynamic | Self::TEMP_SIG_BIT | temp.map_or(Self::NO_TEMP_SIG, |temp| temp.get());
        }
    }

    pub fn temp_sig(&self) -> Option<TempFieldSigId> {
        if self.sig_and_flags & Self::TEMP_SIG_BIT == 0 {
            return None;
        }
        let id = self.sig_and_flags & Self::SIG_ID_MASK;
        if id == Self::NO_TEMP_SIG { None } else { TempFieldSigId::new(id) }
    }

    #[doc(alias = "setTempSig")]
    pub fn set_temp_sig(&mut self, id: Option<TempFieldSigId>) {
        let dynamic = self.sig_and_flags & Self::DYNAMIC_BIT;
        match id {
            Some(id) => {
                let raw = id.get();
                assert!(raw < Self::NO_TEMP_SIG, "temp field signature id exceeds the 30-bit slot");
                self.sig_and_flags = dynamic | Self::TEMP_SIG_BIT | raw;
            }
            None => {
                if self.sig_and_flags & Self::TEMP_SIG_BIT != 0 {
                    self.sig_and_flags = dynamic | Self::TEMP_SIG_BIT | Self::NO_TEMP_SIG;
                }
            }
        }
    }

    #[doc(alias = "isDynamic")]
    pub fn is_dynamic(&self) -> bool {
        self.sig_and_flags & Self::DYNAMIC_BIT != 0
    }

    #[doc(alias = "setDynamic")]
    pub fn set_dynamic(&mut self, dynamic: bool) {
        if dynamic {
            self.sig_and_flags |= Self::DYNAMIC_BIT;
        } else {
            self.sig_and_flags &= !Self::DYNAMIC_BIT;
        }
    }

    pub fn instantiated_type(&self) -> Option<TypeId> {
        self.instantiated_type_id
    }

    #[doc(alias = "setInstantiatedType")]
    pub fn set_instantiated_type(&mut self, id: Option<TypeId>) {
        self.instantiated_type_id = id;
    }
}

#[derive(Clone, Debug)]
pub struct InvokeExprData {
    pub signature: Option<SharedMethodSignature>,
    pub method_sig_id: i32,
    pub temp_method_sig_id: Option<u32>,
    pub method_name: Option<SharedStr>,
    pub args: InvokeArgsSpan,
    pub real_generic_type_ids: Option<Box<Vec<u32>>>,
    pub instantiated_type_id: Option<crate::base::ids::TypeId>,
    pub spread_flags: Option<Box<Vec<bool>>>,
}

impl InvokeExprData {
    #[doc(alias = "getArgs")]
    pub fn get_args<'a>(&'a self, arena: &'a crate::base::ir::IrArena) -> &'a [ValueId] {
        arena.invoke_args(self.args)
    }
}

/// Argument span into `IrArena::invoke_args`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InvokeArgsSpan {
    pub start: u32,
    pub len: u32,
}

impl InvokeArgsSpan {
    pub const EMPTY: Self = Self { start: 0, len: 0 };

    pub fn range(self) -> std::ops::Range<usize> {
        let start = self.start as usize;
        start..start + self.len as usize
    }
}

#[derive(Clone, Debug)]
pub struct BinopExprData {
    pub op1: ValueId,
    pub op2: ValueId,
    pub type_id: u32,
    pub operator: BinaryOperator,
}

impl BinopExprData {
    pub fn new(op1: ValueId, op2: ValueId, type_id: u32, operator: BinaryOperator) -> Self {
        Self { op1, op2, type_id, operator }
    }
}

#[derive(Clone, Debug)]
pub struct PhiData {
    pub args: Vec<ValueId>,
    pub arg_to_block: Vec<(ValueId, BlockId)>,
}

impl PhiData {
    #[doc(alias = "getArgs")]
    pub fn get_args(&self) -> &[ValueId] {
        &self.args
    }

    #[doc(alias = "getArgToBlock")]
    pub fn get_arg_to_block(&self) -> &[(ValueId, BlockId)] {
        &self.arg_to_block
    }
}

#[derive(Clone, Debug)]
pub enum ValueData {
    Local(LocalData),
    Constant(Constant),
    ArrayRef {
        base: ValueId,
        index: ValueId,
    },
    InstanceFieldRef {
        // 8-byte FieldRefData plus the 4-byte base; the dynamic flag lives in FieldRefData.
        field: FieldRefData,
        base: ValueId,
    },
    StaticFieldRef {
        field: FieldRefData,
    },
    ParameterRef {
        index: u32,
        param_type_id: u32,
    },
    ThisRef {
        type_id: u32,
    },
    CaughtExceptionRef {
        type_id: u32,
    },
    ClosureFieldRef {
        field_name_id: u32,
        base: ValueId,
        type_id: u32,
    },
    GlobalRef {
        name_id: u32,
        reference: Option<ValueId>,
    },
    InstanceInvokeExpr {
        base: ValueId,
        invoke: Box<InvokeExprData>,
    },
    StaticInvokeExpr {
        invoke: Box<InvokeExprData>,
    },
    PtrInvokeExpr {
        ptr: ValueId,
        invoke: Box<InvokeExprData>,
    },
    /// Boxed: a 16 B binop payload inline would push the value enum past 16 B.
    ConditionExpr {
        binop: Box<BinopExprData>,
    },
    NormalBinopExpr {
        binop: Box<BinopExprData>,
    },
    NewExpr {
        class_type_id: u32,
    },
    NewArrayExpr {
        base_type_id: u32,
        size: ValueId,
        from_literal: bool,
    },
    DeleteExpr {
        field: ValueId,
    },
    AwaitExpr {
        promise: ValueId,
    },
    YieldExpr {
        yield_value: ValueId,
    },
    TypeOfExpr {
        op: ValueId,
    },
    InstanceOfExpr {
        op: ValueId,
        check_type_id: u32,
    },
    CastExpr {
        op: ValueId,
        type_id: u32,
    },
    /// Boxed: two phi list pointers would grow the enum to 24 B.
    PhiExpr(Box<PhiData>),
    UnopExpr {
        // `UnaryOperator` is 1 B. Two ids first, enum last: payload is 12 B.
        op: ValueId,
        type_id: u32,
        operator: UnaryOperator,
    },
}

#[derive(Clone, Debug)]
pub struct AliasTypeDefineData {
    pub alias_type_id: u32,
    pub right_type_id: u32,
    pub modifiers: u32,
    /// Intern id + 1 of the `import("...")` spec, or 0 when the RHS is a plain type.
    pub import_rhs: u32,
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    Assign {
        left: ValueId,
        right: ValueId,
    },
    Invoke {
        invoke_expr: ValueId,
    },
    If {
        condition_expr: ValueId,
    },
    Return {
        op: ValueId,
    },
    ReturnVoid,
    Throw {
        op: ValueId,
    },
    /// Marker text is interned in `IrArena::strings`, so the payload stays a 4-byte id.
    Dummy {
        marker: u32,
    },
    /// Index into `IrArena::alias_type_defines`.
    AliasTypeDefine(u32),
}

/// Packed statement header: 8-byte origin position plus one 4-byte word holding the optional
/// block stamp (31 bits) and the origin-position-present flag (top bit).
#[derive(Clone, Debug, Default)]
pub struct StmtCommon {
    origin: FullPosition,
    block_and_flags: u32,
}

impl StmtCommon {
    const ORIGIN_PRESENT: u32 = 1 << 31;
    const BLOCK_INDEX_MASK: u32 = Self::ORIGIN_PRESENT - 1;

    #[doc(alias = "getOriginFullPosition")]
    pub fn get_origin_full_position(&self) -> Option<FullPosition> {
        (self.block_and_flags & Self::ORIGIN_PRESENT != 0).then_some(self.origin)
    }

    #[doc(alias = "setOriginFullPosition")]
    pub fn set_origin_full_position(&mut self, position: FullPosition) {
        self.origin = position;
        self.block_and_flags |= Self::ORIGIN_PRESENT;
    }

    #[doc(alias = "clearOriginFullPosition")]
    pub fn clear_origin_full_position(&mut self) {
        self.origin = FullPosition::DEFAULT;
        self.block_and_flags &= !Self::ORIGIN_PRESENT;
    }

    /// Owning basic block. Stamped by `Cfg`/`BasicBlock` mutation paths and deliberately
    /// left stale when a statement is removed (mainline `Stmt.block` semantics).
    #[doc(alias = "getBlock")]
    pub fn block(&self) -> Option<BlockId> {
        let raw = self.block_and_flags & Self::BLOCK_INDEX_MASK;
        if raw == 0 { None } else { BlockId::new(raw - 1) }
    }

    #[doc(alias = "setBlock")]
    pub fn set_block(&mut self, block: Option<BlockId>) {
        let raw = match block {
            Some(block) => {
                let raw = block.get() + 1;
                assert!(raw <= Self::BLOCK_INDEX_MASK, "statement block id exceeds the 31-bit slot");
                raw
            }
            None => 0,
        };
        self.block_and_flags = (self.block_and_flags & Self::ORIGIN_PRESENT) | raw;
    }
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub common: StmtCommon,
    pub kind: StmtKind,
}

impl Stmt {
    #[doc(alias = "getOriginFullPosition")]
    pub fn get_origin_full_position(&self) -> Option<FullPosition> {
        self.common.get_origin_full_position()
    }

    #[doc(alias = "setOriginFullPosition")]
    pub fn set_origin_full_position(&mut self, position: FullPosition) {
        self.common.set_origin_full_position(position);
    }

    #[doc(alias = "getStartPositionPacked")]
    pub fn get_start_position_packed(&self) -> Option<LineCol> {
        self.common.get_origin_full_position().map(|position| position.get_first_packed())
    }

    #[doc(alias = "getEndPositionPacked")]
    pub fn get_end_position_packed(&self) -> Option<LineCol> {
        self.common.get_origin_full_position().map(|position| position.get_last_packed())
    }

    #[doc(alias = "setOriginFullPositionPacked")]
    pub fn set_origin_full_position_packed(&mut self, start: LineCol, end: LineCol) {
        self.common.set_origin_full_position(FullPosition::from_packed(start, end));
    }

    #[doc(alias = "setOriginPositionInfo")]
    pub fn set_origin_position_info(&mut self, origin_position_info: LineColPosition) {
        let packed = origin_position_info.get_packed();
        self.set_origin_full_position_packed(packed, packed);
    }

    #[doc(alias = "getOriginPositionInfo")]
    pub fn get_origin_position_info(&self) -> LineColPosition {
        match self.common.get_origin_full_position() {
            Some(position) => LineColPosition::from_packed(position.get_first_packed()),
            None => LineColPosition::DEFAULT,
        }
    }
}
