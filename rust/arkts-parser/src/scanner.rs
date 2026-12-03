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
        let mut start = self.pos;
        let mut allow_separator = false;
        let mut is_previous_token_separator = false;
        let mut result = String::new();
        loop {
            let ch = self.cc(self.pos);
            if ch == 95 {
                self.token_flags |= 512;
                if allow_separator {
                    allow_separator = false;
                    is_previous_token_separator = true;
                    result.push_str(&substring(&self.text, start, self.pos));
                } else if is_previous_token_separator {
                } else {
                }
                self.pos += 1;
                start = self.pos;
                continue;
            }
            if is_digit(ch) {
                allow_separator = true;
                is_previous_token_separator = false;
                self.pos += 1;
                continue;
            }
            break;
        }
        result.push_str(&substring(&self.text, start, self.pos));
        result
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
        let mut value_chars: Vec<u16> = Vec::new();
        let mut allow_separator = false;
        let mut is_previous_token_separator = false;
        while value_chars.len() < min_count || scan_as_many_as_possible {
            let mut ch = self.cc(self.pos);
            if can_have_separators && ch == 95 {
                self.token_flags |= 512;
                if allow_separator {
                    allow_separator = false;
                    is_previous_token_separator = true;
                } else if is_previous_token_separator {
                } else {
                }
                self.pos += 1;
                continue;
            }
            allow_separator = can_have_separators;
            if (65..=70).contains(&ch) {
                ch += 97 - 65;
            } else if !((48..=57).contains(&ch) || (97..=102).contains(&ch)) {
                break;
            }
            value_chars.push(ch as u16);
            self.pos += 1;
            is_previous_token_separator = false;
        }
        if value_chars.len() < min_count {
            value_chars.clear();
        }
        String::from_utf16_lossy(&value_chars)
    }

    fn scan_exact_number_of_hex_digits(&mut self, count: usize, can_have_separators: bool) -> i64 {
        let s = self.scan_hex_digits(count, false, can_have_separators);
        if s.is_empty() {
            -1
        } else {
            i64::from_str_radix(&s, 16).unwrap_or(-1)
        }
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
        let started_with_backtick = self.cc(self.pos) == 96;
        self.pos += 1;
        let mut start = self.pos;
        let raw_start = self.pos;
        let mut contents = String::new();
        let resulting_token;
        let raw_end;
        loop {
            if self.pos >= self.end {
                contents.push_str(&substring(&self.text, start, self.pos));
                self.token_flags |= 4;
                resulting_token = if started_with_backtick { 14 } else { 17 };
                raw_end = self.pos;
                break;
            }
            let curr = self.cc(self.pos);
            if curr == 96 {
                contents.push_str(&substring(&self.text, start, self.pos));
                raw_end = self.pos;
                self.pos += 1;
                resulting_token = if started_with_backtick { 14 } else { 17 };
                break;
            }
            if curr == 36 && self.pos + 1 < self.end && self.cc(self.pos + 1) == 123 {
                contents.push_str(&substring(&self.text, start, self.pos));
                raw_end = self.pos;
                self.pos += 2;
                resulting_token = if started_with_backtick { 15 } else { 16 };
                break;
            }
            if curr == 92 {
                contents.push_str(&substring(&self.text, start, self.pos));
                contents.push_str(&self.scan_escape_sequence(is_tagged_template));
                start = self.pos;
                continue;
            }
            if curr == 13 {
                contents.push_str(&substring(&self.text, start, self.pos));
                self.pos += 1;
                if self.pos < self.end && self.cc(self.pos) == 10 {
                    self.pos += 1;
                }
                contents.push('\n');
                start = self.pos;
                continue;
            }
            self.pos += 1;
        }
        self.token_value = contents;
        self.raw_token_value = substring(&self.text, raw_start, raw_end);
        resulting_token
    }

    fn scan_escape_sequence(&mut self, is_tagged_template: bool) -> String {
        let start = self.pos;
        self.pos += 1;
        if self.pos >= self.end {
            return String::new();
        }
        let ch = self.cc(self.pos);
        self.pos += 1;
        match ch {
            48 => {
                if is_tagged_template && self.pos < self.end && is_digit(self.cc(self.pos)) {
                    self.pos += 1;
                    self.token_flags |= 2048;
                    return substring(&self.text, start, self.pos);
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
                    let mut escape_pos = self.pos;
                    while escape_pos < self.pos + 4 {
                        if escape_pos < self.end && !is_hex_digit(self.cc(escape_pos)) && self.cc(escape_pos) != 123 {
                            self.pos = escape_pos;
                            self.token_flags |= 2048;
                            return substring(&self.text, start, self.pos);
                        }
                        escape_pos += 1;
                    }
                }
                if self.pos < self.end && self.cc(self.pos) == 123 {
                    self.pos += 1;
                    if is_tagged_template && !is_hex_digit(self.cc(self.pos)) {
                        self.token_flags |= 2048;
                        return substring(&self.text, start, self.pos);
                    }
                    if is_tagged_template {
                        let save_pos = self.pos;
                        let escaped_value_string = self.scan_minimum_number_of_hex_digits(1, false);
                        let escaped_value = if escaped_value_string.is_empty() { -1 } else { i64::from_str_radix(&escaped_value_string, 16).unwrap_or(-1) };
                        if !is_code_point(escaped_value as i32) || self.cc(self.pos) != 125 {
                            self.token_flags |= 2048;
                            return substring(&self.text, start, self.pos);
                        } else {
                            self.pos = save_pos;
                        }
                    }
                    self.token_flags |= 8;
                    return self.scan_extended_unicode_escape();
                }
                self.token_flags |= 1024;
                self.scan_hexadecimal_escape(4)
            }
            120 => {
                if is_tagged_template {
                    if !is_hex_digit(self.cc(self.pos)) {
                        self.token_flags |= 2048;
                        return substring(&self.text, start, self.pos);
                    } else if !is_hex_digit(self.cc(self.pos + 1)) {
                        self.pos += 1;
                        self.token_flags |= 2048;
                        return substring(&self.text, start, self.pos);
                    }
                }
                self.scan_hexadecimal_escape(2)
            }
            13 => {
                if self.pos < self.end && self.cc(self.pos) == 10 {
                    self.pos += 1;
                }
                String::new()
            }
            10 | 8232 | 8233 => String::new(),
            _ => utf16_encode_as_string(ch as u32),
        }
    }

    fn scan_hexadecimal_escape(&mut self, num_digits: usize) -> String {
        let escaped_value = self.scan_exact_number_of_hex_digits(num_digits, false);
        if escaped_value >= 0 {
            utf16_encode_as_string(escaped_value as u32)
        } else {
            String::new()
        }
    }

    fn scan_extended_unicode_escape(&mut self) -> String {
        let escaped_value_string = self.scan_minimum_number_of_hex_digits(1, false);
        let escaped_value = if escaped_value_string.is_empty() { -1 } else { i64::from_str_radix(&escaped_value_string, 16).unwrap_or(-1) };
        let mut is_invalid = false;
        if escaped_value < 0 {
            is_invalid = true;
        } else if escaped_value > 1114111 {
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
            let escaped_value = if escaped_value_string.is_empty() { -1 } else { i64::from_str_radix(&escaped_value_string, 16).unwrap_or(-1) };
            self.pos = start;
            return escaped_value;
        }
        -1
    }

    fn scan_identifier_parts(&mut self) -> String {
        let mut result = String::new();
        let mut start = self.pos;
        while self.pos < self.end {
            let mut ch = self.cp(self.pos);
            if is_identifier_part(ch, self.language_version, self.language_variant) {
                self.pos += char_size(ch);
            } else if ch == 92 {
                ch = self.peek_extended_unicode_escape() as i32;
                if ch >= 0 && is_identifier_part(ch, self.language_version, self.language_variant) {
                    self.pos += 3;
                    self.token_flags |= 8;
                    result.push_str(&self.scan_extended_unicode_escape());
                    start = self.pos;
                    continue;
                }
                ch = self.peek_unicode_escape() as i32;
                if !(ch >= 0 && is_identifier_part(ch, self.language_version, self.language_variant)) {
                    break;
                }
                self.token_flags |= 1024;
                result.push_str(&substring(&self.text, start, self.pos));
                result.push_str(&utf16_encode_as_string(ch as u32));
                self.pos += 6;
                start = self.pos;
            } else {
                break;
            }
        }
        result.push_str(&substring(&self.text, start, self.pos));
        result
    }

    fn get_identifier_token(&mut self) -> u16 {
        let len = self.token_value.chars().count();
        if (2..=12).contains(&len) {
            let ch = self.token_value.chars().next().unwrap() as i32;
            if (97..=122).contains(&ch) {
                if let Some(keyword) = KEYWORDS.iter().find(|(k, _)| *k == self.token_value).map(|(_, v)| *v) {
                    self.token = keyword;
                    if keyword == 85 && !self.in_ets_context {
                        self.token = 79;
                    }
                    return self.token;
                }
            }
        }
        self.token = 79;
        self.token
    }

    fn scan_binary_or_octal_digits(&mut self, base: i32) -> String {
        let mut value = String::new();
        let mut separator_allowed = false;
        let mut is_previous_token_separator = false;
        loop {
            let ch = self.cc(self.pos);
            if ch == 95 {
                self.token_flags |= 512;
                if separator_allowed {
                    separator_allowed = false;
                    is_previous_token_separator = true;
                } else if is_previous_token_separator {
                } else {
                }
                self.pos += 1;
                continue;
            }
            separator_allowed = true;
            if !is_digit(ch) || ch - 48 >= base {
                break;
            }
            value.push(ch as u8 as char);
            self.pos += 1;
            is_previous_token_separator = false;
        }
        value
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
        self.start_pos = self.pos;
        self.token_flags = 0;
        let mut asterisk_seen = false;
        loop {
            self.token_pos = self.pos;
            if self.pos >= self.end {
                self.token = 1;
                return self.token;
            }
            let ch = self.cp(self.pos);
            if ch == 35 && self.pos == 0 && is_shebang_trivia(&self.text, self.pos) {
                self.pos = scan_shebang_trivia(&self.text, self.pos);
                if self.skip_trivia {
                    continue;
                } else {
                    self.token = 6;
                    return self.token;
                }
            }
            match ch {
                10 | 13 => {
                    self.token_flags |= 1;
                    if self.skip_trivia {
                        self.pos += 1;
                        continue;
                    } else {
                        if ch == 13 && self.pos + 1 < self.end && self.cc(self.pos + 1) == 10 {
                            self.pos += 2;
                        } else {
                            self.pos += 1;
                        }
                        self.token = 4;
                        return self.token;
                    }
                }
                9 | 11 | 12 | 32 | 160 | 5760 | 8192 | 8193 | 8194 | 8195 | 8196 | 8197 | 8198 | 8199 | 8200 | 8201 | 8202 | 8203 | 8239 | 8287 | 12288 | 65279 => {
                    if self.skip_trivia {
                        self.pos += 1;
                        continue;
                    } else {
                        while self.pos < self.end && is_white_space_single_line(self.cc(self.pos)) {
                            self.pos += 1;
                        }
                        self.token = 5;
                        return self.token;
                    }
                }
                33 => {
                    if self.cc(self.pos + 1) == 61 {
                        if self.cc(self.pos + 2) == 61 {
                            self.pos += 3;
                            self.token = 37;
                            return self.token;
                        }
                        self.pos += 2;
                        self.token = 35;
                        return self.token;
                    }
                    self.pos += 1;
                    self.token = 53;
                    return self.token;
                }
                34 | 39 => {
                    self.token_value = self.scan_string(false);
                    self.token = 10;
                    return self.token;
                }
                96 => {
                    self.token = self.scan_template_and_set_token_value(false);
                    return self.token;
                }
                37 => {
                    if self.cc(self.pos + 1) == 61 {
                        self.pos += 2;
                        self.token = 69;
                        return self.token;
                    }
                    self.pos += 1;
                    self.token = 44;
                    return self.token;
                }
                38 => {
                    if self.cc(self.pos + 1) == 38 {
                        if self.cc(self.pos + 2) == 61 {
                            self.pos += 3;
                            self.token = 76;
                            return self.token;
                        }
                        self.pos += 2;
                        self.token = 55;
                        return self.token;
                    }
                    if self.cc(self.pos + 1) == 61 {
                        self.pos += 2;
                        self.token = 73;
                        return self.token;
                    }
                    self.pos += 1;
                    self.token = 50;
                    return self.token;
                }
                40 => {
                    self.pos += 1;
                    self.token = 20;
                    return self.token;
                }
                41 => {
                    self.pos += 1;
                    self.token = 21;
                    return self.token;
                }
                42 => {
                    if self.cc(self.pos + 1) == 61 {
                        self.pos += 2;
                        self.token = 66;
                        return self.token;
                    }
                    if self.cc(self.pos + 1) == 42 {
                        if self.cc(self.pos + 2) == 61 {
                            self.pos += 3;
                            self.token = 67;
                            return self.token;
                        }
                        self.pos += 2;
                        self.token = 42;
                        return self.token;
                    }
                    self.pos += 1;
                    if self.in_jsdoc_type != 0 && !asterisk_seen && self.token_flags & 1 != 0 {
                        asterisk_seen = true;
                        continue;
                    }
                    self.token = 41;
                    return self.token;
                }
                43 => {
                    if self.cc(self.pos + 1) == 43 {
                        self.pos += 2;
                        self.token = 45;
                        return self.token;
                    }
                    if self.cc(self.pos + 1) == 61 {
                        self.pos += 2;
                        self.token = 64;
                        return self.token;
                    }
                    self.pos += 1;
                    self.token = 39;
                    return self.token;
                }
                44 => {
                    self.pos += 1;
                    self.token = 27;
                    return self.token;
                }
                45 => {
                    if self.cc(self.pos + 1) == 45 {
                        self.pos += 2;
                        self.token = 46;
                        return self.token;
                    }
                    if self.cc(self.pos + 1) == 61 {
                        self.pos += 2;
                        self.token = 65;
                        return self.token;
                    }
                    self.pos += 1;
                    self.token = 40;
                    return self.token;
                }
                46 => {
                    if is_digit(self.cc(self.pos + 1)) {
                        let (_, value) = self.scan_number();
                        self.token_value = value;
                        self.token = 8;
                        return self.token;
                    }
                    if self.cc(self.pos + 1) == 46 && self.cc(self.pos + 2) == 46 {
                        self.pos += 3;
                        self.token = 25;
                        return self.token;
                    }
                    self.pos += 1;
                    self.token = 24;
                    return self.token;
                }
                47 => {
                    if self.cc(self.pos + 1) == 47 {
                        self.pos += 2;
                        while self.pos < self.end {
                            if is_line_break(self.cc(self.pos)) {
                                break;
                            }
                            self.pos += 1;
                        }
                        self.append_if_comment_directive(self.token_pos, true);
                        if self.skip_trivia {
                            continue;
                        } else {
                            self.token = 2;
                            return self.token;
                        }
                    }
                    if self.cc(self.pos + 1) == 42 {
                        self.pos += 2;
                        if self.cc(self.pos) == 42 && self.cc(self.pos + 1) != 47 {
                            self.token_flags |= 2;
                        }
                        let mut comment_closed = false;
                        let mut last_line_start = self.token_pos;
                        while self.pos < self.end {
                            let ch2 = self.cc(self.pos);
                            if ch2 == 42 && self.cc(self.pos + 1) == 47 {
                                self.pos += 2;
                                comment_closed = true;
                                break;
                            }
                            self.pos += 1;
                            if is_line_break(ch2) {
                                last_line_start = self.pos;
                                self.token_flags |= 1;
                            }
                        }
                        self.append_if_comment_directive_at(last_line_start, false);
                        if self.skip_trivia {
                            continue;
                        } else {
                            if !comment_closed {
                                self.token_flags |= 4;
                            }
                            self.token = 3;
                            return self.token;
                        }
                    }
                    if self.cc(self.pos + 1) == 61 {
                        self.pos += 2;
                        self.token = 68;
                        return self.token;
                    }
                    self.pos += 1;
                    self.token = 43;
                    return self.token;
                }
                48 => {
                    if self.pos + 2 < self.end && (self.cc(self.pos + 1) == 88 || self.cc(self.pos + 1) == 120) {
                        self.pos += 2;
                        self.token_value = self.scan_minimum_number_of_hex_digits(1, true);
                        if self.token_value.is_empty() {
                            self.token_value = "0".to_string();
                        }
                        self.token_value = format!("0x{}", self.token_value);
                        self.token_flags |= 64;
                        self.token = self.check_big_int_suffix();
                        return self.token;
                    } else if self.pos + 2 < self.end && (self.cc(self.pos + 1) == 66 || self.cc(self.pos + 1) == 98) {
                        self.pos += 2;
                        self.token_value = self.scan_binary_or_octal_digits(2);
                        if self.token_value.is_empty() {
                            self.token_value = "0".to_string();
                        }
                        self.token_value = format!("0b{}", self.token_value);
                        self.token_flags |= 128;
                        self.token = self.check_big_int_suffix();
                        return self.token;
                    } else if self.pos + 2 < self.end && (self.cc(self.pos + 1) == 79 || self.cc(self.pos + 1) == 111) {
                        self.pos += 2;
                        self.token_value = self.scan_binary_or_octal_digits(8);
                        if self.token_value.is_empty() {
                            self.token_value = "0".to_string();
                        }
                        self.token_value = format!("0o{}", self.token_value);
                        self.token_flags |= 256;
                        self.token = self.check_big_int_suffix();
                        return self.token;
                    }
                    if self.pos + 1 < self.end && is_octal_digit(self.cc(self.pos + 1)) {
                        self.token_value = self.scan_octal_digits().to_string();
                        self.token_flags |= 32;
                        self.token = 8;
                        return self.token;
                    }
                    let (typ, value) = self.scan_number();
                    self.token = typ;
                    self.token_value = value;
                    return self.token;
                }
                49 | 50 | 51 | 52 | 53 | 54 | 55 | 56 | 57 => {
                    let (typ, value) = self.scan_number();
                    self.token = typ;
                    self.token_value = value;
                    return self.token;
                }
                58 => {
                    self.pos += 1;
                    self.token = 58;
                    return self.token;
                }
                59 => {
                    self.pos += 1;
                    self.token = 26;
                    return self.token;
                }
                60 => {
                    if is_conflict_marker_trivia(&self.text, self.pos) {
                        self.pos = scan_conflict_marker_trivia(&self.text, self.pos);
                        if self.skip_trivia {
                            continue;
                        } else {
                            self.token = 7;
                            return self.token;
                        }
                    }
                    if self.cc(self.pos + 1) == 60 {
                        if self.cc(self.pos + 2) == 61 {
                            self.pos += 3;
                            self.token = 70;
                            return self.token;
                        }
                        self.pos += 2;
                        self.token = 47;
                        return self.token;
                    }
                    if self.cc(self.pos + 1) == 61 {
                        self.pos += 2;
                        self.token = 32;
                        return self.token;
                    }
                    if self.language_variant == 1 && self.cc(self.pos + 1) == 47 && self.cc(self.pos + 2) != 42 {
                        self.pos += 2;
                        self.token = 30;
                        return self.token;
                    }
                    self.pos += 1;
                    self.token = 29;
                    return self.token;
                }
                61 => {
                    if is_conflict_marker_trivia(&self.text, self.pos) {
                        self.pos = scan_conflict_marker_trivia(&self.text, self.pos);
                        if self.skip_trivia {
                            continue;
                        } else {
                            self.token = 7;
                            return self.token;
                        }
                    }
                    if self.cc(self.pos + 1) == 61 {
                        if self.cc(self.pos + 2) == 61 {
                            self.pos += 3;
                            self.token = 36;
                            return self.token;
                        }
                        self.pos += 2;
                        self.token = 34;
                        return self.token;
                    }
                    if self.cc(self.pos + 1) == 62 {
                        self.pos += 2;
                        self.token = 38;
                        return self.token;
                    }
                    self.pos += 1;
                    self.token = 63;
                    return self.token;
                }
                62 => {
                    if is_conflict_marker_trivia(&self.text, self.pos) {
                        self.pos = scan_conflict_marker_trivia(&self.text, self.pos);
                        if self.skip_trivia {
                            continue;
                        } else {
                            self.token = 7;
                            return self.token;
                        }
                    }
                    self.pos += 1;
                    self.token = 31;
                    return self.token;
                }
                63 => {
                    if self.cc(self.pos + 1) == 46 && !is_digit(self.cc(self.pos + 2)) {
                        self.pos += 2;
                        self.token = 28;
                        return self.token;
                    }
                    if self.cc(self.pos + 1) == 63 {
                        if self.cc(self.pos + 2) == 61 {
                            self.pos += 3;
                            self.token = 77;
                            return self.token;
                        }
                        self.pos += 2;
                        self.token = 60;
                        return self.token;
                    }
                    self.pos += 1;
                    self.token = 57;
                    return self.token;
                }
                91 => {
                    self.pos += 1;
                    self.token = 22;
                    return self.token;
                }
                93 => {
                    self.pos += 1;
                    self.token = 23;
                    return self.token;
                }
                94 => {
                    if self.cc(self.pos + 1) == 61 {
                        self.pos += 2;
                        self.token = 78;
                        return self.token;
                    }
                    self.pos += 1;
                    self.token = 52;
                    return self.token;
                }
                123 => {
                    self.pos += 1;
                    self.token = 18;
                    return self.token;
                }
                124 => {
                    if is_conflict_marker_trivia(&self.text, self.pos) {
                        self.pos = scan_conflict_marker_trivia(&self.text, self.pos);
                        if self.skip_trivia {
                            continue;
                        } else {
                            self.token = 7;
                            return self.token;
                        }
                    }
                    if self.cc(self.pos + 1) == 124 {
                        if self.cc(self.pos + 2) == 61 {
                            self.pos += 3;
                            self.token = 75;
                            return self.token;
                        }
                        self.pos += 2;
                        self.token = 56;
                        return self.token;
                    }
                    if self.cc(self.pos + 1) == 61 {
                        self.pos += 2;
                        self.token = 74;
                        return self.token;
                    }
                    self.pos += 1;
                    self.token = 51;
                    return self.token;
                }
                125 => {
                    self.pos += 1;
                    self.token = 19;
                    return self.token;
                }
                126 => {
                    self.pos += 1;
                    self.token = 54;
                    return self.token;
                }
                64 => {
                    self.pos += 1;
                    self.token = 59;
                    return self.token;
                }
                92 => {
                    let extended = self.peek_extended_unicode_escape();
                    if extended >= 0 && is_identifier_start(extended as i32, self.language_version) {
                        self.pos += 3;
                        self.token_flags |= 8;
                        self.token_value = format!("{}{}", self.scan_extended_unicode_escape(), self.scan_identifier_parts());
                        self.token = self.get_identifier_token();
                        return self.token;
                    }
                    let cooked = self.peek_unicode_escape();
                    if cooked >= 0 && is_identifier_start(cooked as i32, self.language_version) {
                        self.pos += 6;
                        self.token_flags |= 1024;
                        self.token_value = format!("{}{}", utf16_encode_as_string(cooked as u32), self.scan_identifier_parts());
                        self.token = self.get_identifier_token();
                        return self.token;
                    }
                    self.pos += 1;
                    self.token = 0;
                    return self.token;
                }
                35 => {
                    if self.pos != 0 && self.cc(self.pos + 1) == 33 {
                        self.pos += 1;
                        self.token = 0;
                        return self.token;
                    }
                    let char_after_hash = self.cp(self.pos + 1);
                    if char_after_hash == 92 {
                        self.pos += 1;
                        let extended2 = self.peek_extended_unicode_escape();
                        if extended2 >= 0 && is_identifier_start(extended2 as i32, self.language_version) {
                            self.pos += 3;
                            self.token_flags |= 8;
                            self.token_value = format!("#{}{}", self.scan_extended_unicode_escape(), self.scan_identifier_parts());
                            self.token = 80;
                            return self.token;
                        }
                        let cooked2 = self.peek_unicode_escape();
                        if cooked2 >= 0 && is_identifier_start(cooked2 as i32, self.language_version) {
                            self.pos += 6;
                            self.token_flags |= 1024;
                            self.token_value = format!("#{}{}", utf16_encode_as_string(cooked2 as u32), self.scan_identifier_parts());
                            self.token = 80;
                            return self.token;
                        }
                        self.pos -= 1;
                    }
                    if is_identifier_start(char_after_hash, self.language_version) {
                        self.pos += 1;
                        self.scan_identifier(char_after_hash, self.language_version);
                    } else {
                        self.token_value = "#".to_string();
                        self.pos += 1;
                    }
                    self.token = 80;
                    return self.token;
                }
                _ => {
                    let identifier_kind = self.scan_identifier(ch, self.language_version);
                    if identifier_kind != 0 {
                        self.token = identifier_kind;
                        return self.token;
                    } else if is_white_space_single_line(ch) {
                        self.pos += char_size(ch);
                        continue;
                    } else if is_line_break(ch) {
                        self.token_flags |= 1;
                        self.pos += char_size(ch);
                        continue;
                    }
                    let size = char_size(ch);
                    self.pos += size;
                    self.token = 0;
                    return self.token;
                }
            }
        }
    }

    fn scan_identifier(&mut self, start_character: i32, language_version: u32) -> u16 {
        let mut ch = start_character;
        if is_identifier_start(ch, language_version) {
            self.pos += char_size(ch);
            while self.pos < self.end {
                ch = self.cp(self.pos);
                if !is_identifier_part(ch, language_version, self.language_variant) {
                    break;
                }
                self.pos += char_size(ch);
            }
            self.token_value = substring(&self.text, self.token_pos, self.pos);
            if ch == 92 {
                let parts = self.scan_identifier_parts();
                self.token_value.push_str(&parts);
            }
            return self.get_identifier_token();
        }
        0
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
        if self.token == 31 {
            if self.cc(self.pos) == 62 {
                if self.cc(self.pos + 1) == 62 {
                    if self.cc(self.pos + 2) == 61 {
                        self.pos += 3;
                        self.token = 72;
                        return self.token;
                    }
                    self.pos += 2;
                    self.token = 49;
                    return self.token;
                }
                if self.cc(self.pos + 1) == 61 {
                    self.pos += 2;
                    self.token = 71;
                    return self.token;
                }
                self.pos += 1;
                self.token = 48;
                return self.token;
            }
            if self.cc(self.pos) == 61 {
                self.pos += 1;
                self.token = 33;
                return self.token;
            }
        }
        self.token
    }

    pub fn re_scan_asterisk_equals_token(&mut self) -> u16 {
        self.pos = self.token_pos + 1;
        self.token = 63;
        self.token
    }

    pub fn re_scan_slash_token(&mut self) -> u16 {
        if self.token == 43 || self.token == 68 {
            let mut p = self.token_pos + 1;
            let mut in_escape = false;
            let mut in_character_class = false;
            loop {
                if p >= self.end {
                    self.token_flags |= 4;
                    break;
                }
                let ch = self.cc(p);
                if is_line_break(ch) {
                    self.token_flags |= 4;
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
            while p < self.end && is_identifier_part(self.cc(p), self.language_version, self.language_variant) {
                p += 1;
            }
            self.pos = p;
            self.token_value = substring(&self.text, self.token_pos, self.pos);
            self.token = 13;
        }
        self.token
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
        self.start_pos = self.pos;
        self.token_pos = self.pos;
        if self.pos >= self.end {
            self.token = 1;
            return self.token;
        }
        let mut char = self.cc(self.pos);
        if char == 60 {
            if self.cc(self.pos + 1) == 47 {
                self.pos += 2;
                self.token = 30;
                return self.token;
            }
            self.pos += 1;
            self.token = 29;
            return self.token;
        }
        if char == 123 {
            self.pos += 1;
            self.token = 18;
            return self.token;
        }
        let mut first_non_whitespace: i64 = 0;
        while self.pos < self.end {
            char = self.cc(self.pos);
            if char == 123 {
                break;
            }
            if char == 60 {
                if is_conflict_marker_trivia(&self.text, self.pos) {
                    self.pos = scan_conflict_marker_trivia(&self.text, self.pos);
                    self.token = 7;
                    return self.token;
                }
                break;
            }
            if is_line_break(char) && first_non_whitespace == 0 {
                first_non_whitespace = -1;
            } else if !allow_multiline_jsx_text && is_line_break(char) && first_non_whitespace > 0 {
                break;
            } else if !is_white_space_like(char) {
                first_non_whitespace = self.pos as i64;
            }
            self.pos += 1;
        }
        self.token_value = substring(&self.text, self.start_pos, self.pos);
        self.token = if first_non_whitespace == -1 { 12 } else { 11 };
        self.token
    }

    pub fn scan_jsx_identifier(&mut self) -> u16 {
        if token_is_identifier_or_keyword(self.token) {
            let mut namespace_separator = false;
            while self.pos < self.end {
                let ch = self.cc(self.pos);
                if ch == 45 {
                    self.token_value.push('-');
                    self.pos += 1;
                    continue;
                } else if ch == 58 && !namespace_separator {
                    self.token_value.push(':');
                    self.pos += 1;
                    namespace_separator = true;
                    self.token = 79;
                    continue;
                }
                let old_pos = self.pos;
                let parts = self.scan_identifier_parts();
                self.token_value.push_str(&parts);
                if self.pos == old_pos {
                    break;
                }
            }
            if self.token_value.ends_with(':') {
                self.token_value.pop();
                self.pos -= 1;
            }
            return self.get_identifier_token();
        }
        self.token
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
        self.start_pos = self.pos;
        self.token_pos = self.pos;
        self.token_flags = 0;
        if self.pos >= self.end {
            self.token = 1;
            return self.token;
        }
        let ch = self.cp(self.pos);
        self.pos += char_size(ch);
        match ch {
            9 | 11 | 12 | 32 => {
                while self.pos < self.end && is_white_space_single_line(self.cc(self.pos)) {
                    self.pos += 1;
                }
                self.token = 5;
                return self.token;
            }
            64 => {
                self.token = 59;
                return self.token;
            }
            13 => {
                if self.cc(self.pos) == 10 {
                    self.pos += 1;
                }
                self.token_flags |= 1;
                self.token = 4;
                return self.token;
            }
            10 => {
                self.token_flags |= 1;
                self.token = 4;
                return self.token;
            }
            42 => {
                self.token = 41;
                return self.token;
            }
            123 => {
                self.token = 18;
                return self.token;
            }
            125 => {
                self.token = 19;
                return self.token;
            }
            91 => {
                self.token = 22;
                return self.token;
            }
            93 => {
                self.token = 23;
                return self.token;
            }
            60 => {
                self.token = 29;
                return self.token;
            }
            62 => {
                self.token = 31;
                return self.token;
            }
            61 => {
                self.token = 63;
                return self.token;
            }
            44 => {
                self.token = 27;
                return self.token;
            }
            46 => {
                self.token = 24;
                return self.token;
            }
            96 => {
                self.token = 61;
                return self.token;
            }
            35 => {
                self.token = 62;
                return self.token;
            }
            92 => {
                self.pos -= 1;
                let extended = self.peek_extended_unicode_escape();
                if extended >= 0 && is_identifier_start(extended as i32, self.language_version) {
                    self.pos += 3;
                    self.token_flags |= 8;
                    self.token_value = format!("{}{}", self.scan_extended_unicode_escape(), self.scan_identifier_parts());
                    self.token = self.get_identifier_token();
                    return self.token;
                }
                let cooked = self.peek_unicode_escape();
                if cooked >= 0 && is_identifier_start(cooked as i32, self.language_version) {
                    self.pos += 6;
                    self.token_flags |= 1024;
                    self.token_value = format!("{}{}", utf16_encode_as_string(cooked as u32), self.scan_identifier_parts());
                    self.token = self.get_identifier_token();
                    return self.token;
                }
                self.pos += 1;
                self.token = 0;
                return self.token;
            }
            _ => {}
        }
        if is_identifier_start(ch, self.language_version) {
            let mut char = ch;
            while self.pos < self.end {
                char = self.cp(self.pos);
                if !(is_identifier_part(char, self.language_version, self.language_variant) || self.cc(self.pos) == 45) {
                    break;
                }
                self.pos += char_size(char);
            }
            self.token_value = substring(&self.text, self.token_pos, self.pos);
            if char == 92 {
                let parts = self.scan_identifier_parts();
                self.token_value.push_str(&parts);
            }
            self.token = self.get_identifier_token();
            return self.token;
        }
        self.token = 0;
        self.token
    }

    fn append_if_comment_directive(&mut self, line_start: usize, single_line: bool) {
        self.append_if_comment_directive_at(line_start, single_line);
    }

    fn append_if_comment_directive_at(&mut self, line_start: usize, single_line: bool) {
        let text_slice = substring(&self.text, line_start, self.pos);
        let trimmed = text_slice.trim_start();
        let kind = get_directive_from_comment(trimmed, single_line);
        if let Some(k) = kind {
            self.comment_directives.push(CommentDirective { range_pos: line_start, range_end: self.pos, kind: k });
        }
    }
}

fn get_directive_from_comment(text: &str, single_line: bool) -> Option<u8> {
    let rest = if single_line {
        if let Some(r) = text.strip_prefix("///") {
            r
        } else if let Some(r) = text.strip_prefix("//") {
            r
        } else {
            return None;
        }
    } else {
        let t = text.trim_start_matches(|c| c == '/' || c == '*');
        t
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