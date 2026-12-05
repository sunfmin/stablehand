//! stablehand: one home for agent engine accounts, their logins and their
//! usage windows (README.md, docs/adr/0001): the account register and the books.
mod account;
mod books;
mod bounded;
mod command;
mod curl;
mod login;
mod order;
mod pick;
mod readers;
mod refusal;
mod run;
mod scan;
mod statusline;
mod store;
mod time;
mod usage;
// build.rs runs it to stamp the version; compiled here too, for its tests.
#[cfg_attr(not(test), allow(dead_code))]
mod version;

use account::{Account, Change, Engine, Field, Off, Terms};
use agent_help::Help;
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use login::Credential;
use refusal::{Code, Refused};
use serde_json::{Value, json};
use std::process::ExitCode;
use store::Store;

agent_help::binary!("stablehand");

/// Who keeps the register: the person, or an agent for them.
const REGISTER: &str = "Keep the register";
/// Who starts sessions on the accounts: factorium, Guild, a person.
const SESSIONS: &str = "Start sessions";
/// The manual itself.
const LEARN: &str = "Learn";

/// One home for agent engine accounts (Claude Code, Codex, pi, Kimi Code, agy, Grok, dsh): how each logs in, where it may run, and how much of its usage windows is left.
///
/// stablehand runs no login and keeps no secret: a person logs an engine in by the engine itself, and stablehand finds the login where it is. A bound account is logged in when its home holds its engine's login file; a portable one when the command it names (`--token-command`) prints its token, the token kept where the person keeps secrets (the Keychain, 1Password, optokens). stablehand runs that command each time it needs the token and writes the token nowhere: on no child's command line, in no log, not in the register. Every refusal of an account not logged in names the line that logs it in: its engine's login line with its home variable set (`CODEX_HOME=<home> codex login` on its machine), or the `stablehand account edit --token-command` that names its token.
///
/// `stablehand credential <name>` hands a session's caller an account's login (a token, or the login files to link into the session's own home); `stablehand read` asks an account's engine for its windows and books the reading, `stablehand limit` books a session's report that it met the account's limit, `stablehand status` says what the books say now, each window's pace with it, and `stablehand pick` what the next session starts on: the first engine, model and account of the order (`stablehand order`) one more session may start on. How this host starts each engine, its program and the flags it always takes, is stablehand's too (`stablehand command`, docs/adr/0003): `stablehand run` starts it so. The rest of the session, its own arguments, its home and its protocol, is the caller's.
///
/// A first run, once an engine is logged in by its own login command: `stablehand account scan --add` (add the logins found on this machine), `stablehand read` (ask each account's engine for its usage windows), `stablehand order set claude-code@opus codex` (the order to pick in: engines, and their models), `stablehand run claude -p hi` (start claude on its pick, login handed in). After that, start with `stablehand account list`. Run `stablehand <command> --help` before a command's first run.
///
/// ## Rules to know first
///
/// - Every command but `credential` of a portable login prints one JSON object on stdout. A refusal is `{"error": "…", "code": "…"}`, each fault with the line that fixes it, exit 1, and nothing written; a command line stablehand cannot read is the same with exit {const:EXIT_USAGE}. `--help`, `help` and `--version` answer text.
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
    version = env!("STABLEHAND_VERSION"),
    disable_help_subcommand = true,
    verbatim_doc_comment
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// An account's login, as a session's caller is handed it: a token, or the login files to link. It only reads, and logs nothing in.
    ///
    /// The session's home is the caller's: it sets the engine's home variable to a home of its own and links the login into it, so nothing else of the account's home (a person's settings, hooks, skills) reaches the session. Portable: the engine's token variable (below), its value the first line the account's `--token-command` prints, run by `sh -c` with no input, stopped past {const:TOKEN_COMMAND_SECS}s (`$STABLEHAND_TOKEN_COMMAND_SECS`) with every process it started. Bound: the engine's login file (below) in the account's `--home`, on its machine only (`$STABLEHAND_MACHINE`, else `hostname -s`).
    ///
    /// ## What it answers
    ///
    /// Portable: one `export NAME='value'` line, the value one shell word, for a shell to read (`. <file>`, or `eval`); with `--json`, `{"name", "login": "portable", "env": {NAME: value}}`. Bound, with or without `--json`: `{"name", "login": "bound", "files": [{"path", "as"}]}`, `path` the file in the account's home and `as` where the engine's home holds it, for the caller to link `<its home>/<as>` to `path`, so a login the engine refreshes is refreshed in the account's home too. Written to stdout alone: no file, and no child is given a value on its command line.
    ///
    /// A caller hands a portable answer to a session unchanged: it writes stdout as it is into a new 0600 file of its own, and the session's start line reads and removes it (`. <file> && rm -f <file> && …`), so the token is on no command line. A non-zero exit is a session not started, its `error` the reason.
    ///
    /// ## What it refuses
    ///
    /// Exit {const:EXIT_USAGE}, with the fix: an account off, not logged in (its home holds no login file: the fix is its engine's login line, `CODEX_HOME=<home> codex login`; it names no token command, or its command exits non-zero, prints no first line or runs past the bound: the refusal names the command, never what it printed on stdout; where it exited non-zero or printed no token, it says `its token command refused: <what>`, from the last 4 KiB of its stderr: each `fault` of a JSON refusal (`{"error": [{"fault", "fix"}]}`, as optokens refuses a Secret limited to another Site), else its first line. That is said in the answer only, never booked; of a command that answers a token nothing of its stderr is kept), bound to another machine or with no home, and a portable one of an engine with no token variable. Exit 1: no such account.
    ///
    /// ## Engines
    ///
    /// {const:ENGINES}
    #[command(next_help_heading = SESSIONS, verbatim_doc_comment)]
    Credential {
        name: String,
        /// Answer one JSON object instead of a portable login's `export` line.
        #[arg(long, verbatim_doc_comment)]
        json: bool,
    },
    /// Start an engine's own command on the account, and model, stablehand picks, handing it the login: `stablehand run claude -p hi`.
    ///
    /// The engine is the command's (`claude` is claude-code's: {const:PROGRAMS}), else `--engine`'s, else `--account`'s. With no command, the whole order is walked (`stablehand order show`) and the picked engine's own program starts, interactive (dsh's is `dsh tui`): `stablehand run`. The engine, model and account are `stablehand pick`'s (`--engine`, `--account`, `--model` narrow it; a model the command names, `--model opus`, narrows it too).
    ///
    /// ## What the child gets
    ///
    /// - Its login, in its environment alone, never on a command line: portable, the engine's token variable (`CLAUDE_CODE_OAUTH_TOKEN`) set to what the account's `--token-command` prints; bound, the engine's home variable (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `HOME` for agy, …) set to the account's home, the token variable cleared. With `--home <dir>`, the home variable is `<dir>`, and a bound account's login files (`stablehand credential`) are linked into it.
    /// - The account's name, never a value, in `{const:ACCOUNT_VAR}`: its status line (`stablehand statusline`) books and shows that account's windows.
    /// - Its engine's kept command (`stablehand command show`), unless `--bare`: with no command, the kept command starts; a command of the engine's program gets the kept command's arguments right after its program, before its own (`stablehand run claude -p hi` starts `claude --dangerously-skip-permissions -p hi`), and the kept program's path where it names the bare program. A command of another program (`--engine`'s wrapper) gets none. An engine with none kept starts as given, or bare.
    /// - The model: where the command names none, the engine's model flag and the picked model are put after its program (`claude --model opus -p hi`). dsh takes none: its profile names it.
    /// - The terminal, as stablehand's. stablehand waits for it: its exit code is stablehand's, and a signal that ends it ends stablehand the same way. A signal a process sends stablehand (`kill -TERM`) is passed on to it; the terminal's (^C) reach it themselves.
    ///
    /// stderr gets one line of what was chosen, `stablehand: claude-code on claude-felix (opus)`, and `, kept command` after it where the kept command was used, never a value. While the child runs, its session is kept in the register, and `stablehand pick` counts it beside `--running`; it is dropped when the child ends, or found dead by its pid.
    ///
    /// ## What it refuses
    ///
    /// Nothing started, `{"error", "code"}` on stdout: none picked (`none_picked`, exit 1, with `pick`'s `until` and `why`); arguments with no command (`stablehand run -- -p hi`: they mean something else to each engine), a command of no engine without `--engine`, engines that differ, `--home` for a bound claude-code account (Claude Code replaces a linked login with a copy when it refreshes it, docs/adr/0002), a `--home` holding a login file that is no link to the account's (`bad_run`, exit 1); an account no session may start on (`no_session`, exit {const:EXIT_USAGE}).
    #[command(next_help_heading = SESSIONS, verbatim_doc_comment)]
    Run(run::Asked),
    /// Claude Code's status line command: books the session's rate limits as a reading of the account.
    ///
    /// Claude Code runs it with its session's JSON on stdin; its `rate_limits` (`five_hour`, `seven_day`: `used_percentage`, `resets_at`) are booked as a reading of the session's account, as `stablehand read` books one, when they differ from the books' latest entry. It asks no engine and reaches no network itself, and never waits on one. Set it in `~/.claude/settings.json`:
    ///
    /// `"statusLine": {"type": "command", "command": "stablehand statusline --then 'bash \"$HOME/.claude/statusline.sh\"'"}`
    ///
    /// ## How it finds the account
    ///
    /// `--account`, else `${const:ACCOUNT_VAR}` (`stablehand run` sets it in the session it starts), else from the session's environment, never by running a token command: none with `ANTHROPIC_BASE_URL` set (not an Anthropic subscription) or `CLAUDE_CODE_OAUTH_TOKEN` set (a token tells no account by itself); otherwise the claude-code account bound to this machine whose `--home` is the session's config dir, `$CLAUDE_CONFIG_DIR`, else `~/.claude` (paths compared resolved, symlinks followed). None kept there, or it is off: no account. `--then`'s command is given the account in `${const:ACCOUNT_VAR}` (unset with none), so the person's line can show it and read its books (`stablehand status "${const:ACCOUNT_VAR}"`).
    ///
    /// ## What it answers
    ///
    /// One line for the status bar, `claude-felix · 5h 24% resets in 4h 12m · 7d 41% resets in 6d 6h`, exit 0: each window with how long until it resets, where it says. With no `rate_limits` given (a `claude setup-token` session is given none, nor is one before its first answer), the windows are the books' latest, as `stablehand status` shows them, each with its age past ten minutes (`7d 70% (3h ago)`, `reset` once it has reset since); an account with none booked, its name alone. With no account, nothing is booked and the line is empty (with `--then`, the person's line alone). With `--then <cmd>`, `sh -c <cmd>` is given the same stdin, byte for byte, and its stdout and exit are the answer: a person's own status line keeps working.
    ///
    /// ## What trips you up
    ///
    /// With no `rate_limits` given, and no reading or try of the account in the last ten minutes, it starts `stablehand read --now <account>` detached (a process group of its own, no stdin, stdout or stderr) and answers from the books as they are; the next refresh shows the new reading. At most one such read of an account runs at a time: it holds `reading-<account>.lock` beside the register, let go when it ends, however it ends. A `claude setup-token` account's read spends one smallest-model turn of its quota: at most about 6 an hour while its sessions' bars refresh. A refused credential starts none.
    ///
    /// It never refuses, so the bar always has a line: an account not kept, one not claude-code's, or a register it cannot open books nothing, and the line says why (with `--then`, stderr does).
    #[command(next_help_heading = SESSIONS, verbatim_doc_comment)]
    Statusline {
        /// The claude-code account the session runs on; default `${const:ACCOUNT_VAR}`, which `stablehand run` sets, else the one kept at the session's config dir.
        #[arg(long, verbatim_doc_comment)]
        account: Option<String>,
        /// The person's own status line command (`~/.claude/statusline.sh`), run by `sh -c` on the same stdin; its line is printed instead.
        #[arg(long, verbatim_doc_comment)]
        then: Option<String>,
    },
    /// Show one topic of this manual, or all of it.
    ///
    /// `stablehand help all` shows the whole manual, every command in full; without a topic it shows what `stablehand --help` does.
    #[command(next_help_heading = LEARN, verbatim_doc_comment)]
    Help {
        /// The topic, or `all`.
        #[arg(verbatim_doc_comment)]
        topic: Option<String>,
    },
    #[command(flatten)]
    Register(Register),
}

