mod context;
mod git;
mod render;

use std::io::{self, Read, Write};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

fn main() {
    let mut input = Vec::with_capacity(8 * 1024);
    if io::stdin().read_to_end(&mut input).is_err() {
        return;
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
}
