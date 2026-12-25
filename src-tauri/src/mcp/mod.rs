//! mcp/mod.rs — Loopback Token-Authenticated HTTP MCP Server for Joren
//!
//! Inspired by `walidboulanouar/freefall` (MIT License).
//!
//! Security invariants:
//! - Binds strictly to loopback (`127.0.0.1:<port>`, default `8766`). Non-loopback hosts are rejected.
//! - Generates a cryptographically random 32-byte (64-hex-char) bearer token per server start.
//! - Validates `Authorization: Bearer <token>` using constant-time byte comparison on every `POST /mcp`.
//! - Returns `401 Unauthorized` with `WWW-Authenticate: Bearer` on missing or mismatched tokens.
//! - Zero external web-framework dependencies (pure `tokio::net::TcpListener`).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

pub const DEFAULT_MCP_PORT: u16 = 8766;
const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

/// Snapshot of the local MCP server state returned to the UI and IPC callers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpStatus {
    pub running: bool,
    pub host: String,
    pub port: u16,
    pub endpoint: String,
    pub token: Option<String>,
    pub tool_count: usize,
    pub error: Option<String>,
}

struct McpRuntimeState {
    running: bool,
    host: String,
    port: u16,
    token: Option<String>,
    error: Option<String>,
    shutdown_tx: Option<watch::Sender<bool>>,
}

impl Default for McpRuntimeState {
    fn default() -> Self {
        Self {
            running: false,
            host: "127.0.0.1".to_string(),
            port: DEFAULT_MCP_PORT,
            token: None,
            error: None,
            shutdown_tx: None,
        }
    }
}

lazy_static::lazy_static! {
    static ref GLOBAL_MCP_STATE: Arc<Mutex<McpRuntimeState>> =
        Arc::new(Mutex::new(McpRuntimeState::default()));
}

/// Validates that the configured bind host is strictly a loopback address.
pub fn validate_loopback_host(host: &str) -> Result<(), String> {
    let trimmed = host.trim().to_ascii_lowercase();
    if trimmed == "localhost" {
        return Ok(());
    }
    match trimmed.parse::<IpAddr>() {
        Ok(ip) if ip.is_loopback() => Ok(()),
        _ => Err(format!(
            "Refusing to bind MCP server to non-loopback host '{}'. Only 127.0.0.1 / ::1 / localhost are permitted.",
            host
        )),
    }
}

/// Constant-time byte slice equality check to prevent timing attacks on bearer token comparison.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Generates a 32-byte (64 lowercase hex char) bearer token from two UUIDv4 values.
pub fn generate_bearer_token() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

/// Extracts bearer token from an HTTP `Authorization` header value.
pub fn extract_bearer_token(auth_header: &str) -> Option<&str> {
    let trimmed = auth_header.trim();
    if trimmed.len() < 7 {
        return None;
    }
    let (scheme, rest) = trimmed.split_at(6);
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = rest.strip_prefix(' ')?;
    let token = token.trim();
    if token.is_empty() {
        None
    } else {
        Some(token)
    }
}

