//! Named sign-ins own their credentials. Only the engine's conversation
//! directories and settings are shared, never a login or an entire home.
use crate::{Account, Change, Code, Engine, Refused, Store, account, kept, login, scan, shown};
use serde_json::{Value, json};
use stablehand_core::request::{Enroll, Preference, Switch, Terms};
use std::fs;
use std::os::unix::fs::{DirBuilderExt, symlink};
use std::path::Path;
use std::process::{Command, Stdio};

fn bad(text: impl Into<String>) -> Refused {
    Refused::new(Code::BadTerms, text)
}

fn label(s: &str) -> Result<(), Refused> {
    if matches!(s, "." | "..") || account::check_name(s).is_err() {
        return Err(bad("use a single account or group name, not a path"));
    }
    Ok(())
}

fn directory(path: &Path) -> Result<(), Refused> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
        .map_err(|e| bad(format!("creating {}: {e}", path.display())))
}

/// The allow-list is deliberately small. In particular, the engine writes
/// refreshes in its real home even when it replaces a file by rename.
fn share(engine: Engine, home: &Path, root: &Path) -> Result<(), Refused> {
    if home == root {
        return Ok(());
    }
    let (base, dirs, config): (&str, &[&str], _) = match engine {
        Engine::Codex => ("", &["sessions", "archived_sessions"], "config.toml"),
        _ => (
            ".gemini/antigravity-cli",
            &["conversations", "brain"],
            "settings.json",
        ),
    };
    let (home, root) = (home.join(base), root.join(base));
    directory(&home)?;
    directory(&root)?;
    for &name in dirs.iter().chain([&config]) {
        let (at, to) = (home.join(name), root.join(name));
        if name != config {
            directory(&to)?;
        }
        if fs::read_link(&at).ok().as_ref() != Some(&to) {
            symlink(&to, &at).map_err(|e| {
                bad(format!(
                    "cannot share {}: {e}. Keep existing histories separate and use a fresh login",
                    at.display()
                ))
            })?;
        }
    }
    Ok(())
}

pub fn enroll(store: &Store, args: Enroll) -> Result<Value, Refused> {
    let Enroll {
        engine,
        name,
        group,
        renew,
    } = args;
    if !matches!(engine, Engine::Codex | Engine::Agy) {
        return Err(bad("use login with codex or agy"));
    }
    label(&name)?;
    let existing = store.get(&name)?;
    let machine = login::this_machine()?;
    let mut a = if let Some(old) = &existing {
        if old.engine != engine
            || old.machine.as_ref() != Some(&machine)
            || old.home.is_none()
            || (old.group.is_some() && group.is_some() && old.group != group)
        {
            return Err(bad(
                "name already bound to another engine, machine or group: choose another name",
            ));
        }
        old.clone()
    } else {
        account::new(
            &name,
            engine,
            Change {
                terms: Terms {
                    machine: Some(machine),
                    ..Terms::default()
                },
                ..Change::default()
            },
        )
        .map_err(crate::faults)?
    };
    a.group = group.or(a.group);
    let base = store.profiles().join(engine.name());
    let mut root = base.join("private");
    if let Some(g) = &a.group {
        label(g)?;
        root = base.join(format!("group-{g}"));
    }
    let home = a
        .home
        .as_ref()
        .map_or_else(|| root.join("accounts").join(&name), Into::into);
    directory(&home)?;
    let home = home.canonicalize().map_err(|e| bad(e.to_string()))?;
    a.home = Some(home.display().to_string());
    if let Some(g) = &a.group {
        let shared = match store.group(engine, g)? {
            Some((root, _)) => root.into(),
            None if existing.is_some() => home.clone(),
            None => root
                .canonicalize()
                .map_err(|e| bad(e.to_string()))?
                .join("shared"),
        };
        if existing.as_ref().is_some_and(|old| old.group.is_none()) && home != shared {
            return Err(bad(
                "a registered history can only start a new group: add another account with a new name",
            ));
        }
        share(engine, &home, &shared)?;
        root = shared;
    }
    if renew || !login::logged_in(&a)? {
        let stderr = std::io::stderr();
        use std::os::fd::AsFd;
        let out = stderr
            .as_fd()
            .try_clone_to_owned()
            .map_err(|e| e.to_string())?;
        let status = Command::new(engine.start()[0])
            .arg("login")
            .env(engine.login().home_var, &home)
            .stdout(Stdio::from(out))
            .status()
            .map_err(|e| bad(format!("starting {} login: {e}", engine.name())))?;
        if !status.success() || !login::logged_in(&a)? {
            return Err(bad(
                "sign-in did not leave a login file: retry login in a terminal",
            ));
        }
    }
    a.identity = scan::login_identity(engine, &home);
    store.enroll(&a, &root.display().to_string(), existing.as_ref())?;
    shown(store, &a)
}

pub fn member(store: &Store, engine: Engine, group: &str, name: &str) -> Result<Account, Refused> {
    let a = kept(store, name)?;
    if a.engine != engine || a.group.as_deref() != Some(group) {
        return Err(bad("choose an account of this engine and group"));
    }
    Ok(a)
}

pub fn preference(store: &Store, p: Preference) -> Result<Value, Refused> {
    let (_, mut name) = store
        .group(p.engine, &p.group)?
        .ok_or_else(|| bad("unknown group: use login --group first"))?;
    if let Some(n) = &p.account {
        member(store, p.engine, &p.group, n)?;
    }
    if p.auto || p.account.is_some() {
        store.prefer(p.engine, &p.group, p.account.as_deref())?;
        name = p.account;
    }
    Ok(json!({"engine":p.engine,"group":p.group,"account":name}))
}

pub fn switch(store: &Store, s: Switch) -> Result<Value, Refused> {
    let a = kept(store, &s.account)?;
    login::credential(&a)?;
    crate::usage::live(store)?;
    let count = store.request_switch(&a, s.session, s.from.as_deref())?;
    if count == 0 {
        return Err(bad(
            "no matching managed session in this group: check its PID or --from account",
        ));
    }
    Ok(json!({"requested":count,"account":a.name}))
}
