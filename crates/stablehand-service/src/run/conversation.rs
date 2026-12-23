//! A turn is the smallest unit the two CLIs let a caller start and wait
//! for. Handoff happens only after a terminal failure and process exit.
use super::{bad, hand_login, start};
use crate::{Account, Engine, Refused, Store, group, login, now, time, usage};
use serde_json::{Value, json};
use std::io::{self, BufRead, BufReader, IsTerminal, Write};
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

const CONTINUE: &str = "Continue the interrupted task from this conversation's last saved step. Check existing results first. Do not repeat completed commands or other side effects. If a result is uncertain, stop and ask.";
pub(super) struct Conversation {
    pub engine: Engine,
    pub label: String,
    pub line: Vec<String>,
    pub model: Option<String>,
    pub pin: Option<String>,
    pub id: Option<String>,
}

impl Conversation {
    pub fn chat(&mut self, store: &Store) -> Result<ExitCode, Refused> {
        if self.id.as_deref().is_some_and(|id| !valid_id(id)) {
            return Err(bad("--resume requires the exact conversation UUID"));
        }
        let input = io::stdin();
        let terminal = input.is_terminal();
        let mut lines = input.lock().lines();
        eprintln!(
            "stablehand: {} group {} · session {}",
            self.engine.name(),
            self.label,
            std::process::id()
        );
        let mut current = None;
        let mut pending = None;
        loop {
            if terminal {
                eprint!("> ");
            }
            let Some(line) = lines.next() else { break };
            let line = line.map_err(|e| e.to_string())?;
            match line.trim() {
                "" => continue,
                "/quit" => break,
                "/auto" => self.pin = None,
                s if s.starts_with("/switch ") => {
                    let name = s[8..].trim();
                    group::member(store, self.engine, &self.label, name)?;
                    self.pin = Some(name.to_owned());
                }
                _ if pending.is_some() => {
                    eprintln!("stablehand: choose /auto, /switch NAME or /quit first");
                    continue;
                }
                _ => pending = Some(line),
            }
            while let Some(message) = &pending {
                let Some(a) = self.choose(store, current.as_deref())? else {
                    if !terminal {
                        return Ok(ExitCode::FAILURE);
                    }
                    break;
                };
                store.current(&a.name, now()?)?;
                current = Some(a.name.clone());
                eprintln!("stablehand: {} on {}", self.engine.name(), a.name);
                match self.turn(&a, message)? {
                    Turn::Complete => pending = None,
                    Turn::Limit(reset) => {
                        let at = now()?;
                        // The CLI often omits the reset. Ask the existing reader
                        // under its normal cooldown, then book the observed limit
                        // last so a stale reading cannot undo it.
                        let mut reset = reset.filter(|t| *t > at);
                        if reset.is_none() {
                            usage::read(store, std::slice::from_ref(&a), at, false)?;
                            let (s, _) = usage::judged(store, &a, self.model.as_deref(), at)?;
                            reset = s
                                .windows
                                .iter()
                                .filter(|w| w.used_percent == Some(100.0))
                                .filter_map(|w| w.resets_at)
                                .filter(|t| *t > at)
                                .max();
                        }
                        usage::limit(store, &a, None, reset.map(time::utc), at)?;
                        eprintln!("stablehand: {} reached its quota", a.name);
                        pending = Some(CONTINUE.into());
                    }
                    Turn::Failed => {
                        eprintln!(
                            "stablehand: turn failed without a confirmed quota limit. Stopped without retrying"
                        );
                        return Ok(ExitCode::FAILURE);
                    }
                }
            }
        }
        Ok(ExitCode::SUCCESS)
    }

