//! What an account is and which of its terms may be kept: the register's
//! decisions, with no I/O. The store keeps what these functions accept; the
//! command line hands them what the person typed.
use serde::Serialize;
pub use stablehand_core::engine::Engine;
pub use stablehand_core::request::{Field, Terms};

/// Who switched an account off, when (UTC, RFC 3339) and why
/// (GLOSSARY.md "Off").
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Off {
    pub by: String,
    pub at: String,
    pub reason: String,
}

/// One account as the register keeps it (GLOSSARY.md "Account", "Login").
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Account {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub engine: Engine,
    /// The machine its bound login lives on; none: its login is portable.
    pub machine: Option<String>,
    /// When its portable token expires, `YYYY-MM-DD`.
    pub expires: Option<String>,
    /// Its bound login's home on `machine`.
    pub home: Option<String>,
    pub off: Option<Off>,
    /// The command whose first line printed is its portable login's token
    /// (`optokens get …`): the token stays where the person keeps it, and
    /// stablehand keeps only how to read it (docs/adr/0001).
    pub token_command: Option<String>,
    /// The hash of the identity its login holds (the identity itself is
    /// kept nowhere): a bound login's as `account scan` read it in its
    /// home, which tells by it which login found later is this account's;
    /// a portable claude-code token's its organization's, asked by
    /// `account add` or `account edit` of the token.
    pub identity: Option<String>,
    /// A bound claude-code login's organization, beside its identity: the
    /// hash of its `organizationUuid`, which a token of it names
    /// ([`copy_of`]), and its `organizationType`.
    pub organization: Option<String>,
    pub organization_type: Option<String>,
}

/// Whether a Claude organization of type `kind` is one person's, so its
/// subscription: `claude_max`, `claude_pro`. A team's is several people's,
/// each with a seat of their own.
pub fn personal(kind: Option<&str>) -> bool {
    matches!(kind, Some("claude_max" | "claude_pro"))
}

/// The account of `kept` that `a` is a copy of (GLOSSARY.md "Identity"):
/// for a bound login, the first other bound one of its identity, of any
/// engine (pi and codex on one ChatGPT account); for a
/// portable token, the bound login whose personal organization it names.
/// Two tokens of one organization are no copies: it may be a team's.
pub fn copy_of<'a>(a: &Account, kept: &'a [Account]) -> Option<&'a str> {
    kept.iter().find(|b| copies(a, b)).map(|b| b.name.as_str())
}

/// The kept account `a` is a copy of ([`copy_of`]) that is on at
/// `machine`: not off, and its login bound there. No session starts on a
/// copy while one is (GLOSSARY.md "Pick"); with none, it is picked as any
/// account, and of three copies the next gives way to none.
pub fn copy_on<'a>(a: &Account, kept: &'a [Account], machine: &str) -> Option<&'a str> {
    let on = |b: &Account| b.off.is_none() && b.machine.as_deref() == Some(machine);
    kept.iter()
        .find(|b| on(b) && copies(a, b))
        .map(|b| b.name.as_str())
}

/// Whether `a` is a copy of `b` ([`copy_of`]).
fn copies(a: &Account, b: &Account) -> bool {
    let Some(id) = a.identity.as_deref() else {
        return false;
    };
    let bound = b.machine.is_some() && b.name != a.name;
    bound
        && match a.machine {
            Some(_) => b.identity.as_deref() == Some(id) && b.name < a.name,
            None => {
                b.organization.as_deref() == Some(id) && personal(b.organization_type.as_deref())
            }
        }
}

/// An account as every command answers it: its terms, and its login
/// (`portable` or `bound`) said outright.
#[derive(Serialize)]
pub struct Shown<'a> {
    #[serde(flatten)]
    account: &'a Account,
    login: &'static str,
    /// The kept account it is a copy of ([`copy_of`]).
    copy_of: Option<&'a str>,
}

