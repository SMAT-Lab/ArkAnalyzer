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

use arkanalyzer::{ArkError, Result};

const CASES: [(ArkError, &str, &str); 6] = [
    (ArkError::Config(String::new()), "ARK_E_CONFIG", "bad config"),
    (ArkError::Io(String::new()), "ARK_E_IO", "missing file"),
    (ArkError::Parse(String::new()), "ARK_E_PARSE", "unexpected token"),
    (ArkError::Unsupported(String::new()), "ARK_E_UNSUPPORTED", "unsupported"),
    (ArkError::InvalidHandle(String::new()), "ARK_E_INVALID_HANDLE", "stale handle"),
    (ArkError::Internal(String::new()), "ARK_E_INTERNAL", "broken invariant"),
];

fn error_with_message(template: &ArkError, message: &str) -> ArkError {
    match template {
        ArkError::Config(_) => ArkError::Config(message.to_string()),
        ArkError::Io(_) => ArkError::Io(message.to_string()),
        ArkError::Parse(_) => ArkError::Parse(message.to_string()),
        ArkError::Unsupported(_) => ArkError::Unsupported(message.to_string()),
        ArkError::InvalidHandle(_) => ArkError::InvalidHandle(message.to_string()),
        ArkError::Internal(_) => ArkError::Internal(message.to_string()),
        _ => unreachable!("the table lists every current variant; new variants need a row"),
    }
}

#[test]
fn error_codes_are_stable_strings() {
    for (error, code, _) in &CASES {
        assert_eq!(error.code(), *code);
    }
}

#[test]
fn error_codes_are_unique_and_namespaced() {
    let mut codes: Vec<&str> = CASES.iter().map(|(error, _, _)| error.code()).collect();
    assert!(codes.iter().all(|code| code.starts_with("ARK_E_")));
    codes.sort_unstable();
    let count = codes.len();
    codes.dedup();
    assert_eq!(codes.len(), count);
    assert_eq!(error_with_message(&CASES[0].0, "x").code(), "ARK_E_CONFIG");
}

#[test]
fn display_keeps_the_message() {
    for (template, _, message) in &CASES {
        let error = error_with_message(template, message);
        assert_eq!(error.to_string(), *message);
        assert_eq!(error.code(), template.code());
    }
}

#[test]
fn errors_convert_to_boxed_std_error() {
    fn fail() -> Result<()> {
        Err(ArkError::Unsupported("not available".to_string()))
    }

    let error = fail().expect_err("the call must fail");
    assert_eq!(error.code(), "ARK_E_UNSUPPORTED");
    let boxed: Box<dyn std::error::Error> = Box::new(error);
    assert_eq!(boxed.to_string(), "not available");
}
