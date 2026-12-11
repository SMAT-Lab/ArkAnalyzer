#[derive(Clone, Debug)]
pub struct Decorator {
    pub kind: String,
    pub content: String,
    pub param: String,
}

impl Decorator {
    pub fn new(name: &str) -> Self {
        Self {
            kind: name.to_string(),
            content: String::new(),
            param: String::new(),
        }
    }

    pub fn get_kind(&self) -> &str {
        &self.kind
    }
    pub fn set_content(&mut self, content: &str) {
        self.content = content.to_string();
    }
    pub fn get_content(&self) -> &str {
        &self.content
    }
    pub fn set_param(&mut self, param: &str) {
        self.param = param.to_string();
    }
    pub fn get_param(&self) -> &str {
        &self.param
    }
    pub fn to_string_repr(&self) -> String {
        format!("@{}", self.content)
    }
}
