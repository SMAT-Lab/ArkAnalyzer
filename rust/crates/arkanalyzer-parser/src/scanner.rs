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

use crate::scanner_tables::KEYWORDS;
use crate::text::*;

#[derive(Debug, Clone)]
pub struct CommentDirective {
    pub range_pos: usize,
    pub range_end: usize,
    pub kind: u8,
}

#[derive(Debug, Clone)]
pub struct ScannerState {
    pub pos: usize,
    pub start_pos: usize,
    pub token_pos: usize,
    pub token: u16,
    pub token_value: String,
    pub token_flags: u32,
    pub raw_token_value: String,
}

pub struct Scanner {
    pub text: Vec<u16>,
    pub pos: usize,
    pub end: usize,
    pub start_pos: usize,
    pub token_pos: usize,
    pub token: u16,
    pub token_value: String,
    pub token_flags: u32,
    pub raw_token_value: String,
    pub language_version: u32,
    pub language_variant: u32,
    pub skip_trivia: bool,
    pub in_jsdoc_type: i32,
    pub in_ets_context: bool,
    pub comment_directives: Vec<CommentDirective>,
}

impl Scanner {
    pub fn new(language_version: u32, skip_trivia: bool, language_variant: u32, text: Vec<u16>, start: usize, length: Option<usize>) -> Scanner {
        let end = match length {
            Some(l) => start + l,
            None => text.len(),
        };
        let mut s = Scanner {
            text,
            pos: start,
            end,
            start_pos: start,
            token_pos: start,
            token: 0,
            token_value: String::new(),
            token_flags: 0,
            raw_token_value: String::new(),
            language_version,
            language_variant,
            skip_trivia,
            in_jsdoc_type: 0,
            in_ets_context: false,
            comment_directives: Vec::new(),
        };
        s.set_text_pos(start);
        s
    }

    pub fn set_ets_context(&mut self, is_ets: bool) {
        self.in_ets_context = is_ets;
    }

    pub fn get_token_text(&self) -> String {
        substring(&self.text, self.token_pos, self.pos)
    }

    pub fn has_preceding_line_break(&self) -> bool {
        self.token_flags & 1 != 0
    }

    pub fn has_preceding_jsdoc_comment(&self) -> bool {
        self.token_flags & 2 != 0
    }

    pub fn is_identifier(&self) -> bool {
        self.token == 79 || self.token > 117
    }

    pub fn is_reserved_word(&self) -> bool {
        self.token >= 81 && self.token <= 117
    }

    pub fn is_unterminated(&self) -> bool {
        self.token_flags & 4 != 0
    }

    pub fn save_state(&self) -> ScannerState {
        ScannerState {
            pos: self.pos,
            start_pos: self.start_pos,
            token_pos: self.token_pos,
            token: self.token,
            token_value: self.token_value.clone(),
            token_flags: self.token_flags,
            raw_token_value: self.raw_token_value.clone(),
        }
    }

    pub fn restore_state(&mut self, s: ScannerState) {
        self.pos = s.pos;
        self.start_pos = s.start_pos;
        self.token_pos = s.token_pos;
        self.token = s.token;
        self.token_value = s.token_value;
        self.token_flags = s.token_flags;
        self.raw_token_value = s.raw_token_value;
    }

    pub fn set_text_pos(&mut self, text_pos: usize) {
        self.pos = text_pos;
        self.start_pos = text_pos;
        self.token_pos = text_pos;
        self.token = 0;
        self.token_value = String::new();
        self.token_flags = 0;
        self.raw_token_value = String::new();
    }

    pub fn set_script_target(&mut self, target: u32) {
        self.language_version = target;
    }

    pub fn set_language_variant(&mut self, variant: u32) {
        self.language_variant = variant;
    }

    pub fn set_in_jsdoc_type(&mut self, in_type: bool) {
        self.in_jsdoc_type += if in_type { 1 } else { -1 };
    }

    fn cc(&self, pos: usize) -> i32 {
        char_code_at(&self.text, pos)
    }

    fn cp(&self, pos: usize) -> i32 {
        code_point_at(&self.text, pos)
    }

    fn scan_number_fragment(&mut self) -> String {
        scan_number_fragment(self)
    }

    fn scan_number(&mut self) -> (u16, String) {
        let start = self.pos;
        let main_fragment = self.scan_number_fragment();
        let mut decimal_fragment: Option<String> = None;
        let mut scientific_fragment: Option<String> = None;
        if self.cc(self.pos) == 46 {
            self.pos += 1;
            decimal_fragment = Some(self.scan_number_fragment());
        }
        let mut end = self.pos;
        if self.cc(self.pos) == 69 || self.cc(self.pos) == 101 {
            self.pos += 1;
            self.token_flags |= 16;
            if self.cc(self.pos) == 43 || self.cc(self.pos) == 45 {
                self.pos += 1;
            }
            let pre_numeric_part = self.pos;
            let final_fragment = self.scan_number_fragment();
            if !final_fragment.is_empty() {
                scientific_fragment = Some(format!("{}{}", substring(&self.text, end, pre_numeric_part), final_fragment));
                end = self.pos;
            }
        }
        let result = if self.token_flags & 512 != 0 {
            let mut r = main_fragment.clone();
            if let Some(d) = &decimal_fragment {
                r.push('.');
                r.push_str(d);
            }
            if let Some(s) = &scientific_fragment {
                r.push_str(s);
            }
            r
        } else {
            substring(&self.text, start, end)
        };
        if decimal_fragment.is_some() || self.token_flags & 16 != 0 {
            self.check_for_identifier_start_after_numeric_literal(start, decimal_fragment.is_none() && (self.token_flags & 16 != 0));
            let value = js_number_to_string(&result);
            (8, value)
        } else {
            self.token_value = result;
            let typ = self.check_big_int_suffix();
            self.check_for_identifier_start_after_numeric_literal(start, false);
            (typ, self.token_value.clone())
        }
    }

    fn check_for_identifier_start_after_numeric_literal(&mut self, _numeric_start: usize, _is_scientific: bool) {
        if !is_identifier_start(self.cp(self.pos), self.language_version) {
            return;
        }
        let identifier_start = self.pos;
        let saved = self.save_state();
        let parts = self.scan_identifier_parts();
        let length = parts.chars().count();
        if length == 1 && self.cc(identifier_start) == 110 {
            self.restore_state(saved);
            self.pos = identifier_start;
            let _ = self.scan_identifier_parts();
        } else {
            self.restore_state(saved);
            self.pos = identifier_start;
        }
    }

    fn scan_octal_digits(&mut self) -> i64 {
        let start = self.pos;
        while is_octal_digit(self.cc(self.pos)) {
            self.pos += 1;
        }
        let s = substring(&self.text, start, self.pos);
        i64::from_str_radix(&s, 8).unwrap_or(0)
    }

