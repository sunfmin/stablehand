//! Read a session's fields, Git state and terminal width once per refresh.
//! Both output formats use the very same rows, including their colors.
use super::{Engine, Shown};
use crate::{bounded, time};
use serde_json::{Value, json};
use stablehand_core::statusline::{Bar, Color, Line, Usage, Window};
use std::fmt::Write;
use std::os::fd::AsRawFd;
use std::process::{Command, Stdio};
use std::time::Duration;

pub(super) fn text(v: &Value) -> Option<&str> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

/// A single bounded status call also works before the first commit.
fn branch(cwd: &str) -> Option<(String, bool)> {
    let mut cmd = Command::new("git");
    cmd.args([
        "--no-optional-locks",
        "-C",
        cwd,
        "status",
        "--porcelain=v2",
        "--branch",
    ])
    .stdin(Stdio::null())
    .stderr(Stdio::null());
    let bounded::Ran::Exited(Some(0), bytes) =
        bounded::run(cmd, Duration::from_millis(300)).ok()?
    else {
        return None;
    };
    let output = String::from_utf8_lossy(&bytes);
    let name = output
        .lines()
        .find_map(|line| line.strip_prefix("# branch.head "))?;
    let dirty = output.lines().any(|line| !line.starts_with('#'));
    (name != "(detached)").then(|| (clean(name), dirty))
}

pub(super) fn bar(m: &Value, engine: Engine, effort: Option<&str>, cwd: &str) -> Bar {
    let (model, effort) = stablehand_core::statusline::model(
        engine,
        text(&m["display_name"]),
        text(&m["id"]),
        effort.or_else(|| text(&m["effort"])),
    );

    let (branch, dirty) = branch(cwd).unwrap_or_default();
    Bar {
        model: clean(&model),
        effort: clean(&effort),
        branch,
        dirty,
        ..Bar::default()
    }
}

fn terminal() -> Option<u64> {
    let tty = std::fs::File::open("/dev/tty").ok()?;
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: the open terminal descriptor and writable winsize live through ioctl.
    let rc = unsafe { libc::ioctl(tty.as_raw_fd(), libc::TIOCGWINSZ, &mut size) };
    (rc == 0 && size.ws_col > 0).then_some(u64::from(size.ws_col))
}

/// The command's stdout is a pipe. Claude supplies COLUMNS and leaves
/// two cells on either side. Codex indents by two. On its first refresh
/// agy can still report 80 columns even on a smaller terminal.
pub(super) fn width(input: &Value, margin: u64) -> usize {
    let actual = std::env::var("COLUMNS")
        .ok()
        .and_then(|s| s.parse().ok())
        .filter(|&n| n > 0)
        .or_else(terminal);
    let reported = input["terminal_width"].as_u64().filter(|&n| n > 0);
    actual
        .into_iter()
        .chain(reported)
        .min()
        .unwrap_or(100)
        .saturating_sub(margin) as usize
}

pub(super) fn ansi(line: Line) -> String {
    let mut out = String::new();
    for (color, s) in line.0 {
        match color {
            Color::Plain => out.push_str(&s),
            Color::Dim => out.push_str(&format!("\x1b[2m{s}\x1b[0m")),
            Color::Rgb(r, g, b) => {
                let _ = write!(out, "\x1b[38;2;{r};{g};{b}m{s}\x1b[0m");
            }
        }
    }
    out
}

pub(super) fn tree(line: Line) -> Value {
    let children: Vec<_> = line
        .0
        .into_iter()
        .map(|(color, s)| {
            let color = match color {
                Color::Plain => None,
                Color::Dim => Some("#888888".to_string()),
                Color::Rgb(r, g, b) => Some(format!("#{r:02x}{g:02x}{b:02x}")),
            };
            json!({"type":"text","props":{"color":color},"children":[s]})
        })
        .collect();
    json!({"type":"text","props":{"preserveWhitespace":true},"children":children})
}

/// Local reset time for the five-hour window, like 9:05am.
fn clock(at: u64) -> Option<String> {
    let secs = libc::time_t::try_from(at).ok()?;
    let mut tm = std::mem::MaybeUninit::uninit();
    // SAFETY: localtime_r initializes the supplied tm on success only.
    let tm = unsafe {
        if libc::localtime_r(&secs, tm.as_mut_ptr()).is_null() {
            return None;
        }
        tm.assume_init()
    };
    let suffix = if tm.tm_hour < 12 { "am" } else { "pm" };
    Some(format!(
        "{}:{:02}{suffix}",
        (tm.tm_hour + 11) % 12 + 1,
        tm.tm_min
    ))
}

pub(super) fn window(used: f64, at: Option<u64>, now: u64, weekly: bool) -> Window {
    Window {
        usage: Usage::Percent(used.round() as u64),
        clock: at.filter(|&t| !weekly && t > now).and_then(clock),
        left: time::until(at, now),
    }
}

pub(super) fn usage(context: &Value) -> f64 {
    [
        "input_tokens",
        "cache_creation_input_tokens",
        "cache_read_input_tokens",
    ]
    .iter()
    .filter_map(|key| context["current_usage"][key].as_f64())
    .sum()
}

pub(super) fn claude(
    input: &Value,
    now: u64,
    compact: bool,
    account: Option<&str>,
    books: &[Shown],
) -> String {
    let cwd = text(&input["cwd"])
        .or_else(|| text(&input["workspace"]["current_dir"]))
        .unwrap_or(".");
    let mut bar = bar(
        &input["model"],
        Engine::ClaudeCode,
        text(&input["effort"]["level"]),
        cwd,
    );
    bar.account = clean(account.unwrap_or_default());
    let context = &input["context_window"];
    let size = context["context_window_size"]
        .as_f64()
        .filter(|&n| n > 0.)
        .unwrap_or(200_000.);
    let used = usage(context);
    bar.context = if used > 0. {
        100. * used / size
    } else {
        context["used_percentage"].as_f64().unwrap_or_default()
    } as u64;
    let rates = &input["rate_limits"];
    let given = |key: &str, weekly| {
        let rate = &rates[key];
        Some(window(
            rate["used_percentage"].as_f64()?,
            rate["resets_at"].as_u64(),
            now,
            weekly,
        ))
    };
    bar.five = given("five_hour", false);
    bar.week = given("seven_day", true);
    if bar.five.is_none() && bar.week.is_none() {
        for (key, used, age, at) in books {
            let Some(used) = used else { continue };
            match key.as_str() {
                "five_hour" => bar.five = Some(window(*used, *at, now, false)),
                "seven_day" => bar.week = Some(window(*used, *at, now, true)),
                _ => continue,
            }
            if let Some(seconds) = age.filter(|&s| s > super::FRESH_SECS) {
                bar.age = format!(" ({}m ago)", seconds / 60);
            }
        }
    }
    ansi(bar.line(width(input, 4), compact))
}
