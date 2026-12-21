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

use arkanalyzer::Scene;

/// Line start offsets of a source file.
pub type LineStarts = Vec<u32>;
use napi_derive::napi;

#[napi(object)]
pub struct PositionDto {
    pub first_line: u32,
    pub first_col: u32,
    pub last_line: u32,
    pub last_col: u32,
}

pub fn position_to_dto(position: &arkanalyzer::base::position::FullPosition) -> PositionDto {
    PositionDto {
        first_line: position.get_first_line().max(0) as u32,
        first_col: position.get_first_col().max(0) as u32,
        last_line: position.get_last_line().max(0) as u32,
        last_col: position.get_last_col().max(0) as u32,
    }
}

pub fn full_position_to_dto(position: Option<&arkanalyzer::base::position::FullPosition>) -> PositionDto {
    match position {
        Some(position) => position_to_dto(position),
        None => PositionDto {
            first_line: 0,
            first_col: 0,
            last_line: 0,
            last_col: 0,
        },
    }
}

pub fn line_starts(scene: &Scene, file_sig_id: i32) -> Vec<u32> {
    if file_sig_id < 0 {
        return Vec::new();
    }
    scene
        .registry
        .file_sig_canonicalizer
        .get_model(file_sig_id as usize)
        .and_then(|file| file.get_line_starts().map(|starts| starts.to_vec()))
        .unwrap_or_default()
}
