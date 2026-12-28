//! A session's command line, as `stablehand run` starts it: which engine a
//! command is, the model it names, and the line with the picked model's
//! flag added. No I/O: the engine table ([`Engine::start`],
//! [`Engine::model_flags`]) holds each engine's facts.
use crate::account::Engine;

/// The engine `run` starts on: the command's (its program's name), else
/// `--engine`'s, else `--account`'s; none: the whole order is walked.
/// Refused, with its fix: arguments given with no command, and a command,
/// `--engine` or `--account` that name different engines, or a command no
/// engine's with no `--engine`.
pub fn engine(
    command: &[String],
    flag: Option<Engine>,
    account: Option<(&str, Engine)>,
) -> Result<Option<Engine>, String> {
    let of_command = match command.first() {
        Some(first) if first.starts_with('-') => {
            return Err(format!(
                "`{}` are arguments with no command: they mean something else to each engine; name the command first, `stablehand run claude {}`",
                command.join(" "),
                command.join(" ")
            ));
        }
        Some(program) => match (Engine::of_program(program), flag) {
            (Some(e), _) => Some(e),
            (None, Some(_)) => None,
            (None, None) => {
                return Err(format!(
                    "`{program}` is no engine's program ({}): name its engine, `stablehand run --engine <engine> -- {program} …`",
                    programs()
                ));
            }
        },
        None => None,
    };
    let named = [
        of_command.map(|e| (format!("the command `{}`", command[0]), e)),
        flag.map(|e| ("--engine".to_string(), e)),
        account.map(|(name, e)| (format!("--account {name}"), e)),
    ];
    let named: Vec<_> = named.into_iter().flatten().collect();
    if let Some((what, e)) = named.iter().find(|(_, e)| *e != named[0].1) {
        return Err(format!(
            "{} is {}'s and {what} is {}'s: name one engine",
            named[0].0,
            named[0].1.name(),
            e.name()
        ));
    }
    Ok(named.first().map(|(_, e)| *e))
}

/// Each engine's program, as a refusal and `stablehand run --help` list them.
pub fn programs() -> String {
    let all = <Engine as clap::ValueEnum>::value_variants().iter();
    let each: Vec<_> = all
        .map(|e| format!("`{}` {}", e.start()[0], e.name()))
        .collect();
    each.join(", ")
}

/// The arguments that start a session of `engine` under a role, `text`, added
/// to its own instructions; none: its command line has no way to.
pub fn role_args(engine: Engine, text: &str) -> Option<[String; 2]> {
    let (flag, value) = match engine {
        Engine::ClaudeCode | Engine::Pi => ("--append-system-prompt", text.to_string()),
        Engine::Grok => ("--rules", text.to_string()),
        // Its value is TOML, whose strings are written as JSON's.
        Engine::Codex => (
            "-c",
            format!("developer_instructions={}", serde_json::json!(text)),
        ),
        Engine::Kimi | Engine::Agy | Engine::Dsh => return None,
    };
    Some([flag.to_string(), value])
}

/// The model `args` name by one of `engine`'s model flags (`--model opus`,
/// `--model=opus`, `-m opus`), where they do.
pub fn named_model(engine: Engine, args: &[String]) -> Option<String> {
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        for flag in engine.model_flags() {
            if arg == flag {
                return it.next().cloned();
            }
            if let Some(m) = arg.strip_prefix(&format!("{flag}=")) {
                return Some(m.to_string());
            }
        }
    }
    None
}

/// `command set`'s arguments, each `<engine>=<command>`: the engine and its
/// command's words, split as `sh` would (none: drop the one kept); each
/// fault, with its fix.
pub fn parse(args: &[String]) -> Result<Vec<(Engine, Vec<String>)>, Vec<String>> {
    let (kept, faults): (Vec<_>, Vec<_>) = args.iter().map(|a| kept(a)).partition(Result::is_ok);
    if faults.is_empty() {
        Ok(kept.into_iter().filter_map(Result::ok).collect())
    } else {
        Err(faults.into_iter().filter_map(Result::err).collect())
    }
}

