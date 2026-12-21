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

use arkanalyzer_parser::ast::{Arena, NodeId};
use serde_json::Value;

pub fn parse_json5(text: &str) -> Value {
    let wrapped = format!("({})", text);
    let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options("json5.json", &wrapped, 99, 3, arkanalyzer_parser::parser::EtsOptions::default());
    let utf16: Vec<u16> = wrapped.encode_utf16().collect();
    let stmts = ast.get(root).nodes_field("statements");
    if stmts.is_empty() {
        return Value::Object(serde_json::Map::new());
    }
    let expr = match ast.get(stmts[0]).node_field("expression") {
        Some(e) => e,
        None => return Value::Object(serde_json::Map::new()),
    };
    let obj = unwrap_paren(&ast, expr);
    match ast.get(obj).kind {
        210 => parse_object(&ast, obj, &utf16),
        209 => {
            let elems = ast.get(obj).nodes_field("elements");
            if !elems.is_empty() && ast.get(elems[0]).kind == 210 {
                parse_object(&ast, elems[0], &utf16)
            } else {
                Value::Object(serde_json::Map::new())
            }
        }
        _ => Value::Object(serde_json::Map::new()),
    }
}

fn unwrap_paren(ast: &Arena, mut node: NodeId) -> NodeId {
    while ast.get(node).kind == 217 {
        match ast.get(node).node_field("expression") {
            Some(e) => node = e,
            None => break,
        }
    }
    node
}

fn parse_object(ast: &Arena, node: NodeId, text: &[u16]) -> Value {
    let mut map = serde_json::Map::new();
    for prop in ast.get(node).nodes_field("properties") {
        if ast.get(prop).kind != 305 {
            continue;
        }
        let name_node = match ast.get(prop).node_field("name") {
            Some(n) => n,
            None => continue,
        };
        let key = node_text(ast, name_node);
        let init = match ast.get(prop).node_field("initializer") {
            Some(i) => i,
            None => continue,
        };
        map.insert(key, parse_value(ast, init, text));
    }
    Value::Object(map)
}

fn parse_value(ast: &Arena, node: NodeId, text: &[u16]) -> Value {
    match ast.get(node).kind {
        10 => Value::String(ast.get(node).str_field("text").unwrap_or("").to_string()),
        8 => Value::String(ast.get(node).str_field("text").unwrap_or("").to_string()),
        225 => Value::String(arkanalyzer_parser::utilities::get_text(ast, node, text)),
        209 => Value::Array(ast.get(node).nodes_field("elements").iter().map(|&e| parse_value(ast, e, text)).collect()),
        210 => parse_object(ast, node, text),
        111 => Value::Bool(true),
        96 => Value::Bool(false),
        _ => Value::Null,
    }
}

fn node_text(ast: &Arena, node: NodeId) -> String {
    match ast.get(node).kind {
        10 | 8 => ast.get(node).str_field("text").unwrap_or("").to_string(),
        79 => ast.get(node).str_field("escapedText").unwrap_or("").to_string(),
        _ => String::new(),
    }
}
