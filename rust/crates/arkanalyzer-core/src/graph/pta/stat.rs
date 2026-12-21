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

//! Statistics for the pointer analysis.
//!
//! Ported from `src/callgraph/common/Statistics.ts` (`PTAStat` and `PAGStat`). Memory usage
//! counters are reported as 0.0 because Rust has no `process.memoryUsage()` equivalent here.

use std::time::Instant;

const LABEL_WIDTH: usize = 55;

#[derive(Debug, Default)]
pub struct PtaStat {
    pub processed_addr: usize,
    pub processed_copy: usize,
    pub processed_load: usize,
    pub processed_write: usize,
    pub processed_this: usize,
    pub real_write: usize,
    pub real_load: usize,
    pub unhandled_fun: usize,
    pub total_values_in_visited_func: usize,
    pub infered_unknown_value: usize,
    pub infered_diff_type_value: usize,
    pub iter_times: usize,
    pub total_time_ms: u128,
    started_at: Option<Instant>,
}

impl PtaStat {
    pub fn start(&mut self) {
        self.started_at = Some(Instant::now());
    }

    pub fn end(&mut self) {
        if let Some(started) = self.started_at {
            self.total_time_ms = started.elapsed().as_millis();
        }
    }

    pub fn total_time_seconds(&self) -> f64 {
        self.total_time_ms as f64 / 1000.0
    }

    #[doc(alias = "getStat")]
    pub fn get_stat(&self) -> String {
        let title = " Pointer Analysis Statistics ";
        let padding = "=".repeat(LABEL_WIDTH.saturating_sub(title.len()) / 2);
        let mut out = String::new();
        out.push_str(&format!("{padding}{title}{padding}\n"));
        out.push_str(&row("Processed address", self.processed_addr));
        out.push_str(&row("Processed copy", self.processed_copy));
        out.push_str(&row("Processed load", self.processed_load));
        out.push_str(&row("Processed write", self.processed_write));
        out.push_str(&row("Real write", self.real_write));
        out.push_str(&row("Real load", self.real_load));
        out.push_str(&row("Processed This", self.processed_this));
        out.push_str(&row("Unhandled function", self.unhandled_fun));
        out.push_str(&row("Total values in visited function", self.total_values_in_visited_func));
        out.push_str(&format!(
            "{}{}+{}\n",
            "Infered Value unknown+different type".to_string() + &" ".repeat(LABEL_WIDTH - "Infered Value unknown+different type".len()),
            self.infered_unknown_value,
            self.infered_diff_type_value
        ));
        out.push_str(&row("Total Time", format!("{} S", self.total_time_seconds())));
        out.push_str(&row("Total iterator Times", self.iter_times));
        out.push_str(&row("RSS used", format!("{:.3} Mb", 0.0)));
        out.push_str(&format!("{}{:.3} Mb", "Heap used".to_string() + &" ".repeat(LABEL_WIDTH - "Heap used".len()), 0.0));
        out
    }
}

#[derive(Debug, Default)]
pub struct PagStat {
    pub num_dynamic_call: usize,
    pub num_total_function: usize,
    pub num_total_node: usize,
}

impl PagStat {
    #[doc(alias = "getStat")]
    pub fn get_stat(&self) -> String {
        let title = " PAG Statistics ";
        let padding = "=".repeat(LABEL_WIDTH.saturating_sub(title.len()) / 2);
        let mut out = String::new();
        out.push_str(&format!("{padding}{title}{padding}\n"));
        out.push_str(&row("PAG Dynamic call", self.num_dynamic_call));
        out.push_str(&row("Total function handled", self.num_total_function));
        out.push_str(&row("Total PAG Nodes", self.num_total_node));
        out
    }
}

fn row(label: &str, value: impl std::fmt::Display) -> String {
    format!("{}{}\n", label.to_string() + &" ".repeat(LABEL_WIDTH - label.len()), value)
}

#[cfg(test)]
mod tests {
    use super::{PagStat, PtaStat};

    #[test]
    fn pta_stat_renders_every_counted_bucket() {
        let mut stat = PtaStat {
            processed_addr: 2,
            processed_copy: 3,
            processed_load: 4,
            processed_write: 5,
            processed_this: 6,
            real_write: 7,
            real_load: 8,
            unhandled_fun: 9,
            total_values_in_visited_func: 10,
            infered_unknown_value: 11,
            infered_diff_type_value: 12,
            iter_times: 13,
            ..PtaStat::default()
        };
        stat.start();
        stat.end();
        let text = stat.get_stat();
        assert!(text.starts_with("============= Pointer Analysis Statistics ============="), "{text}");
        for (label, value) in [
            ("Processed address", "2"),
            ("Processed copy", "3"),
            ("Processed load", "4"),
            ("Processed write", "5"),
            ("Real write", "7"),
            ("Real load", "8"),
            ("Processed This", "6"),
            ("Unhandled function", "9"),
            ("Total values in visited function", "10"),
            ("Total iterator Times", "13"),
        ] {
            let padded = format!("{}{}{}", label, " ".repeat(55 - label.len()), value);
            assert!(text.contains(&padded), "{padded}");
        }
        assert!(text.contains("11+12"));
        assert!(text.contains(" S"));
        assert!(text.contains("0.000 Mb"));
    }

    #[test]
    fn pag_stat_renders_three_counters() {
        let stat = PagStat {
            num_dynamic_call: 1,
            num_total_function: 2,
            num_total_node: 3,
        };
        let text = stat.get_stat();
        assert!(text.starts_with("=================== PAG Statistics ==================="), "{text}");
        assert!(text.contains("PAG Dynamic call"));
        assert!(text.contains("Total function handled"));
        assert!(text.contains("Total PAG Nodes"));
    }
}
