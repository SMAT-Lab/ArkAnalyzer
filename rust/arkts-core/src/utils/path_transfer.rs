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
    if is_absolute {
        format!("/{result}")
    } else {
        result
    }
}