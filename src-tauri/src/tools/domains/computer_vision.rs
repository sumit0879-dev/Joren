//! computer_vision.rs — Vision-Guided Autonomous Computer Use Loop
//!
//! Captures desktop screenshots, queries a multimodal Vision-Language Model
//! for the next concrete UI action, executes it with Win32 input safety guards,
//! and verifies progress step-by-step until completion, cancellation, or ESC abort.

use crate::ai::credentials::{CredentialStore, SettingsCredentialStore};
use crate::ai::provider::{ChatMessage, GenerateRequest};
use crate::computer_control::{ComputerControlState, GLOBAL_COMPUTER_CONTROL_MGR};
use crate::tools::cancellation::ScopedCancellationToken;
use crate::tools::domains::computer_platform::{is_abort_hotkey_pressed, ComputerPlatform};
use crate::tools::types::ToolExecutionError;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisionActionPlan {
    #[serde(default)]
    pub thought: String,
    pub action: String,
    #[serde(default)]
    pub x: Option<i32>,
    #[serde(default)]
    pub y: Option<i32>,
    #[serde(default)]
    pub end_x: Option<i32>,
    #[serde(default)]
    pub end_y: Option<i32>,
    #[serde(default)]
    pub normalized: Option<bool>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub keys: Option<Vec<String>>,
    #[serde(default)]
    pub direction: Option<String>,
    #[serde(default)]
    pub amount: Option<i32>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub ms: Option<u64>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

/// Extracts and parses a `VisionActionPlan` JSON payload from model output
/// (handles optional ```json code fences).
pub fn parse_vision_action_plan(raw: &str) -> Result<VisionActionPlan, String> {
    let trimmed = raw.trim();
    let candidate = if let Some(start) = trimmed.find('{') {
        if let Some(end) = trimmed.rfind('}') {
            if end >= start {
                &trimmed[start..=end]
            } else {
                trimmed
            }
        } else {
            trimmed
        }
    } else {
        trimmed
    };

    serde_json::from_str::<VisionActionPlan>(candidate)
        .map_err(|e| format!("Failed to parse vision action JSON: {} (raw: {})", e, trimmed))
}

fn emit_control_update(app: Option<&AppHandle>) {
    if let Some(handle) = app {
        let _ = handle.emit(
            "computer-control-updated",
            GLOBAL_COMPUTER_CONTROL_MGR.get_control_info(),
        );
    }
}

fn resolve_vision_provider(
    app: Option<&AppHandle>,
    requested_provider: Option<&str>,
    requested_model: Option<&str>,
) -> Result<(String, String, Option<String>), ToolExecutionError> {
    let handle = app.ok_or_else(|| {
        ToolExecutionError::DomainError(
            "Vision loop requires active desktop runtime AppHandle.".to_string(),
        )
    })?;

    let settings_map = if let Some(db_state) = handle.try_state::<crate::db::DbState>() {
        let conn = db_state
            .conn
            .lock()
            .map_err(|e| ToolExecutionError::DomainError(e.to_string()))?;
        crate::db::get_all_settings(&conn).unwrap_or_default()
    } else {
        std::collections::HashMap::new()
    };

    let cred_store = SettingsCredentialStore::new(settings_map.clone());
    let active_prov = requested_provider
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            settings_map
                .get("selectedProvider")
                .filter(|s| !s.trim().is_empty())
                .cloned()
        })
        .or_else(|| {
            settings_map
                .get("activeProvider")
                .filter(|s| !s.trim().is_empty())
                .cloned()
        })
        .unwrap_or_else(|| "gemini".to_string());

    let active_model = requested_model
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            settings_map
                .get("selectedModel")
                .filter(|s| !s.trim().is_empty())
                .cloned()
        })
        .or_else(|| {
            settings_map
                .get("model")
                .filter(|s| !s.trim().is_empty())
                .cloned()
        })
        .unwrap_or_else(|| "gemini-2.5-flash".to_string());

    let is_vision_capable = active_prov == "gemini"
        || active_prov == "openai"
        || active_prov.starts_with("custom")
        || active_model.to_lowercase().contains("vision")
        || active_model.to_lowercase().contains("gemini")
        || active_model.to_lowercase().contains("4o")
        || active_model.to_lowercase().contains("scout")
        || active_model.to_lowercase().contains("maverick");

    let (chosen_provider, chosen_model) = if is_vision_capable {
        (active_prov, active_model)
    } else if cred_store
        .get_credential("gemini")
        .ok()
        .flatten()
        .is_some()
    {
        ("gemini".to_string(), "gemini-2.5-flash".to_string())
    } else {
        (active_prov, "meta-llama/llama-4-scout-17b-16e-instruct".to_string())
    };

    let creds = cred_store
        .get_credential(&chosen_provider)
        .map_err(|e| ToolExecutionError::DomainError(e.to_string()))?;

    Ok((chosen_provider, chosen_model, creds))
}

