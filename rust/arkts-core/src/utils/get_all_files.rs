use crate::utils::file_utils::{extname, is_directory};
use std::collections::HashSet;
use std::path::Path;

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
    entries.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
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