//! Session snapshots are for display only (docs/adr/0007). Only Claude
//! Code consults the books and may start a detached read.
mod agy;
mod codex;
mod install;
mod render;
use crate::Answer;
use crate::account::Engine;
use crate::books;
use crate::store::Store;
use serde_json::Value;
use stablehand_core::request::StatuslineCmd;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

/// The variable `stablehand run` names its child's account in, and the
/// status line reads where no `--account` is given: a name, never a value.
pub const ACCOUNT_VAR: &str = "STABLEHAND_ACCOUNT";

/// A reading older than this many seconds is shown with its age, and,
/// where Claude Code gives none, read again.
const FRESH_SECS: u64 = 10 * 60;

pub fn handle(cmd: Option<StatuslineCmd>, account: Option<String>, then: Option<String>) -> Answer {
    use StatuslineCmd::*;
    let line = match cmd {
        None => return Answer::Exit(run(account, then.as_deref())),
        Some(Install { compact, check }) => {
            return install::install(compact, check)
                .map(|v| format!("{v}\n"))
                .map_err(crate::Refused::from)
                .into();
        }
        Some(Codex { compact }) => return Answer::Exit(codex::serve(compact)),
        Some(Agy { compact }) => snapshot("Antigravity", |v, now| agy::render(v, now, compact)),
        Some(ClaudeCode { compact }) => snapshot("Claude", |v, now| {
            let account = session(account);
            let windows = account
                .as_deref()
                .and_then(|a| shown(a).ok())
                .unwrap_or_default();
            render::claude(v, now, compact, account.as_deref(), &windows)
        }),
    };
    let _ = std::io::stdout().lock().write_all(line.as_bytes());
    Answer::Exit(ExitCode::SUCCESS)
}

fn snapshot(fallback: &str, render: impl FnOnce(&Value, u64) -> String) -> String {
    match serde_json::from_reader(std::io::stdin().lock()) {
        Ok(input @ Value::Object(_)) => render(&input, crate::now().unwrap_or_default()),
        _ => fallback.to_owned(),
    }
}

fn session(account: Option<String>) -> Option<String> {
    account
        .or_else(|| std::env::var(ACCOUNT_VAR).ok())
        .filter(|a| !a.is_empty())
        .or_else(session_s)
}

/// Prints the line of `account` (else [`ACCOUNT_VAR`]'s, else the
/// [`session_s`]): `then`'s, run by `sh -c` on the same stdin with the
/// account in [`ACCOUNT_VAR`], where given, exiting as it does. With no
/// account, no read starts and stablehand's line is empty. A fault in the
/// books never takes the line away: the line says it, or with `then`
/// stderr does.
fn run(account: Option<String>, then: Option<&str>) -> ExitCode {
    let account = session(account);
    // What could not be read is as good as not given: `then` gets none.
    let mut stdin = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut stdin);
    let Some(then) = then else {
        let line = match &account {
            None => String::new(),
            Some(account) => {
                match shown(account).and_then(|s| Ok(line(account, &s, crate::now()?))) {
                    Ok(line) => line,
                    Err(fault) => format!("stablehand: {fault}"),
                }
            }
        };
        println!("{}", line.replace('\n', " "));
        return ExitCode::SUCCESS;
    };
    // The person's line starts first, so that reading the books adds
    // nothing to its time. Its exit is the answer's; 127, as sh's for a command not
    // found, where /bin/sh could not be run.
    let mut sh = Command::new("/bin/sh");
    match &account {
        Some(account) => sh.env(ACCOUNT_VAR, account),
        None => sh.env_remove(ACCOUNT_VAR),
    };
    let status = (sh.args(["-c", then]).stdin(Stdio::piped()).spawn()).and_then(|mut child| {
        let mut pipe = child.stdin.take();
        // A line that reads none of its stdin closes the pipe: no fault.
        let feed = std::thread::spawn(move || pipe.as_mut().map(|p| p.write_all(&stdin)));
        if let Some(Err(fault)) = account.map(|a| shown(&a)) {
            eprintln!("stablehand: {fault}");
        }
        let _ = feed.join();
        child.wait()
    });
    ExitCode::from(status.ok().and_then(|s| s.code()).unwrap_or(127) as u8)
}

/// The account of the session the bar is Claude Code's, from its
/// environment alone (no token command is run on a refresh): none on
/// another endpoint (`ANTHROPIC_BASE_URL`) or a token (it tells no account
/// by itself); otherwise the claude-code account bound to this machine whose
/// home is the session's config dir, where it is not off.
fn session_s() -> Option<String> {
    let set = |var: &str| std::env::var_os(var).filter(|v| !v.is_empty());
    let login = Engine::ClaudeCode.login();
    if set("ANTHROPIC_BASE_URL").is_some() || set(login.token_var?).is_some() {
        return None;
    }
    let dir = match set(login.home_var) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(set("HOME")?).join(login.default_home),
    };
    let here = crate::login::this_machine().ok()?;
    let kept = Store::open().ok()?.list().ok()?.into_iter().find(|a| {
        a.engine == Engine::ClaudeCode
            && a.machine.as_ref() == Some(&here)
            && (a.home.as_ref()).is_some_and(|h| crate::scan::same(Path::new(h), &dir))
            && crate::scan::matches_profile(a, &dir)
    })?;
    kept.off.is_none().then_some(kept.name)
}

