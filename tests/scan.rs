//! `account scan`, through the binary, over a fixture home tree, with
//! optokens' stand-in on PATH, which it never runs; and a portable token's
//! organization, asked by `account add` of curl's stand-in.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};
use support::Register;

/// Every identity and token the fixture's login files and optokens hold:
/// none may reach stdout, stderr or the register.
const SECRETS: &[&str] = &[
    "UUID-FELIX-SECRET",
    "ORG-SECRET",
    "sk-ant-ort01-refresh-SECRET",
    "CHATGPT-SECRET",
    "rt-codex-SECRET",
    "rt-pi-SECRET",
    "GROK-USER-SECRET",
    "opaque-kimi-SECRET",
    "OTHER-CHATGPT-SECRET",
    TOKEN,
];
const TOKEN: &str = "sk-ant-oat01-portable-SECRET";

/// A register (its PATH has curl's stand-in, tests/contract/fake-curl).
fn register(name: &str) -> Register {
    Register::new(name)
}

/// `rel` under `dir` holding `text`, written at `at` seconds since 1970.
fn file(dir: &str, rel: &str, text: &str, at: Option<u64>) {
    let path = Path::new(dir).join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    if let Some(at) = at {
        let f = std::fs::File::options().write(true).open(&path).unwrap();
        f.set_modified(UNIX_EPOCH + Duration::from_secs(at))
            .unwrap();
    }
}

/// A home tree: several engines; one Claude subscription in ~/.claude and
/// in a home given by --path; pi and codex on one ChatGPT account; kimi in a
/// format stablehand does not know; factorium's and Guild's homes, which
/// scan does not look in; and a portable token in optokens, which scan
/// never reads.
fn tree(r: &Register) -> (String, String) {
    let home = r.path("home");
    let claude = r.path("work-claude");
    let account = r#"{"oauthAccount": {"accountUuid": "UUID-FELIX-SECRET", "organizationUuid": "ORG-SECRET"}}"#;
    let login = r#"{"claudeAiOauth": {"refreshToken": "sk-ant-ort01-refresh-SECRET"}}"#;
    file(&home, ".claude/.credentials.json", login, Some(1_000));
    file(&home, ".claude.json", account, None);
    file(&claude, ".credentials.json", login, Some(2_000));
    file(&claude, ".claude.json", account, None);
    let codex =
        r#"{"tokens": {"account_id": "CHATGPT-SECRET", "refresh_token": "rt-codex-SECRET"}}"#;
    file(&home, ".codex/auth.json", codex, Some(3_000));
    let pi = r#"{"openai-codex": {"accountId": "CHATGPT-SECRET", "refresh": "rt-pi-SECRET"}}"#;
    file(&home, ".pi/agent/auth.json", pi, Some(2_500));
    let grok = r#"{"https://auth.x.ai::e1": {"user_id": "GROK-USER-SECRET"}}"#;
    file(&home, ".grok/auth.json", grok, Some(4_000));
    let kimi = r#"{"access_token": "opaque-kimi-SECRET"}"#;
    file(
        &home,
        ".kimi-code/credentials/kimi-code.json",
        kimi,
        Some(4_000),
    );
    let other = r#"{"tokens": {"account_id": "OTHER-CHATGPT-SECRET"}}"#;
    file(&home, ".agent-accounts/codex/auth.json", other, None);
    file(&home, ".guild/engines/codex/auth.json", other, None);
    r.optokens_entry(
        "agent-account-claude-felix",
        &[
            ("HARNESS", "claude-code"),
            ("CLAUDE_CODE_OAUTH_TOKEN", TOKEN),
        ],
    );
    (home, claude)
}

/// Each login as `(engine, home, status, account)`, after checking the
/// answer says nothing of tokens or optokens.
fn said(out: &Value) -> Vec<Value> {
    let keys: Vec<_> = out.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["add", "logins", "machine"], "{out}");
    let logins = out["logins"].as_array().unwrap().iter();
    let logins = logins.map(|l| json!([l["engine"], l["home"], l["status"], l["account"]]));
    logins.collect()
}

