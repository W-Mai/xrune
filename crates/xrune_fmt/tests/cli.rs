use std::{fs, process::Command};

#[test]
fn check_accepts_either_position_and_never_writes() {
    let path = std::env::temp_dir().join(format!("xrune-fmt-{}.rs", std::process::id()));
    let source = "ui!{Column(){// heading\nText(\"A\")}}";
    fs::write(&path, source).unwrap();

    let command = || Command::new(env!("CARGO_BIN_EXE_xrune-fmt"));
    for args in [
        ["--check", path.to_str().unwrap()],
        [path.to_str().unwrap(), "--check"],
    ] {
        let result = command().args(args).output().unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }
    assert!(command().arg(&path).status().unwrap().success());
    assert!(
        command()
            .arg("--check")
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    fs::remove_file(path).unwrap();
}
