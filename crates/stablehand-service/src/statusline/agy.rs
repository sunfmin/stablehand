//! The two Gemini windows only. agy also sends the shared Claude/GPT
//! pool under 3p-* even when a Gemini model is selected.
use super::render::{ansi, bar, text, usage, width};
use serde_json::Value;
use stablehand_core::statusline::{Usage, Window};

pub(super) fn render(input: &Value, now: u64, compact: bool) -> String {
    let cwd = text(&input["workspace"]["current_dir"])
        .or_else(|| text(&input["cwd"]))
        .unwrap_or(".");
    let mut row = bar(&input["model"], super::Engine::Agy, None, cwd);
    let context = &input["context_window"];
    let size = context["context_window_size"].as_u64().unwrap_or_default();
    let used = usage(context);
    let pct = context["used_percentage"].as_f64().unwrap_or_else(|| {
        if size > 0 {
            100.0 * used / size as f64
        } else {
            0.
        }
    });
    row.context = pct.round() as u64;
    if size > 0 {
        let current = if used > 0. {
            used
        } else {
            size as f64 * pct / 100.
        };
        row.detail = format!(
            "({}/{})",
            format_tokens(current.round() as u64),
            format_tokens(size)
        );
    }
    let quota = &input["quota"];
    row.week = window(&quota["gemini-weekly"], now);
    row.five = window(&quota["gemini-5h"], now);
    ansi(row.line(width(input, 2), compact))
}

fn window(q: &Value, now: u64) -> Option<Window> {
    if q["disabled"] == true {
        return None;
    }
    let usage = match q["remaining_fraction"].as_f64() {
        Some(fraction) => Usage::Percent(((1. - fraction) * 100.).round() as u64),
        None => match &q["remaining_amount"] {
            Value::Number(n) => Usage::Remaining(n.to_string()),
            Value::String(n) if !n.is_empty() && !n.contains(char::is_control) => {
                Usage::Remaining(n.clone())
            }
            _ => return None,
        },
    };
    let left = q["reset_in_seconds"]
        .as_f64()
        .map(|v| v.round() as u64)
        .or_else(|| crate::time::parse(text(&q["reset_time"])?)?.checked_sub(now))
        .filter(|&s| s > 0);
    Some(Window {
        usage,
        left,
        clock: None,
    })
}

fn format_tokens(n: u64) -> String {
    let (v, whole, unit) = match n {
        0..1_000 => return n.to_string(),
        1_000..1_000_000 => (n as f64 / 1_000., 100., 'k'),
        _ => (n as f64 / 1_000_000., 10., 'M'),
    };
    let num = format!("{v:.*}", usize::from(v < whole));
    format!("{}{unit}", num.strip_suffix(".0").unwrap_or(&num))
}