fn scale_coord(val: i32, max_dim: i32, normalized: bool) -> i32 {
    let safe_max = max_dim.max(1);
    if normalized {
        ((val.clamp(0, 1000) as f64 / 1000.0) * safe_max as f64)
            .round()
            .clamp(0.0, (safe_max - 1) as f64) as i32
    } else {
        val.clamp(0, safe_max - 1)
    }
}

fn normalize_hotkey_token(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "control" | "ctrl" | "lctrl" | "rctrl" => "ctrl".to_string(),
        "alt" | "option" | "lalt" | "ralt" => "alt".to_string(),
        "shift" | "lshift" | "rshift" => "shift".to_string(),
        "meta" | "super" | "command" | "cmd" | "win" | "windows" | "lwin" | "rwin" => {
            "win".to_string()
        }
        "delete" | "del" => "del".to_string(),
        other => other.to_string(),
    }
}

fn is_blocked_vision_hotkey(keys: &[String]) -> Option<String> {
    let mut norm: Vec<String> = keys
        .iter()
        .map(|k| normalize_hotkey_token(k))
        .filter(|k| !k.is_empty())
        .collect();
    norm.sort();
    norm.dedup();
    let has = |t: &str| norm.iter().any(|k| k == t);
    if has("ctrl") && has("alt") && has("del") {
        return Some(norm.join("+"));
    }
    if has("win") && (has("r") || has("l")) {
        return Some(norm.join("+"));
    }
    None
}

struct ControlReleaseGuard {
    app: Option<AppHandle>,
}

impl Drop for ControlReleaseGuard {
    fn drop(&mut self) {
        let _ = GLOBAL_COMPUTER_CONTROL_MGR.release_ai_control();
        emit_control_update(self.app.as_ref());
    }
}

