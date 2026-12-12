use arkanalyzer_core::utils::path_transfer::transfer2_unix_path;

#[test]
fn converts_windows_separators_to_unix_ones() {
    assert_eq!(transfer2_unix_path("\\Users\\abc\\.ssh\\"), "/Users/abc/.ssh/");
    assert_eq!(transfer2_unix_path("\\a\\\\b\\c"), "/a/b/c");
    assert_eq!(transfer2_unix_path("a\\\\b\\c"), "a/b/c");
}

#[test]
fn keeps_already_unix_paths_unchanged() {
    assert_eq!(transfer2_unix_path("a/b/c"), "a/b/c");
    assert_eq!(transfer2_unix_path("/usr/local/bin"), "/usr/local/bin");
}
