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

use crate::registry::Registry;
use std::time::Instant;

pub const STAGE_BUILDER: &str = "builder";
pub const STAGE_BUILDER_SDK: &str = "builderSdk";
pub const STAGE_BUILDER_FILES: &str = "builderFiles";
pub const STAGE_BUILDER_BODIES: &str = "builderBodies";
pub const STAGE_INFER_TYPES: &str = "inferTypes";
pub const STAGE_INFER_TYPES_FINALIZE: &str = "inferTypesFinalize";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MemorySnapshot {
    pub rss_mb: f64,
    pub heap_used_mb: f64,
    pub heap_total_mb: f64,
}

impl MemorySnapshot {
    pub fn max(self, other: Self) -> Self {
        Self {
            rss_mb: self.rss_mb.max(other.rss_mb),
            heap_used_mb: self.heap_used_mb.max(other.heap_used_mb),
            heap_total_mb: self.heap_total_mb.max(other.heap_total_mb),
        }
    }
}

/// Live size of a `Scene`, measured by arena entries plus a coarse string estimate.
///
/// `rss_bytes` is process resident memory (what the budget in roadmap R6 uses); the other fields are
/// counts, so a report can tell "more files" apart from "wider IR" without a profiler.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryUsage {
    pub rss_bytes: u64,
    pub values: usize,
    pub stmts: usize,
    pub cfgs: usize,
    pub models: usize,
    pub strings: usize,
}

impl MemoryUsage {
    pub fn rss_mb(&self) -> f64 {
        self.rss_bytes as f64 / 1024.0 / 1024.0
    }
}

pub fn capture_memory() -> MemorySnapshot {
    let rss_mb = current_rss_bytes().map(|bytes| bytes as f64 / 1024.0 / 1024.0).unwrap_or(0.0);
    MemorySnapshot {
        rss_mb,
        heap_used_mb: 0.0,
        heap_total_mb: 0.0,
    }
}

pub fn current_rss_bytes() -> Option<u64> {
    platform_rss_bytes()
}

/// Asks the platform allocator to return free pages to the operating system.
///
/// This is a best-effort hint, meant to be called after a large release such as
/// [`Scene::dispose_all_modules`](crate::scene::Scene::dispose_all_modules). It never changes a
/// live object; the return value is the number of bytes the allocator reports as released, or
/// zero when the platform has no release hook or could not reclaim anything. On macOS this is
/// `malloc_zone_pressure_relief(NULL, 0)`; glibc Linux uses `malloc_trim(0)`. Other targets are
/// a no-op.
#[cfg(target_os = "macos")]
pub fn release_free_memory() -> usize {
    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
    }
    unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn release_free_memory() -> usize {
    unsafe extern "C" {
        fn malloc_trim(pad: usize) -> i32;
    }
    let before = current_rss_bytes().unwrap_or(0);
    let trimmed = unsafe { malloc_trim(0) };
    let after = current_rss_bytes().unwrap_or(before);
    if trimmed != 0 { before.saturating_sub(after) as usize } else { 0 }
}

#[cfg(not(any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))))]
pub fn release_free_memory() -> usize {
    0
}

/// High-water resident set of this process.
///
/// macOS reads `resident_size_max`. Linux reads `VmHWM`. This is the same quantity
/// `/usr/bin/time` reports as maximum resident set size, and it stays at the peak after
/// later frees. [`current_rss_bytes`] is the resident set at the call.
pub fn current_rss_peak_bytes() -> Option<u64> {
    platform_rss_peak_bytes()
}

#[cfg(target_os = "linux")]
fn platform_rss_bytes() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/statm").ok()?;
    let rss_pages: u64 = text.split_whitespace().nth(1)?.parse().ok()?;
    Some(rss_pages * 4096)
}

#[cfg(target_os = "macos")]
fn platform_rss_bytes() -> Option<u64> {
    #[repr(C)]
    struct MachTaskBasicInfo {
        virtual_size: u64,
        resident_size: u64,
        resident_size_max: u64,
        user_time: [i32; 2],
        system_time: [i32; 2],
        policy: i32,
        suspend_count: i32,
    }

    unsafe extern "C" {
        static mach_task_self_: u32;
        fn task_info(task: u32, flavor: u32, info: *mut i32, count: *mut u32) -> i32;
    }

    const MACH_TASK_BASIC_INFO: u32 = 20;
    let mut info = MachTaskBasicInfo {
        virtual_size: 0,
        resident_size: 0,
        resident_size_max: 0,
        user_time: [0; 2],
        system_time: [0; 2],
        policy: 0,
        suspend_count: 0,
    };
    let mut count = (std::mem::size_of::<MachTaskBasicInfo>() / std::mem::size_of::<u32>()) as u32;
    let result = unsafe { task_info(mach_task_self_, MACH_TASK_BASIC_INFO, &mut info as *mut MachTaskBasicInfo as *mut i32, &mut count) };
    if result != 0 {
        return None;
    }
    Some(info.resident_size)
}

