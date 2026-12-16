#[derive(Clone, Debug)]
pub struct DefUseChain {
    pub value: u32,
    pub def: u32,
    pub r#use: u32,
}

impl DefUseChain {
    pub fn new(value: u32, def: u32, use_: u32) -> Self {
        Self { value, def, r#use: use_ }
    }
}