/// One `command set` argument. Refused, with its fix: no `=`, an engine stablehand does not know, a command `sh`
/// cannot split, whose program is not the engine's (its name or a path
/// ending in it), or that names a model (the model is the pick's).
fn kept(arg: &str) -> Result<(Engine, Vec<String>), String> {
    let (name, command) = arg
        .split_once('=')
        .ok_or_else(|| format!("`{arg}` is no command: give it as <engine>=<command>, `claude-code=claude --dangerously-skip-permissions`, or <engine>= to drop one"))?;
    let engine = <Engine as clap::ValueEnum>::from_str(name.trim(), false)
        .map_err(|_| format!("no engine `{name}`: give one of {}", programs()))?;
    let words = shell_words::split(command)
        .map_err(|e| format!("{name}: sh cannot split `{command}` ({e}): close its quotes"))?;
    let Some(program) = words.first() else {
        return Ok((engine, words));
    };
    if Engine::of_program(program) != Some(engine) {
        return Err(format!(
            "{name}: `{program}` is not {name}'s program `{}` (nor a path ending in it): its command starts with its program ({})",
            engine.start()[0],
            programs()
        ));
    }
    if let Some(model) = named_model(engine, &words[1..]) {
        return Err(format!(
            "{name}: `{command}` names a model ({model}): the model is the pick's (`stablehand order set`, `run --model`); drop it from the command"
        ));
    }
    Ok((engine, words))
}

/// The kept commands after `command set`: each of `given` in place of its
/// engine's in `kept`, an empty one dropping it; by engine name.
pub fn merged(
    mut kept: Vec<(Engine, Vec<String>)>,
    given: Vec<(Engine, Vec<String>)>,
) -> Vec<(Engine, Vec<String>)> {
    for (engine, words) in given {
        kept.retain(|(e, _)| *e != engine);
        kept.extend((!words.is_empty()).then_some((engine, words)));
    }
    kept.sort_by_key(|(e, _)| e.name());
    kept
}

