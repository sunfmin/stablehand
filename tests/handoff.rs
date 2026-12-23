mod support;

use std::fs;
use std::path::Path;
use support::Register;

fn enroll(r: &Register, engine: &str, name: &str, group: &str) -> String {
    let v = r.ok(&["login", engine, "--name", name, "--group", group]);
    assert_eq!(v["account"]["group"], group);
    assert!(v["account"]["identity"].is_string());
    v["account"]["home"].as_str().unwrap().to_owned()
}

fn register(kind: &str) -> Register {
    let r = Register::new(kind);
    for engine in ["codex", "agy"] {
        let bin = r.path(&format!("bin/{engine}"));
        let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/engines/fake-turn");
        let link = r.path("replacement");
        std::os::unix::fs::symlink(fake, &link).unwrap();
        fs::rename(link, bin).unwrap();
    }
    r
}

#[test]
fn only_history_and_settings_are_shared_within_an_engine_group() {
    let r = register("group");
    for (engine, prefix, dir, settings, auth) in [
        ("codex", "", "sessions", "config.toml", "auth.json"),
        (
            "agy",
            ".gemini/antigravity-cli",
            "conversations",
            "settings.json",
            "antigravity-oauth-token",
        ),
    ] {
        let add = |key: &str, group| {
            Path::new(&enroll(&r, engine, &format!("{engine}-{key}"), group)).join(prefix)
        };
        let a = add("a", "personal");
        let b = add("b", "personal");
        let c = add("c", "work");
        assert!(a.join(dir).is_symlink());
        fs::write(a.join(dir).join("thread"), "saved").unwrap();
        fs::write(a.join(settings), "config").unwrap();
        assert_eq!(
            fs::read_to_string(b.join(dir).join("thread")).unwrap(),
            "saved"
        );
        assert_eq!(fs::read_to_string(b.join(settings)).unwrap(), "config");
        assert!(!c.join(dir).join("thread").exists());
        assert_ne!(
            fs::canonicalize(a.join(auth)).unwrap(),
            fs::canonicalize(b.join(auth)).unwrap()
        );
        assert!(
            !r.ok(&["account", "list"])
                .to_string()
                .contains("private-login")
        );
    }
}

#[test]
fn a_limit_resumes_the_exact_conversation_and_never_replays_the_command() {
    for engine in ["codex", "agy"] {
        let r = register(engine);
        enroll(&r, engine, "a", "personal");
        enroll(&r, engine, "b", "personal");
        enroll(&r, engine, "aa", "work");
        let reading = r.path("usage.json");
        let reset = support::now() + 120;
        fs::write(&reading,serde_json::json!({"primary":{"usedPercent":100,"resetsAt":reset},"secondary":{"usedPercent":12,"resetsAt":reset+500}}).to_string()).unwrap();
        let (code, out) = r.raw(
            &["run", "--group", "personal", engine],
            &[("FAKE_CODEX_BODY", &reading)],
            "/switch a\n/auto\ndo work\nnext\n",
        );
        assert_eq!(code, 0, "{out} {}", r.stderr());
        assert_eq!(out, "continued\nnext\n");
        let log = r.argv();
        assert_eq!(log.matches("do work").count(), 1, "{log}");
        assert_eq!(log.matches("turn b").count(), 2, "{log}");
        assert!(!log.contains("turn aa"), "{log}");
        let status = r.ok(&["status", "a"]);
        let limit = &status["accounts"][0]["limit"];
        assert!(limit.is_object());
        if engine == "codex" {
            assert_eq!(limit["resets_at"], stablehand_core::time::utc(reset));
        } else {
            let stamp = |k: &str| stablehand_core::time::parse(limit[k].as_str().unwrap()).unwrap();
            assert!((96603..=96604).contains(&(stamp("resets_at") - stamp("at"))));
        }
    }
}

const CHAT: &[&str] = &["run", "--group", "personal", "codex"];

#[test]
fn no_switch_on_ambiguous_failures_missing_checkpoints_or_unfinished_commands() {
    let r = register("uncertain");
    enroll(&r, "codex", "a", "personal");
    enroll(&r, "codex", "b", "personal");
    for fault in ["transient", "bad", "auth", "missing", "partial", "nonzero"] {
        let (code, out) = r.raw(CHAT, &[("FAKE_TURN", fault)], "do work\n");
        assert_ne!(code, 0, "{fault}: {out}");
        assert!(!r.argv().contains("turn b"), "{fault}: {}", r.argv());
    }
    let (code, out) = r.raw(CHAT, &[("FAKE_TURN", "ok")], "hello\n");
    assert_eq!((code, out), (0, "usage limit reached\n".into()));
    let (code, out) = r.raw(
        &[
            "run",
            "--group",
            "personal",
            "--resume",
            "01234567-1234-1234-1234-0123456789ab",
            "codex",
        ],
        &[("FAKE_TURN", "mismatch")],
        "old\n",
    );
    assert_eq!(code, 1);
    assert!(out.contains("conversation ID"), "{out}");
}