    fn choose(&mut self, store: &Store, current: Option<&str>) -> Result<Option<Account>, Refused> {
        loop {
            if let Some(target) = store.take_switch()? {
                self.pin = Some(target);
            }
            let mut members = store.list()?;
            let at = now()?;
            if let Some(name) = self.pin.as_deref().or(current) {
                let a = group::member(store, self.engine, &self.label, name)?;
                let (status, _) = usage::judged(store, &a, self.model.as_deref(), at)?;
                let full = status.limit.is_some()
                    || status.windows.iter().any(|w| w.used_percent == Some(100.0));
                if !full
                    && !status.refused
                    && a.off.is_none()
                    && login::logged_in(&a)?
                    && crate::account::copy_on(&a, &members, &login::this_machine()?).is_none()
                {
                    return Ok(Some(a));
                }
                if self.pin.is_some() {
                    eprintln!(
                        "stablehand: pinned account {name} unavailable. Confirm with /auto or /switch NAME"
                    );
                    return Ok(None);
                }
            }
            members.retain(|a| a.engine == self.engine && a.group.as_ref() == Some(&self.label));
            let ask = usage::Ask {
                engines: vec![self.engine],
                model: self.model.clone(),
                running: Vec::new(),
                machine: None,
                stop_percent: 100,
            };
            let picked = usage::pick_now(store, &members, ask, at)?;
            if let Some(name) = picked["account"].as_str() {
                self.model = picked["model"].as_str().map(str::to_owned);
                return group::member(store, self.engine, &self.label, name).map(Some);
            }
            let Some(until) = picked["until"]
                .as_str()
                .and_then(time::parse)
                .filter(|t| *t > at)
            else {
                eprintln!(
                    "stablehand: no account available and no known reset. Check stablehand status and read, or /quit"
                );
                return Ok(None);
            };
            eprintln!(
                "stablehand: waiting until {} to recheck quota. Ctrl-C cancels.",
                time::utc(until)
            );
            while now()? < until {
                std::thread::sleep(Duration::from_secs(1));
                if let Some(name) = store.take_switch()? {
                    self.pin = Some(name);
                    break;
                }
            }
            if self.pin.is_none() {
                let due: Vec<_> = store
                    .list()?
                    .into_iter()
                    .filter(|a| {
                        a.engine == self.engine
                            && a.group.as_ref() == Some(&self.label)
                            && a.off.is_none()
                    })
                    .filter(|a| {
                        picked["why"].as_array().is_some_and(|rows| {
                            rows.iter()
                                .any(|r| r["account"] == a.name && r["until"] == picked["until"])
                        })
                    })
                    .collect();
                let read = usage::read(store, &due, now()?, true)?;
                if due.is_empty()
                    || !read["reads"]
                        .as_array()
                        .is_some_and(|rs| rs.iter().all(|r| r["outcome"] == "read"))
                {
                    eprintln!(
                        "stablehand: quota recheck failed. Check stablehand status before continuing"
                    );
                    return Ok(None);
                }
            }
        }
    }

    fn turn(&mut self, a: &Account, message: &str) -> Result<Turn, Refused> {
        let mut cmd = Command::new(&self.line[0]);
        cmd.args(&self.line[1..]);
        if let Some(model) = &self.model {
            cmd.args(["--model", model]);
        }
        hand_login(&mut cmd, a, login::credential(a)?, None)?;
        cmd.env(crate::statusline::ACCOUNT_VAR, &a.name)
            .env_remove("OPENAI_API_KEY")
            .env_remove("CODEX_API_KEY")
            .env_remove("GEMINI_API_KEY")
            .env_remove("GOOGLE_API_KEY");
        let input = if self.engine == Engine::Codex {
            cmd.args(["exec", "--json"]);
            if let Some(id) = &self.id {
                cmd.args(["resume", id]);
            }
            cmd.arg("-");
            message.to_owned()
        } else {
            cmd.args([
                "--no-server",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
            ]);
            if let Some(id) = &self.id {
                cmd.args(["--conversation", id]);
            }
            json!({"event":"user","message":{"content":message}}).to_string()
        };
        let mut child = start(cmd.stdin(Stdio::piped()).stdout(Stdio::piped()))?;
        let sent = writeln!(child.stdin.take().expect("piped"), "{input}");
        let events = BufReader::new(child.stdout.take().expect("piped"));
        let result = read_turn(a, events, &mut self.id);
        let status = child.wait();
        super::CHILD.store(0, std::sync::atomic::Ordering::SeqCst);
        for sig in super::PASSED {
            // SAFETY: restore the default handlers while no child owns the terminal.
            unsafe {
                libc::signal(sig, libc::SIG_DFL);
            }
        }
        let status = status.map_err(|e| e.to_string())?;
        sent.map_err(|e| e.to_string())?;
        let result = result?;
        if status.code().is_none() || (!status.success() && matches!(result, Turn::Complete)) {
            return Ok(Turn::Failed);
        }
        Ok(result)
    }
}

#[derive(Debug, PartialEq)]
enum Turn {
    Complete,
    Limit(Option<u64>),
    Failed,
}

