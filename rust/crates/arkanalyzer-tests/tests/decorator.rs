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

use arkanalyzer_core::base::decorator::Decorator;

#[test]
fn stores_the_kind_passed_to_the_constructor() {
    let decorator = Decorator::new("Component");
    assert_eq!(decorator.get_kind(), "Component");
    assert_eq!(decorator.kind, "Component");
}

#[test]
fn defaults_content_and_param_to_empty_strings() {
    let decorator = Decorator::new("State");
    assert_eq!(decorator.get_content(), "");
    assert_eq!(decorator.get_param(), "");
    assert_eq!(decorator.content, "");
    assert_eq!(decorator.param, "");
}

#[test]
fn round_trips_content_and_param() {
    let mut decorator = Decorator::new("Link");
    decorator.set_content("Link");
    assert_eq!(decorator.get_content(), "Link");
    decorator.set_content("Link2");
    assert_eq!(decorator.get_content(), "Link2");
    decorator.set_param("name");
    assert_eq!(decorator.get_param(), "name");
    decorator.set_param("");
    assert_eq!(decorator.get_param(), "");
}

#[test]
fn rendering_uses_the_content_not_the_kind() {
    let mut decorator = Decorator::new("Observed");
    assert_eq!(decorator.to_string_repr(), "@");
    decorator.set_content("Observed");
    assert_eq!(decorator.to_string_repr(), "@Observed");
    decorator.set_content("Observed(\"foo\")");
    assert_eq!(decorator.to_string_repr(), "@Observed(\"foo\")");
}

#[test]
fn kind_is_a_mutable_public_field() {
    let mut decorator = Decorator::new("A");
    decorator.kind = "B".to_string();
    assert_eq!(decorator.get_kind(), "B");
}

#[test]
fn instances_do_not_share_state() {
    let mut first = Decorator::new("Entry");
    let mut second = Decorator::new("Component");
    first.set_content("Entry");
    first.set_param("main");
    second.set_content("Component");
    assert_eq!(first.get_content(), "Entry");
    assert_eq!(first.get_param(), "main");
    assert_eq!(second.get_content(), "Component");
    assert_eq!(second.get_param(), "");
}

#[test]
fn handles_empty_and_unicode_values() {
    let mut decorator = Decorator::new("Builder");
    decorator.set_content("");
    decorator.set_param("");
    assert_eq!(decorator.to_string_repr(), "@");
    decorator.set_content("装饰器");
    decorator.set_param("参数");
    assert_eq!(decorator.get_content(), "装饰器");
    assert_eq!(decorator.get_param(), "参数");
    assert_eq!(decorator.to_string_repr(), "@装饰器");
}