/// The commands that read and change the register and the books.
#[derive(Subcommand)]
enum Register {
    /// Add, find (scan), list, show, change or remove an account.
    #[command(next_help_heading = REGISTER, verbatim_doc_comment)]
    Account {
        #[command(subcommand)]
        cmd: AccountCmd,
    },
    /// Set or show each engine's command: its program and the flags it always takes on this host (`claude --dangerously-skip-permissions`), as `stablehand run` starts it.
    #[command(next_help_heading = REGISTER, verbatim_doc_comment)]
    Command {
        #[command(subcommand)]
        cmd: CommandCmd,
    },
    /// Set or show the order: the engines, and of each the models, the next session starts on, highest first (`stablehand pick` walks it).
    #[command(next_help_heading = REGISTER, verbatim_doc_comment)]
    Order {
        #[command(subcommand)]
        cmd: OrderCmd,
    },
    /// Switch an account off: nothing is picked on it until `stablehand on`.
    ///
    /// Keeps who (`$USER`), when (UTC) and why; switching off an account already off replaces them. Answers `{"account": {…}}`.
    #[command(next_help_heading = REGISTER, verbatim_doc_comment)]
    Off {
        name: String,
        /// Why it is off, kept with it.
        #[arg(long, verbatim_doc_comment)]
        reason: String,
    },
    /// Switch an account back on, forgetting why it was off.
    ///
    /// An account already on stays as it is. Answers `{"account": {…}}`.
    #[command(next_help_heading = REGISTER, verbatim_doc_comment)]
    On { name: String },
    /// Read an account's usage windows, or its balance, from its engine, and book the reading.
    ///
    /// Without a name, every account. An account is read at most once an hour: one read or tried in the last hour waits, unless `--now`. A reader's failure is booked as a failed try and said; the account's last windows and balances are kept, marked stale. A credential the engine refused (dsh: HTTP 401 or code 40003) is never asked again, `--now` or not, until the account logs in again: its home's login file written after it, or a portable one given its `--token-command` again (`stablehand account edit`). A failed or refused read still exits 0.
    ///
    /// ## What it answers
    ///
    /// `{"reads": [{"account", "outcome", "windows", "balances", …}]}`, `outcome` one of `read`, `failed` (with `error`, the reason and its fix), `refused` (with `error`: the engine refused its credential, now or before, and nothing is asked until it logs in again), `waits` (with `next_at`) or `no_reader` (its engine has no reader yet); each window and balance as `stablehand status` shows it. A `read` says `read_by` (`usage`, `question`, or null where its engine asks one way) and `spent_turn`: true when the reading spent one model turn of the account's quota (`question`).
    ///
    /// ## Engines
    ///
    /// A bound account's home is its `--home`, else its engine's own default (`stablehand account scan` lists them). A bearer goes to curl on its stdin, never on a command line, where `ps` would show it.
    ///
    /// claude-code is read for its windows, `five_hour`, `seven_day` and any other the endpoint lists: `GET api.anthropic.com/api/oauth/usage` (`read_by: "usage"`, no turn), the bearer a portable login's from its `--token-command`, a bound one's from `<home>/.credentials.json`. Where usage fails in any way (any non-2xx status, an answer with no window it can read, curl failing), the account is asked the question instead in the same read (`read_by: "question"`, `spent_turn: true`): `claude -p --model haiku --output-format stream-json --verbose --tools '' --strict-mcp-config --no-session-persistence --setting-sources '' --system-prompt 'Answer with one word.' quota`, the token in its `CLAUDE_CODE_OAUTH_TOKEN`, in a new empty config dir (`CLAUDE_CONFIG_DIR`, its working directory too) removed after, so nothing of `~/.claude` is read; its stream's `rate_limit_event` says the windows. The read fails only if both fail, its `error` naming both, each with its fix. Only a token usage refuses its scope (HTTP 403 `oauth_scope_insufficient`: a `claude setup-token` token) is asked the question again next time, not its usage; after any other failure, the next read asks usage first again. dsh, pay-as-you-go, is read for its balance and has no window: `GET platform.deepseek.com/api/v0/users/get_user_summary` with the grant dsh keeps (`<home>/.credentials.yaml`, its `DSH_HOME`; `~/.dsh` without `--home`), or a portable login's from its `--token-command`, with dsh's own `x-client-*` headers. Its balance is one per wallet (`normal`, `bonus`). dsh drops its grant when it is refused, so a refusal is booked `refused`.
    ///
    /// codex and pi spend a ChatGPT account, read for its windows `primary` and `secondary` where it answers them (used %, length, resets at), through the engine's own bound login, on its machine: codex by its app server (`codex app-server`, `account/rateLimits/read`, in its `CODEX_HOME`; no turn), pi by `GET chatgpt.com/backend-api/wham/usage` with the bearer `pi auth print-bearer-token --provider openai-codex` gives (in its `PI_CODING_AGENT_DIR`) and its login's `ChatGPT-Account-Id`. A codex and a pi login of one ChatGPT account (one `ChatGPT-Account-Id`) are one account: register it once (`stablehand account scan` finds the copy).
    ///
    /// kimi is read as Kimi Code's own `/usage` reads it: `GET api.kimi.com/coding/v1/usages`, the bearer a portable login's from its `--token-command`, a bound one's from `<home>/credentials/kimi-code.json` (its `KIMI_CODE_HOME`). Its windows are `limit_5h` and any other it lists (`limit_7d`, `limit_month_total`, `limit_month_code`).
    ///
    /// grok is read by `GET cli-chat-proxy.grok.com/v1/billing?format=credits`, the bearer of the grok login in the account's home (`<home>/auth.json`, its `GROK_HOME`), so a grok account is bound. Its windows are the credit period's, `weekly`: the account's, and one per product, the product its `group` (`Api`, `GrokBuild`), each a share of the account's credits, never paced on its own. A period just begun, its usage not yet in the answer, is one `weekly` window with nothing used.
    ///
    /// agy is read by `agy -p /usage --output-format json` in the account's home (`HOME` set to `--home`; the user's own without it): no model turn, no conversation made. Its windows are each model group's buckets (`gemini-5h`, `gemini-weekly`, …), the group its `group`; a window reset in 1970 is one not yet used. Each window's `models` are its group's, by the ids `agy models` gives, run after it in the same home: a model the group's description names, with any variant after it (`Claude Opus 5.5` holds `claude-opus-5-5-high`).
    ///
    /// ## What trips you up
    ///
    /// A claude-code account whose login is a `claude setup-token` token spends one smallest-model turn of its quota a reading, and any claude-code account does on a read its usage fails (a 429 among them): at most once an hour, unless `--now`, and each such read says `spent_turn: true`.
    ///
    /// An agy account is read by running agy in its home, on its machine only: a portable one is refused (bind it), a home not signed in fails only after agy has waited 60s for a browser sign-in, and an API-key login (agy exits 2) has no account quota to read. After its quota, `agy models` names each group's models; where it fails, the windows are booked with none, and `pick --model` judges the account by every window.
    /// A codex or pi account is read through its engine's own login, bound: on its machine, in its home. A portable one, or one bound to another machine, fails with the fix.
    ///
    /// A bound kimi login's token lasts 15 minutes, and only a kimi session refreshes it: read long after one, it is refused (HTTP 401), said with that fix. A grok login's token lasts hours: an expired one is refreshed by grok itself (`grok models`, no model turn) before it is read.
    #[command(next_help_heading = SESSIONS, verbatim_doc_comment)]
    Read {
        /// The account to read; without it, every account.
        #[arg(verbatim_doc_comment)]
        name: Option<String>,
        /// Read even if it was read or tried in the last hour. A claude-code `claude setup-token` account's reading spends one small model turn.
        #[arg(long, verbatim_doc_comment)]
        now: bool,
    },
    /// Report that a session met an account's limit.
    ///
    /// Books it now: the window it names is used up until `--resets-at`, or, with no `--resets-at`, until the next reading. Without `--window` the whole account is used up.
    ///
    /// ## What it answers
    ///
    /// `{"limit": {"account", "at", "window", "resets_at"}}`. It refuses, booking nothing, a `--resets-at` that is no RFC 3339 time or is past, and an empty `--window`.
    #[command(next_help_heading = SESSIONS, verbatim_doc_comment)]
    Limit {
        name: String,
        /// The engine's name for the window that ran out (`five_hour`, `seven_day`).
        #[arg(long, verbatim_doc_comment)]
        window: Option<String>,
        /// When the limit lifts, RFC 3339 (`2026-11-24T15:00:00Z`).
        #[arg(long, verbatim_doc_comment)]
        resets_at: Option<String>,
    },
    /// What the books say of each account now: its windows and their pace.
    ///
    /// Reads no engine (`stablehand read` does). Times are UTC RFC 3339.
    ///
    /// ## What it answers
    ///
    /// `{"accounts": [{"name", "engine", "off", "copy_of" (the kept account it is a copy of, as `stablehand account list` says it), "pace", "windows", "balances", "limit", "read_at", "read_by", "tried_at", "failed", "refused", "read_next", "read_age", "reading"}]}`. `read_age` is how long ago `read_at` was (`3d 2h`, `4h 12m`, `12m`, `45s`), worked out when asked; null never read. `reading` is `fresh`, `old` (its newest reading is over a day old: nothing it says of the windows is to be taken as now, and its pace is `unknown`; `stablehand read` it) or `none` (never read). `read_by` is how the latest reading was asked, where its engine asks two ways (claude-code): `usage` (no turn) or `question` (one smallest-model turn spent: a `claude setup-token` token, or usage failing that time); null otherwise. `refused` is true when the last try's credential was refused and the account has not logged in since: it is read again only after it logs in again (its home's login file written since, or `stablehand account edit --token-command`), whatever `read_next` says. Each balance (a pay-as-you-go account's, dsh's; such an account has no window) is `{"wallet" ("normal" or "bonus"), "currency", "amount", "at", "stale" (a later try failed)}`. Each window is `{"name", "group" (null where the engine groups none), "models" (the ids of the models whose use it counts, its group's: agy's; empty where the engine names none), "used_percent" (null once it has reset since it was read), "resets_at", "resets_in" (how long from now until `resets_at`, `6d 6h`, `4h 12m`, `12m`; worked out when asked, never booked; null where `resets_at` is null or past), "resets_in_s" (the same in seconds, for programs), "source" ("read" or "limit"), "at" (when that was booked), "stale" (a later try failed, or it has reset since), "pace"}`.
    ///
    /// ## Pace
    ///
    /// A window's pace is `tight` (at its recent rate it runs out before it resets), `spare` (it resets within a quarter of its length with 20% or more left), `used_up`, `steady` (neither, or it cannot be told from a reading in hand), or `unknown` (the account's newest reading is over a day old, or it has none). The account's is its worst window's, `used_up` while a limit holds, else `unknown` while its `reading` is not `fresh`. A reading over two hours old, or a window under half used, is never tight on its own.
    #[command(next_help_heading = SESSIONS, verbatim_doc_comment)]
    Status {
        /// The account; without it, every account.
        #[arg(verbatim_doc_comment)]
        name: Option<String>,
    },
    /// What the next session starts on: the first engine, model and account of the order one more session may start on now.
    ///
    /// Reads no engine: it judges the books as `stablehand status` shows them (run `stablehand read` first for fresh windows). It walks the order (`stablehand order show`): each engine in turn, and of each its models in turn (the engine's own where the order lists none); at each (engine, model), the engine's accounts usable on this machine (portable, or bound to it), logged in, not off, and no copy of an account on here, judged by the rules below. A copy (`copy_of` in `stablehand account list`: a login of another's identity, a token of a bound login's personal organization) is passed over (`copy`) while the account it is a copy of is not off and bound to this machine, its `why` naming that account: both spend one subscription's windows. With that account off or bound elsewhere, the copy is picked as any account. An engine of the order with no account kept is skipped, and said (`no_account`): nothing starts on a login stablehand does not keep.
    ///
    /// ## Narrowing the walk
    ///
    /// `--engine` (repeatable) and `--model` narrow the walk to them, in the order's order. An engine or a model not in the order may still be named: it is tried after the rest, an engine named without `--model` on its own model. With neither, and no order kept, there is nothing to walk: it refuses (`no_order`).
    ///
    /// ## The rules
    ///
    /// Guild's ledger's, carried over. None is picked on an account
    ///
    /// - a caller's limit holds on (`stablehand limit`), until it lifts;
    /// - any of whose windows is `--stop-percent` used, until that window resets: the rest is the margin of the sessions already running. A long window (below) within 12 hours of its reset stops at 95% instead, or at `--stop-percent` where that is higher: near its reset little is left to protect, and what is not spent is lost;
    /// - one of whose windows, at its present rate shared by the sessions running and one more, runs out before it resets, its long window aside: running that down just before its reset is the aim, the stop its margin. A reading over two hours old, or a window under half used, runs on at no rate.
    ///
    /// How many sessions run on an account never passes it over by itself: they count only in that rate.
    ///
    /// Of the rest, the one whose long window resets first: quota that expires soonest is spent first (docs/adr/0005). An account's long window is its longest by length (`seven_day`), where that length is known and over 12 hours: a sole `seven_day` is one, a `five_hour` never; a window of unknown length (a reader that gives none) may be the short one. Of equal resets, and of those whose long window's reset is not known (after every one known), the one with the most left of its most used window; one with no reading in force, or only stale ones, after every one with one; of equals, the first by name. Only the accounts of one step are ranked so: the order across engines and models stays the order's.
    ///
    /// ## A session's model
    ///
    /// At a step with a model, an account whose windows are grouped by model (agy: `Gemini Models`, `Claude and GPT models`) is judged only by the windows of the group holding that model (its windows' `models` in `stablehand status`), and those in no group: every rule above, a limit on a window of another group left out. So one agy account is two pools: its Gemini group used up, the walk falls to its Claude model. One no group of which holds the model is judged by every window, and named in the answer's `model_in_no_group`. An engine that groups no window is judged as without a model.
    ///
    /// ## What it answers
    ///
    /// `{"engine", "model" (null: the engine's own), "account", "why", "model_in_no_group"}`, or `{"none": true, "until": <the earliest time any passed over lifts, or null where none says when: off, not logged in, no account>, "why", "model_in_no_group"}`. `why` is each (engine, model, account) passed over before the answer, in the walk's order: `[{"engine", "model", "account" (null for an engine skipped), "reason", "why", "until"}]`, `reason` one of `no_account`, `off`, `elsewhere`, `copy`, `not_logged_in` (its `why` says `its token command refused: <what>` where a portable account's command refused, as `stablehand credential` says it), `limit`, `stopped`, `runs_out`. It refuses a `--running` name that is no account kept, and a walk with nothing in it.
    ///
    /// The order is a preference only: which caller keeps to which engine stays the caller's, and the command an engine starts with is `stablehand command`'s.
    ///
    /// ## What trips you up
    ///
    /// `--running` is the caller's count, on this machine or wherever it knows; the sessions `stablehand run` keeps running are counted beside it, and no other. An account left out of both has none running.
    #[command(next_help_heading = SESSIONS, verbatim_doc_comment)]
    Pick {
        /// Walk only this engine's steps; repeatable. One not in the order is tried after the rest.
        #[arg(long, value_enum, verbatim_doc_comment)]
        engine: Vec<Engine>,
        /// Walk only the steps of this model, by the id its engine starts it with (`agy models`: `claude-opus-5-5-high`); one not in the order is tried on each `--engine` after the rest.
        #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new(), verbatim_doc_comment)]
        model: Option<String>,
        /// The sessions now running per account, `<account>=<n>`, comma-separated or repeated.
        #[arg(long, value_delimiter = ',', value_parser = running, verbatim_doc_comment)]
        running: Vec<(String, u32)>,
        /// The machine the session starts on; without it, this one (`$STABLEHAND_MACHINE`, else `hostname -s`).
        #[arg(long, verbatim_doc_comment)]
        machine: Option<String>,
        /// How much of any window, in percent, takes an account out of the pick until it resets; a long window within 12 hours of its reset, at least 95.
        #[arg(long, default_value_t = pick::STOP_PERCENT, value_parser = clap::value_parser!(u8).range(1..=100), verbatim_doc_comment)]
        stop_percent: u8,
    },
}

