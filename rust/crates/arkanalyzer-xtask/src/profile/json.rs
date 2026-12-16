//! Number fields from the scene report and a repository baseline.

use serde_json::Value;

pub(super) fn f64_field(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(|item| {
        item.as_f64()
            .or_else(|| item.as_u64().map(|number| number as f64))
            .or_else(|| item.as_i64().map(|number| number as f64))
    })
}

pub(super) fn u64_field(value: &Value, key: &str) -> Option<u64> {
    value
        .get(key)
        .and_then(|item| item.as_u64().or_else(|| item.as_i64().filter(|number| *number >= 0).map(|number| number as u64)))
}
