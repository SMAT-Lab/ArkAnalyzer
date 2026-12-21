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

const LOW_BITS_SIZE: u32 = 16;
const LOW_BITS_MASK: u32 = 0xffff;
const HIGH_BITS_MASK: u32 = 0xffff0000;
const MAX_NUMBER: u32 = 0xffff;
pub const INVALID_LINE: i32 = -1;

pub type LineCol = i32;

#[doc(alias = "setLine")]
pub fn set_line(line_col: LineCol, line_no: u32) -> LineCol {
    let line_no = line_no.min(MAX_NUMBER);
    ((line_no << LOW_BITS_SIZE) | (line_col as u32 & LOW_BITS_MASK)) as i32
}

#[doc(alias = "setCol")]
pub fn set_col(line_col: LineCol, col_no: u32) -> LineCol {
    let col_no = col_no.min(MAX_NUMBER);
    ((line_col as u32 & HIGH_BITS_MASK) | col_no) as i32
}

#[doc(alias = "setLineCol")]
pub fn set_line_col(line_no: u32, col_no: u32) -> LineCol {
    let lc = set_line(0, line_no);
    set_col(lc, col_no)
}

#[doc(alias = "getLineNo")]
pub fn get_line_no(line_col: LineCol) -> i32 {
    let line = (line_col as u32) >> LOW_BITS_SIZE;
    if line == 0 { INVALID_LINE } else { line as i32 }
}

#[doc(alias = "getColNo")]
pub fn get_col_no(line_col: LineCol) -> i32 {
    let col = (line_col as u32) & LOW_BITS_MASK;
    if col == 0 { INVALID_LINE } else { col as i32 }
}

