use crate::browser::BrowserState;
use crate::browser_tools::execute_browser_tool_authorized;
use crate::tools::cancellation::ScopedCancellationToken;
use crate::tools::executor::DomainExecutor;
use crate::tools::types::{ToolDefinition, ToolDomain, ToolExecutionError, ToolRequest};
use serde_json::json;
use std::future::Future;
use std::pin::Pin;
use tauri::{AppHandle, Manager};

/// Returns the normalized tool definitions for the 15 stable Browser domain tools.
pub fn get_browser_definitions() -> Vec<ToolDefinition> {
    vec![
        ToolDefinition::new(
            "browser.observe",
            ToolDomain::Browser,
            "Observe the live rendered DOM, interactive elements, forms, and headings of a browser tab.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Target browser tab identifier" },
                    "scope": {
                        "type": "string",
                        "enum": ["full_page", "visible_viewport", "region", "element"],
                        "description": "Observation scope filter"
                    }
                },
                "required": ["tab_id"]
            }),
            true,
            10000,
        ),
        ToolDefinition::new(
            "browser.screenshot",
            ToolDomain::Browser,
            "Capture a viewport screenshot of a browser tab.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Target browser tab identifier" }
                },
                "required": ["tab_id"]
            }),
            true,
            10000,
        ),
        ToolDefinition::new(
            "browser.get_tabs",
            ToolDomain::Browser,
            "List all open browser tabs with their titles, URLs, and active focus status.",
            json!({
                "type": "object",
                "properties": {}
            }),
            true,
            5000,
        ),
        ToolDefinition::new(
            "browser.get_active_tab",
            ToolDomain::Browser,
            "Retrieve state and URL of the currently focused browser tab.",
            json!({
                "type": "object",
                "properties": {}
            }),
            true,
            5000,
        ),
        ToolDefinition::new(
            "browser.navigate",
            ToolDomain::Browser,
            "Navigate a browser tab to an HTTP or HTTPS destination URL.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Target browser tab identifier" },
                    "url": { "type": "string", "description": "Target HTTP/HTTPS URL" }
                },
                "required": ["tab_id", "url"]
            }),
            false,
            30000,
        ),
        ToolDefinition::new(
            "browser.click",
            ToolDomain::Browser,
            "Click an interactive element identified by its deterministic element_id.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Target browser tab identifier" },
                    "element_id": { "type": "string", "description": "Target element ID from observation" }
                },
                "required": ["tab_id", "element_id"]
            }),
            false,
            10000,
        ),
        ToolDefinition::new(
            "browser.type",
            ToolDomain::Browser,
            "Type text into an input field or textarea. Rejects password fields for security.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Target browser tab identifier" },
                    "element_id": { "type": "string", "description": "Target input element ID" },
                    "text": { "type": "string", "description": "Text to insert" },
                    "clear_first": { "type": "boolean", "description": "Whether to clear input before typing" }
                },
                "required": ["tab_id", "element_id", "text"]
            }),
            false,
            10000,
        ),
        ToolDefinition::new(
            "browser.scroll",
            ToolDomain::Browser,
            "Scroll the browser viewport in a specified direction with bounded increment.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Target browser tab identifier" },
                    "direction": {
                        "type": "string",
                        "enum": ["up", "down", "left", "right", "top", "bottom"],
                        "description": "Direction to scroll"
                    },
                    "amount": { "type": "number", "minimum": 50, "maximum": 1500, "description": "Pixels to scroll" }
                },
                "required": ["tab_id", "direction"]
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.press_key",
            ToolDomain::Browser,
            "Dispatch a keyboard keypress event to the focused element in the active tab.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Target browser tab identifier" },
                    "key": {
                        "type": "string",
                        "enum": [
                            "Enter", "Escape", "Tab", "Backspace", "Delete",
                            "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight",
                            "Home", "End", "PageUp", "PageDown", "Space"
                        ],
                        "description": "Key to press"
                    }
                },
                "required": ["tab_id", "key"]
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.new_tab",
            ToolDomain::Browser,
            "Open a new browser tab with an optional initial URL.",
            json!({
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "Optional initial URL" }
                }
            }),
            false,
            15000,
        ),
        ToolDefinition::new(
            "browser.close_tab",
            ToolDomain::Browser,
            "Close a specified browser tab.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Target browser tab identifier" }
                },
                "required": ["tab_id"]
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.switch_tab",
            ToolDomain::Browser,
            "Switch the active user-facing focus to another browser tab.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Target browser tab identifier" }
                },
                "required": ["tab_id"]
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.back",
            ToolDomain::Browser,
            "Navigate backward in browser tab history.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Target browser tab identifier" }
                },
                "required": ["tab_id"]
            }),
            false,
            10000,
        ),
        ToolDefinition::new(
            "browser.forward",
            ToolDomain::Browser,
            "Navigate forward in browser tab history.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Target browser tab identifier" }
                },
                "required": ["tab_id"]
            }),
            false,
            10000,
        ),
        ToolDefinition::new(
            "browser.reload",
            ToolDomain::Browser,
            "Reload the active page in a browser tab.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Target browser tab identifier" }
                },
                "required": ["tab_id"]
            }),
            false,
            15000,
        ),
        ToolDefinition::new(
            "browser.focus",
            ToolDomain::Browser,
            "Focus an element on the active page identified by element_id.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Target browser tab identifier" },
                    "element_id": { "type": "string", "description": "Target element identifier" }
                },
                "required": ["tab_id", "element_id"]
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.wait",
            ToolDomain::Browser,
            "Wait for a page load, element, url change, or bounded timeout.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Target browser tab identifier" },
                    "condition": {
                        "type": "string",
                        "enum": ["timeout", "url_changed", "element_present", "text_present", "page_load"],
                        "description": "Condition to wait for"
                    },
                    "target": { "type": "string", "description": "Target element_id, text substring, or initial URL" },
                    "timeout_ms": { "type": "number", "minimum": 0, "maximum": 60000, "description": "Maximum wait timeout in milliseconds (default: 3000ms)" }
                },
                "required": ["tab_id", "condition"]
            }),
            false,
            10000,
        ),
        ToolDefinition::new(
            "browser.select_option",
            ToolDomain::Browser,
            "Select an option from a HTML dropdown select element.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string", "description": "Target browser tab identifier" },
                    "element_id": { "type": "string", "description": "Target select element identifier" },
                    "value": { "type": "string", "description": "Option value to select" }
                },
                "required": ["tab_id", "element_id", "value"]
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.history_recent",
            ToolDomain::Browser,
            "Retrieve recent browser history entries ordered from newest to oldest.",
            json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "number", "minimum": 1, "maximum": 100, "description": "Maximum history items to return" }
                }
            }),
            true,
            5000,
        ),
        ToolDefinition::new(
            "browser.history_search",
            ToolDomain::Browser,
            "Search browsing history entries matching a URL or page title query.",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search query matching against history URL or title" },
                    "limit": { "type": "number", "minimum": 1, "maximum": 100, "description": "Maximum results to return" }
                },
                "required": ["query"]
            }),
            true,
            5000,
        ),
        ToolDefinition::new(
            "browser.bookmarks_list",
            ToolDomain::Browser,
            "Retrieve all saved browser bookmarks.",
            json!({
                "type": "object",
                "properties": {}
            }),
            true,
            5000,
        ),
        ToolDefinition::new(
            "browser.bookmarks_search",
            ToolDomain::Browser,
            "Search saved browser bookmarks by title or URL query.",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search query matching bookmark title or URL" }
                },
                "required": ["query"]
            }),
            true,
            5000,
        ),
        ToolDefinition::new(
            "browser.downloads_recent",
            ToolDomain::Browser,
            "Retrieve recent file downloads with progress, file size, destination, and status.",
            json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "number", "minimum": 1, "maximum": 50, "description": "Maximum download records to return" }
                }
            }),
            true,
            5000,
        ),
        ToolDefinition::new(
            "browser.download_get",
            ToolDomain::Browser,
            "Get detailed progress, status, and metadata for a specific download ID.",
            json!({
                "type": "object",
                "properties": {
                    "download_id": { "type": "string", "description": "Target download identifier" }
                },
                "required": ["download_id"]
            }),
            true,
            5000,
        ),
        ToolDefinition::new(
            "browser.snapshot",
            ToolDomain::Browser,
            "Capture a rich DOM & ARIA element snapshot with interactive element indices, roles, text, and bounding rects.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "limit": { "type": "integer" }
                }
            }),
            true,
            8000,
        ),
        ToolDefinition::new(
            "browser.get_html",
            ToolDomain::Browser,
            "Return outerHTML of a specific CSS selector or the full active document.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "selector": { "type": "string" }
                }
            }),
            true,
            8000,
        ),
        ToolDefinition::new(
            "browser.extract_text",
            ToolDomain::Browser,
            "Extract clean readable text from the page body or a specific CSS selector.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "selector": { "type": "string" },
                    "max_chars": { "type": "integer" }
                }
            }),
            true,
            8000,
        ),
        ToolDefinition::new(
            "browser.query_selector",
            ToolDomain::Browser,
            "Query DOM elements matching a CSS selector and return their text, attributes, visibility, and bounding boxes.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "selector": { "type": "string" },
                    "limit": { "type": "integer" }
                },
                "required": ["selector"]
            }),
            true,
            6000,
        ),
        ToolDefinition::new(
            "browser.execute_script",
            ToolDomain::Browser,
            "Evaluate a JavaScript expression inside the active browser tab via CEF DevTools Runtime.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "script": { "type": "string" }
                },
                "required": ["script"]
            }),
            false,
            10000,
        ),
        ToolDefinition::new(
            "browser.hover",
            ToolDomain::Browser,
            "Move pointer over an element and trigger hover/mouseenter states.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "selector": { "type": "string" },
                    "element_id": { "type": "string" }
                }
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.scroll_into_view",
            ToolDomain::Browser,
            "Smoothly scroll a target CSS selector or element ID into the center of the viewport.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "selector": { "type": "string" },
                    "element_id": { "type": "string" }
                }
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.highlight",
            ToolDomain::Browser,
            "Temporarily highlight matching CSS selector elements with a visual cyan outline.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "selector": { "type": "string" },
                    "duration_ms": { "type": "integer" }
                },
                "required": ["selector"]
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.fill_form",
            ToolDomain::Browser,
            "Fill multiple form inputs in one batch (skips password inputs safely).",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "fields": { "description": "Object mapping CSS selector to value, or array of {selector, value}" }
                },
                "required": ["fields"]
            }),
            false,
            8000,
        ),
        ToolDefinition::new(
            "browser.drag_drop",
            ToolDomain::Browser,
            "Drag a source CSS selector element and drop it onto a target CSS selector element.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "source_selector": { "type": "string" },
                    "target_selector": { "type": "string" }
                },
                "required": ["source_selector", "target_selector"]
            }),
            false,
            8000,
        ),
        ToolDefinition::new(
            "browser.upload_file",
            ToolDomain::Browser,
            "Attach a verified local file path to a web <input type='file'> selector.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "selector": { "type": "string" },
                    "file_path": { "type": "string" }
                },
                "required": ["selector", "file_path"]
            }),
            false,
            8000,
        ),
        ToolDefinition::new(
            "browser.handle_dialog",
            ToolDomain::Browser,
            "Accept or dismiss an active JavaScript alert/confirm/prompt dialog.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "accept": { "type": "boolean" },
                    "prompt_text": { "type": "string" }
                }
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.save_pdf",
            ToolDomain::Browser,
            "Print the active browser tab directly to a PDF file in the user Downloads directory.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "filename": { "type": "string" }
                }
            }),
            false,
            15000,
        ),
        ToolDefinition::new(
            "browser.get_cookies",
            ToolDomain::Browser,
            "Inspect browser cookies via CDP Network domain (optionally filtered by URL).",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "url": { "type": "string" }
                }
            }),
            true,
            5000,
        ),
        ToolDefinition::new(
            "browser.set_cookie",
            ToolDomain::Browser,
            "Set a browser cookie for a URL/domain.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "name": { "type": "string" },
                    "value": { "type": "string" },
                    "url": { "type": "string" },
                    "domain": { "type": "string" },
                    "path": { "type": "string" }
                },
                "required": ["name", "value"]
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.clear_cookies",
            ToolDomain::Browser,
            "Clear all browser cookies.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" }
                }
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.get_storage",
            ToolDomain::Browser,
            "Read entries from localStorage or sessionStorage on the active page.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "storage_type": { "type": "string", "enum": ["local", "session"] }
                }
            }),
            true,
            5000,
        ),
        ToolDefinition::new(
            "browser.set_storage",
            ToolDomain::Browser,
            "Write a key/value entry into localStorage or sessionStorage.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "storage_type": { "type": "string", "enum": ["local", "session"] },
                    "key": { "type": "string" },
                    "value": { "type": "string" }
                },
                "required": ["key", "value"]
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.clear_storage",
            ToolDomain::Browser,
            "Clear localStorage or sessionStorage for the current origin.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "storage_type": { "type": "string", "enum": ["local", "session"] }
                }
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.emulate_device",
            ToolDomain::Browser,
            "Emulate a mobile or desktop viewport resolution and pixel density.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "width": { "type": "integer" },
                    "height": { "type": "integer" },
                    "mobile": { "type": "boolean" },
                    "scale": { "type": "number" },
                    "reset": { "type": "boolean" }
                }
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.emulate_media",
            ToolDomain::Browser,
            "Emulate CSS media type (screen/print) and prefers-color-scheme (dark/light).",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "media": { "type": "string", "enum": ["screen", "print"] },
                    "color_scheme": { "type": "string", "enum": ["dark", "light"] }
                }
            }),
            false,
            5000,
        ),
        ToolDefinition::new(
            "browser.set_offline",
            ToolDomain::Browser,
            "Toggle offline network simulation for testing offline resilience in the active tab.",
            json!({
                "type": "object",
                "properties": {
                    "tab_id": { "type": "string" },
                    "offline": { "type": "boolean" }
                },
                "required": ["offline"]
            }),
            false,
            5000,
        ),
    ]
}

