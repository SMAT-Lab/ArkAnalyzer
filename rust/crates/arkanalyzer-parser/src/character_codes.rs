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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CharacterCodes(pub u32);

impl CharacterCodes {
    pub const NULL_CHARACTER: CharacterCodes = CharacterCodes(0);
    pub const MAX_ASCII_CHARACTER: CharacterCodes = CharacterCodes(127);
    pub const LINE_FEED: CharacterCodes = CharacterCodes(10);
    pub const CARRIAGE_RETURN: CharacterCodes = CharacterCodes(13);
    pub const LINE_SEPARATOR: CharacterCodes = CharacterCodes(8232);
    pub const PARAGRAPH_SEPARATOR: CharacterCodes = CharacterCodes(8233);
    pub const NEXT_LINE: CharacterCodes = CharacterCodes(133);
    pub const SPACE: CharacterCodes = CharacterCodes(32);
    pub const NON_BREAKING_SPACE: CharacterCodes = CharacterCodes(160);
    pub const EN_QUAD: CharacterCodes = CharacterCodes(8192);
    pub const EM_QUAD: CharacterCodes = CharacterCodes(8193);
    pub const EN_SPACE: CharacterCodes = CharacterCodes(8194);
    pub const EM_SPACE: CharacterCodes = CharacterCodes(8195);
    pub const THREE_PER_EM_SPACE: CharacterCodes = CharacterCodes(8196);
    pub const FOUR_PER_EM_SPACE: CharacterCodes = CharacterCodes(8197);
    pub const SIX_PER_EM_SPACE: CharacterCodes = CharacterCodes(8198);
    pub const FIGURE_SPACE: CharacterCodes = CharacterCodes(8199);
    pub const PUNCTUATION_SPACE: CharacterCodes = CharacterCodes(8200);
    pub const THIN_SPACE: CharacterCodes = CharacterCodes(8201);
    pub const HAIR_SPACE: CharacterCodes = CharacterCodes(8202);
    pub const ZERO_WIDTH_SPACE: CharacterCodes = CharacterCodes(8203);
    pub const NARROW_NO_BREAK_SPACE: CharacterCodes = CharacterCodes(8239);
    pub const IDEOGRAPHIC_SPACE: CharacterCodes = CharacterCodes(12288);
    pub const MATHEMATICAL_SPACE: CharacterCodes = CharacterCodes(8287);
    pub const OGHAM: CharacterCodes = CharacterCodes(5760);
    pub const UNDERSCORE: CharacterCodes = CharacterCodes(95);
    pub const _0: CharacterCodes = CharacterCodes(48);
    pub const _1: CharacterCodes = CharacterCodes(49);
    pub const _2: CharacterCodes = CharacterCodes(50);
    pub const _3: CharacterCodes = CharacterCodes(51);
    pub const _4: CharacterCodes = CharacterCodes(52);
    pub const _5: CharacterCodes = CharacterCodes(53);
    pub const _6: CharacterCodes = CharacterCodes(54);
    pub const _7: CharacterCodes = CharacterCodes(55);
    pub const _8: CharacterCodes = CharacterCodes(56);
    pub const _9: CharacterCodes = CharacterCodes(57);
    pub const LOWER_A: CharacterCodes = CharacterCodes(97);
    pub const LOWER_B: CharacterCodes = CharacterCodes(98);
    pub const LOWER_C: CharacterCodes = CharacterCodes(99);
    pub const LOWER_D: CharacterCodes = CharacterCodes(100);
    pub const LOWER_E: CharacterCodes = CharacterCodes(101);
    pub const LOWER_F: CharacterCodes = CharacterCodes(102);
    pub const LOWER_G: CharacterCodes = CharacterCodes(103);
    pub const LOWER_H: CharacterCodes = CharacterCodes(104);
    pub const LOWER_I: CharacterCodes = CharacterCodes(105);
    pub const LOWER_J: CharacterCodes = CharacterCodes(106);
    pub const LOWER_K: CharacterCodes = CharacterCodes(107);
    pub const LOWER_L: CharacterCodes = CharacterCodes(108);
    pub const LOWER_M: CharacterCodes = CharacterCodes(109);
    pub const LOWER_N: CharacterCodes = CharacterCodes(110);
    pub const LOWER_O: CharacterCodes = CharacterCodes(111);
    pub const LOWER_P: CharacterCodes = CharacterCodes(112);
    pub const LOWER_Q: CharacterCodes = CharacterCodes(113);
    pub const LOWER_R: CharacterCodes = CharacterCodes(114);
    pub const LOWER_S: CharacterCodes = CharacterCodes(115);
    pub const LOWER_T: CharacterCodes = CharacterCodes(116);
    pub const LOWER_U: CharacterCodes = CharacterCodes(117);
    pub const LOWER_V: CharacterCodes = CharacterCodes(118);
    pub const LOWER_W: CharacterCodes = CharacterCodes(119);
    pub const LOWER_X: CharacterCodes = CharacterCodes(120);
    pub const LOWER_Y: CharacterCodes = CharacterCodes(121);
    pub const LOWER_Z: CharacterCodes = CharacterCodes(122);
    pub const A: CharacterCodes = CharacterCodes(65);
    pub const B: CharacterCodes = CharacterCodes(66);
    pub const C: CharacterCodes = CharacterCodes(67);
    pub const D: CharacterCodes = CharacterCodes(68);
    pub const E: CharacterCodes = CharacterCodes(69);
    pub const F: CharacterCodes = CharacterCodes(70);
    pub const G: CharacterCodes = CharacterCodes(71);
    pub const H: CharacterCodes = CharacterCodes(72);
    pub const I: CharacterCodes = CharacterCodes(73);
    pub const J: CharacterCodes = CharacterCodes(74);
    pub const K: CharacterCodes = CharacterCodes(75);
    pub const L: CharacterCodes = CharacterCodes(76);
    pub const M: CharacterCodes = CharacterCodes(77);
    pub const N: CharacterCodes = CharacterCodes(78);
    pub const O: CharacterCodes = CharacterCodes(79);
    pub const P: CharacterCodes = CharacterCodes(80);
    pub const Q: CharacterCodes = CharacterCodes(81);
    pub const R: CharacterCodes = CharacterCodes(82);
    pub const S: CharacterCodes = CharacterCodes(83);
    pub const T: CharacterCodes = CharacterCodes(84);
    pub const U: CharacterCodes = CharacterCodes(85);
    pub const V: CharacterCodes = CharacterCodes(86);
    pub const W: CharacterCodes = CharacterCodes(87);
    pub const X: CharacterCodes = CharacterCodes(88);
    pub const Y: CharacterCodes = CharacterCodes(89);
    pub const Z: CharacterCodes = CharacterCodes(90);
    pub const AMPERSAND: CharacterCodes = CharacterCodes(38);
    pub const ASTERISK: CharacterCodes = CharacterCodes(42);
    pub const AT: CharacterCodes = CharacterCodes(64);
    pub const BACKSLASH: CharacterCodes = CharacterCodes(92);
    pub const BACKTICK: CharacterCodes = CharacterCodes(96);
    pub const BAR: CharacterCodes = CharacterCodes(124);
    pub const CARET: CharacterCodes = CharacterCodes(94);
    pub const CLOSE_BRACE: CharacterCodes = CharacterCodes(125);
    pub const CLOSE_BRACKET: CharacterCodes = CharacterCodes(93);
    pub const CLOSE_PAREN: CharacterCodes = CharacterCodes(41);
    pub const COLON: CharacterCodes = CharacterCodes(58);
    pub const COMMA: CharacterCodes = CharacterCodes(44);
    pub const DOT: CharacterCodes = CharacterCodes(46);
    pub const DOUBLE_QUOTE: CharacterCodes = CharacterCodes(34);
    pub const EQUALS: CharacterCodes = CharacterCodes(61);
    pub const EXCLAMATION: CharacterCodes = CharacterCodes(33);
    pub const GREATER_THAN: CharacterCodes = CharacterCodes(62);
    pub const HASH: CharacterCodes = CharacterCodes(35);
    pub const LESS_THAN: CharacterCodes = CharacterCodes(60);
    pub const MINUS: CharacterCodes = CharacterCodes(45);
    pub const OPEN_BRACE: CharacterCodes = CharacterCodes(123);
    pub const OPEN_BRACKET: CharacterCodes = CharacterCodes(91);
    pub const OPEN_PAREN: CharacterCodes = CharacterCodes(40);
    pub const PERCENT: CharacterCodes = CharacterCodes(37);
    pub const PLUS: CharacterCodes = CharacterCodes(43);
    pub const QUESTION: CharacterCodes = CharacterCodes(63);
    pub const SEMICOLON: CharacterCodes = CharacterCodes(59);
    pub const SINGLE_QUOTE: CharacterCodes = CharacterCodes(39);
    pub const SLASH: CharacterCodes = CharacterCodes(47);
    pub const TILDE: CharacterCodes = CharacterCodes(126);
    pub const BACKSPACE: CharacterCodes = CharacterCodes(8);
    pub const FORM_FEED: CharacterCodes = CharacterCodes(12);
    pub const BYTE_ORDER_MARK: CharacterCodes = CharacterCodes(65279);
    pub const TAB: CharacterCodes = CharacterCodes(9);
    pub const VERTICAL_TAB: CharacterCodes = CharacterCodes(11);
}
