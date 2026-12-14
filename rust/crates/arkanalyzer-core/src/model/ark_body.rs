use crate::base::trap::Trap;
use indexmap::IndexMap;

#[derive(Clone, Debug, Default)]
pub struct ArkBody {
    pub locals: IndexMap<String, u32>,
    pub used_globals: Option<IndexMap<String, u32>>,
    pub cfg: Option<u32>,
    pub alias_type_map: Option<IndexMap<String, (u32, u32)>>,
    pub traps: Option<Vec<Trap>>,
}

impl ArkBody {
    pub fn new(locals: IndexMap<String, u32>, cfg: u32) -> Self {
        Self {
            locals,
            cfg: Some(cfg),
            ..Self::default()
        }
    }

    pub fn apply_globals(&mut self, globals: &IndexMap<String, u32>) {
        if globals.is_empty() {
            return;
        }
        for name in globals.keys() {
            self.locals.shift_remove(name);
        }
        self.used_globals = Some(globals.clone());
    }

    pub fn get_locals(&self) -> &IndexMap<String, u32> {
        &self.locals
    }
    pub fn add_local(&mut self, name: &str, local: u32) {
        self.locals.insert(name.to_string(), local);
    }
    pub fn get_cfg(&self) -> Option<u32> {
        self.cfg
    }
    pub fn set_cfg(&mut self, cfg: u32) {
        self.cfg = Some(cfg);
    }
    pub fn get_traps(&self) -> Option<&[Trap]> {
        self.traps.as_deref()
    }
    pub fn set_traps(&mut self, traps: Vec<Trap>) {
        self.traps = if traps.is_empty() { None } else { Some(traps) };
    }
    pub fn set_alias_type(&mut self, name: &str, alias_type_id: u32, stmt: u32) {
        self.alias_type_map.get_or_insert_with(IndexMap::new).insert(name.to_string(), (alias_type_id, stmt));
    }

    pub fn clear_all_references(&mut self) {
        self.locals.clear();
        self.used_globals = None;
        self.cfg = None;
        self.alias_type_map = None;
        self.traps = None;
    }
}
