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

use crate::language_variant::LanguageVariant;
use crate::scanner_tables::{
    UNICODE_ES3_IDENTIFIER_PART, UNICODE_ES3_IDENTIFIER_START, UNICODE_ES5_IDENTIFIER_PART, UNICODE_ES5_IDENTIFIER_START, UNICODE_ESNEXT_IDENTIFIER_PART, UNICODE_ESNEXT_IDENTIFIER_START,
};

pub fn char_code_at(text: &[u16], pos: usize) -> i32 {
    if pos < text.len() { text[pos] as i32 } else { -1 }
}

pub fn code_point_at(text: &[u16], pos: usize) -> i32 {
    if pos >= text.len() {
        return -1;
    }
    let first = text[pos] as i32;
    if (0xD800..=0xDBFF).contains(&first) && pos + 1 < text.len() {
        let second = text[pos + 1] as i32;
        if (0xDC00..=0xDFFF).contains(&second) {
            return (first - 0xD800) * 1024 + second - 0xDC00 + 65536;
        }
    }
    first
}

pub fn char_size(ch: i32) -> usize {
    if ch >= 65536 { 2 } else { 1 }
}

pub fn utf16_encode_as_string(code_point: u32) -> String {
    char::from_u32(code_point).map(|c| c.to_string()).unwrap_or_default()
}

pub fn substring(text: &[u16], start: usize, end: usize) -> String {
    let end = end.min(text.len());
    let start = start.min(end);
    let slice = &text[start..end];
    let mut out = String::with_capacity(slice.len());
    for &c in slice {
        if c < 0x80 {
            out.push(c as u8 as char);
        } else {
            return String::from_utf16_lossy(slice);
        }
    }
    out
}

pub fn is_line_break(ch: i32) -> bool {
    ch == 10 || ch == 13 || ch == 8232 || ch == 8233
}

pub fn is_white_space_single_line(ch: i32) -> bool {
    ch == 32 || ch == 9 || ch == 11 || ch == 12 || ch == 160 || ch == 133 || ch == 5760 || (8192..=8203).contains(&ch) || ch == 8239 || ch == 8287 || ch == 12288 || ch == 65279
}

pub fn is_white_space_like(ch: i32) -> bool {
    is_white_space_single_line(ch) || is_line_break(ch)
}

pub fn is_digit(ch: i32) -> bool {
    (48..=57).contains(&ch)
}

pub fn is_hex_digit(ch: i32) -> bool {
    is_digit(ch) || (65..=70).contains(&ch) || (97..=102).contains(&ch)
}

pub fn is_octal_digit(ch: i32) -> bool {
    (48..=55).contains(&ch)
}

pub fn is_code_point(code: i32) -> bool {
    code <= 1114111
}

pub fn lookup_in_unicode_map(code: i32, map: &[u32]) -> bool {
    if code < map[0] as i32 {
        return false;
    }
    let code = code as u32;
    let mut lo = 0usize;
    let mut hi = map.len();
    while lo + 1 < hi {
        let mut mid = lo + (hi - lo) / 2;
        mid -= mid % 2;
        if map[mid] <= code && code <= map[mid + 1] {
            return true;
        }
        if code < map[mid] {
            hi = mid;
        } else {
            lo = mid + 2;
        }
    }
    false
}

pub fn is_unicode_identifier_start(code: i32, language_version: u32) -> bool {
    if language_version >= 2 {
        lookup_in_unicode_map(code, UNICODE_ESNEXT_IDENTIFIER_START)
    } else if language_version == 1 {
        lookup_in_unicode_map(code, UNICODE_ES5_IDENTIFIER_START)
    } else {
        lookup_in_unicode_map(code, UNICODE_ES3_IDENTIFIER_START)
    }
}

pub fn is_unicode_identifier_part(code: i32, language_version: u32) -> bool {
    if language_version >= 2 {
        lookup_in_unicode_map(code, UNICODE_ESNEXT_IDENTIFIER_PART)
    } else if language_version == 1 {
        lookup_in_unicode_map(code, UNICODE_ES5_IDENTIFIER_PART)
    } else {
        lookup_in_unicode_map(code, UNICODE_ES3_IDENTIFIER_PART)
    }
}

pub fn is_identifier_start(ch: i32, language_version: u32) -> bool {
    (65..=90).contains(&ch) || (97..=122).contains(&ch) || ch == 36 || ch == 95 || (ch > 127 && is_unicode_identifier_start(ch, language_version))
}

pub fn is_identifier_part(ch: i32, language_version: u32, identifier_variant: u32) -> bool {
    (65..=90).contains(&ch)
        || (97..=122).contains(&ch)
        || (48..=57).contains(&ch)
        || ch == 36
        || ch == 95
        || (identifier_variant == LanguageVariant::JSX.0 && (ch == 45 || ch == 58))
        || (ch > 127 && is_unicode_identifier_part(ch, language_version))
}

