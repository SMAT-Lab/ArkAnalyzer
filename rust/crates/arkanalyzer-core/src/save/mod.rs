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

pub mod binary;
pub mod graph_printer;
mod ir_text;
pub mod json;
pub mod snapshot;
pub mod source_printer;
pub mod viewtree_printer;

pub use ir_text::{dump_file_to_dot, dump_file_to_dot_with, dump_file_to_ir, dump_file_to_ir_with};
pub use viewtree_printer as view_tree_printer;
