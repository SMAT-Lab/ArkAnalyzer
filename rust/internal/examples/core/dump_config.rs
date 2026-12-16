use arkanalyzer_core::config::{build_scene_config_from_project, SceneConfig};
use arkanalyzer_core::utils::file_utils::get_file_language;
use arkanalyzer_core::utils::get_all_files::get_all_files;
use serde_json::{json, Value};

fn strs(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let ops: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut out: Vec<Value> = Vec::new();
    for o in ops.as_array().unwrap() {
        let op = o["op"].as_str().unwrap();
        let r = match op {
            "fileLanguage" => json!(get_file_language(o["file"].as_str().unwrap())),
            "getAllFiles" => {
                let dir = o["dir"].as_str().unwrap();
                let exts = strs(&o["exts"]);
                let ignore = strs(&o["ignore"]);
                json!(get_all_files(dir, &exts, &ignore))
            }
            "configProjectFiles" => {
                let dir = o["dir"].as_str().unwrap();
                let config = build_scene_config_from_project(dir, None, None);
                json!(config.get_project_files())
            }
            "configOptions" => {
                let dir = o["dir"].as_str().unwrap();
                let config: SceneConfig = build_scene_config_from_project(dir, None, None);
                json!({"exts": config.options.support_file_exts, "ignore": config.options.ignore_file_names, "enableBuiltIn": config.options.enable_built_in, "enableMethodBodyBuild": config.options.enable_method_body_build, "tsconfig": config.options.tsconfig})
            }
            "configProjectName" => {
                let dir = o["dir"].as_str().unwrap();
                let config = build_scene_config_from_project(dir, None, None);
                json!(config.get_target_project_name())
            }
            _ => panic!("bad op {op}"),
        };
        out.push(r);
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}