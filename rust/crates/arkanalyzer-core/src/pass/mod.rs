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

//! Scene IR visitor framework, ported from TypeScript `src/pass`.
//!
//! [`ScenePassMgr`] walks files, classes and methods, then [`Dispatcher`]
//! matches CFG statements and nested values. [`validators`] is the built-in
//! Scene checker on top of this walk. This is not [`crate::inference`] type
//! inference.

mod context;
mod dispatcher;
mod scene_pass_mgr;
pub mod validators;
mod visitor;

pub use context::{Args, CtxNode};
pub use dispatcher::{Dispatch, Dispatcher, MethodDispatcher, StmtTy, ValueTy, stmt_matches, value_matches};
pub use scene_pass_mgr::{ClassPassCtor, ClassSelector, DispatcherCtor, FilePassCtor, FileSelector, MethodPassCtor, MethodSelector, PassProps, ScenePassMgr, SceneProps, SelectorProps};
pub use visitor::{ClassCtx, ClassPass, FallAction, FileCtx, FilePass, MethodCtx, MethodPass, SceneCtx};
