use napi_derive::napi;

pub mod kind {
    pub const FILE: u32 = 1;
    pub const CLASS: u32 = 2;
    pub const METHOD: u32 = 3;
    pub const FIELD: u32 = 4;
    pub const NAMESPACE: u32 = 5;
    pub const STMT: u32 = 6;
    pub const VALUE: u32 = 7;
    pub const TYPE: u32 = 8;
    pub const BLOCK: u32 = 9;
}

#[napi(object)]
pub struct HandleDto {
    pub scene: u32,
    pub kind: u32,
    pub id: i32,
    pub message: String,
}

pub fn kind_name(kind: u32) -> &'static str {
    match kind {
        kind::FILE => "file",
        kind::CLASS => "class",
        kind::METHOD => "method",
        kind::FIELD => "field",
        kind::NAMESPACE => "namespace",
        kind::STMT => "stmt",
        kind::VALUE => "value",
        kind::TYPE => "type",
        kind::BLOCK => "block",
        _ => "unknown",
    }
}
