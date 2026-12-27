//! Install in disposable homes and run the renderers over their stdin
//! protocols. The original Claude Code command also has saved examples
//! (tests/statusline/*.json) and readings with their reset times in 2100.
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
    // With no --account, the account is the one `stablehand run` names.
    let env = [("STABLEHAND_ACCOUNT", "claude-felix")];
    for stdin in [RATE_LIMITS, "{}"] {
        let (code, line) = r.raw(&["statusline"], &env, stdin);
        assert_eq!(
            (code, unclocked(&line).as_str()),
            (0, "claude-felix · 5h 24% · 7d 41%\n"),
            "$STABLEHAND_ACCOUNT's, on {stdin}"
        );
    }
    assert_eq!(rows(&r.dir, "claude-felix"), 1);
    let used: Vec<_> = (status(&r, "claude-felix")["windows"].as_array().unwrap())
        .iter()
        .map(|w| w["used_percent"].clone())
        .collect();
    assert_eq!(used, [json!(23.5), json!(41.2)]);

    // An account with no books yet: its name alone, and rate_limits on
    // stdin book nothing for it either. --account outranks
    // $STABLEHAND_ACCOUNT.
    r.ok(&["account", "add", "claude-new", "--engine", "claude-code"]);
    let named = ["statusline", "--account", "claude-new"];
    let (code, line) = r.raw(&named, &env, RATE_LIMITS);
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

/// The text a terminal shows, without SGR color codes.
fn plain(ansi: &str) -> String {
    let mut spans = ansi.split("\x1b[");
    let mut s = spans.next().unwrap().to_string();
    for span in spans {
        let (code, text) = span.split_once('m').unwrap();
        assert!(code.chars().all(|c| c.is_ascii_digit() || c == ';'));
        s.push_str(text);
    }
    s
}

