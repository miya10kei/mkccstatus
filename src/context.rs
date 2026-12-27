//! Context window usage, measured against the point where Claude Code compacts.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

const DEFAULT_WINDOW: f64 = 200_000.0;
/// Estimated share of the window that fills before auto-compaction starts.
const USABLE_RATIO: f64 = 0.8;

/// Compaction settings that change how much of the window is usable.
#[derive(Default)]
pub struct Compaction {
    pub disabled: bool,
    pub window: Option<f64>,
    pub percent: Option<f64>,
}

impl Compaction {
    /// Environment variables win over settings files, as in Claude Code.
    pub fn load(cwd: &Path) -> Self {
        let (enabled, window) = read_settings(cwd);
        let is_on = |name| {
            env::var(name).is_ok_and(|v| {
                matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "1" | "true" | "yes" | "on"
                )
            })
        };
        let number = |name| env::var(name).ok()?.trim().parse::<f64>().ok();
        Self {
            disabled: enabled == Some(false)
                || is_on("DISABLE_AUTO_COMPACT")
                || is_on("DISABLE_COMPACT"),
            window: number("CLAUDE_CODE_AUTO_COMPACT_WINDOW")
                .filter(|w| *w > 0.0)
                .map(|w| w.clamp(100_000.0, 1_000_000.0))
                .or(window),
            percent: number("CLAUDE_AUTOCOMPACT_PCT_OVERRIDE"),
        }
    }

    fn usable(&self, window: f64) -> f64 {
        if self.disabled {
            return window;
        }
        let ratio = self
            .percent
            .filter(|p| (1.0..=100.0).contains(p))
            .map_or(USABLE_RATIO, |p| (p / 100.0).min(USABLE_RATIO));
        (self.window.unwrap_or(window).min(window) * ratio)
            .floor()
            .max(1.0)
    }
}

fn read_settings(cwd: &Path) -> (Option<bool>, Option<f64>) {
    let user_dir = env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(env::home_dir()?.join(".claude")));
    let mut enabled = None;
    let mut window = None;
    for dir in [Some(cwd.join(".claude")), user_dir].into_iter().flatten() {
        for name in ["settings.local.json", "settings.json"] {
            let Ok(bytes) = fs::read(dir.join(name)) else {
                continue;
            };
            let Ok(json) = serde_json::from_slice::<Value>(&bytes) else {
                continue;
            };
            enabled = enabled.or_else(|| json["autoCompactEnabled"].as_bool());
            window = window.or_else(|| json["autoCompactWindow"].as_f64().filter(|w| *w > 0.0));
        }
    }
    (enabled, window)
}

/// Tokens in the context window, or `None` before the first API response.
pub fn tokens(context_window: &Value) -> Option<f64> {
    let usage = &context_window["current_usage"];
    if usage.is_object() {
        let keys = [
            "input_tokens",
            "cache_creation_input_tokens",
            "cache_read_input_tokens",
        ];
        return Some(keys.iter().filter_map(|key| usage[key].as_f64()).sum());
    }
    let used = context_window["used_percentage"].as_f64()?;
    Some(used / 100.0 * context_window["context_window_size"].as_f64()?)
}

pub fn usable_percent(tokens: f64, context_window: &Value, compaction: &Compaction) -> f64 {
    let window = context_window["context_window_size"]
        .as_f64()
        .filter(|w| *w > 0.0)
        .unwrap_or(DEFAULT_WINDOW);
    (tokens / compaction.usable(window) * 100.0).min(100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn percent(compaction: Compaction) -> f64 {
        let window = json!({"context_window_size": 200_000});
        usable_percent(80_000.0, &window, &compaction)
    }

    #[test]
    fn tokens_exclude_output() {
        let window = json!({"current_usage": {
            "input_tokens": 1, "output_tokens": 1000,
            "cache_creation_input_tokens": 20, "cache_read_input_tokens": 300
        }});
        assert_eq!(tokens(&window), Some(321.0));
    }

    #[test]
    fn tokens_fall_back_to_percentage() {
        let mut window = json!({
            "current_usage": null, "used_percentage": 10, "context_window_size": 200_000
        });
        assert_eq!(tokens(&window), Some(20_000.0));
        window["used_percentage"] = Value::Null;
        assert_eq!(tokens(&window), None);
    }

    #[test]
    fn compaction_changes_the_usable_window() {
        assert_eq!(percent(Compaction::default()), 50.0);
        let disabled = Compaction {
            disabled: true,
            ..Default::default()
        };
        assert_eq!(percent(disabled), 40.0);
        let smaller_window = Compaction {
            window: Some(125_000.0),
            ..Default::default()
        };
        assert_eq!(percent(smaller_window), 80.0);
        let earlier = Compaction {
            percent: Some(50.0),
            ..Default::default()
        };
        assert_eq!(percent(earlier), 80.0);
    }
}
