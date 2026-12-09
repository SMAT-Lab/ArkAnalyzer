fn main() {
    let command = std::env::args().nth(1).unwrap_or_else(|| "help".to_string());
    match command.as_str() {
        "version" => println!("{}", env!("CARGO_PKG_VERSION")),
        _ => {
            println!("usage: cargo xtask <command>");
            println!("  version   print the workspace version");
        }
    }
}
