use std::env;
use std::fs;

fn extract_string_array(raw: &str, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    let key_pat = format!("\"{}\"", key);
    if let Some(k) = raw.find(&key_pat) {
        if let Some(open) = raw[k..].find('[') {
            let start = k + open + 1;
            if let Some(close) = raw[start..].find(']') {
                let body = &raw[start..start + close];
                let mut chars = body.chars().peekable();
                while let Some(c) = chars.next() {
                    if c == '"' {
                        let mut s = String::new();
                        for c2 in chars.by_ref() {
                            if c2 == '"' {
                                break;
                            }
                            s.push(c2);
                        }
                        out.push(s);
                    }
                }
            }
        }
    }
    out
}

fn extract_string(raw: &str, key: &str) -> String {
    let key_pat = format!("\"{}\"", key);
    if let Some(k) = raw.find(&key_pat) {
        if let Some(colon) = raw[k..].find(':') {
            let rest = &raw[k + colon + 1..];
            if let Some(open) = rest.find('"') {
                let start = open + 1;
                if let Some(close) = rest[start..].find('"') {
                    return rest[start..start + close].to_string();
                }
            }
        }
    }
    String::new()
}

fn extract_extend_components(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(k) = raw.find("\"extendComponents\"") {
        if let Some(open) = raw[k..].find('[') {
            let start = k + open + 1;
            if let Some(close) = raw[start..].find(']') {
                let body = &raw[start..start + close];
                let mut rest = body;
                while let Some(ob) = rest.find('{') {
                    let after = &rest[ob..];
                    let cb = match after.find('}') {
                        Some(c) => c,
                        None => break,
                    };
                    let obj = &after[..cb];
                    let name = extract_string(obj, "name");
                    let ty = extract_string(obj, "type");
                    if !name.is_empty() {
                        out.push((name, ty));
                    }
                    rest = &after[cb + 1..];
                }
            }
        }
    }
    out
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let path = &args[1];
    let script_kind: u32 = args.get(2).map(|s| s.parse().unwrap_or(3)).unwrap_or(3);
    let text = fs::read_to_string(path).unwrap();
    let (components, custom, styles_type, extend) = match args.get(3) {
        Some(p) => {
            let raw = fs::read_to_string(p).unwrap();
            (
                extract_string_array(&raw, "components"),
                extract_string(&raw, "customComponent"),
                extract_string(&raw, "stylesType"),
                extract_extend_components(&raw),
            )
        }
        None => (Vec::new(), String::new(), String::new(), Vec::new()),
    };
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options(path, &text, 99, script_kind, components, custom, styles_type, extend);
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let json = arkanalyzer_parser::serialize::serialize(&arena, root, &utf16);
    println!("{}", json);
}
