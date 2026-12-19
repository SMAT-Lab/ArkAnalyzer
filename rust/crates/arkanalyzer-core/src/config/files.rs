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

use crate::model::ark_file::language;
use std::path::Path;

const CXX_EXTENSIONS: [&str; 7] = [".c", ".cc", ".cpp", ".cxx", ".h", ".hh", ".hpp"];

pub fn extname(file: &str) -> String {
    let path = Path::new(file);
    match path.extension() {
        Some(ext) => format!(".{}", ext.to_string_lossy()),
        None => String::new(),
    }
}

#[doc(alias = "isDirectory")]
pub fn is_directory(src_path: &str) -> bool {
    std::fs::metadata(src_path).map(|m| m.is_dir()).unwrap_or(false)
}

#[doc(alias = "isAbsolutePath")]
pub fn is_absolute_path(path: &str) -> bool {
    path.starts_with('/') || path.starts_with('\\') || (path.len() >= 3 && path.as_bytes()[1] == b':' && path.as_bytes()[2] == b'\\' && path.as_bytes()[0].is_ascii_uppercase())
}

#[doc(alias = "getFileLanguage")]
pub fn get_file_language(file: &str) -> i32 {
    let extension = extname(file).to_lowercase();
    match extension.as_str() {
        ".ts" => language::TYPESCRIPT,
        ".ets" => language::ARKTS1_1,
        ".js" => language::JAVASCRIPT,
        e if CXX_EXTENSIONS.contains(&e) => language::CXX,
        _ => language::UNKNOWN,
    }
}

use std::collections::HashSet;

#[doc(alias = "getAllFiles")]
pub fn get_all_files(src_path: &str, exts: &[String], ignore: &[String]) -> Vec<String> {
    let mut filename_arr = Vec::new();
    let mut visited = HashSet::new();
    let ignore_set: HashSet<&str> = ignore.iter().map(|s| s.as_str()).collect();
    collect_files(src_path, exts, &ignore_set, &mut filename_arr, &mut visited);
    filename_arr
}

fn collect_files(src_path: &str, exts: &[String], ignore_files: &HashSet<&str>, filename_arr: &mut Vec<String>, visited: &mut HashSet<String>) {
    if !Path::new(src_path).exists() {
        return;
    }
    let real_src = match std::fs::canonicalize(src_path) {
        Ok(p) => p,
        Err(_) => return,
    };
    let real_src_str = real_src.to_string_lossy().to_string();
    if visited.contains(&real_src_str) {
        return;
    }
    visited.insert(real_src_str);

    let entries = match std::fs::read_dir(&real_src) {
        Ok(e) => e,
        Err(_) => return,
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|a| a.file_name());
    for entry in entries {
        let filename = entry.file_name().to_string_lossy().to_string();
        if ignore_files.contains(filename.as_str()) {
            continue;
        }
        let real_file = real_src.join(&filename);
        let real_file_str = real_file.to_string_lossy().to_string();
        let file_type = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => continue,
        };
        if file_type.is_dir() || (file_type.is_symlink() && is_directory(&real_file_str)) {
            collect_files(&real_file_str, exts, ignore_files, filename_arr, visited);
        } else {
            let ext = extname(&filename);
            if exts.iter().any(|e| e == &ext) {
                filename_arr.push(real_file_str);
            }
        }
    }
}