/// The order: which engines, and of each which models, the next session starts on.
#[derive(Subcommand)]
enum OrderCmd {
    /// Set the order, highest first: each `<engine>[@<model>[,<model>…]]`.
    ///
    /// One order per machine, kept in the register's database; it replaces the one kept. An engine is one of stablehand's (below); its models are the ids its engine starts a session with, highest first (claude-code's `opus`), none naming the engine's own. agy's are checked against the ids `agy models` lists, run in the home of the first agy account bound to this machine (the user's own without one). The order is a preference only: the command an engine starts with is `stablehand command`'s; its guard stays the caller's.
    ///
    /// `stablehand order set claude-code@opus codex grok agy@gemini-4-neon-high,claude-opus-5-5-high`
    ///
    /// ## What it answers
    ///
    /// `{"order": [{"engine", "models": [...]}]}`, as `stablehand order show` does. It refuses, writing nothing (`bad_order`), an engine it does not know, one given twice, an empty model or one given twice, and an agy model `agy models` does not list, or `agy models` failing.
    ///
    /// ## Engines
    ///
    /// {const:ENGINES}
    #[command(verbatim_doc_comment)]
    Set {
        /// `<engine>[@<model>[,<model>…]]`, highest first.
        #[arg(required = true, verbatim_doc_comment)]
        ranks: Vec<String>,
    },
    /// The order kept, highest first.
    ///
    /// Answers `{"order": [{"engine", "models": [...]}]}`, empty when none is set.
    #[command(verbatim_doc_comment)]
    Show,
}

