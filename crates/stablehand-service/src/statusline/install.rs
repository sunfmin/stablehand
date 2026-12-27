//! Plan all three edits before writing any. A renderer is the installed
//! binary itself, so a refresh needs neither the checkout nor a shell script.
use super::codex::{SERVER, TOOL};
use crate::account::Engine;
use serde_json::{Value, json};
use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, value};

/// The first executable by this name. Never start an engine to detect it.
fn on_path(program: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(program))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

pub(super) fn install(compact: bool, check: bool) -> Result<Value, String> {
    let var = |key| {
        env::var_os(key)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    };
    let home = var("HOME").ok_or("set HOME to install the status line")?;
    // Keep a Homebrew symlink across upgrades. Never point a local build's
    // settings at some other stablehand that happens to be on PATH.
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let bin = on_path("stablehand")
        .filter(|p| p.is_absolute() && crate::scan::same(p, &exe))
        .unwrap_or(exe);
    let bin = bin.to_str().ok_or("install stablehand at a UTF-8 path")?;
    let mut edits = Vec::new();
    let mut targets = Vec::<PathBuf>::new();
    let mut current = Vec::new();
    let mut skipped = Vec::new();
    for engine in [Engine::Codex, Engine::ClaudeCode, Engine::Agy] {
        let login = engine.login();
        let dir = var(login.home_var).unwrap_or_else(|| home.join(login.default_home));
        let path = dir.join(match engine {
            Engine::Codex => "config.toml",
            Engine::Agy => ".gemini/antigravity-cli/settings.json",
            _ => "settings.json",
        });
        let name = engine.name();
        if !path.is_symlink() && !path.exists() && on_path(engine.start()[0]).is_none() {
            skipped.push(name);
            continue;
        }
        let path = if path.is_symlink() {
            path.canonicalize()
                .map_err(|e| format!("{}: {e}", path.display()))?
        } else {
            path
        };
        let fault = |why| format!("{}: {why}", path.display());
        if targets.iter().any(|p| crate::scan::same(p, &path)) {
            return Err(fault("give each engine a separate settings file".into()));
        }
        targets.push(path.clone());
        let before = read(&path).map_err(|e| fault(e.to_string()))?;
        let mut args = vec!["statusline", name.as_str()];
        if compact {
            args.push("--compact");
        }
        let after = if engine == Engine::Codex {
            codex(before.as_deref().unwrap_or_default(), bin, &args)
        } else {
            let cmd = format!("{} {}", shell_words::quote(bin), args.join(" "));
            settings(before.as_deref(), &cmd, engine == Engine::Agy)
        }
        .map_err(fault)?;
        if before.as_ref() == Some(&after) {
            current.push(name);
        } else {
            edits.push((name, path, before, after));
        }
    }
    let installed: Vec<_> = edits.iter().map(|e| e.0.as_str()).collect();
    if check && !edits.is_empty() {
        let flag = if compact { " --compact" } else { "" };
        return Err(format!(
            "status line differs for {}: run `stablehand statusline install{flag}`",
            installed.join(", ")
        ));
    }
    for (i, (_, path, before, after)) in edits.iter().enumerate() {
        if let Err(e) = replace(path, before.as_deref(), Some(after)) {
            let mut fault = format!("{}: {e}", path.display());
            // Leave concurrent edits intact, including during rollback.
            for (_, path, before, after) in edits[..i].iter().rev() {
                if let Err(e) = replace(path, Some(after), before.as_deref()) {
                    fault.push_str(&format!(", could not restore {}: {e}", path.display()));
                }
            }
            return Err(fault);
        }
    }
    Ok(json!({"installed": installed, "current": current, "skipped": skipped}))
}

fn read(path: &Path) -> io::Result<Option<String>> {
    match fs::File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(mut file) => {
            if !file.metadata()?.is_file() {
                return Err(io::Error::other("expected a regular settings file"));
            }
            let mut s = String::new();
            file.read_to_string(&mut s)?;
            Ok(Some(s))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Same directory, private file, no interval in which a reader sees half a
/// config. A concurrent save by the engine wins over this plan.
fn replace(path: &Path, before: Option<&str>, after: Option<&str>) -> io::Result<()> {
    let unchanged = || {
        if read(path)?.as_deref() == before {
            Ok(())
        } else {
            Err(io::Error::other(
                "settings changed during install, please retry",
            ))
        }
    };
    let Some(after) = after else {
        unchanged()?;
        return fs::remove_file(path);
    };
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension(format!("stablehand-{}.tmp", std::process::id()));
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let write = || {
        out.write_all(after.as_bytes())?;
        drop(out);
        unchanged()?;
        fs::rename(&tmp, path)
    };
    let result = write();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn settings(before: Option<&str>, command: &str, agy: bool) -> Result<String, String> {
    let mut doc: Value = serde_json::from_str(before.unwrap_or("{}")).map_err(|e| {
        format!(
            "fix invalid JSON at line {}, column {}",
            e.line(),
            e.column()
        )
    })?;
    let root = doc.as_object_mut().ok_or("expected a JSON object")?;
    let line = root.entry("statusLine").or_insert(Value::Null);
    if !line.is_object() {
        *line = json!({});
    }
    // agy omits default-valued keys on save. A matching command is enough
    // unless an explicit setting disables it or stacks two status lines.
    if let Some(original) = before
        && line["command"] == command
        && (line["type"] == "command" || agy && line.get("type").is_none())
        && (!agy
            || (line.get("enabled").is_none_or(|v| v == true)
                && line.get("stack_with_default").is_none_or(|v| v == false)))
    {
        return Ok(original.to_owned());
    }
    line["type"] = json!("command");
    line["command"] = json!(command);
    if agy {
        line["enabled"] = json!(true);
        line["stack_with_default"] = json!(false);
    }
    Ok(format!("{doc:#}\n"))
}

fn section<'a>(parent: &'a mut Item, key: &str) -> Result<&'a mut Item, String> {
    let inline = parent.is_inline_table() || key == "status_line_provider";
    let item = parent
        .as_table_like_mut()
        .unwrap()
        .entry(key)
        .or_insert_with(|| {
            if inline {
                value(InlineTable::new())
            } else {
                Item::Table(Table::new())
            }
        });
    if !item.is_table_like() {
        return Err(format!("expected a TOML table for {key}"));
    }
    Ok(item)
}

/// A real TOML editor keeps local comments, multiline arrays and unrelated
/// MCP servers. Never include a parse error's source line in a refusal.
fn codex(before: &str, bin: &str, args: &[&str]) -> Result<String, String> {
    let mut doc = before
        .parse::<DocumentMut>()
        .map_err(|_| "fix invalid TOML")?;
    let root = doc.as_item_mut();
    section(root, "features")?["tui_extensions_statusline"] = value(true);
    let tui = section(root, "tui")?;
    tui["status_line_use_colors"] = value(true);
    tui["status_line"] = value(Array::from_iter([
        "weekly-limit",
        "context-used",
        "git-branch",
        "five-hour-limit",
        "model",
    ]));
    let provider = section(tui, "status_line_provider")?;
    provider["server"] = value(SERVER);
    provider["tool"] = value(TOOL);
    let server = section(section(root, "mcp_servers")?, SERVER)?;
    if server.get("url").is_some() {
        return Err(format!(
            "rename the existing URL server `{SERVER}` before installing"
        ));
    }
    server["command"] = value(bin);
    server["args"] = value(Array::from_iter(args.iter().copied()));
    if server.get("enabled").is_some() {
        server["enabled"] = value(true);
    }
    Ok(doc.to_string())
}
