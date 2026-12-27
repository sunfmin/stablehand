//! Logins held by the engine in the system keychain. Ask the CLI for
//! status only. Never export a credential or invent a login file.
use crate::account::{Account, Engine};
use crate::bounded::{self, Ran};
use serde_json::Value;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Never attribute a desktop login to an arbitrary scan path. Require a
/// local profile as well, so an empty home stays empty during a scan.
pub fn candidate(engine: Engine, home: &Path) -> bool {
    let Some(user) = std::env::var_os("HOME").filter(|v| !v.is_empty()) else {
        return false;
    };
    let marker = match engine {
        Engine::ClaudeCode => ".claude.json",
        Engine::Agy => ".gemini/antigravity-cli/installation_id",
        _ => return false,
    };
    let user = Path::new(&user);
    user.join(marker).is_file() && crate::scan::same(home, &user.join(engine.login().default_home))
}

/// A file takes precedence. This check is local and safe for a status bar
/// refresh, which must never launch an engine to discover a login.
pub fn only(a: &Account) -> bool {
    a.machine.is_some()
        && a.home.as_deref().is_some_and(|home| {
            let home = Path::new(home);
            candidate(a.engine, home) && !home.join(a.engine.login().file).is_file()
        })
}

/// Probe and start in the same environment. Even an explicit
/// CLAUDE_CONFIG_DIR=$HOME/.claude selects a different Keychain entry.
pub fn prepare(child: &mut Command, engine: Engine) {
    let vars: &[&str] = match engine {
        Engine::ClaudeCode => &[
            "CLAUDE_CONFIG_DIR",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "ANTHROPIC_AUTH_TOKEN",
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_BASE_URL",
        ],
        Engine::Agy => &["AGY_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY"],
        _ => &[],
    };
    for key in vars {
        child.env_remove(key);
    }
}

fn probe(engine: Engine, args: &[&str]) -> Option<String> {
    let mut command = Command::new(engine.start()[0]);
    prepare(&mut command, engine);
    command
        .args(args)
        .current_dir(std::env::var_os("HOME")?)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    let Ran::Exited(Some(0), bytes) = bounded::run(command, Duration::from_secs(5)).ok()? else {
        return None;
    };
    String::from_utf8(bytes).ok()
}

/// The account id itself is in the local profile. Verify its organization
/// and email against the current CLI login before using those saved fields.
pub fn claude_matches(profile: &Value) -> bool {
    let Some(status) = probe(Engine::ClaudeCode, &["auth", "status", "--json"])
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
    else {
        return false;
    };
    status["loggedIn"] == true
        && status["authMethod"] == "claude.ai"
        && status["orgId"] == profile["organizationUuid"]
        && status["email"]
            .as_str()
            .is_some_and(|email| address(email) && profile["emailAddress"] == email)
}

/// Only a Google subscription has the quota agy's reader uses.
pub fn agy_identity() -> Option<String> {
    let status = probe(Engine::Agy, &["login", "--status"])?;
    let status = status.trim();
    let email = status
        .strip_suffix('.')
        .unwrap_or(status)
        .strip_prefix("Signed in as ")?
        .strip_suffix(" (Google OAuth)")?;
    address(email).then(|| format!("agy:{email}"))
}

fn address(email: &str) -> bool {
    let Some((user, domain)) = email.split_once('@') else {
        return false;
    };
    !user.is_empty()
        && !domain.is_empty()
        && !domain.contains('@')
        && !email.contains(char::is_whitespace)
}