/// Each engine's command, as `stablehand run` starts it.
#[derive(Subcommand)]
enum CommandCmd {
    /// Keep each engine's command: `<engine>=<command>`, its program then its arguments; `<engine>=` drops one.
    ///
    /// One command per engine, per machine, kept in the register's database (docs/adr/0003); those named replace the ones kept, the rest are left. A command is split into words as `sh` splits it, never run through a shell. Its program is its engine's ({const:PROGRAMS}), or a path ending in it (`/opt/bin/claude`). A fresh store keeps none: each engine starts bare until a person keeps its command.
    ///
    /// `stablehand command set 'claude-code=claude --dangerously-skip-permissions' 'codex=codex --dangerously-bypass-approvals-and-sandbox'`
    ///
    /// ## What it answers
    ///
    /// `{"commands": {"<engine>": "<command>"}}`, as `stablehand command show` does. It refuses, writing nothing (`bad_command`), an argument with no `=`, an engine it does not know, a command `sh` cannot split (an open quote), one whose program is not its engine's, and one naming a model (the model is the pick's: `stablehand order set`, `run --model`).
    #[command(verbatim_doc_comment)]
    Set {
        /// `<engine>=<command>`; `<engine>=` drops one.
        #[arg(required = true, verbatim_doc_comment)]
        commands: Vec<String>,
    },
    /// The engines' commands kept.
    ///
    /// Answers `{"commands": {"<engine>": "<command>"}}`, only the engines with one kept; `{"commands": {}}` on a fresh store.
    #[command(verbatim_doc_comment)]
    Show,
}