/// Domain executor bridging Universal Tool Runtime requests to the existing WebView2 browser engine.
#[derive(Clone)]
pub struct BrowserDomainExecutor {
    app: Option<AppHandle>,
}

impl BrowserDomainExecutor {
    pub fn new(app: Option<AppHandle>) -> Self {
        Self { app }
    }

    /// Translates namespaced "browser.*" name to legacy "browser_*" name expected by browser_tools.rs
    pub fn map_tool_name(name: &str) -> &str {
        match name {
            "browser.observe" => "browser_observe",
            "browser.screenshot" => "browser_screenshot",
            "browser.get_tabs" => "browser_get_tabs",
            "browser.get_active_tab" => "browser_get_active_tab",
            "browser.navigate" => "browser_open_url",
            "browser.click" => "browser_click",
            "browser.type" => "browser_type",
            "browser.scroll" => "browser_scroll",
            "browser.press_key" => "browser_press_key",
            "browser.new_tab" => "browser_new_tab",
            "browser.close_tab" => "browser_close_tab",
            "browser.switch_tab" => "browser_switch_tab",
            "browser.back" => "browser_back",
            "browser.forward" => "browser_forward",
            "browser.reload" => "browser_reload",
            "browser.focus" => "browser_focus",
            "browser.wait" => "browser_wait",
            "browser.select_option" => "browser_select_option",
            "browser.history_recent" => "browser_history_recent",
            "browser.history_search" => "browser_history_search",
            "browser.bookmarks_list" => "browser_bookmarks_list",
            "browser.bookmarks_search" => "browser_bookmarks_search",
            "browser.downloads_recent" => "browser_downloads_recent",
            "browser.download_get" => "browser_download_get",
            "browser.snapshot" => "browser_snapshot",
            "browser.get_html" => "browser_get_html",
            "browser.extract_text" => "browser_extract_text",
            "browser.query_selector" => "browser_query_selector",
            "browser.execute_script" => "browser_execute_script",
            "browser.hover" => "browser_hover",
            "browser.scroll_into_view" => "browser_scroll_into_view",
            "browser.highlight" => "browser_highlight",
            "browser.fill_form" => "browser_fill_form",
            "browser.drag_drop" => "browser_drag_drop",
            "browser.upload_file" => "browser_upload_file",
            "browser.handle_dialog" => "browser_handle_dialog",
            "browser.save_pdf" => "browser_save_pdf",
            "browser.get_cookies" => "browser_get_cookies",
            "browser.set_cookie" => "browser_set_cookie",
            "browser.clear_cookies" => "browser_clear_cookies",
            "browser.get_storage" => "browser_get_storage",
            "browser.set_storage" => "browser_set_storage",
            "browser.clear_storage" => "browser_clear_storage",
            "browser.emulate_device" => "browser_emulate_device",
            "browser.emulate_media" => "browser_emulate_media",
            "browser.set_offline" => "browser_set_offline",
            other => other,
        }
    }
}

