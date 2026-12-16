use crate::base::r#type::TypeData;
use crate::common::consts::TEMP_TYPE_BASE;
use crate::utils::canonicalizer::Canonicalizer;

pub struct TypeCanonicalizer {
    formal_inner: Canonicalizer<TypeData>,
    temp_inner: Canonicalizer<TypeData>,
    default_id: u32,
    temp_counts: Option<Vec<i32>>,
    formal_counts: Option<Vec<i32>>,
}

impl TypeCanonicalizer {
    pub fn new(default_instance: TypeData) -> Self {
        let mut tc = Self {
            formal_inner: Canonicalizer::new(),
            temp_inner: Canonicalizer::new(),
            default_id: 0,
            temp_counts: None,
            formal_counts: None,
        };
        tc.default_id = tc.get_or_create_id(&default_instance, true);
        tc
    }

    pub fn get_default_id(&self) -> u32 {
        self.default_id
    }

    pub fn get_or_create_id(&mut self, type_data: &TypeData, unclear: bool) -> u32 {
        if unclear {
            let idx = self.temp_inner.get_id(type_data) as u32;
            if idx == 0 { 0 } else { TEMP_TYPE_BASE + idx }
        } else {
            self.formal_inner.get_id(type_data) as u32 + 1
        }
    }

    pub fn get_existing_id(&mut self, type_data: &TypeData, unclear: bool) -> Option<u32> {
        if unclear {
            let idx = self.temp_inner.get_existing_id(type_data);
            if idx == -1 {
                None
            } else {
                let idx = idx as u32;
                Some(if idx == 0 { 0 } else { TEMP_TYPE_BASE + idx })
            }
        } else {
            let id = self.formal_inner.get_existing_id(type_data);
            if id == -1 { None } else { Some(id as u32 + 1) }
        }
    }

    pub fn get(&self, type_id: u32) -> Option<TypeData> {
        if type_id == 0 {
            return self.temp_inner.get(0);
        }
        if type_id < TEMP_TYPE_BASE {
            self.formal_inner.get((type_id - 1) as usize)
        } else {
            self.temp_inner.get((type_id - TEMP_TYPE_BASE) as usize)
        }
    }

    pub fn size(&self) -> usize {
        self.formal_inner.size() + self.temp_inner.size()
    }

    pub fn formal_size(&self) -> usize {
        self.formal_inner.size()
    }

    pub fn temp_size(&self) -> usize {
        self.temp_inner.size()
    }

    pub fn shrink_to_fit(&mut self) {
        self.formal_inner.shrink_to_fit();
        self.temp_inner.shrink_to_fit();
        if let Some(v) = &mut self.temp_counts {
            v.shrink_to_fit();
        }
        if let Some(v) = &mut self.formal_counts {
            v.shrink_to_fit();
        }
    }

    pub fn add_use(&mut self, type_id: u32) {
        if type_id == 0 {
            self.temp_counts.as_mut().unwrap()[0] += 1;
        } else if type_id < TEMP_TYPE_BASE {
            self.formal_counts.as_mut().unwrap()[(type_id - 1) as usize] += 1;
        } else {
            self.temp_counts.as_mut().unwrap()[(type_id - TEMP_TYPE_BASE) as usize] += 1;
        }
    }

    pub fn reset_use_counts(&mut self) {
        self.temp_counts = Some(vec![0; self.temp_inner.size()]);
        self.formal_counts = Some(vec![0; self.formal_inner.size()]);
        self.temp_counts.as_mut().unwrap()[0] = 1;
    }

    pub fn get_use_count(&self, type_id: u32) -> i32 {
        if type_id == 0 {
            self.temp_counts.as_ref().map(|c| c[0]).unwrap_or(0)
        } else if type_id < TEMP_TYPE_BASE {
            self.formal_counts.as_ref().map(|c| c[(type_id - 1) as usize]).unwrap_or(0)
        } else {
            self.temp_counts.as_ref().map(|c| c[(type_id - TEMP_TYPE_BASE) as usize]).unwrap_or(0)
        }
    }

    pub fn has_use_counts(&self) -> bool {
        self.temp_counts.is_some()
    }

    pub fn sweep_temp(&mut self) -> usize {
        if !self.has_use_counts() {
            return 0;
        }
        let mut removed = 0;
        let total = self.temp_inner.size();
        for idx in 1..total {
            if self.temp_counts.as_ref().unwrap()[idx] == 0 && self.temp_inner.get(idx).is_some() {
                self.temp_inner.remove_at(idx);
                removed += 1;
            }
        }
        removed
    }

    pub fn clear(&mut self) {
        self.formal_inner.clear();
        self.temp_inner.clear();
        self.temp_counts = None;
        self.formal_counts = None;
        self.default_id = self.get_or_create_id(&TypeData::Unknown, true);
    }
}
