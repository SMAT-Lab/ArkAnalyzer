#[derive(Clone, Debug)]
pub struct Constant {
    value: String,
    type_id: u32,
}

impl Constant {
    pub fn new(value: &str, type_id: u32) -> Self {
        Self { value: value.to_string(), type_id }
    }

    pub fn boolean(value: bool, type_id: u32) -> Self {
        Self::new(if value { "true" } else { "false" }, type_id)
    }

    pub fn number(value: &str, type_id: u32) -> Self {
        Self::new(value, type_id)
    }

    pub fn big_int(value: &str, type_id: u32) -> Self {
        Self::new(&format!("{value}n"), type_id)
    }

    pub fn string(value: &str, type_id: u32) -> Self {
        Self::new(value, type_id)
    }

    pub fn get_value(&self) -> &str {
        &self.value
    }

    pub fn get_type_id(&self) -> u32 {
        self.type_id
    }

    pub fn set_type_id(&mut self, id: u32) {
        self.type_id = id;
    }

    pub fn to_string_with(&self, string_type_id: u32) -> String {
        if self.type_id == string_type_id {
            format!("'{}'", self.value)
        } else {
            self.value.clone()
        }
    }
}