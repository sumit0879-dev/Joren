//! joren.rs — Universal Tool Runtime domain implementation for Joren Self-Knowledge & Self-Control.
//!
//! Provides the canonical `joren.*` tool definitions and the `JorenDomainExecutor`.
//! Enforces least-privilege, sanitization of introspection outputs, and strict authorization
//! scoping for self-control cancellation actions.

use crate::events::TaskId;
use crate::runtime::EdithRuntimeState;
use crate::task::types::TaskOwner;
use crate::tools::cancellation::ScopedCancellationToken;
use crate::tools::executor::DomainExecutor;
use crate::tools::types::{ToolDefinition, ToolDomain, ToolExecutionError, ToolRequest};
use serde_json::json;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

/// Returns canonical definitions for all active `joren.*` tools.
pub fn get_joren_definitions() -> Vec<ToolDefinition> {
    vec![
        // 1. joren.get_runtime_status
        ToolDefinition::new(
            "joren.get_runtime_status",
            ToolDomain::Joren,
            "Returns a high-level operational status summary of Joren including autonomy state, active session/turn, active task count, running tool count, security mode, and uptime.",
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
            true,
            5000,
        ),
        // 2. joren.get_capabilities
        ToolDefinition::new(
            "joren.get_capabilities",
            ToolDomain::Joren,
            "Returns a structured catalog of all available tool domains, tools per domain, and active AI provider capabilities (streaming, vision, tool calling).",
            json!({
                "type": "object",
                "properties": {
                    "domain": {
                        "type": "string",
                        "description": "Optional domain filter (e.g. 'browser', 'computer', 'filesystem', 'system')"
                    }
                },
                "additionalProperties": false
            }),
            true,
            5000,
        ),
        // 3. joren.list_active_tasks
        ToolDefinition::new(
            "joren.list_active_tasks",
            ToolDomain::Joren,
            "Returns a bounded list of all currently active (queued or running) background tasks with their progress and goals.",
            json!({
                "type": "object",
                "properties": {
                    "limit": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": 50,
                        "description": "Maximum number of tasks to return (default 20)"
                    }
                },
                "additionalProperties": false
            }),
            true,
            5000,
        ),
        // 4. joren.get_task_details
        ToolDefinition::new(
            "joren.get_task_details",
            ToolDomain::Joren,
            "Retrieves the full lifecycle snapshot, progress metrics, and execution history of a specific task by its TaskId.",
            json!({
                "type": "object",
                "required": ["task_id"],
                "properties": {
                    "task_id": {
                        "type": "string",
                        "description": "The unique TaskId of the task to inspect"
                    }
                },
                "additionalProperties": false
            }),
            true,
            5000,
        ),
        // 5. joren.list_providers
        ToolDefinition::new(
            "joren.list_providers",
            ToolDomain::Joren,
            "Lists all registered AI provider adapters and their supported model capabilities (strictly sanitized, zero credentials or secrets).",
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
            true,
            5000,
        ),
        // 6. joren.get_browser_status
        ToolDefinition::new(
            "joren.get_browser_status",
            ToolDomain::Joren,
            "Returns a summary of open browser tabs, active tab ID, visibility, and tab control state with sanitized URLs.",
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
            true,
            5000,
        ),
        // 7. joren.get_computer_status
        ToolDefinition::new(
            "joren.get_computer_status",
            ToolDomain::Joren,
            "Returns desktop input control ownership state, last transition timestamp, and whether autonomous input simulation is currently permitted.",
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
            true,
            5000,
        ),
        // 8. joren.get_security_status
        ToolDefinition::new(
            "joren.get_security_status",
            ToolDomain::Joren,
            "Returns the current host security policy version, active security mode, and pending human confirmation requests (no secret hashes or parameters).",
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
            true,
            5000,
        ),
        // 9. joren.get_system_health
        ToolDefinition::new(
            "joren.get_system_health",
            ToolDomain::Joren,
            "Executes diagnostic health checks across all core subsystems (database, task runtime, tool runtime, provider registry, browser, computer control).",
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
            true,
            10000,
        ),
        // 10. joren.cancel_task (Self-Control)
        ToolDefinition::new(
            "joren.cancel_task",
            ToolDomain::Joren,
            "Cancels an active background task by its TaskId with an optional cancellation reason. Enforces caller ownership scope.",
            json!({
                "type": "object",
                "required": ["task_id"],
                "properties": {
                    "task_id": {
                        "type": "string",
                        "description": "Unique TaskId of the task to cancel"
                    },
                    "reason": {
                        "type": "string",
                        "description": "Optional explanation for the cancellation"
                    }
                },
                "additionalProperties": false
            }),
            false,
            5000,
        ),
        // 11. joren.cancel_tool_execution (Self-Control)
        ToolDefinition::new(
            "joren.cancel_tool_execution",
            ToolDomain::Joren,
            "Cancels an in-flight tool execution by its execution_id. Scoped strictly to the caller's active session, turn, or task.",
            json!({
                "type": "object",
                "required": ["execution_id"],
                "properties": {
                    "execution_id": {
                        "type": "string",
                        "description": "Unique execution_id of the in-flight tool to cancel"
                    },
                    "reason": {
                        "type": "string",
                        "description": "Optional explanation for the cancellation"
                    }
                },
                "additionalProperties": false
            }),
            false,
            5000,
        ),
        // 12. joren.navigate_view (Programmatic App Navigation)
        ToolDefinition::new(
            "joren.navigate_view",
            ToolDomain::Joren,
            "Switches the active application view (e.g. 'chat', 'browser', 'plugins', 'settings') programmatically without moving the user's mouse cursor.",
            json!({
                "type": "object",
                "required": ["view"],
                "properties": {
                    "view": {
                        "type": "string",
                        "enum": ["chat", "browser", "plugins", "settings"],
                        "description": "Destination view screen"
                    }
                },
                "additionalProperties": false
            }),
            false,
            5000,
        ),
        // 13. joren.open_browser_url (Programmatic Browser Control)
        ToolDefinition::new(
            "joren.open_browser_url",
            ToolDomain::Joren,
            "Opens a URL in a Joren browser tab programmatically and switches the UI to the browser view without moving the cursor.",
            json!({
                "type": "object",
                "required": ["url"],
                "properties": {
                    "url": {
                        "type": "string",
                        "description": "The HTTP or HTTPS URL to load"
                    },
                    "new_tab": {
                        "type": "boolean",
                        "description": "Whether to open in a new tab (default true)"
                    }
                },
                "additionalProperties": false
            }),
            false,
            10000,
        ),
        // 14. joren.switch_browser_tab (Programmatic Tab Switching)
        ToolDefinition::new(
            "joren.switch_browser_tab",
            ToolDomain::Joren,
            "Activates a specific open browser tab by tab_id programmatically and switches to the browser view.",
            json!({
                "type": "object",
                "required": ["tab_id"],
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Unique tab ID to switch to"
                    }
                },
                "additionalProperties": false
            }),
            false,
            5000,
        ),
        // 15. joren.show_visual (Interactive Visual Hub Renderer)
        ToolDefinition::new(
            "joren.show_visual",
            ToolDomain::Joren,
            "Renders rich interactive visual content (sandboxes HTML, charts, tables, KPI cards, or diagrams) in Joren's Visual Hub side drawer.",
            json!({
                "type": "object",
                "required": ["title", "kind"],
                "properties": {
                    "title": { "type": "string", "description": "Visual panel heading" },
                    "kind": { "type": "string", "enum": ["html", "chart", "table", "mermaid", "cards"] },
                    "html": { "type": "string", "description": "Optional interactive HTML/SVG/CSS document when kind='html'" },
                    "summary": { "type": "string", "description": "Short accompanying explanation" },
                    "data": { "type": ["object", "array", "string"], "description": "Structured JSON payload for chart/table/cards/mermaid" }
                }
            }),
            false,
            5000,
        ),
        // 16. joren.list_skills (Discover SKILL.md playbooks)
        ToolDefinition::new(
            "joren.list_skills",
            ToolDomain::Joren,
            "Lists all installed custom SKILL.md playbooks along with their enabled state, triggers, and allowed tools.",
            json!({ "type": "object", "properties": {}, "additionalProperties": false }),
            true,
            5000,
        ),
        // 17. joren.read_skill (Read SKILL.md full instructions)
        ToolDefinition::new(
            "joren.read_skill",
            ToolDomain::Joren,
            "Reads the full Markdown workflow instructions of a specific custom SKILL.md playbook by id or name.",
            json!({
                "type": "object",
                "required": ["id"],
                "properties": {
                    "id": { "type": "string", "description": "Playbook ID or name" }
                },
                "additionalProperties": false
            }),
            true,
            5000,
        ),
        // 18. joren.dispatch_agent_team (Launch Joren's Agent Town mission)
        ToolDefinition::new(
            "joren.dispatch_agent_team",
            ToolDomain::Joren,
            "Launches Joren's Agent Town multi-agent team (Architect, Browser Scout, Systems Engineer, QA Reviewer, Visual Designer) on a goal and switches view to Agent Town.",
            json!({
                "type": "object",
                "required": ["goal"],
                "properties": {
                    "goal": { "type": "string", "description": "Complex goal to delegate to the Agent Town squad" }
                },
                "additionalProperties": false
            }),
            false,
            10000,
        ),
    ]
}