impl Account {
    /// It as answered beside the accounts `kept`.
    pub fn shown<'a>(&'a self, kept: &'a [Account]) -> Shown<'a> {
        Shown {
            account: self,
            login: self.login(),
            copy_of: copy_of(self, kept),
        }
    }

    /// Its login's kind: `bound` to a machine, or `portable`.
    pub fn login(&self) -> &'static str {
        if self.machine.is_some() {
            "bound"
        } else {
            "portable"
        }
    }
}

/// What the person asked to change of an account (`add` gives all of it,
/// `edit` some); `unset` names the terms to clear.
#[derive(Debug, Default)]
pub struct Change {
    pub engine: Option<Engine>,
    pub terms: Terms,
    pub unset: Vec<Field>,
}

/// A new account `name` of `engine` with `change`'s terms, or every fault at once.
pub fn new(name: &str, engine: Engine, change: Change) -> Result<Account, Vec<String>> {
    let blank = Account {
        name: name.into(),
        engine,
        machine: None,
        expires: None,
        home: None,
        off: None,
        token_command: None,
        identity: None,
        organization: None,
        organization_type: None,
        group: None,
    };
    let named = check_name(name);
    match (apply(&blank, change), named) {
        (Ok(a), Ok(())) => Ok(a),
        (Ok(_), Err(f)) => Err(vec![f]),
        (Err(faults), Ok(())) => Err(faults),
        (Err(faults), Err(f)) => Err([vec![f], faults].concat()),
    }
}

/// `account` with `change` applied, or every fault at once; `account` is
/// left as it was either way.
pub fn apply(account: &Account, change: Change) -> Result<Account, Vec<String>> {
    let mut faults = Vec::new();
    let mut next = account.clone();
    if let Some(engine) = change.engine {
        next.engine = engine;
    }
    if let Some(machine) = change.terms.machine {
        if machine.trim().is_empty() {
            faults.push(
                "--machine is empty: name the host, or `--unset machine` for a portable login"
                    .into(),
            );
        }
        next.machine = Some(machine);
    }
    if let Some(expires) = change.terms.expires {
        if let Err(f) = check_date(&expires) {
            faults.push(f);
        }
        next.expires = Some(expires);
    }
    if let Some(home) = change.terms.home {
        if home.trim().is_empty() {
            faults.push("--home is empty: give the bound login's home directory".into());
        }
        next.home = Some(home);
    }
    if let Some(command) = change.terms.token_command {
        if command.trim().is_empty() {
            faults.push("--token-command is empty: give the command that prints the token (`optokens get <entry> --field <field>`)".into());
        }
        next.token_command = Some(command);
    }
    for field in change.unset {
        match field {
            Field::Machine => next.machine = None,
            Field::Expires => next.expires = None,
            Field::Home => next.home = None,
            Field::TokenCommand => next.token_command = None,
        }
    }
    if next.machine.is_some() && next.expires.is_some() {
        faults.push("a bound login (--machine) is refreshed by its engine and has no --expires: drop --expires (`--unset expires`), or drop --machine for a portable token".into());
    }
    if next.machine.is_some() && next.token_command.is_some() {
        faults.push("a bound login (--machine) is its engine's login files in its home and has no --token-command: drop --token-command (`--unset token-command`), or drop --machine for a portable token".into());
    }
    if next.machine.is_none() && next.home.is_some() {
        faults.push("--home is a bound login's home and needs --machine: give the machine it is on, or drop --home (`--unset home`)".into());
    }
    if faults.is_empty() {
        Ok(next)
    } else {
        Err(faults)
    }
}

/// A name as the person gives it: letters, digits, `-`, `_`, `.`, so it is
/// one word on any command line.
pub fn check_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "account name `{name}` is not one word: use letters, digits, `-`, `_` or `.` (claude-felix)"
        ))
    }
}

