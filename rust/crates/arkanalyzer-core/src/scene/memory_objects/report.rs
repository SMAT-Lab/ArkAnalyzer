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

use super::model::MemoryObjects;
use crate::base::ir::Stmt;
use crate::base::r#type::TypeData;
use crate::graph::cfg::Cfg;
use crate::model::ark_class::ArkClass;
use crate::model::ark_method::ArkMethod;
use std::mem::size_of;

pub(super) fn mb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1_048_576.0)
}

fn pct(part: u64, whole: u64) -> f64 {
    if whole == 0 { 0.0 } else { 100.0 * part as f64 / whole as f64 }
}

pub(super) fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

impl MemoryObjects {
    /// Text table. Percentages use the process peak so a 7 GB high-water mark is the denominator.
    pub fn report_text(&self) -> String {
        let peak = self.rss_peak_bytes.max(self.rss_bytes);
        let now = self.rss_bytes;
        let accounted = self.accounted_bytes();
        let mut out = String::new();
        Self::report_rss_summary(&mut out, peak, now, accounted);
        Self::report_sizeof_table(self, &mut out);
        out.push_str("object                  count     slab MB   heap MB  total MB   % peak\n");
        Self::report_object_rows(&mut out, &self.rows, peak);
        if !self.archived_rows.is_empty() {
            out.push('\n');
            out.push_str(&format!(
                "archived bindings (durable by-id lookup; outside the live rows above, archived total {} MB)\n",
                mb(self.archived_bytes())
            ));
            out.push_str("object                  count     slab MB   heap MB  total MB   % peak\n");
            Self::report_object_rows(&mut out, &self.archived_rows, peak);
        }
        if self.invoke_count > 0 || !self.value_mix.is_empty() {
            Self::report_value_mix(self, &mut out);
        }
        if !self.vec_holes.is_empty() {
            Self::report_vec_holes(self, &mut out);
        }
        if !self.notes.is_empty() {
            Self::report_notes(self, &mut out);
        }
        out
    }

    fn report_rss_summary(out: &mut String, peak: u64, now: u64, accounted: u64) {
        out.push_str("memory objects (live at end of infer; percentages are of rss peak; slab includes unused Vec capacity)\n");
        out.push_str(&format!(
            "rss peak {} MB    rss now {} MB    classified {} MB ({:.1}% of peak, {:.1}% of now)\n",
            mb(peak),
            mb(now),
            mb(accounted),
            pct(accounted, peak),
            pct(accounted, now)
        ));
        let above_live = peak.saturating_sub(now);
        if above_live > 0 {
            out.push_str(&format!("freed since peak {} MB (still inside rss peak; these rows do not contain it)\n", mb(above_live)));
        }
        match now.cmp(&accounted) {
            std::cmp::Ordering::Greater => out.push_str(&format!(
                "live outside these rows {} MB (binary, allocator headers, string spare capacity, pages not returned)\n",
                mb(now - accounted)
            )),
            std::cmp::Ordering::Less => out.push_str(&format!("classified {} MB above rss now (hash-table estimate is high, or a buffer is shared)\n", mb(accounted - now))),
            std::cmp::Ordering::Equal => {}
        }
    }

    fn report_sizeof_table(objects: &MemoryObjects, out: &mut String) {
        out.push_str(&format!(
            "sizeof  ValueData {}  LocalData {}  InvokeExprData {}  MethodSignature {}  Stmt {}  TypeData {}  ArkMethod {}  ArkClass {}  Cfg {}  BasicBlock {}\n",
            objects.value_sizeof,
            objects.local_sizeof,
            objects.invoke_sizeof,
            objects.method_signature_sizeof,
            size_of::<Stmt>(),
            size_of::<TypeData>(),
            size_of::<ArkMethod>(),
            size_of::<ArkClass>(),
            size_of::<Cfg>(),
            size_of::<crate::graph::cfg::BasicBlock>(),
        ));
    }

    fn report_object_rows(out: &mut String, rows: &[super::model::ObjectMemory], peak: u64) {
        for row in rows {
            let total = row.slab_bytes.saturating_add(row.heap_bytes);
            out.push_str(&format!(
                "{:<22} {:>10} {:>10} {:>10} {:>10} {:>8.1}\n",
                row.name,
                grouped(row.count),
                mb(row.slab_bytes),
                mb(row.heap_bytes),
                mb(total),
                pct(total, peak)
            ));
        }
    }