    fn scan_hex_digits(&mut self, min_count: usize, scan_as_many_as_possible: bool, can_have_separators: bool) -> String {
        scan_hex_digits(self, min_count, scan_as_many_as_possible, can_have_separators)
    }

    fn scan_exact_number_of_hex_digits(&mut self, count: usize, can_have_separators: bool) -> i64 {
        let s = self.scan_hex_digits(count, false, can_have_separators);
        if s.is_empty() { -1 } else { i64::from_str_radix(&s, 16).unwrap_or(-1) }
    }

    fn scan_minimum_number_of_hex_digits(&mut self, count: usize, can_have_separators: bool) -> String {
        self.scan_hex_digits(count, true, can_have_separators)
    }

    fn scan_string(&mut self, jsx_attribute_string: bool) -> String {
        let quote = self.cc(self.pos);
        self.pos += 1;
        let mut result = String::new();
        let mut start = self.pos;
        loop {
            if self.pos >= self.end {
                result.push_str(&substring(&self.text, start, self.pos));
                self.token_flags |= 4;
                break;
            }
            let ch = self.cc(self.pos);
            if ch == quote {
                result.push_str(&substring(&self.text, start, self.pos));
                self.pos += 1;
                break;
            }
            if ch == 92 && !jsx_attribute_string {
                result.push_str(&substring(&self.text, start, self.pos));
                result.push_str(&self.scan_escape_sequence(false));
                start = self.pos;
                continue;
            }
            if is_line_break(ch) && !jsx_attribute_string {
                result.push_str(&substring(&self.text, start, self.pos));
                self.token_flags |= 4;
                break;
            }
            self.pos += 1;
        }
        result
    }

    fn scan_template_and_set_token_value(&mut self, is_tagged_template: bool) -> u16 {
        scan_template_and_set_token_value(self, is_tagged_template)
    }

    fn scan_escape_sequence(&mut self, is_tagged_template: bool) -> String {
        scan_escape_sequence(self, is_tagged_template)
    }

    fn scan_hexadecimal_escape(&mut self, num_digits: usize) -> String {
        let escaped_value = self.scan_exact_number_of_hex_digits(num_digits, false);
        if escaped_value >= 0 { utf16_encode_as_string(escaped_value as u32) } else { String::new() }
    }

    fn scan_extended_unicode_escape(&mut self) -> String {
        let escaped_value_string = self.scan_minimum_number_of_hex_digits(1, false);
        let escaped_value = if escaped_value_string.is_empty() {
            -1
        } else {
            i64::from_str_radix(&escaped_value_string, 16).unwrap_or(-1)
        };
        let mut is_invalid = false;
        if !(0..=1114111).contains(&escaped_value) {
            is_invalid = true;
        }
        if self.pos >= self.end {
            is_invalid = true;
        } else if self.cc(self.pos) == 125 {
            self.pos += 1;
        } else {
            is_invalid = true;
        }
        if is_invalid {
            return String::new();
        }
        utf16_encode_as_string(escaped_value as u32)
    }

    fn peek_unicode_escape(&mut self) -> i64 {
        if self.pos + 5 < self.end && self.cc(self.pos + 1) == 117 {
            let start = self.pos;
            self.pos += 2;
            let value = self.scan_exact_number_of_hex_digits(4, false);
            self.pos = start;
            return value;
        }
        -1
    }

    fn peek_extended_unicode_escape(&mut self) -> i64 {
        if self.cp(self.pos + 1) == 117 && self.cp(self.pos + 2) == 123 {
            let start = self.pos;
            self.pos += 3;
            let escaped_value_string = self.scan_minimum_number_of_hex_digits(1, false);
            let escaped_value = if escaped_value_string.is_empty() {
                -1
            } else {
                i64::from_str_radix(&escaped_value_string, 16).unwrap_or(-1)
            };
            self.pos = start;
            return escaped_value;
        }
        -1
    }

    fn scan_identifier_parts(&mut self) -> String {
        scan_identifier_parts(self)
    }

    fn get_identifier_token(&mut self) -> u16 {
        get_identifier_token(self)
    }

    fn scan_binary_or_octal_digits(&mut self, base: i32) -> String {
        scan_binary_or_octal_digits(self, base)
    }

    fn check_big_int_suffix(&mut self) -> u16 {
        if self.cc(self.pos) == 110 {
            self.token_value.push('n');
            if self.token_flags & 384 != 0 {
                self.token_value = format!("{}n", parse_pseudo_big_int(&self.token_value));
            }
            self.pos += 1;
            9
        } else {
            let numeric_value = if self.token_flags & 128 != 0 {
                i64::from_str_radix(&self.token_value[2..], 2).unwrap_or(0)
            } else if self.token_flags & 256 != 0 {
                i64::from_str_radix(&self.token_value[2..], 8).unwrap_or(0)
            } else {
                js_parse_number(&self.token_value) as i64
            };
            self.token_value = numeric_value.to_string();
            8
        }
    }

    pub fn scan(&mut self) -> u16 {
        scan(self)
    }

    fn scan_identifier(&mut self, start_character: i32, language_version: u32) -> u16 {
        scan_identifier(self, start_character, language_version)
    }

    pub fn re_scan_invalid_identifier(&mut self) -> u16 {
        self.pos = self.start_pos;
        self.token_pos = self.start_pos;
        self.token_flags = 0;
        let ch = self.cp(self.pos);
        let identifier_kind = self.scan_identifier(ch, 99);
        if identifier_kind != 0 {
            self.token = identifier_kind;
            return self.token;
        }
        self.pos += char_size(ch);
        self.token
    }

    pub fn re_scan_greater_token(&mut self) -> u16 {
        re_scan_greater_token(self)
    }

    pub fn re_scan_asterisk_equals_token(&mut self) -> u16 {
        self.pos = self.token_pos + 1;
        self.token = 63;
        self.token
    }

    pub fn re_scan_slash_token(&mut self) -> u16 {
        re_scan_slash_token(self)
    }

    pub fn re_scan_template_token(&mut self, is_tagged_template: bool) -> u16 {
        self.pos = self.token_pos;
        self.token = self.scan_template_and_set_token_value(is_tagged_template);
        self.token
    }

    pub fn re_scan_template_head_or_no_substitution_template(&mut self) -> u16 {
        self.pos = self.token_pos;
        self.token = self.scan_template_and_set_token_value(true);
        self.token
    }

    pub fn re_scan_less_than_token(&mut self) -> u16 {
        if self.token == 47 {
            self.pos = self.token_pos + 1;
            self.token = 29;
        }
        self.token
    }