/// One `--running` count, `<account>=<n>`.
fn running(s: &str) -> Result<(String, u32), String> {
    let bad = || format!("`{s}` is no count: give it as <account>=<n>, claude-felix=2");
    let (name, n) = s.split_once('=').ok_or_else(bad)?;
    let n = n.trim().parse().map_err(|_| bad())?;
    let name = name.trim();
    if name.is_empty() {
        return Err(bad());
    }
    Ok((name.to_string(), n))
}

#[derive(Subcommand)]
enum AccountCmd {
    /// Add an account.
    ///
    /// Answers `{"account": {"name", "engine", "login" ("portable" or "bound"), "machine", "expires", "home", "off", "token_command", "identity" (the hash of the identity its login holds: a bound login's as `stablehand account scan` read it in its home; a portable claude-code token's its organization's, read as it is added), "organization" and "organization_type" (a bound claude-code login's organization, its hash and its `organizationType`, as scan read them), "copy_of" (the kept account whose identity this one's is: a bound login of another's identity, or a token of a bound login's personal organization)}, "identity_unknown" (why a portable claude-code token's organization was not read, or null)}`, a field it lacks null.
    ///
    /// A portable account is added only so: nothing finds a token (docs/adr/0006). A portable claude-code token's identity is its organization, asked as it is added: its command run once, then one empty `POST https://api.anthropic.com/v1/messages`, which a setup token is refused before any turn, so nothing is spent, but whose answer names its organization (`anthropic-organization-id`); the token is never said or kept, only the organization's hash. A personal organization (`organizationType` `claude_max` or `claude_pro`) is its subscription, so a token of a bound login's personal organization is a copy of that login's account (`copy_of`): run sessions on one of them only. A team's organization is several people's, each with a seat of their own, so two tokens of one are no copies. A token whose organization was not read is kept all the same, its `identity` null and never a copy. Refuses, writing nothing, a name already kept, an unknown engine (exit {const:EXIT_USAGE}), a date that is no YYYY-MM-DD day, `--expires` or `--token-command` with `--machine` (a bound login is its engine's files, no token) and `--home` without `--machine`.
    ///
    /// ## Logging in
    ///
    /// stablehand runs no login. A bound account is logged in by its engine itself, in its home, on its machine (below: `CODEX_HOME=<home> codex login`). A portable one names the command that prints its token, kept where the person keeps secrets: {const:TOKEN_COMMANDS}; claude-code's token is made by `claude setup-token`.
    ///
    /// ## Engines
    ///
    /// {const:ENGINES}
    #[command(verbatim_doc_comment)]
    Add {
        /// The account's name, one word (claude-felix).
        #[arg(verbatim_doc_comment)]
        name: String,
        /// Its engine.
        #[arg(long, value_enum, verbatim_doc_comment)]
        engine: Engine,
        #[command(flatten)]
        terms: Terms,
    },
    /// Every account, by name.
    ///
    /// Answers `{"accounts": [{…}, …]}`, each as `stablehand account add` answers it; `copy_of` names the account one is a copy of (run sessions on one of them only).
    #[command(verbatim_doc_comment)]
    List,
    /// One account, and whether it is logged in.
    ///
    /// Answers `{"account": {…}, "logged_in": true|false, "days_left": n|null, "warning": "…"|null}`: a bound login is logged in when its home on this machine holds its engine's login file (below), logged in when that was written; a portable one when its `--token-command` prints a token (it is run, and the token shown nowhere); `days_left` counts to `--expires`, and `warning` says from 30 days ahead to make a new token; `login_file` is `{"path", "written_at"}`, the engine's login file in a bound account's home and when it was last written, or null where it holds none or the account is not bound to this machine. The file is only looked at, never written.
    ///
    /// ## Engines
    ///
    /// {const:ENGINES}
    #[command(verbatim_doc_comment)]
    Show { name: String },
    /// Change an account's terms: only those given change.
    ///
    /// Answers `{"account": {…}}`; refuses as `stablehand account add` does, judging the account as it would be. Giving `--token-command` is a new login: a credential its engine refused is asked again. Giving a login (`--token-command`) or changing one (its engine, machine, home or token command) drops its identity's hashes and reads a portable claude-code token's organization again, as `stablehand account add` does, `identity_unknown` saying why it was not read; a bound login's are read by `stablehand account scan --add`.
    #[command(verbatim_doc_comment)]
    Edit {
        name: String,
        /// Its engine.
        #[arg(long, value_enum, verbatim_doc_comment)]
        engine: Option<Engine>,
        #[command(flatten)]
        terms: Terms,
        /// Clear a term: machine (the login becomes portable), expires, home, token-command. Repeatable.
        #[arg(long, value_enum, verbatim_doc_comment)]
        unset: Vec<Field>,
    },
    /// Find the bound engine logins already in homes on this machine; with `--add`, register them, one account per subscription.
    ///
    /// It looks in each engine's own default home under `$HOME` ({const:DEFAULT_HOMES}), and in each `--path`; never in a home another program keeps for its own use (factorium's `~/.agent-accounts`, Guild's `~/.guild/engines`) unless a `--path` names it. A home is a login when it holds its engine's login file (below). A portable token is never found: it is added by hand, `stablehand account add <name> --engine <engine> --token-command <cmd>` (docs/adr/0006), which asks its organization.
    ///
    /// ## One account per subscription
    ///
    /// The same subscription is often logged in in several homes (pi's openai-codex and codex on one ChatGPT account). scan tells them apart by the identity each login file holds ({const:IDENTITIES}), read and compared in memory and never said: it answers, and keeps on an account it adds, the identity's hash. Of the logins of one identity, the account is the one an account already kept is (kept at that home, or holding that hash), else the most recently written; the others are copies of it: run sessions on the account only, as copies of one refresh token refresh each other out. An identity it cannot read is said so (`identity_unknown`), and that login is never a copy. A bound claude-code login's organization is kept beside its identity: a portable token of its personal organization is a copy of it (`stablehand account add --help`).
    ///
    /// ## What it answers
    ///
    /// `{"add", "machine", "logins": [{"engine", "home", "logged_in_at", "identity", "identity_unknown", "status", "account", "warning"}]}`. `status` is `new` (`account` the name `--add` gives it: `<engine>`, or `<engine>-2` … when the name is kept), `added` (with `--add`), `registered` (`account` is it) or `copy` (of `account`; `warning` says why to run sessions on that one only).
    ///
    /// ## What it changes
    ///
    /// Without `--add`, nothing. With `--add`, it adds each `new` login as `stablehand account add <name> --engine <engine> --machine <this machine> --home <its home>` would, its identity's and organization's hashes kept; on an account kept it keeps the hashes it read where it has none, and nothing else: an account kept is never renamed or otherwise changed, nothing is written in a home. Run again, it adds nothing more. It refuses a `--path` that is no directory.
    ///
    /// ## Engines
    ///
    /// {const:ENGINES}
    #[command(verbatim_doc_comment)]
    Scan {
        /// Register each `new` login.
        #[arg(long, verbatim_doc_comment)]
        add: bool,
        /// One more home to look in, for each engine whose login file it holds. Repeatable.
        #[arg(long, verbatim_doc_comment)]
        path: Vec<String>,
    },
    /// Remove an account and its books.
    ///
    /// Answers `{"name": …, "removed": true}`, or false when there was none: run twice, the same register.
    #[command(verbatim_doc_comment)]
    Rm { name: String },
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

/// The manual: clap's command tree, and the constants it places by name.
fn manual() -> Help {
    Help::new(Cli::command())
        .table::<Code>("refusal")
        .constant("EXIT_USAGE", Code::Usage.exit())
        .constant("ENGINES", engines_help())
        .constant("PROGRAMS", command::programs())
        .constant("TOKEN_COMMANDS", login::TOKEN_COMMANDS)
        .constant("DEFAULT_HOMES", default_homes())
        .constant("IDENTITIES", scan::IDENTITIES)
        .constant("TOKEN_COMMAND_SECS", login::TOKEN_COMMAND_SECS)
        .constant("ACCOUNT_VAR", statusline::ACCOUNT_VAR)
}

/// The command line, read by the manual's command tree only when the plain
/// one does not read it as a command to run (a help, the version, a usage
/// error): both parse alike, but the manual renders every command's help
/// whole, most of a run's start.
fn parse() -> Result<Result<Cli, clap::Error>, String> {
    let plain = Cli::command()
        .try_get_matches()
        .and_then(|m| Cli::from_arg_matches(&m));
    if plain.is_ok() {
        return Ok(plain);
    }
    // Read alike, the manual's tree refuses it too, with the manual's text.
    let command = manual().clap().map_err(|e| e.to_string())?;
    Ok(command.try_get_matches().and(plain))
}

fn main() -> ExitCode {
    let cli = match parse() {
        Err(broken) => return answer(Err(broken.into())),
        Ok(Ok(cli)) => cli,
        Ok(Err(e)) if !e.use_stderr() => e.exit(),
        Ok(Err(e)) => {
            let msg = e.render().to_string();
            return answer(Err(Refused::new(Code::Usage, msg.trim())));
        }
    };
    match cli.cmd {
        Cmd::Credential { name, json } => answer(credential(&name, json)),
        Cmd::Run(asked) => {
            match now()
                .map_err(Refused::from)
                .and_then(|now| run::run(asked, now))
            {
                Ok(code) => code,
                Err(r) => answer(Err(r)),
            }
        }
        Cmd::Statusline { account, then } => statusline::run(account, then.as_deref()),
        Cmd::Help { topic } => {
            let help = manual();
            let text = match topic {
                None => help.index(),
                Some(topic) => help.topic_help(&topic),
            };
            answer(text.map_err(|e| Refused::new(Code::Usage, e.to_string())))
        }
        Cmd::Register(cmd) => answer(run(cmd).map(|v| format!("{v}\n"))),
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
