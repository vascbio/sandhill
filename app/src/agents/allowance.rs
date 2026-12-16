//! What is left of the AI conversation's account limits (Juanjose,
//! 2026-11-26; `docs/design/look-refresh-plan.md`, idea B), shown in the
//! title bar over the right column since 2026-12-16 (`title_usage`): the
//! limit closest to running out, and when it resets, "5-hour: 69% left ·
//! resets in 2h 40m", with every limit in its tooltip. It reads only what is
//! already known (what the agent reported by itself while it ran, else
//! the last check saved on the device, with its age) and never asks an
//! agent anything (agents.md, 2026-11-14).
//!
//! Both kinds of report hold `rate_limits` as windows of
//! `{used_percentage, resets_at?, window_minutes?, observed_at_ms?}`:
//! Claude Code's status line names them `five_hour` and `seven_day`, with
//! the reading's time in the status's `quota_observed_at_ms`; Codex's are
//! `primary` and `secondary`, each with its length and time.

use serde_json::Value;

/// How the line is coloured: quiet grey, amber under 30% left, red under
/// 10%.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Quiet,
    Low,
    Critical,
}

/// What the line says.
#[derive(Debug, Clone, PartialEq)]
pub struct Allowance {
    /// "5-hour", "Weekly".
    pub label: String,
    /// The share left, 0 to 100.
    pub left: f32,
    /// When it resets, when the agent said.
    pub reset_ms: Option<i64>,
    /// When it was checked, for a saved check (its age is shown); `None`
    /// for what the conversation's agent reported while it ran.
    pub checked_ms: Option<i64>,
}

impl Allowance {
    pub fn level(&self) -> Level {
        if self.left < 10.0 {
            Level::Critical
        } else if self.left < 30.0 {
            Level::Low
        } else {
            Level::Quiet
        }
    }

    /// "5-hour: 69% left · resets in 2h 40m", with "· checked 3h ago" for a
    /// saved check.
    pub fn words(&self, now_ms: i64) -> String {
        let mut words = format!("{}: {:.0}% left", self.label, self.left);
        if let Some(reset) = self.reset_ms {
            words.push_str(&format!(
                " · resets in {}",
                countdown((reset - now_ms) / 1000)
            ));
        }
        if let Some(checked) = self.checked_ms {
            let ago = (now_ms - checked).max(0) / 1000;
            if ago < 60 {
                words.push_str(" · checked just now");
            } else {
                words.push_str(&format!(" · checked {} ago", countdown(ago)));
            }
        }
        words
    }
}

/// The limit closest to running out for a conversation: from its agent's
/// own report (`status`, the conversation's `agent.status`), else from the
/// account's saved check (`saved`, its `usage`). `None` when nothing is
/// known or every known window has reset since.
pub fn allowance(
    status: Option<&Value>,
    running: bool,
    saved: Option<&Value>,
    now_ms: i64,
) -> Option<Allowance> {
    windows(status, running, saved, now_ms).into_iter().next()
}

/// Every limit still current for a conversation, the one closest to
/// running out first, from the same report as [`allowance`].
pub fn windows(
    status: Option<&Value>,
    running: bool,
    saved: Option<&Value>,
    now_ms: i64,
) -> Vec<Allowance> {
    if let Some(status) = status {
        let mut live = current(
            &status["rate_limits"],
            status["quota_observed_at_ms"].as_i64(),
            now_ms,
        );
        if !live.is_empty() {
            // What the agent reports while it runs needs no age; once it
            // has ended, its last report is a check like any other.
            if running {
                for window in &mut live {
                    window.checked_ms = None;
                }
            }
            return live;
        }
    }
    saved.map_or_else(Vec::new, |saved| {
        current(
            &saved["rate_limits"],
            saved["observed_at_ms"].as_i64(),
            now_ms,
        )
    })
}

/// The windows still current, the one closest to running out first.
fn current(limits: &Value, observed: Option<i64>, now_ms: i64) -> Vec<Allowance> {
    let Some(limits) = limits.as_object() else {
        return Vec::new();
    };
    let mut all: Vec<Allowance> = limits
        .iter()
        .filter_map(|(key, window)| {
            let used = window["used_percentage"]
                .as_f64()
                .filter(|n| (0.0..=100.0).contains(n))? as f32;
            let seen = window["observed_at_ms"].as_i64().or(observed)?;
            let minutes = window["window_minutes"].as_u64().or(match key.as_str() {
                "five_hour" => Some(300),
                "seven_day" => Some(10_080),
                _ => None,
            });
            let reset_ms = timestamp(&window["resets_at"]);
            if seen <= 0 || seen > now_ms + 60_000 {
                return None;
            }
            // A window that has reset since says nothing now.
            let current = match (reset_ms, minutes) {
                (Some(reset), _) => reset > now_ms,
                (None, Some(minutes)) => now_ms - seen < minutes as i64 * 60_000,
                (None, None) => true,
            };
            current.then(|| Allowance {
                label: label(key, minutes),
                left: 100.0 - used,
                reset_ms,
                checked_ms: Some(seen),
            })
        })
        .collect();
    all.sort_by(|a, b| a.left.total_cmp(&b.left));
    all
}

/// "5-hour", "Weekly", "2-hour", "3-day"; else the window's own name.
fn label(key: &str, minutes: Option<u64>) -> String {
    match minutes {
        Some(300) => "5-hour".into(),
        Some(10_080) => "Weekly".into(),
        Some(m) if m > 0 && m % 1440 == 0 => format!("{}-day", m / 1440),
        Some(m) if m > 0 && m % 60 == 0 => format!("{}-hour", m / 60),
        Some(m) if m > 0 => format!("{m}-minute"),
        _ => key.replace('_', " "),
    }
}

