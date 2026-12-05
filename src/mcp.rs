//! Local, read-only MCP server using the running app's control channel.

use std::io::{self, BufRead, Write};

use serde_json::{Value, json};
use spotifast::single_instance::{self, Reply};

const PROTOCOL_VERSION: &str = "2025-11-25";
const NOW_PLAYING: &str = "now_playing";

pub(super) fn run() -> i32 {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { return 1 };
        let response = match serde_json::from_str::<Value>(&line) {
            Ok(request) => respond(&request),
            Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
        };
        if let Some(response) = response
            && let Err(error) = writeln!(out, "{response}").and_then(|()| out.flush())
        {
            return i32::from(error.kind() != io::ErrorKind::BrokenPipe);
        }
    }
    0
}

fn respond(request: &Value) -> Option<Value> {
    let id = request.get("id").unwrap_or(&Value::Null);
    let Some(method) = request["method"]
        .as_str()
        .filter(|_| request["jsonrpc"] == "2.0")
    else {
        return Some(error(id, -32600, "Invalid request"));
    };
    let id = request.get("id")?; // Notifications do not receive a reply.
    let result = match method {
        "initialize" => {
            let version = match request["params"]["protocolVersion"].as_str() {
                Some(version @ ("2024-11-05" | "2025-03-26" | "2025-06-18")) => version,
                _ => PROTOCOL_VERSION,
            };
            json!({
                "protocolVersion": version,
                "serverInfo": { "name": "spotifast", "version": env!("CARGO_PKG_VERSION") },
                "capabilities": { "tools": {} }
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": [{
            "name": NOW_PLAYING,
            "description": "Read the current song, artist, and playback position from Spotifast.",
            "inputSchema": { "type": "object", "additionalProperties": false },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
        }] }),
        "tools/call" => {
            let params = &request["params"];
            let no_arguments = params
                .get("arguments")
                .is_none_or(|args| args.as_object().is_some_and(|args| args.is_empty()));
            if params["name"] != NOW_PLAYING || !no_arguments {
                return Some(error(
                    id,
                    -32602,
                    "Expected the now_playing tool with no arguments",
                ));
            }
            let (text, failed) = match single_instance::send("nowplaying") {
                Ok(Reply::NowPlaying(snapshot)) => (super::format_now_playing(&snapshot), false),
                _ => ("Open Spotifast to read the current song.".to_owned(), true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}