/// Returns the canonical 9 MCP tool definitions exposed by Joren.
pub fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "joren_observe",
            "description": "Observe the active desktop window, scrubbed UI Automation controls, and a base64 JPEG screenshot.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "include_screenshot": { "type": "boolean", "description": "Include base64 JPEG screenshot (default true)" },
                    "max_controls": { "type": "integer", "description": "Maximum UIA controls to return (default 80)" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "joren_run_task",
            "description": "Dispatch a Joren desktop task in guide, background, or execute mode.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "goal": { "type": "string", "description": "High-level task description" },
                    "mode": { "type": "string", "enum": ["guide", "background", "execute"], "description": "Execution mode" },
                    "max_steps": { "type": "integer", "description": "Optional step cap (1-25)" }
                },
                "required": ["goal"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "joren_task_status",
            "description": "Query status and progress of a specific task from TaskRuntime.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task_id": { "type": "string", "description": "Authoritative task ID" }
                },
                "required": ["task_id"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "joren_tasks",
            "description": "List all currently active tasks managed by TaskRuntime.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        }),
        json!({
            "name": "joren_act",
            "description": "Execute a UI Automation control action or overlay command.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "enum": ["uia", "overlay"], "description": "Action kind (default 'uia')" },
                    "id": { "type": "integer", "description": "Target UIA control index" },
                    "action": { "type": "string", "description": "Action name (click/invoke/focus/set_value/toggle/draw/clear)" },
                    "value": { "type": "string", "description": "Optional text value for set_value" },
                    "commands": { "type": "array", "description": "Overlay commands when kind='overlay'" }
                },
                "additionalProperties": true
            }
        }),
        json!({
            "name": "joren_point",
            "description": "Draw a visual overlay pointer/arrow at screen coordinates or a UIA control target.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "x": { "type": "number", "description": "Target X coordinate" },
                    "y": { "type": "number", "description": "Target Y coordinate" },
                    "control_id": { "type": "integer", "description": "Optional UIA control ID to point at" },
                    "label": { "type": "string", "description": "Optional callout label" },
                    "duration_ms": { "type": "integer", "description": "Optional auto-clear delay in milliseconds" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "joren_overlay_draw",
            "description": "Draw declarative overlay commands (box, arrow, label, step, circle, clear).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "commands": {
                        "type": "array",
                        "description": "Array of overlay draw primitives",
                        "items": { "type": "object" }
                    },
                    "ttl_ms": { "type": "integer", "description": "Optional TTL in milliseconds" }
                },
                "required": ["commands"],
                "additionalProperties": false
            }
        }),
        json!({
            "name": "joren_stop",
            "description": "Emergency stop: pauses AI computer control, clears the overlay, and stops any live voice session.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "reason": { "type": "string", "description": "Optional stop reason" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "joren_set_mode",
            "description": "Set Joren computer-control execution mode: 'guide', 'background', or 'execute'.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mode": { "type": "string", "enum": ["guide", "background", "execute"] }
                },
                "required": ["mode"],
                "additionalProperties": false
            }
        }),
    ]
}

fn build_status(state: &McpRuntimeState) -> McpStatus {
    McpStatus {
        running: state.running,
        host: state.host.clone(),
        port: state.port,
        endpoint: format!("http://{}:{}/mcp", state.host, state.port),
        token: state.token.clone(),
        tool_count: tool_definitions().len(),
        error: state.error.clone(),
    }
}

/// Returns the current MCP server status snapshot.
pub fn status() -> McpStatus {
    let guard = GLOBAL_MCP_STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    build_status(&guard)
}

/// Stops the running MCP server if active and releases the loopback port.
pub fn stop() -> McpStatus {
    let shutdown_tx = {
        let mut guard = GLOBAL_MCP_STATE
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.running = false;
        guard.token = None;
        guard.shutdown_tx.take()
    };
    if let Some(tx) = shutdown_tx {
        let _ = tx.send(true);
    }
    status()
}

/// Starts the loopback token-authenticated MCP HTTP server on `127.0.0.1:<port>`.
pub async fn start(app: AppHandle, port: u16) -> Result<McpStatus, String> {
    validate_loopback_host("127.0.0.1")?;

    // Stop any previous listener cleanly before rebinding.
    let _ = stop();
    tokio::time::sleep(std::time::Duration::from_millis(30)).await;

    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let listener = TcpListener::bind(addr).await.map_err(|e| {
        let msg = format!("Failed to bind MCP server on {}: {}", addr, e);
        if let Ok(mut guard) = GLOBAL_MCP_STATE.lock() {
            guard.running = false;
            guard.error = Some(msg.clone());
        }
        msg
    })?;

    let token = generate_bearer_token();
    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

    let snapshot = {
        let mut guard = GLOBAL_MCP_STATE
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.running = true;
        guard.host = "127.0.0.1".to_string();
        guard.port = port;
        guard.token = Some(token.clone());
        guard.error = None;
        guard.shutdown_tx = Some(shutdown_tx);
        build_status(&guard)
    };

    let token_arc = Arc::new(token);
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                accept_res = listener.accept() => {
                    match accept_res {
                        Ok((stream, _peer)) => {
                            let app_c = app.clone();
                            let tok_c = token_arc.clone();
                            tokio::spawn(async move {
                                if let Err(e) = handle_connection(stream, app_c, tok_c, port).await {
                                    eprintln!("[MCP] Connection error: {}", e);
                                }
                            });
                        }
                        Err(e) => {
                            eprintln!("[MCP] Accept error: {}", e);
                            break;
                        }
                    }
                }
            }
        }
    });

    Ok(snapshot)
}

