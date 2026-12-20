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

use crate::base::ids::{StmtId, ValueId};
use crate::dfx::logger::Logger;
use crate::model::ark_class::ArkClass;
use crate::model::ark_file::ArkFile;
use crate::model::ark_method::ArkMethod;
use crate::pass::visitor::{ClassCtx, FileCtx, MethodCtx};
use crate::scene::Scene;
use indexmap::IndexMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SummaryLevel {
    Info = 0,
    Warn = 1,
    Error = 2,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SummaryMsg {
    pub level: SummaryLevel,
    pub msg: String,
}

impl SummaryMsg {
    pub fn new(level: SummaryLevel, msg: impl Into<String>) -> Self {
        Self { level, msg: msg.into() }
    }
}

pub trait SummaryReporter {
    fn info(&mut self, msg: &str);
    fn warn(&mut self, msg: &str);
    fn error(&mut self, msg: &str);
}

#[derive(Clone, Debug, Default)]
pub struct MethodSummary {
    pub values: IndexMap<ValueId, Vec<SummaryMsg>>,
    pub stmts: IndexMap<StmtId, Vec<SummaryMsg>>,
    pub msg_list: Vec<SummaryMsg>,
}

impl MethodSummary {
    pub fn submit(&mut self, msg: SummaryMsg) {
        self.msg_list.push(msg);
    }

    pub fn submit_value(&mut self, value: ValueId, msg: SummaryMsg) {
        self.values.entry(value).or_default().push(msg);
    }

    pub fn submit_stmt(&mut self, stmt: StmtId, msg: SummaryMsg) {
        Logger::new("Validator").info(&format!("submit {{\"level\":{},\"msg\":\"{}\"}}", msg.level as u8, msg.msg));
        self.stmts.entry(stmt).or_default().push(msg);
    }
}

#[derive(Clone, Debug, Default)]
pub struct ClassSummary {
    pub methods: IndexMap<u32, MethodSummary>,
    pub msg_list: Vec<SummaryMsg>,
}

impl ClassSummary {
    pub fn submit(&mut self, msg: SummaryMsg) {
        self.msg_list.push(msg);
    }
}

#[derive(Clone, Debug, Default)]
pub struct FileSummary {
    pub classes: IndexMap<i32, ClassSummary>,
    pub msg_list: Vec<SummaryMsg>,
}

impl FileSummary {
    pub fn submit(&mut self, msg: SummaryMsg) {
        self.msg_list.push(msg);
    }
}

#[derive(Clone, Debug, Default)]
pub struct SceneSummary {
    pub files: IndexMap<i32, FileSummary>,
}

impl SceneSummary {
    pub fn is_ok(&self) -> bool {
        self.files.is_empty()
    }

    pub fn dump_to_log(&self, scene: &Scene, level: SummaryLevel) {
        let logger = Logger::new("Validator");
        logger.info("scene summary");
        for (&file_id, file_summary) in &self.files {
            let file_name = scene.get_file(file_id).map(|file| file.get_name(&scene.registry)).unwrap_or_default();
            logger.info(&format!("file {file_name} msg {}", filtered_msgs(&file_summary.msg_list, level)));
            for (&class_id, class_summary) in &file_summary.classes {
                dump_class(scene, class_id, class_summary, level, &logger);
            }
        }
    }
}

fn dump_class(scene: &Scene, class_id: i32, class_summary: &ClassSummary, level: SummaryLevel, logger: &Logger) {
    let class_name = scene.get_class(class_id).map(|class| class.get_name(&scene.registry)).unwrap_or_default();
    logger.info(&format!("class {class_name} msg {}", filtered_msgs(&class_summary.msg_list, level)));
    for (&method_id, method_summary) in &class_summary.methods {
        let method_name = scene.get_method(method_id).map(|method| method.get_name(&scene.registry)).unwrap_or_default();
        logger.info(&format!("method {method_name} msg {}", filtered_msgs(&method_summary.msg_list, level)));
        for (stmt, msgs) in &method_summary.stmts {
            logger.info(&format!("stmt {} {}", stmt.get(), filtered_msgs(msgs, level)));
        }
        for (value, msgs) in &method_summary.values {
            logger.info(&format!("value {} {}", value.get(), filtered_msgs(msgs, level)));
        }
    }
}

fn filtered_msgs(msgs: &[SummaryMsg], level: SummaryLevel) -> String {
    let kept: Vec<&SummaryMsg> = msgs.iter().filter(|msg| msg.level >= level).collect();
    format!("{kept:?}")
}

fn scene_summary_mut(ctx_root: &crate::pass::visitor::SceneCtx) -> std::cell::RefMut<'_, SceneSummary> {
    if !ctx_root.contains::<SceneSummary>() {
        ctx_root.set(SceneSummary::default());
    }
    ctx_root.get_mut::<SceneSummary>().expect("SceneSummary inserted")
}

pub fn with_file_summary<R>(ctx: &FileCtx, file: &ArkFile, f: impl FnOnce(&mut FileSummary) -> R) -> R {
    let root = ctx.root();
    let mut scene = scene_summary_mut(&root);
    f(scene.files.entry(file.get_id()).or_default())
}

