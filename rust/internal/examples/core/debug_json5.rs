fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).cloned().unwrap_or_else(|| "/home/redx/Tests/hm/applications_photos/build-profile.json5".to_string());
    let text = std::fs::read_to_string(&path).unwrap();
    let v = arkanalyzer_core::json5::parse_json5(&text);
    let modules = v["modules"].as_array().unwrap();
    println!("modules={}", modules.len());
    for m in modules {
        println!("{} {}", m["name"].as_str().unwrap(), m["srcPath"].as_str().unwrap());
    }
}
