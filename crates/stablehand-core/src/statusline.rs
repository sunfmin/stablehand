//! A single row for all three engines. Lay it out in terminal cells before
//! adding ANSI escapes or turning the same spans into Codex text nodes.
use crate::engine::Engine;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Plain,
    Dim,
    Rgb(u8, u8, u8),
}

use Color::{Dim, Plain, Rgb};

const BLUE: Color = Rgb(0, 153, 255);
const CYAN: Color = Rgb(86, 182, 194);
const GREEN: Color = Rgb(0, 175, 80);
const RED: Color = Rgb(255, 85, 85);

pub enum Usage {
    Percent(u64),
    Remaining(String),
}

pub struct Window {
    pub usage: Usage,
    /// Show local time instead of a countdown on a wide screen, if given.
    pub clock: Option<String>,
    pub left: Option<u64>,
}

#[derive(Default)]
pub struct Bar {
    pub context: u64,
    pub detail: String,
    pub branch: String,
    pub dirty: bool,
    pub account: String,
    pub age: String,
    pub model: String,
    pub effort: String,
    pub week: Option<Window>,
    pub five: Option<Window>,
}

#[derive(Default)]
pub struct Line(pub Vec<(Color, String)>);

impl Line {
    fn push(&mut self, color: Color, text: &str) {
        if !text.is_empty() {
            self.0.push((color, text.to_owned()));
        }
    }

    fn width(&self) -> usize {
        self.0.iter().map(|(_, s)| s.width()).sum()
    }

    fn sep(&mut self, wide: bool) {
        if !self.0.is_empty() {
            self.push(Plain, " ");
            if wide {
                self.push(Dim, "│");
                self.push(Plain, " ");
            }
        }
    }

    fn percent(&mut self, pct: u64, unit: &str) {
        let color = match pct {
            0..50 => GREEN,
            50..70 => Rgb(255, 176, 85),
            70..90 => Rgb(230, 200, 0),
            _ => RED,
        };
        self.push(color, &format!("{pct}{unit}"));
    }

    fn quota(&mut self, label: &str, window: &Option<Window>, wide: bool, unit: &str) {
        let Some(w) = window else { return };
        self.sep(wide);
        self.push(Dim, label);
        if wide {
            self.push(Plain, " ");
        }
        match &w.usage {
            Usage::Percent(p) => self.percent(*p, unit),
            Usage::Remaining(n) => self.push(Plain, &format!("{n} left")),
        }
        if wide && let Some(clock) = &w.clock {
            self.push(Dim, &format!("→{clock}"));
        } else if let Some(s) = w.left {
            let span = crate::time::span(s);
            let left = if wide {
                span.replace(' ', "")
            } else {
                span.split_once(' ')
                    .map_or(span.as_str(), |x| x.0)
                    .to_owned()
            };
            self.push(Dim, &format!("→{left}"));
        }
    }
}

impl Bar {
    fn draw(&self, wide: bool, branch: &str, account: &str, unit: &str) -> Line {
        let mut row = Line::default();
        if wide {
            row.quota("7d", &self.week, true, unit);
        }
        row.sep(wide);
        row.push(Plain, if wide { "◐ " } else { "◐" });
        row.percent(self.context, "%");
        if wide && !self.detail.is_empty() {
            row.push(Dim, &format!(" {}", self.detail));
        }
        if !branch.is_empty() {
            row.sep(wide);
            row.push(GREEN, branch);
            if self.dirty {
                row.push(RED, "*");
            }
        }
        if !wide {
            row.quota("7d", &self.week, false, unit);
        }
        row.quota("5h", &self.five, wide, unit);
        if !self.age.is_empty() {
            row.push(Dim, if wide { &self.age } else { "~" });
        }
        if !account.is_empty() {
            row.sep(wide);
            row.push(CYAN, account);
        }
        row.sep(wide);
        row.push(BLUE, &self.model);
        if !self.effort.is_empty() {
            row.push(Plain, " ");
            row.push(CYAN, &self.effort);
        }
        row
    }

