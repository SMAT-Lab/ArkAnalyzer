fn main() {
    let files = arkanalyzer_core::sdk::fetch_built_in_files();
    println!("count={}", files.len());
    for (name, _) in &files {
        println!("{}", name);
    }
}