#[cfg(target_os = "linux")]
fn platform_rss_peak_bytes() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb * 1024);
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn platform_rss_peak_bytes() -> Option<u64> {
    #[repr(C)]
    struct MachTaskBasicInfo {
        virtual_size: u64,
        resident_size: u64,
        resident_size_max: u64,
        user_time: [i32; 2],
        system_time: [i32; 2],
        policy: i32,
        suspend_count: i32,
    }

    unsafe extern "C" {
        static mach_task_self_: u32;
        fn task_info(task: u32, flavor: u32, info: *mut i32, count: *mut u32) -> i32;
    }

    const MACH_TASK_BASIC_INFO: u32 = 20;
    let mut info = MachTaskBasicInfo {
        virtual_size: 0,
        resident_size: 0,
        resident_size_max: 0,
        user_time: [0; 2],
        system_time: [0; 2],
        policy: 0,
        suspend_count: 0,
    };
    let mut count = (std::mem::size_of::<MachTaskBasicInfo>() / std::mem::size_of::<u32>()) as u32;
    let result = unsafe { task_info(mach_task_self_, MACH_TASK_BASIC_INFO, &mut info as *mut MachTaskBasicInfo as *mut i32, &mut count) };
    if result != 0 {
        return None;
    }
    Some(info.resident_size_max)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn platform_rss_bytes() -> Option<u64> {
    None
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn platform_rss_peak_bytes() -> Option<u64> {
    None
}

#[derive(Clone, Debug, Default)]
pub struct StageStatEntry {
    pub name: String,
    pub parent: Option<String>,
    pub duration_ms: f64,
    pub mem_before: MemorySnapshot,
    pub mem_peak: MemorySnapshot,
    pub mem_after: MemorySnapshot,
}

#[derive(Clone, Debug, Default)]
pub struct SignatureStatsSnapshot {
    pub label: String,
    pub formal_file: usize,
    pub formal_class: usize,
    pub formal_namespace: usize,
    pub formal_field: usize,
    pub formal_method: usize,
    pub temp_class: usize,
    pub temp_method: usize,
    pub temp_field: usize,
}

impl StageStatistics {
    pub fn detailed_timing_enabled() -> bool {
        static DETAILED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *DETAILED.get_or_init(|| std::env::var_os("ARKANALYZER_DETAIL_TIMING").is_some_and(|value| value != "0"))
    }
}

#[derive(Clone, Debug, Default)]
pub struct StageStatistics {
    enabled: bool,
    stages: Vec<StageStatEntry>,
    signature_snapshots: Vec<SignatureStatsSnapshot>,
    custom_counters: Vec<(String, u64)>,
    custom_counter_index: std::collections::HashMap<String, usize>,
    running: Vec<(String, Instant, MemorySnapshot)>,
    started: Option<Instant>,
    mem_before: MemorySnapshot,
    mem_peak: MemorySnapshot,
}

impl StageStatistics {
    pub fn new(enabled: bool) -> Self {
        Self { enabled, ..Self::default() }
    }

    #[doc(alias = "isEnabled")]
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn start(&mut self) {
        if !self.enabled {
            return;
        }
        self.started = Some(Instant::now());
        self.mem_before = capture_memory();
        self.mem_peak = self.mem_before;
    }

    pub fn start_stage(&mut self, name: &str) {
        if !self.enabled {
            return;
        }
        let unique = self.unique_name(name);
        let parent = self.running.last().map(|(name, _, _)| name.clone());
        let current = capture_memory();
        self.mem_peak = self.mem_peak.max(current);
        self.running.push((unique, Instant::now(), current));
        let _ = parent;
    }

    pub fn end_stage(&mut self) {
        if !self.enabled {
            return;
        }
        let Some((name, started, mem_before)) = self.running.pop() else {
            return;
        };
        let parent = self.running.last().map(|(name, _, _)| name.clone());
        let mem_after = capture_memory();
        self.mem_peak = self.mem_peak.max(mem_after);
        self.stages.push(StageStatEntry {
            name,
            parent,
            duration_ms: started.elapsed().as_secs_f64() * 1000.0,
            mem_before,
            mem_peak: mem_before.max(mem_after),
            mem_after,
        });
    }

    pub fn count(&mut self, key: &str, delta: u64) {
        if !self.enabled {
            return;
        }
        if let Some(&index) = self.custom_counter_index.get(key) {
            self.custom_counters[index].1 += delta;
            return;
        }
        self.custom_counter_index.insert(key.to_string(), self.custom_counters.len());
        self.custom_counters.push((key.to_string(), delta));
    }

    pub fn record_signature_stats(&mut self, label: &str, registry: &Registry) {
        if !self.enabled {
            return;
        }
        self.signature_snapshots.push(SignatureStatsSnapshot {
            label: label.to_string(),
            formal_file: registry.file_sig_canonicalizer.size(),
            formal_class: registry.class_sig_canonicalizer.size(),
            formal_namespace: registry.namespace_sig_canonicalizer.size(),
            formal_field: registry.field_sig_canonicalizer.size(),
            formal_method: registry.method_sig_canonicalizer.size(),
            temp_class: registry.temp_class_sig_canonicalizer.len(),
            temp_method: registry.temp_method_sig_canonicalizer.len(),
            temp_field: registry.temp_field_sig_canonicalizer.len(),
        });
    }

    #[doc(alias = "getStages")]
    pub fn get_stages(&self) -> &[StageStatEntry] {
        &self.stages
    }

    #[doc(alias = "getSignatureSnapshots")]
    pub fn get_signature_snapshots(&self) -> &[SignatureStatsSnapshot] {
        &self.signature_snapshots
    }

    #[doc(alias = "getCustomCounters")]
    pub fn get_custom_counters(&self) -> &[(String, u64)] {
        &self.custom_counters
    }

    pub fn total_duration_ms(&self) -> f64 {
        self.started.map(|started| started.elapsed().as_secs_f64() * 1000.0).unwrap_or(0.0)
    }

    pub fn report_json(&self) -> String {
        let stages: Vec<String> = self
            .stages
            .iter()
            .map(|stage| {
                format!(
                    "{{\"name\":\"{}\",\"parent\":{},\"durationMs\":{:.3},\"rssBeforeMb\":{:.3},\"rssAfterMb\":{:.3},\"rssPeakMb\":{:.3}}}",
                    stage.name,
                    match &stage.parent {
                        Some(parent) => format!("\"{parent}\""),
                        None => "null".to_string(),
                    },
                    stage.duration_ms,
                    stage.mem_before.rss_mb,
                    stage.mem_after.rss_mb,
                    stage.mem_peak.rss_mb
                )
            })
            .collect();
        let counters: Vec<String> = self.custom_counters.iter().map(|(name, value)| format!("{{\"name\":\"{name}\",\"value\":{value}}}")).collect();
        format!(
            "{{\"totalMs\":{:.3},\"peakRssMb\":{:.3},\"stages\":[{}],\"counters\":[{}]}}",
            self.total_duration_ms(),
            self.mem_peak.rss_mb,
            stages.join(","),
            counters.join(",")
        )
    }

    pub fn report_text(&self) -> String {
        let mut out = String::from("ArkAnalyzer Stage Statistics Report\n");
        out.push_str(&format!("total: {:.1} ms, peak rss: {:.1} MB\n", self.total_duration_ms(), self.mem_peak.rss_mb));
        for stage in &self.stages {
            let indent = if stage.parent.is_some() { "  " } else { "" };
            out.push_str(&format!(
                "{indent}{}: {:.1} ms (rss {:.1} -> {:.1} MB)\n",
                stage.name, stage.duration_ms, stage.mem_before.rss_mb, stage.mem_after.rss_mb
            ));
        }
        for snapshot in &self.signature_snapshots {
            out.push_str(&format!(
                "signatures[{}]: file={} class={} ns={} field={} method={} temp(class/method/field)={}/{}/{}\n",
                snapshot.label,
                snapshot.formal_file,
                snapshot.formal_class,
                snapshot.formal_namespace,
                snapshot.formal_field,
                snapshot.formal_method,
                snapshot.temp_class,
                snapshot.temp_method,
                snapshot.temp_field
            ));
        }
        for (name, value) in &self.custom_counters {
            out.push_str(&format!("counter {name} = {value}\n"));
        }
        out
    }

    fn unique_name(&self, name: &str) -> String {
        let used = self.running.iter().filter(|(running, _, _)| running == name).count() + self.stages.iter().filter(|stage| stage.name == name).count();
        if used == 0 { name.to_string() } else { format!("{name}#{}", used + 1) }
    }
}
