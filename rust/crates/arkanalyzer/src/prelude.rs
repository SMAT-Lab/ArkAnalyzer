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

//! Common imports for ArkAnalyzer applications.

pub use crate::error::{ArkError, Result};

pub use crate::api::cfg::{BasicBlock, Cfg};
pub use crate::api::config::{SceneConfig, SceneOptions, build_scene_config_from_project};
pub use crate::api::model::{ArkClass, ArkField, ArkFile, ArkMethod, ArkNamespace};
pub use crate::api::save::{DumpFormat, dump_file, dump_project};
pub use crate::api::scene::{Scene, dump_project_dot, dump_project_text, file_count, load_scene_config, project_file_names, try_build_scene_from_project_dir};
pub use crate::api::signature::{ClassSignature, FieldSignature, FileSignature, MethodSignature, MethodSubSignature, NamespaceSignature};
pub use crate::api::types::{TypeData, type_to_string};
pub use crate::{dump_file_to_dot, dump_file_to_ir, dump_file_to_json, dump_scene_to_json};