impl DomainExecutor for BrowserDomainExecutor {
    fn domain(&self) -> ToolDomain {
        ToolDomain::Browser
    }

    fn execute<'a>(
        &'a self,
        request: &'a ToolRequest,
        _definition: &'a ToolDefinition,
        cancel_token: ScopedCancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<serde_json::Value, ToolExecutionError>> + Send + 'a>>
    {
        Box::pin(async move {
            // Check cancellation before dispatching
            if cancel_token.is_cancelled() {
                return Err(ToolExecutionError::Cancelled(
                    "Execution cancelled prior to dispatch.".to_string(),
                ));
            }

            let app = match &self.app {
                Some(a) => a,
                None => {
                    #[cfg(test)]
                    {
                        return Ok(json!({
                            "mock": true,
                            "tool": request.tool_name,
                            "arguments": request.arguments,
                            "status": "success"
                        }));
                    }
                    #[cfg(not(test))]
                    {
                        return Err(ToolExecutionError::ExecutorUnavailable(
                            "Browser runtime AppHandle is unavailable.".to_string(),
                        ));
                    }
                }
            };

            let state = app.state::<BrowserState>();
            let legacy_name = Self::map_tool_name(&request.tool_name);

            // Execute through existing browser_tools engine with cancellation race
            tokio::select! {
                _ = cancel_token.cancelled() => {
                    Err(ToolExecutionError::Cancelled(
                        "Execution was cancelled during browser operation.".to_string(),
                    ))
                }
                res = execute_browser_tool_authorized(app.clone(), legacy_name, &request.arguments, state) => {
                    match res {
                        Ok(exec_res) => {
                            if exec_res.success {
                                Ok(exec_res.data.unwrap_or(json!({ "success": true })))
                            } else {
                                let err_msg = exec_res.error.unwrap_or_else(|| "Browser action failed.".to_string());
                                Err(ToolExecutionError::DomainError(err_msg))
                            }
                        }
                        Err(err) => Err(ToolExecutionError::DomainError(err)),
                    }
                }
            }
        })
    }
}
