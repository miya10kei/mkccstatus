//! Layout and formatting. Percentages are always the share already used, and
//! times are always what is left.

use std::fmt::Write;
use std::path::Path;

use serde_json::Value;
use unicode_width::UnicodeWidthChar;

use crate::context::{self, Compaction};
use crate::git;

// Terminal 16-color foregrounds, so the line follows the user's theme.
const RED: u8 = 31;
const GREEN: u8 = 32;
const YELLOW: u8 = 33;
const BLUE: u8 = 34;
const MAGENTA: u8 = 35;
const CYAN: u8 = 36;
const DEFAULT: u8 = 39;
const GRAY: u8 = 90;

/// Usage percentages from which the number turns yellow, then red.
const WARN_PERCENT: f64 = 70.0;
const ALERT_PERCENT: f64 = 90.0;
/// The cache countdown turns yellow below this many seconds.
const CACHE_WARN_SECONDS: f64 = 300.0;

const SEPARATOR: &str = " | ";
const ELLIPSIS: &str = "...";
/// Columns left free for the padding Claude Code draws around the line.
const RESERVED_COLUMNS: usize = 5;

type Span = (u8, String);
/// Spans drawn without a separator between them.
type Segment = Vec<Span>;

pub fn status_line(data: &Value, now: f64, columns: Option<usize>) -> String {
    let cwd = [&data["cwd"], &data["workspace"]["current_dir"]]
        .into_iter()
        .find_map(|v| v.as_str().filter(|s| !s.is_empty()))
        .unwrap_or(".");
    let cwd = Path::new(cwd);

    let mut first = git_segments(cwd);
    first.extend(model_segment(data));
    first.extend(context_segment(data, now, || Compaction::load(cwd)));
    let second = limit_segments(&data["rate_limits"], now);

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
    let Some(info) = git::read(cwd) else {
        return vec![vec![(MAGENTA, "⎇ no git".to_owned())]];
    };
    let mut segments = Vec::with_capacity(5);
    if let Some(worktree) = info.worktree {
        segments.push(vec![(BLUE, format!("\u{16830} {worktree}"))]);
    }
    segments.push(vec![(MAGENTA, format!("⎇ {}", info.branch))]);
    segments
}

fn model_segment(data: &Value) -> Option<Segment> {
    let model = &data["model"];
    let name = model["display_name"].as_str().or(model["id"].as_str())?;
    // "Opus (1M context)" -> "Opus"
    let name = match name.find('(') {
        Some(i) if name.ends_with(')') => name[..i].trim_end(),
        _ => name,
    };
    let mut text = name.to_owned();
    if let Some(level) = data["effort"]["level"].as_str() {
        let _ = write!(text, " ({level})");
    }
    Some(vec![(CYAN, text)])
}

/// `Ctx 53% used (84k ◷42m)`: the prompt cache holds the context, so its
/// countdown sits next to the token count.
fn context_segment(
    data: &Value,
    now: f64,
    compaction: impl FnOnce() -> Compaction,
) -> Option<Segment> {
    let window = &data["context_window"];
    let tokens = context::tokens(window)?;
    let percent = context::usable_percent(tokens, window, &compaction());
    let mut segment = vec![
        (GRAY, "Ctx ".to_owned()),
        used(percent),
        (DEFAULT, format!(" ({}", token_count(tokens))),
    ];
    if let Some(cache) = cache_span(&data["prompt_cache"], now) {
        segment.push((DEFAULT, " ".to_owned()));
        segment.push(cache);
    }
    segment.push((DEFAULT, ")".to_owned()));
    Some(segment)
}

fn limit_segments(limits: &Value, now: f64) -> Vec<Segment> {
    let mut segments = Vec::with_capacity(3);
    for (key, label) in [("five_hour", "5h "), ("seven_day", "7d ")] {
        let window = &limits[key];
        let usage = window["used_percentage"].as_f64();
        let reset = window["resets_at"].as_f64();
        if usage.is_none() && reset.is_none() {
            continue;
        }
        let mut segment = vec![(GRAY, label.to_owned())];
        segment.extend(usage.map(used));
        if let Some(resets_at) = reset {
            let space = if usage.is_some() { " " } else { "" };
            segment.push((DEFAULT, format!("{space}↻{}", duration(resets_at - now))));
        }
        segments.push(segment);
    }
    segments
}

/// `◷` marks time until expiry, as opposed to `↻` for time until a reset.
fn cache_span(cache: &Value, now: f64) -> Option<Span> {
    let left = cache["expires_at"].as_f64()? - now;
    let text = if left > 0.0 {
        format!("◷{}", duration(left))
    } else {
        "◷COLD".to_owned()
    };
    let color = if left < CACHE_WARN_SECONDS {
        YELLOW
    } else {
        DEFAULT
    };
    Some((color, text))
}

fn used(percent: f64) -> Span {
    // Round first, so the color always agrees with the number shown.
    let percent = percent.clamp(0.0, 100.0).round();
    let color = if percent >= ALERT_PERCENT {
        RED
    } else if percent >= WARN_PERCENT {
        YELLOW
    } else {
        GREEN
    };
    (color, format!("{percent}% used"))
}

fn token_count(tokens: f64) -> String {
    // 999,500 and up would round to "1000k".
    if tokens >= 999_500.0 {
        format!("{:.1}M", tokens / 1e6)
    } else if tokens >= 1000.0 {
        format!("{}k", (tokens / 1e3).round())
    } else {
        format!("{}", tokens.round())
    }
}