#[test]
fn installing_merges_all_three_profiles_and_a_second_install_writes_nothing() {
    use std::fs;
    use std::os::unix::fs::{MetadataExt, symlink};
    use std::path::Path;
    use toml_edit::DocumentMut;
    let r = Register::new("install status lines");
    let home = r.path("home");
    let cli = r.path("custom claude");
    let codex = r.path("custom codex");
    let path = r.session_path();
    // A local build must not hand the engine a different stablehand from PATH.
    symlink("/bin/sh", r.path("bin/stablehand")).unwrap();
    let env = [
        ("HOME", home.as_str()),
        ("CODEX_HOME", &codex),
        ("CLAUDE_CONFIG_DIR", &cli),
        ("PATH", &path),
    ];
    let claude = Path::new(&cli).join("settings.json");
    let agy = Path::new(&home).join(".gemini/antigravity-cli/settings.json");
    let toml = Path::new(&codex).join("config.toml");
    let apply = ["statusline", "install", "--compact"];
    let check = ["statusline", "install", "--compact", "--check"];
    assert_eq!(r.run_with(&check, &env, "").code, 1);
    assert!(![&toml, &claude, &agy].iter().any(|p| p.exists()));

    fs::create_dir_all(&cli).unwrap();
    fs::create_dir_all(&codex).unwrap();
    let linked = r.path("local.toml");
    fs::write(&linked, "# local\n[tui]\nshow_tooltips = false\nstatus_line = [\n'model',\n]\n[mcp_servers.other]\ncommand = 'local'\n").unwrap();
    symlink(&linked, &toml).unwrap();
    fs::write(
        &claude,
        r#"{"hooks":{"Stop":[]},"statusLine":{"padding":1,"command":"old"}}"#,
    )
    .unwrap();

    let all = json!(["codex", "claude-code", "agy"]);
    let out = r.run_with(&apply, &env, "");
    assert_eq!(out.json, json!({"installed":all,"skipped":[],"current":[]}));
    assert_eq!(out.code, 0);
    assert!(toml.is_symlink());
    assert!(!Path::new(&home).join(".claude").exists());
    assert!(!Path::new(&home).join(".codex").exists());
    let raw = fs::read_to_string(&toml).unwrap();
    assert!(raw.starts_with("# local\n"), "{raw}");
    let c = raw.parse::<DocumentMut>().unwrap();
    assert_eq!(
        c["features"]["tui_extensions_statusline"].as_bool(),
        Some(true)
    );
    let tui = &c["tui"];
    assert_eq!(tui["show_tooltips"].as_bool(), Some(false));
    assert_eq!(tui["status_line_use_colors"].as_bool(), Some(true));
    let list = tui["status_line"].as_array().unwrap();
    assert_eq!(
        list.iter().map(|v| v.as_str().unwrap()).collect::<Vec<_>>(),
        [
            "weekly-limit",
            "context-used",
            "git-branch",
            "five-hour-limit",
            "model"
        ]
    );
    let provider = &tui["status_line_provider"];
    assert_eq!(provider["tool"].as_str(), Some("statusline"));
    let server = provider["server"].as_str().unwrap();
    assert_eq!(server, "stablehand-statusline");
    let servers = &c["mcp_servers"];
    assert_eq!(servers["other"]["command"].as_str(), Some("local"));
    assert_eq!(
        servers[server]["args"].to_string().trim(),
        r#"["statusline", "codex", "--compact"]"#
    );
    let exe = servers[server]["command"].as_str().unwrap();
    assert_eq!(
        fs::canonicalize(exe).unwrap(),
        fs::canonicalize(env!("CARGO_BIN_EXE_stablehand")).unwrap()
    );

    let read = |p: &Path| serde_json::from_slice::<Value>(&fs::read(p).unwrap()).unwrap();
    let settings = read(&claude);
    assert_eq!(settings["hooks"]["Stop"], json!([]));
    assert_eq!(settings["statusLine"]["padding"], 1);
    let a = read(&agy);
    assert_eq!(a["statusLine"]["enabled"], true);
    assert_eq!(a["statusLine"]["stack_with_default"], false);
    for (profile, engine) in [(&settings, "claude-code"), (&a, "agy")] {
        let line = &profile["statusLine"];
        assert_eq!(line["type"], "command");
        assert!(
            line["command"]
                .as_str()
                .unwrap()
                .ends_with(&format!(" statusline {engine} --compact"))
        );
    }
    // agy drops the defaults when it saves, and both apps can have their
    // own preferences within the statusLine object.
    assert_eq!(r.run_with(&check, &env, "").code, 0);
    for (key, value) in [("enabled", false), ("stack_with_default", true)] {
        let mut stale = a.clone();
        stale["statusLine"][key] = json!(value);
        fs::write(&agy, stale.to_string()).unwrap();
        assert_eq!(r.run_with(&check, &env, "").code, 1);
        assert_eq!(
            r.run_with(&apply, &env, "").json["installed"],
            json!(["agy"])
        );
        assert_eq!(read(&agy), a);
    }
    let minimal =
        json!({"model":"mine","statusLine":{"command":a["statusLine"]["command"],"padding":2}});
    fs::write(&agy, minimal.to_string()).unwrap();
    let inodes = || [&toml, &claude, &agy].map(|p| fs::metadata(p).unwrap().ino());
    let before = inodes();
    for args in [&check[..], &apply[..]] {
        let out = r.run_with(args, &env, "");
        assert_eq!(out.code, 0, "{}", out.json);
        assert_eq!(out.json["current"], all);
        assert_eq!(inodes(), before);
    }
    assert_eq!(read(&agy), minimal);
    let full = r.run_with(&["statusline", "install"], &env, "");
    assert_eq!(full.json["installed"], all);
    let a = read(&agy);
    assert_eq!(a["model"], "mine");
    assert_eq!(a["statusLine"]["padding"], 2);
    assert!(
        !a["statusLine"]["command"]
            .as_str()
            .unwrap()
            .contains("--compact")
    );
    assert!(r.argv().is_empty(), "install started an engine");
    assert!(!r.dir.exists(), "install opened the register");
}

