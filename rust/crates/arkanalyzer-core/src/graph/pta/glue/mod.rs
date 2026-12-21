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

mod analysis;
mod dispatch;
mod external;
mod functions;
mod resolver;

pub use analysis::{MethodAnalysis, WholeProjectAnalysis, build_alias_groups, pointer_analysis_for_method, pointer_analysis_for_whole_project};
pub use functions::{method_func_stmts, method_param_values, method_return_values, method_return_values_with_stmts};
pub use resolver::FunctionNodeResolver;
