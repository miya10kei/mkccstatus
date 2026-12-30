use std::process::{Command, Output, Stdio};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mkccstatus"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn version_matches_the_package() {
    let expected = format!("mkccstatus {}\n", env!("CARGO_PKG_VERSION"));
    for flag in ["-V", "--version"] {
        let out = run(&[flag]);
        assert!(out.status.success());
        assert_eq!(String::from_utf8(out.stdout).unwrap(), expected);
    }
}

#[test]
fn help_lists_the_options() {
    for flag in ["-h", "--help"] {
        let out = run(&[flag]);
        assert!(out.status.success());
        assert!(String::from_utf8(out.stdout).unwrap().contains("--version"));
    }
}

#[test]
fn completion_prints_the_zsh_script() {
    let out = run(&["completion", "zsh"]);
    assert!(out.status.success());
    let script = String::from_utf8(out.stdout).unwrap();
    assert!(script.starts_with("#compdef mkccstatus\n"));
}

#[test]
fn unknown_arguments_fail() {
    for args in [&["--verison"][..], &["completion"], &["completion", "fish"]] {
        let out = run(args);
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn no_arguments_prints_the_status_line() {
    let out = run(&[]);
    assert!(out.status.success());
    assert!(!out.stdout.is_empty());
}