/// The line `run` starts, and whether `kept` (the engine's kept command,
/// empty for none) is in it: with no command, `kept`, else the engine's own
/// start line; a command of the engine's program gets `kept`'s arguments
/// right after its program, before its own, and `kept`'s program where it
/// names a bare one; a command of another program (`--engine`'s wrapper)
/// none. Then the engine's model flag and `model`, after the program, where
/// the engine takes one (the caller adds none to a line naming its own).
pub fn line(
    engine: Engine,
    command: &[String],
    kept: &[String],
    model: Option<&str>,
) -> (Vec<String>, bool) {
    let used = !kept.is_empty()
        && command
            .first()
            .is_none_or(|p| Engine::of_program(p) == Some(engine));
    let mut line: Vec<String> = match (used, command.split_first()) {
        (true, Some((program, args))) => {
            // Ringmaster supplies the permission switch itself. Codex
            // rejects two copies. Leave repeatable options and prompt
            // text after `--` alone.
            let mut line = kept.to_vec();
            for arg in args {
                if matches!(
                    (engine, arg.as_str()),
                    (Engine::Codex, "--dangerously-bypass-approvals-and-sandbox")
                        | (
                            Engine::ClaudeCode | Engine::Agy,
                            "--dangerously-skip-permissions"
                        )
                ) && kept.contains(arg)
                    && !line.iter().any(|word| word == "--")
                {
                    continue;
                }
                line.push(arg.clone());
            }
            if program.contains('/') {
                line[0] = program.clone();
            }
            line
        }
        (true, None) => kept.to_vec(),
        (false, None) => engine.start().iter().map(|s| s.to_string()).collect(),
        (false, Some(_)) => command.to_vec(),
    };
    let flag = engine.model_flags().first();
    if let (Some(model), Some(flag)) = (model, flag) {
        line.insert(1, model.to_string());
        line.insert(1, flag.to_string());
    }
    (line, used)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Engine::*;

    fn s(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn the_engine_is_the_command_s_else_the_flag_s_else_the_account_s() {
        assert_eq!(
            engine(&s(&["claude", "-p", "hi"]), None, None),
            Ok(Some(ClaudeCode))
        );
        assert_eq!(engine(&s(&["/opt/bin/codex"]), None, None), Ok(Some(Codex)));
        assert_eq!(engine(&s(&["wrap.sh"]), Some(Grok), None), Ok(Some(Grok)));
        assert_eq!(engine(&[], None, Some(("k", Kimi))), Ok(Some(Kimi)));
        assert_eq!(engine(&[], Some(Agy), Some(("a", Agy))), Ok(Some(Agy)));
        assert_eq!(engine(&[], None, None), Ok(None));
        for (cmd, flag, account, part) in [
            (s(&["-p", "hi"]), None, None, "no command"),
            (s(&["ls"]), None, None, "no engine's program"),
            (
                s(&["claude"]),
                Some(Codex),
                None,
                "claude-code's and --engine is codex's",
            ),
            (
                s(&[]),
                Some(Codex),
                Some(("k", Kimi)),
                "--account k is kimi's",
            ),
        ] {
            let err = engine(&cmd, flag, account).unwrap_err();
            assert!(err.contains(part), "{cmd:?}: {err}");
        }
    }

    #[test]
    fn the_model_flag_is_added_where_the_line_names_none() {
        let line = |e, c: &[String], m| line(e, c, &[], m).0;
        assert_eq!(
            line(ClaudeCode, &[], Some("opus")),
            s(&["claude", "--model", "opus"])
        );
        assert_eq!(line(Dsh, &[], Some("x")), s(&["dsh", "tui"]));
        assert_eq!(line(Codex, &[], None), s(&["codex"]));
        assert_eq!(
            line(ClaudeCode, &s(&["claude", "-p", "hi"]), Some("opus")),
            s(&["claude", "--model", "opus", "-p", "hi"])
        );
        for named in [
            &["kimi", "-m", "k2"][..],
            &["kimi", "--model=k2"],
            &["kimi", "--model", "k2"],
        ] {
            assert_eq!(named_model(Kimi, &s(&named[1..])).as_deref(), Some("k2"));
        }
        // `-m` is not claude's: its line names no model.
        assert_eq!(named_model(ClaudeCode, &s(&["-m", "x"])), None);
    }

    #[test]
    fn a_kept_command_s_arguments_go_before_the_person_s_its_path_over_a_bare_name() {
        let kept = s(&["/opt/claude", "--yes"]);
        assert_eq!(
            line(ClaudeCode, &[], &kept, Some("opus")),
            (s(&["/opt/claude", "--model", "opus", "--yes"]), true)
        );
        assert_eq!(
            line(ClaudeCode, &s(&["claude", "-p", "hi"]), &kept, None),
            (s(&["/opt/claude", "--yes", "-p", "hi"]), true)
        );
        assert_eq!(
            line(ClaudeCode, &s(&["/usr/bin/claude"]), &kept, None),
            (s(&["/usr/bin/claude", "--yes"]), true)
        );
        // A wrapper `--engine` names is not the engine's program: no kept arguments.
        assert_eq!(
            line(ClaudeCode, &s(&["wrap.sh", "x"]), &kept, None),
            (s(&["wrap.sh", "x"]), false)
        );
    }

    #[test]
    fn a_launchers_permission_switch_is_passed_once_and_the_prompt_survives() {
        for (engine, switch) in [
            (Codex, "--dangerously-bypass-approvals-and-sandbox"),
            (ClaudeCode, "--dangerously-skip-permissions"),
            (Agy, "--dangerously-skip-permissions"),
        ] {
            let program = engine.start()[0];
            let kept = s(&[program, switch, "--add-dir", "a"]);
            let worker = s(&[program, switch, "--add-dir", "b", "--", switch]);
            let want = s(&[
                program,
                switch,
                "--add-dir",
                "a",
                "--add-dir",
                "b",
                "--",
                switch,
            ]);
            assert_eq!(line(engine, &worker, &kept, None), (want, true));
            let plain = s(&[program, "--add-dir", "a"]);
            assert_eq!(
                line(engine, &worker, &plain, None).0,
                [plain, worker[1..].to_vec()].concat()
            );
            assert_eq!(line(engine, &worker, &[], None), (worker, false));
        }
    }

    #[test]
    fn a_command_set_says_every_fault_or_keeps_every_command() {
        // A kept command's program is its engine's, or a path ending in it,
        // its words split as sh would.
        assert_eq!(
            kept("grok=/opt/grok --always-approve 'a b'"),
            Ok((Grok, s(&["/opt/grok", "--always-approve", "a b"])))
        );
        let given = parse(&s(&["codex=", "grok=grok -x"]));
        assert_eq!(given, Ok(vec![(Codex, vec![]), (Grok, s(&["grok", "-x"]))]));
        let faults = parse(&s(&["nope", "codex=", "grok=claude"])).unwrap_err();
        assert_eq!(faults.len(), 2, "{faults:?}");
    }
}
