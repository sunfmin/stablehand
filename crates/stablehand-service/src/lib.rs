//! The effect crate of stablehand: one home for agent engine accounts, their
//! logins and their usage windows (README.md, docs/adr/0001). It opens the
//! register and the books, runs the engines and their CLIs, and answers each
//! command through `handle`; the binary crate parses and prints.
mod account;
mod books;
mod bounded;
mod command;
mod curl;
mod group;
mod login;
mod order;
mod pick;
mod readers;
mod refusal;
mod run;
mod scan;
mod statusline;
mod store;
use stablehand_core::time;
mod usage;
// build.rs runs it to stamp the version; compiled here too, for its tests.
#[cfg_attr(not(test), allow(dead_code))]
mod version;

use account::{Account, Change, Engine, Off};
use login::Credential;
pub use refusal::{Code, Refused};
use serde_json::{Value, json};
pub use stablehand_core::request::Request;
use stablehand_core::request::{AccountCmd, CommandCmd, OrderCmd, Register};
use std::process::ExitCode;
use store::Store;

agent_help::binary!("stablehand");

/// This build's version, as build.rs stamps it (src/version.rs).
pub const VERSION: &str = env!("STABLEHAND_VERSION");

/// The manual's constants that the effect crate owns, by the name its doc
/// comments give them (`{const:NAME}`).
pub fn constants() -> Vec<(&'static str, String)> {
    vec![
        ("EXIT_USAGE", Code::Usage.exit().to_string()),
        ("ENGINES", engines_help()),
        ("PROGRAMS", command::programs()),
        ("TOKEN_COMMANDS", login::TOKEN_COMMANDS.to_string()),
        ("DEFAULT_HOMES", default_homes()),
        ("IDENTITIES", scan::IDENTITIES.to_string()),
        ("TOKEN_COMMAND_SECS", login::TOKEN_COMMAND_SECS.to_string()),
        ("ACCOUNT_VAR", statusline::ACCOUNT_VAR.to_string()),
    ]
}

/// What `handle` answers: the text to print, a refusal, or the exit of a
/// command that has written its own answer (a child's run, the status line).
pub enum Answer {
    Text(String),
    Refused(Refused),
    Exit(ExitCode),
}

impl From<Result<String, Refused>> for Answer {
    fn from(result: Result<String, Refused>) -> Self {
        result.map_or_else(Answer::Refused, Answer::Text)
    }
}

/// Answers one command: reads the world, asks the pure modules, and acts.
pub fn handle(request: Request) -> Answer {
    match request {
        Request::Credential { name, json } => credential(&name, json).into(),
        Request::Run(asked) => match now()
            .map_err(Refused::from)
            .and_then(|now| run::run(asked, now))
        {
            Ok(code) => Answer::Exit(code),
            Err(r) => Answer::Refused(r),
        },
        Request::Statusline { account, then } => {
            Answer::Exit(statusline::run(account, then.as_deref()))
        }
        Request::Register(cmd) => run(cmd).map(|v| format!("{v}\n")).into(),
    }
}

/// Each engine's login, as `stablehand credential --help`, `stablehand account add --help` and `stablehand account show --help` list it.
fn engines_help() -> String {
    let lines = <Engine as clap::ValueEnum>::value_variants()
        .iter()
        .map(|e| {
            let l = e.login();
            let token = l
                .token
                .map_or("none made".into(), |t| format!("made by `{}`", t.join(" ")));
            format!(
                "- {}: bound, logged in by `{}` with {} its home; portable token {token}, in {}; login file `{}`",
                e.name(),
                l.bound.join(" "),
                l.home_var,
                l.token_var.unwrap_or("none: bound only"),
                l.file
            )
        });
    lines.collect::<Vec<_>>().join("\n")
}

/// Each engine's default home, as `stablehand account scan --help` lists it.
fn default_homes() -> String {
    let homes = <Engine as clap::ValueEnum>::value_variants()
        .iter()
        .map(|e| {
            let home = e.login().default_home;
            let home = if home.is_empty() {
                "~".into()
            } else {
                format!("~/{home}")
            };
            format!("{} `{home}`", e.name())
        });
    homes.collect::<Vec<_>>().join(", ")
}