/// Only the engine's terminal error can trigger a switch. Never match text
/// from an assistant message, shell command, tool result or diagnostic log.
fn failure(error: &Value, account: &Account) -> Result<Turn, Refused> {
    let message = error
        .as_str()
        .or_else(|| error["message"].as_str())
        .unwrap_or_default()
        .to_lowercase();
    if message.contains("authentication required")
        || message.contains("authentication failed")
        || message.contains("not signed in")
        || matches!(
            error["code"].as_str(),
            Some("invalid_grant" | "unauthorized")
        )
    {
        return Err(bad(format!(
            "sign in again: stablehand login {} --name {} --renew",
            account.engine.name(),
            account.name
        )));
    }
    let quota = matches!(
        error["code"].as_str(),
        Some("usage_limit_reached" | "quota_exhausted" | "usageLimitExceeded")
    ) || [
        "you've hit your usage limit",
        "you’ve hit your usage limit",
        "usage limit reached",
        "model quota exhausted",
        "individual quota reached",
        "third-party quota reached",
        "quota exceeded for model",
        "you have exhausted your capacity on this model",
    ]
    .iter()
    .any(|s| message.contains(s));
    if !quota {
        return Ok(Turn::Failed);
    }
    let reset = &error["resets_at"];
    let at = now()?;
    Ok(Turn::Limit(
        reset
            .as_u64()
            .or_else(|| reset.as_str().and_then(time::parse))
            .or_else(|| at.checked_add(reset_after(&message)?)),
    ))
}

// agy reports this as "Resets in 1d3h." or "Resets in 2h50m4s."
fn reset_after(message: &str) -> Option<u64> {
    let mut left = message
        .split_once("resets in ")?
        .1
        .split_whitespace()
        .next()?
        .trim_end_matches('.');
    let mut seconds = 0u64;
    while !left.is_empty() {
        let (n, tail) = left.split_at(left.find(|c: char| !c.is_ascii_digit())?);
        let scale = match tail.as_bytes()[0] {
            b'd' => 86400,
            b'h' => 3600,
            b'm' => 60,
            b's' => 1,
            _ => return None,
        };
        seconds = seconds.checked_add(n.parse::<u64>().ok()?.checked_mul(scale)?)?;
        left = &tail[1..];
    }
    Some(seconds)
}

fn valid_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

fn read_turn(
    account: &Account,
    events: impl BufRead,
    id: &mut Option<String>,
) -> Result<Turn, Refused> {
    let mut seen = false;
    let mut result = None;
    let mut running = std::collections::HashSet::new();
    for line in events.lines() {
        let line = line.map_err(|e| e.to_string())?;
        let Ok(v) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let (fresh, done) = match (account.engine, v["type"].as_str(), v["event"].as_str()) {
            (Engine::Codex, Some(phase @ ("item.started" | "item.completed")), _)
                if matches!(
                    v["item"]["type"].as_str(),
                    Some(
                        "command_execution"
                            | "file_change"
                            | "mcp_tool_call"
                            | "collab_tool_call"
                            | "dynamic_tool_call"
                    )
                ) =>
            {
                let key = v["item"]["id"].to_string();
                if phase == "item.started" {
                    running.insert(key);
                } else {
                    running.remove(&key);
                }
                continue;
            }
            (Engine::Agy, _, Some("step_update")) if v["step_update"]["step_type"] == "tool" => {
                let step = &v["step_update"];
                let key = step["step_index"].to_string();
                if step["state"] == "DONE" {
                    running.remove(&key);
                } else {
                    running.insert(key);
                }
                continue;
            }
            (Engine::Codex, Some("thread.started"), _) => (v["thread_id"].as_str(), None),
            (Engine::Codex, Some("item.completed"), _) if v["item"]["type"] == "agent_message" => {
                if let Some(text) = v["item"]["text"].as_str() {
                    println!("{text}");
                }
                continue;
            }
            (Engine::Codex, Some("turn.failed"), _) => (None, Some(failure(&v["error"], account)?)),
            (Engine::Codex, Some("turn.completed"), _) => (None, Some(Turn::Complete)),
            (Engine::Agy, _, Some("init")) => (v["conversation_id"].as_str(), None),
            (Engine::Agy, _, Some("result")) => {
                let r = &v["result"];
                let done = if r["status"] == "SUCCESS" {
                    if let Some(text) = r["response"].as_str() {
                        println!("{text}");
                    }
                    Turn::Complete
                } else {
                    failure(&r["error"], account)?
                };
                (r["conversation_id"].as_str(), Some(done))
            }
            _ => continue,
        };
        if let Some(fresh) = fresh {
            if id.as_ref().is_some_and(|old| old != fresh) || !valid_id(fresh) {
                return Err(bad(
                    "engine changed the conversation ID: stopped without retrying",
                ));
            }
            if !seen {
                eprintln!("stablehand: conversation {fresh}");
                *id = Some(fresh.to_owned());
                seen = true;
            }
        }
        if done.is_some() {
            result = done;
        }
    }
    if !running.is_empty() && matches!(result, Some(Turn::Limit(_))) {
        return Err(bad(
            "a tool did not report completion: inspect its result before resuming",
        ));
    }
    result
        .filter(|_| seen)
        .ok_or_else(|| bad("missing conversation ID or terminal event: stopped without retrying"))
}
