mod context;
mod git;
mod render;

use std::io::{self, Read, Write};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

const VERSION: &str = concat!("mkccstatus ", env!("CARGO_PKG_VERSION"));
const HELP: &str = "\
A lightweight status line for Claude Code.

Reads the session JSON from stdin and prints one line. Set it as the
statusLine command in Claude Code's settings.json.

Usage: mkccstatus [OPTIONS]
       mkccstatus completion zsh

Commands:
  completion zsh  Print the zsh completion script

Options:
  -h, --help     Print help
  -V, --version  Print version";

const ZSH_COMPLETION: &str = include_str!("../completions/_mkccstatus");

fn main() -> ExitCode {
    // Without this check, a run by hand would sit waiting for stdin.
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !args.is_empty() {
        let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
        let args: Vec<_> = args.iter().map(AsRef::as_ref).collect();
        return match args[..] {
            ["-V" | "--version", ..] => print(VERSION),
            ["-h" | "--help", ..] => print(HELP),
            ["completion", "zsh"] => print(ZSH_COMPLETION.trim_end()),
            _ => {
                eprintln!(
                    "mkccstatus: unknown arguments '{}', see --help",
                    args.join(" ")
                );
                ExitCode::from(2)
            }
        };
    }

    let mut input = Vec::with_capacity(8 * 1024);
    if io::stdin().read_to_end(&mut input).is_err() {
        return ExitCode::FAILURE;
    }
    // Unreadable input is treated as an empty object: a status line should
    // degrade to fewer segments, never to an error message in the UI.
    let data: Value = serde_json::from_slice(&input).unwrap_or(Value::Null);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    let columns = std::env::var("COLUMNS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .filter(|&c| c > 0);

    let output = render::status_line(&data, now, columns);
    // Claude Code cancels in-flight runs, so a closed pipe is expected.
    let _ = io::stdout().write_all(output.as_bytes());
    ExitCode::SUCCESS
}

fn print(text: &str) -> ExitCode {
    // Unlike println!, this does not panic on a closed pipe.
    let _ = writeln!(io::stdout(), "{text}");
    ExitCode::SUCCESS
}
