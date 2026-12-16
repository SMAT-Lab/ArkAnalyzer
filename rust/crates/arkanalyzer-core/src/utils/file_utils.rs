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

pub fn is_directory(src_path: &str) -> bool {
    std::fs::metadata(src_path).map(|m| m.is_dir()).unwrap_or(false)
}

pub fn is_absolute_path(path: &str) -> bool {
    path.starts_with('/') || path.starts_with('\\') || (path.len() >= 3 && path.as_bytes()[1] == b':' && path.as_bytes()[2] == b'\\' && path.as_bytes()[0].is_ascii_uppercase())
}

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
