use crate::utils::canonicalizer::{CanonKey, Canonicalizer};

pub struct SignatureCanonicalizer<S: CanonKey + Clone> {
    canonicalizer: Canonicalizer<S>,
}

impl<S: CanonKey + Clone> SignatureCanonicalizer<S> {
    pub fn new() -> Self {
        Self { canonicalizer: Canonicalizer::new() }
    }
    pub fn get_or_create_id(&mut self, sig: &S) -> usize {
        self.canonicalizer.get_id(sig)
    }
    pub fn get_existing_id(&mut self, sig: &S) -> i64 {
        self.canonicalizer.get_existing_id(sig)
    }
    pub fn find_existing_id(&self, sig: &S) -> i64 {
        self.canonicalizer.find_existing_id(sig)
    }
    pub fn get(&self, id: usize) -> Option<S> {
        self.canonicalizer.get(id)
    }
    pub fn get_ref(&self, id: usize) -> Option<&S> {
        self.canonicalizer.get_ref(id)
    }
    pub fn get_mut(&mut self, id: usize) -> Option<&mut S> {
        self.canonicalizer.get_mut(id)
    }
    pub fn size(&self) -> usize {
        self.canonicalizer.size()
    }
    pub fn clear(&mut self) {
        self.canonicalizer.clear();
    }
    pub fn shrink_to_fit(&mut self) {
        self.canonicalizer.shrink_to_fit();
    }
}

impl<S: CanonKey + Clone> Default for SignatureCanonicalizer<S> {
    fn default() -> Self {
        Self::new()
    }
}

pub struct SignatureModelCanonicalizer<S: CanonKey + Clone, M> {
    pub sig: SignatureCanonicalizer<S>,
    models: Vec<Option<M>>,
}

impl<S: CanonKey + Clone, M> SignatureModelCanonicalizer<S, M> {
    pub fn new() -> Self {
        Self {
            sig: SignatureCanonicalizer::new(),
            models: Vec::new(),
        }
    }
    pub fn get_or_create_id(&mut self, sig: &S) -> usize {
        self.sig.get_or_create_id(sig)
    }
    pub fn get_existing_id(&mut self, sig: &S) -> i64 {
        self.sig.get_existing_id(sig)
    }
    pub fn find_existing_id(&self, sig: &S) -> i64 {
        self.sig.find_existing_id(sig)
    }
    pub fn get(&self, id: usize) -> Option<S> {
        self.sig.get(id)
    }
    pub fn get_ref(&self, id: usize) -> Option<&S> {
        self.sig.get_ref(id)
    }
    pub fn get_mut(&mut self, id: usize) -> Option<&mut S> {
        self.sig.get_mut(id)
    }
    pub fn size(&self) -> usize {
        self.sig.size()
    }
    pub fn set_model(&mut self, id: usize, model: M) {
        if id >= self.models.len() {
            self.models.resize_with(id + 1, || None);
        }
        self.models[id] = Some(model);
    }
    pub fn get_model(&self, id: usize) -> Option<&M> {
        self.models.get(id).and_then(|m| m.as_ref())
    }
    pub fn get_model_mut(&mut self, id: usize) -> Option<&mut M> {
        self.models.get_mut(id).and_then(|m| m.as_mut())
    }
    pub fn remove_model(&mut self, id: usize) {
        if id < self.models.len() {
            self.models[id] = None;
        }
    }
    pub fn shrink_to_fit(&mut self) {
        self.sig.shrink_to_fit();
        self.models.shrink_to_fit();
    }
    pub fn clear_models(&mut self) {
        self.models.clear();
    }
    pub fn clear(&mut self) {
        self.sig.clear();
        self.models.clear();
    }
}

impl<S: CanonKey + Clone, M> Default for SignatureModelCanonicalizer<S, M> {
    fn default() -> Self {
        Self::new()
    }
}
