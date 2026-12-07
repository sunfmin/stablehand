//! A command is data (`agent-cli help handle`): what clap parses is the
//! `Request` sent as JSON, tagged `command` (and `verb`), read back the same.
use clap::Parser;
use serde_json::{Value, json};
use stablehand_core::request::Request;

#[derive(Parser)]
#[command(name = "stablehand")]
struct Cli {
    #[command(subcommand)]
    request: Request,
}

/// The JSON of the `Request` `args` parse to, after it is read back from it.
fn sent(args: &[&str]) -> Value {
    let cli = Cli::try_parse_from([&["stablehand"], args].concat()).unwrap();
    let wire = serde_json::to_value(&cli.request).unwrap();
    let back: Request = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&back).unwrap(), wire);
    wire
}

#[test]
fn each_command_is_one_tagged_object() {
    assert_eq!(
        sent(&["credential", "felix", "--json"]),
        json!({"command": "credential", "name": "felix", "json": true})
    );
    assert_eq!(
        sent(&["off", "felix", "--reason", "away"]),
        json!({"command": "off", "name": "felix", "reason": "away"})
    );
    assert_eq!(
        sent(&["order", "show"]),
        json!({"command": "order", "verb": "show"})
    );
    assert_eq!(
        sent(&[
            "account",
            "edit",
            "felix",
            "--home",
            "/h",
            "--unset",
            "token-command"
        ]),
        json!({"command": "account", "verb": "edit", "name": "felix", "engine": null,
               "machine": null, "expires": null, "home": "/h", "token_command": null,
               "unset": ["token_command"]})
    );
    assert_eq!(
        sent(&["pick", "--engine", "claude-code", "--running", "a=2"]),
        json!({"command": "pick", "engine": ["claude-code"], "model": null,
               "running": [["a", 2]], "machine": null, "stop_percent": 90})
    );
    assert_eq!(
        sent(&["run", "--bare", "claude", "-p", "hi"]),
        json!({"command": "run", "engine": null, "account": null, "model": null,
               "home": null, "bare": true, "line": ["claude", "-p", "hi"]})
    );
}
