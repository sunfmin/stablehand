//! Where an account's login is, as stablehand finds it (docs/adr/0001
//! "stablehand runs no login and keeps no secret"): a bound login is its
//! engine's login file or a confirmed native login, a portable one's token is what the
//! command it names prints. stablehand runs no engine's login and writes no
//! token: the person logs the engine in by the engine itself, and keeps a
//! token where they keep secrets.
use crate::account::Account;
use crate::bounded::{self, Ran};
use crate::refusal::{Code, Refused};
use serde::Serialize;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, UNIX_EPOCH};

/// This machine's name, as `--machine` names it: `$STABLEHAND_MACHINE` (not
/// empty), else `hostname -s`.
pub fn this_machine() -> Result<String, String> {
    if let Some(m) = std::env::var("STABLEHAND_MACHINE")
        .ok()
        .filter(|m| !m.is_empty())
    {
        return Ok(m);
    }
    let out = Command::new("hostname")
        .arg("-s")
        .output()
        .map_err(|e| format!("hostname -s: {e}: set STABLEHAND_MACHINE to this machine's name"))?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Commands that print a token kept where people keep secrets, as the
/// help and each refusal for a portable account not logged in name them.
pub const TOKEN_COMMANDS: &str = "the Keychain's `security find-generic-password -s <service> -w`, 1Password's `op read op://<vault>/<item>/<field>`, or optokens' `optokens get <entry> --field <field>`";

/// The line that logs `a` in, as a fix names it: bound, its engine's own
/// login with its home variable set to the account's home, run on its
/// machine; portable, the `account edit` that names its token's command.
pub fn login_line(a: &Account) -> String {
    let login = a.engine.login();
    let Some(machine) = &a.machine else {
        let make = login.token.map_or(String::new(), |t| {
            format!(
                "make a token with `{}`, keep it where you keep secrets, then ",
                t.join(" ")
            )
        });
        return format!(
            "{make}`stablehand account edit {} --token-command '<cmd>'`, <cmd> printing the token: {TOKEN_COMMANDS}",
            a.name
        );
    };
    let cmd = login.bound.join(" ");
    let line = match &a.home {
        Some(home) if !crate::native::only(a) => format!("{}={home} {cmd}", login.home_var),
        _ => cmd,
    };
    format!("`{line}` on {machine}")
}

/// Whether `a` is logged in: a bound login when its home on this machine
/// holds its engine's login file ([`login_file`]) or its CLI confirms the
/// native login, a portable one when its
/// token command answers a token ([`token`]).
pub fn logged_in(a: &Account) -> Result<bool, String> {
    Ok(not_logged_in(a)?.is_none())
}

/// Why `a` is not logged in ([`logged_in`]), as a pick passing it over
/// says it; none where it is. A token command that refused with something
/// on its stderr is said so: logging in again would not help.
pub fn not_logged_in(a: &Account) -> Result<Option<String>, String> {
    let log_in = || format!("not logged in: log it in with {}", login_line(a));
    if a.machine.is_some() {
        return Ok((login_file(a)?.is_none() && !crate::scan::native_login(a)).then(log_in));
    }
    Ok(match ask(a) {
        Ok(_) => None,
        Err(NoToken {
            said: Some(said), ..
        }) => Some(format!("not logged in: {said}: {}", name_another(a))),
        Err(_) => Some(log_in()),
    })
}

/// The fix of a token command that answered no token.
fn name_another(a: &Account) -> String {
    format!(
        "run it yourself to see why, or name another with `stablehand account edit {} --token-command '<cmd>'`",
        a.name
    )
}

/// A bound login's file, as its engine's login wrote it in its home.
#[derive(Debug, Serialize)]
pub struct LoginFile {
    pub path: String,
    /// When it was last written (UTC, RFC 3339): when the account logged in.
    pub written_at: String,
    #[serde(skip)]
    pub written: u64,
}

/// The engine's login file in `a`'s home, where `a` is bound to this machine
/// and its home holds one: only looked at, never written.
pub fn login_file(a: &Account) -> Result<Option<LoginFile>, String> {
    let (Some(machine), Some(home)) = (&a.machine, &a.home) else {
        return Ok(None);
    };
    if &this_machine()? != machine {
        return Ok(None);
    }
    let path = in_home(a, home);
    let Some(written) = written(&path) else {
        return Ok(None);
    };
    Ok(Some(LoginFile {
        path: path.display().to_string(),
        written_at: crate::time::utc(written),
        written,
    }))
}

/// When the file at `path` was last written, in seconds since 1970, where
/// it is a file.
pub fn written(path: &Path) -> Option<u64> {
    let m = std::fs::metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file)?;
    let at = m.modified().ok()?.duration_since(UNIX_EPOCH);
    Some(at.map_or(0, |d| d.as_secs()))
}

