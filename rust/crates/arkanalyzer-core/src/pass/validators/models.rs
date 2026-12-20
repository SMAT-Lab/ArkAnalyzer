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

use super::summary::{ClassReporter, FileReporter, MethodReporter, SummaryReporter};
use crate::model::ark_class::ArkClass;
use crate::model::ark_file::ArkFile;
use crate::model::ark_method::ArkMethod;
use crate::pass::visitor::{ClassCtx, ClassPass, FallAction, FileCtx, FilePass, MethodCtx, MethodPass};
use crate::scene::Scene;

pub struct ArkFileValidator;

impl FilePass for ArkFileValidator {
    fn run(&mut self, _scene: &Scene, file: &ArkFile, ctx: &FileCtx) -> FallAction {
        let mut reporter = FileReporter::new(ctx, file);
        validate_file(file, &mut reporter);
        FallAction::Continue
    }
}

pub struct ArkClassValidator;

impl ClassPass for ArkClassValidator {
    fn run(&mut self, _scene: &Scene, class: &ArkClass, ctx: &ClassCtx) -> FallAction {
        let mut reporter = ClassReporter::new(ctx, class);
        validate_class(class, &mut reporter);
        FallAction::Continue
    }
}

pub struct ArkMethodValidator;

impl MethodPass for ArkMethodValidator {
    fn run(&mut self, scene: &Scene, method: &ArkMethod, ctx: &MethodCtx) -> FallAction {
        let mut reporter = MethodReporter::for_method(ctx, scene, method);
        validate_method(scene, method, &mut reporter);
        FallAction::Continue
    }
}

fn validate_file(_file: &ArkFile, _ctx: &mut dyn SummaryReporter) {}

fn validate_class(class: &ArkClass, ctx: &mut dyn SummaryReporter) {
    if class.declaring_file_id < 0 {
        ctx.error("code: -1 msg: declaringFileID is undefined.");
    }
}

fn validate_method(scene: &Scene, method: &ArkMethod, ctx: &mut dyn SummaryReporter) {
    let declare_signatures = method.get_declare_signatures(&scene.registry);
    let declare_positions = method.declare_origin_full_positions.as_ref();
    let signature = method.get_implementation_signature(&scene.registry);
    let origin = method.impl_origin_full_position;
    if declare_signatures.is_none() && signature.is_none() {
        ctx.error("code: -6 msg: declareSignatures and methodSignature are both undefined.");
        return;
    }
    if declare_signatures.is_none() != declare_positions.is_none() || declare_signatures.as_ref().zip(declare_positions).is_some_and(|(sigs, pos)| sigs.len() != pos.len()) {
        ctx.error("code: -7 msg: declareSignatures and declareOriginFullPositions are not matched.");
        return;
    }
    if signature.is_none() != origin.is_none() {
        ctx.error("code: -7 msg: methodSignature and originFullPosition are not matched.");
        return;
    }
    if method.declaring_class_id < 0 {
        ctx.error("code: -1 msg: declaringClassID is undefined.");
    }
}