#[test]
fn the_installer_skips_absent_engines_and_checks_every_file_before_writing() {
    use std::fs;
    let r = Register::new("install-absent");
    let home = r.path("home");
    let codex = r.path("home/.codex/config.toml");
    let claude = r.path("home/.claude/settings.json");
    let agy = r.path("home/.gemini/antigravity-cli/settings.json");
    let path = r.path("candidates");
    fs::create_dir_all(r.path("candidates/claude")).unwrap();
    fs::write(r.path("candidates/codex"), "non-executable").unwrap();
    let env = [("HOME", home.as_str()), ("CODEX_HOME", ""), ("PATH", &path)];
    let args = ["statusline", "install"];
    let out = r.run_with(&args, &env, "");
    assert_eq!(out.json["skipped"], json!(["codex", "claude-code", "agy"]));
    assert!(!std::path::Path::new(&home).exists());
    fs::create_dir_all(r.path("home/.codex")).unwrap();
    fs::create_dir_all(r.path("home/.gemini/antigravity-cli")).unwrap();
    let old = "features = { other = true }\n";
    fs::write(&codex, old).unwrap();
    for bad in ["", "[]", "{} {}", "{private-value"] {
        fs::write(&agy, bad).unwrap();
        let out = r.run_with(&args, &env, "");
        assert_eq!(out.code, 1);
        assert!(out.json["error"].as_str().unwrap().contains(&agy));
        assert!(!out.json.to_string().contains("private-value"));
        assert_eq!(fs::read_to_string(&agy).unwrap(), bad);
        assert_eq!(fs::read_to_string(&codex).unwrap(), old);
    }
    let disabled = r#"{"statusLine":{"enabled":false,"stack_with_default":true}}"#;
    fs::write(&agy, disabled).unwrap();
    for bad in [
        "[private-value",
        "tui = 42",
        "[mcp_servers.stablehand-statusline]\nurl='private-value'",
    ] {
        fs::write(&codex, bad).unwrap();
        let out = r.run_with(&args, &env, "");
        assert_eq!(out.code, 1);
        assert!(!out.json.to_string().contains("private-value"));
        assert_eq!(fs::read_to_string(&codex).unwrap(), bad);
        assert_eq!(fs::read_to_string(&agy).unwrap(), disabled);
    }
    fs::write(&codex, old).unwrap();
    let out = r.run_with(&args, &env, "");
    assert_eq!(out.json["skipped"], json!(["claude-code"]));
    assert!(!std::path::Path::new(&claude).exists());
    assert!(fs::read_to_string(&codex).unwrap().contains("other = true"));
    let config: Value = serde_json::from_slice(&fs::read(&agy).unwrap()).unwrap();
    assert_eq!(config["statusLine"]["enabled"], true);
    assert_eq!(config["statusLine"]["stack_with_default"], false);
}

#[test]
fn settings_must_be_regular_files_and_a_read_error_is_never_an_empty_config() {
    use std::fs;
    use std::time::{Duration, Instant};
    let r = Register::new("install-settings-files");
    let home = r.path("home");
    let profile = r.path("home/.claude");
    let settings = r.path("home/.claude/settings.json");
    fs::create_dir_all(&home).unwrap();
    fs::write(&profile, "file instead of directory").unwrap();
    let path = r.session_path();
    let env = [
        ("HOME", home.as_str()),
        ("CODEX_HOME", ""),
        ("PATH", path.as_str()),
    ];
    let args = ["statusline", "install", "--check"];
    let out = r.run_with(&args, &env, "");
    assert_eq!(out.code, 1);
    assert!(out.json["error"].as_str().unwrap().contains(&settings));
    fs::remove_file(&profile).unwrap();
    fs::create_dir(&profile).unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&settings)
            .status()
            .unwrap()
            .success()
    );
    let mut child = r.spawn(&args, &env);
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(3) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("install blocked on a named pipe");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("regular settings file")
    );
}