    pub fn re_scan_hash_token(&mut self) -> u16 {
        if self.token == 80 {
            self.pos = self.token_pos + 1;
            self.token = 62;
        }
        self.token
    }

    pub fn re_scan_question_token(&mut self) -> u16 {
        self.pos = self.token_pos + 1;
        self.token = 57;
        self.token
    }

    pub fn scan_jsx_token(&mut self, allow_multiline_jsx_text: bool) -> u16 {
        scan_jsx_token(self, allow_multiline_jsx_text)
    }

    pub fn scan_jsx_identifier(&mut self) -> u16 {
        scan_jsx_identifier(self)
    }

    pub fn scan_jsx_attribute_value(&mut self) -> u16 {
        self.start_pos = self.pos;
        match self.cc(self.pos) {
            34 | 39 => {
                self.token_value = self.scan_string(true);
                self.token = 10;
                self.token
            }
            _ => self.scan(),
        }
    }

    pub fn re_scan_jsx_attribute_value(&mut self) -> u16 {
        self.pos = self.start_pos;
        self.token_pos = self.start_pos;
        self.scan_jsx_attribute_value()
    }

    pub fn re_scan_jsx_token(&mut self, allow_multiline_jsx_text: bool) -> u16 {
        self.pos = self.start_pos;
        self.token_pos = self.start_pos;
        self.scan_jsx_token(allow_multiline_jsx_text)
    }

    pub fn scan_jsdoc_token(&mut self) -> u16 {
        scan_jsdoc_token(self)
    }

    fn append_if_comment_directive(&mut self, line_start: usize, single_line: bool) {
        self.append_if_comment_directive_at(line_start, single_line);
    }

    fn append_if_comment_directive_at(&mut self, line_start: usize, single_line: bool) {
        let text_slice = substring(&self.text, line_start, self.pos);
        let trimmed = text_slice.trim_start();
        let kind = get_directive_from_comment(trimmed, single_line);
        if let Some(k) = kind {
            self.comment_directives.push(CommentDirective {
                range_pos: line_start,
                range_end: self.pos,
                kind: k,
            });
        }
    }
}

fn scan_number_fragment(scanner: &mut Scanner) -> String {
    let mut start = scanner.pos;
    let mut allow_separator = false;
    let mut is_previous_token_separator = false;
    let mut result = String::new();
    loop {
        let ch = scanner.cc(scanner.pos);
        if ch == 95 {
            scanner.token_flags |= 512;
            if allow_separator {
                allow_separator = false;
                is_previous_token_separator = true;
                result.push_str(&substring(&scanner.text, start, scanner.pos));
            } else if is_previous_token_separator {
            }
            scanner.pos += 1;
            start = scanner.pos;
            continue;
        }
        if is_digit(ch) {
            allow_separator = true;
            is_previous_token_separator = false;
            scanner.pos += 1;
            continue;
        }
        break;
    }
    result.push_str(&substring(&scanner.text, start, scanner.pos));
    result
}

fn scan_hex_digits(scanner: &mut Scanner, min_count: usize, scan_as_many_as_possible: bool, can_have_separators: bool) -> String {
    let mut value_chars: Vec<u16> = Vec::new();
    let mut allow_separator = false;
    let mut is_previous_token_separator = false;
    while value_chars.len() < min_count || scan_as_many_as_possible {
        let mut ch = scanner.cc(scanner.pos);
        if can_have_separators && ch == 95 {
            scanner.token_flags |= 512;
            if allow_separator {
                allow_separator = false;
                is_previous_token_separator = true;
            } else if is_previous_token_separator {
            }
            scanner.pos += 1;
            continue;
        }
        allow_separator = can_have_separators;
        if (65..=70).contains(&ch) {
            ch += 97 - 65;
        } else if !((48..=57).contains(&ch) || (97..=102).contains(&ch)) {
            break;
        }
        value_chars.push(ch as u16);
        scanner.pos += 1;
        is_previous_token_separator = false;
    }
    if value_chars.len() < min_count {
        value_chars.clear();
    }
    String::from_utf16_lossy(&value_chars)
}

fn scan_template_and_set_token_value(scanner: &mut Scanner, is_tagged_template: bool) -> u16 {
    let started_with_backtick = scanner.cc(scanner.pos) == 96;
    scanner.pos += 1;
    let mut start = scanner.pos;
    let raw_start = scanner.pos;
    let mut contents = String::new();
    let resulting_token;
    let raw_end;
    loop {
        if scanner.pos >= scanner.end {
            contents.push_str(&substring(&scanner.text, start, scanner.pos));
            scanner.token_flags |= 4;
            resulting_token = if started_with_backtick { 14 } else { 17 };
            raw_end = scanner.pos;
            break;
        }
        let curr = scanner.cc(scanner.pos);
        if curr == 96 {
            contents.push_str(&substring(&scanner.text, start, scanner.pos));
            raw_end = scanner.pos;
            scanner.pos += 1;
            resulting_token = if started_with_backtick { 14 } else { 17 };
            break;
        }
        if curr == 36 && scanner.pos + 1 < scanner.end && scanner.cc(scanner.pos + 1) == 123 {
            contents.push_str(&substring(&scanner.text, start, scanner.pos));
            raw_end = scanner.pos;
            scanner.pos += 2;
            resulting_token = if started_with_backtick { 15 } else { 16 };
            break;
        }
        if curr == 92 {
            contents.push_str(&substring(&scanner.text, start, scanner.pos));
            contents.push_str(&scanner.scan_escape_sequence(is_tagged_template));
            start = scanner.pos;
            continue;
        }
        if curr == 13 {
            contents.push_str(&substring(&scanner.text, start, scanner.pos));
            scanner.pos += 1;
            if scanner.pos < scanner.end && scanner.cc(scanner.pos) == 10 {
                scanner.pos += 1;
            }
            contents.push('\n');
            start = scanner.pos;
            continue;
        }
        scanner.pos += 1;
    }
    scanner.token_value = contents;
    scanner.raw_token_value = substring(&scanner.text, raw_start, raw_end);
    resulting_token
}

