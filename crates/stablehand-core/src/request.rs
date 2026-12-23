//! A command as data (`agent-cli help handle`): the binary parses the command
//! line into a `Request`, and the effect crate's `handle` answers it. Its JSON
//! is one object, tagged `command`, a command's verb tagged `verb`.
use crate::engine::Engine;
use clap::{Args, ValueEnum};
use serde::{Deserialize, Serialize};

/// A command, as `handle` takes it: each one a variant, its fields the
/// arguments it was given (their meaning is in the manual, `stablehand help`).
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Request {
    Credential {
        name: String,
        json: bool,
    },
    Run(Asked),
    Statusline {
        account: Option<String>,
        then: Option<String>,
    },
    /// The commands that read and change the register and the books, as one
    /// object beside the others.
    #[serde(untagged)]
    Register(Register),
}

/// The commands that read and change the register and the books.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Register {
    Login(Enroll),
    Default(Preference),
    Switch(Switch),
    Account {
        #[serde(flatten)]
        cmd: AccountCmd,
    },
    Command {
        #[serde(flatten)]
        cmd: CommandCmd,
    },
    Order {
        #[serde(flatten)]
        cmd: OrderCmd,
    },
    Off {
        name: String,
        reason: String,
    },
    On {
        name: String,
    },
    Read {
        name: Option<String>,
        now: bool,
    },
    Limit {
        name: String,
        window: Option<String>,
        resets_at: Option<String>,
    },
    Status {
        name: Option<String>,
    },
    Pick {
        engine: Vec<Engine>,
        model: Option<String>,
        /// The sessions running per account: `(account, n)`.
        running: Vec<(String, u32)>,
        machine: Option<String>,
        stop_percent: u8,
    },
}

/// `order`'s verbs.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "verb", rename_all = "snake_case")]
pub enum OrderCmd {
    Set { ranks: Vec<String> },
    Show,
}

/// `command`'s verbs.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "verb", rename_all = "snake_case")]
pub enum CommandCmd {
    Set { commands: Vec<String> },
    Show,
}

/// `account`'s verbs.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "verb", rename_all = "snake_case")]
pub enum AccountCmd {
    Add {
        name: String,
        engine: Engine,
        #[serde(flatten)]
        terms: Terms,
    },
    List,
    Show {
        name: String,
    },
    Edit {
        name: String,
        engine: Option<Engine>,
        #[serde(flatten)]
        terms: Terms,
        unset: Vec<Field>,
    },
    Scan {
        add: bool,
        path: Vec<String>,
    },
    Rm {
        name: String,
    },
}

/// How much of any window an account may have used and still take a new
/// session, in percent, unless `--stop-percent` says (Guild's
/// `STOP_PERCENT`, Felix 2026-11-16).
pub const STOP_PERCENT: u8 = 90;

fn managed_engine() -> impl clap::builder::TypedValueParser<Value = Engine> {
    use clap::builder::{PossibleValuesParser, TypedValueParser};
    PossibleValuesParser::new(
        [Engine::Codex, Engine::Agy]
            .iter()
            .filter_map(ValueEnum::to_possible_value),
    )
    .try_map(|s| clap::ValueEnum::from_str(&s, false))
}

/// A bound login registered after the engine signed in.
#[derive(Debug, Args, Serialize, Deserialize)]
pub struct Enroll {
    /// Engine to sign in to.
    #[arg(value_parser=managed_engine())]
    pub engine: Engine,
    /// A unique label for this login.
    #[arg(long)]
    pub name: String,
    /// Share history and settings with this engine's group. Omit for isolation.
    #[arg(long)]
    pub group: Option<String>,
    /// Ask the engine to sign in again in the same home.
    #[arg(long)]
    pub renew: bool,
}

#[derive(Debug, Args, Serialize, Deserialize)]
pub struct Preference {
    #[arg(value_parser=managed_engine())]
    pub engine: Engine,
    #[arg(long)]
    pub group: String,
    /// Pin future sessions in this group to this account.
    #[arg(long, conflicts_with = "auto")]
    pub account: Option<String>,
    /// Restore automatic selection.
    #[arg(long)]
    pub auto: bool,
}

#[derive(Debug, Args, Serialize, Deserialize)]
pub struct Switch {
    /// The new account.
    pub account: String,
    /// The stablehand PID printed at the start of a managed session.
    #[arg(long, required_unless_present = "from", conflicts_with = "from")]
    pub session: Option<u32>,
    /// Switch every managed session currently on this account.
    #[arg(long)]
    pub from: Option<String>,
}

/// What `run` was asked.
#[derive(Debug, Args, Serialize, Deserialize)]
pub struct Asked {
    /// Run a managed Codex or agy conversation in this group.
    #[arg(long, conflicts_with = "home")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Continue this exact conversation in the group.
    #[arg(long, requires = "group")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<String>,
    /// The engine, where the command is not its program.
    #[arg(long, value_enum, verbatim_doc_comment)]
    pub engine: Option<Engine>,
    /// Start on this account only.
    #[arg(long, verbatim_doc_comment)]
    pub account: Option<String>,
    /// Start on this model only, by the id its engine starts it with.
    #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new(), verbatim_doc_comment)]
    pub model: Option<String>,
    /// The engine's home: its home variable set to it, a bound account's login files linked into it; made if missing.
    #[arg(long, verbatim_doc_comment)]
    pub home: Option<String>,
    /// Start without the engine's kept command (`stablehand command show`): its bare program, or the command as given.
    #[arg(long, verbatim_doc_comment)]
    pub bare: bool,
    /// The engine's command and its arguments, after `--` where they start with `-`.
    #[arg(
        trailing_var_arg = true,
        allow_hyphen_values = true,
        verbatim_doc_comment
    )]
    // `line` in JSON: `command` is the `Request`'s tag.
    #[serde(rename = "line")]
    pub command: Vec<String>,
}

/// An account's terms as `add` and `edit` take them, each `Some` to set it.
#[derive(Debug, Default, Args, Serialize, Deserialize)]
pub struct Terms {
    /// The machine its bound login lives on; without it the login is portable.
    #[arg(long)]
    pub machine: Option<String>,
    /// When its portable token expires, YYYY-MM-DD (a portable login only).
    #[arg(long)]
    pub expires: Option<String>,
    /// Its bound login's home on --machine (a bound login only).
    #[arg(long)]
    pub home: Option<String>,
    /// The command that prints its portable token, the token its first line (a portable login only): `optokens get agent-account-claude-felix --field CLAUDE_CODE_OAUTH_TOKEN`. Run by `sh -c` with no input, each time a token is needed.
    #[arg(long)]
    pub token_command: Option<String>,
}

/// A term `edit --unset` clears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Machine,
    Expires,
    Home,
    TokenCommand,
}
