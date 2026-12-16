use arkanalyzer_core::base::ir::IrArena;
use arkanalyzer_core::common::registry::Registry;
use arkanalyzer_core::graph::cfg::Cfg;
use arkanalyzer_core::model::ark_file::{language, ArkFile};
use arkanalyzer_core::model::ark_signature::FileSignature;
use arkanalyzer_core::model::builder::ark_file_builder::build_ark_file;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).cloned().unwrap_or_else(|| "/home/redx/Projects/aa-rust-poc/rust/arkanalyzer-core/sdk/lib.es2015.core.d.ts".to_string());
    let text = std::fs::read_to_string(&path).unwrap();
    let name = std::path::Path::new(&path).file_name().unwrap().to_string_lossy().to_string();
    let script_kind = if path.ends_with(".ets") { 8 } else { 3 };
    let result = std::panic::catch_unwind(|| {
        let (ast, root) = arkanalyzer_parser::parser::parse_with_full_options(&name, &text, 99, script_kind, Vec::new(), String::new(), String::new(), Vec::new());
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let mut reg = Registry::new();
        let mut ir_arena = IrArena::new();
        let mut cfgs: Vec<Cfg> = Vec::new();
        let mut ark_file = ArkFile::new(language::TYPESCRIPT);
        ark_file.set_file_signature(&mut reg, &FileSignature::new("sdk", &name));
        build_ark_file(&mut reg, &mut ir_arena, &mut cfgs, &ast, root, &utf16, &mut ark_file, 0);
        (reg.class_sig_canonicalizer.size(), reg.method_sig_canonicalizer.size(), cfgs.len())
    });
    match result {
        Ok((classes, methods, cfgs)) => println!("OK classes={} methods={} cfgs={}", classes, methods, cfgs),
        Err(e) => {
            let msg = e.downcast_ref::<String>().map(|s| s.clone()).or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "unknown panic".to_string());
            println!("PANIC: {}", msg);
        }
    }
}