fn scan_escape_sequence(scanner: &mut Scanner, is_tagged_template: bool) -> String {
    let start = scanner.pos;
    scanner.pos += 1;
    if scanner.pos >= scanner.end {
        return String::new();
    }
    let ch = scanner.cc(scanner.pos);
    scanner.pos += 1;
    match ch {
        48 => {
            if is_tagged_template && scanner.pos < scanner.end && is_digit(scanner.cc(scanner.pos)) {
                scanner.pos += 1;
                scanner.token_flags |= 2048;
                return substring(&scanner.text, start, scanner.pos);
            }
            "\0".to_string()
        }
        98 => "\u{8}".to_string(),
        116 => "\t".to_string(),
        110 => "\n".to_string(),
        118 => "\u{b}".to_string(),
        102 => "\u{c}".to_string(),
        114 => "\r".to_string(),
        39 => "'".to_string(),
        34 => "\"".to_string(),
        117 => {
            if is_tagged_template {
                let limit = (scanner.pos + 4).min(scanner.end);
                if let Some(escape_pos) = (scanner.pos..limit).find(|&pos| !is_hex_digit(scanner.cc(pos)) && scanner.cc(pos) != 123) {
                    scanner.pos = escape_pos;
                    scanner.token_flags |= 2048;
                    return substring(&scanner.text, start, scanner.pos);
                }
            }
            if scanner.pos < scanner.end && scanner.cc(scanner.pos) == 123 {
                scanner.pos += 1;
                if is_tagged_template && !is_hex_digit(scanner.cc(scanner.pos)) {
                    scanner.token_flags |= 2048;
                    return substring(&scanner.text, start, scanner.pos);
                }
                if is_tagged_template && let Some(value) = validate_tagged_extended_escape(scanner, start) {
                    return value;
                }
                scanner.token_flags |= 8;
                return scanner.scan_extended_unicode_escape();
            }
            scanner.token_flags |= 1024;
            scanner.scan_hexadecimal_escape(4)
        }
        120 => {
            if is_tagged_template {
                if !is_hex_digit(scanner.cc(scanner.pos)) {
                    scanner.token_flags |= 2048;
                    return substring(&scanner.text, start, scanner.pos);
                } else if !is_hex_digit(scanner.cc(scanner.pos + 1)) {
                    scanner.pos += 1;
                    scanner.token_flags |= 2048;
                    return substring(&scanner.text, start, scanner.pos);
                }
            }
            scanner.scan_hexadecimal_escape(2)
        }
        13 => {
            if scanner.pos < scanner.end && scanner.cc(scanner.pos) == 10 {
                scanner.pos += 1;
            }
            String::new()
        }
        10 | 8232 | 8233 => String::new(),
        _ => utf16_encode_as_string(ch as u32),
    }
}

fn scan_identifier_parts(scanner: &mut Scanner) -> String {
    let mut result = String::new();
    let mut start = scanner.pos;
    while scanner.pos < scanner.end {
        let mut ch = scanner.cp(scanner.pos);
        if is_identifier_part(ch, scanner.language_version, scanner.language_variant) {
            scanner.pos += char_size(ch);
        } else if ch == 92 {
            ch = scanner.peek_extended_unicode_escape() as i32;
            if ch >= 0 && is_identifier_part(ch, scanner.language_version, scanner.language_variant) {
                scanner.pos += 3;
                scanner.token_flags |= 8;
                result.push_str(&scanner.scan_extended_unicode_escape());
                start = scanner.pos;
                continue;
            }
            ch = scanner.peek_unicode_escape() as i32;
            if !(ch >= 0 && is_identifier_part(ch, scanner.language_version, scanner.language_variant)) {
                break;
            }
            scanner.token_flags |= 1024;
            result.push_str(&substring(&scanner.text, start, scanner.pos));
            result.push_str(&utf16_encode_as_string(ch as u32));
            scanner.pos += 6;
            start = scanner.pos;
        } else {
            break;
        }
    }
    result.push_str(&substring(&scanner.text, start, scanner.pos));
    result
}

fn get_identifier_token(scanner: &mut Scanner) -> u16 {
    let len = scanner.token_value.chars().count();
    if !(2..=12).contains(&len) {
        scanner.token = 79;
        return scanner.token;
    }
    let ch = scanner.token_value.chars().next().unwrap() as i32;
    if !(97..=122).contains(&ch) {
        scanner.token = 79;
        return scanner.token;
    }
    let Some(keyword) = KEYWORDS.iter().find(|(k, _)| *k == scanner.token_value).map(|(_, v)| *v) else {
        scanner.token = 79;
        return scanner.token;
    };
    scanner.token = if keyword == 85 && !scanner.in_ets_context { 79 } else { keyword };
    scanner.token
}

fn scan_binary_or_octal_digits(scanner: &mut Scanner, base: i32) -> String {
    let mut value = String::new();
    let mut separator_allowed = false;
    let mut is_previous_token_separator = false;
    loop {
        let ch = scanner.cc(scanner.pos);
        if ch == 95 {
            scanner.token_flags |= 512;
            if separator_allowed {
                separator_allowed = false;
                is_previous_token_separator = true;
            } else if is_previous_token_separator {
            }
            scanner.pos += 1;
            continue;
        }
        separator_allowed = true;
        if !is_digit(ch) || ch - 48 >= base {
            break;
        }
        value.push(ch as u8 as char);
        scanner.pos += 1;
        is_previous_token_separator = false;
    }
    value
}