/// Runs a bounded screenshot -> VLM reasoning -> desktop input execution loop.
pub async fn run_vision_task(
    app: Option<AppHandle>,
    platform: Arc<dyn ComputerPlatform>,
    goal: &str,
    max_steps: usize,
    requested_provider: Option<&str>,
    requested_model: Option<&str>,
    cancel_token: ScopedCancellationToken,
) -> Result<serde_json::Value, ToolExecutionError> {
    if goal.trim().is_empty() {
        return Err(ToolExecutionError::InvalidArguments(
            "Vision task requires a non-empty 'goal'.".to_string(),
        ));
    }

    let (provider_id, model_id, creds) =
        resolve_vision_provider(app.as_ref(), requested_provider, requested_model)?;

    let runtime_state = app
        .as_ref()
        .and_then(|h| h.try_state::<crate::runtime::EdithRuntimeState>());

    let adapter = if let Some(ref rs) = runtime_state {
        let reg = rs.provider_registry().read().await;
        reg.resolve_provider(&provider_id)
            .map_err(|e| ToolExecutionError::DomainError(e.to_string()))?
    } else {
        return Err(ToolExecutionError::DomainError(
            "ProviderRegistry runtime state unavailable.".to_string(),
        ));
    };

    let text_cap = adapter.as_text_generation().ok_or_else(|| {
        ToolExecutionError::DomainError(format!(
            "Provider '{}' does not support multimodal text generation.",
            provider_id
        ))
    })?;

    let task_id = format!("vision_{}", uuid::Uuid::new_v4());
    GLOBAL_COMPUTER_CONTROL_MGR
        .request_ai_control(Some(task_id.clone()), Some(format!("Vision task: {}", goal)))
        .map_err(ToolExecutionError::DomainError)?;
    emit_control_update(app.as_ref());
    let _release_guard = ControlReleaseGuard { app: app.clone() };

    let bounded_steps = max_steps.clamp(1, 25);
    let mut history_trace: Vec<serde_json::Value> = Vec::new();
    let mut final_summary = String::new();
    let mut completed = false;

    for step in 1..=bounded_steps {
        if cancel_token.is_cancelled() {
            return Err(ToolExecutionError::Cancelled(
                "Vision task cancelled by operator.".to_string(),
            ));
        }
        if GLOBAL_COMPUTER_CONTROL_MGR.get_control_state() == ComputerControlState::AiPaused {
            return Err(ToolExecutionError::DomainError(
                "Vision task paused: human operator took control.".to_string(),
            ));
        }
        if is_abort_hotkey_pressed() {
            let _ = GLOBAL_COMPUTER_CONTROL_MGR
                .pause_ai_control(Some("Operator pressed ESC abort fail-safe.".to_string()));
            emit_control_update(app.as_ref());
            return Err(ToolExecutionError::Cancelled(
                "Vision task aborted by ESC fail-safe hotkey.".to_string(),
            ));
        }

        let metrics = platform
            .observe_screen()
            .map_err(|e| ToolExecutionError::DomainError(format!("Observe failed: {}", e)))?;
        let screenshot_url = platform
            .screenshot("screen")
            .map_err(|e| ToolExecutionError::DomainError(format!("Screenshot failed: {}", e)))?;

        let active_title = metrics
            .active_window
            .as_ref()
            .map(|w| format!("{} ({})", w.title, w.process_name))
            .unwrap_or_else(|| "None".to_string());

        let system_prompt = format!(
            "You are Joren's autonomous Windows Desktop Vision Agent.\n\
             Goal: {goal}\n\
             Screen resolution (physical target coordinates): {w}x{h} (cursor currently at {cx},{cy}).\n\
             Active window: {active_title}\n\
             Reply ONLY with a single raw JSON object (no markdown commentary outside JSON):\n\
             {{\n\
               \"thought\": \"brief observation and reason\",\n\
               \"action\": \"click\" | \"double_click\" | \"right_click\" | \"move\" | \"scroll\" | \"drag\" | \"type\" | \"press_key\" | \"hotkey\" | \"focus_window\" | \"wait\" | \"done\" | \"fail\",\n\
               \"normalized\": true,\n\
               \"x\": 0..1000, \"y\": 0..1000,\n\
               \"end_x\": 0..1000, \"end_y\": 0..1000,\n\
               \"text\": \"string for type\",\n\
               \"key\": \"enter|tab|escape|backspace|space|up|down|left|right|...\",\n\
               \"keys\": [\"ctrl\", \"l\"],\n\
               \"direction\": \"up|down|left|right\", \"amount\": 3,\n\
               \"title\": \"window title for focus_window\",\n\
               \"ms\": 600,\n\
               \"summary\": \"final completion summary when action is done\",\n\
               \"reason\": \"failure explanation when action is fail\"\n\
             }}\n\
             Rules:\n\
             - Use \"normalized\": true with 0..1000 coordinates relative to the screenshot image.\n\
             - Never trigger Ctrl+Alt+Del, Win+R, Win+L, or UAC prompts.\n\
             - Choose \"done\" immediately once the goal is visibly achieved.",
            goal = goal,
            w = metrics.primary_width,
            h = metrics.primary_height,
            cx = metrics.cursor_x,
            cy = metrics.cursor_y,
            active_title = active_title
        );

        let prior = if history_trace.is_empty() {
            "No previous actions yet.".to_string()
        } else {
            let tail: Vec<_> = history_trace.iter().rev().take(6).rev().cloned().collect();
            serde_json::to_string(&tail).unwrap_or_default()
        };

        let user_prompt = format!(
            "Step {}/{}. Prior actions: {}. Inspect the screenshot and emit ONLY the next JSON action.",
            step, bounded_steps, prior
        );

        let req = GenerateRequest {
            model: model_id.clone(),
            messages: vec![
                ChatMessage::system(system_prompt),
                ChatMessage::user_with_images(user_prompt, vec![screenshot_url]),
            ],
            temperature: 0.15,
            max_tokens: Some(450),
            stream: false,
            tools: None,
            tool_choice: None,
        };

        let resp = text_cap
            .generate(&req, &creds)
            .await
            .map_err(|e| ToolExecutionError::DomainError(format!("Vision VLM call failed: {}", e)))?;

        let plan = parse_vision_action_plan(&resp.text)
            .map_err(ToolExecutionError::DomainError)?;

        if let Some(ref handle) = app {
            let _ = handle.emit(
                "joren-computer-vision-step",
                json!({
                    "taskId": task_id,
                    "step": step,
                    "maxSteps": bounded_steps,
                    "thought": plan.thought,
                    "action": plan.action,
                    "goal": goal
                }),
            );
        }

        let norm = plan.normalized.unwrap_or(true);
        let mapped_x = plan
            .x
            .map(|v| scale_coord(v, metrics.primary_width, norm));
        let mapped_y = plan
            .y
            .map(|v| scale_coord(v, metrics.primary_height, norm));

        let action_name = plan.action.trim().to_lowercase();
        match action_name.as_str() {
            "done" => {
                final_summary = plan
                    .summary
                    .unwrap_or_else(|| format!("Completed visual goal in {} steps.", step));
                completed = true;
                history_trace.push(json!({ "step": step, "action": "done", "thought": plan.thought }));
                break;
            }
            "fail" => {
                let reason = plan
                    .reason
                    .unwrap_or_else(|| "Vision agent reported task cannot proceed.".to_string());
                return Err(ToolExecutionError::DomainError(reason));
            }
            "click" => {
                platform
                    .click("left", mapped_x, mapped_y)
                    .map_err(ToolExecutionError::DomainError)?;
            }
            "double_click" => {
                platform
                    .double_click(mapped_x, mapped_y)
                    .map_err(ToolExecutionError::DomainError)?;
            }
            "right_click" => {
                platform
                    .right_click(mapped_x, mapped_y)
                    .map_err(ToolExecutionError::DomainError)?;
            }
            "move" => {
                if let (Some(cx), Some(cy)) = (mapped_x, mapped_y) {
                    platform
                        .move_cursor(cx, cy)
                        .map_err(ToolExecutionError::DomainError)?;
                }
            }
            "scroll" => {
                let dir = plan.direction.as_deref().unwrap_or("down");
                let amt = plan.amount.unwrap_or(3);
                platform
                    .scroll(dir, amt, mapped_x, mapped_y)
                    .map_err(ToolExecutionError::DomainError)?;
            }
            "drag" => {
                if let (Some(sx), Some(sy), Some(ex), Some(ey)) = (
                    mapped_x,
                    mapped_y,
                    plan.end_x.map(|v| scale_coord(v, metrics.primary_width, norm)),
                    plan.end_y.map(|v| scale_coord(v, metrics.primary_height, norm)),
                ) {
                    platform
                        .drag(sx, sy, ex, ey)
                        .map_err(ToolExecutionError::DomainError)?;
                }
            }
            "type" => {
                if let Some(ref t) = plan.text {
                    platform
                        .type_text(t)
                        .map_err(ToolExecutionError::DomainError)?;
                }
            }
            "press_key" => {
                if let Some(ref k) = plan.key {
                    platform
                        .press_key(k)
                        .map_err(ToolExecutionError::DomainError)?;
                }
            }
            "hotkey" => {
                if let Some(ref keys) = plan.keys {
                    if let Some(blocked) = is_blocked_vision_hotkey(keys) {
                        return Err(ToolExecutionError::DomainError(format!(
                            "Blocked unsafe hotkey '{}' in autonomous vision loop.",
                            blocked
                        )));
                    }
                    platform
                        .hotkey(keys)
                        .map_err(ToolExecutionError::DomainError)?;
                }
            }
            "focus_window" => {
                if let Some(ref title) = plan.title {
                    let _ = platform.focus_window(title, None);
                }
            }
            "wait" => {
                let ms = plan.ms.unwrap_or(600).min(3000);
                tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
            }
            other => {
                history_trace.push(json!({
                    "step": step,
                    "action": other,
                    "warning": "Unrecognized vision action skipped"
                }));
            }
        }

        history_trace.push(json!({
            "step": step,
            "action": action_name,
            "x": mapped_x,
            "y": mapped_y,
            "thought": plan.thought
        }));

        tokio::time::sleep(std::time::Duration::from_millis(420)).await;
    }

    Ok(json!({
        "success": completed,
        "goal": goal,
        "provider_used": provider_id,
        "model_used": model_id,
        "steps_executed": history_trace.len(),
        "summary": if completed { final_summary } else { format!("Reached max {} visual steps without terminal 'done' signal.", bounded_steps) },
        "trace": history_trace
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_vision_action_plan_handles_code_fence() {
        let raw = "```json\n{\"thought\":\"Click search\",\"action\":\"click\",\"normalized\":true,\"x\":500,\"y\":250}\n```";
        let plan = parse_vision_action_plan(raw).expect("Should parse fenced JSON");
        assert_eq!(plan.action, "click");
        assert_eq!(plan.x, Some(500));
        assert_eq!(plan.y, Some(250));
        assert_eq!(plan.normalized, Some(true));
    }
}