pub fn compute_line_starts(text: &[u16]) -> Vec<u32> {
    let mut result = Vec::new();
    let mut pos = 0usize;
    let mut line_start = 0u32;
    while pos < text.len() {
        let ch = text[pos] as i32;
        pos += 1;
        if ch == 13 {
            if char_code_at(text, pos) == 10 {
                pos += 1;
            }
            result.push(line_start);
            line_start = pos as u32;
        } else if ch == 10 || (ch > 127 && is_line_break(ch)) {
            result.push(line_start);
            line_start = pos as u32;
        }
    }
    result.push(line_start);
    result
}

pub fn compute_line_of_position(line_starts: &[u32], position: u32) -> usize {
    let mut lo = 0usize;
    let mut hi = line_starts.len() - 1;
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if line_starts[mid] <= position {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

pub fn compute_line_and_character_of_position(line_starts: &[u32], position: u32) -> (usize, u32) {
    let line = compute_line_of_position(line_starts, position);
    (line, position - line_starts[line])
}

pub fn compute_position_of_line_and_character(line_starts: &[u32], line: usize, character: u32) -> u32 {
    line_starts[line] + character
}

pub fn could_start_trivia(text: &[u16], pos: usize) -> bool {
    let ch = char_code_at(text, pos);
    match ch {
        13 | 10 | 9 | 11 | 12 | 32 | 47 | 60 | 124 | 61 | 62 => true,
        35 => pos == 0,
        _ => ch > 127,
    }
}

pub fn skip_trivia(text: &[u16], mut pos: usize, stop_after_line_break: bool, stop_at_comments: bool, in_jsdoc: bool) -> usize {
    let mut can_consume_star = false;
    loop {
        let ch = char_code_at(text, pos);
        match ch {
            13 => {
                if char_code_at(text, pos + 1) == 10 {
                    pos += 1;
                }
                pos += 1;
                if stop_after_line_break {
                    return pos;
                }
                can_consume_star = in_jsdoc;
                continue;
            }
            10 => {
                pos += 1;
                if stop_after_line_break {
                    return pos;
                }
                can_consume_star = in_jsdoc;
                continue;
            }
            9 | 11 | 12 | 32 => {
                pos += 1;
                continue;
            }
            47 => {
                if stop_at_comments {
                    return pos;
                }
                if char_code_at(text, pos + 1) == 47 {
                    pos = scan_line_comment(text, pos + 2);
                    can_consume_star = false;
                    continue;
                }
                if char_code_at(text, pos + 1) == 42 {
                    pos = scan_block_comment(text, pos + 2);
                    can_consume_star = false;
                    continue;
                }
                return pos;
            }
            60 | 124 | 61 | 62 => {
                if is_conflict_marker_trivia(text, pos) {
                    pos = scan_conflict_marker_trivia(text, pos);
                    can_consume_star = false;
                    continue;
                }
                return pos;
            }
            35 => {
                if pos == 0 && is_shebang_trivia(text, pos) {
                    pos = scan_shebang_trivia(text, pos);
                    can_consume_star = false;
                    continue;
                }
                return pos;
            }
            42 => {
                if can_consume_star {
                    pos += 1;
                    can_consume_star = false;
                    continue;
                }
                return pos;
            }
            _ => {
                if ch > 127 && is_white_space_like(ch) {
                    pos += 1;
                    continue;
                }
                return pos;
            }
        }
    }
}

fn scan_line_comment(text: &[u16], mut pos: usize) -> usize {
    while pos < text.len() && !is_line_break(char_code_at(text, pos)) {
        pos += 1;
    }
    pos
}

fn scan_block_comment(text: &[u16], mut pos: usize) -> usize {
    while pos < text.len() {
        if char_code_at(text, pos) == 42 && char_code_at(text, pos + 1) == 47 {
            return pos + 2;
        }
        pos += 1;
    }
    pos
}

const MERGE_CONFLICT_MARKER_LENGTH: usize = 7;

pub fn is_conflict_marker_trivia(text: &[u16], pos: usize) -> bool {
    if pos == 0 || is_line_break(char_code_at(text, pos.wrapping_sub(1))) {
        let ch = char_code_at(text, pos);
        if pos + MERGE_CONFLICT_MARKER_LENGTH < text.len() {
            if !(0..MERGE_CONFLICT_MARKER_LENGTH).all(|i| char_code_at(text, pos + i) == ch) {
                return false;
            }
            return ch == 61 || char_code_at(text, pos + MERGE_CONFLICT_MARKER_LENGTH) == 32;
        }
    }
    false
}

pub fn scan_conflict_marker_trivia(text: &[u16], mut pos: usize) -> usize {
    let ch = char_code_at(text, pos);
    let len = text.len();
    if ch == 60 || ch == 62 {
        while pos < len && !is_line_break(char_code_at(text, pos)) {
            pos += 1;
        }
    } else {
        while pos < len {
            let current = char_code_at(text, pos);
            if (current == 61 || current == 62) && current != ch && is_conflict_marker_trivia(text, pos) {
                break;
            }
            pos += 1;
        }
    }
    pos
}

pub fn is_shebang_trivia(text: &[u16], pos: usize) -> bool {
    pos == 0 && char_code_at(text, 0) == 35 && char_code_at(text, 1) == 33
}

pub fn scan_shebang_trivia(text: &[u16], mut pos: usize) -> usize {
    while pos < text.len() && !is_line_break(char_code_at(text, pos)) {
        pos += 1;
    }
    pos
}

pub fn get_shebang(text: &[u16]) -> Option<usize> {
    if is_shebang_trivia(text, 0) { Some(scan_shebang_trivia(text, 0)) } else { None }
}

#[derive(Debug, Clone, Copy)]
pub struct CommentRange {
    pub pos: usize,
    pub end: usize,
    pub kind: u16,
    pub has_trailing_new_line: bool,
}

pub fn get_leading_comment_ranges(text: &[u16], pos: usize) -> Vec<CommentRange> {
    iterate_comment_ranges(text, pos, false)
}

pub fn get_trailing_comment_ranges(text: &[u16], pos: usize) -> Vec<CommentRange> {
    iterate_comment_ranges(text, pos, true)
}

fn iterate_comment_ranges(text: &[u16], mut pos: usize, trailing: bool) -> Vec<CommentRange> {
    let mut comments = Vec::new();
    let mut collecting = trailing;
    let mut pending: Option<CommentRange> = None;
    if pos == 0 {
        collecting = true;
        if let Some(len) = get_shebang(text) {
            pos = len;
        }
    }
    while pos < text.len() {
        let ch = char_code_at(text, pos);
        match ch {
            13 => {
                if char_code_at(text, pos + 1) == 10 {
                    pos += 1;
                }
                pos += 1;
                if trailing {
                    break;
                }
                collecting = true;
                if let Some(p) = pending.as_mut() {
                    p.has_trailing_new_line = true;
                }
                continue;
            }
            10 => {
                pos += 1;
                if trailing {
                    break;
                }
                collecting = true;
                if let Some(p) = pending.as_mut() {
                    p.has_trailing_new_line = true;
                }
                continue;
            }
            9 | 11 | 12 | 32 => {
                pos += 1;
                continue;
            }
            47 => {
                let next = char_code_at(text, pos + 1);
                if next != 47 && next != 42 {
                    break;
                }
                let kind = comment_kind(next);
                let start_pos = pos;
                let (end, has_trailing_new_line) = scan_comment(text, next, pos + 2);
                pos = end;
                if collecting {
                    comments.extend(pending.take());
                    pending = Some(CommentRange {
                        pos: start_pos,
                        end: pos,
                        kind,
                        has_trailing_new_line,
                    });
                }
                continue;
            }
            _ => {
                if ch > 127 && is_white_space_like(ch) {
                    mark_pending_trailing_new_line(&mut pending, ch);
                    pos += 1;
                    continue;
                }
                break;
            }
        }
    }
    if let Some(p) = pending.take() {
        comments.push(p);
    }
    comments
}

fn comment_kind(next: i32) -> u16 {
    if next == 47 { 2 } else { 3 }
}

fn mark_pending_trailing_new_line(pending: &mut Option<CommentRange>, ch: i32) {
    if is_line_break(ch)
        && let Some(p) = pending.as_mut()
    {
        p.has_trailing_new_line = true;
    }
}

fn scan_comment(text: &[u16], next: i32, mut pos: usize) -> (usize, bool) {
    let mut has_trailing_new_line = false;
    if next == 47 {
        while pos < text.len() {
            if is_line_break(char_code_at(text, pos)) {
                has_trailing_new_line = true;
                break;
            }
            pos += 1;
        }
    } else {
        while pos < text.len() {
            if char_code_at(text, pos) == 42 && char_code_at(text, pos + 1) == 47 {
                pos += 2;
                break;
            }
            pos += 1;
        }
    }
    (pos, has_trailing_new_line)
}

pub fn token_is_identifier_or_keyword(token: u16) -> bool {
    token >= 79
}

pub fn keyword_lookup(text: &str) -> Option<u16> {
    crate::scanner_tables::KEYWORDS.iter().find(|(k, _)| *k == text).map(|(_, v)| *v)
}

pub fn token_lookup(text: &str) -> Option<u16> {
    crate::scanner_tables::TOKENS.iter().find(|(k, _)| *k == text).map(|(_, v)| *v)
}