fn scan(scanner: &mut Scanner) -> u16 {
    scanner.start_pos = scanner.pos;
    scanner.token_flags = 0;
    let mut asterisk_seen = false;
    loop {
        scanner.token_pos = scanner.pos;
        if scanner.pos >= scanner.end {
            scanner.token = 1;
            return scanner.token;
        }
        let ch = scanner.cp(scanner.pos);
        if ch == 35 && scanner.pos == 0 && is_shebang_trivia(&scanner.text, scanner.pos) {
            scanner.pos = scan_shebang_trivia(&scanner.text, scanner.pos);
            if scanner.skip_trivia {
                continue;
            } else {
                scanner.token = 6;
                return scanner.token;
            }
        }
        match ch {
            10 | 13 => {
                scanner.token_flags |= 1;
                if scanner.skip_trivia {
                    scanner.pos += 1;
                    continue;
                }
                if ch == 13 && scanner.pos + 1 < scanner.end && scanner.cc(scanner.pos + 1) == 10 {
                    scanner.pos += 2;
                } else {
                    scanner.pos += 1;
                }
                scanner.token = 4;
                return scanner.token;
            }
            9 | 11 | 12 | 32 | 160 | 5760 | 8192 | 8193 | 8194 | 8195 | 8196 | 8197 | 8198 | 8199 | 8200 | 8201 | 8202 | 8203 | 8239 | 8287 | 12288 | 65279 => {
                if scanner.skip_trivia {
                    scanner.pos += 1;
                    continue;
                }
                while scanner.pos < scanner.end && is_white_space_single_line(scanner.cc(scanner.pos)) {
                    scanner.pos += 1;
                }
                scanner.token = 5;
                return scanner.token;
            }
            33 => {
                if scanner.cc(scanner.pos + 1) != 61 {
                    scanner.pos += 1;
                    scanner.token = 53;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 2) == 61 {
                    scanner.pos += 3;
                    scanner.token = 37;
                    return scanner.token;
                }
                scanner.pos += 2;
                scanner.token = 35;
                return scanner.token;
            }
            34 | 39 => {
                scanner.token_value = scanner.scan_string(false);
                scanner.token = 10;
                return scanner.token;
            }
            96 => {
                scanner.token = scanner.scan_template_and_set_token_value(false);
                return scanner.token;
            }
            37 => {
                if scanner.cc(scanner.pos + 1) == 61 {
                    scanner.pos += 2;
                    scanner.token = 69;
                    return scanner.token;
                }
                scanner.pos += 1;
                scanner.token = 44;
                return scanner.token;
            }
            38 => {
                if scanner.cc(scanner.pos + 1) == 38 && scanner.cc(scanner.pos + 2) == 61 {
                    scanner.pos += 3;
                    scanner.token = 76;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 1) == 38 {
                    scanner.pos += 2;
                    scanner.token = 55;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 1) == 61 {
                    scanner.pos += 2;
                    scanner.token = 73;
                    return scanner.token;
                }
                scanner.pos += 1;
                scanner.token = 50;
                return scanner.token;
            }
            40 => {
                scanner.pos += 1;
                scanner.token = 20;
                return scanner.token;
            }
            41 => {
                scanner.pos += 1;
                scanner.token = 21;
                return scanner.token;
            }
            42 => {
                if scanner.cc(scanner.pos + 1) == 61 {
                    scanner.pos += 2;
                    scanner.token = 66;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 1) == 42 && scanner.cc(scanner.pos + 2) == 61 {
                    scanner.pos += 3;
                    scanner.token = 67;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 1) == 42 {
                    scanner.pos += 2;
                    scanner.token = 42;
                    return scanner.token;
                }
                scanner.pos += 1;
                if scanner.in_jsdoc_type != 0 && !asterisk_seen && scanner.token_flags & 1 != 0 {
                    asterisk_seen = true;
                    continue;
                }
                scanner.token = 41;
                return scanner.token;
            }
            43 => {
                if scanner.cc(scanner.pos + 1) == 43 {
                    scanner.pos += 2;
                    scanner.token = 45;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 1) == 61 {
                    scanner.pos += 2;
                    scanner.token = 64;
                    return scanner.token;
                }
                scanner.pos += 1;
                scanner.token = 39;
                return scanner.token;
            }
            44 => {
                scanner.pos += 1;
                scanner.token = 27;
                return scanner.token;
            }
            45 => {
                if scanner.cc(scanner.pos + 1) == 45 {
                    scanner.pos += 2;
                    scanner.token = 46;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 1) == 61 {
                    scanner.pos += 2;
                    scanner.token = 65;
                    return scanner.token;
                }
                scanner.pos += 1;
                scanner.token = 40;
                return scanner.token;
            }
            46 => {
                if is_digit(scanner.cc(scanner.pos + 1)) {
                    let (_, value) = scanner.scan_number();
                    scanner.token_value = value;
                    scanner.token = 8;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 1) == 46 && scanner.cc(scanner.pos + 2) == 46 {
                    scanner.pos += 3;
                    scanner.token = 25;
                    return scanner.token;
                }
                scanner.pos += 1;
                scanner.token = 24;
                return scanner.token;
            }
            47 => {
                let is_line_comment = scanner.cc(scanner.pos + 1) == 47;
                if is_line_comment && let Some(token) = scan_line_comment_token(scanner) {
                    return token;
                }
                if is_line_comment {
                    continue;
                }
                let is_block_comment = scanner.cc(scanner.pos + 1) == 42;
                if is_block_comment && let Some(token) = scan_block_comment_token(scanner) {
                    return token;
                }
                if is_block_comment {
                    continue;
                }
                if scanner.cc(scanner.pos + 1) == 61 {
                    scanner.pos += 2;
                    scanner.token = 68;
                    return scanner.token;
                }
                scanner.pos += 1;
                scanner.token = 43;
                return scanner.token;
            }
            48 => {
                if scanner.pos + 2 < scanner.end && (scanner.cc(scanner.pos + 1) == 88 || scanner.cc(scanner.pos + 1) == 120) {
                    return scan_radix_number(scanner, 16, "0x", 64);
                }
                if scanner.pos + 2 < scanner.end && (scanner.cc(scanner.pos + 1) == 66 || scanner.cc(scanner.pos + 1) == 98) {
                    return scan_radix_number(scanner, 2, "0b", 128);
                }
                if scanner.pos + 2 < scanner.end && (scanner.cc(scanner.pos + 1) == 79 || scanner.cc(scanner.pos + 1) == 111) {
                    return scan_radix_number(scanner, 8, "0o", 256);
                }
                if scanner.pos + 1 < scanner.end && is_octal_digit(scanner.cc(scanner.pos + 1)) {
                    scanner.token_value = scanner.scan_octal_digits().to_string();
                    scanner.token_flags |= 32;
                    scanner.token = 8;
                    return scanner.token;
                }
                let (typ, value) = scanner.scan_number();
                scanner.token = typ;
                scanner.token_value = value;
                return scanner.token;
            }
            49..=57 => {
                let (typ, value) = scanner.scan_number();
                scanner.token = typ;
                scanner.token_value = value;
                return scanner.token;
            }
            58 => {
                scanner.pos += 1;
                scanner.token = 58;
                return scanner.token;
            }
            59 => {
                scanner.pos += 1;
                scanner.token = 26;
                return scanner.token;
            }
            60 => {
                let is_conflict_marker = is_conflict_marker_trivia(&scanner.text, scanner.pos);
                if is_conflict_marker && let Some(token) = scan_conflict_marker_token(scanner) {
                    return token;
                }
                if is_conflict_marker {
                    continue;
                }
                if scanner.cc(scanner.pos + 1) == 60 && scanner.cc(scanner.pos + 2) == 61 {
                    scanner.pos += 3;
                    scanner.token = 70;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 1) == 60 {
                    scanner.pos += 2;
                    scanner.token = 47;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 1) == 61 {
                    scanner.pos += 2;
                    scanner.token = 32;
                    return scanner.token;
                }
                if scanner.language_variant == 1 && scanner.cc(scanner.pos + 1) == 47 && scanner.cc(scanner.pos + 2) != 42 {
                    scanner.pos += 2;
                    scanner.token = 30;
                    return scanner.token;
                }
                scanner.pos += 1;
                scanner.token = 29;
                return scanner.token;
            }
            61 => {
                let is_conflict_marker = is_conflict_marker_trivia(&scanner.text, scanner.pos);
                if is_conflict_marker && let Some(token) = scan_conflict_marker_token(scanner) {
                    return token;
                }
                if is_conflict_marker {
                    continue;
                }
                if scanner.cc(scanner.pos + 1) == 61 && scanner.cc(scanner.pos + 2) == 61 {
                    scanner.pos += 3;
                    scanner.token = 36;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 1) == 61 {
                    scanner.pos += 2;
                    scanner.token = 34;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 1) == 62 {
                    scanner.pos += 2;
                    scanner.token = 38;
                    return scanner.token;
                }
                scanner.pos += 1;
                scanner.token = 63;
                return scanner.token;
            }
            62 => {
                let is_conflict_marker = is_conflict_marker_trivia(&scanner.text, scanner.pos);
                if is_conflict_marker && let Some(token) = scan_conflict_marker_token(scanner) {
                    return token;
                }
                if is_conflict_marker {
                    continue;
                }
                scanner.pos += 1;
                scanner.token = 31;
                return scanner.token;
            }
            63 => {
                if scanner.cc(scanner.pos + 1) == 46 && !is_digit(scanner.cc(scanner.pos + 2)) {
                    scanner.pos += 2;
                    scanner.token = 28;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 1) == 63 && scanner.cc(scanner.pos + 2) == 61 {
                    scanner.pos += 3;
                    scanner.token = 77;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 1) == 63 {
                    scanner.pos += 2;
                    scanner.token = 60;
                    return scanner.token;
                }
                scanner.pos += 1;
                scanner.token = 57;
                return scanner.token;
            }
            91 => {
                scanner.pos += 1;
                scanner.token = 22;
                return scanner.token;
            }
            93 => {
                scanner.pos += 1;
                scanner.token = 23;
                return scanner.token;
            }
            94 => {
                if scanner.cc(scanner.pos + 1) == 61 {
                    scanner.pos += 2;
                    scanner.token = 78;
                    return scanner.token;
                }
                scanner.pos += 1;
                scanner.token = 52;
                return scanner.token;
            }
            123 => {
                scanner.pos += 1;
                scanner.token = 18;
                return scanner.token;
            }
            124 => {
                let is_conflict_marker = is_conflict_marker_trivia(&scanner.text, scanner.pos);
                if is_conflict_marker && let Some(token) = scan_conflict_marker_token(scanner) {
                    return token;
                }
                if is_conflict_marker {
                    continue;
                }
                if scanner.cc(scanner.pos + 1) == 124 && scanner.cc(scanner.pos + 2) == 61 {
                    scanner.pos += 3;
                    scanner.token = 75;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 1) == 124 {
                    scanner.pos += 2;
                    scanner.token = 56;
                    return scanner.token;
                }
                if scanner.cc(scanner.pos + 1) == 61 {
                    scanner.pos += 2;
                    scanner.token = 74;
                    return scanner.token;
                }
                scanner.pos += 1;
                scanner.token = 51;
                return scanner.token;
            }
            125 => {
                scanner.pos += 1;
                scanner.token = 19;
                return scanner.token;
            }
            126 => {
                scanner.pos += 1;
                scanner.token = 54;
                return scanner.token;
            }
            64 => {
                scanner.pos += 1;
                scanner.token = 59;
                return scanner.token;
            }
            92 => {
                let extended = scanner.peek_extended_unicode_escape();
                if extended >= 0 && is_identifier_start(extended as i32, scanner.language_version) {
                    scanner.pos += 3;
                    scanner.token_flags |= 8;
                    scanner.token_value = format!("{}{}", scanner.scan_extended_unicode_escape(), scanner.scan_identifier_parts());
                    scanner.token = scanner.get_identifier_token();
                    return scanner.token;
                }
                let cooked = scanner.peek_unicode_escape();
                if cooked >= 0 && is_identifier_start(cooked as i32, scanner.language_version) {
                    scanner.pos += 6;
                    scanner.token_flags |= 1024;
                    scanner.token_value = format!("{}{}", utf16_encode_as_string(cooked as u32), scanner.scan_identifier_parts());
                    scanner.token = scanner.get_identifier_token();
                    return scanner.token;
                }
                scanner.pos += 1;
                scanner.token = 0;
                return scanner.token;
            }
            35 => {
                if scanner.pos != 0 && scanner.cc(scanner.pos + 1) == 33 {
                    scanner.pos += 1;
                    scanner.token = 0;
                    return scanner.token;
                }
                let char_after_hash = scanner.cp(scanner.pos + 1);
                if char_after_hash == 92
                    && let Some(token) = scan_hash_escape(scanner)
                {
                    return token;
                }
                if is_identifier_start(char_after_hash, scanner.language_version) {
                    scanner.pos += 1;
                    scanner.scan_identifier(char_after_hash, scanner.language_version);
                } else {
                    scanner.token_value = "#".to_string();
                    scanner.pos += 1;
                }
                scanner.token = 80;
                return scanner.token;
            }
            _ => {
                let identifier_kind = scanner.scan_identifier(ch, scanner.language_version);
                if identifier_kind != 0 {
                    scanner.token = identifier_kind;
                    return scanner.token;
                } else if is_white_space_single_line(ch) {
                    scanner.pos += char_size(ch);
                    continue;
                } else if is_line_break(ch) {
                    scanner.token_flags |= 1;
                    scanner.pos += char_size(ch);
                    continue;
                }
                let size = char_size(ch);
                scanner.pos += size;
                scanner.token = 0;
                return scanner.token;
            }
        }
    }
}

