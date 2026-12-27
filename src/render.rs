//! Layout and formatting. Labels, colors and number formats follow ccstatusline.

use std::fmt::Write;
use std::path::Path;

use serde_json::Value;
use unicode_width::UnicodeWidthChar;

use crate::context::{self, Compaction};
use crate::git;

// 256-color palette indexes.
const BLUE: u8 = 26;
const CYAN: u8 = 30;
const GRAY: u8 = 59;
const BRIGHT_CYAN: u8 = 80;
const MAGENTA: u8 = 96;
const BRIGHT_BLUE: u8 = 111;
const BRIGHT_MAGENTA: u8 = 140;

const SEPARATOR: &str = " | ";
const ELLIPSIS: &str = "...";
/// Columns left free for the padding Claude Code draws around the line.
const RESERVED_COLUMNS: usize = 5;

type Segment = (u8, String);

pub fn status_line(data: &Value, now: f64, columns: Option<usize>) -> String {
    let cwd = [&data["cwd"], &data["workspace"]["current_dir"]]
        .into_iter()
        .find_map(|v| v.as_str().filter(|s| !s.is_empty()))
        .unwrap_or(".");
    let cwd = Path::new(cwd);

    let mut first = git_segments(cwd);
    first.extend(model_segment(data));
    first.extend(context_segments(&data["context_window"], || {
        Compaction::load(cwd)
    }));

    let mut second = limit_segments(&data["rate_limits"], now);
    second.extend(cache_segment(&data["prompt_cache"], now));

    let width = columns.map(|c| c.saturating_sub(RESERVED_COLUMNS));
    let mut out = String::with_capacity(512);
    for line in [first, second] {
        if !line.is_empty() {
            write_line(&mut out, &line, width);
        }
    }
    out
}

fn git_segments(cwd: &Path) -> Vec<Segment> {
    let (worktree, branch) = match git::read(cwd) {
        Some(info) => (info.worktree, info.branch),
        None => ("no git".to_owned(), "no git".to_owned()),
    };
    vec![
        (BLUE, format!("\u{16830} {worktree}")),
        (MAGENTA, format!("⎇ {branch}")),
    ]
}

fn model_segment(data: &Value) -> Option<Segment> {
    let model = &data["model"];
    let name = model["display_name"].as_str().or(model["id"].as_str())?;
    // "Opus (1M context)" -> "Opus"
    let name = match name.find('(') {
        Some(i) if name.ends_with(')') => name[..i].trim_end(),
        _ => name,
    };
    let mut text = format!("Model: {name}");
    if let Some(level) = data["effort"]["level"].as_str() {
        let _ = write!(text, " ({level})");
    }
    Some((CYAN, text))
}

fn context_segments(window: &Value, compaction: impl FnOnce() -> Compaction) -> Vec<Segment> {
    let Some(tokens) = context::tokens(window) else {
        return Vec::new();
    };
    let percent = context::usable_percent(tokens, window, &compaction());
    vec![
        (CYAN, format!("Ctx(u) Used: {}%", one_decimal(percent))),
        (GRAY, format!("Ctx: {}", token_count(tokens))),
    ]
}

fn limit_segments(limits: &Value, now: f64) -> Vec<Segment> {
    let windows = [
        ("five_hour", "5h", "Reset", BRIGHT_MAGENTA),
        ("seven_day", "Weekly", "Weekly Reset", BRIGHT_BLUE),
    ];
    let mut segments = Vec::with_capacity(5);
    for (key, usage_label, reset_label, color) in windows {
        let window = &limits[key];
        if let Some(used) = window["used_percentage"].as_f64() {
            let used = one_decimal(used.clamp(0.0, 100.0));
            segments.push((color, format!("{usage_label}: {used}%")));
        }
        if let Some(resets_at) = window["resets_at"].as_f64() {
            let left = duration(resets_at - now);
            segments.push((color, format!("{reset_label}: {left}")));
        }
    }
    segments
}

fn cache_segment(cache: &Value, now: f64) -> Option<Segment> {
    let left = cache["expires_at"].as_f64()? - now;
    let text = if left <= 0.0 {
        "COLD".to_owned()
    } else if left < 60.0 {
        "<1m".to_owned()
    } else {
        duration(left)
    };
    Some((BRIGHT_CYAN, format!("Cache: {text}")))
}

/// Rounds halves up like JavaScript's `toFixed`, where Rust rounds to even.
fn one_decimal(value: f64) -> String {
    // Only x.25 and x.75 are exact ties in binary floating point.
    let is_tie = (value * 4.0) % 2.0 == 1.0;
    let value = if is_tie {
        (value * 10.0).ceil() / 10.0
    } else {
        value
    };
    format!("{value:.1}")
}

fn token_count(tokens: f64) -> String {
    // 999,950 and up would round to "1000.0k".
    if tokens >= 999_950.0 {
        format!("{}M", one_decimal(tokens / 1e6))
    } else if tokens >= 1000.0 {
        format!("{}k", one_decimal(tokens / 1e3))
    } else {
        format!("{tokens:.0}")
    }
}

fn duration(seconds: f64) -> String {
    let minutes = (seconds.max(0.0) / 60.0) as u64;
    let parts = [
        (minutes / 1440, "d"),
        (minutes / 60 % 24, "hr"),
        (minutes % 60, "m"),
    ];
    let mut out = String::new();
    for (value, unit) in parts {
        if value > 0 {
            let space = if out.is_empty() { "" } else { " " };
            let _ = write!(out, "{space}{value}{unit}");
        }
    }
    if out.is_empty() { "0m".to_owned() } else { out }
}