#[test]
fn a_failed_write_restores_earlier_profiles_and_conflicting_targets_are_refused() {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::Path;
    let r = Register::new("install-rollback");
    let home = r.path("home");
    let codex = Path::new(&home).join(".codex/config.toml");
    let claude = Path::new(&home).join(".claude/settings.json");
    let agy = Path::new(&home).join(".gemini/antigravity-cli/settings.json");
    let env = [
        ("HOME", home.as_str()),
        ("CODEX_HOME", ""),
        ("PATH", &r.session_path()),
    ];
    let args = ["statusline", "install"];
    for p in [&codex, &agy] {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
    }
    let old = "# a local setting\n";
    fs::write(&codex, old).unwrap();
    // The last profile can be read, but its temporary filename will be
    // longer than NAME_MAX on macOS and Linux.
    let long = r.path(&format!("{}.json", "s".repeat(249)));
    fs::write(&long, "{}").unwrap();
    symlink(&long, &agy).unwrap();
    assert_eq!(r.run_with(&args, &env, "").code, 1);
    assert_eq!(fs::read_to_string(&codex).unwrap(), old);
    assert!(!claude.exists());
    assert_eq!(fs::read_to_string(&long).unwrap(), "{}");

    fs::create_dir_all(claude.parent().unwrap()).unwrap();
    symlink(&long, &claude).unwrap();
    let out = r.run_with(&args, &env, "");
    assert_eq!(out.code, 1);
    assert!(
        out.json["error"]
            .as_str()
            .unwrap()
            .contains("separate settings")
    );
    assert_eq!(fs::read_to_string(&codex).unwrap(), old);
}

#[test]
fn the_claude_footer_uses_the_snapshot_for_display_and_the_books_only_as_fallback() {
    let r = Register::new("claude-footer");
    let home = kept_at_homes(&r);
    let env = [("HOME", home.as_str()), ("COLUMNS", "120"), ("TZ", "UTC")];
    read_now(&r, "claude-code-2");
    let mut v = json!({
        "model":{"display_name":"Opus","id":"claude-opus-5-5"},
        "cwd":home,"effort":{"level":"high"},
        "context_window":{"current_usage":{"input_tokens": 10000,"cache_creation_input_tokens":2000,"cache_read_input_tokens":36000}},
        "rate_limits":{"five_hour":{"used_percentage":70.1,"resets_at":4102444800u64},"seven_day":{"used_percentage":91,"resets_at":now()+283200}}
    });
    let args = ["statusline", "claude-code"];
    let (code, line) = r.raw(&args, &env, &v.to_string());
    assert_eq!(code, 0);
    assert_eq!(
        plain(&line),
        "7d 91%→3d6h │ ◐ 24% │ 5h 70%→12:00am │ claude-code-2 │ Opus 5.5 high"
    );
    assert!(line.contains("\x1b[38;2;230;200;0m70%"));
    assert!(line.contains("\x1b[38;2;255;85;85m91%"));
    assert!(line.contains("\x1b[38;2;0;175;80m24%"));
    v["rate_limits"] = json!({"five_hour":{"used_percentage":50,"resets_at":4102488000u64}});
    v["context_window"]["context_window_size"] = json!(80000);
    let line = r.raw(&args, &env, &v.to_string()).1;
    assert!(line.contains("\x1b[38;2;255;176;85m50%"));
    assert_eq!(
        plain(&line),
        "◐ 60% │ 5h 50%→12:00pm │ claude-code-2 │ Opus 5.5 high"
    );
    v["rate_limits"] = Value::Null;
    let line = plain(&r.raw(&args, &env, &v.to_string()).1);
    assert!(line.starts_with("7d 41%→"), "{line}");
    assert!(
        line.ends_with("5h 24%→12:00am │ claude-code-2 │ Opus 5.5 high"),
        "{line}"
    );
    assert_eq!(rows(&r.dir, "claude-code-2"), 1);
    assert!(r.argv().is_empty());
    // A refresh is already in flight. Keep the last booked reading visible
    // with its age and without starting another process.
    let lock = std::fs::File::create(r.dir.join("reading-claude-work.lock")).unwrap();
    lock.lock().unwrap();
    book_reading(
        &r.dir,
        "claude-work",
        now() - 1050,
        &[("five_hour", 24., 4102444800)],
    );
    let other = [
        ("STABLEHAND_ACCOUNT", "claude-work"),
        ("COLUMNS", "120"),
        ("TZ", "UTC"),
    ];
    let stale = plain(&r.raw(&args, &other, &v.to_string()).1);
    assert!(stale.contains("5h 24%→12:00am (17m ago)"), "{stale}");
    for (engine, fallback) in [("claude-code", "Claude"), ("agy", "Antigravity")] {
        assert_eq!(
            r.raw(&["statusline", engine], &env, "{"),
            (0, fallback.to_owned())
        );
    }
}