/// `credential`'s answer: a portable login's token as an `export NAME='value'`
/// line, the value one shell word whatever it holds (the text of factorium's
/// secrets file, factorium_harness::secrets_file), or with `json` as
/// {"name", "login", "env": {NAME: value}}; a bound login's files as
/// {"name", "login", "files": [{"path", "as"}]}.
fn credential(name: &str, json: bool) -> Result<String, Refused> {
    let a = kept(&Store::open()?, name)?;
    let answer = |key: &str, value: Value| {
        let mut answer = json!({ "name": a.name, "login": a.login() });
        answer[key] = value;
        format!("{answer}\n")
    };
    Ok(match login::credential(&a)? {
        Credential::Token { var, token } if !json => {
            format!("export {var}='{}'\n", token.replace('\'', "'\\''"))
        }
        Credential::Token { var, token } => answer("env", json!({ var: token })),
        Credential::Files(files) => answer("files", json!(files)),
    })
}

/// An account's terms refused, each fault with its fix.
fn faults(f: Vec<String>) -> Refused {
    Refused::new(Code::BadTerms, f.join("; "))
}

/// `a` as answered beside the accounts kept.
fn shown(store: &Store, a: &Account) -> Result<Value, Refused> {
    Ok(json!({ "account": a.shown(&store.list()?) }))
}

fn now() -> Result<u64, String> {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map(|d| d.as_secs()).map_err(|e| e.to_string())
}

/// `answer` of `add` or `edit` with why the identity of the login it was
/// given was not read ([`scan::new_login`]), or null.
fn with_unknown(mut answer: Value, unknown: Option<String>) -> Result<Value, Refused> {
    answer["identity_unknown"] = json!(unknown);
    Ok(answer)
}

/// `a` as `show` answers it: with whether it is logged in.
fn with_status(store: &Store, a: &Account) -> Result<Value, Refused> {
    let today = (now()? / 86_400) as i64;
    let mut v = serde_json::to_value(account::status(a, login::logged_in(a)?, today))
        .map_err(|e| e.to_string())?;
    v["account"] = json!(a.shown(&store.list()?));
    v["login_file"] = json!(login::login_file(a)?);
    Ok(v)
}

/// The account `name`, or the refusal that says how to find one.
fn kept(store: &Store, name: &str) -> Result<Account, Refused> {
    store.get(name)?.ok_or_else(|| {
        Refused::new(Code::NoAccount, format!(
            "no account `{name}`: `stablehand account list` names those kept; add it with `stablehand account add {name} --engine <engine>`"
        ))
    })
}

