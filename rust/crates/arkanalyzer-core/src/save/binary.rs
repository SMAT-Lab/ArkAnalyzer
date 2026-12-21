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

//! Minimal self-describing binary encoding for columnar snapshots.
//!
//! Layout: `ARKB` magic, one version byte, then a recursive value. Ints are
//! little-endian `i64`, floats little-endian `f64`, strings and containers are
//! length-prefixed with `u32`.

use serde_json::{Map, Value};

const MAGIC: &[u8; 4] = b"ARKB";
const VERSION: u8 = 1;

const TAG_NULL: u8 = 0;
const TAG_FALSE: u8 = 1;
const TAG_TRUE: u8 = 2;
const TAG_INT: u8 = 3;
const TAG_FLOAT: u8 = 4;
const TAG_STRING: u8 = 5;
const TAG_ARRAY: u8 = 6;
const TAG_OBJECT: u8 = 7;

pub fn encode(value: &Value) -> Vec<u8> {
    let mut out = Vec::with_capacity(1024);
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    encode_value(value, &mut out);
    out
}

fn encode_value(value: &Value, out: &mut Vec<u8>) {
    match value {
        Value::Null => out.push(TAG_NULL),
        Value::Bool(false) => out.push(TAG_FALSE),
        Value::Bool(true) => out.push(TAG_TRUE),
        Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                out.push(TAG_INT);
                out.extend_from_slice(&integer.to_le_bytes());
            } else {
                out.push(TAG_FLOAT);
                out.extend_from_slice(&number.as_f64().unwrap_or(0.0).to_le_bytes());
            }
        }
        Value::String(text) => {
            out.push(TAG_STRING);
            let bytes = text.as_bytes();
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(bytes);
        }
        Value::Array(items) => {
            out.push(TAG_ARRAY);
            out.extend_from_slice(&(items.len() as u32).to_le_bytes());
            for item in items {
                encode_value(item, out);
            }
        }
        Value::Object(entries) => {
            out.push(TAG_OBJECT);
            out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
            for (key, item) in entries {
                let bytes = key.as_bytes();
                out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                out.extend_from_slice(bytes);
                encode_value(item, out);
            }
        }
    }
}

pub fn decode(bytes: &[u8]) -> Option<Value> {
    if bytes.len() < 5 || &bytes[..4] != MAGIC || bytes[4] != VERSION {
        return None;
    }
    let mut cursor = 5usize;
    let value = decode_value(bytes, &mut cursor)?;
    if cursor != bytes.len() {
        return None;
    }
    Some(value)
}

fn read_u32(bytes: &[u8], cursor: &mut usize) -> Option<u32> {
    let slice = bytes.get(*cursor..*cursor + 4)?;
    *cursor += 4;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn decode_value(bytes: &[u8], cursor: &mut usize) -> Option<Value> {
    let tag = *bytes.get(*cursor)?;
    *cursor += 1;
    match tag {
        TAG_NULL => Some(Value::Null),
        TAG_FALSE => Some(Value::Bool(false)),
        TAG_TRUE => Some(Value::Bool(true)),
        TAG_INT => {
            let slice = bytes.get(*cursor..*cursor + 8)?;
            *cursor += 8;
            Some(Value::from(i64::from_le_bytes(slice.try_into().ok()?)))
        }
        TAG_FLOAT => {
            let slice = bytes.get(*cursor..*cursor + 8)?;
            *cursor += 8;
            Some(Value::from(f64::from_le_bytes(slice.try_into().ok()?)))
        }
        TAG_STRING => {
            let length = read_u32(bytes, cursor)? as usize;
            let slice = bytes.get(*cursor..*cursor + length)?;
            *cursor += length;
            Some(Value::String(String::from_utf8(slice.to_vec()).ok()?))
        }
        TAG_ARRAY => {
            let count = read_u32(bytes, cursor)? as usize;
            let mut items = Vec::with_capacity(count.min(1024));
            for _ in 0..count {
                items.push(decode_value(bytes, cursor)?);
            }
            Some(Value::Array(items))
        }
        TAG_OBJECT => {
            let count = read_u32(bytes, cursor)? as usize;
            let mut entries = Map::with_capacity(count.min(1024));
            for _ in 0..count {
                let length = read_u32(bytes, cursor)? as usize;
                let slice = bytes.get(*cursor..*cursor + length)?;
                *cursor += length;
                let key = String::from_utf8(slice.to_vec()).ok()?;
                entries.insert(key, decode_value(bytes, cursor)?);
            }
            Some(Value::Object(entries))
        }
        _ => None,
    }
}
