//! computer_vision.rs — Vision-Guided Autonomous Computer Use Loop
//!
//! Upgraded architecture incorporating MIT-licensed patterns from OpenComputer,
//! freefall, and opensky:
//! - `ControlMode`: `Guide` (overlay annotations only), `Background` (UIA/PostMessageW),
//!   `Execute` (full input + live overlay pointer).
//! - Single-frame rolling context (latest screenshot ONLY + bounded 14-item `ActionLedger`
//!   capped at 2600 chars + `clip_middle`).
//! - `0..1000` normalized coordinates + `view_region` / `zoom` (0.92 JPEG crop) with automatic
//!   full-frame reset after every mutating action.
//! - 3-tier UIA context (scrubbed control hints) injected into every step.
//! - Active window title/exe grounding + local `risk_floor` safety check.
//! - `ask_user` escape hatch & partial-progress summary on `max_steps`.
//! - Default provider chain: `gemini` / `openai` / `openrouter`.

use crate::ai::credentials::{CredentialStore, SettingsCredentialStore};
use crate::ai::provider::{ChatMessage, GenerateRequest};
use crate::computer_control::{ComputerControlState, GLOBAL_COMPUTER_CONTROL_MGR};
use crate::policy::risk_floor::classify_local_risk;
use crate::tools::cancellation::ScopedCancellationToken;
use crate::tools::domains::computer_platform::{is_abort_hotkey_pressed, ComputerPlatform};
use crate::tools::types::ToolExecutionError;
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use image::codecs::jpeg::JpegEncoder;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::VecDeque;
use std::io::Cursor;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

pub const ACTION_LEDGER_MAX_ITEMS: usize = 14;
pub const ACTION_LEDGER_MAX_CHARS: usize = 2600;

/// Desktop control mode governing how Joren interacts with the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlMode {
    /// Draw overlay boxes/arrows/labels/steps only; NEVER click or type.
    Guide,
    /// Prefer Windows UIA / PostMessageW background actions without moving the user cursor.
    Background,
    /// Full autonomous desktop input with live overlay pointer feedback.
    Execute,
}

static GLOBAL_CONTROL_MODE: AtomicU8 = AtomicU8::new(2); // Default: Execute

/// Returns the active global desktop control mode.
pub fn get_control_mode() -> ControlMode {
    match GLOBAL_CONTROL_MODE.load(Ordering::Acquire) {
        0 => ControlMode::Guide,
        1 => ControlMode::Background,
        _ => ControlMode::Execute,
    }
}

/// Sets the active global desktop control mode.
pub fn set_control_mode(mode: ControlMode) {
    let val = match mode {
        ControlMode::Guide => 0,
        ControlMode::Background => 1,
        ControlMode::Execute => 2,
    };
    GLOBAL_CONTROL_MODE.store(val, Ordering::Release);
}

/// Parses a mode string (`guide`, `background`, `execute`).
pub fn parse_control_mode(raw: &str) -> Option<ControlMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "guide" | "annotate" | "coach" => Some(ControlMode::Guide),
        "background" | "bg" | "uia" => Some(ControlMode::Background),
        "execute" | "full" | "auto" => Some(ControlMode::Execute),
        _ => None,
    }
}

/// Clips the middle of a long string while preserving its head and tail.
pub fn clip_middle(s: &str, max_chars: usize) -> String {
    let total = s.chars().count();
    if total <= max_chars || max_chars < 10 {
        return s.to_string();
    }
    let keep_head = (max_chars - 5) / 2;
    let keep_tail = max_chars - 5 - keep_head;
    let head: String = s.chars().take(keep_head).collect();
    let tail: String = s.chars().skip(total - keep_tail).collect();
    format!("{} ... {}", head, tail)
}

/// Bounded rolling action ledger (`<= 14` entries, `<= 2600` chars) for single-frame VLM loops.
#[derive(Debug, Clone, Default)]
pub struct ActionLedger {
    entries: VecDeque<String>,
    max_items: usize,
    max_chars: usize,
}