#[test]
fn agy_keeps_both_gemini_resets_and_the_model_effort_once_on_a_phone() {
    let r = Register::new("agy-footer");
    let args = ["statusline", "agy"];
    let mut input = json!({
        "model":{"display_name":"Gemini 4 Neon (High)", "id":"gemini-4-neon-high","effort":"high"},
        "workspace":{"current_dir":r.path("bin")},
        "context_window":{"context_window_size":1_000_000,"used_percentage":25},
        "quota":{
            "gemini-weekly":{"remaining_fraction":0.75,"reset_in_seconds":90000},
            "gemini-5h":{"remaining_fraction":0.0,"reset_in_seconds":360},
            "3p-weekly":{"remaining_fraction":0.5},
            "3p-5h":{"remaining_fraction":0.1}
        }
    });
    let render = |v: &Value| {
        let (code, line) = r.raw(
            &args,
            &[("STABLEHAND_ACCOUNT", "claude-only"), ("COLUMNS", "120")],
            &v.to_string(),
        );
        assert_eq!(code, 0);
        plain(&line)
    };
    assert_eq!(
        render(&input),
        "7d 25%→1d1h │ ◐ 25% (250k/1M) │ 5h 100%→6m │ 4 Neon high"
    );
    input["terminal_width"] = json!(40);
    assert_eq!(render(&input), "◐25% 7d25%→1d 5h100%→6m 4 Neon high");
    input["model"] = json!({"display_name":"Gemini Helium (XHigh)"});
    assert!(render(&input).ends_with("Helium xhigh"));
    input["terminal_width"] = json!(100);
    input["model"] = json!({"id":"gemini-3.8-flash-medium"});
    input["quota"]["gemini-weekly"] = json!({"disabled":true,"remaining_fraction":0.1});
    input["quota"]["gemini-5h"] = json!({"remaining_amount":0,"reset_in_seconds":4200});
    input["context_window"] =
        json!({"context_window_size":200000,"current_usage":{"input_tokens":1500}});
    assert_eq!(
        render(&input),
        "◐ 1% (1.5k/200k) │ 5h 0 left→1h10m │ 3.8 Flash medium"
    );
    input["quota"]["gemini-5h"] =
        json!({"remaining_amount":"42","reset_time":"1970-01-01T00:00:00Z"});
    input["model"] = json!({"display_name":"Gemini Flash","id":"gemini-4-flash"});
    assert!(render(&input).ends_with("5h 42 left │ 4 Flash"));
    let edge = json!({
        "cwd":r.path("bin"), "terminal_width":0,
        "context_window":{"context_window_size":1000,"used_percentage":50,"current_usage":{"input_tokens":130}},
        "quota":{"gemini-weekly":{"remaining_amount":"bad\ntext"},
                 "gemini-5h":{"remaining_fraction":0.6,"reset_in_seconds":0}}
    });
    assert_eq!(render(&edge), "◐ 50% (130/1k) │ 5h 40% │ Antigravity");
    assert!(!r.dir.exists());
}

