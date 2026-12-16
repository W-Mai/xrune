use std::path::Path;
use std::process::ExitCode;
use std::{env, fs, io};
use xrune_fmt::format_ui_macros;

fn main() -> ExitCode {
    let mut path = None;
    let mut check = false;
    for arg in env::args_os().skip(1) {
        if arg == "--check" && !check {
            check = true;
        } else if path.is_none() && !arg.as_encoded_bytes().starts_with(b"-") {
            path = Some(arg);
        } else {
            return usage();
        }
    }
    let Some(path) = path else {
        return usage();
    };
    let path = Path::new(&path);
    match format_file(path, check) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{}: {err}", path.display());
            ExitCode::FAILURE
        }
    }
}

fn usage() -> ExitCode {
    eprintln!("Usage: xrune-fmt [--check] <file.rs>");
    ExitCode::from(2)
}

fn format_file(path: &Path, check: bool) -> io::Result<()> {
    let content = fs::read_to_string(path)?;
    let formatted = format_ui_macros(&content);
    if formatted == content {
        return Ok(());
    }
    if check {
        return Err(io::Error::other("not formatted"));
    }
    fs::write(path, formatted)
}
