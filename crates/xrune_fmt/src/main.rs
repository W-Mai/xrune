use source::format_ui_macros;
use std::env;
use std::fs;

mod formatter;
mod source;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: xrune-fmt <file.rs> [--check]");
        std::process::exit(1);
    }

    let path = &args[1];
    let check_only = args.iter().any(|a| a == "--check");

    let content = fs::read_to_string(path).expect("failed to read file");
    let formatted = format_ui_macros(&content);

    if check_only {
        if formatted != content {
            eprintln!("{path}: not formatted");
            std::process::exit(1);
        }
    } else {
        fs::write(path, &formatted).expect("failed to write file");
    }
}