struct HttpRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

async fn read_http_request(stream: &mut TcpStream) -> Result<Option<HttpRequest>, String> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];

    let header_end = loop {
        if buf.len() > MAX_HEADER_BYTES {
            return Err("HTTP headers exceeded maximum allowed size".to_string());
        }
        let n = stream.read(&mut chunk).await.map_err(|e| e.to_string())?;
        if n == 0 {
            return if buf.is_empty() {
                Ok(None)
            } else {
                Err("Unexpected EOF while reading HTTP headers".to_string())
            };
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
    };

    let header_bytes = &buf[..header_end];
    let body_start = header_end + 4;
    let header_str = std::str::from_utf8(header_bytes)
        .map_err(|_| "Invalid UTF-8 in HTTP headers".to_string())?;

    let mut lines = header_str.split("\r\n");
    let request_line = lines
        .next()
        .ok_or_else(|| "Missing HTTP request line".to_string())?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_ascii_uppercase();
    let raw_target = parts.next().unwrap_or("/");
    let path = raw_target
        .split('?')
        .next()
        .unwrap_or("/")
        .to_string();

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let content_length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    if content_length > MAX_BODY_BYTES {
        return Err("HTTP request body exceeded maximum allowed size".to_string());
    }

    let mut body = buf[body_start..].to_vec();
    while body.len() < content_length {
        let to_read = (content_length - body.len()).min(chunk.len());
        let n = stream
            .read(&mut chunk[..to_read])
            .await
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("Unexpected EOF while reading HTTP body".to_string());
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);

    Ok(Some(HttpRequest {
        method,
        path,
        headers,
        body,
    }))
}

async fn write_http_response(
    stream: &mut TcpStream,
    status_code: u16,
    reason: &str,
    extra_headers: &[(&str, &str)],
    json_body: &Value,
) -> Result<(), String> {
    let body_bytes = serde_json::to_vec(json_body).map_err(|e| e.to_string())?;
    let mut resp = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\n",
        status_code,
        reason,
        body_bytes.len()
    );
    for (k, v) in extra_headers {
        resp.push_str(&format!("{}: {}\r\n", k, v));
    }
    resp.push_str("\r\n");
    stream
        .write_all(resp.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    stream
        .write_all(&body_bytes)
        .await
        .map_err(|e| e.to_string())?;
    let _ = stream.flush().await;
    Ok(())
}

async fn handle_connection(
    mut stream: TcpStream,
    app: AppHandle,
    expected_token: Arc<String>,
    port: u16,
) -> Result<(), String> {
    let Some(req) = read_http_request(&mut stream).await? else {
        return Ok(());
    };

    if req.method == "GET" && req.path == "/health" {
        return write_http_response(
            &mut stream,
            200,
            "OK",
            &[],
            &json!({
                "ok": true,
                "server": "joren-mcp",
                "host": "127.0.0.1",
                "port": port,
                "tools": tool_definitions().len()
            }),
        )
        .await;
    }

    if req.path != "/mcp" {
        return write_http_response(
            &mut stream,
            404,
            "Not Found",
            &[],
            &json!({ "error": "Not found. Use GET /health or POST /mcp." }),
        )
        .await;
    }

    if req.method != "POST" {
        return write_http_response(
            &mut stream,
            405,
            "Method Not Allowed",
            &[("Allow", "POST")],
            &json!({ "error": "Method not allowed. Use POST /mcp." }),
        )
        .await;
    }

    // Strict constant-time Bearer authentication
    let presented = req
        .headers
        .get("authorization")
        .and_then(|v| extract_bearer_token(v));
    let authorized = match presented {
        Some(tok) => constant_time_eq(tok.as_bytes(), expected_token.as_bytes()),
        None => false,
    };
    if !authorized {
        return write_http_response(
            &mut stream,
            401,
            "Unauthorized",
            &[("WWW-Authenticate", "Bearer")],
            &json!({
                "jsonrpc": "2.0",
                "error": {
                    "code": -32001,
                    "message": "Unauthorized: valid Authorization: Bearer <token> header required."
                },
                "id": null
            }),
        )
        .await;
    }

    let payload: Value = match serde_json::from_slice(&req.body) {
        Ok(v) => v,
        Err(e) => {
            return write_http_response(
                &mut stream,
                400,
                "Bad Request",
                &[],
                &json!({
                    "jsonrpc": "2.0",
                    "error": { "code": -32700, "message": format!("Parse error: {}", e) },
                    "id": null
                }),
            )
            .await;
        }
    };

    let response = handle_json_rpc(&app, payload).await;
    write_http_response(&mut stream, 200, "OK", &[], &response).await
}

