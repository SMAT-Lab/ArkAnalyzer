pub struct TempSignatureCanonicalizer<S: Clone> {
    list: Vec<Option<S>>,
    retire_slots: Vec<i32>,
    pin_slots: Vec<u8>,
}

impl<S: Clone> TempSignatureCanonicalizer<S> {
    pub fn new() -> Self {
        Self {
            list: Vec::new(),
            retire_slots: vec![0; 1024],
            pin_slots: vec![0; 1024],
        }
    }

    pub fn register(&mut self, sig: S) -> usize {
        let id = self.list.len();
        self.list.push(Some(sig));
        self.ensure_capacity(id);
        id
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn shrink_to_fit(&mut self) {
        self.list.shrink_to_fit();
        self.retire_slots.shrink_to_fit();
        self.pin_slots.shrink_to_fit();
    }

    pub fn get(&self, id: usize) -> Option<S> {
        if id >= self.list.len() {
            return None;
        }
        if id < self.retire_slots.len() && self.retire_slots[id] != 0 {
            return None;
        }
        self.list[id].clone()
    }

    pub fn get_mut(&mut self, id: usize) -> Option<&mut S> {
        if id >= self.list.len() {
            return None;
        }
        if id < self.retire_slots.len() && self.retire_slots[id] != 0 {
            return None;
        }
        self.list[id].as_mut()
    }

    pub fn retire(&mut self, id: usize) {
        if id >= self.list.len() || self.list[id].is_none() {
            return;
        }
        if self.retire_slots[id] == 0 {
            self.retire_slots[id] = -1;
            self.list[id] = None;
            self.pin_slots[id] = 0;
        }
    }

    pub fn retire_with_replacement(&mut self, id: usize, formal_id: i32) {
        self.retire(id);
        if id < self.retire_slots.len() && self.retire_slots[id] == -1 {
            self.retire_slots[id] = formal_id;
        }
    }

    pub fn get_replacement(&self, id: usize) -> i32 {
        if id < self.retire_slots.len() && self.retire_slots[id] > 0 { self.retire_slots[id] } else { -1 }
    }

    pub fn pin(&mut self, id: usize) {
        if id < self.list.len() && self.retire_slots[id] == 0 && self.list[id].is_some() {
            self.pin_slots[id] = 1;
        }
    }

    pub fn is_pinned(&self, id: usize) -> bool {
        id < self.list.len() && self.retire_slots[id] == 0 && self.pin_slots[id] == 1 && self.list[id].is_some()
    }

    pub fn total_registered(&self) -> usize {
        self.list.len()
    }

    pub fn retired_count(&self) -> usize {
        self.retire_slots.iter().filter(|&&s| s != 0).count()
    }

    pub fn live_count(&self) -> usize {
        self.total_registered() - self.retired_count()
    }

    pub fn clear(&mut self) {
        self.list.clear();
        self.retire_slots = vec![0; 1024];
        self.pin_slots = vec![0; 1024];
    }

    fn ensure_capacity(&mut self, required_idx: usize) {
        if required_idx < self.retire_slots.len() {
            return;
        }
        let new_length = (self.list.len() as f64 * 1.1).ceil() as usize;
        self.retire_slots.resize(new_length, 0);
        self.pin_slots.resize(new_length, 0);
    }
}

impl<S: Clone> Default for TempSignatureCanonicalizer<S> {
    fn default() -> Self {
        Self::new()
    }
}