/// The two largest units: `3d11h`, `2h30m`, `42m`.
fn duration(seconds: f64) -> String {
    let minutes = (seconds.max(0.0) / 60.0) as u64;
    let (days, hours, mins) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    let (large, small) = match (days, hours) {
        (0, 0) if mins == 0 => return "<1m".to_owned(),
        (0, 0) => return format!("{mins}m"),
        (0, _) => ((hours, "h"), (mins, "m")),
        _ => ((days, "d"), (hours, "h")),
    };
    let mut out = format!("{}{}", large.0, large.1);
    if small.0 > 0 {
        let _ = write!(out, "{}{}", small.0, small.1);
    }
    out
}

fn write_line(out: &mut String, segments: &[Segment], width: Option<usize>) {
    let text_width = |s: &str| s.chars().filter_map(char::width).sum::<usize>();
    let total = segments
        .iter()
        .flatten()
        .map(|(_, s)| text_width(s))
        .sum::<usize>()
        + SEPARATOR.len() * (segments.len() - 1);
    // Columns left for text when the line has to be cut, or `None` if it fits.
    let mut budget = match width {
        Some(width) if total > width => Some(width.saturating_sub(ELLIPSIS.len())),
        _ => None,
    };

    out.push_str("\x1b[0m");
    'line: for (i, segment) in segments.iter().enumerate() {
        let separator = (i > 0).then_some((GRAY, SEPARATOR));
        for (color, text) in separator
            .into_iter()
            .chain(segment.iter().map(|(color, text)| (*color, text.as_str())))
        {
            let _ = write!(out, "\x1b[{color}m");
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

    fn text(segment: &Segment) -> String {
        segment.iter().map(|(_, text)| text.as_str()).collect()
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
            Some("5h 24% used ↻2h30m | 7d 41% used ↻3d11h")
        );
    }

    #[test]
    fn model_with_and_without_effort() {
        let mut data = sample();
        assert_eq!(text(&model_segment(&data).unwrap()), "Opus 5.6 (high)");
        data.as_object_mut().unwrap().remove("effort");
        assert_eq!(text(&model_segment(&data).unwrap()), "Opus 5.6");
    }

    #[test]
    fn missing_data_drops_segments() {
        let data = json!({"cwd": "/nonexistent-mkccstatus", "rate_limits": null});
        let out = plain(&status_line(&data, NOW, None));
        assert_eq!(out, "⎇ no git\n");
        assert!(!status_line(&Value::Null, NOW, None).is_empty());
    }

    #[test]
    fn cache_countdown() {
        let cache = |left: f64| cache_span(&json!({"expires_at": NOW + left}), NOW).unwrap();
        assert_eq!(cache(3600.0), (DEFAULT, "◷1h".to_owned()));
        assert_eq!(cache(300.0), (DEFAULT, "◷5m".to_owned()));
        assert_eq!(cache(299.0), (YELLOW, "◷4m".to_owned()));
        assert_eq!(cache(59.0), (YELLOW, "◷<1m".to_owned()));
        assert_eq!(cache(0.0), (YELLOW, "◷COLD".to_owned()));
        assert_eq!(cache_span(&json!({"expires_at": null}), NOW), None);
    }

    #[test]
    fn usage_color_follows_the_number_shown() {
        for (percent, color, shown) in [
            (0.0, GREEN, "0% used"),
            (69.4, GREEN, "69% used"),
            (69.5, YELLOW, "70% used"),
            (89.4, YELLOW, "89% used"),
            (90.0, RED, "90% used"),
            (120.0, RED, "100% used"),
        ] {
            assert_eq!(used(percent), (color, shown.to_owned()));
        }
    }

    #[test]
    fn context_combines_percentage_tokens_and_cache() {
        let context = |data: &Value| Some(text(&context_segment(data, NOW, Compaction::default)?));
        let mut data = sample();
        assert_eq!(context(&data).unwrap(), "Ctx 53% used (84k ◷42m)");
        data["prompt_cache"] = Value::Null;
        assert_eq!(context(&data).unwrap(), "Ctx 53% used (84k)");
        assert_eq!(context(&Value::Null), None);
    }

    #[test]
    fn limits_show_whichever_half_is_known() {
        let limits = json!({
            "five_hour": {"used_percentage": 10},
            "seven_day": {"resets_at": NOW + 60.0}
        });
        let texts: Vec<_> = limit_segments(&limits, NOW).iter().map(text).collect();
        assert_eq!(texts, ["5h 10% used", "7d ↻1m"]);
    }

    #[test]
    fn token_counts() {
        assert_eq!(token_count(0.0), "0");
        assert_eq!(token_count(999.0), "999");
        assert_eq!(token_count(1000.0), "1k");
        assert_eq!(token_count(999_499.0), "999k");
        assert_eq!(token_count(999_500.0), "1.0M");
    }

    #[test]
    fn durations() {
        assert_eq!(duration(-5.0), "<1m");
        assert_eq!(duration(59.0), "<1m");
        assert_eq!(duration(3600.0), "1h");
        assert_eq!(duration(9000.0), "2h30m");
        assert_eq!(duration(86_460.0), "1d");
        assert_eq!(duration(300_000.0), "3d11h");
    }

    #[test]
    fn long_lines_are_cut_to_the_terminal() {
        let segments = [
            vec![(BLUE, "日本語".to_owned())],
            vec![(GRAY, "abc".to_owned()), (CYAN, "def".to_owned())],
        ];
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