impl ActionLedger {
    pub fn new(max_items: usize, max_chars: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            max_items: max_items.max(1),
            max_chars: max_chars.max(64),
        }
    }

    pub fn push(&mut self, entry: impl Into<String>) {
        let clipped = clip_middle(&entry.into(), 280);
        self.entries.push_back(clipped);
        while self.entries.len() > self.max_items {
            self.entries.pop_front();
        }
        while self.total_len() > self.max_chars && self.entries.len() > 1 {
            self.entries.pop_front();
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn total_len(&self) -> usize {
        self.entries
            .iter()
            .map(|e| e.chars().count() + 1)
            .sum::<usize>()
    }

    pub fn render(&self) -> String {
        if self.entries.is_empty() {
            return "No previous actions yet.".to_string();
        }
        let joined = self.entries.iter().cloned().collect::<Vec<_>>().join("\n");
        if joined.chars().count() > self.max_chars {
            clip_middle(&joined, self.max_chars)
        } else {
            joined
        }
    }
}

/// Normalized rectangle in `[0..1000]` screenshot coordinates for `view_region` / `zoom`.
#[derive(Debug, Clone, Copy)]
struct ZoomRegion {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl ZoomRegion {
    fn full() -> Self {
        Self {
            x: 0,
            y: 0,
            w: 1000,
            h: 1000,
        }
    }

    fn is_full(&self) -> bool {
        self.x == 0 && self.y == 0 && self.w == 1000 && self.h == 1000
    }

    fn from_normalized(raw: [i32; 4]) -> Self {
        let x = raw[0].clamp(0, 950);
        let y = raw[1].clamp(0, 950);
        let w = raw[2].clamp(50, 1000 - x);
        let h = raw[3].clamp(50, 1000 - y);
        Self { x, y, w, h }
    }

    /// Maps a coordinate in `[0..1000]` relative to this zoom view into full-screen physical pixels.
    fn map_to_screen(&self, val_x: i32, val_y: i32, screen_w: i32, screen_h: i32) -> (i32, i32) {
        let fx = (self.x as f64 + (val_x.clamp(0, 1000) as f64 / 1000.0) * self.w as f64) / 1000.0;
        let fy = (self.y as f64 + (val_y.clamp(0, 1000) as f64 / 1000.0) * self.h as f64) / 1000.0;
        let px = (fx * screen_w.max(1) as f64)
            .round()
            .clamp(0.0, (screen_w.max(1) - 1) as f64) as i32;
        let py = (fy * screen_h.max(1) as f64)
            .round()
            .clamp(0.0, (screen_h.max(1) - 1) as f64) as i32;
        (px, py)
    }
}

/// Crops a base64 JPEG data URL to the specified normalized zoom region at JPEG quality 92.
fn crop_data_url_region(data_url: &str, region: ZoomRegion) -> Result<String, String> {
    if region.is_full() {
        return Ok(data_url.to_string());
    }
    let b64 = data_url
        .split_once(',')
        .map(|(_, rest)| rest)
        .unwrap_or(data_url);
    let bytes = BASE64_STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("Failed to decode screenshot base64: {}", e))?;
    let img = image::load_from_memory(&bytes)
        .map_err(|e| format!("Failed to load screenshot for zoom crop: {}", e))?;
    let iw = img.width().max(1);
    let ih = img.height().max(1);
    let cx = ((region.x as f64 / 1000.0) * iw as f64).round() as u32;
    let cy = ((region.y as f64 / 1000.0) * ih as f64).round() as u32;
    let cw = (((region.w as f64 / 1000.0) * iw as f64).round() as u32)
        .clamp(16, iw.saturating_sub(cx).max(1));
    let ch = (((region.h as f64 / 1000.0) * ih as f64).round() as u32)
        .clamp(16, ih.saturating_sub(cy).max(1));

    let cropped = img.crop_imm(cx.min(iw - 1), cy.min(ih - 1), cw, ch);
    let mut out = Cursor::new(Vec::new());
    let mut encoder = JpegEncoder::new_with_quality(&mut out, 92);
    encoder
        .encode_image(&cropped.to_rgb8())
        .map_err(|e| format!("JPEG 0.92 zoom encoding failed: {}", e))?;
    Ok(format!(
        "data:image/jpeg;base64,{}",
        BASE64_STANDARD.encode(out.into_inner())
    ))
}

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
    #[serde(default)]
    pub question: Option<String>,
    #[serde(default)]
    pub effect: Option<String>,
    #[serde(default)]
    pub ref_id: Option<String>,
    #[serde(default)]
    pub uia_action: Option<String>,
    #[serde(default)]
    pub region: Option<[i32; 4]>,
    #[serde(default)]
    pub overlay_commands: Option<Vec<String>>,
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
        || active_prov == "openrouter"
        || active_prov.starts_with("custom")
        || active_model.to_lowercase().contains("vision")
        || active_model.to_lowercase().contains("gemini")
        || active_model.to_lowercase().contains("4o")
        || active_model.to_lowercase().contains("claude")
        || active_model.to_lowercase().contains("sonnet");

    let (chosen_provider, chosen_model) = if is_vision_capable {
        (active_prov, active_model)
    } else if cred_store
        .get_credential("gemini")
        .ok()
        .flatten()
        .is_some()
    {
        ("gemini".to_string(), "gemini-2.5-flash".to_string())
    } else if cred_store
        .get_credential("openai")
        .ok()
        .flatten()
        .is_some()
    {
        ("openai".to_string(), "gpt-4o-mini".to_string())
    } else if cred_store
        .get_credential("openrouter")
        .ok()
        .flatten()
        .is_some()
    {
        ("openrouter".to_string(), "google/gemini-2.5-flash".to_string())
    } else {
        ("gemini".to_string(), "gemini-2.5-flash".to_string())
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

/// Runs a bounded screenshot -> VLM reasoning -> desktop execution/guide/UIA loop.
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

    let mode = get_control_mode();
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

    // Ensure low-level takeover & double-Esc safety hooks are active
    let _ = crate::uia::hooks::ensure_hooks_installed();

    let task_id = format!("vision_{}", uuid::Uuid::new_v4());
    GLOBAL_COMPUTER_CONTROL_MGR
        .request_ai_control(Some(task_id.clone()), Some(format!("Vision task: {}", goal)))
        .map_err(ToolExecutionError::DomainError)?;
    emit_control_update(app.as_ref());
    let _release_guard = ControlReleaseGuard { app: app.clone() };

    let bounded_steps = max_steps.clamp(1, 25);
    let mut ledger = ActionLedger::new(ACTION_LEDGER_MAX_ITEMS, ACTION_LEDGER_MAX_CHARS);
    let mut history_trace: Vec<serde_json::Value> = Vec::new();
    let mut final_summary = String::new();
    let mut completed = false;
    let mut zoom = ZoomRegion::full();

    for step in 1..=bounded_steps {
        if cancel_token.is_cancelled() {
            return Err(ToolExecutionError::Cancelled(
                "Vision task cancelled by operator.".to_string(),
            ));
        }
        if crate::uia::hooks::is_hooks_lost() {
            let _ = GLOBAL_COMPUTER_CONTROL_MGR.pause_ai_control(Some(
                "Fail-closed: input safety hooks lost during vision loop.".to_string(),
            ));
            emit_control_update(app.as_ref());
            return Err(ToolExecutionError::DomainError(
                "Vision task paused (fail-closed): input safety hooks lost.".to_string(),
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
        let full_screenshot_url = platform
            .screenshot("screen")
            .map_err(|e| ToolExecutionError::DomainError(format!("Screenshot failed: {}", e)))?;

        // Single-frame rolling context: ONLY latest screenshot (optionally zoomed at JPEG 0.92)
        let frame_url = if zoom.is_full() {
            full_screenshot_url
        } else {
            crop_data_url_region(&full_screenshot_url, zoom).unwrap_or(full_screenshot_url)
        };

        let active_exe = metrics
            .active_window
            .as_ref()
            .map(|w| w.process_name.as_str())
            .unwrap_or("");
        let active_title = metrics
            .active_window
            .as_ref()
            .map(|w| format!("{} ({})", w.title, w.process_name))
            .unwrap_or_else(|| "None".to_string());
        let active_hwnd = metrics.active_window.as_ref().map(|w| w.handle as isize);

        // 3-tier UIA context (scrubbed control hints)
        let uia_controls = crate::uia::uia_list_controls(active_hwnd, 48).unwrap_or_default();
        let uia_hint_block = if uia_controls.is_empty() {
            "UIA controls: unavailable for active window.".to_string()
        } else {
            format!(
                "UIA controls (scrubbed, prefer ref_id in background mode):\n{}",
                crate::uia::format_controls_for_prompt(&uia_controls, 32)
            )
        };

        let mode_label = match mode {
            ControlMode::Guide => "GUIDE (overlay annotations only — NEVER click or type!)",
            ControlMode::Background => "BACKGROUND (prefer uia_act by ref_id without moving user cursor!)",
            ControlMode::Execute => "EXECUTE (full desktop input + live overlay pointer)",
        };
        let zoom_note = if zoom.is_full() {
            "View: full screen (0..1000).".to_string()
        } else {
            format!(
                "View: ZOOMED region x={} y={} w={} h={} (resets to full frame after any mutating action).",
                zoom.x, zoom.y, zoom.w, zoom.h
            )
        };

        let system_prompt = format!(
            "You are Joren's Windows Desktop Vision Agent.\n\
             Mode: {mode_label}\n\
             Goal: {goal}\n\
             Screen resolution: {w}x{h} (cursor at {cx},{cy}). {zoom_note}\n\
             Active window: {active_title}\n\
             {uia_hint_block}\n\
             Reply ONLY with a single raw JSON object:\n\
             {{\n\
               \"thought\": \"brief observation and reason\",\n\
               \"action\": \"click\" | \"double_click\" | \"right_click\" | \"move\" | \"scroll\" | \"drag\" | \"type\" | \"press_key\" | \"hotkey\" | \"focus_window\" | \"uia_act\" | \"view_region\" | \"annotate\" | \"wait\" | \"ask_user\" | \"done\" | \"fail\",\n\
               \"normalized\": true,\n\
               \"x\": 0..1000, \"y\": 0..1000,\n\
               \"end_x\": 0..1000, \"end_y\": 0..1000,\n\
               \"region\": [x, y, w, h],\n\
               \"ref_id\": \"c1-2\",\n\
               \"uia_action\": \"invoke|toggle|select|expand|set_value|focus\",\n\
               \"overlay_commands\": [\"arrow 100 100 400 200 @a\", \"step 1 400 200 \\\"Click here\\\"\"],\n\
               \"text\": \"string for type/set_value\",\n\
               \"key\": \"enter|tab|escape|backspace|space|...\",\n\
               \"keys\": [\"ctrl\", \"l\"],\n\
               \"direction\": \"up|down|left|right\", \"amount\": 3,\n\
               \"title\": \"window title for focus_window\",\n\
               \"question\": \"clarifying question for ask_user\",\n\
               \"effect\": \"optional risk tag: pay|delete|run|send|record|move|agree\",\n\
               \"ms\": 600,\n\
               \"summary\": \"final summary when action is done\",\n\
               \"reason\": \"failure explanation when action is fail\"\n\
             }}\n\
             Rules:\n\
             - Coordinates are normalized 0..1000 relative to the CURRENT image.\n\
             - In GUIDE mode, emit \"annotate\" with overlay_commands instead of clicking.\n\
             - Use \"ask_user\" if stuck, ambiguous, or before irreversible pay/delete/run actions.\n\
             - Never trigger Ctrl+Alt+Del, Win+R, Win+L, or UAC prompts.",
            mode_label = mode_label,
            goal = goal,
            w = metrics.primary_width,
            h = metrics.primary_height,
            cx = metrics.cursor_x,
            cy = metrics.cursor_y,
            zoom_note = zoom_note,
            active_title = active_title,
            uia_hint_block = uia_hint_block,
        );

        let user_prompt = format!(
            "Step {}/{}.\nAction ledger (recent):\n{}\nInspect the current screenshot and emit ONLY the next JSON action.",
            step,
            bounded_steps,
            ledger.render()
        );

        let req = GenerateRequest {
            model: model_id.clone(),
            messages: vec![
                ChatMessage::system(system_prompt),
                ChatMessage::user_with_images(user_prompt, vec![frame_url]),
            ],
            temperature: 0.15,
            max_tokens: Some(480),
            stream: false,
            tools: None,
            tool_choice: None,
        };

        let resp = text_cap
            .generate(&req, &creds)
            .await
            .map_err(|e| ToolExecutionError::DomainError(format!("Vision VLM call failed: {}", e)))?;

        let plan = parse_vision_action_plan(&resp.text).map_err(ToolExecutionError::DomainError)?;

        if let Some(ref handle) = app {
            let _ = handle.emit(
                "joren-computer-vision-step",
                json!({
                    "taskId": task_id,
                    "step": step,
                    "maxSteps": bounded_steps,
                    "mode": mode,
                    "thought": plan.thought,
                    "action": plan.action,
                    "goal": goal
                }),
            );
        }

        let norm = plan.normalized.unwrap_or(true);
        let (mapped_x, mapped_y) = match (plan.x, plan.y) {
            (Some(vx), Some(vy)) if norm => {
                let (px, py) =
                    zoom.map_to_screen(vx, vy, metrics.primary_width, metrics.primary_height);
                (Some(px), Some(py))
            }
            (px, py) => (
                px.map(|v| scale_coord(v, metrics.primary_width, norm)),
                py.map(|v| scale_coord(v, metrics.primary_height, norm)),
            ),
        };

        let action_name = plan.action.trim().to_lowercase();
        let mut mutated = false;

        // Safety check via deterministic local multilingual risk floor before mutating actions
        let is_mutating_input = matches!(
            action_name.as_str(),
            "click" | "double_click" | "right_click" | "drag" | "hotkey" | "uia_act"
        );
        if is_mutating_input && mode != ControlMode::Guide {
            let matched_label = plan
                .ref_id
                .as_deref()
                .and_then(|rid| uia_controls.iter().find(|c| c.ref_id == rid))
                .map(|c| c.name.as_str())
                .or_else(|| {
                    if let (Some(cx), Some(cy)) = (mapped_x, mapped_y) {
                        uia_controls
                            .iter()
                            .find(|c| cx >= c.x && cx <= c.x + c.width && cy >= c.y && cy <= c.y + c.height)
                            .map(|c| c.name.as_str())
                    } else {
                        None
                    }
                });
            let chord = plan.keys.as_ref().map(|ks| ks.join("+"));
            let risk = classify_local_risk(
                &action_name,
                matched_label,
                if active_exe.is_empty() {
                    None
                } else {
                    Some(active_exe)
                },
                chord.as_deref(),
                plan.effect.as_deref(),
            );
            if matches!(
                risk.kind.as_deref(),
                Some("pay") | Some("delete") | Some("run")
            ) && risk.requires_hand_approval
            {
                let question = format!(
                    "Safety pause ({}) before '{}' on '{}': {}. Please confirm manually to proceed.",
                    risk.kind.as_deref().unwrap_or("risk"),
                    action_name,
                    matched_label.unwrap_or("(unlabeled element)"),
                    risk.reason
                );
                return Ok(json!({
                    "success": false,
                    "needs_user_input": true,
                    "risk": risk,
                    "question": question,
                    "goal": goal,
                    "mode": mode,
                    "provider_used": provider_id,
                    "model_used": model_id,
                    "steps_executed": history_trace.len(),
                    "summary": question,
                    "ledger": ledger.render(),
                    "trace": history_trace
                }));
            }
        }

        // Enforce Guide Mode strictly: never synthesize clicks/keys/typing/cursor movement/scrolling/focus stealing
        if mode == ControlMode::Guide
            && matches!(
                action_name.as_str(),
                "click"
                    | "double_click"
                    | "right_click"
                    | "drag"
                    | "move"
                    | "scroll"
                    | "focus_window"
                    | "type"
                    | "press_key"
                    | "hotkey"
                    | "uia_act"
            )
        {
            if let Some(cmds) = plan.overlay_commands.clone() {
                let _ = crate::overlay::draw(cmds);
            } else if let (Some(cx), Some(cy)) = (mapped_x, mapped_y) {
                let label = plan.thought.chars().take(48).collect::<String>();
                let _ = crate::overlay::draw(vec![format!(
                    "circle {} {} 22 @guide",
                    cx, cy
                ), format!(
                    "step {} {} {} \"{}\"",
                    step, cx, cy, label.replace('"', "'")
                )]);
            }
            ledger.push(format!("#{step} guide-annotated (blocked {action_name})"));
            history_trace.push(json!({
                "step": step,
                "action": "guide_annotate",
                "blocked_input": action_name,
                "x": mapped_x,
                "y": mapped_y,
                "thought": plan.thought
            }));
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
            continue;
        }

        match action_name.as_str() {
            "done" => {
                final_summary = plan
                    .summary
                    .unwrap_or_else(|| format!("Completed visual goal in {} steps.", step));
                completed = true;
                ledger.push(format!("#{step} done: {}", clip_middle(&final_summary, 100)));
                history_trace.push(json!({ "step": step, "action": "done", "thought": plan.thought }));
                break;
            }
            "ask_user" => {
                let q = plan
                    .question
                    .unwrap_or_else(|| plan.thought.clone());
                return Ok(json!({
                    "success": false,
                    "needs_user_input": true,
                    "question": q,
                    "goal": goal,
                    "mode": mode,
                    "provider_used": provider_id,
                    "model_used": model_id,
                    "steps_executed": history_trace.len(),
                    "summary": format!("Paused to ask user after {} steps: {}", step - 1, q),
                    "ledger": ledger.render(),
                    "trace": history_trace
                }));
            }
            "fail" => {
                let reason = plan
                    .reason
                    .unwrap_or_else(|| "Vision agent reported task cannot proceed.".to_string());
                return Err(ToolExecutionError::DomainError(reason));
            }
            "annotate" | "guide" => {
                if let Some(cmds) = plan.overlay_commands.clone() {
                    let count = crate::overlay::draw(cmds).unwrap_or(0);
                    ledger.push(format!("#{step} annotate ({count} shapes)"));
                } else if let (Some(cx), Some(cy)) = (mapped_x, mapped_y) {
                    let lbl = plan.text.as_deref().unwrap_or(&plan.thought);
                    let clean = lbl.chars().take(48).collect::<String>().replace('"', "'");
                    let _ = crate::overlay::draw(vec![format!(
                        "step {} {} {} \"{}\"",
                        step, cx, cy, clean
                    )]);
                    ledger.push(format!("#{step} annotate step at ({cx},{cy})"));
                }
            }
            "view_region" | "zoom" => {
                if let Some(reg) = plan.region {
                    zoom = ZoomRegion::from_normalized(reg);
                    ledger.push(format!(
                        "#{step} zoom [{},{},{},{}]",
                        zoom.x, zoom.y, zoom.w, zoom.h
                    ));
                } else {
                    zoom = ZoomRegion::full();
                    ledger.push(format!("#{step} zoom reset full"));
                }
            }
            "uia_act" => {
                let target_ref = plan.ref_id.clone().or_else(|| {
                    plan.text
                        .as_deref()
                        .and_then(|q| crate::uia::resolve_control_fuzzy(&uia_controls, q))
                        .map(|c| c.ref_id.clone())
                });
                if let Some(rid) = target_ref {
                    let uact = plan.uia_action.as_deref().unwrap_or("invoke");
                    let msg = crate::uia::uia_act_control(&rid, uact, plan.text.as_deref())
                        .map_err(ToolExecutionError::DomainError)?;
                    ledger.push(format!("#{step} uia_act {uact} {rid}: {msg}"));
                    mutated = true;
                } else {
                    ledger.push(format!("#{step} uia_act skipped (no ref_id matched)"));
                }
            }
            "click" => {
                if mode == ControlMode::Background {
                    let matched_ctrl = if let (Some(cx), Some(cy)) = (mapped_x, mapped_y) {
                        uia_controls.iter().find(|c| {
                            cx >= c.x && cx <= c.x + c.width && cy >= c.y && cy <= c.y + c.height
                        })
                    } else {
                        None
                    };
                    if let Some(ctrl) = matched_ctrl {
                        match crate::uia::uia_act_control(&ctrl.ref_id, "invoke", None) {
                            Ok(msg) => {
                                ledger.push(format!("#{step} bg-invoke {}: {msg}", ctrl.ref_id));
                                mutated = true;
                            }
                            Err(e) => {
                                ledger.push(format!(
                                    "#{step} bg-invoke failed on {}: {e} — use uia_act or ask_user to switch to Execute mode",
                                    ctrl.ref_id
                                ));
                            }
                        }
                    } else {
                        ledger.push(format!(
                            "#{step} refused physical click in Background mode — use uia_act with a valid ref_id or ask_user to switch to Execute mode"
                        ));
                    }
                } else {
                    if let (Some(cx), Some(cy)) = (mapped_x, mapped_y) {
                        let _ = crate::overlay::move_pointer(cx, cy, true);
                    }
                    platform
                        .click("left", mapped_x, mapped_y)
                        .map_err(ToolExecutionError::DomainError)?;
                    mutated = true;
                }
            }
            "double_click" => {
                if mode == ControlMode::Background {
                    ledger.push(format!(
                        "#{step} refused physical double_click in Background mode — use uia_act or ask_user to switch to Execute mode"
                    ));
                } else {
                    if let (Some(cx), Some(cy)) = (mapped_x, mapped_y) {
                        let _ = crate::overlay::move_pointer(cx, cy, true);
                    }
                    platform
                        .double_click(mapped_x, mapped_y)
                        .map_err(ToolExecutionError::DomainError)?;
                    mutated = true;
                }
            }
            "right_click" => {
                if mode == ControlMode::Background {
                    ledger.push(format!(
                        "#{step} refused physical right_click in Background mode — use uia_act or ask_user to switch to Execute mode"
                    ));
                } else {
                    if let (Some(cx), Some(cy)) = (mapped_x, mapped_y) {
                        let _ = crate::overlay::move_pointer(cx, cy, true);
                    }
                    platform
                        .right_click(mapped_x, mapped_y)
                        .map_err(ToolExecutionError::DomainError)?;
                    mutated = true;
                }
            }
            "move" => {
                if let (Some(cx), Some(cy)) = (mapped_x, mapped_y) {
                    let _ = crate::overlay::move_pointer(cx, cy, false);
                    platform
                        .move_cursor(cx, cy)
                        .map_err(ToolExecutionError::DomainError)?;
                }
            }
            "scroll" => {
                if mode == ControlMode::Background {
                    ledger.push(format!(
                        "#{step} refused physical scroll in Background mode — use uia_act or ask_user to switch to Execute mode"
                    ));
                } else {
                    let dir = plan.direction.as_deref().unwrap_or("down");
                    let amt = plan.amount.unwrap_or(3);
                    platform
                        .scroll(dir, amt, mapped_x, mapped_y)
                        .map_err(ToolExecutionError::DomainError)?;
                    mutated = true;
                }
            }
            "drag" => {
                if mode == ControlMode::Background {
                    ledger.push(format!(
                        "#{step} refused physical drag in Background mode — use uia_act or ask_user to switch to Execute mode"
                    ));
                } else {
                    let (ex, ey) = match (plan.end_x, plan.end_y) {
                        (Some(vx), Some(vy)) if norm => {
                            let (px, py) =
                                zoom.map_to_screen(vx, vy, metrics.primary_width, metrics.primary_height);
                            (Some(px), Some(py))
                        }
                        (px, py) => (
                            px.map(|v| scale_coord(v, metrics.primary_width, norm)),
                            py.map(|v| scale_coord(v, metrics.primary_height, norm)),
                        ),
                    };
                    if let (Some(sx), Some(sy), Some(ex), Some(ey)) = (mapped_x, mapped_y, ex, ey) {
                        platform
                            .drag(sx, sy, ex, ey)
                            .map_err(ToolExecutionError::DomainError)?;
                        mutated = true;
                    }
                }
            }
            "type" => {
                if mode == ControlMode::Background {
                    ledger.push(format!(
                        "#{step} refused physical type in Background mode — use uia_act (action=\"set_value\") or ask_user to switch to Execute mode"
                    ));
                } else if let Some(ref t) = plan.text {
                    platform
                        .type_text(t)
                        .map_err(ToolExecutionError::DomainError)?;
                    mutated = true;
                }
            }
            "press_key" => {
                if mode == ControlMode::Background {
                    ledger.push(format!(
                        "#{step} refused physical press_key in Background mode — use uia_act or ask_user to switch to Execute mode"
                    ));
                } else if let Some(ref k) = plan.key {
                    platform
                        .press_key(k)
                        .map_err(ToolExecutionError::DomainError)?;
                    mutated = true;
                }
            }
            "hotkey" => {
                if mode == ControlMode::Background {
                    ledger.push(format!(
                        "#{step} refused physical hotkey in Background mode — use uia_act or ask_user to switch to Execute mode"
                    ));
                } else if let Some(ref keys) = plan.keys {
                    if let Some(blocked) = is_blocked_vision_hotkey(keys) {
                        return Err(ToolExecutionError::DomainError(format!(
                            "Blocked unsafe hotkey '{}' in autonomous vision loop.",
                            blocked
                        )));
                    }
                    platform
                        .hotkey(keys)
                        .map_err(ToolExecutionError::DomainError)?;
                    mutated = true;
                }
            }
            "focus_window" => {
                if let Some(ref title) = plan.title {
                    let _ = platform.focus_window(title, None);
                    mutated = true;
                }
            }
            "wait" => {
                let ms = plan.ms.unwrap_or(600).min(3000);
                tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
            }
            other => {
                ledger.push(format!("#{step} skipped unrecognized '{other}'"));
            }
        }

        // Automatically reset zoom to full frame after every mutating action
        if mutated && !zoom.is_full() {
            zoom = ZoomRegion::full();
        }

        if action_name != "annotate" && action_name != "guide" && action_name != "view_region" && action_name != "zoom" && action_name != "uia_act" {
            ledger.push(format!(
                "#{step} {action_name} ({:?},{:?}): {}",
                mapped_x,
                mapped_y,
                clip_middle(&plan.thought, 90)
            ));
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

    let summary = if completed {
        final_summary
    } else {
        format!(
            "Partial progress after max {} steps (goal not confirmed done). Recent actions:\n{}",
            bounded_steps,
            ledger.render()
        )
    };

    Ok(json!({
        "success": completed,
        "partial": !completed,
        "goal": goal,
        "mode": mode,
        "provider_used": provider_id,
        "model_used": model_id,
        "steps_executed": history_trace.len(),
        "summary": summary,
        "ledger": ledger.render(),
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

    #[test]
    fn test_action_ledger_bounds_items_and_chars() {
        let mut ledger = ActionLedger::new(14, 2600);
        for i in 1..=20 {
            ledger.push(format!("step {i}: clicked button at ({i}, {i})"));
        }
        assert_eq!(ledger.len(), 14);
        assert!(ledger.render().chars().count() <= 2600);
        assert!(!ledger.render().contains("step 1:"));
        assert!(ledger.render().contains("step 20:"));
    }

    #[test]
    fn test_clip_middle_preserves_head_and_tail() {
        let long = format!("HEAD-{}-TAIL", "x".repeat(200));
        let clipped = clip_middle(&long, 40);
        assert!(clipped.starts_with("HEAD-"));
        assert!(clipped.ends_with("-TAIL"));
        assert!(clipped.contains(" ... "));
        assert!(clipped.chars().count() <= 40);
    }

    #[test]
    fn test_zoom_region_maps_to_screen() {
        let z = ZoomRegion::from_normalized([500, 500, 500, 500]);
        let (px, py) = z.map_to_screen(500, 500, 2000, 1000);
        // Center of bottom-right quadrant = (1500, 750)
        assert_eq!(px, 1500);
        assert_eq!(py, 750);
    }

    #[test]
    fn test_control_mode_roundtrip() {
        let prev = get_control_mode();
        set_control_mode(ControlMode::Guide);
        assert_eq!(get_control_mode(), ControlMode::Guide);
        set_control_mode(ControlMode::Background);
        assert_eq!(get_control_mode(), ControlMode::Background);
        set_control_mode(ControlMode::Execute);
        assert_eq!(get_control_mode(), ControlMode::Execute);
        set_control_mode(prev);
    }
}