pub fn line_index_of_position(line_starts: &[u32], position: u32) -> usize {
    let mut lo = 0usize;
    let mut hi = line_starts.len() - 1;
    while lo < hi {
        let mid = (lo + hi + 1) >> 1;
        if line_starts[mid] <= position {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

type LineStartsKey = (usize, usize);
type LineStartsCache = Option<(usize, usize, Vec<u32>)>;
type SharedLineStartsCache = Option<(usize, usize, std::rc::Rc<Vec<u32>>)>;

thread_local! {
    static LINE_STARTS_CACHE: std::cell::RefCell<LineStartsCache> = const { std::cell::RefCell::new(None) };
    static LINE_STARTS_SHARED: std::cell::RefCell<SharedLineStartsCache> = const { std::cell::RefCell::new(None) };
}

pub fn clear_line_starts_cache() {
    LINE_STARTS_CACHE.with(|c| *c.borrow_mut() = None);
    LINE_STARTS_SHARED.with(|c| *c.borrow_mut() = None);
}

#[doc(alias = "buildLineStartsShared")]
pub fn build_line_starts_shared(source_text: &[u16]) -> std::rc::Rc<Vec<u32>> {
    let key: LineStartsKey = (source_text.as_ptr() as usize, source_text.len());
    if let Some(hit) = LINE_STARTS_SHARED.with(|c| c.borrow().as_ref().filter(|(p, l, _)| (*p, *l) == key).map(|(_, _, v)| std::rc::Rc::clone(v))) {
        return hit;
    }
    let shared = std::rc::Rc::new(compute_line_starts(source_text));
    LINE_STARTS_SHARED.with(|c| *c.borrow_mut() = Some((key.0, key.1, std::rc::Rc::clone(&shared))));
    shared
}

fn compute_line_starts(source_text: &[u16]) -> Vec<u32> {
    let mut line_starts = vec![0u32];
    let len = source_text.len();
    let mut i = 0usize;
    while i < len {
        if source_text[i] == 10 {
            line_starts.push(i as u32 + 1);
        } else if source_text[i] == 13 && i + 1 < len && source_text[i + 1] == 10 {
            line_starts.push(i as u32 + 2);
            i += 1;
        }
        i += 1;
    }
    line_starts
}

#[doc(alias = "buildLineStarts")]
pub fn build_line_starts(source_text: &[u16]) -> Vec<u32> {
    let key = (source_text.as_ptr() as usize, source_text.len());
    if let Some(hit) = LINE_STARTS_CACHE.with(|c| c.borrow().as_ref().filter(|(p, l, _)| (*p, *l) == key).map(|(_, _, v)| v.clone())) {
        return hit;
    }
    let line_starts = compute_line_starts(source_text);
    LINE_STARTS_CACHE.with(|c| *c.borrow_mut() = Some((key.0, key.1, line_starts.clone())));
    line_starts
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineColPosition {
    line_col: LineCol,
}

impl LineColPosition {
    pub const DEFAULT: LineColPosition = LineColPosition { line_col: 0 };

    pub fn new(line_no: u32, col_no: u32) -> Self {
        Self {
            line_col: set_line_col(line_no, col_no),
        }
    }

    pub fn from_packed(line_col: LineCol) -> Self {
        Self { line_col }
    }

    #[doc(alias = "getPacked")]
    pub fn get_packed(&self) -> LineCol {
        self.line_col
    }

    #[doc(alias = "getLineNo")]
    pub fn get_line_no(&self) -> i32 {
        get_line_no(self.line_col)
    }

    #[doc(alias = "getColNo")]
    pub fn get_col_no(&self) -> i32 {
        get_col_no(self.line_col)
    }

    #[doc(alias = "buildFromOffsets")]
    pub fn build_from_offsets(line_starts: &[u32], start_offset: u32) -> Self {
        let line = line_index_of_position(line_starts, start_offset);
        Self::new(line as u32 + 1, start_offset - line_starts[line] + 1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FullPosition {
    first: LineCol,
    last: LineCol,
}

impl Default for FullPosition {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl FullPosition {
    pub const DEFAULT: FullPosition = FullPosition { first: 0, last: 0 };
    pub const DEFAULT_PACKED: [LineCol; 2] = [0, 0];

    pub fn new(first_line: u32, first_col: u32, last_line: u32, last_col: u32) -> Self {
        Self {
            first: set_line_col(first_line, first_col),
            last: set_line_col(last_line, last_col),
        }
    }

    pub fn from_signed(first_line: i32, first_col: i32, last_line: i32, last_col: i32) -> Self {
        let clamp = |value: i32| value.clamp(0, MAX_NUMBER as i32) as u32;
        Self::new(clamp(first_line), clamp(first_col), clamp(last_line), clamp(last_col))
    }

    #[doc(alias = "getFirstLine")]
    pub fn get_first_line(&self) -> i32 {
        get_line_no(self.first)
    }
    #[doc(alias = "getLastLine")]
    pub fn get_last_line(&self) -> i32 {
        get_line_no(self.last)
    }
    #[doc(alias = "getFirstCol")]
    pub fn get_first_col(&self) -> i32 {
        get_col_no(self.first)
    }
    #[doc(alias = "getLastCol")]
    pub fn get_last_col(&self) -> i32 {
        get_col_no(self.last)
    }
    #[doc(alias = "getFirstPacked")]
    pub fn get_first_packed(&self) -> LineCol {
        self.first
    }
    #[doc(alias = "getLastPacked")]
    pub fn get_last_packed(&self) -> LineCol {
        self.last
    }

    pub fn from_packed(first: LineCol, last: LineCol) -> Self {
        if first == 0 && last == 0 {
            return Self::DEFAULT;
        }
        Self { first, last }
    }

    #[doc(alias = "buildFromOffsets")]
    pub fn build_from_offsets(line_starts: &[u32], start_offset: u32, end_offset: u32) -> Self {
        let start_line = line_index_of_position(line_starts, start_offset);
        let end_line = line_index_of_position(line_starts, end_offset);
        Self::new(
            start_line as u32 + 1,
            start_offset - line_starts[start_line] + 1,
            end_line as u32 + 1,
            end_offset - line_starts[end_line] + 1,
        )
    }

    pub fn merge(left: &FullPosition, right: &FullPosition) -> Self {
        Self { first: left.first, last: right.last }
    }
}

pub fn slice_source_by_full_position(text: &[u16], line_starts: &[u32], position: &FullPosition) -> Option<String> {
    let first_line = position.get_first_line();
    let last_line = position.get_last_line();
    if first_line <= 0 || last_line < first_line {
        return None;
    }
    let first_index = *line_starts.get((first_line - 1) as usize)? as usize + (position.get_first_col().max(1) - 1) as usize;
    let last_start = *line_starts.get((last_line - 1) as usize)? as usize;
    let last_index = last_start + position.get_last_col().max(0) as usize;
    if first_index > last_index || last_index > text.len() {
        return None;
    }
    let slice: Vec<u16> = text[first_index..last_index].to_vec();
    Some(String::from_utf16_lossy(&slice))
}
