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

pub fn transfer2_unix_path(path: &str) -> String {
    let segments: Vec<&str> = path.split('\\').collect();
    posix_join(&segments)
}

fn posix_join(segments: &[&str]) -> String {
    let joined = segments.join("/");
    normalize_posix(&joined)
}

fn normalize_posix(path: &str) -> String {
    if path.is_empty() {
        return ".".to_string();
    }
    let is_absolute = path.starts_with('/');
    let trailing_sep = path.ends_with('/');
    let mut out: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            if !out.is_empty() && *out.last().unwrap() != ".." {
                out.pop();
            } else if !is_absolute {
                out.push("..");
            }
        } else {
            out.push(seg);
        }
    }
    let mut result = out.join("/");
    if result.is_empty() && !is_absolute {
        result = ".".to_string();
    }
    if !result.is_empty() && trailing_sep {
        result.push('/');
    }
    if is_absolute { format!("/{result}") } else { result }
}
