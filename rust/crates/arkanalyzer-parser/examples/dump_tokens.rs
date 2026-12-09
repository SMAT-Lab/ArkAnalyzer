use std::env;
use std::fs;

use arkanalyzer_parser::scanner::Scanner;
use arkanalyzer_parser::text::{char_code_at, substring};

fn blank_jsdoc_openers(text: &[u16]) -> Vec<u16> {
    let mut scanner = Scanner::new(99, false, 0, text.to_vec(), 0, None);
    let mut openers: Vec<usize> = Vec::new();
    loop {
        let k = scanner.scan();
        if k == 3 {
            let pos = scanner.token_pos;
            if pos + 3 < text.len()
                && char_code_at(text, pos) == 47
                && char_code_at(text, pos + 1) == 42
                && char_code_at(text, pos + 2) == 42
                && char_code_at(text, pos + 3) != 47
            {
                openers.push(pos);
            }
        }
        if k == 1 {
            break;
        }
    }
    if openers.is_empty() {
        return text.to_vec();
    }
    let mut out: Vec<u16> = Vec::new();
    let mut last = 0usize;
    for pos in openers {
        out.extend_from_slice(&text[last..pos + 2]);
        out.push(32);
        last = pos + 3;
    }
    out.extend_from_slice(&text[last..]);
    out
}

fn push_json_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let path = &args[1];
    let raw = fs::read_to_string(path).unwrap();
    let mut utf16: Vec<u16> = raw.encode_utf16().collect();
    let is_decl = path.ends_with(".d.ts") || path.ends_with(".d.ets");
    if is_decl {
        utf16 = blank_jsdoc_openers(&utf16);
    }
    let is_ets = path.ends_with(".ets");
    let mut scanner = Scanner::new(99, true, 0, utf16.clone(), 0, None);
    scanner.set_ets_context(is_ets);
    let mut out = String::new();
    out.push_str("{\"fileName\":");
    push_json_string(&mut out, path);
    out.push_str(",\"textLength\":");
    out.push_str(&utf16.len().to_string());
    out.push_str(",\"tokens\":[");
    let mut first = true;
    loop {
        let k = scanner.scan();
        if !first {
            out.push(',');
        }
        first = false;
        out.push_str("{\"k\":");
        out.push_str(&k.to_string());
        out.push_str(",\"tp\":");
        out.push_str(&scanner.token_pos.to_string());
        out.push_str(",\"ep\":");
        out.push_str(&scanner.pos.to_string());
        out.push_str(",\"v\":");
        push_json_string(&mut out, &scanner.token_value);
        out.push_str(",\"f\":");
        out.push_str(&scanner.token_flags.to_string());
        out.push('}');
        if k == 1 {
            break;
        }
    }
    out.push_str("]}");
    let _ = substring(&utf16, 0, 0);
    println!("{}", out);
}