fn scan_identifier(scanner: &mut Scanner, start_character: i32, language_version: u32) -> u16 {
    let mut ch = start_character;
    if is_identifier_start(ch, language_version) {
        scanner.pos += char_size(ch);
        while scanner.pos < scanner.end {
            ch = scanner.cp(scanner.pos);
            if !is_identifier_part(ch, language_version, scanner.language_variant) {
                break;
            }
            scanner.pos += char_size(ch);
        }
        scanner.token_value = substring(&scanner.text, scanner.token_pos, scanner.pos);
        if ch == 92 {
            let parts = scanner.scan_identifier_parts();
            scanner.token_value.push_str(&parts);
        }
        return scanner.get_identifier_token();
    }
    0
}

fn re_scan_greater_token(scanner: &mut Scanner) -> u16 {
    if scanner.token != 31 {
        return scanner.token;
    }
    if scanner.cc(scanner.pos) == 62 {
        if scanner.cc(scanner.pos + 1) == 62 && scanner.cc(scanner.pos + 2) == 61 {
            scanner.pos += 3;
            scanner.token = 72;
            return scanner.token;
        }
        if scanner.cc(scanner.pos + 1) == 62 {
            scanner.pos += 2;
            scanner.token = 49;
            return scanner.token;
        }
        if scanner.cc(scanner.pos + 1) == 61 {
            scanner.pos += 2;
            scanner.token = 71;
            return scanner.token;
        }
        scanner.pos += 1;
        scanner.token = 48;
        return scanner.token;
    }
    if scanner.cc(scanner.pos) == 61 {
        scanner.pos += 1;
        scanner.token = 33;
        return scanner.token;
    }
    scanner.token
}