/// Returns canonical definitions for all active `edith.*` tools for backward compatibility.
pub fn get_edith_definitions() -> Vec<ToolDefinition> {
    super::edith::get_edith_definitions()
}

/// Domain executor handling all `joren.*` tool dispatches.
pub struct JorenDomainExecutor {
    runtime_state: Arc<EdithRuntimeState>,
}

impl JorenDomainExecutor {
    pub fn new(runtime_state: Arc<EdithRuntimeState>) -> Self {
        Self { runtime_state }
    }
}

impl DomainExecutor for JorenDomainExecutor {
    fn domain(&self) -> ToolDomain {
        ToolDomain::Joren
    }

    fn execute<'a>(
        &'a self,
        request: &'a ToolRequest,
        _definition: &'a ToolDefinition,
        cancel_token: ScopedCancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<serde_json::Value, ToolExecutionError>> + Send + 'a>>
    {
        let state = self.runtime_state.clone();
        let tool_name = request.tool_name.clone();
        let args = request.arguments.clone();
        let correlation = request.correlation.clone();

        Box::pin(async move {
            if cancel_token.is_cancelled() {
                return Err(ToolExecutionError::Cancelled(
                    "Operation cancelled prior to dispatch.".to_string(),
                ));
            }

            match tool_name.as_str() {
                // ============================================================
                // 1. SELF-KNOWLEDGE TOOLS
                // ============================================================
                "joren.get_runtime_status" | "edith.get_runtime_status" | "app.get_status" => {
                    let status = state.get_runtime_status(correlation.conversation_id).await;
                    let mut val = serde_json::to_value(status).map_err(|e| {
                        ToolExecutionError::DomainError(format!(
                            "Failed to serialize runtime status: {}",
                            e
                        ))
                    })?;
                    if let Some(map) = val.as_object_mut() {
                        map.insert(
                            "product_identity".to_string(),
                            json!({
                                "name": "Joren",
                                "version": env!("CARGO_PKG_VERSION"),
                                "platform": std::env::consts::OS,
                                "arch": std::env::consts::ARCH,
                                "browser_runtime": "Chromium / CEF 156 Embedded Host",
                                "storage": "Local SQLite database + LanceDB semantic vectors (100% offline)",
                                "cloud_network_dependent": ["Google Gemini Live", "OpenAI Realtime", "OpenRouter Realtime", "Web Navigation"],
                                "local_offline_capabilities": ["Local SQLite", "LanceDB vector memory", "Offline MFCC+DTW Joren wake word", "Windows UIA background control", "Win32 click-through overlay", "Loopback MCP server", "Browser offline files"]
                            }),
                        );
                    }
                    Ok(val)
                }

                "joren.get_capabilities" | "edith.get_capabilities" => {
                    let domain_filter = args.get("domain").and_then(|v| v.as_str());
                    let catalog = state.get_capabilities(domain_filter).await;
                    let mut val = serde_json::to_value(catalog).map_err(|e| {
                        ToolExecutionError::DomainError(format!(
                            "Failed to serialize capabilities catalog: {}",
                            e
                        ))
                    })?;
                    if let Some(map) = val.as_object_mut() {
                        map.insert(
                            "capability_tiers".to_string(),
                            json!({
                                "supported": "All registered tool domains (browser, computer, edith, joren)",
                                "configured": "Providers with active API keys (Gemini, OpenAI, OpenRouter)",
                                "currently_available": "CEF browser host active, local SQLite connected, LanceDB ready",
                                "authorized": "Read-only actions pre-authorized in Standard security mode; mutating actions prompt approval"
                            }),
                        );
                    }
                    Ok(val)
                }

                "joren.list_active_tasks" | "edith.list_active_tasks" => {
                    let limit = args
                        .get("limit")
                        .and_then(|v| v.as_u64())
                        .map(|v| v as usize)
                        .unwrap_or(20);
                    let tasks = state.list_active_tasks(limit).await;
                    serde_json::to_value(tasks).map_err(|e| {
                        ToolExecutionError::DomainError(format!(
                            "Failed to serialize active tasks: {}",
                            e
                        ))
                    })
                }

                "joren.get_task_details" | "edith.get_task_details" => {
                    let task_id_str = args
                        .get("task_id")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| {
                            ToolExecutionError::InvalidArguments(
                                "Missing required argument 'task_id'.".to_string(),
                            )
                        })?;
                    let task_id = TaskId::from(task_id_str);
                    let snapshot = state
                        .get_task_details(&task_id)
                        .await
                        .ok_or_else(|| {
                            ToolExecutionError::DomainError(format!(
                                "Task '{}' not found in active runtime registry.",
                                task_id_str
                            ))
                        })?;
                    serde_json::to_value(snapshot).map_err(|e| {
                        ToolExecutionError::DomainError(format!(
                            "Failed to serialize task snapshot: {}",
                            e
                        ))
                    })
                }

                "joren.list_providers" | "edith.list_providers" => {
                    let providers = state.list_providers().await;
                    serde_json::to_value(providers).map_err(|e| {
                        ToolExecutionError::DomainError(format!(
                            "Failed to serialize provider registry status: {}",
                            e
                        ))
                    })
                }

                "joren.get_browser_status" | "edith.get_browser_status" => {
                    let status = state.get_browser_status().await;
                    serde_json::to_value(status).map_err(|e| {
                        ToolExecutionError::DomainError(format!(
                            "Failed to serialize browser status: {}",
                            e
                        ))
                    })
                }

                "joren.get_computer_status" | "edith.get_computer_status" => {
                    let status = state.get_computer_status();
                    serde_json::to_value(status).map_err(|e| {
                        ToolExecutionError::DomainError(format!(
                            "Failed to serialize computer control status: {}",
                            e
                        ))
                    })
                }

                "joren.get_security_status" | "edith.get_security_status" => {
                    let status = state.get_security_status().await;
                    serde_json::to_value(status).map_err(|e| {
                        ToolExecutionError::DomainError(format!(
                            "Failed to serialize security status: {}",
                            e
                        ))
                    })
                }

                "joren.get_system_health" | "edith.get_system_health" => {
                    let health = state.get_system_health().await;
                    serde_json::to_value(health).map_err(|e| {
                        ToolExecutionError::DomainError(format!(
                            "Failed to serialize system health: {}",
                            e
                        ))
                    })
                }

                // ============================================================
                // 2. SELF-CONTROL TOOLS
                // ============================================================
                "joren.cancel_task" | "edith.cancel_task" => {
                    let task_id_str = args
                        .get("task_id")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| {
                            ToolExecutionError::InvalidArguments(
                                "Missing required argument 'task_id'.".to_string(),
                            )
                        })?;
                    let reason = args
                        .get("reason")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    let task_id = TaskId::from(task_id_str);

                    let target_task = state
                        .get_task_details(&task_id)
                        .await
                        .ok_or_else(|| {
                            ToolExecutionError::DomainError(format!(
                                "Task '{}' not found in active runtime registry.",
                                task_id_str
                            ))
                        })?;

                    let mut authorized = false;

                    if let Some(ref caller_turn) = correlation.turn_id {
                        if target_task.correlation.turn_id.as_deref() == Some(caller_turn) {
                            authorized = true;
                        }
                        if target_task.owner == TaskOwner::Turn(caller_turn.clone()) {
                            authorized = true;
                        }
                    }

                    if let Some(ref caller_task) = correlation.task_id {
                        if caller_task == task_id_str {
                            authorized = true;
                        }
                    }

                    if let Some(ref caller_session) = correlation.conversation_id {
                        if target_task.correlation.conversation_id.as_deref()
                            == Some(caller_session)
                        {
                            authorized = true;
                        }
                    }

                    if !authorized {
                        return Err(ToolExecutionError::DomainError(format!(
                            "Authorization Violation: Task '{}' belongs to {:?} and cannot be cancelled from an unrelated scope.",
                            task_id_str, target_task.owner
                        )));
                    }

                    state
                        .task_runtime()
                        .cancel_task(&task_id, reason.clone())
                        .await
                        .map_err(|e| {
                            ToolExecutionError::DomainError(format!(
                                "Failed to cancel task '{}': {}",
                                task_id_str, e
                            ))
                        })?;

                    Ok(json!({
                        "cancelled": true,
                        "task_id": task_id_str,
                        "reason": reason
                    }))
                }

                "joren.cancel_tool_execution" | "edith.cancel_tool_execution" => {
                    let exec_id = args
                        .get("execution_id")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| {
                            ToolExecutionError::InvalidArguments(
                                "Missing required argument 'execution_id'.".to_string(),
                            )
                        })?;
                    let reason = args
                        .get("reason")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());

                    let scope = state
                        .tool_router()
                        .cancellation()
                        .execution_scope(exec_id)
                        .await
                        .ok_or_else(|| {
                            ToolExecutionError::DomainError(format!(
                                "Tool execution '{}' is not actively running or already completed.",
                                exec_id
                            ))
                        })?;

                    let (exec_session, exec_turn, exec_task) = scope;
                    let authorized = correlation
                        .conversation_id
                        .as_deref()
                        .is_some_and(|s| exec_session.as_deref() == Some(s))
                        || correlation
                            .turn_id
                            .as_deref()
                            .is_some_and(|t| exec_turn.as_deref() == Some(t))
                        || correlation
                            .task_id
                            .as_deref()
                            .is_some_and(|k| exec_task.as_deref() == Some(k));

                    if !authorized {
                        return Err(ToolExecutionError::DomainError(format!(
                            "Authorization Violation: Tool execution '{}' belongs to a different session, turn, or task and cannot be cancelled.",
                            exec_id
                        )));
                    }

                    let cancelled = state.tool_router().cancel_execution(exec_id).await;

                    Ok(json!({
                        "cancelled": cancelled,
                        "execution_id": exec_id,
                        "reason": reason
                    }))
                }

