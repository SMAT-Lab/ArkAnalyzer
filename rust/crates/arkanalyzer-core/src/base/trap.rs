// Copyright (c) 2026 Huawei Device Co., Ltd.
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

#[derive(Clone, Debug)]
pub struct Trap {
    try_blocks: Vec<u32>,
    catch_blocks: Vec<u32>,
}

impl Trap {
    pub fn new(try_blocks: Vec<u32>, catch_blocks: Vec<u32>) -> Self {
        Self { try_blocks, catch_blocks }
    }
    #[doc(alias = "getTryBlocks")]
    pub fn get_try_blocks(&self) -> &[u32] {
        &self.try_blocks
    }
    #[doc(alias = "getCatchBlocks")]
    pub fn get_catch_blocks(&self) -> &[u32] {
        &self.catch_blocks
    }
}
