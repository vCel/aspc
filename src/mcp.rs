use crate::ast::Spec;
use crate::checker::{compile_frozen, run_check, LayerMatcher};
use crate::hook::{eval_hook, HookEvent};
use crate::paths::RootPaths;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

pub struct Server {
    spec_path: PathBuf,
    root: RootPaths,
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn tool_text(text: String, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

impl Server {
    pub fn new(spec_path: &Path, root: &Path) -> Self {
        Self {
            spec_path: spec_path.to_path_buf(),
            root: RootPaths::new(root),
        }
    }

    /// The spec is reloaded on every call, so edits made while the server runs apply.
    fn spec(&self) -> Result<Spec, String> {
        crate::parser::load_repo_spec(&self.spec_path, &self.root.given)
    }

    /// Handles one JSON-RPC message; `None` for notifications.
    pub fn handle(&self, req: &Value) -> Option<Value> {
        let Some(obj) = req.as_object() else {
            return Some(rpc_error(Value::Null, -32600, "Invalid Request"));
        };
        let id = obj.get("id").cloned();
        let Some(method) = obj.get("method").and_then(Value::as_str) else {
            return Some(rpc_error(id.unwrap_or(Value::Null), -32600, "Invalid Request: missing method"));
        };
        let id = id?; // notification: no response
        let params = obj.get("params").cloned().unwrap_or(Value::Null);

        let result = match method {
            "initialize" => {
                let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or("");
                let version = if PROTOCOL_VERSIONS.contains(&asked) { asked } else { PROTOCOL_VERSIONS[0] };
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "aspc", "version": env!("CARGO_PKG_VERSION") }
                })
            }
            "ping" => json!({}),
            "tools/list" => json!({
                "tools": [
                    {
                        "name": "aspc_check",
                        "description": "Run deterministic static boundary, signature lock, and test checks across the repository.",
                        "inputSchema": { "type": "object", "properties": {} }
                    },
                    {
                        "name": "aspc_rules",
                        "description": "Get the .aspc rules that apply to a file path, plus any JIT context, before editing it.",
                        "inputSchema": {
                            "type": "object",
                            "properties": { "path": { "type": "string" } },
                            "required": ["path"]
                        }
                    },
                    {
                        "name": "aspc_explain",
                        "description": "Explain one aspc rule keyword (uses, import, !import, !ast, !regex, lock, test, cmds, ->). Use it only when a rule you were given is unclear.",
                        "inputSchema": {
                            "type": "object",
                            "properties": { "keyword": { "type": "string" } },
                            "required": ["keyword"]
                        }
                    }
                ]
            }),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(Value::Null);
                match name {
                    "aspc_check" => self.call_check(),
                    "aspc_rules" => {
                        let Some(path) = args.get("path").and_then(Value::as_str) else {
                            return Some(rpc_error(id, -32602, "aspc_rules needs a string `path` argument"));
                        };
                        self.call_rules(path)
                    }
                    "aspc_explain" => {
                        let Some(k) = args.get("keyword").and_then(Value::as_str) else {
                            return Some(rpc_error(id, -32602, "aspc_explain needs a string `keyword` argument"));
                        };
                        match crate::explain::explain(k) {
                            Ok(text) => tool_text(text, false),
                            Err(text) => tool_text(text, true),
                        }
                    }
                    "" => return Some(rpc_error(id, -32602, "tools/call needs a tool `name`")),
                    other => return Some(rpc_error(id, -32602, &format!("Unknown tool: {other}"))),
                }
            }
            other => return Some(rpc_error(id, -32601, &format!("Method not found: {other}"))),
        };
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }

    fn call_check(&self) -> Value {
        let spec = match self.spec() {
            Ok(s) => s,
            Err(e) => return tool_text(format!("spec error: {e}"), true),
        };
        match run_check(&spec, &self.root.given) {
            Ok(vs) if vs.is_empty() => tool_text("OK: 0 violations".into(), false),
            Ok(vs) => tool_text(
                format!(
                    "{} violation(s):\n{}",
                    vs.len(),
                    vs.iter().map(|v| v.render()).collect::<Vec<_>>().join("\n")
                ),
                false,
            ),
            Err(e) => tool_text(format!("check error: {e}"), true),
        }
    }

    fn call_rules(&self, raw_path: &str) -> Value {
        let spec = match self.spec() {
            Ok(s) => s,
            Err(e) => return tool_text(format!("spec error: {e}"), true),
        };
        let Some(rel) = self.root.inside(raw_path) else {
            return tool_text(format!("`{raw_path}` is outside the repository"), true);
        };
        let layers: Vec<_> = spec
            .layers
            .iter()
            .filter(|l| LayerMatcher::new(&l.globs).is_ok_and(|m| m.matches(&rel)))
            .cloned()
            .collect();
        let mut chunks = Vec::new();
        if !layers.is_empty() {
            chunks.push(compile_frozen(&Spec {
                layers,
                ..Default::default()
            }));
        }
        let ev = HookEvent {
            event: "read".into(),
            tool: Some("Read".into()),
            path: Some(rel.clone()),
            ..Default::default()
        };
        let verdict = eval_hook(&spec, &ev, &self.root);
        chunks.extend(verdict.inject);
        chunks.extend(verdict.prompts);
        if chunks.is_empty() {
            tool_text(format!("No aspc rules apply to `{rel}`."), false)
        } else {
            tool_text(chunks.join("\n---\n"), false)
        }
    }

    /// Handles one line: a message or a batch.
    pub fn handle_line(&self, raw: &str) -> Option<Value> {
        let req: Value = match serde_json::from_str(raw) {
            Ok(v) => v,
            Err(_) => return Some(rpc_error(Value::Null, -32700, "Parse error")),
        };
        match req {
            Value::Array(items) if items.is_empty() => Some(rpc_error(Value::Null, -32600, "Invalid Request: empty batch")),
            Value::Array(items) => {
                let out: Vec<Value> = items.iter().filter_map(|r| self.handle(r)).collect();
                (!out.is_empty()).then_some(Value::Array(out))
            }
            other => self.handle(&other),
        }
    }
}

