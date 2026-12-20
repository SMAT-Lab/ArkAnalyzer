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

mod builders;
mod expressions;
mod statements;

use crate::base::ir::IrArena;
use crate::frontend::arkts::lowering::value_transformer::ValueTransformer;

pub use builders::should_generate_extra_assign_stmt;

pub const DUMMY_LOOP_INITIALIZER_STMT: &str = "LoopInitializer";

pub const DUMMY_IF_OPERATOR_AND_SIGNAL: &str = "If(&&)";

pub const DUMMY_IF_OPERATOR_OR_SIGNAL: &str = "If(||)";

pub const DUMMY_IF_OPERATOR_END: &str = "IfEnd";

pub const DUMMY_CONDITIONAL_OPERATOR: &str = "ConditionalOperator";

pub const DUMMY_CONDITIONAL_OPERATOR_IF_TRUE_STMT: &str = "ConditionalOperatorIfTrue";

pub const DUMMY_CONDITIONAL_OPERATOR_IF_FALSE_STMT: &str = "ConditionalOperatorIfFalse";

pub const DUMMY_CONDITIONAL_OPERATOR_END_STMT: &str = "ConditionalOperatorEnd";

pub struct IrTransformer {
    pub vt: ValueTransformer,
}

impl IrTransformer {
    pub fn new(arena: &mut IrArena, this_type_id: u32) -> Self {
        Self {
            vt: ValueTransformer::new(arena, this_type_id),
        }
    }
}