#[test]
fn a_pin_requires_confirmation_and_never_crosses_a_group() {
    let r = register("pin");
    enroll(&r, "codex", "a", "personal");
    enroll(&r, "codex", "b", "personal");
    enroll(&r, "codex", "d", "work");
    enroll(&r, "agy", "e", "personal");
    let pref = &["default", "codex", "--group", "personal"];
    for invalid in ["d", "e"] {
        r.refused(&[&pref[..], &["--account", invalid]].concat(), 1);
    }
    r.ok(&[&pref[..], &["--account", "a"]].concat());
    assert_eq!(r.ok(pref)["account"], "a");
    assert_eq!(r.raw(CHAT, &[], "go\n").0, 1);
    assert!(!r.argv().contains("turn b"));
    assert!(r.stderr().contains("pinned account a"));
    assert!(r.ok(&[&pref[..], &["--auto"]].concat())["account"].is_null());
    assert_eq!(r.raw(CHAT, &[("FAKE_TURN", "ok")], "go\n").0, 0);
    assert!(r.argv().contains("turn b"));
    r.refused(&["login", "codex", "--name", "a", "--group", "work"], 1);
    r.refused(&["login", "codex", "--name", "x", "--group", ".."], 1);
    r.refused(&["account", "edit", "a", "--home", "/other"], 1);
    r.refused(&["switch", "d", "--session", "1"], 1);
    r.refused(&["login", "claude-code", "--name", "x"], 2);
    r.refused(&["default", "agy", "--group", "notthere"], 1);
    r.refused(&["run", "--group", "other", "codex"], 1);
    r.refused(&["run", "--group", "personal", "codex", "exec"], 1);
}

#[test]
fn all_exhausted_waits_for_the_first_reset_and_rechecks_before_running() {
    let r = register("wait");
    enroll(&r, "codex", "first", "personal");
    enroll(&r, "codex", "second", "personal");
    let at = support::now();
    support::book_reading(&r.dir, "first", at, &[("primary", 100., at + 15)]);
    support::book_reading(&r.dir, "second", at, &[("primary", 100., at + 2)]);
    let (code, out) = r.raw(CHAT, &[("FAKE_TURN", "ok")], "go\n");
    assert_eq!(code, 0, "{out}: {}", r.stderr());
    assert!(
        r.argv().starts_with("read codex\nturn second"),
        "{}",
        r.argv()
    );
    assert!(r.stderr().contains("waiting until"));
    assert_eq!(r.argv().matches("read codex").count(), 1);
    support::book_reading(
        &r.dir,
        "second",
        support::now(),
        &[("primary", 100., support::now() + 2)],
    );
    let (code, _) = r.raw(
        CHAT,
        &[("FAKE_TURN", "ok"), ("FAKE_CODEX_FAULT", "logged-out")],
        "check\n",
    );
    assert_eq!(code, 1);
    assert!(r.stderr().contains("recheck failed"));
}