pub fn serve_stdio(spec_path: &Path, root: &Path) -> Result<(), String> {
    let server = Server::new(spec_path, root);
    server.spec()?; // fail fast if the spec doesn't load at start
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let raw = line.map_err(|e| e.to_string())?;
        if raw.trim().is_empty() {
            continue;
        }
        if let Some(resp) = server.handle_line(&raw) {
            writeln!(stdout, "{resp}").map_err(|e| e.to_string())?;
            stdout.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(name: &str) -> (Server, PathBuf) {
        let d = std::env::temp_dir().join(format!("aspc-mcp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("repo.aspc"), "layer app src/**:\n  !regex TODO\n").unwrap();
        std::fs::write(d.join("src/a.ts"), "// TODO\n").unwrap();
        (Server::new(&d.join("repo.aspc"), &d), d)
    }

    #[test]
    fn json_rpc_errors() {
        let (s, d) = server("rpc");
        assert_eq!(s.handle_line("{bad").unwrap()["error"]["code"], -32700);
        assert_eq!(s.handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"nope"}"#).unwrap()["error"]["code"], -32601);
        assert_eq!(
            s.handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"zzz"}}"#).unwrap()["error"]["code"],
            -32602
        );
        assert!(s.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        let batch = s
            .handle_line(r#"[{"jsonrpc":"2.0","id":1,"method":"ping"},{"jsonrpc":"2.0","method":"x"}]"#)
            .unwrap();
        assert_eq!(batch.as_array().unwrap().len(), 1);
        let init = s
            .handle_line(r#"{"jsonrpc":"2.0","id":3,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#)
            .unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn tools_reload_and_scope() {
        let (s, d) = server("tools");
        let r = s
            .handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"aspc_rules","arguments":{"path":"./src/a.ts"}}}"#)
            .unwrap();
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("layer app"));
        let r = s
            .handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"aspc_rules","arguments":{"path":"../x"}}}"#)
            .unwrap();
        assert_eq!(r["result"]["isError"], true);
        std::fs::write(d.join("repo.aspc"), "layer app src/**:\n  !regex NOPE\n").unwrap();
        let r = s
            .handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"aspc_check"}}"#)
            .unwrap();
        assert_eq!(r["result"]["content"][0]["text"], "OK: 0 violations");
        let r = s
            .handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"aspc_explain","arguments":{"keyword":"uses"}}}"#)
            .unwrap();
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().starts_with("uses — "));
        let r = s
            .handle_line(r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"aspc_explain","arguments":{}}}"#)
            .unwrap();
        assert_eq!(r["error"]["code"], -32602);
        let _ = std::fs::remove_dir_all(d);
    }
}
