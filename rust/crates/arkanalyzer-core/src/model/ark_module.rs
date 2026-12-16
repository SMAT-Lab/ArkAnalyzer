use indexmap::IndexMap;

pub const LOAD_STATE_NOT_LOADED: u32 = 0;
pub const LOAD_STATE_INDEX: u32 = 1;
pub const LOAD_STATE_SIGNATURES: u32 = 2;
pub const LOAD_STATE_BODIES: u32 = 3;

pub const MODULE_TYPE_PROJECT: u32 = 0;
pub const MODULE_TYPE_SDK: u32 = 1;
pub const MODULE_TYPE_OH_MODULES: u32 = 2;

const LOAD_STATE_MASK: u32 = 0b111;
const LOAD_STATE_SHIFT: u32 = 0;
const MODULE_TYPE_MASK: u32 = 0b11 << 3;
const MODULE_TYPE_SHIFT: u32 = 3;

#[derive(Clone, Debug, Default)]
pub struct ArkModule {
    module_path: String,
    module_name: String,
    package_name: String,
    tags: u32,
    file_sig_ids: Vec<i32>,
    dependency_aliases: IndexMap<String, i32>,
    unresolved_dependencies: IndexMap<String, String>,
}

impl ArkModule {
    pub fn new(module_path: &str) -> Self {
        Self {
            module_path: module_path.to_string(),
            ..Self::default()
        }
    }

    pub fn get_module_path(&self) -> &str {
        &self.module_path
    }

    pub fn set_module_path(&mut self, module_path: &str) {
        self.module_path = module_path.to_string();
    }

    pub fn get_module_name(&self) -> &str {
        &self.module_name
    }

    pub fn set_module_name(&mut self, module_name: &str) {
        self.module_name = module_name.to_string();
    }

    pub fn get_package_name(&self) -> &str {
        &self.package_name
    }

    pub fn set_package_name(&mut self, package_name: &str) {
        self.package_name = package_name.to_string();
    }

    pub fn get_tags(&self) -> u32 {
        self.tags
    }

    pub fn get_load_state(&self) -> u32 {
        (self.tags & LOAD_STATE_MASK) >> LOAD_STATE_SHIFT
    }

    pub fn set_load_state(&mut self, state: u32) {
        self.tags = (self.tags & !LOAD_STATE_MASK) | ((state << LOAD_STATE_SHIFT) & LOAD_STATE_MASK);
    }

    pub fn get_module_type(&self) -> u32 {
        (self.tags & MODULE_TYPE_MASK) >> MODULE_TYPE_SHIFT
    }

    pub fn set_module_type(&mut self, module_type: u32) {
        self.tags = (self.tags & !MODULE_TYPE_MASK) | ((module_type << MODULE_TYPE_SHIFT) & MODULE_TYPE_MASK);
    }

    pub fn add_file(&mut self, file_sig_id: i32) {
        if !self.file_sig_ids.contains(&file_sig_id) {
            self.file_sig_ids.push(file_sig_id);
        }
    }

    pub fn clear_files(&mut self) {
        self.file_sig_ids.clear();
    }

    pub fn get_file_sig_ids(&self) -> &[i32] {
        &self.file_sig_ids
    }

    pub fn get_file_count(&self) -> usize {
        self.file_sig_ids.len()
    }

    pub fn add_dependency_alias(&mut self, alias: &str, module_id: i32) {
        self.dependency_aliases.insert(alias.to_string(), module_id);
    }

    pub fn get_dependency_aliases(&self) -> &IndexMap<String, i32> {
        &self.dependency_aliases
    }

    pub fn add_unresolved_dependency(&mut self, alias: &str, version_or_path: &str) {
        self.unresolved_dependencies.insert(alias.to_string(), version_or_path.to_string());
    }

    pub fn get_unresolved_dependencies(&self) -> &IndexMap<String, String> {
        &self.unresolved_dependencies
    }

    pub fn is_loaded(&self) -> bool {
        self.get_load_state() != LOAD_STATE_NOT_LOADED
    }
}