fn re_scan_slash_token(scanner: &mut Scanner) -> u16 {
    if scanner.token == 43 || scanner.token == 68 {
        let mut p = scanner.token_pos + 1;
        let mut in_escape = false;
        let mut in_character_class = false;
        loop {
            if p >= scanner.end {
                scanner.token_flags |= 4;
                break;
            }
            let ch = scanner.cc(p);
            if is_line_break(ch) {
                scanner.token_flags |= 4;
                break;
            }
            if in_escape {
                in_escape = false;
            } else if ch == 47 && !in_character_class {
                p += 1;
                break;
            } else if ch == 91 {
                in_character_class = true;
            } else if ch == 92 {
                in_escape = true;
            } else if ch == 93 {
                in_character_class = false;
            }
            p += 1;
        }
        while p < scanner.end && is_identifier_part(scanner.cc(p), scanner.language_version, scanner.language_variant) {
            p += 1;
        }
        scanner.pos = p;
        scanner.token_value = substring(&scanner.text, scanner.token_pos, scanner.pos);
        scanner.token = 13;
    }
    scanner.token
}

fn scan_jsx_token(scanner: &mut Scanner, allow_multiline_jsx_text: bool) -> u16 {
    scanner.start_pos = scanner.pos;
    scanner.token_pos = scanner.pos;
    if scanner.pos >= scanner.end {
        scanner.token = 1;
        return scanner.token;
    }
    let mut char = scanner.cc(scanner.pos);
    if char == 60 {
        if scanner.cc(scanner.pos + 1) == 47 {
            scanner.pos += 2;
            scanner.token = 30;
            return scanner.token;
        }
        scanner.pos += 1;
        scanner.token = 29;
        return scanner.token;
    }
    if char == 123 {
        scanner.pos += 1;
        scanner.token = 18;
        return scanner.token;
    }
    let mut first_non_whitespace: i64 = 0;
    while scanner.pos < scanner.end {
        char = scanner.cc(scanner.pos);
        if char == 123 {
            break;
        }
        if char == 60 {
            if is_conflict_marker_trivia(&scanner.text, scanner.pos) {
                scanner.pos = scan_conflict_marker_trivia(&scanner.text, scanner.pos);
                scanner.token = 7;
                return scanner.token;
            }
            break;
        }
        if is_line_break(char) && first_non_whitespace == 0 {
            first_non_whitespace = -1;
        } else if !allow_multiline_jsx_text && is_line_break(char) && first_non_whitespace > 0 {
            break;
        } else if !is_white_space_like(char) {
            first_non_whitespace = scanner.pos as i64;
        }
        scanner.pos += 1;
    }
    scanner.token_value = substring(&scanner.text, scanner.start_pos, scanner.pos);
    scanner.token = if first_non_whitespace == -1 { 12 } else { 11 };
    scanner.token
}

fn scan_jsx_identifier(scanner: &mut Scanner) -> u16 {
    if token_is_identifier_or_keyword(scanner.token) {
        let mut namespace_separator = false;
        while scanner.pos < scanner.end {
            let ch = scanner.cc(scanner.pos);
            if ch == 45 {
                scanner.token_value.push('-');
                scanner.pos += 1;
                continue;
            } else if ch == 58 && !namespace_separator {
                scanner.token_value.push(':');
                scanner.pos += 1;
                namespace_separator = true;
                scanner.token = 79;
                continue;
            }
            let old_pos = scanner.pos;
            let parts = scanner.scan_identifier_parts();
            scanner.token_value.push_str(&parts);
            if scanner.pos == old_pos {
                break;
            }
        }
        if scanner.token_value.ends_with(':') {
            scanner.token_value.pop();
            scanner.pos -= 1;
        }
        return scanner.get_identifier_token();
    }
    scanner.token
}

fn scan_jsdoc_token(scanner: &mut Scanner) -> u16 {
    scanner.start_pos = scanner.pos;
    scanner.token_pos = scanner.pos;
    scanner.token_flags = 0;
    if scanner.pos >= scanner.end {
        scanner.token = 1;
        return scanner.token;
    }
    let ch = scanner.cp(scanner.pos);
    scanner.pos += char_size(ch);
    match ch {
        9 | 11 | 12 | 32 => {
            while scanner.pos < scanner.end && is_white_space_single_line(scanner.cc(scanner.pos)) {
                scanner.pos += 1;
            }
            scanner.token = 5;
            return scanner.token;
        }
        64 => {
            scanner.token = 59;
            return scanner.token;
        }
        13 => {
            if scanner.cc(scanner.pos) == 10 {
                scanner.pos += 1;
            }
            scanner.token_flags |= 1;
            scanner.token = 4;
            return scanner.token;
        }
        10 => {
            scanner.token_flags |= 1;
            scanner.token = 4;
            return scanner.token;
        }
        42 => {
            scanner.token = 41;
            return scanner.token;
        }
        123 => {
            scanner.token = 18;
            return scanner.token;
        }
        125 => {
            scanner.token = 19;
            return scanner.token;
        }
        91 => {
            scanner.token = 22;
            return scanner.token;
        }
        93 => {
            scanner.token = 23;
            return scanner.token;
        }
        60 => {
            scanner.token = 29;
            return scanner.token;
        }
        62 => {
            scanner.token = 31;
            return scanner.token;
        }
        61 => {
            scanner.token = 63;
            return scanner.token;
        }
        44 => {
            scanner.token = 27;
            return scanner.token;
        }
        46 => {
            scanner.token = 24;
            return scanner.token;
        }
        96 => {
            scanner.token = 61;
            return scanner.token;
        }
        35 => {
            scanner.token = 62;
            return scanner.token;
        }
        92 => {
            scanner.pos -= 1;
            let extended = scanner.peek_extended_unicode_escape();
            if extended >= 0 && is_identifier_start(extended as i32, scanner.language_version) {
                scanner.pos += 3;
                scanner.token_flags |= 8;
                scanner.token_value = format!("{}{}", scanner.scan_extended_unicode_escape(), scanner.scan_identifier_parts());
                scanner.token = scanner.get_identifier_token();
                return scanner.token;
            }
            let cooked = scanner.peek_unicode_escape();
            if cooked >= 0 && is_identifier_start(cooked as i32, scanner.language_version) {
                scanner.pos += 6;
                scanner.token_flags |= 1024;
                scanner.token_value = format!("{}{}", utf16_encode_as_string(cooked as u32), scanner.scan_identifier_parts());
                scanner.token = scanner.get_identifier_token();
                return scanner.token;
            }
            scanner.pos += 1;
            scanner.token = 0;
            return scanner.token;
        }
        _ => {}
    }
    if is_identifier_start(ch, scanner.language_version) {
        let mut char = ch;
        while scanner.pos < scanner.end {
            char = scanner.cp(scanner.pos);
            if !(is_identifier_part(char, scanner.language_version, scanner.language_variant) || scanner.cc(scanner.pos) == 45) {
                break;
            }
            scanner.pos += char_size(char);
        }
        scanner.token_value = substring(&scanner.text, scanner.token_pos, scanner.pos);
        if char == 92 {
            let parts = scanner.scan_identifier_parts();
            scanner.token_value.push_str(&parts);
        }
        scanner.token = scanner.get_identifier_token();
        return scanner.token;
    }
    scanner.token = 0;
    scanner.token
}

