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
