//! Codex's JSON-lines MCP status line server: adapts Codex status line
//! snapshots to the shared footer without reading Claude state or running
//! a shell.
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::process::ExitCode;

pub(super) const SERVER: &str = "stablehand-statusline";
pub(super) const TOOL: &str = "statusline";
const URI: &str = "ui://stablehand-statusline/footer";

use super::render::{bar, text, tree, width, window};

/// Serves MCP JSON-lines requests from stdin to stdout until EOF or output
/// closes, flushing after every reply.
pub(super) fn serve(compact: bool) -> ExitCode {
    let mut reader = std::io::stdin().lock();
    let mut writer = std::io::stdout().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if let Some(reply) = handle_line(&line, compact)
            && (writeln!(writer, "{reply}").is_err() || writer.flush().is_err())
        {
            break;
        }
    }
    ExitCode::SUCCESS
}

fn resource() -> Value {
    json!({
        "name": "footer",
        "uri": URI,
        "mimeType": "application/json",
    })
}

fn error_reply(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    })
}

fn handle_line(line: &[u8], compact: bool) -> Option<Value> {
    if line.iter().all(u8::is_ascii_whitespace) {
        return None;
    }
    let Ok(request) = serde_json::from_slice::<Value>(line) else {
        return Some(error_reply(Value::Null, -32700, "Parse error"));
    };
    let Some(obj) = request.as_object() else {
        return Some(error_reply(Value::Null, -32600, "Invalid Request"));
    };
    // JSON-RPC notifications omit `id` and expect no reply.
    let id = obj.get("id")?.clone();
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        return Some(error_reply(id, -32600, "Invalid Request"));
    };
    let params = &request["params"];
    if !params.is_null() && !params.is_object() {
        return Some(error_reply(id, -32602, "Invalid parameters"));
    }
    Some(match respond(method, params, compact) {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => error_reply(id, code, message),
    })
}

fn respond(method: &str, params: &Value, compact: bool) -> Result<Value, (i64, &'static str)> {
    match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2025-06-18",
            "capabilities": { "tools": {}, "resources": {} },
            "serverInfo": { "name": SERVER, "version": crate::VERSION },
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({
            "tools": [{
                "name": TOOL,
                "title": "Stablehand status line",
                "description": "Show the Codex footer.",
                "inputSchema": { "type": "object", "properties": {} },
                "_meta": {
                    "openai/ui": {
                        "entrypoints": [{ "type": "statusline", "resourceUri": URI }],
                    },
                },
            }],
        })),
        "tools/call" if params["name"] == TOOL => {
            Ok(json!({ "content": [{ "type": "text", "text": URI }] }))
        }
        "resources/list" => Ok(json!({ "resources": [resource()] })),
        "resources/templates/list" => Ok(json!({ "resourceTemplates": [] })),
        "resources/read" if params["uri"] == URI => {
            let state = &params["_meta"]["com.openai/codex-statusline-state"];
            let mut item = resource();
            item["text"] =
                Value::String(render(state, compact, crate::now().unwrap_or_default()).to_string());
            Ok(json!({ "contents": [item] }))
        }
        _ => Err((-32601, "Method not found")),
    }
}

fn render(state: &Value, compact: bool, now: u64) -> Value {
    let thread = &state["thread"];
    let model = &thread["model"];
    let cwd = text(&thread["workspace"]["cwd"]).unwrap_or("/");
    let mut row = bar(
        model,
        super::Engine::Codex,
        text(&model["reasoning_level"]),
        cwd,
    );
    let context = &thread["usage"]["context"];
    row.context = context["used_percentage"].as_f64().unwrap_or_else(|| {
        let size = context["context_window_size"].as_f64().unwrap_or_default();
        if size > 0. {
            context["used_tokens"].as_f64().unwrap_or_default() * 100. / size
        } else {
            0.
        }
    }) as u64;
    // Either slot may hold either window. Ignore separate limits, e.g.
    // for reviews. Neither the Claude books nor its account enter here.
    if let Some(quota) = state["account"]["rate_limits"]
        .as_array()
        .and_then(|list| list.iter().find(|q| q["limit_id"] == "codex"))
    {
        for key in ["primary_limit", "secondary_limit"] {
            let limit = &quota[key];
            let Some(used) = limit["used_percent"].as_f64() else {
                continue;
            };
            let at = limit["resets_at"].as_u64();
            match limit["window_minutes"].as_u64() {
                Some(300) => row.five = Some(window(used, at, now, false)),
                Some(10_080) => row.week = Some(window(used, at, now, true)),
                _ => {}
            }
        }
    }
    tree(row.line(width(state, 2), compact))
}