pub fn with_class_summary<R>(ctx: &ClassCtx, class: &ArkClass, f: impl FnOnce(&mut ClassSummary) -> R) -> R {
    let root = ctx.root();
    let mut scene = scene_summary_mut(&root);
    f(scene.files.entry(class.declaring_file_id).or_default().classes.entry(class.class_sig_id).or_default())
}

pub fn with_method_summary<R>(ctx: &MethodCtx, scene_ref: &Scene, method: &ArkMethod, f: impl FnOnce(&mut MethodSummary) -> R) -> R {
    let class = method.get_declaring_ark_class(&scene_ref.registry);
    let file_id = class.as_ref().map(|class| class.declaring_file_id).unwrap_or(-1);
    let class_id = method.declaring_class_id;
    let method_id = method.get_method_sig_id().unwrap_or(0);
    let root = ctx.root();
    {
        let mut scene = scene_summary_mut(&root);
        scene.files.entry(file_id).or_default().classes.entry(class_id).or_default().methods.entry(method_id).or_default();
    }
    let mut scene = scene_summary_mut(&root);
    f(scene
        .files
        .get_mut(&file_id)
        .expect("file summary")
        .classes
        .get_mut(&class_id)
        .expect("class summary")
        .methods
        .get_mut(&method_id)
        .expect("method summary"))
}

pub struct MethodReporter<'a> {
    ctx: &'a MethodCtx,
    scene: &'a Scene,
    method: &'a ArkMethod,
    stmt: Option<StmtId>,
    value: Option<ValueId>,
}

impl<'a> MethodReporter<'a> {
    pub fn for_method(ctx: &'a MethodCtx, scene: &'a Scene, method: &'a ArkMethod) -> Self {
        Self {
            ctx,
            scene,
            method,
            stmt: None,
            value: None,
        }
    }

    pub fn for_stmt(ctx: &'a MethodCtx, scene: &'a Scene, method: &'a ArkMethod, stmt: StmtId) -> Self {
        Self {
            ctx,
            scene,
            method,
            stmt: Some(stmt),
            value: None,
        }
    }

    pub fn for_value(ctx: &'a MethodCtx, scene: &'a Scene, method: &'a ArkMethod, value: ValueId) -> Self {
        Self {
            ctx,
            scene,
            method,
            stmt: None,
            value: Some(value),
        }
    }

    fn submit(&mut self, level: SummaryLevel, msg: &str) {
        let message = SummaryMsg::new(level, msg);
        with_method_summary(self.ctx, self.scene, self.method, |summary| {
            if let Some(stmt) = self.stmt {
                summary.submit_stmt(stmt, message);
            } else if let Some(value) = self.value {
                summary.submit_value(value, message);
            } else {
                summary.submit(message);
            }
        });
    }
}

impl SummaryReporter for MethodReporter<'_> {
    fn info(&mut self, msg: &str) {
        self.submit(SummaryLevel::Info, msg);
    }

    fn warn(&mut self, msg: &str) {
        self.submit(SummaryLevel::Warn, msg);
    }

    fn error(&mut self, msg: &str) {
        self.submit(SummaryLevel::Error, msg);
    }
}

pub struct ClassReporter<'a> {
    ctx: &'a ClassCtx,
    class: &'a ArkClass,
}

impl<'a> ClassReporter<'a> {
    pub fn new(ctx: &'a ClassCtx, class: &'a ArkClass) -> Self {
        Self { ctx, class }
    }

    fn submit(&mut self, level: SummaryLevel, msg: &str) {
        with_class_summary(self.ctx, self.class, |summary| summary.submit(SummaryMsg::new(level, msg)));
    }
}

impl SummaryReporter for ClassReporter<'_> {
    fn info(&mut self, msg: &str) {
        self.submit(SummaryLevel::Info, msg);
    }

    fn warn(&mut self, msg: &str) {
        self.submit(SummaryLevel::Warn, msg);
    }

    fn error(&mut self, msg: &str) {
        self.submit(SummaryLevel::Error, msg);
    }
}

pub struct FileReporter<'a> {
    ctx: &'a FileCtx,
    file: &'a ArkFile,
}

impl<'a> FileReporter<'a> {
    pub fn new(ctx: &'a FileCtx, file: &'a ArkFile) -> Self {
        Self { ctx, file }
    }

    fn submit(&mut self, level: SummaryLevel, msg: &str) {
        with_file_summary(self.ctx, self.file, |summary| summary.submit(SummaryMsg::new(level, msg)));
    }
}

impl SummaryReporter for FileReporter<'_> {
    fn info(&mut self, msg: &str) {
        self.submit(SummaryLevel::Info, msg);
    }

    fn warn(&mut self, msg: &str) {
        self.submit(SummaryLevel::Warn, msg);
    }

    fn error(&mut self, msg: &str) {
        self.submit(SummaryLevel::Error, msg);
    }
}
