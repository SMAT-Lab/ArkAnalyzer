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
    COUNTERS.with(|counters| counters.borrow_mut().drain(..).collect())
}