#[test]
fn native_logins_are_bound_to_the_default_home_and_the_confirmed_subscription() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let r = register("native-login");
    let home = r.path("home");
    let path = format!("{}:/usr/bin:/bin", r.path("native"));
    let env = [
        ("HOME", home.as_str()),
        ("PATH", path.as_str()),
        ("CLAUDE_CONFIG_DIR", "/another/home"),
        ("ANTHROPIC_API_KEY", "other-source"),
        ("GEMINI_API_KEY", "other-source"),
    ];
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/contract");
    std::fs::create_dir_all(r.path("native")).unwrap();
    let fake = fixtures.join("fake-native-login");
    symlink(&fake, r.path("native/agy")).unwrap();
    let claude = r.path("native/claude");
    // Route the status query and the explicit quota question separately.
    // No real login, model request or credential is involved.
    let script = format!(
        r#"#!/bin/sh
test -z "$CLAUDE_CONFIG_DIR$ANTHROPIC_API_KEY$CLAUDE_CODE_OAUTH_TOKEN" || exit 7
if [ "$1" = -p ]; then
    exec cat "{}/recorded/claude-code-question.jsonl"
fi
exec "{}" "$@"
"#,
        fixtures.display(),
        fake.display()
    );
    std::fs::write(&claude, script).unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    file(
        &home,
        ".claude.json",
        r#"{"oauthAccount":{"accountUuid":"DEMO-USER","organizationUuid":"DEMO-ORG","emailAddress":"fake@example.invalid","organizationType":"claude_max"}}"#,
        None,
    );
    file(
        &home,
        ".gemini/antigravity-cli/installation_id",
        "stand-in",
        None,
    );
    // An old CLAUDE_CONFIG_DIR can leave different metadata here.
    file(&home, ".claude/.claude.json", "{}", None);
    let query = |args: &[&str]| {
        let out = r.run_with(args, &env, "");
        assert_eq!(out.code, 0, "{args:?}");
        for raw in ["fake@example.invalid", "DEMO-ORG", "DEMO-USER"] {
            assert!(!out.json.to_string().contains(raw));
            assert!(!r.stderr().contains(raw));
            assert!(
                r.holding(raw)
                    .iter()
                    .all(|p| !Path::new(p).starts_with(&r.dir))
            );
        }
        out.json
    };
    let dry = query(&["account", "scan"]);
    assert_eq!(dry["logins"].as_array().unwrap().len(), 2);
    assert_eq!(query(&["account", "list"])["accounts"], json!([]));
    let added = query(&["account", "scan", "--add"]);
    let again = query(&["account", "scan", "--add"]);
    for (i, engine) in ["claude-code", "agy"].into_iter().enumerate() {
        let found = &added["logins"][i];
        assert_eq!(found["status"], "added");
        assert_eq!(found["account"], engine);
        assert_eq!(found["logged_in_at"], Value::Null);
        assert_eq!(found["identity"].as_str().unwrap().len(), 16);
        assert_eq!(again["logins"][i]["status"], "registered");
        let shown = query(&["account", "show", engine]);
        assert_eq!(shown["login_file"], Value::Null);
        assert_eq!(shown["logged_in"], true);
        assert_eq!(query(&["pick", "--engine", engine])["account"], engine);
        let check = if engine == "agy" {
            "test -z \"$GEMINI_API_KEY\" && echo agy"
        } else {
            "test -z \"$CLAUDE_CONFIG_DIR$ANTHROPIC_API_KEY\" && echo claude-code"
        };
        assert_eq!(
            r.raw(
                &[
                    "run",
                    "--engine",
                    engine,
                    "--account",
                    engine,
                    "--bare",
                    "--",
                    "/bin/sh",
                    "-c",
                    check
                ],
                &env,
                ""
            ),
            (0, format!("{engine}\n"))
        );
        let refused = r.run_with(&["credential", engine, "--json"], &env, "");
        assert_eq!(refused.json["code"], "no_session");
        assert!(refused.json.get("files").is_none());
        let refused = r.run_with(
            &["run", "--account", engine, "--home", &r.path("elsewhere")],
            &env,
            "",
        );
        assert_eq!(refused.json["code"], "bad_run");
        for state in ["other", "signed-out"] {
            let changed = [&env[..], &[("FAKE_NATIVE_LOGIN", state)]].concat();
            let show = r.run_with(&["account", "show", engine], &changed, "");
            assert_eq!(show.json["logged_in"], false);
            let pick = r.run_with(&["pick", "--engine", engine], &changed, "").json;
            assert_eq!(pick["none"], true);
            let login = if engine == "agy" {
                "`agy`"
            } else {
                "`claude auth login`"
            };
            assert!(
                pick["why"][0]["why"].as_str().unwrap().contains(login),
                "{pick}"
            );
            let read = r.run_with(&["read", "--now", engine], &changed, "").json;
            assert_eq!(read["reads"][0]["outcome"], "failed");
            let hint = if engine == "agy" {
                "agy login --status"
            } else {
                "claude auth status"
            };
            assert!(
                read["reads"][0]["error"].as_str().unwrap().contains(hint),
                "{read}"
            );
        }
        let away = [&env[..], &[("STABLEHAND_MACHINE", "elsewhere")]].concat();
        let show = r.run_with(&["account", "show", engine], &away, "");
        assert_eq!(show.json["logged_in"], false);
    }
    let alternate = r.path("alternate");
    file(
        &alternate,
        ".gemini/antigravity-cli/installation_id",
        "other",
        None,
    );
    let scan = || query(&["account", "scan", "--path", &alternate]);
    assert_eq!(scan()["logins"].as_array().unwrap().len(), 2);
    file(
        &alternate,
        ".gemini/antigravity-cli/antigravity-oauth-token",
        r#"{"id_token_email":"fake@example.invalid"}"#,
        None,
    );
    assert_eq!(scan()["logins"][2]["status"], "copy");
    // The bar must not start the quota question on a desktop login.
    let bar_env = [&env[..], &[("STABLEHAND_ACCOUNT", "claude-code")]].concat();
    assert_eq!(r.raw(&["statusline", "claude-code"], &bar_env, "{}").0, 0);
    assert!(!r.dir.join("reading-claude-code.lock").exists());
    let read = query(&["read", "--now", "claude-code"]);
    assert_eq!(read["reads"][0]["outcome"], "read");
    assert_eq!(read["reads"][0]["spent_turn"], true);

    // A different subscription can later occupy the same default home.
    // A bar outside `stablehand run` must not display the previous books.
    let local = [("HOME", home.as_str()), ("PATH", path.as_str())];
    let bar = || r.raw(&["statusline"], &local, "").1;
    assert!(bar().starts_with("claude-code "));
    let dir = r.path("home/.claude");
    let named = [&local[..], &[("CLAUDE_CONFIG_DIR", dir.as_str())]].concat();
    assert_eq!(r.raw(&["statusline"], &named, "").1, "\n");
    file(
        &home,
        ".claude.json",
        r#"{"oauthAccount":{"accountUuid":"SECOND","organizationUuid":"OTHER-ORG","emailAddress":"other@example.invalid"}}"#,
        None,
    );
    assert_eq!(bar(), "\n");
    let changed = [&local[..], &[("FAKE_NATIVE_LOGIN", "other")]].concat();
    let fresh = r.run_with(&["account", "scan", "--add"], &changed, "");
    assert_eq!(fresh.json["logins"][0]["account"], "claude-code-2");
    assert_eq!(fresh.json["logins"][1]["account"], "agy-2");
    assert_eq!(bar(), "claude-code-2\n");
    let out = [&local[..], &[("FAKE_NATIVE_LOGIN", "signed-out")]].concat();
    let none = r.run_with(&["account", "scan"], &out, "");
    assert_eq!(none.json["logins"], json!([]));
}

