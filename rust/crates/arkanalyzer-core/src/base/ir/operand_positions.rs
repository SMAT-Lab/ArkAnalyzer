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

//! Compressed encoding for the arena-wide packed operand position pool.
//!
//! A statement's logical record is a flat sequence of `LineCol` words with two words per
//! operand position (first word, last word). The pool stores each record as a tag byte plus
//! a variable-length body: all-zero records cost one byte, records whose operand spans all
//! sit on one source line store that line once plus column deltas, records whose spans are
//! each single-line but on different lines store per-pair line deltas, and everything else
//! falls back to a general delta stream. Decoding returns exactly the words a flat
//! `Vec<LineCol>` record held before.

use crate::base::ids::StmtId;
use crate::base::position::LineCol;
use std::collections::HashMap;

const TAG_ALL_ZERO: u8 = 1;
const TAG_SAME_LINE: u8 = 2;
const TAG_SINGLE_LINE_PAIRS: u8 = 3;
const TAG_GENERAL: u8 = 4;

/// Low bits of a per-statement operand-position entry hold its logical word count.
pub(crate) const STMT_OPERAND_COUNT_BITS: u32 = 6;
pub(crate) const STMT_OPERAND_COUNT_MASK: u32 = (1 << STMT_OPERAND_COUNT_BITS) - 1;
pub(crate) const STMT_OPERAND_SPILLED: u32 = u32::MAX;

/// Build the per-statement entry `(byte offset << 6) | word count`. A zero entry means the
/// statement has no record; `STMT_OPERAND_SPILLED` sends both fields to `spill`, and a count
/// of `STMT_OPERAND_COUNT_MASK` sends the real count to `count_overflow`.
pub(crate) fn pack_stmt_operand_entry(stmt: StmtId, offset: usize, word_count: usize, count_overflow: &mut HashMap<StmtId, u32>, spill: &mut HashMap<StmtId, (u32, u32)>) -> u32 {
    if offset == 0 {
        count_overflow.remove(&stmt);
        spill.remove(&stmt);
        return 0;
    }
    if offset > (u32::MAX >> STMT_OPERAND_COUNT_BITS) as usize {
        count_overflow.remove(&stmt);
        spill.insert(stmt, (offset as u32, word_count as u32));
        return STMT_OPERAND_SPILLED;
    }
    spill.remove(&stmt);
    let entry = (offset as u32) << STMT_OPERAND_COUNT_BITS;
    if word_count >= STMT_OPERAND_COUNT_MASK as usize {
        count_overflow.insert(stmt, word_count as u32);
        entry | STMT_OPERAND_COUNT_MASK
    } else {
        count_overflow.remove(&stmt);
        entry | word_count as u32
    }
}

pub(crate) fn unpack_stmt_operand_entry(stmt: StmtId, entry: u32, count_overflow: &HashMap<StmtId, u32>, spill: &HashMap<StmtId, (u32, u32)>) -> (usize, usize) {
    if entry == 0 {
        return (0, 0);
    }
    if entry == STMT_OPERAND_SPILLED {
        return spill.get(&stmt).map(|(offset, count)| (*offset as usize, *count as usize)).unwrap_or((0, 0));
    }
    let offset = (entry >> STMT_OPERAND_COUNT_BITS) as usize;
    let count = match entry & STMT_OPERAND_COUNT_MASK {
        STMT_OPERAND_COUNT_MASK => count_overflow.get(&stmt).copied().unwrap_or(0) as usize,
        count => count as usize,
    };
    (offset, count)
}

fn line_of(word: LineCol) -> i32 {
    ((word as u32) >> 16) as i32
}

fn col_of(word: LineCol) -> i32 {
    ((word as u32) & 0xffff) as i32
}

fn pack(line: i32, col: i32) -> LineCol {
    (((line as u32) << 16) | (col as u32 & 0xffff)) as i32
}

fn zigzag(value: i32) -> u32 {
    ((value << 1) ^ (value >> 31)) as u32
}

fn unzigzag(value: u32) -> i32 {
    ((value >> 1) as i32) ^ -((value & 1) as i32)
}

fn write_varint(bytes: &mut Vec<u8>, mut value: u32) {
    while value >= 0x80 {
        bytes.push((value as u8) | 0x80);
        value >>= 7;
    }
    bytes.push(value as u8);
}

