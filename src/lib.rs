//! stablehand: one home for agent engine accounts, their logins and their
//! usage windows (README.md, docs/adr/0001). The binary crate: it parses the
//! command line into a `Request`, hands it to the effect crate's `handle`
//! (crates/stablehand-service), and prints the `Answer`.
mod cli;

use agent_help::{Help, Topic};
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use cli::Command;
use serde_json::json;
use stablehand_service::{Answer, Code, Refused};
use std::ffi::OsString;
use std::process::ExitCode;

agent_help::binary!("stablehand");

/// The manual itself.
const LEARN: &str = "Learn";

/// One home for agent engine accounts (Claude Code, Codex, pi, Kimi Code, agy, Grok, dsh): how each logs in, where it may run, and how much of its usage windows is left.
///
/// The engines keep their own credentials. `stablehand login` starts the official Codex or agy login for a named home. `stablehand run --group personal codex` manages a conversation across accounts of that group. A bound account is logged in when its home holds its engine's login file; a portable one when the command it names (`--token-command`) prints its token, the token kept where the person keeps secrets (the Keychain, 1Password, optokens). stablehand runs that command each time it needs the token and writes the token nowhere: on no child's command line, in no log, not in the register. Every refusal of an account not logged in names the line that logs it in: its engine's login line with its home variable set (`CODEX_HOME=<home> codex login` on its machine), or the `stablehand account edit --token-command` that names its token.
///
/// `stablehand credential <name>` hands a session's caller an account's login (a token, or the login files to link into the session's own home); `stablehand read` asks an account's engine for its windows and books the reading, `stablehand limit` books a session's report that it met the account's limit, `stablehand status` says what the books say now, each window's pace with it, and `stablehand pick` what the next session starts on: the first engine, model and account of the order (`stablehand order`) one more session may start on. How this host starts each engine, its program and the flags it always takes, is stablehand's too (`stablehand command`, docs/adr/0003): `stablehand run` starts it so. The rest of the session, its own arguments, its home and its protocol, is the caller's.
///
/// A first run, once an engine is logged in by its own login command: `stablehand account scan --add` (add the logins found on this machine), `stablehand read` (ask each account's engine for its usage windows), `stablehand order set claude-code@opus codex` (the order to pick in: engines, and their models), `stablehand run claude -p hi` (start claude on its pick, login handed in). After that, start with `stablehand account list`. Run `stablehand <command> --help` before a command's first run.
///
/// ## Rules to know first
///
/// - Register commands print one JSON object on stdout. `run` hands through the child’s output or prints the replies in a managed conversation. A refusal is `{"error": "…", "code": "…"}`, each fault with the line that fixes it, exit 1, and nothing written; a command line stablehand cannot read is the same with exit {const:EXIT_USAGE}. `--help`, `help` and `--version` answer text.
/// - `stablehand statusline` answers the status bar's line: it is Claude Code's status line command, not one to run by hand.
/// - `stablehand credential <name>` of a portable login answers shell text, an `export` line (`--json`: one object); it refuses an account no session may start on with exit {const:EXIT_USAGE}.
/// - The register and the books are one SQLite file, `$STABLEHAND_CONFIG_DIR/stablehand.db` (default `~/.config/stablehand`), the file 0600 and its directory 0700. It keeps no token: of a portable login it keeps the command that prints it. The default is a released stablehand's only: a development build (`cargo build`, any version with `+`) refuses unless `STABLEHAND_CONFIG_DIR` is set, as its schema steps may not be the released ones. A store migrated by other steps than this stablehand's is refused, naming the step.
///
/// ## Refusals
///
/// A refusal's `code` is one of these:
///
/// {table:refusal}
#[derive(Parser)]
#[command(
    name = "stablehand",
    version = stablehand_service::VERSION,
    disable_help_subcommand = true,
    verbatim_doc_comment
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    #[command(flatten)]
    Request(Command),
    /// Show one topic of this manual, or all of it.
    ///
    /// `stablehand help all` shows the whole manual, every command in full; without a topic it shows what `stablehand --help` does.
    #[command(next_help_heading = LEARN, verbatim_doc_comment)]
    Help {
        /// The topic, or `all`.
        #[arg(verbatim_doc_comment)]
        topic: Option<String>,
    },
}