/// A calendar date, `YYYY-MM-DD`.
pub fn check_date(s: &str) -> Result<(), String> {
    crate::time::day(s)
        .map(|_| ())
        .ok_or_else(|| format!("`{s}` is not a date: give --expires as YYYY-MM-DD (2027-01-31)"))
}

/// How many days before a portable token expires it is warned of.
pub const WARN_DAYS: i64 = 30;

/// Whether an account is logged in, and for a portable token with an
/// expiry, the days it has left and a warning from `WARN_DAYS` ahead.
#[derive(Debug, PartialEq, Serialize)]
pub struct Status {
    pub logged_in: bool,
    pub days_left: Option<i64>,
    pub warning: Option<String>,
}

/// `account`'s status on day `today` (days since 1970-01-01), `logged_in` as
/// [`crate::login::logged_in`] says.
pub fn status(account: &Account, logged_in: bool, today: i64) -> Status {
    let expires = account.expires.as_deref();
    let days_left = expires.and_then(crate::time::day).map(|d| d - today);
    let renew = format!(
        "make a new token, keep it where its --token-command reads it, and `stablehand account edit {} --expires <its date>`",
        account.name
    );
    let warning = match days_left {
        Some(n) if n < 0 => Some(format!(
            "its token expired on {}: {renew}",
            expires.unwrap_or_default()
        )),
        Some(n) if n <= WARN_DAYS => Some(format!("its token expires in {n} days: {renew}")),
        _ => None,
    };
    Status {
        logged_in,
        days_left,
        warning,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_login_s_file_is_in_its_home_else_in_the_engine_s_default_home() {
        let pi = Engine::Pi.login();
        assert_eq!(
            pi.file_in(None, Path::new("/u")),
            Path::new("/u/.pi/agent/auth.json")
        );
        assert_eq!(
            pi.file_in(Some(Path::new("/h")), Path::new("/u")),
            Path::new("/h/auth.json")
        );
        assert_eq!(
            Engine::Agy.login().file_in(None, Path::new("/u")),
            Path::new("/u/.gemini/antigravity-cli/antigravity-oauth-token")
        );
    }

    #[test]
    fn a_date_is_a_real_calendar_day() {
        for good in [
            "2027-01-31",
            "2028-02-29",
            "2000-02-29",
            "2026-12-01",
            "2027-04-30",
            "2026-11-30",
        ] {
            assert_eq!(check_date(good), Ok(()), "{good}");
        }
        for bad in [
            "2027-02-29",
            "1900-02-29",
            "2027-13-01",
            "2027-00-10",
            "2027-04-31",
            "2027-01-00",
            "2027-1-31",
            "27-01-31x",
            "2027/01/31",
            "2027-01/31",
            "2027/01-31",
            "2027-+1-31",
            "",
        ] {
            let fault = check_date(bad).unwrap_err();
            assert!(fault.contains("YYYY-MM-DD"), "{bad}: {fault}");
        }
    }

    #[test]
    fn status_counts_the_days_left_and_warns_30_ahead() {
        let today = crate::time::day("2026-11-24").unwrap();
        assert_eq!(today, 1_795_516_200 / 86_400);
        let mut a = new("c", Engine::ClaudeCode, Change::default()).unwrap();
        let none = Status {
            logged_in: true,
            days_left: None,
            warning: None,
        };
        assert_eq!(status(&a, true, today), none);
        for (expires, left, warned) in [
            ("2026-12-25", 31, None),
            ("2026-12-24", 30, Some("expires in 30 days")),
            ("2026-11-24", 0, Some("expires in 0 days")),
            ("2026-11-23", -1, Some("expired on 2026-11-23")),
            ("2028-03-01", 463, None),
        ] {
            a.expires = Some(expires.into());
            let s = status(&a, false, today);
            assert_eq!((s.logged_in, s.days_left), (false, Some(left)), "{expires}");
            match (warned, s.warning) {
                (None, None) => {}
                (Some(part), Some(w)) => {
                    assert!(
                        w.contains(part) && w.contains("stablehand account edit c --expires"),
                        "{w}"
                    )
                }
                (want, got) => panic!("{expires}: {want:?} {got:?}"),
            }
        }
    }

    #[test]
    fn a_copy_gives_way_only_to_an_account_on_here() {
        let at = |name: &str, identity: &str, machine: &str| Account {
            machine: Some(machine.into()),
            identity: Some(identity.into()),
            ..new(name, Engine::ClaudeCode, Change::default()).unwrap()
        };
        let off = Some(Off {
            by: "felix".into(),
            at: "2026-11-25T02:53:00Z".into(),
            reason: "a copy".into(),
        });
        let token = Account {
            machine: None,
            ..at("claude-code", "org-max", "mini")
        };
        let max = Account {
            organization: Some("org-max".into()),
            organization_type: Some("claude_max".into()),
            ..at("claude-code-2", "login-1", "mini")
        };
        let mut kept = vec![
            token,
            max,
            at("c-a", "login-2", "mini"),
            at("c-b", "login-2", "mini"),
            at("c-c", "login-2", "mini"),
            at("far", "login-3", "studio"),
            at("near", "login-3", "mini"),
            at("other", "login-4", "mini"),
            Account {
                identity: None,
                ..at("unknown", "", "mini")
            },
        ];
        let on = |kept: &[Account]| -> Vec<Option<String>> {
            kept.iter()
                .map(|a| copy_on(a, kept, "mini").map(str::to_string))
                .collect()
        };
        let s = |n: &str| Some(n.to_string());
        assert_eq!(
            on(&kept),
            [
                s("claude-code-2"),
                None,
                None,
                s("c-a"),
                s("c-a"),
                None,
                None,
                None,
                None
            ]
        );
        // Its account off, a copy is picked as any account; of three, the
        // next gives way to none and the last to it.
        kept[1].off = off.clone();
        kept[2].off = off;
        assert_eq!(
            on(&kept),
            [None, None, None, None, s("c-b"), None, None, None, None]
        );
        // Elsewhere, its account is not on here.
        assert_eq!(copy_on(&kept[0], &kept, "studio"), None);
    }
    #[test]
    fn an_account_whose_identity_is_another_s_names_it() {
        let bound = |name: &str, identity: &str| Account {
            machine: Some("mini".into()),
            identity: Some(identity.into()),
            ..new(name, Engine::ClaudeCode, Change::default()).unwrap()
        };
        let token = |name: &str, identity: &str| Account {
            machine: None,
            ..bound(name, identity)
        };
        let max = Account {
            organization: Some("org-max".into()),
            organization_type: Some("claude_max".into()),
            ..bound("claude-code-2", "login-1")
        };
        let team = Account {
            organization: Some("org-team".into()),
            organization_type: Some("claude_team".into()),
            ..bound("work", "login-2")
        };
        let kept = [
            token("claude-code", "org-max"),
            max,
            token("theplant", "org-team"),
            token("theplant-2", "org-team"),
            bound("work-copy", "login-2"),
            team,
            token("alone", "org-other"),
            Account {
                engine: Engine::Codex,
                ..bound("codex", "chatgpt")
            },
            Account {
                engine: Engine::Pi,
                ..bound("pi", "chatgpt")
            },
            // A token is never the account a login is a copy of.
            token("a-token", "login-3"),
            bound("z-login", "login-3"),
        ];
        let of: Vec<_> = kept.iter().map(|a| copy_of(a, &kept)).collect();
        assert_eq!(
            of,
            [
                Some("claude-code-2"),
                None,
                None,
                None,
                Some("work"),
                None,
                None,
                None,
                Some("codex"),
                None,
                None,
            ]
        );
        assert!(personal(Some("claude_pro")) && !personal(Some("claude_team")) && !personal(None));
    }
}