fn read_varint(bytes: &[u8], cursor: &mut usize) -> Option<u32> {
    let mut value = 0u32;
    let mut shift = 0u32;
    loop {
        let byte = *bytes.get(*cursor)?;
        *cursor += 1;
        value |= u32::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
        shift += 7;
        if shift >= 32 {
            return None;
        }
    }
}

fn encode_pairs<I>(pairs: I, trailing: Option<LineCol>, bytes: &mut Vec<u8>)
where
    I: ExactSizeIterator<Item = (LineCol, LineCol)> + Clone,
{
    let pair_count = pairs.len();
    let word_count = pair_count * 2 + usize::from(trailing.is_some());
    if word_count == 0 {
        return;
    }
    if pairs.clone().all(|(first, last)| first == 0 && last == 0) && trailing.is_none_or(|word| word == 0) {
        bytes.push(TAG_ALL_ZERO);
        return;
    }
    if trailing.is_none() && pair_count > 0 {
        let base_line = line_of(pairs.clone().next().expect("pair").0);
        let mut same_line = base_line > 0;
        let mut single_line_pairs = true;
        for (first, last) in pairs.clone() {
            let first_line = line_of(first);
            if first_line == 0 || first_line != line_of(last) {
                single_line_pairs = false;
                same_line = false;
                break;
            }
            if first_line != base_line {
                same_line = false;
            }
        }
        if same_line {
            bytes.push(TAG_SAME_LINE);
            bytes.extend_from_slice(&(base_line as u16).to_le_bytes());
            let mut previous_first_col = 0i32;
            for (first, last) in pairs.clone() {
                let first_col = col_of(first);
                let last_col = col_of(last);
                write_varint(bytes, zigzag(first_col - previous_first_col));
                write_varint(bytes, zigzag(last_col - first_col));
                previous_first_col = first_col;
            }
            return;
        }
        if single_line_pairs {
            bytes.push(TAG_SINGLE_LINE_PAIRS);
            let mut previous_line = 0i32;
            let mut previous_first_col = 0i32;
            for (first, last) in pairs.clone() {
                let line = line_of(first);
                let first_col = col_of(first);
                let last_col = col_of(last);
                write_varint(bytes, zigzag(line - previous_line));
                write_varint(bytes, zigzag(first_col - previous_first_col));
                write_varint(bytes, zigzag(last_col - first_col));
                previous_line = line;
                previous_first_col = first_col;
            }
            return;
        }
    }
    bytes.push(TAG_GENERAL);
    let mut previous_line = 0i32;
    let mut previous_first_col = 0i32;
    for (index, (first, last)) in pairs.enumerate() {
        let first_line = line_of(first);
        let first_col = col_of(first);
        if index == 0 {
            write_varint(bytes, first_line as u32);
            write_varint(bytes, first_col as u32);
        } else {
            write_varint(bytes, zigzag(first_line - previous_line));
            write_varint(bytes, zigzag(first_col - previous_first_col));
        }
        write_varint(bytes, zigzag(line_of(last) - first_line));
        write_varint(bytes, zigzag(col_of(last) - first_col));
        previous_line = first_line;
        previous_first_col = first_col;
    }
    if let Some(word) = trailing {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
}

/// Append the compressed form of a flat word record (`[first, last, ...]`) to the pool.
pub(crate) fn encode_words(words: &[LineCol], bytes: &mut Vec<u8>) {
    let trailing = if words.len() % 2 == 1 { words.last().copied() } else { None };
    encode_pairs(words.chunks_exact(2).map(|pair| (pair[0], pair[1])), trailing, bytes);
}

/// Append the compressed form of a `(first, last)` pair sequence to the pool.
pub(crate) fn encode_pairs_iter<I>(pairs: I, bytes: &mut Vec<u8>)
where
    I: ExactSizeIterator<Item = (LineCol, LineCol)> + Clone,
{
    encode_pairs(pairs, None, bytes);
}

/// Decode `word_count` logical words from the record at `offset`; returns the byte offset
/// just past the record.
pub(crate) fn decode_words(bytes: &[u8], offset: usize, word_count: usize, out: &mut Vec<LineCol>) -> Option<usize> {
    out.clear();
    if word_count == 0 {
        return Some(offset);
    }
    let tag = *bytes.get(offset)?;
    let mut cursor = offset + 1;
    match tag {
        TAG_ALL_ZERO => {
            out.resize(word_count, 0);
            Some(cursor)
        }
        TAG_SAME_LINE => {
            if word_count % 2 != 0 {
                return None;
            }
            let line = u16::from_le_bytes([*bytes.get(cursor)?, *bytes.get(cursor + 1)?]) as i32;
            cursor += 2;
            let mut previous_first_col = 0i32;
            for _ in 0..word_count / 2 {
                let first_col = previous_first_col + unzigzag(read_varint(bytes, &mut cursor)?);
                let last_col = first_col + unzigzag(read_varint(bytes, &mut cursor)?);
                out.push(pack(line, first_col));
                out.push(pack(line, last_col));
                previous_first_col = first_col;
            }
            Some(cursor)
        }
        TAG_SINGLE_LINE_PAIRS => {
            if word_count % 2 != 0 {
                return None;
            }
            let mut previous_line = 0i32;
            let mut previous_first_col = 0i32;
            for _ in 0..word_count / 2 {
                let line = previous_line + unzigzag(read_varint(bytes, &mut cursor)?);
                let first_col = previous_first_col + unzigzag(read_varint(bytes, &mut cursor)?);
                let last_col = first_col + unzigzag(read_varint(bytes, &mut cursor)?);
                out.push(pack(line, first_col));
                out.push(pack(line, last_col));
                previous_line = line;
                previous_first_col = first_col;
            }
            Some(cursor)
        }
        TAG_GENERAL => {
            let pair_count = word_count / 2;
            let mut previous_line = 0i32;
            let mut previous_first_col = 0i32;
            for index in 0..pair_count {
                let (first_line, first_col) = if index == 0 {
                    (read_varint(bytes, &mut cursor)? as i32, read_varint(bytes, &mut cursor)? as i32)
                } else {
                    (
                        previous_line + unzigzag(read_varint(bytes, &mut cursor)?),
                        previous_first_col + unzigzag(read_varint(bytes, &mut cursor)?),
                    )
                };
                let last_line = first_line + unzigzag(read_varint(bytes, &mut cursor)?);
                let last_col = first_col + unzigzag(read_varint(bytes, &mut cursor)?);
                out.push(pack(first_line, first_col));
                out.push(pack(last_line, last_col));
                previous_line = first_line;
                previous_first_col = first_col;
            }
            if word_count % 2 == 1 {
                let raw = i32::from_le_bytes([*bytes.get(cursor)?, *bytes.get(cursor + 1)?, *bytes.get(cursor + 2)?, *bytes.get(cursor + 3)?]);
                cursor += 4;
                out.push(raw);
            }
            Some(cursor)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(words: &[LineCol]) {
        let mut bytes = vec![0u8];
        let offset = bytes.len();
        encode_words(words, &mut bytes);
        let mut out = Vec::new();
        let end = decode_words(&bytes, offset, words.len(), &mut out).expect("decode");
        assert_eq!(out, words);
        assert_eq!(end, bytes.len());
    }

    fn pos(line: i32, col: i32, last_line: i32, last_col: i32) -> [LineCol; 2] {
        [pack(line, col), pack(last_line, last_col)]
    }

    fn flat(pairs: &[[LineCol; 2]]) -> Vec<LineCol> {
        pairs.iter().flatten().copied().collect()
    }

    #[test]
    fn round_trips_every_record_shape() {
        round_trip(&[]);
        round_trip(&[0, 0]);
        round_trip(&[0, 0, 0, 0, 0, 0]);
        round_trip(&flat(&[pos(10, 5, 10, 9), pos(10, 12, 10, 20), pos(10, 30, 10, 30)]));
        round_trip(&flat(&[pos(10, 5, 10, 9), pos(12, 3, 12, 8)]));
        round_trip(&flat(&[pos(10, 5, 10, 9), pos(11, 3, 13, 8), pos(13, 10, 13, 12)]));
        let mixed_default = [0, 0, pos(10, 5, 10, 9)[0], pos(10, 5, 10, 9)[1]];
        round_trip(&mixed_default);
    }

    #[test]
    fn round_trips_extreme_coordinates_and_odd_word_count() {
        let max = pack(0xffff, 0xffff);
        let min = pack(0x8000, 0x8000);
        round_trip(&[max, max, min, max]);
        let mut odd = flat(&[pos(1, 1, 1, 2)]);
        odd.push(7);
        round_trip(&odd);
        round_trip(&[7]);
        round_trip(&[0, 0, 0, 0, 7]);
        round_trip(&flat(&[pos(40000, 2, 40000, 3), pos(1, 1, 1, 2)]));
    }
}