/// How stablehand is built, for an agent changing it or holding another tool up to it: where each part is, so no file need be read to find it.
///
/// It is the workspace `agent-cli help crates` describes, made by hand before `agent-cli new` (`agent-cli.toml`): no skeleton, no capability, its SQLite register its own, on `rusqlite`, not the runtime's store; released for macOS alone.
///
/// - The binary crate, `src/`: `main.rs` is one line calling `stablehand::main` in `src/lib.rs`, which parses, hands the command to `handle` and prints its answer. `src/cli.rs` is the command line as clap reads it, its doc comments this manual, each command converted to a `Request`.
/// - The pure crate, `crates/stablehand-core` (Flux, `./verify.sh`): `request.rs`, the `Request` enum `handle` takes, one variant per command (`credential`, `run`, `statusline`, and the rest as `Register`); `engine.rs`, the engines and their logins; `time.rs`, the clock's arithmetic, the time given as an argument.
/// - The effect crate, `crates/stablehand-service`: `lib.rs` holds `handle(Request) -> Answer` and its dispatch, `Answer` being the text to print, a refusal, or the exit of a command that wrote its own (`run`, `statusline`). One module per part: `store.rs` the SQLite file, `login.rs` the logins, `readers/` each engine's usage reader, `pick.rs` and `order.rs` the pick, `refusal.rs` the refusal codes.
///
/// A write answers the state it left, as `show` or `list` would: `account add`, `edit`, `off` and `on` the account, `order set` the order, `command set` the commands, `account rm` `{"name", "removed"}`. No answer carries a `changed` flag or an undo: a write is undone by the command that writes the state back (`on` after `off`, `order set` with the order it answered before).
#[derive(Topic)]
#[topic(name = "build")]
struct Build;

/// The manual: the doc comments on the parsed types, both crates', with
/// their tables and constants.
fn manual() -> Help {
    let help = Help::new(Cli::command())
        .table::<Code>("refusal")
        .topic::<Build>();
    let constants = stablehand_service::constants().into_iter();
    constants.fold(help, |help, (name, value)| help.constant(name, value))
}

/// The command line, read by the manual's command tree only when the plain
/// one does not read it as a command to run (a help, the version, a usage
/// error): both parse alike, but the manual renders every command's help
/// whole, most of a run's start.
fn parse(args: Vec<OsString>) -> Result<Result<Cli, clap::Error>, String> {
    let plain = Cli::command()
        .try_get_matches_from(&args)
        .and_then(|m| Cli::from_arg_matches(&m));
    if plain.is_ok() {
        return Ok(plain);
    }
    // Read alike, the manual's tree refuses it too, with the manual's text.
    let command = manual().clap().map_err(|e| e.to_string())?;
    Ok(command.try_get_matches_from(&args).and(plain))
}

/// Parses `args`, answers the command and prints its answer: the binary's
/// whole run, `main.rs` its one caller.
pub fn main(args: impl IntoIterator<Item = OsString>) -> ExitCode {
    let cli = match parse(args.into_iter().collect()) {
        Err(broken) => return answer(Err(broken.into())),
        Ok(Ok(cli)) => cli,
        Ok(Err(e)) if !e.use_stderr() => e.exit(),
        Ok(Err(e)) => {
            let msg = e.render().to_string();
            return answer(Err(Refused::new(Code::Usage, msg.trim())));
        }
    };
    match cli.cmd {
        Cmd::Help { topic } => {
            let help = manual();
            let text = match topic {
                None => help.index(),
                Some(topic) => help.topic_help(&topic),
            };
            answer(text.map_err(|e| Refused::new(Code::Usage, e.to_string())))
        }
        Cmd::Request(request) => match stablehand_service::handle(request.into()) {
            Answer::Text(text) => answer(Ok(text)),
            Answer::Refused(r) => answer(Err(r)),
            Answer::Exit(code) => code,
        },
    }
}

/// Prints the answer, its text as it is, or the refusal as
/// {"error": …, "code": …}, exiting as its code says.
fn answer(result: Result<String, Refused>) -> ExitCode {
    match result {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(r) => {
            let code = agent_help::Table::entry(&r.code).name;
            println!("{}", json!({ "error": r.text, "code": code }));
            ExitCode::from(r.code.exit())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manual_is_whole() {
        Cli::command().debug_assert();
        agent_help::check(&manual()).unwrap();
        let all = manual().manual().unwrap();
        assert!(!all.contains("{const:"), "{all}");
    }
}
