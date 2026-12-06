//! `statusline`, run through the binary as Claude Code runs it, on stdin
//! samples of what Claude Code gives its status line command
//! (tests/statusline/*.json), its books those of a reading booked as
//! `stablehand read` books one (their `resets_at` set in 2100, so that the
//! windows have not reset when the test reads them).
mod support;
use serde_json::{Value, json};
use support::{Register, book_reading, now, rows, unclocked};

const RATE_LIMITS: &str = include_str!("statusline/rate-limits.json");
const NO_RATE_LIMITS: &str = include_str!("statusline/no-rate-limits.json");

fn status(r: &Register, name: &str) -> Value {
    r.ok(&["status", name])["accounts"][0].clone()
}

/// Books a reading of `name` now: its five_hour 23.5% used, its seven_day
/// 41.2%, what `stablehand read` would have answered.
fn read_now(r: &Register, name: &str) {
    let windows = [
        ("five_hour", 23.5, 4102444800),
        ("seven_day", 41.2, 4102963200),
    ];
    book_reading(&r.dir, name, now(), &windows);
}

#[test]
fn the_status_line_books_nothing_and_prints_the_books_in_one_line() {
    let r = Register::new("statusline-books");
    r.ok(&["account", "add", "claude-felix", "--engine", "claude-code"]);
    read_now(&r, "claude-felix");
    let args = ["statusline", "--account", "claude-felix"];

    // rate_limits on stdin, lower than the books (an idle session's last
    // answer, hours old): the line is the books', and they gain no entry.
    let stale = RATE_LIMITS
        .replace("\"used_percentage\":23.5", "\"used_percentage\":5")
        .replace("\"used_percentage\":41.2", "\"used_percentage\":30");
    assert_ne!(stale, RATE_LIMITS);
    for stdin in [&stale[..], RATE_LIMITS, NO_RATE_LIMITS] {
        let (code, line) = r.raw(&args, &[], stdin);
        assert!(
            line.starts_with("claude-felix · 5h 24% resets in "),
            "{line}"
        );
        assert_eq!(
            (code, unclocked(&line).as_str()),
            (0, "claude-felix · 5h 24% · 7d 41%\n")
        );
    }
    assert_eq!(rows(&r.dir, "claude-felix"), 1);
    let used: Vec<_> = (status(&r, "claude-felix")["windows"].as_array().unwrap())
        .iter()
        .map(|w| w["used_percent"].clone())
        .collect();
    assert_eq!(used, [json!(23.5), json!(41.2)]);

    // An account with no books yet: its name alone, and rate_limits on
    // stdin book nothing for it either.
    r.ok(&["account", "add", "claude-new", "--engine", "claude-code"]);
    let (code, line) = r.raw(&["statusline", "--account", "claude-new"], &[], RATE_LIMITS);
    assert_eq!((code, line.as_str()), (0, "claude-new\n"));
    assert_eq!(status(&r, "claude-new")["windows"], json!([]));
}

#[test]
fn then_hands_the_same_stdin_to_the_person_s_own_line() {
    let r = Register::new("statusline-then");
    r.ok(&["account", "add", "claude-felix", "--engine", "claude-code"]);
    let stdin = RATE_LIMITS;
    let (code, line) = r.raw(
        &["statusline", "--account", "claude-felix", "--then", "cat"],
        &[],
        stdin,
    );
    // Byte for byte: no newline added, the UTF-8 as it came.
    assert_eq!((code, line.as_str()), (0, stdin));
    assert_eq!(status(&r, "claude-felix")["windows"], json!([]));

    // Its exit is the person's line's.
    let (code, line) = r.raw(
        &[
            "statusline",
            "--account",
            "claude-felix",
            "--then",
            "echo mine; exit 3",
        ],
        &[],
        stdin,
    );
    assert_eq!((code, line.as_str()), (3, "mine\n"));
}

#[test]
fn an_account_it_cannot_book_still_gets_a_line() {
    let r = Register::new("statusline-faults");
    r.ok(&["account", "add", "chatgpt", "--engine", "codex"]);
    let stdin = RATE_LIMITS;

    let (code, line) = r.raw(&["statusline", "--account", "nobody"], &[], stdin);
    assert_eq!(code, 0);
    assert!(
        line.starts_with("stablehand: no account `nobody`"),
        "{line}"
    );
    assert_eq!(line.lines().count(), 1, "{line}");

    let (code, line) = r.raw(&["statusline", "--account", "chatgpt"], &[], stdin);
    assert_eq!(code, 0);
    assert!(line.contains("codex"), "{line}");
    assert_eq!(status(&r, "chatgpt")["windows"], json!([]));

    // With --then the person's line is printed whatever the fault.
    let (code, line) = r.raw(
        &["statusline", "--account", "nobody", "--then", "echo mine"],
        &[],
        stdin,
    );
    assert_eq!((code, line.as_str()), (0, "mine\n"));
}

#[test]
fn the_account_is_stablehand_run_s_where_no_account_is_named() {
    let r = Register::new("statusline-env");
    r.ok(&["account", "add", "claude-felix", "--engine", "claude-code"]);
    read_now(&r, "claude-felix");
    let env = [("STABLEHAND_ACCOUNT", "claude-felix")];
    let (code, line) = r.raw(&["statusline"], &env, RATE_LIMITS);
    assert_eq!(
        (code, unclocked(&line).as_str()),
        (0, "claude-felix · 5h 24% · 7d 41%\n")
    );
    let (code, line) = r.raw(&["statusline"], &env, "{}");
    assert_eq!(
        (code, unclocked(&line).as_str()),
        (0, "claude-felix · 5h 24% · 7d 41%\n")
    );
    // --account outranks it.
    r.ok(&["account", "add", "claude-other", "--engine", "claude-code"]);
    let (code, line) = r.raw(&["statusline", "--account", "claude-other"], &env, "{}");
    assert_eq!((code, line.as_str()), (0, "claude-other\n"));
}