#[test]
fn scoped_overrides_apply_only_after_the_child_finishes() {
    use std::time::{Duration, Instant};
    let r = register("queue");
    enroll(&r, "codex", "a", "personal");
    enroll(&r, "codex", "b", "personal");
    enroll(&r, "codex", "c", "work");
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_stablehand"));
    use std::io::Write;
    use std::process::Stdio;
    let mut child = child
        .args(CHAT)
        .env("PATH", format!("{}:/usr/bin:/bin", r.path("bin")))
        .env("STABLEHAND_CONFIG_DIR", &r.dir)
        .env("STABLEHAND_MACHINE", "mini")
        .env("FAKE_TURN", "paused")
        .env("FAKE_ARGV_LOG", r.path("argv.log"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "first\nsecond\nthird").unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while !Path::new(&r.path("argv.log.busy")).exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let pid = child.id().to_string();
    r.refused(&["switch", "c", "--session", &pid], 1);
    assert_eq!(r.ok(&["switch", "b", "--from", "a"])["requested"], 1);
    assert_eq!(r.ok(&["switch", "b", "--session", &pid])["requested"], 1);
    assert_eq!(r.argv().lines().count(), 1);
    fs::write(r.path("argv.log.done"), "").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let names: Vec<_> = r
        .argv()
        .lines()
        .map(|l| l.split_whitespace().nth(1).unwrap().to_string())
        .collect();
    assert_eq!(names, ["a", "b", "b"]);
    r.refused(&["switch", "b", "--session", &pid], 1);
}

#[test]
fn private_logins_can_start_a_group_without_overwriting_another_history() {
    let r = register("enroll");
    let login = &["login", "codex", "--name", "owner"];
    let first = r.ok(login);
    assert!(first["account"]["group"].is_null());
    let home = Path::new(first["account"]["home"].as_str().unwrap());
    fs::create_dir(home.join("sessions")).unwrap();
    fs::write(home.join("sessions/old"), "original").unwrap();
    assert_eq!(
        enroll(&r, "codex", "owner", "friends"),
        home.to_str().unwrap()
    );
    let other = enroll(&r, "codex", "other", "friends");
    assert_eq!(
        fs::read_to_string(Path::new(&other).join("sessions/old")).unwrap(),
        "original"
    );
    r.ok(&["login", "codex", "--name", "other", "--renew"]);
    assert_eq!(
        r.run_with(
            &["login", "codex", "--name", "other", "--renew"],
            &[("FAKE_TURN", "denied")],
            ""
        )
        .code,
        1
    );
    r.refused(&["login", "agy", "--name", "owner"], 1);
    r.ok(&["account", "edit", "owner", "--engine", "codex"]);
    r.ok(&["login", "codex", "--name", "private"]);
    r.refused(
        &["login", "codex", "--name", "private", "--group", "friends"],
        1,
    );
    r.refused(
        &["login", "codex", "--name", "owner", "--group", "other"],
        1,
    );
    let failed = r.run_with(
        &["login", "agy", "--name", "retry"],
        &[("FAKE_TURN", "denied")],
        "",
    );
    assert_eq!(failed.code, 1);
    r.refused(&["account", "show", "retry"], 1);
    r.refused(
        &[
            "run",
            "--group",
            "friends",
            "--resume",
            "z1234567-1234-1234-1234-0123456789ab",
            "codex",
        ],
        1,
    );
    let (code, msg) = r.raw(
        &["run", "--group", "friends", "--resume", "last", "codex"],
        &[],
        "go\n",
    );
    assert_eq!(code, 1);
    assert!(msg.contains("UUID"), "{msg}");
    let pref = &["default", "codex", "--group", "friends"];
    r.ok(&[&pref[..], &["--account", "other"]].concat());
    r.ok(&["account", "rm", "other"]);
    assert_eq!(r.ok(pref)["account"], serde_json::Value::Null);
}

#[test]
fn manual_then_auto_and_unknown_reset_stop_without_replaying() {
    let r = register("no-reset");
    enroll(&r, "codex", "a", "personal");
    enroll(&r, "codex", "b", "personal");
    let (code, out) = r.raw(
        &["run", "--model", "gpt-test", "--group", "personal", "codex"],
        &[("FAKE_TURN", "ok")],
        "/switch b\nfirst\n/auto\nsecond\n/quit\nlast\n",
    );
    assert_eq!(code, 0, "{out} {}", r.stderr());
    assert!(r.argv().contains("turn b --model gpt-test"));
    assert!(!r.argv().contains("last"));
    r.ok(&["off", "b", "--reason", "out"]);
    assert_eq!(r.raw(CHAT, &[], "only once\n").0, 1);
    assert!(r.stderr().contains("no known reset"), "{}", r.stderr());
    assert_eq!(r.argv().matches("only once").count(), 1);
}

#[test]
fn agy_requires_consistent_ids_and_settled_tools() {
    let r = register("agy-uncertain");
    enroll(&r, "agy", "a", "personal");
    enroll(&r, "agy", "b", "personal");
    for fault in ["clash", "unfinished"] {
        let (code, out) = r.raw(
            &["run", "--group", "personal", "agy"],
            &[("FAKE_TURN", fault)],
            "work\n",
        );
        assert_eq!(code, 1, "{fault} {out}");
        assert!(!r.argv().contains("turn b"));
    }
}

#[test]
fn dead_sessions_cannot_take_switches_and_only_the_engine_command_runs() {
    let r = register("stale");
    enroll(&r, "codex", "a", "personal");
    enroll(&r, "codex", "b", "personal");
    rusqlite::Connection::open(r.dir.join("stablehand.db"))
        .unwrap()
        .execute(
            "INSERT INTO sessions(pid,account,started,managed) VALUES(2147483647,'a',1,1)",
            [],
        )
        .unwrap();
    r.refused(&["switch", "b", "--from", "a"], 1);
    r.ok(&[
        "command",
        "set",
        "agy=agy --mode auto",
        "codex=codex --strict-config",
    ]);
    let (code, _) = r.raw(CHAT, &[("FAKE_TURN", "ok")], "go\n");
    assert_eq!(code, 0);
    assert!(
        r.argv().contains("turn a --strict-config exec"),
        "{}",
        r.argv()
    );
}

#[test]
fn agy_sign_in_failure_before_init_requests_renewal_without_switching() {
    let r = register("agy-login");
    enroll(&r, "agy", "a", "personal");
    enroll(&r, "agy", "b", "personal");
    let (code, out) = r.raw(
        &["run", "--group", "personal", "agy"],
        &[("FAKE_TURN", "sign-in")],
        "go\n",
    );
    assert_eq!(code, 1);
    assert!(out.contains("login agy --name a --renew"), "{out}");
    assert_eq!(r.argv().lines().count(), 1);
    assert!(r.ok(&["status", "a"])["accounts"][0]["limit"].is_null());
}
