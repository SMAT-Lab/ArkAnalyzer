use std::cell::{Cell, RefCell};

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static COUNTERS: RefCell<Vec<(&'static str, u64)>> = const { RefCell::new(Vec::new()) };
}

pub fn set_enabled(enabled: bool) {
    ENABLED.with(|flag| flag.set(enabled));
    if !enabled {
        COUNTERS.with(|counters| counters.borrow_mut().clear());
    }
}

pub fn add(name: &'static str, nanos: u64) {
    if !ENABLED.with(Cell::get) {
        return;
    }
    COUNTERS.with(|counters| counters.borrow_mut().push((name, nanos)));
}

pub fn take() -> Vec<(&'static str, u64)> {
    let samples = COUNTERS.with(|counters| counters.borrow_mut().drain(..).collect::<Vec<_>>());
    let mut totals: Vec<(&'static str, u64)> = Vec::new();
    for (name, nanos) in samples {
        match totals.iter_mut().find(|(existing, _)| *existing == name) {
            Some((_, total)) => *total += nanos,
            None => totals.push((name, nanos)),
        }
    }
    totals
}