#[test]
fn with_no_account_the_line_is_empty_of_stablehand_and_books_nothing() {
    let r = Register::new("statusline-none");
    r.ok(&["account", "add", "claude-felix", "--engine", "claude-code"]);
    for env in [&[][..], &[("STABLEHAND_ACCOUNT", "")][..]] {
        let (code, line) = r.raw(&["statusline"], env, RATE_LIMITS);
        assert_eq!((code, line.as_str()), (0, "\n"));
        let (code, line) = r.raw(&["statusline", "--then", "cat"], env, RATE_LIMITS);
        assert_eq!((code, line.as_str()), (0, RATE_LIMITS));
    }
    assert_eq!(status(&r, "claude-felix")["windows"], json!([]));
    assert_eq!(r.stderr(), "");
}

/// A register whose bound claude-code account `claude-code-2` is kept at
/// `~/.claude` of the test's HOME, and `claude-work` at a home of its own;
/// answers the HOME.
fn kept_at_homes(r: &Register) -> String {
    let home = r.path("home");
    for (name, dir) in [
        ("claude-code-2", format!("{home}/.claude")),
        ("claude-work", r.path("work")),
    ] {
        std::fs::create_dir_all(&dir).unwrap();
        let add = ["account", "add", name, "--engine", "claude-code"];
        r.ok(&[&add[..], &["--machine", "mini", "--home", &dir]].concat());
    }
    home
}

fn booked(r: &Register, name: &str) -> bool {
    !status(r, name)["windows"].as_array().unwrap().is_empty()
}

#[test]
fn with_no_account_named_it_is_the_one_kept_at_the_session_s_config_dir() {
    let r = Register::new("statusline-found");
    let home = kept_at_homes(&r);
    read_now(&r, "claude-code-2");
    let (code, line) = r.raw(&["statusline"], &[("HOME", &home)], RATE_LIMITS);
    assert_eq!(
        (code, unclocked(&line).as_str()),
        (0, "claude-code-2 · 5h 24% · 7d 41%\n")
    );
    assert!(!booked(&r, "claude-work"));

    let r = Register::new("statusline-found-dir");
    let home = kept_at_homes(&r);
    read_now(&r, "claude-work");
    let work = r.path("work");
    let link = r.path("link");
    std::os::unix::fs::symlink(&work, &link).unwrap();
    for dir in [&work, &link, &format!("{work}/")] {
        let env = [("HOME", home.as_str()), ("CLAUDE_CONFIG_DIR", dir)];
        let (code, line) = r.raw(&["statusline"], &env, RATE_LIMITS);
        assert_eq!(
            (code, unclocked(&line).as_str()),
            (0, "claude-work · 5h 24% · 7d 41%\n"),
            "{dir}"
        );
    }
    assert!(!booked(&r, "claude-code-2"));
}

#[test]
fn a_token_another_endpoint_or_a_dir_no_account_is_kept_at_finds_none() {
    let r = Register::new("statusline-not-found");
    let home = kept_at_homes(&r);
    let elsewhere = r.path("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    for env in [
        ("CLAUDE_CODE_OAUTH_TOKEN", "stand-in-token"),
        ("ANTHROPIC_BASE_URL", "http://127.0.0.1:1"),
        ("CLAUDE_CONFIG_DIR", elsewhere.as_str()),
        ("CLAUDE_CONFIG_DIR", "/no/such/dir"),
    ] {
        let env = [("HOME", home.as_str()), env];
        let (code, line) = r.raw(&["statusline"], &env, RATE_LIMITS);
        assert_eq!((code, line.as_str()), (0, "\n"), "{env:?}");
    }
    // An account switched off is no session's.
    r.ok(&["off", "claude-code-2", "--reason", "test"]);
    let (code, line) = r.raw(&["statusline"], &[("HOME", &home)], RATE_LIMITS);
    assert_eq!((code, line.as_str()), (0, "\n"));
    assert!(!booked(&r, "claude-code-2"));
    assert!(!booked(&r, "claude-work"));
    assert_eq!(r.stderr(), "");
}

#[test]
fn then_is_told_the_account_found_or_named_and_none_without() {
    let r = Register::new("statusline-then-env");
    let home = kept_at_homes(&r);
    let then = [
        "statusline",
        "--then",
        "echo \"${STABLEHAND_ACCOUNT-none}\"",
    ];
    let told = |args: &[&str], env: &[(&str, &str)]| {
        let env = [&[("HOME", home.as_str())][..], env].concat();
        r.raw(args, &env, RATE_LIMITS).1
    };
    assert_eq!(told(&then, &[]), "claude-code-2\n");
    let named = [&then[..], &["--account", "claude-work"]].concat();
    assert_eq!(told(&named, &[]), "claude-work\n");
    // $STABLEHAND_ACCOUNT, as `stablehand run` sets it, outranks what is found.
    assert_eq!(
        told(&then, &[("STABLEHAND_ACCOUNT", "claude-work")]),
        "claude-work\n"
    );
    let token = ("CLAUDE_CODE_OAUTH_TOKEN", "stand-in-token");
    assert_eq!(told(&then, &[token]), "none\n");
    assert_eq!(told(&then, &[token, ("STABLEHAND_ACCOUNT", "")]), "none\n");
    // Named, it wins over a token too.
    assert_eq!(told(&named, &[token]), "claude-work\n");
}