fn run(cmd: Register) -> Result<Value, Refused> {
    let store = Store::open()?;
    match cmd {
        Register::Login(args) => group::enroll(&store, args),
        Register::Default(args) => group::preference(&store, args),
        Register::Switch(args) => group::switch(&store, args),
        Register::Account { cmd } => match cmd {
            AccountCmd::Add {
                name,
                engine,
                terms,
            } => {
                let mut a = account::new(
                    &name,
                    engine,
                    Change {
                        terms,
                        ..Change::default()
                    },
                )
                .map_err(faults)?;
                let unknown = scan::new_login(&mut a);
                if !store.insert(&a)? {
                    return Err(Refused::new(
                        Code::NameTaken,
                        format!(
                            "account `{name}` is already kept: change it with `stablehand account edit {name} …`, or remove it first with `stablehand account rm {name}`"
                        ),
                    ));
                }
                with_unknown(shown(&store, &a)?, unknown)
            }
            AccountCmd::List => {
                let all = store.list()?;
                let shown: Vec<_> = all.iter().map(|a| a.shown(&all)).collect();
                Ok(json!({ "accounts": shown }))
            }
            AccountCmd::Show { name } => with_status(&store, &kept(&store, &name)?),
            AccountCmd::Edit {
                name,
                engine,
                terms,
                unset,
            } => {
                let given_command = terms.token_command.is_some();
                let was = kept(&store, &name)?;
                let mut a = account::apply(
                    &was,
                    Change {
                        engine,
                        terms,
                        unset,
                    },
                )
                .map_err(faults)?;
                // A login given or changed: its identity read again.
                let login_of = |a: &Account| {
                    (
                        a.engine,
                        a.machine.clone(),
                        a.home.clone(),
                        a.token_command.clone(),
                    )
                };
                if was.group.is_some() && login_of(&a) != login_of(&was) {
                    return Err(faults(vec!["a grouped login keeps its own home and engine: use login --renew to sign in again".into()]));
                }
                let unknown = match given_command || login_of(&a) != login_of(&was) {
                    true => scan::new_login(&mut a),
                    false => None,
                };
                // A new login: a credential its engine refused is asked again.
                let what = books::What::LoggedIn;
                let login = match given_command {
                    true => Some(books::Entry { at: now()?, what }),
                    false => None,
                };
                store.put_booking(&a, login.as_ref())?;
                with_unknown(shown(&store, &a)?, unknown)
            }
            AccountCmd::Scan { add, path } => scan::scan(&store, &path, add),
            AccountCmd::Rm { name } => {
                let removed = store.remove(&name)?;
                Ok(json!({ "name": name, "removed": removed }))
            }
        },
        Register::Off { name, reason } => {
            let mut a = kept(&store, &name)?;
            if reason.trim().is_empty() {
                let why = "--reason is empty: say why the account is off";
                return Err(Refused::new(Code::BadTerms, why));
            }
            a.off = Some(Off {
                by: std::env::var("USER").unwrap_or_else(|_| "unknown".into()),
                at: time::utc(now()?),
                reason,
            });
            store.put(&a)?;
            shown(&store, &a)
        }
        Register::On { name } => {
            let mut a = kept(&store, &name)?;
            if a.off.take().is_some() {
                store.put(&a)?;
            }
            shown(&store, &a)
        }
        Register::Read { name, now: anyway } => {
            Ok(usage::read(&store, &chosen(&store, name)?, now()?, anyway)?)
        }
        Register::Limit {
            name,
            window,
            resets_at,
        } => usage::limit(&store, &kept(&store, &name)?, window, resets_at, now()?),
        Register::Status { name } => Ok(usage::status(&store, &chosen(&store, name)?, now()?)?),
        Register::Pick {
            engine,
            model,
            running,
            machine,
            stop_percent,
        } => {
            let all = store.list()?;
            if let Some((name, _)) = running
                .iter()
                .find(|(n, _)| !all.iter().any(|a| &a.name == n))
            {
                kept(&store, name)?;
            }
            let ask = usage::Ask {
                engines: engine,
                model,
                running,
                machine,
                stop_percent,
            };
            usage::pick_now(&store, &all, ask, now()?)
        }
        Register::Command { cmd } => {
            if let CommandCmd::Set { commands } = cmd {
                let bad = |f: Vec<String>| Refused::new(Code::BadCommand, f.join("; "));
                let given = command::parse(&commands).map_err(bad)?;
                store.set_commands(&command::merged(store.commands()?, given))?;
            }
            let shown: serde_json::Map<String, Value> = store
                .commands()?
                .into_iter()
                .map(|(e, words)| (e.name(), json!(shell_words::join(&words))))
                .collect();
            Ok(json!({ "commands": shown }))
        }
        Register::Order { cmd } => {
            if let OrderCmd::Set { ranks } = cmd {
                let bad = |f: Vec<String>| Refused::new(Code::BadOrder, f.join("; "));
                let agy_models = || readers::agy::models(&agy_home(&store).map_err(|r| r.text)?);
                let order = order::parse(&ranks, agy_models).map_err(bad)?;
                store.set_order(&order)?;
            }
            Ok(json!({ "order": store.order()? }))
        }
    }
}

/// Where `agy models` runs: the home of the first agy account bound to this
/// machine, else the user's own.
fn agy_home(store: &Store) -> Result<String, Refused> {
    let here = login::this_machine()?;
    let home = store
        .list()?
        .into_iter()
        .find(|a| a.engine == Engine::Agy && a.machine.as_deref() == Some(here.as_str()))
        .and_then(|a| a.home);
    Ok(home.unwrap_or_else(|| std::env::var("HOME").unwrap_or_default()))
}

/// The account `name`, or every account where none is named.
fn chosen(store: &Store, name: Option<String>) -> Result<Vec<Account>, Refused> {
    match name {
        Some(name) => kept(store, &name).map(|a| vec![a]),
        None => Ok(store.list()?),
    }
}