fn scan_radix_number(scanner: &mut Scanner, base: i32, prefix: &str, flag: u32) -> u16 {
    scanner.pos += 2;
    let digits = if base == 16 {
        scanner.scan_minimum_number_of_hex_digits(1, true)
    } else {
        scanner.scan_binary_or_octal_digits(base)
    };
    let digits = if digits.is_empty() { "0".to_string() } else { digits };
    scanner.token_value = format!("{prefix}{digits}");
    scanner.token_flags |= flag;
    scanner.token = scanner.check_big_int_suffix();
    scanner.token
}

fn scan_line_comment_token(scanner: &mut Scanner) -> Option<u16> {
    scanner.pos += 2;
    while scanner.pos < scanner.end && !is_line_break(scanner.cc(scanner.pos)) {
        scanner.pos += 1;
    }
    scanner.append_if_comment_directive(scanner.token_pos, true);
    if scanner.skip_trivia {
        return None;
    }
    scanner.token = 2;
    Some(scanner.token)
}

fn scan_block_comment(scanner: &mut Scanner) -> bool {
    let mut comment_closed = false;
    let mut last_line_start = scanner.token_pos;
    while scanner.pos < scanner.end {
        let ch2 = scanner.cc(scanner.pos);
        if ch2 == 42 && scanner.cc(scanner.pos + 1) == 47 {
            scanner.pos += 2;
            comment_closed = true;
            break;
        }
        scanner.pos += 1;
        if is_line_break(ch2) {
            last_line_start = scanner.pos;
            scanner.token_flags |= 1;
        }
    }
    scanner.append_if_comment_directive_at(last_line_start, false);
    comment_closed
}

fn scan_block_comment_token(scanner: &mut Scanner) -> Option<u16> {
    scanner.pos += 2;
    if scanner.cc(scanner.pos) == 42 && scanner.cc(scanner.pos + 1) != 47 {
        scanner.token_flags |= 2;
    }
    let comment_closed = scan_block_comment(scanner);
    if scanner.skip_trivia {
        return None;
    }
    if !comment_closed {
        scanner.token_flags |= 4;
    }
    scanner.token = 3;
    Some(scanner.token)
}

fn scan_conflict_marker_token(scanner: &mut Scanner) -> Option<u16> {
    scanner.pos = scan_conflict_marker_trivia(&scanner.text, scanner.pos);
    if scanner.skip_trivia {
        return None;
    }
    scanner.token = 7;
    Some(scanner.token)
}

fn scan_hash_escape(scanner: &mut Scanner) -> Option<u16> {
    scanner.pos += 1;
    let extended = scanner.peek_extended_unicode_escape();
    if extended >= 0 && is_identifier_start(extended as i32, scanner.language_version) {
        scanner.pos += 3;
        scanner.token_flags |= 8;
        scanner.token_value = format!("#{}{}", scanner.scan_extended_unicode_escape(), scanner.scan_identifier_parts());
        scanner.token = 80;
        return Some(scanner.token);
    }
    let cooked = scanner.peek_unicode_escape();
    if cooked >= 0 && is_identifier_start(cooked as i32, scanner.language_version) {
        scanner.pos += 6;
        scanner.token_flags |= 1024;
        scanner.token_value = format!("#{}{}", utf16_encode_as_string(cooked as u32), scanner.scan_identifier_parts());
        scanner.token = 80;
        return Some(scanner.token);
    }
    scanner.pos -= 1;
    None
}

fn validate_tagged_extended_escape(scanner: &mut Scanner, start: usize) -> Option<String> {
    let save_pos = scanner.pos;
    let escaped_value_string = scanner.scan_minimum_number_of_hex_digits(1, false);
    let escaped_value = if escaped_value_string.is_empty() {
        -1
    } else {
        i64::from_str_radix(&escaped_value_string, 16).unwrap_or(-1)
    };
    if !is_code_point(escaped_value as i32) || scanner.cc(scanner.pos) != 125 {
        scanner.token_flags |= 2048;
        return Some(substring(&scanner.text, start, scanner.pos));
    }
    scanner.pos = save_pos;
    None
}

fn get_directive_from_comment(text: &str, single_line: bool) -> Option<u8> {
    let rest = if single_line {
        if let Some(r) = text.strip_prefix("///") { r } else { text.strip_prefix("//")? }
    } else {
        text.trim_start_matches(['/', '*'])
    };
    let rest = rest.trim_start();
    if rest.starts_with("@ts-expect-error") {
        Some(0)
    } else if rest.starts_with("@ts-ignore") {
        Some(1)
    } else {
        None
    }
}

fn js_parse_number(s: &str) -> f64 {
    let t = s.trim();
    if t.is_empty() {
        return 0.0;
    }
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return u64::from_str_radix(hex, 16).map(|v| v as f64).unwrap_or(f64::NAN);
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

fn js_number_to_string(s: &str) -> String {
    let n = js_parse_number(s);
    if n.is_nan() {
        return "NaN".to_string();
    }
    if n == n.trunc() && n.abs() < 1e21 {
        return format!("{}", n as i64);
    }
    format!("{}", n)
}

fn parse_pseudo_big_int(s: &str) -> String {
    let t = s.trim_end_matches('n');
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return u128::from_str_radix(hex, 16).map(|v| v.to_string()).unwrap_or_else(|_| "0".to_string());
    }
    if let Some(bin) = t.strip_prefix("0b").or_else(|| t.strip_prefix("0B")) {
        return u128::from_str_radix(bin, 2).map(|v| v.to_string()).unwrap_or_else(|_| "0".to_string());
    }
    if let Some(oct) = t.strip_prefix("0o").or_else(|| t.strip_prefix("0O")) {
        return u128::from_str_radix(oct, 8).map(|v| v.to_string()).unwrap_or_else(|_| "0".to_string());
    }
    t.to_string()
}