#[test]
fn codex_discovers_the_server_and_reads_styled_snapshots_over_one_pipe() {
    let r = Register::new("codex-footer");
    let project = r.path("work with spaces");
    assert!(
        std::process::Command::new("git")
            .args(["init", "-q", "-b", "main", &project])
            .status()
            .unwrap()
            .success()
    );
    std::fs::write(std::path::Path::new(&project).join("edit"), "x").unwrap();
    let state = json!({
        "thread":{
            "model":{"id":"gpt-6.3-astra","display_name":"GPT-6.3-Astra","reasoning_level":"xhigh"},
            "workspace":{"cwd":project},
            "usage":{"context":{"used_percentage":24}}
        },
        "account":{"rate_limits":[
            {"limit_id":"other","primary_limit":{"window_minutes":300,"used_percent":99}},
            {"limit_id":"codex",
             "primary_limit":{"window_minutes":10080,"used_percent":41.1,"resets_at":now()+283200},
             "secondary_limit":{"window_minutes":300,"used_percent":23.5,"resets_at":now()+7620}}
        ]}
    });
    let uri = "ui://stablehand-statusline/footer";
    let rpc = |id: i32, method: &str, params: Value| json!({"id":id,"jsonrpc":"2.0","method":method,"params":params});
    let request = |id, state: Value| {
        rpc(
            id,
            "resources/read",
            json!({"uri":uri,"_meta":{"com.openai/codex-statusline-state":state}}),
        )
    };
    let mut another = state.clone();
    another["thread"]["model"] =
        json!({"display_name":"GPT-6.2","id":"gpt-6.2-sol","reasoning_level":"medium"});
    another["thread"]["usage"]["context"] = json!({"used_tokens":90,"context_window_size":100});
    another["account"]["rate_limits"] =
        json!([{"limit_id":"codex","secondary_limit":{"window_minutes":1440,"used_percent":4}}]);
    let calls = [
        rpc(0, "initialize", json!({})),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        rpc(1, "ping", Value::Null),
        rpc(2, "tools/list", json!({})),
        rpc(3, "tools/call", json!({"name":"statusline"})),
        rpc(4, "resources/list", json!({})),
        rpc(5, "resources/templates/list", json!({})),
        request(6, state),
        request(7, another),
        request(8, json!({})),
        rpc(9, "resources/read", json!({"uri":"unknown"})),
    ];
    let mut input = String::new();
    for call in calls {
        input.push_str(&format!("{call}\n"));
    }
    input.push_str("\n{bad\n[]\n{\"id\":10}\n{\"method\":\"ping\",\"id\":11,\"params\":42}\n{\"method\":\"ping\",\"id\":\"ok\"}\n");
    let (code, output) = r.raw(
        &["statusline", "codex", "--compact"],
        &[("STABLEHAND_ACCOUNT", "claude-only"), ("COLUMNS", "120")],
        &input,
    );
    assert_eq!(code, 0);
    let replies: Vec<Value> = output
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(replies.len(), 15);
    assert_eq!(
        replies[0]["result"]["capabilities"],
        json!({"tools":{},"resources":{}})
    );
    assert_eq!(replies[1]["result"], json!({}));
    let tool = &replies[2]["result"]["tools"][0];
    assert_eq!(tool["name"], "statusline");
    assert_eq!(
        tool["_meta"]["openai/ui"]["entrypoints"],
        json!([{"type":"statusline","resourceUri":uri}])
    );
    assert_eq!(replies[3]["result"]["content"][0]["text"], uri);
    assert_eq!(replies[4]["result"]["resources"][0]["uri"], uri);
    assert_eq!(replies[5]["result"]["resourceTemplates"], json!([]));
    for (id, expected) in [
        (6, "◐24% 7d41%→3d 5h24%→2h 6.3 Astra xhigh"),
        (7, "◐90% main* 6.2 Sol medium"),
        (8, "◐0% Codex"),
    ] {
        let content = &replies[id]["result"]["contents"][0];
        assert_eq!(content["uri"], uri);
        let tree: Value = serde_json::from_str(content["text"].as_str().unwrap()).unwrap();
        assert_eq!(tree["props"]["preserveWhitespace"], true);
        let spans = tree["children"].as_array().unwrap();
        let line: String = spans
            .iter()
            .map(|s| s["children"][0].as_str().unwrap())
            .collect();
        assert_eq!(line, expected);
        if id == 7 {
            assert!(
                spans
                    .iter()
                    .any(|s| s["children"][0] == "90%" && s["props"]["color"] == "#ff5555")
            );
        }
    }
    for (reply, code) in replies[9..]
        .iter()
        .zip([-32601, -32700, -32600, -32600, -32602])
    {
        assert_eq!(reply["error"]["code"], code);
    }
    assert_eq!(replies[14]["id"], "ok");
    std::fs::remove_file(std::path::Path::new(&project).join("edit")).unwrap();
    let absent = request(
        15,
        json!({"thread":{
            "workspace":{"cwd":project},
            "model":{"id":"gpt-6.3","display_name":"GPT-6.3-Astra","reasoning_level":"high"},
            "usage":{"context":{"used_tokens":15,"context_window_size":0}}
        }}),
    );
    let unknown = rpc(16, "tools/call", json!({"name":"unknown"}));
    let out = r
        .raw(
            &["statusline", "codex"],
            &[("COLUMNS", "80")],
            &format!("{absent}\n{unknown}\n"),
        )
        .1;
    let (valid, invalid) = out.trim().split_once('\n').unwrap();
    let reply: Value = serde_json::from_str(valid).unwrap();
    let tree: Value =
        serde_json::from_str(reply["result"]["contents"][0]["text"].as_str().unwrap()).unwrap();
    let line: String = tree["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["children"][0].as_str().unwrap())
        .collect();
    assert_eq!(line, "◐ 0% │ main │ 6.3 Astra high");
    assert_eq!(
        serde_json::from_str::<Value>(invalid).unwrap()["error"]["code"],
        -32601
    );
    assert!(!r.dir.exists());
}

#[test]
fn narrow_terminals_keep_the_version_effort_and_both_reset_times() {
    use stablehand_core::statusline::{Bar, Usage, Window};
    use unicode_width::UnicodeWidthStr;
    let window = |n, left| {
        Some(Window {
            usage: Usage::Percent(n),
            left: Some(left),
            clock: None,
        })
    };
    let bar = Bar {
        context: 24,
        model: "6.3 Astra".into(),
        effort: "xhigh".into(),
        dirty: true,
        branch: "修复/很长的分支名".into(),
        account: "a-very-long-account".into(),
        week: window(41, 3 * 86400),
        five: window(24, 2 * 3600),
        ..Bar::default()
    };
    let shown = |width, compact| {
        let line: String = bar
            .line(width, compact)
            .0
            .into_iter()
            .map(|(_, s)| s)
            .collect();
        assert!(line.width() <= width, "{width} columns: {line}");
        if width >= 15 {
            assert!(line.ends_with("6.3 Astra xhigh"), "{line}");
        }
        line
    };
    for width in 0..100 {
        shown(width, false);
    }
    assert_eq!(shown(120, true), "◐24% 7d41%→3d 5h24%→2h 6.3 Astra xhigh");
    assert_eq!(shown(36, false), "◐24% 7d41→3d 5h24→2h 6.3 Astra xhigh");
    assert_eq!(shown(33, false), "7d41%→3d 5h24%→2h 6.3 Astra xhigh");
    assert!(shown(46, false).starts_with("◐24% 修复/…* "));
    assert!(shown(42, false).starts_with("◐24% …* "));
    let r = Register::new("narrow-claude");
    let v = json!({
        "cwd":r.path("bin"),"effort":{"level":"high"},
        "model":{"display_name":"Opus 5.5"},"context_window":{"used_percentage":24},
        "rate_limits":{"five_hour":{"used_percentage":24,"resets_at":now()+8000},
                       "seven_day":{"used_percentage":41,"resets_at":now()+283200}}
    });
    let line = r
        .raw(
            &["statusline", "claude-code"],
            &[("COLUMNS", "38")],
            &v.to_string(),
        )
        .1;
    assert_eq!(plain(&line), "◐24% 7d41→3d 5h24→2h Opus 5.5 high");
}