fn rpc_ok(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn rpc_err(id: Value, code: i32, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into()
        }
    })
}

fn tool_text_result(payload: &Value, is_error: bool) -> Value {
    json!({
        "content": [
            {
                "type": "text",
                "text": serde_json::to_string_pretty(payload).unwrap_or_else(|_| payload.to_string())
            }
        ],
        "structuredContent": payload,
        "isError": is_error
    })
}

/// Processes a single JSON-RPC 2.0 request for `initialize`, `tools/list`, or `tools/call`.
pub async fn handle_json_rpc(app: &AppHandle, payload: Value) -> Value {
    let id = payload.get("id").cloned().unwrap_or(Value::Null);
    let method = payload
        .get("method")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let params = payload.get("params").cloned().unwrap_or_else(|| json!({}));

    match method {
        "initialize" => rpc_ok(
            id,
            json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": { "listChanged": false }
                },
                "serverInfo": {
                    "name": "joren-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        ),
        "notifications/initialized" => rpc_ok(id, json!({})),
        "tools/list" => rpc_ok(id, json!({ "tools": tool_definitions() })),
        "tools/call" => {
            let name = match params.get("name").and_then(|v| v.as_str()) {
                Some(n) if !n.trim().is_empty() => n.trim(),
                _ => return rpc_err(id, -32602, "Missing required 'params.name' field"),
            };
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match execute_tool(app, name, &arguments).await {
                Ok(val) => rpc_ok(id, tool_text_result(&val, false)),
                Err(err) => rpc_ok(id, tool_text_result(&json!({ "error": err }), true)),
            }
        }
        other => rpc_err(id, -32601, format!("Method not found: '{}'", other)),
    }
}

fn parse_color(val: Option<&Value>) -> u32 {
    match val {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(crate::overlay::DEFAULT_ACCENT_COLOR as u64) as u32,
        Some(Value::String(s)) => {
            let clean = s.trim().trim_start_matches('#');
            if clean.len() == 6 {
                u32::from_str_radix(clean, 16)
                    .map(|rgb| 0xFF00_0000 | rgb)
                    .unwrap_or(crate::overlay::DEFAULT_ACCENT_COLOR)
            } else if clean.len() == 8 {
                u32::from_str_radix(clean, 16).unwrap_or(crate::overlay::DEFAULT_ACCENT_COLOR)
            } else {
                crate::overlay::DEFAULT_ACCENT_COLOR
            }
        }
        _ => crate::overlay::DEFAULT_ACCENT_COLOR,
    }
}

fn schedule_auto_clear(ttl_ms: u64) {
    let clamped = ttl_ms.clamp(100, 300_000);
    let gen = crate::overlay::current_generation();
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(clamped)).await;
            if crate::overlay::current_generation() == gen {
                let _ = crate::overlay::clear();
            }
        });
    }
}

fn overlay_result_with_status(applied: usize) -> Value {
    let st = crate::overlay::status();
    json!({
        "ok": true,
        "applied": applied,
        "visible": st.visible,
        "active": st.active,
        "shape_count": st.shape_count,
        "active_shapes": st.active_shapes,
        "numbers_shown": st.numbers_shown,
        "excluded_from_capture": st.excluded_from_capture
    })
}

