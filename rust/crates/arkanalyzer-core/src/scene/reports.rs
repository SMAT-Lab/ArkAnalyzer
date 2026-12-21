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

use super::Scene;

#[derive(Clone, Debug)]
pub struct ParseDiagnosticRecord {
    pub file_path: String,
    pub start: u32,
    pub end: u32,
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct ModuleBuildOptions {
    pub dispose_modules: bool,
    pub memory_budget_bytes: Option<u64>,
    pub evict_at: f32,
}

impl Default for ModuleBuildOptions {
    fn default() -> Self {
        Self {
            dispose_modules: false,
            memory_budget_bytes: None,
            evict_at: 0.8,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ModuleBuildStats {
    pub module_id: i32,
    pub module_name: String,
    pub files_built: usize,
    pub files_disposed: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BudgetOutcome {
    #[default]
    Within,
    Evicted(usize),
    Exceeded,
}

#[derive(Clone, Debug, Default)]
pub struct ModuleBuildReport {
    pub module_id: i32,
    pub module_name: String,
    pub files_built: usize,
    pub files_disposed: usize,
    pub ir_released: usize,
    pub values: usize,
    pub stmts: usize,
    pub cfgs: usize,
    pub models: usize,
    pub rss_bytes: u64,
    pub budget_outcome: BudgetOutcome,
    pub elapsed_ms: f64,
    pub peak_rss_bytes: u64,
}

#[derive(Clone, Debug, Default)]
pub struct SceneBuildReport {
    pub modules: usize,
    pub skipped_modules: usize,
    pub files_built: usize,
    pub files_disposed: usize,
    pub ir_released: usize,
    pub baseline_rss_bytes: u64,
    pub peak_rss_bytes: u64,
    pub budget_bytes: Option<u64>,
    pub budget_outcome: BudgetOutcome,
    pub per_module: Vec<ModuleBuildReport>,
    pub elapsed_ms: f64,
    pub live: crate::dfx::statistics::MemoryUsage,
}

impl Scene {
    /// Returns the stage statistics report, or `None` when statistics are disabled.
    pub fn statistics_report(&self) -> Option<String> {
        if !self.statistics.is_enabled() {
            return None;
        }
        let mut report = self.statistics.report_text();
        let usage = self.memory_usage();
        report.push_str(&format!(
            "memory: rss {:.1} MB, values {}, stmts {}, cfgs {}, models {}, strings ~{} B\n",
            usage.rss_mb(),
            usage.values,
            usage.stmts,
            usage.cfgs,
            usage.models,
            usage.strings
        ));
        Some(report)
    }

    /// Breaks the live scene into per-object byte rows.
    ///
    /// The rows are the objects still reachable at this call. `rss_peak_bytes` is the process
    /// high-water mark, which stays up after frees, so a large peak with a smaller row sum is
    /// memory that is no longer a live object.
    pub fn memory_objects(&self) -> crate::scene::memory_objects::MemoryObjects {
        crate::scene::memory_objects::collect(self)
    }

    /// Returns the live size of the scene: process RSS plus arena and model counts.
    ///
    /// `strings` is a coarse estimate (sum of class and method name lengths), which is enough to
    /// spot name bloat without walking every field and type.
    pub fn memory_usage(&self) -> crate::dfx::statistics::MemoryUsage {
        let mut models = 0usize;
        let mut strings = 0usize;
        for id in 0..self.registry.class_sig_canonicalizer.size() {
            if let Some(class) = self.registry.class_sig_canonicalizer.get_live_model(id) {
                models += 1;
                strings += class.get_signature(&self.registry).class_name.len();
            }
        }
        for id in 0..self.registry.method_sig_canonicalizer.size() {
            if let Some(method) = self.registry.method_sig_canonicalizer.get_live_model(id) {
                models += 1;
                strings += method.get_signature(&self.registry).map(|signature| signature.method_sub_signature.method_name.len()).unwrap_or(0);
            }
        }
        for id in 0..self.registry.file_sig_canonicalizer.size() {
            if self.registry.file_sig_canonicalizer.get_live_model(id).is_some() {
                models += 1;
            }
        }
        for id in 0..self.registry.field_sig_canonicalizer.size() {
            if self.registry.field_sig_canonicalizer.get_live_model(id).is_some() {
                models += 1;
            }
        }
        for id in 0..self.registry.namespace_sig_canonicalizer.size() {
            if self.registry.namespace_sig_canonicalizer.get_live_model(id).is_some() {
                models += 1;
            }
        }
        crate::dfx::statistics::MemoryUsage {
            rss_bytes: crate::dfx::statistics::current_rss_bytes().unwrap_or(0),
            values: self.ir_arena.values.len(),
            stmts: self.ir_arena.stmts.len(),
            cfgs: self.cfgs.len().saturating_sub(self.released_cfg_slots),
            models,
            strings,
        }
    }
}