#[test]
fn an_unconfirmed_profile_cannot_fill_in_an_account_or_register_a_login() {
    use std::os::unix::fs::PermissionsExt;
    let r = register("unconfirmed");
    let home = r.path("home");
    let dir = r.path("home/.claude");
    let path = format!("{}:/usr/bin:/bin", r.path("native"));
    let env = [("HOME", home.as_str()), ("PATH", path.as_str())];
    let run = |args: &[&str], answer: &str| {
        let out = r.run_with(args, &[&env[..], &[("TEST_STATUS", answer)]].concat(), "");
        assert_eq!(out.code, 0, "{args:?}");
        out.json
    };
    for program in ["claude", "agy"] {
        let bin = r.path(&format!("native/{program}"));
        file(
            &r.path("native"),
            program,
            "#!/bin/sh\nprintf '%s\\n' \"$TEST_STATUS\"\n",
            None,
        );
        std::fs::set_permissions(bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    file(
        &home,
        ".gemini/antigravity-cli/installation_id",
        "demo",
        None,
    );
    let profile = r#"{"oauthAccount":{"accountUuid":"USER","organizationUuid":"ORG","emailAddress":"one@example.invalid"}}"#;
    file(&home, ".claude.json", profile, None);
    run(
        &[
            "account",
            "add",
            "named",
            "--engine",
            "claude-code",
            "--home",
            &dir,
            "--machine",
            "mini",
        ],
        "",
    );
    let scan = |s: &str| run(&["account", "scan", "--add"], s)["logins"].clone();
    let valid = json!({"loggedIn":true,"authMethod":"claude.ai","orgId":"ORG","email":"one@example.invalid"});
    for (key, value) in [
        ("loggedIn", json!(false)),
        ("authMethod", json!("apiKey")),
        ("orgId", json!("OTHER")),
        ("email", json!("two@example.invalid")),
        ("email", Value::Null),
        ("email", json!("")),
    ] {
        let mut bad = valid.clone();
        bad[key] = value;
        assert_eq!(scan(&bad.to_string()), json!([]));
    }
    for bad in [
        "missing",
        "a@b@c",
        "space here@invalid",
        "@invalid",
        "missing@",
    ] {
        assert_eq!(
            scan(&format!("Signed in as {bad} (Google OAuth).")),
            json!([])
        );
    }
    let kept = || run(&["account", "list"], "")["accounts"][0].clone();
    assert_eq!(kept()["identity"], Value::Null);
    assert_eq!(kept()["organization"], Value::Null);
    let confirmed = scan(&valid.to_string());
    assert_eq!(confirmed[0]["status"], "registered");
    assert_eq!(confirmed[0]["account"], "named");
    assert_eq!(kept()["identity"], confirmed[0]["identity"]);
    // Once a login file and named profile exist, take those in preference
    // to the CLI's default login, even if the latter is still signed in.
    file(&dir, ".credentials.json", "{}", None);
    file(
        &dir,
        ".claude.json",
        &profile.replace("USER", "ANOTHER"),
        None,
    );
    let named = scan(&valid.to_string());
    assert_ne!(named[0]["identity"], confirmed[0]["identity"]);
    assert_eq!(named[0]["status"], "registered");
    assert!(named[0]["logged_in_at"].is_string());
}

#[test]
fn scan_finds_one_account_per_subscription_and_add_registers_the_new_ones() {
    let r = register("scan");
    let (home, claude) = tree(&r);
    // A grok account kept elsewhere: the one found here is named grok-2.
    let elsewhere = ["--machine", "studio", "--home", "/elsewhere"];
    r.ok(&[
        &["account", "add", "grok", "--engine", "grok"][..],
        &elsewhere,
    ]
    .concat());
    let env = [("HOME", home.as_str())];
    let scan = |extra: &[&str]| {
        let args = [&["account", "scan", "--path", &claude][..], extra].concat();
        let out = r.run_with(&args, &env, "");
        assert_eq!(out.code, 0, "{}", out.json);
        out.json
    };

    let before = r.ok(&["account", "list"]);
    let dry = scan(&[]);
    assert_eq!(
        r.ok(&["account", "list"]),
        before,
        "a scan without --add wrote"
    );
    let at = |p: &str| format!("{home}/{p}");
    let logins = said(&dry);
    assert_eq!(
        logins,
        [
            json!(["claude-code", at(".claude"), "copy", "claude-code"]),
            json!(["codex", at(".codex"), "new", "codex"]),
            json!(["pi", at(".pi/agent"), "copy", "codex"]),
            json!(["kimi", at(".kimi-code"), "new", "kimi"]),
            json!(["grok", at(".grok"), "new", "grok-2"]),
            json!(["claude-code", claude, "new", "claude-code"]),
        ]
    );
    let l = &dry["logins"];
    assert!(
        l[0]["warning"]
            .as_str()
            .unwrap()
            .contains("refresh each other out")
    );
    assert_eq!(l[1]["identity"], l[2]["identity"]);
    assert_eq!(l[0]["identity"], l[5]["identity"]);
    assert_eq!(l[1]["identity"].as_str().unwrap().len(), 16);
    assert_eq!(l[3]["identity"], Value::Null);
    assert!(
        l[3]["identity_unknown"]
            .as_str()
            .unwrap()
            .contains("no JWT")
    );
    assert_eq!(l[1]["logged_in_at"], "1970-01-01T00:50:00Z");

    let added = scan(&["--add"]);
    let logins = said(&added);
    let statuses: Vec<_> = logins.iter().map(|l| l[2].clone()).collect();
    assert_eq!(
        statuses,
        ["copy", "added", "copy", "added", "added", "added"]
    );
    let codex = r.ok(&["account", "show", "codex"]);
    assert_eq!(codex["account"]["login"], "bound");
    assert_eq!(codex["account"]["machine"], "mini");
    assert_eq!(codex["account"]["home"], at(".codex"));
    assert_eq!(codex["account"]["identity"], l[1]["identity"]);
    assert_eq!(codex["logged_in"], true);
    let work = r.ok(&["account", "show", "claude-code"]);
    assert_eq!(work["account"]["home"], claude);
    // The token optokens keeps is no account: scan found only homes.
    let accounts = r.ok(&["account", "list"]);
    let names = accounts["accounts"].as_array().unwrap().iter();
    let names: Vec<_> = names.map(|a| a["name"].clone()).collect();
    assert_eq!(names, ["claude-code", "codex", "grok", "grok-2", "kimi"]);
    assert_eq!(
        r.ok(&["account", "show", "grok"])["account"]["home"],
        "/elsewhere"
    );

    // Again: each is the account it was registered as, nothing more added.
    let list = r.ok(&["account", "list"]);
    let again = scan(&["--add"]);
    assert_eq!(r.ok(&["account", "list"]), list);
    let logins = said(&again);
    let statuses: Vec<_> = logins.iter().map(|l| l[2].clone()).collect();
    assert_eq!(
        statuses,
        [
            "copy",
            "registered",
            "copy",
            "registered",
            "registered",
            "registered"
        ]
    );

    // scan read no secret: it ran no optokens (its stand-in logs every
    // call); no identity or token was said or kept.
    assert_eq!(r.argv(), "", "scan ran a stand-in");
    let register = std::fs::read(r.dir.join("stablehand.db")).unwrap();
    let shown = format!("{dry}{added}{again}{}", r.stderr());
    for secret in SECRETS {
        assert!(!shown.contains(secret), "{secret} said");
        let kept = register
            .windows(secret.len())
            .any(|w| w == secret.as_bytes());
        assert!(!kept, "{secret} kept");
    }

    // Each engine found answers an account to pick.
    for engine in ["claude-code", "codex", "kimi", "grok"] {
        let pick = r.ok(&["pick", "--engine", engine]);
        assert!(pick["account"].is_string(), "{engine}: {pick}");
    }
}

#[test]
fn a_path_that_is_no_directory_is_refused_and_scan_runs_no_optokens() {
    let r = register("scan-refused");
    let home = r.path("empty");
    std::fs::create_dir_all(&home).unwrap();
    // An optokens first on PATH that fails, and leaves a mark, if run.
    let ran = r.path("optokens-ran");
    let failing = r.path("failing");
    file(
        &failing,
        "optokens",
        &format!("#!/bin/sh\ntouch '{ran}'\nexit 2\n"),
        None,
    );
    let script = Path::new(&failing).join("optokens");
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let path = format!("{failing}:/usr/bin:/bin");
    let env = [("HOME", home.as_str()), ("PATH", path.as_str())];
    let args = ["account", "scan", "--path", "/no/such/dir", "--add"];
    let why = r.refused_with(&args, &env, "", 1);
    assert!(why.contains("/no/such/dir"), "{why}");
    for args in [&["account", "scan"][..], &["account", "scan", "--add"]] {
        let out = r.run_with(args, &env, "");
        assert_eq!(out.code, 0, "{}", out.json);
        assert_eq!(said(&out.json), Vec::<Value>::new());
    }
    assert!(!Path::new(&ran).exists(), "scan ran optokens");
    // Its help names each default home it looks in.
    let (code, help) = r.raw(&["account", "scan", "--help"], &[], "");
    assert_eq!(code, 0);
    assert!(
        help.contains("pi `~/.pi/agent`") && help.contains("agy `~`"),
        "{help}"
    );
}

#[test]
fn a_kept_home_tells_its_identity_and_what_is_not_the_same_login_is_not_taken_for_it() {
    let r = register("scan-kept");
    let home = r.path("home");
    let codex = r#"{"tokens": {"account_id": "CHATGPT-SECRET"}}"#;
    file(&home, ".codex/auth.json", codex, None);
    // A home of factorium's, kept, holding the same ChatGPT account: read
    // for the account it is, though scan does not look in it for logins.
    let kept = r.path("agent-accounts/chatgpt");
    file(&kept, "auth.json", codex, None);
    let bound = ["--engine", "codex", "--machine", "mini", "--home", &kept];
    r.ok(&[&["account", "add", "chatgpt"][..], &bound].concat());
    // A Claude home of its own with no .claude.json does not borrow the
    // one beside it.
    file(
        &home,
        ".claude.json",
        r#"{"oauthAccount": {"accountUuid": "U", "organizationUuid": "O"}}"#,
        None,
    );
    file(&home, "alone/.credentials.json", "{}", None);

    // An account bound to another machine is not this home's, whatever
    // its home path holds here.
    let grok = r#"{"https://auth.x.ai::e1": {"user_id": "G"}}"#;
    file(&home, ".grok/auth.json", grok, None);
    let far = r.path("far");
    file(&far, "auth.json", grok, None);
    let remote = ["--engine", "grok", "--machine", "studio", "--home", &far];
    r.ok(&[&["account", "add", "far"][..], &remote].concat());

    let env = [("HOME", home.as_str())];
    let alone = format!("{home}/alone");
    let codex_home = format!("{home}/.codex");
    let args = ["account", "scan", "--path", &codex_home, "--path", &alone];
    let out = r.run_with(&args, &env, "").json;
    let logins = said(&out);
    assert_eq!(
        logins,
        [
            json!(["codex", codex_home, "copy", "chatgpt"]),
            json!(["grok", format!("{home}/.grok"), "new", "grok"]),
            json!(["claude-code", alone, "new", "claude-code"]),
        ]
    );
    let unknown = out["logins"][2]["identity_unknown"].as_str().unwrap();
    assert!(unknown.contains(".claude.json"), "{unknown}");
}

/// As on Felix's host: a portable `claude-code` token of the Claude Max
/// subscription a bound `claude-code-2` (~/.claude) is logged in to. The
/// token's organization is asked as it is added by hand, the login's read
/// by scan in its home.
#[test]
fn a_token_of_a_login_s_personal_organization_is_its_copy_and_list_says_so() {
    let r = register("scan-org");
    let home = r.path("home");
    let team = r.path("team-claude");
    let login = r#"{"claudeAiOauth": {"refreshToken": "sk-ant-ort01-refresh-SECRET"}}"#;
    let max = r#"{"oauthAccount": {"accountUuid": "UUID-FELIX-SECRET", "organizationUuid": "ORG-MAX-SECRET", "organizationType": "claude_max"}}"#;
    file(&home, ".claude/.credentials.json", login, Some(1_000));
    file(&home, ".claude.json", max, None);
    let theplant = r#"{"oauthAccount": {"accountUuid": "UUID-WORK-SECRET", "organizationUuid": "ORG-TEAM-SECRET", "organizationType": "claude_team"}}"#;
    file(&team, ".credentials.json", login, Some(2_000));
    file(&team, ".claude.json", theplant, None);
    let max_token = "sk-ant-oat01-org-ORG-MAX-SECRET";
    let team_token = "sk-ant-oat01-org-ORG-TEAM-SECRET";
    let said = std::cell::RefCell::new(String::new());
    // `account add <name>` of a portable claude-code token kept as
    // `agent-account-<name>`, with `env`: its answer.
    let add = |name: &str, token: &str, env: &[(&str, &str)]| {
        let cmd = r.kept_token(&format!("agent-account-{name}"), token);
        let args = ["account", "add", name, "--engine", "claude-code"];
        let out = r.run_with(&[&args[..], &["--token-command", &cmd]].concat(), env, "");
        assert_eq!(out.code, 0, "{}", out.json);
        said.borrow_mut().push_str(&out.json.to_string());
        out.json
    };

    // Added before the login of its subscription is: its organization kept.
    let first = add("claude-code", max_token, &[]);
    assert_eq!(first["identity_unknown"], Value::Null, "{first}");
    let max_org = first["account"]["identity"].as_str().unwrap().to_string();
    assert_eq!(max_org.len(), 16);
    assert_eq!(first["account"]["copy_of"], Value::Null);
    let claude = format!("{home}/.claude");
    // The machine the register's runs are on (tests/support).
    let here = "mini";
    let bound = [
        "--engine",
        "claude-code",
        "--machine",
        here,
        "--home",
        &claude,
    ];
    r.ok(&[&["account", "add", "claude-code-2"][..], &bound].concat());

    let copy_of = || {
        let list = r.ok(&["account", "list"]);
        let all = list["accounts"].as_array().unwrap().clone();
        all.iter()
            .map(|a| json!([a["name"], a["copy_of"]]))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        copy_of(),
        [json!(["claude-code", null]), json!(["claude-code-2", null])]
    );

    // scan reads the bound logins' organizations, and keeps them with --add.
    let env = [("HOME", home.as_str())];
    let args = ["account", "scan", "--path", &team, "--add"];
    let scanned = r.run_with(&args, &env, "").json;
    said.borrow_mut().push_str(&scanned.to_string());
    let statuses: Vec<_> = scanned["logins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| json!([l["home"], l["status"], l["account"]]))
        .collect();
    assert_eq!(
        statuses,
        [
            json!([claude, "registered", "claude-code-2"]),
            json!([team, "added", "claude-code-3"]),
        ]
    );
    let bound = r.ok(&["account", "show", "claude-code-2"]);
    assert_eq!(bound["account"]["organization_type"], "claude_max");
    assert_eq!(bound["account"]["organization"], max_org.as_str());
    let shown = r.ok(&["account", "show", "claude-code"]);
    assert_eq!(shown["account"]["copy_of"], "claude-code-2");
    let status = r.ok(&["status", "claude-code"]);
    assert_eq!(status["accounts"][0]["copy_of"], "claude-code-2");

    // Added after it, a token of that organization is said a copy at once.
    let felix = add("felix", max_token, &[]);
    assert_eq!(felix["account"]["copy_of"], "claude-code-2", "{felix}");
    assert_eq!(felix["account"]["identity"], max_org.as_str());
    // A team's organization is several people's seats: no copies, of the
    // login or of each other.
    let jp = add("theplant-jp", team_token, &[]);
    let plant = add("theplant", team_token, &[]);
    assert_eq!(jp["account"]["identity"], plant["account"]["identity"]);
    assert_ne!(jp["account"]["identity"], max_org.as_str());
    let other = add("other", "sk-ant-oat01-somewhere-SECRET", &[]);
    assert_ne!(other["account"]["identity"], max_org.as_str());
    let all = copy_of();
    for (name, copy) in [
        ("claude-code", json!("claude-code-2")),
        ("claude-code-2", Value::Null),
        ("claude-code-3", Value::Null),
        ("felix", json!("claude-code-2")),
        ("other", Value::Null),
        ("theplant", Value::Null),
        ("theplant-jp", Value::Null),
    ] {
        assert!(all.contains(&json!([name, copy])), "{name}: {all:?}");
    }

    // edit of its token asks the organization again; of another term, not.
    let max_cmd = r.kept_token("agent-account-max", max_token);
    let edited = r.ok(&["account", "edit", "theplant", "--token-command", &max_cmd]);
    assert_eq!(edited["account"]["copy_of"], "claude-code-2", "{edited}");
    let calls = r.argv().lines().count();
    let dated = r.ok(&["account", "edit", "theplant", "--expires", "2099-01-01"]);
    assert_eq!(dated["account"]["identity"], max_org.as_str());
    assert_eq!(
        r.argv().lines().count(),
        calls,
        "edit ran its token command"
    );
    // The same command given again is a new login: its token now the team's.
    let same = r.kept_token("agent-account-max", team_token);
    assert_eq!(same, max_cmd);
    let again = r.ok(&["account", "edit", "theplant", "--token-command", &same]);
    assert_eq!(again["account"]["identity"], jp["account"]["identity"]);
    assert_eq!(again["account"]["copy_of"], Value::Null, "{again}");
    // Its token command unset, it has no login, and no identity.
    let unset = r.ok(&["account", "edit", "theplant", "--unset", "token-command"]);
    assert_eq!(unset["account"]["identity"], Value::Null, "{unset}");
    r.ok(&["account", "rm", "theplant"]);
    r.ok(&["account", "rm", "felix"]);

    // A token refused its organization is added all the same, not known,
    // and said why.
    let refused = add("refused", max_token, &[("FAKE_CURL_FAULT", "unauthorized")]);
    let why = refused["identity_unknown"].as_str().unwrap();
    assert!(why.contains("HTTP 401") && why.contains("refused"), "{why}");
    assert_eq!(refused["account"]["identity"], Value::Null);
    assert_eq!(refused["account"]["copy_of"], Value::Null);
    // One answered naming no organization says its answer changed, and how to check.
    let unnamed = add("unnamed", max_token, &[("FAKE_CURL_FAULT", "unnamed")]);
    let why = unnamed["identity_unknown"].as_str().unwrap();
    assert!(
        why.contains("HTTP 200 naming no organization")
            && why.contains("truefit contract --real claude-code-organization"),
        "{why}"
    );
    r.ok(&["account", "rm", "refused"]);
    r.ok(&["account", "rm", "unnamed"]);

    // pick passes over the copy while its account is on here
    // (stablehand#32); accounts of another or no known identity are
    // judged as before.
    let pick = |on: &str| r.ok(&["pick", "--engine", "claude-code", "--machine", on]);
    assert_eq!(pick(here)["account"], "claude-code-2");
    let lifts = "2099-01-01T00:00:00Z";
    let limit = ["limit", "claude-code-2", "--resets-at", lifts];
    r.ok(&limit);
    for name in ["claude-code-3", "other", "theplant-jp"] {
        r.ok(&["off", name, "--reason", "a test"]);
    }
    let none = pick(here);
    let why: Vec<_> = none["why"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| json!([p["account"], p["reason"]]))
        .collect();
    assert_eq!(
        why,
        [
            json!(["claude-code", "copy"]),
            json!(["claude-code-2", "limit"]),
            json!(["claude-code-3", "off"]),
            json!(["other", "off"]),
            json!(["theplant-jp", "off"]),
        ],
        "{none}"
    );
    let copy = none["why"][0]["why"].as_str().unwrap();
    assert!(copy.contains("a copy of claude-code-2"), "{copy}");
    r.ok(&["on", "other"]);
    assert_eq!(pick(here)["account"], "other");
    r.ok(&["off", "other", "--reason", "a test"]);
    // Its account bound to another machine, or off, the copy is picked.
    assert_eq!(pick("elsewhere")["account"], "claude-code");
    r.ok(&["off", "claude-code-2", "--reason", "a copy's account"]);
    assert_eq!(pick(here)["account"], "claude-code");

    let register = std::fs::read(r.dir.join("stablehand.db")).unwrap();
    let said = format!("{}{}", said.borrow(), r.stderr());
    for secret in [
        "ORG-MAX-SECRET",
        "ORG-TEAM-SECRET",
        "UUID-FELIX-SECRET",
        "UUID-WORK-SECRET",
        "somewhere-SECRET",
        "00000000-0000-4000-8000-000000000000",
    ] {
        assert!(!said.contains(secret), "{secret} said");
        assert!(
            !register
                .windows(secret.len())
                .any(|w| w == secret.as_bytes()),
            "{secret} kept"
        );
    }
}
