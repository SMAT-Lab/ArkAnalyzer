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

use arkanalyzer_core::base::def_use_chain::DefUseChain;

#[test]
fn stores_value_definition_and_use_from_the_constructor() {
    let chain = DefUseChain::new(1, 2, 3);
    assert_eq!(chain.value, 1);
    assert_eq!(chain.def, 2);
    assert_eq!(chain.r#use, 3);
}

#[test]
fn definition_and_use_may_refer_to_the_same_statement() {
    let chain = DefUseChain::new(42, 7, 7);
    assert_eq!(chain.def, chain.r#use);
}

#[test]
fn chains_are_independent_values() {
    let first = DefUseChain::new(1, 10, 11);
    let second = DefUseChain::new(2, 20, 21);
    assert_ne!(first.value, second.value);
    assert_ne!(first.def, second.def);
    assert_ne!(first.r#use, second.r#use);
}

#[test]
fn fields_are_writable() {
    let mut chain = DefUseChain::new(1, 2, 3);
    chain.value = 9;
    chain.def = 8;
    chain.r#use = 7;
    assert_eq!((chain.value, chain.def, chain.r#use), (9, 8, 7));
}

#[test]
fn clone_preserves_the_three_ids() {
    let chain = DefUseChain::new(5, 6, 7);
    let copy = chain.clone();
    assert_eq!((copy.value, copy.def, copy.r#use), (5, 6, 7));
}
