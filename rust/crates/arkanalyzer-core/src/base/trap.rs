#[derive(Clone, Debug)]
pub struct Trap {
    try_blocks: Vec<u32>,
    catch_blocks: Vec<u32>,
}

impl Trap {
    pub fn new(try_blocks: Vec<u32>, catch_blocks: Vec<u32>) -> Self {
        Self { try_blocks, catch_blocks }
    }
    pub fn get_try_blocks(&self) -> &[u32] {
        &self.try_blocks
    }
    pub fn get_catch_blocks(&self) -> &[u32] {
        &self.catch_blocks
    }
}
