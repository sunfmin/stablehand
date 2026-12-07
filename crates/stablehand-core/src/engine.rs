//! The engines stablehand knows and how each logs in: facts, with no I/O.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// An agent program a session runs in (GLOSSARY.md "Engine"). The one list of
/// them: `--engine`'s values, its help and its refusal are derived from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Engine {
    ClaudeCode,
    Codex,
    Pi,
    Kimi,
    Agy,
    Grok,
    Dsh,
}

impl Engine {
    /// Its name, as `--engine` takes it.
    pub fn name(self) -> String {
        let value = clap::ValueEnum::to_possible_value(&self).expect("every engine is a value");
        value.get_name().to_string()
    }

    /// The line that starts a session of it, interactive (`stablehand run`
    /// with no command): its program first, the name `run` knows it by.
    pub fn start(self) -> &'static [&'static str] {
        use Engine::*;
        match self {
            ClaudeCode => &["claude"],
            Codex => &["codex"],
            Pi => &["pi"],
            Kimi => &["kimi"],
            Agy => &["agy"],
            Grok => &["grok"],
            // dsh boots a profile: its terminal one.
            Dsh => &["dsh", "tui"],
        }
    }

    /// The flags that name a session's model, the first the one `run` adds;
    /// none: the engine takes no model on its command line (dsh's is its
    /// profile's).
    pub fn model_flags(self) -> &'static [&'static str] {
        use Engine::*;
        match self {
            ClaudeCode | Pi | Agy => &["--model"],
            Codex | Kimi | Grok => &["--model", "-m"],
            Dsh => &[],
        }
    }

    /// The engine whose program is `program` (a path's last part): `claude`
    /// is claude-code's.
    pub fn of_program(program: &str) -> Option<Engine> {
        let name = std::path::Path::new(program).file_name()?.to_str()?;
        <Engine as clap::ValueEnum>::value_variants()
            .iter()
            .copied()
            .find(|e| e.start().first() == Some(&name))
    }

    /// How the engine logs in, its own way (docs/adr/0001 "Logins are the
    /// engine's own"): the one table of each engine's login facts.
    pub fn login(self) -> Login {
        use Engine::*;
        let (home_var, bound, token): (_, &[&str], Option<&[&str]>) = match self {
            ClaudeCode => (
                "CLAUDE_CONFIG_DIR",
                &["claude", "auth", "login"],
                Some(&["claude", "setup-token"]),
            ),
            Codex => ("CODEX_HOME", &["codex", "login"], None),
            Pi => ("PI_CODING_AGENT_DIR", &["pi"], None),
            Kimi => ("KIMI_CODE_HOME", &["kimi", "login"], None),
            Agy => ("HOME", &["agy"], None),
            Grok => ("GROK_HOME", &["grok", "login"], None),
            Dsh => ("DSH_HOME", &["dsh", "tui"], None),
        };
        let file = match self {
            ClaudeCode => ".credentials.json",
            Codex | Pi | Grok => "auth.json",
            Kimi => "credentials/kimi-code.json",
            Dsh => ".credentials.yaml",
            Agy => ".gemini/antigravity-cli/antigravity-oauth-token",
        };
        // Where the engine keeps its home when its home variable is unset,
        // under $HOME: where `account scan` looks.
        let default_home = match self {
            ClaudeCode => ".claude",
            Codex => ".codex",
            Pi => ".pi/agent",
            Kimi => ".kimi-code",
            Agy => "",
            Grok => ".grok",
            Dsh => ".dsh",
        };
        Login {
            home_var,
            default_home,
            bound,
            token,
            file,
            // The others read a token from where their own login put it, as
            // far as stablehand knows: their sessions start bound.
            token_var: (self == ClaudeCode).then_some("CLAUDE_CODE_OAUTH_TOKEN"),
        }
    }
}

/// An engine's login facts. agy, pi and dsh have no login command: started
/// bare in their home, they sign in on first use.
pub struct Login {
    /// The variable the engine reads for its home.
    pub home_var: &'static str,
    /// Its home without that variable, under `$HOME` (agy's is `$HOME` itself).
    pub default_home: &'static str,
    /// The command that logs a bound account in, run in its home.
    pub bound: &'static [&'static str],
    /// The file its login writes in its home: a bound home holding it is
    /// logged in.
    pub file: &'static str,
    /// The command that makes a long-lived token, where the engine has one:
    /// the person runs it and keeps the token where they keep secrets.
    pub token: Option<&'static [&'static str]>,
    /// The variable a session reads a portable token from, where the engine has one.
    pub token_var: Option<&'static str>,
}

impl Login {
    /// The file its login writes, in `home` (a bound account's `--home`), or
    /// where none is given in its default home under `user_home` (`$HOME`).
    pub fn file_in(&self, home: Option<&Path>, user_home: &Path) -> PathBuf {
        home.map_or_else(|| user_home.join(self.default_home), Path::to_path_buf)
            .join(self.file)
    }
}