/// Applies overlay draw commands expressed either as declarative grammar strings
/// or as structured JSON objects (`box`, `circle`, `line`, `arrow`, `step`, `label`, `number`, `pointer`, `erase`, `clear`).
pub fn apply_overlay_commands(commands: &Value) -> Result<Value, String> {
    let arr = match commands {
        Value::Array(a) => a,
        Value::String(line) => {
            let count = crate::overlay::draw(vec![line.clone()])?;
            return Ok(overlay_result_with_status(count));
        }
        other => {
            return Err(format!(
                "Invalid overlay commands payload: expected array or string, got {}",
                other
            ));
        }
    };

    let mut string_cmds = Vec::new();
    let mut parsed_cmds = Vec::new();

    for item in arr {
        match item {
            Value::String(line) => string_cmds.push(line.clone()),
            Value::Object(obj) => {
                let kind = obj
                    .get("kind")
                    .or_else(|| obj.get("type"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                let color = parse_color(obj.get("color"));
                let id = obj.get("id").and_then(|v| v.as_str()).map(|s| s.to_string());
                let i32_field = |k: &str| obj.get(k).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                let i32_any = |keys: &[&str]| -> i32 {
                    for k in keys {
                        if let Some(v) = obj.get(*k).and_then(|v| v.as_i64()) {
                            return v as i32;
                        }
                    }
                    0
                };

                let cmd = match kind.as_str() {
                    "box" => crate::overlay::OverlayCommand::Box {
                        x: i32_field("x"),
                        y: i32_field("y"),
                        w: i32_any(&["w", "width"]),
                        h: i32_any(&["h", "height"]),
                        color,
                        id,
                        label: obj.get("label").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    },
                    "circle" => crate::overlay::OverlayCommand::Circle {
                        cx: i32_any(&["cx", "x"]),
                        cy: i32_any(&["cy", "y"]),
                        r: obj.get("r").or_else(|| obj.get("radius")).and_then(|v| v.as_i64()).unwrap_or(18) as i32,
                        color,
                        id,
                    },
                    "line" => crate::overlay::OverlayCommand::Line {
                        x1: i32_any(&["x1", "from_x", "x"]),
                        y1: i32_any(&["y1", "from_y", "y"]),
                        x2: i32_any(&["x2", "to_x", "targetX", "target_x"]),
                        y2: i32_any(&["y2", "to_y", "targetY", "target_y"]),
                        color,
                        id,
                    },
                    "arrow" => crate::overlay::OverlayCommand::Arrow {
                        x1: i32_any(&["x1", "from_x", "x"]),
                        y1: i32_any(&["y1", "from_y", "y"]),
                        x2: i32_any(&["x2", "to_x", "targetX", "target_x"]),
                        y2: i32_any(&["y2", "to_y", "targetY", "target_y"]),
                        color,
                        id,
                    },
                    "step" => crate::overlay::OverlayCommand::Step {
                        k: i32_field("k"),
                        x: i32_field("x"),
                        y: i32_field("y"),
                        text: obj.get("text").or_else(|| obj.get("label")).and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        color,
                        id,
                    },
                    "label" => crate::overlay::OverlayCommand::Label {
                        x: i32_field("x"),
                        y: i32_field("y"),
                        text: obj.get("text").or_else(|| obj.get("label")).and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        color,
                        id,
                    },
                    "number" => {
                        let n_raw = obj.get("n").and_then(|v| v.as_u64()).unwrap_or(0);
                        if !(1..=crate::overlay::MAX_VOICE_PICK_NUMBER as u64).contains(&n_raw) {
                            return Err(format!(
                                "Overlay number badge must be in 1..={}, got {}",
                                crate::overlay::MAX_VOICE_PICK_NUMBER, n_raw
                            ));
                        }
                        crate::overlay::OverlayCommand::Number {
                            n: n_raw as u32,
                            x: i32_field("x"),
                            y: i32_field("y"),
                            label: obj.get("label").and_then(|v| v.as_str()).map(|s| s.to_string()),
                        }
                    }
                    "pointer" => crate::overlay::OverlayCommand::Pointer {
                        x: i32_field("x"),
                        y: i32_field("y"),
                        tap: obj.get("tap").and_then(|v| v.as_bool()).unwrap_or(false),
                    },
                    "erase" => {
                        let target_id = id
                            .map(|s| s.trim().trim_start_matches('@').to_string())
                            .filter(|s| !s.is_empty())
                            .ok_or_else(|| "Overlay erase command requires a non-empty 'id'".to_string())?;
                        crate::overlay::OverlayCommand::Erase { id: target_id }
                    }
                    "clear" => crate::overlay::OverlayCommand::Clear,
                    other => return Err(format!("Unsupported overlay command kind '{}'", other)),
                };
                parsed_cmds.push(cmd);
            }
            other => {
                return Err(format!("Invalid overlay command item: {}", other));
            }
        }
    }

    let mut total = 0usize;
    if !string_cmds.is_empty() {
        total += crate::overlay::draw(string_cmds)?;
    }
    if !parsed_cmds.is_empty() {
        total += crate::overlay::draw_parsed(parsed_cmds)?;
    }
    Ok(overlay_result_with_status(total))
}

fn parse_mode(mode: &str) -> Result<crate::tools::domains::computer_vision::ControlMode, String> {
    match mode.trim().to_ascii_lowercase().as_str() {
        "guide" => Ok(crate::tools::domains::computer_vision::ControlMode::Guide),
        "background" => Ok(crate::tools::domains::computer_vision::ControlMode::Background),
        "execute" => Ok(crate::tools::domains::computer_vision::ControlMode::Execute),
        other => Err(format!(
            "Invalid mode '{}'. Expected 'guide', 'background', or 'execute'.",
            other
        )),
    }
}

async fn execute_tool(app: &AppHandle, name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "joren_observe" => {
            let include_screenshot = args
                .get("include_screenshot")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let max_controls = args
                .get("max_controls")
                .and_then(|v| v.as_u64())
                .unwrap_or(80)
                .clamp(1, 500) as usize;

            let active_window = {
                #[cfg(target_os = "windows")]
                {
                    use crate::tools::domains::computer_platform::ComputerPlatform;
                    crate::tools::domains::computer_platform::WindowsPlatformAdapter::new()
                        .get_active_window()
                        .ok()
                        .flatten()
                }
                #[cfg(not(target_os = "windows"))]
                {
                    Option::<crate::tools::domains::computer_platform::PlatformWindowInfo>::None
                }
            };
            let controls = crate::uia::uia_list_controls(None, max_controls).unwrap_or_default();
            let screenshot = if include_screenshot {
                crate::screen::take_screenshot_cmd().await.ok()
            } else {
                None
            };

            Ok(json!({
                "active_window": active_window,
                "controls": controls,
                "screenshot_jpeg_data_url": screenshot
            }))
        }

        "joren_run_task" => {
            let goal = args
                .get("goal")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Missing required 'goal' string".to_string())?
                .to_string();
            let mode = args
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or("guide")
                .to_string();
            let max_steps = args
                .get("max_steps")
                .and_then(|v| v.as_u64())
                .unwrap_or(10)
                .clamp(1, 25) as usize;

            let parsed_mode = parse_mode(&mode)?;
            crate::tools::domains::computer_vision::set_control_mode(parsed_mode);

            let task_runtime = app
                .try_state::<crate::task::TaskRuntime>()
                .ok_or_else(|| "TaskRuntime not initialized".to_string())?;
            let task_id = task_runtime
                .create_task(
                    crate::task::TaskType::Custom(format!("mcp_{}", mode)),
                    goal.clone(),
                    crate::events::EventCorrelation::default(),
                    crate::task::TaskOwner::User,
                )
                .await;

            let app_clone = app.clone();
            let tid_clone = task_id.clone();
            tokio::spawn(async move {
                let rt_state = app_clone.try_state::<crate::task::TaskRuntime>();
                if let Some(ref rt) = rt_state {
                    let _ = rt.start_task(&tid_clone).await;
                }
                let router = match app_clone.try_state::<crate::tools::ToolRouter>() {
                    Some(r) => (*r).clone(),
                    None => {
                        if let Some(ref rt) = rt_state {
                            let _ = rt
                                .fail_task(&tid_clone, "ToolRouter not initialized")
                                .await;
                        }
                        return;
                    }
                };
                let req = crate::tools::ToolRequest::new(
                    "computer.run_vision_task".to_string(),
                    json!({ "goal": goal, "max_steps": max_steps }),
                    crate::events::EventCorrelation {
                        task_id: Some(tid_clone.to_string()),
                        ..Default::default()
                    },
                );
                let result = router.execute(req).await;
                if let Some(ref rt) = rt_state {
                    if result.is_success() {
                        let summary = result
                            .data
                            .as_ref()
                            .and_then(|d| d.get("summary"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("Task completed")
                            .to_string();
                        let _ = rt.complete_task(&tid_clone, summary).await;
                    } else {
                        let err = result
                            .error
                            .clone()
                            .unwrap_or_else(|| "Task execution failed".to_string());
                        let _ = rt.fail_task(&tid_clone, err).await;
                    }
                }
            });

            Ok(json!({
                "accepted": true,
                "task_id": task_id.to_string(),
                "mode": mode,
                "goal": args.get("goal")
            }))
        }

        "joren_task_status" => {
            let task_id = args
                .get("task_id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "Missing required 'task_id'".to_string())?;
            let task_runtime = app
                .try_state::<crate::task::TaskRuntime>()
                .ok_or_else(|| "TaskRuntime not initialized".to_string())?;
            let tid = crate::events::TaskId::from_string(task_id.to_string());
            let snap = task_runtime.get_task(&tid).await;
            Ok(json!({ "task": snap }))
        }

        "joren_tasks" => {
            let task_runtime = app
                .try_state::<crate::task::TaskRuntime>()
                .ok_or_else(|| "TaskRuntime not initialized".to_string())?;
            let tasks = task_runtime.list_active_tasks().await;
            Ok(json!({ "count": tasks.len(), "tasks": tasks }))
        }

        "joren_act" => {
            let kind = args
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("uia");
            if kind.eq_ignore_ascii_case("overlay") {
                let cmds = args
                    .get("commands")
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                let res = apply_overlay_commands(&cmds)?;
                Ok(json!({ "ok": true, "overlay": res }))
            } else {
                let ref_id = if let Some(r) = args.get("ref_id").and_then(|v| v.as_str()) {
                    r.to_string()
                } else if let Some(idx) = args.get("id").and_then(|v| v.as_u64()) {
                    let controls = crate::uia::uia_list_controls(None, 200).unwrap_or_default();
                    controls
                        .into_iter()
                        .find(|c| c.index as u64 == idx)
                        .map(|c| c.ref_id)
                        .ok_or_else(|| format!("UIA control index {} not found", idx))?
                } else {
                    return Err("Missing required UIA control 'ref_id' or 'id'".to_string());
                };
                let action = args
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("invoke");
                let value = args.get("value").and_then(|v| v.as_str());
                let res = crate::uia::uia_act_control(&ref_id, action, value)?;
                Ok(json!({ "ok": true, "result": res }))
            }
        }

        "joren_point" => {
            let label = args
                .get("label")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let (x, y) = if let (Some(cx), Some(cy)) = (
                args.get("x").and_then(|v| v.as_i64()),
                args.get("y").and_then(|v| v.as_i64()),
            ) {
                (cx as i32, cy as i32)
            } else if let Some(ref_id) = args.get("ref_id").and_then(|v| v.as_str()) {
                let controls = crate::uia::uia_list_controls(None, 300).unwrap_or_default();
                let target = controls
                    .iter()
                    .find(|c| c.ref_id == ref_id)
                    .ok_or_else(|| format!("UIA control '{}' not found", ref_id))?;
                (target.center_x, target.center_y)
            } else if let Some(cid) = args.get("control_id").and_then(|v| v.as_u64()) {
                let controls = crate::uia::uia_list_controls(None, 300).unwrap_or_default();
                let target = controls
                    .iter()
                    .find(|c| c.index as u64 == cid)
                    .ok_or_else(|| format!("UIA control {} not found", cid))?;
                (target.center_x, target.center_y)
            } else {
                return Err("Provide ('x', 'y'), 'ref_id', or 'control_id'".to_string());
            };

            let mut cmds = vec![crate::overlay::OverlayCommand::Arrow {
                x1: (x - 90).max(16),
                y1: (y - 70).max(16),
                x2: x,
                y2: y,
                color: crate::overlay::DEFAULT_ACCENT_COLOR,
                id: Some("mcp_pointer_arrow".to_string()),
            }];
            if !label.is_empty() {
                cmds.push(crate::overlay::OverlayCommand::Label {
                    x: (x - 90).max(16),
                    y: (y - 96).max(8),
                    text: label,
                    color: crate::overlay::DEFAULT_ACCENT_COLOR,
                    id: Some("mcp_pointer_label".to_string()),
                });
            }
            let _ = crate::overlay::draw_parsed(cmds)?;
            let _ = crate::overlay::move_pointer(x, y, true)?;
            if let Some(dur) = args
                .get("duration_ms")
                .or_else(|| args.get("durationMs"))
                .and_then(|v| v.as_u64())
                .filter(|&ms| ms > 0)
            {
                schedule_auto_clear(dur);
            }
            Ok(json!({ "ok": true, "x": x, "y": y }))
        }

        "joren_overlay_draw" => {
            let cmds = args
                .get("commands")
                .cloned()
                .ok_or_else(|| "Missing required 'commands' array".to_string())?;
            let res = apply_overlay_commands(&cmds)?;
            if let Some(ttl) = args
                .get("ttl_ms")
                .or_else(|| args.get("ttlMs"))
                .and_then(|v| v.as_u64())
                .filter(|&ms| ms > 0)
            {
                schedule_auto_clear(ttl);
            }
            Ok(res)
        }

        "joren_stop" => {
            let reason = args
                .get("reason")
                .and_then(|v| v.as_str())
                .unwrap_or("MCP emergency stop");
            let _ = crate::computer_control::GLOBAL_COMPUTER_CONTROL_MGR
                .pause_ai_control(Some(reason.to_string()));
            let _ = crate::overlay::clear();
            if let Some(engine) =
                app.try_state::<Arc<crate::voice::RealtimeVoiceEngine>>()
            {
                let _ = engine.stop_session().await;
            }
            let info = crate::computer_control::GLOBAL_COMPUTER_CONTROL_MGR.get_control_info();
            let _ = app.emit("computer-control-updated", info.clone());
            Ok(json!({
                "ok": true,
                "stopped": true,
                "reason": reason,
                "control": info
            }))
        }

        "joren_set_mode" => {
            let mode = args
                .get("mode")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required 'mode'".to_string())?;
            let parsed_mode = parse_mode(mode)?;
            crate::tools::domains::computer_vision::set_control_mode(parsed_mode);
            Ok(json!({ "ok": true, "mode": mode.trim().to_ascii_lowercase() }))
        }

        other => Err(format!("Unknown MCP tool '{}'", other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_loopback_host() {
        assert!(validate_loopback_host("127.0.0.1").is_ok());
        assert!(validate_loopback_host("localhost").is_ok());
        assert!(validate_loopback_host("::1").is_ok());
        assert!(validate_loopback_host("0.0.0.0").is_err());
        assert!(validate_loopback_host("192.168.1.50").is_err());
        assert!(validate_loopback_host("example.com").is_err());
    }

    #[test]
    fn test_constant_time_eq() {
        assert!(constant_time_eq(b"abcdef1234", b"abcdef1234"));
        assert!(!constant_time_eq(b"abcdef1234", b"abcdef1235"));
        assert!(!constant_time_eq(b"short", b"longer"));
    }

    #[test]
    fn test_generate_bearer_token_is_32_bytes_hex() {
        let tok = generate_bearer_token();
        assert_eq!(tok.len(), 64);
        assert!(tok.chars().all(|c| c.is_ascii_hexdigit()));
        let tok2 = generate_bearer_token();
        assert_ne!(tok, tok2);
    }

    #[test]
    fn test_extract_bearer_token() {
        assert_eq!(extract_bearer_token("Bearer abc123"), Some("abc123"));
        assert_eq!(extract_bearer_token("bearer xyz"), Some("xyz"));
        assert_eq!(extract_bearer_token("Basic abc123"), None);
        assert_eq!(extract_bearer_token("Bearer "), None);
        assert_eq!(extract_bearer_token(""), None);
    }

    #[test]
    fn test_exact_nine_mcp_tools() {
        let defs = tool_definitions();
        let names: Vec<&str> = defs
            .iter()
            .filter_map(|v| v.get("name").and_then(|n| n.as_str()))
            .collect();
        assert_eq!(
            names,
            vec![
                "joren_observe",
                "joren_run_task",
                "joren_task_status",
                "joren_tasks",
                "joren_act",
                "joren_point",
                "joren_overlay_draw",
                "joren_stop",
                "joren_set_mode"
            ]
        );
    }
}