    fn report_value_mix(objects: &MemoryObjects, out: &mut String) {
        let values = objects.rows.iter().find(|row| row.name == "ir.values").map(|row| row.count).unwrap_or(0);
        let non_invoke = values.saturating_sub(objects.invoke_count);
        let extra = non_invoke * objects.value_sizeof.saturating_sub(objects.local_sizeof) as u64;
        out.push('\n');
        out.push_str(&format!(
        "ValueData is {} B. InvokeExprData is {} B and lives in a Box, so ir.values heap includes that allocation once per invoke. Method signatures are sig.method and sig.method.temp ({} B each).\n",
        objects.value_sizeof, objects.invoke_sizeof, objects.method_signature_sizeof
    ));
        out.push_str(&format!(
            "{} invokes. {} non-invoke values use the {} B slot, {} MB above a LocalData-sized value.\n",
            grouped(objects.invoke_count),
            grouped(non_invoke),
            objects.value_sizeof,
            mb(extra)
        ));
        out.push_str("value mix (counts only; every slot is the ValueData width)\n");
        for entry in &objects.value_mix {
            out.push_str(&format!("  {:<20} {:>10} {:>6.1}%\n", entry.name, grouped(entry.count), pct(entry.count, values)));
        }
    }

    fn report_vec_holes(objects: &MemoryObjects, out: &mut String) {
        out.push('\n');
        out.push_str("vec holes (tail = capacity - len; hole% = tail/capacity; exact = input length known, phase = fixed after build, open = still grows)\n");
        out.push_str("name                      vecs          len          cap   spare MB   hole%  bound\n");
        for hole in &objects.vec_holes {
            out.push_str(&format!(
                "{:<22} {:>10} {:>12} {:>12} {:>10} {:>7.1}  {}\n",
                hole.name,
                grouped(hole.vecs),
                grouped(hole.len),
                grouped(hole.capacity),
                mb(hole.spare_bytes),
                pct(hole.capacity.saturating_sub(hole.len), hole.capacity),
                hole.bound.label()
            ));
        }
    }

    fn report_notes(objects: &MemoryObjects, out: &mut String) {
        out.push('\n');
        for note in &objects.notes {
            out.push_str(note);
            out.push('\n');
        }
    }

    /// Same rows as [`Self::report_text`], for `--report` JSON.
    pub fn json(&self) -> serde_json::Value {
        let rows: Vec<serde_json::Value> = self
            .rows
            .iter()
            .map(|row| {
                serde_json::json!({
                    "name": row.name,
                    "count": row.count,
                    "slabBytes": row.slab_bytes,
                    "heapBytes": row.heap_bytes,
                })
            })
            .collect();
        let value_mix: Vec<serde_json::Value> = self.value_mix.iter().map(|entry| serde_json::json!({ "name": entry.name, "count": entry.count })).collect();
        serde_json::json!({
            "rssBytes": self.rss_bytes,
            "rssPeakBytes": self.rss_peak_bytes,
            "accountedBytes": self.accounted_bytes(),
            "sizeof": {
                "valueData": self.value_sizeof,
                "localData": self.local_sizeof,
                "invokeExprData": self.invoke_sizeof,
                "methodSignature": self.method_signature_sizeof,
                "stmt": size_of::<Stmt>(),
                "typeData": size_of::<TypeData>(),
                "arkMethod": size_of::<ArkMethod>(),
                "arkClass": size_of::<ArkClass>(),
                "cfg": size_of::<Cfg>(),
            },
            "invokeCount": self.invoke_count,
            "rows": rows,
            "archivedBytes": self.archived_bytes(),
            "archivedRows": self.archived_rows.iter().map(|row| serde_json::json!({
                "name": row.name,
                "count": row.count,
                "slabBytes": row.slab_bytes,
                "heapBytes": row.heap_bytes,
            })).collect::<Vec<_>>(),
            "valueMix": value_mix,
            "vecHoles": self.vec_holes.iter().map(|hole| serde_json::json!({
                "name": hole.name,
                "vecs": hole.vecs,
                "len": hole.len,
                "capacity": hole.capacity,
                "spareBytes": hole.spare_bytes,
                "bound": hole.bound.label(),
            })).collect::<Vec<_>>(),
            "notes": self.notes,
        })
    }
}
