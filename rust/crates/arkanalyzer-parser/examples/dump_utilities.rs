use arkanalyzer_parser::ast::{Arena, NodeId};
use arkanalyzer_parser::utilities::{can_have_modifiers, get_all_decorators, get_modifiers, get_text};
use serde_json::{Value, json};

fn walk(arena: &Arena, node: NodeId, utf16: &[u16], out: &mut Vec<Value>) {
    if can_have_modifiers(arena.get(node).kind) {
        let mods = get_modifiers(arena, node);
        let decs = get_all_decorators(arena, node);
        if !mods.is_empty() || !decs.is_empty() {
            let n = arena.get(node);
            let decorators: Vec<String> = decs
                .iter()
                .map(|&d| match arena.get(d).node_field("expression") {
                    Some(expr) => get_text(arena, expr, utf16),
                    None => String::new(),
                })
                .collect();
            out.push(json!({
                "pos": n.pos,
                "kind": n.kind,
                "modifiers": mods.iter().map(|&m| arena.get(m).kind).collect::<Vec<_>>(),
                "decorators": decorators,
                "text": get_text(arena, node, utf16),
            }));
        }
    }
    for child in arena.children(node) {
        walk(arena, child, utf16, out);
    }
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let (arena, root) = arkanalyzer_parser::parser::parse_with_full_options(&path, &text, 99, 3, Vec::new(), String::new(), String::new(), Vec::new());
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let mut out = Vec::new();
    walk(&arena, root, &utf16, &mut out);
    println!("{}", serde_json::to_string(&out).unwrap());
}