/// Where `a`'s engine's login file is in `home`: the one list of login
/// files ([`stablehand_core::engine::Login::file`]), read by [`login_file`] and
/// [`credential`] alike.
fn in_home(a: &Account, home: &str) -> std::path::PathBuf {
    Path::new(home).join(a.engine.login().file)
}

/// How long a token command may run, in seconds:
/// `$STABLEHAND_TOKEN_COMMAND_SECS`, else this.
pub const TOKEN_COMMAND_SECS: u64 = 20;

fn token_bound() -> Duration {
    let secs = std::env::var("STABLEHAND_TOKEN_COMMAND_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(TOKEN_COMMAND_SECS);
    Duration::from_secs(secs)
}

/// `a`'s portable token: the first line its token command prints, run by
/// `sh -c` with no input, bounded by [`token_bound`] ([`bounded::run_saying`]).
/// Refused, naming the command and never what it printed: no command, one
/// that did not start, exited non-zero, printed no token or ran past the
/// bound (it is killed, and whatever it started with it). The refusal is
/// what a reader books: nothing of the command's stderr is in it.
pub fn token(a: &Account) -> Result<String, String> {
    ask(a).map_err(|no| no.booked)
}

/// Why a portable account's token command answered no token.
struct NoToken {
    /// The refusal as [`token`] answers it: no stderr in it.
    booked: String,
    /// What its stderr said, where it exited non-zero or printed no token
    /// and said something: `its token command refused: <what>` ([`said`]).
    said: Option<String>,
}

impl NoToken {
    /// The refusal as `credential` answers it: what its stderr said first.
    fn answered(self) -> String {
        match self.said {
            Some(said) => format!("{said}: {}", self.booked),
            None => self.booked,
        }
    }
}

/// `a`'s token, or why none, as [`token`] says; its stderr kept only to be
/// said in the refusal, and dropped once it answers a token.
fn ask(a: &Account) -> Result<String, NoToken> {
    let name = &a.name;
    let Some(cmd) = &a.token_command else {
        let booked = format!(
            "account `{name}` is not logged in: it names no command that prints its token: {}",
            login_line(a)
        );
        return Err(NoToken { booked, said: None });
    };
    let fault = |why: String, said: Option<String>| {
        let booked = format!(
            "account `{name}`'s token command `{cmd}` {why}: {}",
            name_another(a)
        );
        Err(NoToken { booked, said })
    };
    let mut sh = Command::new("sh");
    sh.args(["-c", cmd]).stdin(Stdio::null());
    let bound = token_bound();
    let (code, printed, stderr) = match bounded::run_saying(sh, bound) {
        Err(e) => return fault(format!("could not start ({e})"), None),
        Ok((Ran::RanPast, _)) => {
            let why = format!("ran past {}s and was stopped", bound.as_secs());
            return fault(why, None);
        }
        Ok((Ran::Exited(code, printed), stderr)) => (code, printed, stderr),
    };
    let refused = || said(&stderr);
    match code {
        Some(0) => {}
        Some(c) => return fault(format!("exited {c}"), refused()),
        None => return fault("was killed".into(), refused()),
    }
    let text = String::from_utf8_lossy(&printed);
    match text.lines().next().map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => Ok(t.to_string()),
        None => fault("printed no token on its first line".into(), refused()),
    }
}