/// One window as the bar shows it: its name, its use (none once it has
/// reset since it was read), its reading's age in seconds, and when it
/// resets, where it says.
type Shown = (String, Option<f64>, Option<u64>, Option<u64>);

/// What the bar shows of `name`: the books' latest windows, as `stablehand
/// status` has them, a read of the account started where they are past
/// [`FRESH_SECS`].
fn shown(name: &str) -> Result<Vec<Shown>, String> {
    let store = Store::open()?;
    let a = crate::kept(&store, name).map_err(|r| r.text)?;
    if a.engine != Engine::ClaudeCode {
        return Err(format!(
            "`{name}` is a {} account: the status line shows claude-code's; name a claude-code account with --account",
            a.engine.name()
        ));
    }
    let now = crate::now()?;
    let status = books::status(&crate::usage::book_of(&store, &a)?, now);
    if !status.refused
        && !crate::native::only(&a)
        && books::read_after(&status, FRESH_SECS, now).is_none()
    {
        // Not started is as good as not due: the next refresh tries again.
        start_read(&store, name);
    }
    let booked = (status.windows.into_iter()).map(|w| {
        (
            w.name,
            w.used_percent,
            Some(now.saturating_sub(w.at)),
            w.resets_at,
        )
    });
    Ok(booked.collect())
}

/// Starts `stablehand read --now <name>` detached, in a process group of
/// its own, with no stdin, stdout or stderr, unless a read it started
/// still runs: the read holds [`Store::reading_lock`] locked (it inherits
/// the lock, and the kernel lets it go when the read ends, however it
/// ends). Answers none where none started.
fn start_read(store: &Store, name: &str) -> Option<()> {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::process::CommandExt;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(store.reading_lock(name))
        .ok()?;
    let fd = lock.as_raw_fd();
    // SAFETY: flock on a descriptor this process holds open.
    if unsafe { libc::flock(fd, libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return None;
    }
    let mut read = Command::new(std::env::current_exe().ok()?);
    read.args(["read", "--now", name])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    // SAFETY: between fork and exec it only calls fcntl, async-signal-safe,
    // so that the read keeps the locked descriptor open.
    unsafe {
        read.pre_exec(move || {
            libc::fcntl(fd, libc::F_SETFD, 0);
            Ok(())
        });
    }
    read.spawn().ok().map(drop)
}

/// The bar's line: the account, and each window's use, rounded, with how
/// long until it resets where it says, and its age where it is past
/// [`FRESH_SECS`], at `now`.
fn line(account: &str, windows: &[Shown], now: u64) -> String {
    let mut parts = vec![account.to_string()];
    for (name, used, age_secs, resets_at) in windows {
        let name = match name.as_str() {
            "five_hour" => "5h",
            "seven_day" => "7d",
            other => other,
        };
        let used = used.map_or("reset".to_string(), |u| format!("{:.0}%", u.round()));
        let age = age_secs
            .filter(|&a| a > FRESH_SECS)
            .map_or(String::new(), |a| format!(" ({} ago)", age(a)));
        let left = crate::time::until(*resets_at, now).map_or(String::new(), |l| {
            format!(" resets in {}", crate::time::span(l))
        });
        parts.push(format!("{name} {used}{left}{age}"));
    }
    parts.join(" · ")
}

/// `secs` in its largest whole unit: `25m`, `3h`, `2d`.
fn age(secs: u64) -> String {
    match secs {
        s if s < 3_600 => format!("{}m", s / 60),
        s if s < 2 * 86_400 => format!("{}h", s / 3_600),
        s => format!("{}d", s / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(name: &str, used: Option<f64>, age: Option<u64>) -> Shown {
        (name.into(), used, age, None)
    }

    #[test]
    fn a_window_shows_how_long_until_it_resets_where_it_says() {
        const NOW: u64 = 1_800_000_000;
        let windows = [
            (
                "five_hour".into(),
                Some(24.0),
                None,
                Some(NOW + 4 * 3_600 + 12 * 60),
            ),
            (
                "seven_day".into(),
                Some(70.0),
                Some(25 * 60),
                Some(NOW + 6 * 86_400 + 6 * 3_600),
            ),
            ("past".into(), Some(1.0), None, Some(NOW)),
        ];
        assert_eq!(
            line("a", &windows, NOW),
            "a · 5h 24% resets in 4h 12m · 7d 70% resets in 6d 6h (25m ago) · past 1%"
        );
    }

    #[test]
    fn the_line_names_windows_short_rounds_use_shows_age_past_ten_minutes_and_a_reset_one_no_use() {
        assert_eq!(line("a", &[], 0), "a");
        let windows = [
            w("five_hour", None, Some(3 * 3_600 + 59)),
            w("seven_day", Some(70.0), Some(25 * 60)),
            w("seven_day_opus", Some(1.0), Some(3 * 86_400)),
            w("fresh", Some(2.0), Some(600)),
            w("just_past", Some(3.0), Some(601)),
            w("rounded", Some(23.5), None),
            w("rounded_down", Some(41.2), None),
        ];
        assert_eq!(
            line("a", &windows, 0),
            "a · 5h reset (3h ago) · 7d 70% (25m ago) · seven_day_opus 1% (3d ago) · fresh 2% · just_past 3% (10m ago) · rounded 24% · rounded_down 41%"
        );
        assert_eq!(age(3_599), "59m");
        assert_eq!(age(3_600), "1h");
        assert_eq!(age(2 * 86_400 - 1), "47h");
        assert_eq!(age(2 * 86_400), "2d");
    }
}