    /// The resets and model take precedence over the branch and account.
    /// In the tightest layout the two quotas share the context's % unit.
    pub fn line(&self, width: usize, compact: bool) -> Line {
        if !compact {
            let wide = self.draw(true, &self.branch, &self.account, "%");
            if wide.width() <= width {
                return wide;
            }
        }
        let width = if compact { width.min(38) } else { width };
        let row = self.draw(false, &self.branch, &self.account, "%");
        if row.width() <= width {
            return row;
        }
        let mut row = self.draw(false, "", "", "%");
        if row.width() <= width {
            let room = width
                .saturating_sub(row.width())
                .saturating_sub(if self.dirty { 2 } else { 1 });
            let branch = shorten(&self.branch, room);
            if !branch.is_empty() {
                return self.draw(false, &branch, "", "%");
            }
            return row;
        }
        let tight = self.draw(false, "", "", "");
        if tight.width() <= width {
            return tight;
        }
        // In panes too small for all three percentages, keep each
        // remaining window together with its label and time to reset.
        while row.width() > width {
            let Some(space) = row.0.iter().position(|(_, s)| s == " ") else {
                return Line::default();
            };
            row.0.drain(..=space);
        }
        row
    }
}

fn shorten(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    if width < 2 {
        return String::new();
    }
    let mut prefix = String::new();
    let mut room = width;
    for c in text.chars() {
        let cells = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        if cells >= room {
            break;
        }
        room = room.saturating_sub(cells);
        prefix.push(c);
    }
    prefix.push('…');
    prefix
}

/// Keep the version and variant ("6.3 Astra") together, even when a short
/// display name leaves one of them in the ID. agy initially supplies the
/// effort in parentheses and later also sends it as a field.
pub fn model(
    engine: Engine,
    display: Option<&str>,
    id: Option<&str>,
    effort: Option<&str>,
) -> (String, String) {
    let parts = |s: &str| {
        let mut words = Vec::new();
        for w in s.split([' ', '-', '(', ')']) {
            if !w.is_empty() {
                words.push(w.to_owned());
            }
        }
        let level = words.last().map(|s| s.to_ascii_lowercase()).filter(|s| {
            matches!(
                s.as_str(),
                "minimal" | "low" | "medium" | "high" | "xhigh" | "max" | "none"
            )
        });
        if level.is_some() {
            words.pop();
        }
        if let Some(first) = words.first()
            && ["gpt", "gemini", "claude"]
                .iter()
                .any(|p| first.eq_ignore_ascii_case(p))
        {
            words.remove(0);
        }
        (words, level)
    };
    let (mut name, suffix) = parts(display.unwrap_or_default());
    let (mut ids, from_id) = parts(id.unwrap_or_default());
    let level = effort
        .map(str::to_ascii_lowercase)
        .or(suffix)
        .or(from_id)
        .unwrap_or_default();
    let number = |s: &String| s.starts_with(|c: char| c.is_ascii_digit());
    if engine == Engine::ClaudeCode
        && let [_, major, minor, ..] = &ids[..]
        && number(major)
        && number(minor)
        && minor.len() <= 2
    {
        ids[1] = format!("{major}.{minor}");
        ids.remove(2);
    }
    if name.is_empty()
        || (engine == Engine::Codex && ids.len() > name.len() && ids.iter().any(number))
    {
        name = ids;
        for word in &mut name {
            if let Some(first) = word.get_mut(..1) {
                first.make_ascii_uppercase();
            }
        }
    } else if !name.iter().any(number)
        && let Some(version) = ids.iter().find(|s| number(s) && s.len() <= 5)
    {
        if engine == Engine::ClaudeCode {
            name.push(version.clone());
        } else {
            name.insert(0, version.clone());
        }
    }
    if name.is_empty() {
        name.push(
            match engine {
                Engine::Codex => "Codex",
                Engine::Agy => "Antigravity",
                _ => "Claude",
            }
            .into(),
        );
    }
    (name.join(" "), level)
}