/// What a token command's `stderr` said refusing, as `its token command
/// refused: <what>`: the `fault` of each error where it is a JSON refusal
/// (`{"error": [{"fault", "fix"}]}`, as optokens refuses), else its first
/// line that is not blank; none where it said nothing.
fn said(stderr: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(stderr);
    let faults = serde_json::from_str::<serde_json::Value>(text.trim())
        .ok()
        .and_then(|v| {
            let errors = v.get("error")?.as_array()?;
            let faults: Vec<&str> = errors
                .iter()
                .filter_map(|e| e.get("fault")?.as_str())
                .collect();
            (!faults.is_empty()).then(|| faults.join("; "))
        });
    let what = faults.or_else(|| {
        let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
        Some(line.to_string())
    })?;
    Some(format!("its token command refused: {what}"))
}

/// An account's login as a session's caller is handed it: the session's home
/// is the caller's (docs/adr/0001 "stablehand the login, the caller the
/// session").
pub enum Credential {
    /// The engine signs in from the system keychain in its default home.
    Native,
    /// A portable login: the engine's token variable and the token.
    Token { var: &'static str, token: String },
    /// A bound login: its engine's login files in the account's home, for
    /// the caller to link into the session's own home.
    Files(Vec<Link>),
}

/// One login file: where it is in the account's home, and where the
/// engine's home holds it.
#[derive(Debug, Serialize)]
pub struct Link {
    pub path: String,
    #[serde(rename = "as")]
    pub as_: &'static str,
}

/// `a`'s credential on this machine; refused `no_session`, with its fix, an
/// account no session may start on here: off, of an engine with no token
/// variable, not logged in (its token command answers none, its home holds
/// no login file), with no home, or bound to another machine.
pub fn credential(a: &Account) -> Result<Credential, Refused> {
    let no_session = |text: String| Err(Refused::new(Code::NoSession, text));
    let name = &a.name;
    if let Some(off) = &a.off {
        return no_session(format!(
            "account `{name}` is off ({} at {}: {}): start on another account, or `stablehand on {name}`",
            off.by, off.at, off.reason
        ));
    }
    let login = a.engine.login();
    let Some(machine) = &a.machine else {
        let Some(var) = login.token_var else {
            return no_session(format!(
                "{} takes no token from its environment: bind account `{name}` with `stablehand account edit {name} --machine <machine> --home <dir>`, then log it in there with `{}`",
                a.engine.name(),
                login.bound.join(" ")
            ));
        };
        return match ask(a) {
            Ok(token) => Ok(Credential::Token { var, token }),
            Err(no) => no_session(no.answered()),
        };
    };
    let Some(home) = &a.home else {
        return no_session(format!(
            "account `{name}` has no home: `stablehand account edit {name} --home <dir>`, then log it in with {}",
            login_line(a)
        ));
    };
    let here = this_machine()?;
    if &here != machine {
        return no_session(format!(
            "account `{name}` is bound to {machine} and this machine is {here} ($STABLEHAND_MACHINE, else `hostname -s`): start its session on {machine}, or on another account"
        ));
    }
    if login_file(a)?.is_none() {
        if crate::scan::native_login(a) {
            return Ok(Credential::Native);
        }
        return no_session(format!(
            "account `{name}` is not logged in: its home holds no {}: log it in with {}",
            login.file,
            login_line(a)
        ));
    }
    Ok(Credential::Files(vec![Link {
        path: in_home(a, home).display().to_string(),
        as_: login.file,
    }]))
}

#[cfg(test)]
mod tests {
    use super::said;

    #[test]
    fn a_refusal_on_stderr_is_said_by_its_faults_or_its_first_line() {
        let json = br#"{"error":[{"fault":"restricted to jp","fix":"x"},{"fault":"and more"}]}"#;
        assert_eq!(
            said(json).as_deref(),
            Some("its token command refused: restricted to jp; and more")
        );
        assert_eq!(
            said(b"\n  \nno such item\nsecond\n").as_deref(),
            Some("its token command refused: no such item")
        );
        // JSON of another shape is said as its line.
        assert_eq!(
            said(br#"{"error":"x"}"#).as_deref(),
            Some(r#"its token command refused: {"error":"x"}"#)
        );
        assert_eq!(said(b" \n\n"), None);
        assert_eq!(said(b""), None);
    }
}