/// Unix seconds or an RFC 3339 time, in milliseconds.
fn timestamp(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .and_then(|seconds| seconds.checked_mul(1000))
        .or_else(|| {
            chrono::DateTime::parse_from_rfc3339(value.as_str()?)
                .ok()
                .map(|at| at.timestamp_millis())
        })
}

/// "3d 4h", "2h 40m", "52m", as Welcome → Agents → Usage counts down.
pub fn countdown(seconds: i64) -> String {
    if seconds >= 86_400 {
        format!("{}d {}h", seconds / 86_400, seconds % 86_400 / 3600)
    } else if seconds >= 3600 {
        format!("{}h {}m", seconds / 3600, seconds % 3600 / 60)
    } else {
        format!("{}m", seconds.max(0).cast_unsigned().div_ceil(60))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: i64 = 1_800_000_000_000;

    #[test]
    fn claude_codes_report_shows_the_limit_closest_to_running_out() {
        // As Claude Code's status line has them: the share used.
        let status = json!({
            "quota_observed_at_ms": NOW - 5_000,
            "rate_limits": {
                "five_hour": {"used_percentage": 31, "resets_at": "2027-01-15T10:40:00Z"},
                "seven_day": {"used_percentage": 12}
            }
        });
        let reset = chrono::DateTime::parse_from_rfc3339("2027-01-15T10:40:00Z")
            .unwrap()
            .timestamp_millis();
        let now = reset - (2 * 3600 + 40 * 60) * 1000;
        let line = allowance(Some(&status), true, None, now).unwrap();
        // What is left, not what was used.
        assert_eq!(line.words(now), "5-hour: 69% left · resets in 2h 40m");
        assert_eq!(line.level(), Level::Quiet);
        // Every limit for the title bar's tooltip, the closest first.
        let all = windows(Some(&status), true, None, now);
        let words: Vec<String> = all.iter().map(|w| w.words(now)).collect();
        assert_eq!(
            words,
            ["5-hour: 69% left · resets in 2h 40m", "Weekly: 88% left"]
        );
        assert_eq!(all.first(), Some(&line));
        assert!(windows(None, false, None, now).is_empty());
    }

    #[test]
    fn codexs_report_counts_down_and_turns_amber_then_red() {
        let window = |used: f64| {
            json!({"rate_limits": {
                "primary": {"used_percentage": used, "resets_at": (NOW + 52 * 60_000) / 1000,
                            "window_minutes": 300, "observed_at_ms": NOW - 1000},
                "secondary": {"used_percentage": 20, "resets_at": (NOW + 86_400_000 * 3) / 1000,
                              "window_minutes": 10080, "observed_at_ms": NOW - 1000}
            }})
        };
        let low = allowance(Some(&window(82.0)), true, None, NOW).unwrap();
        assert_eq!(low.words(NOW), "5-hour: 18% left · resets in 52m");
        assert_eq!(low.level(), Level::Low);
        assert_eq!(
            allowance(Some(&window(93.0)), true, None, NOW)
                .unwrap()
                .level(),
            Level::Critical
        );
        // The weekly limit when it is the closer one.
        let weekly = allowance(Some(&window(10.0)), true, None, NOW).unwrap();
        assert_eq!(weekly.words(NOW), "Weekly: 80% left · resets in 3d 0h");
    }

    #[test]
    fn a_saved_check_says_how_old_it_is() {
        let saved = json!({"observed_at_ms": NOW - 3 * 3_600_000, "rate_limits": {
            "primary": {"used_percentage": 40, "resets_at": (NOW + 3_600_000) / 1000, "window_minutes": 300}
        }});
        let line = allowance(None, false, Some(&saved), NOW).unwrap();
        assert_eq!(
            line.words(NOW),
            "5-hour: 60% left · resets in 1h 0m · checked 3h 0m ago"
        );
        // The conversation's own report wins over a saved check.
        let status = json!({"rate_limits": {"primary": {"used_percentage": 50,
            "resets_at": (NOW + 3_600_000) / 1000, "window_minutes": 300, "observed_at_ms": NOW}}});
        let line = allowance(Some(&status), true, Some(&saved), NOW).unwrap();
        assert_eq!(line.words(NOW), "5-hour: 50% left · resets in 1h 0m");
        // An ended conversation's last report says how old it is.
        let line = allowance(Some(&status), false, Some(&saved), NOW + 120_000).unwrap();
        assert!(line.words(NOW + 120_000).ends_with(" · checked 2m ago"));
    }

    #[test]
    fn nothing_known_or_a_reset_window_shows_no_line() {
        assert_eq!(allowance(None, false, None, NOW), None);
        assert_eq!(
            allowance(Some(&json!({"model": "x"})), true, Some(&json!({})), NOW),
            None
        );
        // Reset since it was reported.
        let reset = json!({"rate_limits": {"primary": {"used_percentage": 99,
            "resets_at": (NOW - 1000) / 1000, "window_minutes": 300, "observed_at_ms": NOW - 9_000_000}}});
        assert_eq!(allowance(Some(&reset), true, None, NOW), None);
        // Claude Code without a reset time, seen longer ago than its window.
        let old = json!({"quota_observed_at_ms": NOW - 6 * 3_600_000,
            "rate_limits": {"five_hour": {"used_percentage": 80}}});
        assert_eq!(allowance(Some(&old), true, None, NOW), None);
    }
}
