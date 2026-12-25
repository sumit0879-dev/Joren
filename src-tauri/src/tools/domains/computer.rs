//! computer.rs — Universal Tool Runtime Computer Control Domain
//!
//! Provides normalized tool definitions, structured argument validation schemas,
//! and the `ComputerDomainExecutor` implementation dispatching to platform adapters.

use crate::computer_control::{ComputerControlState, GLOBAL_COMPUTER_CONTROL_MGR};
use crate::tools::cancellation::ScopedCancellationToken;
use crate::tools::domains::computer_platform::ComputerPlatform;
#[cfg(not(target_os = "windows"))]
use crate::tools::domains::computer_platform::MockPlatformAdapter;
#[cfg(target_os = "windows")]
use crate::tools::domains::computer_platform::WindowsPlatformAdapter;
use crate::tools::executor::DomainExecutor;
use crate::tools::types::{ToolDefinition, ToolDomain, ToolExecutionError, ToolRequest};
use serde_json::json;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

/// Returns the normalized tool definitions for the 18 stable Computer domain tools.
pub fn get_computer_definitions() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition::new(
            "computer.observe_screen",
            ToolDomain::Computer,
            "Inspect desktop screen dimensions, display count, cursor coordinates, and active foreground window summary.",
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
            true,
            5000,
        ),
        ToolDefinition::new(
            "computer.screenshot",
            ToolDomain::Computer,
            "Capture a visual screenshot of the primary display or active window as a base64 JPEG data URL.",
            json!({
                "type": "object",
                "properties": {
                    "target": {
                        "type": "string",
                        "enum": ["screen", "active_window"],
                        "description": "Visual capture region: entire screen or active window bounds"
                    }
                },
                "additionalProperties": false
            }),
            true,
            10000,
        ),
        ToolDefinition::new(
            "computer.get_active_window",
            ToolDomain::Computer,
            "Query the currently focused top-level window including title, process name, PID, and bounding coordinates.",
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
            true,
            5000,
        ),
        ToolDefinition::new(
            "computer.list_windows",
            ToolDomain::Computer,
            "List all open and visible desktop application windows with their titles, process names, and bounds.",
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
            true,
            5000,
        ),
        ToolDefinition::new(
            "computer.focus_window",
            ToolDomain::Computer,
            "Activate and bring an application window into foreground focus by title or process name substring.",
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Title substring of the target window to focus" },
                    "process_name": { "type": "string", "description": "Optional process name filter (e.g. 'notepad.exe')" }
                },
                "required": ["title"],
                "additionalProperties": false
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "computer.launch_app",
            ToolDomain::Computer,
            "Launch an approved application from the registered built-in or custom application catalog.",
            json!({
                "type": "object",
                "properties": {
                    "app_name": { "type": "string", "description": "Name or executable identifier of the approved application" }
                },
                "required": ["app_name"],
                "additionalProperties": false
            }),
            false,
            10000,
        ),
        ToolDefinition::new(
            "computer.close_window",
            ToolDomain::Computer,
            "Gracefully request an open application window to close via WM_CLOSE.",
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Title substring of the target window to close" },
                    "process_name": { "type": "string", "description": "Optional process name filter" }
                },
                "required": ["title"],
                "additionalProperties": false
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "computer.move_cursor",
            ToolDomain::Computer,
            "Move the mouse cursor to absolute desktop coordinates (x, y).",
            json!({
                "type": "object",
                "properties": {
                    "x": { "type": "integer", "description": "X coordinate in pixels from top-left" },
                    "y": { "type": "integer", "description": "Y coordinate in pixels from top-left" }
                },
                "required": ["x", "y"],
                "additionalProperties": false
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "computer.click",
            ToolDomain::Computer,
            "Perform a mouse button click (left, right, middle) at current or specified desktop coordinates.",
            json!({
                "type": "object",
                "properties": {
                    "button": {
                        "type": "string",
                        "enum": ["left", "right", "middle"],
                        "description": "Mouse button to click (default: 'left')"
                    },
                    "x": { "type": "integer", "description": "Optional X coordinate to move cursor before clicking" },
                    "y": { "type": "integer", "description": "Optional Y coordinate to move cursor before clicking" }
                },
                "additionalProperties": false
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "computer.double_click",
            ToolDomain::Computer,
            "Perform a double left-click at current or specified desktop coordinates.",
            json!({
                "type": "object",
                "properties": {
                    "x": { "type": "integer", "description": "Optional X coordinate to move cursor before clicking" },
                    "y": { "type": "integer", "description": "Optional Y coordinate to move cursor before clicking" }
                },
                "additionalProperties": false
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "computer.right_click",
            ToolDomain::Computer,
            "Perform a right-click at current or specified desktop coordinates to open context menus.",
            json!({
                "type": "object",
                "properties": {
                    "x": { "type": "integer", "description": "Optional X coordinate to move cursor before clicking" },
                    "y": { "type": "integer", "description": "Optional Y coordinate to move cursor before clicking" }
                },
                "additionalProperties": false
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "computer.type",
            ToolDomain::Computer,
            "Type text into the currently focused desktop input field or window.",
            json!({
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "Text characters to type into the focused element" },
                    "is_sensitive": { "type": "boolean", "description": "Flag indicating if the text contains sensitive credentials" }
                },
                "required": ["text"],
                "additionalProperties": false
            }),
            false,
            10000,
        ),
        ToolDefinition::new(
            "computer.press_key",
            ToolDomain::Computer,
            "Press and release a keyboard key (e.g. enter, tab, escape, backspace, arrows, function keys).",
            json!({
                "type": "object",
                "properties": {
                    "key": {
                        "type": "string",
                        "enum": [
                            "enter", "tab", "escape", "backspace", "space",
                            "up", "down", "left", "right", "home", "end",
                            "pageup", "pagedown", "delete", "f1", "f2",
                            "f3", "f4", "f5", "f6", "f7", "f8", "f9",
                            "f10", "f11", "f12"
                        ],
                        "description": "Standard keyboard key name"
                    }
                },
                "required": ["key"],
                "additionalProperties": false
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "computer.hotkey",
            ToolDomain::Computer,
            "Execute a keyboard shortcut combination in sequence (e.g. ['ctrl', 'c'], ['alt', 'tab']).",
            json!({
                "type": "object",
                "properties": {
                    "keys": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Array of key names to press together in order"
                    }
                },
                "required": ["keys"],
                "additionalProperties": false
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "computer.scroll",
            ToolDomain::Computer,
            "Scroll vertically or horizontally on the desktop at the current or specified cursor coordinates.",
            json!({
                "type": "object",
                "properties": {
                    "direction": {
                        "type": "string",
                        "enum": ["up", "down", "left", "right"],
                        "description": "Scroll direction"
                    },
                    "amount": { "type": "integer", "minimum": 1, "maximum": 50, "description": "Wheel notches (default 3)" },
                    "x": { "type": "integer", "description": "Optional X coordinate" },
                    "y": { "type": "integer", "description": "Optional Y coordinate" }
                },
                "required": ["direction"],
                "additionalProperties": false
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "computer.drag",
            ToolDomain::Computer,
            "Click and smoothly drag from a start screen coordinate to an end coordinate.",
            json!({
                "type": "object",
                "properties": {
                    "start_x": { "type": "integer" },
                    "start_y": { "type": "integer" },
                    "end_x": { "type": "integer" },
                    "end_y": { "type": "integer" }
                },
                "required": ["start_x", "start_y", "end_x", "end_y"],
                "additionalProperties": false
            }),
            false,
            8000,
        ),
        ToolDefinition::new(
            "computer.wait",
            ToolDomain::Computer,
            "Pause execution briefly to let desktop animations or applications settle (up to 5000ms).",
            json!({
                "type": "object",
                "properties": {
                    "ms": { "type": "integer", "description": "Milliseconds to wait (default 500)" }
                },
                "additionalProperties": false
            }),
            true,
            10000,
        ),
        ToolDefinition::new(
            "computer.run_vision_task",
            ToolDomain::Computer,
            "Run Joren's Vision-Guided Autonomous Computer Use Loop: captures screenshots, plans GUI clicks/typing step-by-step using a multimodal model, and executes until goal completion or ESC abort.",
            json!({
                "type": "object",
                "properties": {
                    "goal": { "type": "string", "description": "High-level desktop GUI task to complete visually" },
                    "max_steps": { "type": "integer", "description": "Maximum screenshot-action iterations (1-25, default 10)" },
                    "provider_id": { "type": "string", "description": "Optional multimodal provider override (e.g. 'gemini')" },
                    "model_id": { "type": "string", "description": "Optional multimodal model override (e.g. 'gemini-2.5-flash')" }
                },
                "required": ["goal"],
                "additionalProperties": false
            }),
            false,
            180000,
        ),
    ]
}

const MIN_SCREEN_COORD: i64 = -32_768;
const MAX_SCREEN_COORD: i64 = 32_767;

fn parse_coord(val: Option<&serde_json::Value>, name: &str) -> Result<i32, ToolExecutionError> {
    let raw = val.and_then(|v| v.as_i64()).ok_or_else(|| {
        ToolExecutionError::InvalidArguments(format!("Missing required integer '{}'.", name))
    })?;
    if !(MIN_SCREEN_COORD..=MAX_SCREEN_COORD).contains(&raw) {
        return Err(ToolExecutionError::InvalidArguments(format!(
            "Coordinate '{}' value {} is out of bounds [{}, {}].",
            name, raw, MIN_SCREEN_COORD, MAX_SCREEN_COORD
        )));
    }
    Ok(raw as i32)
}

fn parse_optional_coord(
    val: Option<&serde_json::Value>,
    name: &str,
) -> Result<Option<i32>, ToolExecutionError> {
    match val {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(v) => {
            let raw = v.as_i64().ok_or_else(|| {
                ToolExecutionError::InvalidArguments(format!(
                    "Coordinate '{}' must be an integer.",
                    name
                ))
            })?;
            if !(MIN_SCREEN_COORD..=MAX_SCREEN_COORD).contains(&raw) {
                return Err(ToolExecutionError::InvalidArguments(format!(
                    "Coordinate '{}' value {} is out of bounds [{}, {}].",
                    name, raw, MIN_SCREEN_COORD, MAX_SCREEN_COORD
                )));
            }
            Ok(Some(raw as i32))
        }
    }
}

/// Authoritative execution adapter for the Computer Control domain.
pub struct ComputerDomainExecutor {
    app: Option<AppHandle>,
    platform: Arc<dyn ComputerPlatform>,
}

impl ComputerDomainExecutor {
    /// Creates a production executor using native Windows platform APIs.
    pub fn new(app: Option<AppHandle>) -> Self {
        #[cfg(target_os = "windows")]
        let platform: Arc<dyn ComputerPlatform> = Arc::new(WindowsPlatformAdapter::new());
        #[cfg(not(target_os = "windows"))]
        let platform: Arc<dyn ComputerPlatform> = Arc::new(MockPlatformAdapter::new());

        Self { app, platform }
    }

    /// Creates an executor with an explicit platform adapter (useful for testing and mocks).
    pub fn with_platform(app: Option<AppHandle>, platform: Arc<dyn ComputerPlatform>) -> Self {
        Self { app, platform }
    }
}

impl DomainExecutor for ComputerDomainExecutor {
    fn domain(&self) -> ToolDomain {
        ToolDomain::Computer
    }

    fn execute<'a>(
        &'a self,
        request: &'a ToolRequest,
        _definition: &'a ToolDefinition,
        cancel_token: ScopedCancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<serde_json::Value, ToolExecutionError>> + Send + 'a>>
    {
        Box::pin(async move {
            // 1. Cooperative Cancellation Check
            if cancel_token.is_cancelled() {
                return Err(ToolExecutionError::Cancelled(
                    "Computer action cancelled prior to dispatch.".to_string(),
                ));
            }

            // 2. Human Takeover & Control State Preemption
            if GLOBAL_COMPUTER_CONTROL_MGR.get_control_state() == ComputerControlState::AiPaused {
                return Err(ToolExecutionError::DomainError(
                    "Computer execution preempted: Human operator is currently in control."
                        .to_string(),
                ));
            }
            if crate::uia::hooks::is_hooks_lost() {
                let _ = GLOBAL_COMPUTER_CONTROL_MGR.pause_ai_control(Some(
                    "Fail-closed: input safety hook thread lost.".to_string(),
                ));
                if let Some(ref handle) = self.app {
                    let _ = handle.emit(
                        "computer-control-updated",
                        GLOBAL_COMPUTER_CONTROL_MGR.get_control_info(),
                    );
                }
                return Err(ToolExecutionError::DomainError(
                    "Computer execution paused (fail-closed): input safety hooks lost."
                        .to_string(),
                ));
            }
            if crate::tools::domains::computer_platform::is_abort_hotkey_pressed() {
                let _ = GLOBAL_COMPUTER_CONTROL_MGR
                    .pause_ai_control(Some("Operator pressed ESC fail-safe hotkey.".to_string()));
                if let Some(ref handle) = self.app {
                    let _ = handle.emit(
                        "computer-control-updated",
                        GLOBAL_COMPUTER_CONTROL_MGR.get_control_info(),
                    );
                }
                return Err(ToolExecutionError::Cancelled(
                    "Computer execution aborted via ESC fail-safe.".to_string(),
                ));
            }

            // Headless / Test mode when Tauri AppHandle is absent and mock platform active
            if self.app.is_none() && cfg!(test) {
                // Return structured mock outputs for tests that verify routing
            }

            let op = request
                .tool_name
                .strip_prefix("computer.")
                .unwrap_or(&request.tool_name);
            let args = &request.arguments;

            match op {
                "observe_screen" => {
                    let metrics = self.platform.observe_screen().map_err(|e| {
                        ToolExecutionError::DomainError(format!("Failed to observe screen: {}", e))
                    })?;
                    Ok(json!({
                        "success": true,
                        "metrics": metrics,
                        "control_state": GLOBAL_COMPUTER_CONTROL_MGR.get_control_state()
                    }))
                }

                "screenshot" => {
                    let target = args
                        .get("target")
                        .and_then(|v| v.as_str())
                        .unwrap_or("screen");
                    let data_url = self.platform.screenshot(target).map_err(|e| {
                        ToolExecutionError::DomainError(format!("Screenshot capture failed: {}", e))
                    })?;
                    Ok(json!({
                        "success": true,
                        "target": target,
                        "image_data_url": data_url
                    }))
                }

                "get_active_window" => {
                    let window = self.platform.get_active_window().map_err(|e| {
                        ToolExecutionError::DomainError(format!(
                            "Failed to query active window: {}",
                            e
                        ))
                    })?;
                    Ok(json!({
                        "success": true,
                        "active_window": window
                    }))
                }

                "list_windows" => {
                    let windows = self.platform.list_windows().map_err(|e| {
                        ToolExecutionError::DomainError(format!(
                            "Failed to list open windows: {}",
                            e
                        ))
                    })?;
                    Ok(json!({
                        "success": true,
                        "count": windows.len(),
                        "windows": windows
                    }))
                }

                "focus_window" => {
                    let title = args.get("title").and_then(|v| v.as_str()).ok_or_else(|| {
                        ToolExecutionError::InvalidArguments(
                            "Missing required field 'title'.".to_string(),
                        )
                    })?;
                    let process_name = args.get("process_name").and_then(|v| v.as_str());

                    let focused = self
                        .platform
                        .focus_window(title, process_name)
                        .map_err(|e| {
                            ToolExecutionError::DomainError(format!(
                                "Failed to focus window: {}",
                                e
                            ))
                        })?;

                    if !focused {
                        return Err(ToolExecutionError::DomainError(format!(
                            "No matching window found with title '{}'",
                            title
                        )));
                    }

                    Ok(json!({
                        "success": true,
                        "focused_window": title,
                        "verified": true
                    }))
                }

                "launch_app" => {
                    let app_name =
                        args.get("app_name")
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| {
                                ToolExecutionError::InvalidArguments(
                                    "Missing required field 'app_name'.".to_string(),
                                )
                            })?;

                    // Snapshot custom apps and release DB mutex BEFORE calling open::that/launching
                    let trimmed = app_name.trim();
                    if trimmed.is_empty() {
                        return Err(ToolExecutionError::InvalidArguments(
                            "Target application path or name cannot be empty.".to_string(),
                        ));
                    }

                    let lower = trimmed.to_lowercase();
                    let launch_target = if lower.starts_with("http://")
                        || lower.starts_with("https://")
                        || lower.starts_with("mailto:")
                    {
                        Some(("URL", trimmed.to_string(), trimmed.to_string()))
                    } else if let Some(builtin) = crate::plugins::BUILTIN_APPS.iter().find(|a| {
                        a.name.eq_ignore_ascii_case(trimmed) || a.path.eq_ignore_ascii_case(trimmed)
                    }) {
                        Some(("built-in app", builtin.name.to_string(), builtin.path.to_string()))
                    } else {
                        let custom_apps = if let Some(ref app) = self.app {
                            if let Some(db_state) = app.try_state::<crate::db::DbState>() {
                                let conn = db_state
                                    .conn
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner());
                                crate::db::get_custom_apps(&conn).unwrap_or_default()
                            } else {
                                Vec::new()
                            }
                        } else {
                            Vec::new()
                        };
                        custom_apps
                            .into_iter()
                            .find(|a| {
                                a.name.eq_ignore_ascii_case(trimmed)
                                    || a.path.eq_ignore_ascii_case(trimmed)
                            })
                            .map(|a| ("custom app", a.name, a.path))
                    };

                    let res = match launch_target {
                        Some((kind, label, path)) => open::that(&path)
                            .map(|_| format!("Successfully launched {}: {}", kind, label))
                            .map_err(|e| format!("Failed to launch {}: {}", label, e)),
                        None => Err(format!(
                            "Security Policy Violation: '{}' is not a registered built-in or custom application. Arbitrary application launch is prohibited.",
                            trimmed
                        )),
                    };

                    match res {
                        Ok(msg) => Ok(json!({
                            "success": true,
                            "app_name": app_name,
                            "message": msg
                        })),
                        Err(err) => Err(ToolExecutionError::DomainError(err)),
                    }
                }

                "close_window" => {
                    let title = args.get("title").and_then(|v| v.as_str()).ok_or_else(|| {
                        ToolExecutionError::InvalidArguments(
                            "Missing required field 'title'.".to_string(),
                        )
                    })?;
                    let process_name = args.get("process_name").and_then(|v| v.as_str());

                    let closed = self
                        .platform
                        .close_window(title, process_name)
                        .map_err(|e| {
                            ToolExecutionError::DomainError(format!(
                                "Failed to close window: {}",
                                e
                            ))
                        })?;

                    if !closed {
                        return Err(ToolExecutionError::DomainError(format!(
                            "No matching window found to close with title '{}'",
                            title
                        )));
                    }

                    Ok(json!({
                        "success": true,
                        "closed_window": title
                    }))
                }

                "move_cursor" => {
                    let x = parse_coord(args.get("x"), "x")?;
                    let y = parse_coord(args.get("y"), "y")?;

                    self.platform.move_cursor(x, y).map_err(|e| {
                        ToolExecutionError::DomainError(format!("Failed to move cursor: {}", e))
                    })?;

                    Ok(json!({
                        "success": true,
                        "cursor": { "x": x, "y": y }
                    }))
                }

                "click" => {
                    let button = args
                        .get("button")
                        .and_then(|v| v.as_str())
                        .unwrap_or("left");
                    let x = parse_optional_coord(args.get("x"), "x")?;
                    let y = parse_optional_coord(args.get("y"), "y")?;

                    if !cfg!(test) {
                        if let (Some(cx), Some(cy)) = (x, y) {
                            let _ = crate::overlay::move_pointer(cx, cy, true);
                        }
                    }

                    self.platform.click(button, x, y).map_err(|e| {
                        ToolExecutionError::DomainError(format!("Mouse click failed: {}", e))
                    })?;

                    Ok(json!({
                        "success": true,
                        "clicked_button": button,
                        "coordinates": { "x": x, "y": y }
                    }))
                }

                "double_click" => {
                    let x = parse_optional_coord(args.get("x"), "x")?;
                    let y = parse_optional_coord(args.get("y"), "y")?;

                    self.platform.double_click(x, y).map_err(|e| {
                        ToolExecutionError::DomainError(format!("Double click failed: {}", e))
                    })?;

                    Ok(json!({
                        "success": true,
                        "coordinates": { "x": x, "y": y }
                    }))
                }

                "right_click" => {
                    let x = parse_optional_coord(args.get("x"), "x")?;
                    let y = parse_optional_coord(args.get("y"), "y")?;

                    self.platform.right_click(x, y).map_err(|e| {
                        ToolExecutionError::DomainError(format!("Right click failed: {}", e))
                    })?;

                    Ok(json!({
                        "success": true,
                        "coordinates": { "x": x, "y": y }
                    }))
                }

                "type" => {
                    let text = args.get("text").and_then(|v| v.as_str()).ok_or_else(|| {
                        ToolExecutionError::InvalidArguments(
                            "Missing required field 'text'.".to_string(),
                        )
                    })?;

                    self.platform.type_text(text).map_err(|e| {
                        ToolExecutionError::DomainError(format!("Keyboard typing failed: {}", e))
                    })?;

                    Ok(json!({
                        "success": true,
                        "character_count": text.chars().count()
                    }))
                }

                "press_key" => {
                    let key = args.get("key").and_then(|v| v.as_str()).ok_or_else(|| {
                        ToolExecutionError::InvalidArguments(
                            "Missing required field 'key'.".to_string(),
                        )
                    })?;

                    self.platform.press_key(key).map_err(|e| {
                        ToolExecutionError::DomainError(format!("Key press failed: {}", e))
                    })?;

                    Ok(json!({
                        "success": true,
                        "pressed_key": key
                    }))
                }

                "hotkey" => {
                    let keys_arr =
                        args.get("keys").and_then(|v| v.as_array()).ok_or_else(|| {
                            ToolExecutionError::InvalidArguments(
                                "Missing required array 'keys'.".to_string(),
                            )
                        })?;

                    let keys: Vec<String> = keys_arr
                        .iter()
                        .filter_map(|k| k.as_str().map(|s| s.to_string()))
                        .collect();

                    if keys.is_empty() {
                        return Err(ToolExecutionError::InvalidArguments(
                            "Hotkey array cannot be empty.".to_string(),
                        ));
                    }

                    self.platform.hotkey(&keys).map_err(|e| {
                        ToolExecutionError::DomainError(format!("Hotkey execution failed: {}", e))
                    })?;

                    Ok(json!({
                        "success": true,
                        "hotkey": keys.join("+")
                    }))
                }

                "scroll" => {
                    let direction = args
                        .get("direction")
                        .and_then(|v| v.as_str())
                        .unwrap_or("down");
                    let raw_amount = args.get("amount").and_then(|v| v.as_i64()).unwrap_or(3);
                    if !(1..=50).contains(&raw_amount) {
                        return Err(ToolExecutionError::InvalidArguments(format!(
                            "Scroll amount {} is out of allowed range [1, 50].",
                            raw_amount
                        )));
                    }
                    let amount = raw_amount as i32;
                    let x = parse_optional_coord(args.get("x"), "x")?;
                    let y = parse_optional_coord(args.get("y"), "y")?;

                    self.platform
                        .scroll(direction, amount, x, y)
                        .map_err(|e| ToolExecutionError::DomainError(format!("Scroll failed: {}", e)))?;

                    Ok(json!({
                        "success": true,
                        "direction": direction,
                        "amount": amount
                    }))
                }

                "drag" => {
                    let sx = parse_coord(args.get("start_x"), "start_x")?;
                    let sy = parse_coord(args.get("start_y"), "start_y")?;
                    let ex = parse_coord(args.get("end_x"), "end_x")?;
                    let ey = parse_coord(args.get("end_y"), "end_y")?;

                    self.platform
                        .drag(sx, sy, ex, ey)
                        .map_err(|e| ToolExecutionError::DomainError(format!("Drag failed: {}", e)))?;

                    Ok(json!({
                        "success": true,
                        "from": { "x": sx, "y": sy },
                        "to": { "x": ex, "y": ey }
                    }))
                }

                "wait" => {
                    let ms = args.get("ms").and_then(|v| v.as_u64()).unwrap_or(500).min(5000);
                    tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
                    Ok(json!({ "success": true, "waited_ms": ms }))
                }

                "run_vision_task" => {
                    let goal = args.get("goal").and_then(|v| v.as_str()).ok_or_else(|| {
                        ToolExecutionError::InvalidArguments("Missing required field 'goal'.".to_string())
                    })?;
                    let max_steps = args
                        .get("max_steps")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(10) as usize;
                    let provider_id = args.get("provider_id").and_then(|v| v.as_str());
                    let model_id = args.get("model_id").and_then(|v| v.as_str());
                    if let Some(mode_str) = args.get("mode").and_then(|v| v.as_str()) {
                        if let Some(mode) = crate::tools::domains::computer_vision::parse_control_mode(mode_str) {
                            crate::tools::domains::computer_vision::set_control_mode(mode);
                        }
                    }

                    crate::tools::domains::computer_vision::run_vision_task(
                        self.app.clone(),
                        self.platform.clone(),
                        goal,
                        max_steps,
                        provider_id,
                        model_id,
                        cancel_token,
                    )
                    .await
                }

                other => Err(ToolExecutionError::DomainError(format!(
                    "Unsupported computer domain operation '{}'",
                    other
                ))),
            }
        })
    }
}