                // ============================================================
                // 3. PROGRAMMATIC APP SELF-CONTROL TOOLS
                // ============================================================
                "joren.navigate_view" | "app.navigate_view" => {
                    let view = args
                        .get("view")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| {
                            ToolExecutionError::InvalidArguments(
                                "Missing required argument 'view'.".to_string(),
                            )
                        })?;

                    let app = state.app_handle().ok_or_else(|| {
                        ToolExecutionError::ExecutorUnavailable(
                            "Navigation requires an active desktop AppHandle.".to_string(),
                        )
                    })?;
                    let _ = app.emit("joren-navigate-view", json!({ "view": view }));

                    if view == "browser" {
                        let _ = crate::cef::tabs::show_active(&json!({}));
                    }

                    Ok(json!({
                        "success": true,
                        "view": view,
                        "message": format!("Successfully navigated to '{}' view.", view)
                    }))
                }

                "joren.open_browser_url" | "app.open_browser_url" => {
                    let url = args
                        .get("url")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| {
                            ToolExecutionError::InvalidArguments(
                                "Missing required argument 'url'.".to_string(),
                            )
                        })?
                        .trim();

                    let url_lower = url.to_ascii_lowercase();
                    if !(url_lower.starts_with("http://") || url_lower.starts_with("https://")) {
                        return Err(ToolExecutionError::InvalidArguments(
                            "Only 'http://' and 'https://' URLs are allowed.".to_string(),
                        ));
                    }

                    let app = state.app_handle().ok_or_else(|| {
                        ToolExecutionError::ExecutorUnavailable(
                            "Opening a browser URL requires an active desktop AppHandle.".to_string(),
                        )
                    })?;

                    let new_tab = args
                        .get("new_tab")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true);

                    let tab_res = if new_tab {
                        let create_args = json!({
                            "url": url,
                            "activate": true
                        });
                        crate::cef::tabs::create_tab(&create_args)
                    } else {
                        let active_tab_id = crate::cef::tabs::get_state()
                            .ok()
                            .and_then(|st| {
                                st.get("active_tab_id")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string())
                            });
                        if let Some(tab_id) = active_tab_id {
                            crate::cef::tabs::navigate_tab(&json!({
                                "tab_id": tab_id,
                                "url": url
                            }))
                        } else {
                            crate::cef::tabs::create_tab(&json!({
                                "url": url,
                                "activate": true
                            }))
                        }
                    }
                    .map_err(|e| {
                        ToolExecutionError::DomainError(format!(
                            "Failed to open URL in browser: {}",
                            e
                        ))
                    })?;

                    let _ = app.emit("joren-navigate-view", json!({ "view": "browser" }));
                    let _ = crate::cef::tabs::show_active(&json!({}));

                    Ok(json!({
                        "success": true,
                        "url": url,
                        "new_tab": new_tab,
                        "tab": tab_res,
                        "message": format!("Successfully loaded '{}' in Joren Browser.", url)
                    }))
                }

                "joren.switch_browser_tab" | "app.switch_browser_tab" => {
                    let tab_id = args
                        .get("tab_id")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| {
                            ToolExecutionError::InvalidArguments(
                                "Missing required argument 'tab_id'.".to_string(),
                            )
                        })?;

                    let app = state.app_handle().ok_or_else(|| {
                        ToolExecutionError::ExecutorUnavailable(
                            "Switching browser tabs requires an active desktop AppHandle.".to_string(),
                        )
                    })?;

                    let switch_args = json!({ "tab_id": tab_id });
                    let res = crate::cef::tabs::switch_tab(&switch_args).map_err(|e| {
                        ToolExecutionError::DomainError(format!(
                            "Failed to switch browser tab: {}",
                            e
                        ))
                    })?;

                    let _ = app.emit("joren-navigate-view", json!({ "view": "browser" }));
                    let _ = crate::cef::tabs::show_active(&json!({}));

                    Ok(json!({
                        "success": true,
                        "tab_id": tab_id,
                        "result": res,
                        "message": format!("Successfully switched to tab '{}'.", tab_id)
                    }))
                }

                // ============================================================
                // 4. VISUAL HUB & CUSTOM SKILL.MD PLAYBOOKS
                // ============================================================
                "joren.show_visual" => {
                    let title = args
                        .get("title")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| ToolExecutionError::InvalidArguments("Missing 'title'.".to_string()))?;
                    let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("cards");
                    let app = state.app_handle().ok_or_else(|| {
                        ToolExecutionError::ExecutorUnavailable(
                            "Visual Hub requires an active desktop AppHandle.".to_string(),
                        )
                    })?;
                    let payload = json!({
                        "id": format!("vis_{}", uuid::Uuid::new_v4()),
                        "title": title,
                        "kind": kind,
                        "html": args.get("html").and_then(|v| v.as_str()),
                        "summary": args.get("summary").and_then(|v| v.as_str()),
                        "data": args.get("data").cloned(),
                        "created_at": chrono::Utc::now().timestamp_millis(),
                    });
                    let _ = app.emit("joren-visual-show", payload.clone());
                    Ok(json!({
                        "success": true,
                        "rendered": true,
                        "title": title,
                        "kind": kind
                    }))
                }

                "joren.list_skills" => {
                    let skills = crate::skills::list_skills()
                        .map_err(|e| ToolExecutionError::DomainError(e))?;
                    Ok(json!({ "skills": skills }))
                }

                "joren.read_skill" => {
                    let id = args
                        .get("id")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| ToolExecutionError::InvalidArguments("Missing 'id'.".to_string()))?;
                    let skill = crate::skills::get_skill(id)
                        .map_err(|e| ToolExecutionError::DomainError(e))?;
                    serde_json::to_value(skill).map_err(|e| {
                        ToolExecutionError::DomainError(format!(
                            "Failed to serialize skill '{}': {}",
                            id, e
                        ))
                    })
                }

                "joren.dispatch_agent_team" => {
                    let goal = args
                        .get("goal")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| ToolExecutionError::InvalidArguments("Missing 'goal'.".to_string()))?
                        .to_string();
                    if let Some(app) = state.app_handle() {
                        let st = crate::agents::agent_town_start_mission(app.clone(), goal.clone())
                            .await
                            .map_err(ToolExecutionError::DomainError)?;
                        let _ = app.emit("joren-navigate-view", json!({ "view": "agent_town" }));
                        Ok(json!({
                            "success": true,
                            "mission_id": st.mission_id,
                            "goal": goal,
                            "status": st.status
                        }))
                    } else {
                        Err(ToolExecutionError::DomainError("Agent Town requires active AppHandle".to_string()))
                    }
                }

                _ => Err(ToolExecutionError::DomainError(format!(
                    "Operation '{}' is not implemented in joren domain executor.",
                    tool_name
                ))),
            }
        })
    }
}