fn write_line(out: &mut String, segments: &[Segment], width: Option<usize>) {
    let text_width = |s: &str| s.chars().filter_map(char::width).sum::<usize>();
    let total = segments.iter().map(|(_, s)| text_width(s)).sum::<usize>()
        + SEPARATOR.len() * (segments.len() - 1);
    // Columns left for text when the line has to be cut, or `None` if it fits.
    let mut budget = match width {
        Some(width) if total > width => Some(width.saturating_sub(ELLIPSIS.len())),
        _ => None,
    };

    out.push_str("\x1b[0m");
    'line: for (i, (color, text)) in segments.iter().enumerate() {
        let separator = (i > 0).then_some((GRAY, SEPARATOR));
        for (color, text) in separator.into_iter().chain([(*color, text.as_str())]) {
            let _ = write!(out, "\x1b[38;5;{color}m");
            for c in text.chars().filter(|c| !c.is_control()) {
                if let Some(left) = &mut budget {
                    let char_width = c.width().unwrap_or(0);
                    if char_width > *left {
                        out.push_str(ELLIPSIS);
                        out.push_str("\x1b[39m");
                        break 'line;
                    }
                    *left -= char_width;
                }
                // Non-breaking spaces keep the UI from trimming or wrapping.
                out.push(if c == ' ' { '\u{a0}' } else { c });
            }
            out.push_str("\x1b[39m");
        }
    }
    out.push('\n');
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: f64 = 1_000_000.0;

    /// Drops colors and turns non-breaking spaces back into plain ones.
    fn plain(text: &str) -> String {
        let mut out = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            match c {
                '\x1b' => {
                    chars.find(|c| *c == 'm');
                }
                '\u{a0}' => out.push(' '),
                c => out.push(c),
            }
        }
        out
    }

    fn sample() -> Value {
        json!({
            "cwd": "/nonexistent-mkccstatus",
            "model": {"id": "claude-opus-5-6", "display_name": "Opus 5.6 (1M context)"},
            "effort": {"level": "high"},
            "context_window": {
                "context_window_size": 200_000,
                "current_usage": {"input_tokens": 84_200}
            },
            "rate_limits": {
                "five_hour": {"used_percentage": 23.5, "resets_at": NOW + 9000.0},
                "seven_day": {"used_percentage": 41.2, "resets_at": NOW + 300_000.0}
            },
            "prompt_cache": {"expires_at": NOW + 2520.0}
        })
    }

    #[test]
    fn usage_line() {
        let out = plain(&status_line(&sample(), NOW, None));
        assert_eq!(
            out.lines().nth(1),
            Some(
                "5h: 23.5% | Reset: 2hr 30m | Weekly: 41.2% | Weekly Reset: 3d 11hr 20m | Cache: 42m"
            )
        );
    }

    #[test]
    fn model_with_and_without_effort() {
        let mut data = sample();
        assert_eq!(model_segment(&data).unwrap().1, "Model: Opus 5.6 (high)");
        data.as_object_mut().unwrap().remove("effort");
        assert_eq!(model_segment(&data).unwrap().1, "Model: Opus 5.6");
    }

    #[test]
    fn missing_data_drops_segments() {
        let data = json!({"cwd": "/nonexistent-mkccstatus", "rate_limits": null});
        let out = plain(&status_line(&data, NOW, None));
        assert_eq!(out, "\u{16830} no git | ⎇ no git\n");
        assert!(!status_line(&Value::Null, NOW, None).is_empty());
    }

    #[test]
    fn cache_countdown() {
        let text = |left: f64| {
            cache_segment(&json!({"expires_at": NOW + left}), NOW)
                .unwrap()
                .1
        };
        assert_eq!(text(3600.0), "Cache: 1hr");
        assert_eq!(text(59.0), "Cache: <1m");
        assert_eq!(text(0.0), "Cache: COLD");
        assert_eq!(cache_segment(&json!({"expires_at": null}), NOW), None);
    }

    #[test]
    fn numbers() {
        assert_eq!(one_decimal(0.25), "0.3");
        assert_eq!(one_decimal(0.75), "0.8");
        assert_eq!(one_decimal(0.15), "0.1");
        assert_eq!(one_decimal(100.0), "100.0");
        assert_eq!(token_count(0.0), "0");
        assert_eq!(token_count(999.0), "999");
        assert_eq!(token_count(1000.0), "1.0k");
        assert_eq!(token_count(999_949.0), "999.9k");
        assert_eq!(token_count(999_950.0), "1.0M");
    }

    #[test]
    fn durations() {
        assert_eq!(duration(-5.0), "0m");
        assert_eq!(duration(59.0), "0m");
        assert_eq!(duration(3600.0), "1hr");
        assert_eq!(duration(86_460.0), "1d 1m");
    }

    #[test]
    fn long_lines_are_cut_to_the_terminal() {
        let segments = [(BLUE, "日本語".to_owned()), (CYAN, "abcdef".to_owned())];
        let cut = |width| {
            let mut out = String::new();
            write_line(&mut out, &segments, Some(width));
            plain(&out)
        };
        assert_eq!(cut(15), "日本語 | abcdef\n");
        assert_eq!(cut(14), "日本語 | ab...\n");
        assert_eq!(cut(6), "日...\n");
    }
}
