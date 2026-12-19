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

use crate::ast::{Arena, NodeId};
use crate::text::{skip_trivia, substring};

pub fn serialize(arena: &Arena, root: NodeId, text: &[u16]) -> String {
    let mut out = String::new();
    write_node(arena, root, text, &mut out);
    out
}

fn write_node(arena: &Arena, id: NodeId, text: &[u16], out: &mut String) {
    let node = arena.get(id);
    out.push_str("{\"kind\":");
    out.push_str(&node.kind.to_string());
    out.push_str(",\"pos\":");
    out.push_str(&node.pos.to_string());
    out.push_str(",\"end\":");
    out.push_str(&node.end.to_string());
    out.push_str(",\"flags\":");
    out.push_str(&node.flags.to_string());
    let children = arena.children(id);
    if !children.is_empty() {
        out.push_str(",\"children\":[");
        for (i, child) in children.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write_node(arena, *child, text, out);
        }
        out.push(']');
    } else {
        let start = skip_trivia(text, node.pos as usize, false, false, false);
        let t = substring(text, start, node.end as usize);
        out.push_str(",\"text\":");
        push_json_string(out, &t);
    }
    out.push('}');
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
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}
