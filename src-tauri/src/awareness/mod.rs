//! awareness/mod.rs — Proactive Context & Ambient Awareness Engine
//!
//! Periodically observes foreground application title/process and idle time
//! using zero-screenshot Win32 metadata, emitting gentle non-intrusive hints
//! while strictly respecting quiet states (fullscreen video/games, meetings).

use crate::tools::domains::computer_platform::{ComputerPlatform, PlatformWindowInfo};
#[cfg(target_os = "windows")]
use crate::tools::domains::computer_platform::WindowsPlatformAdapter;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProactiveHint {
    pub id: String,
    pub category: String,
    pub title: String,
    pub message: String,
    pub suggested_prompt: String,
    pub app_name: String,
    pub timestamp_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AwarenessStatus {
    pub enabled: bool,
    pub active_app: Option<String>,
    pub active_title: Option<String>,
    pub idle_seconds: u64,
    pub quiet_reason: Option<String>,
    pub last_hint: Option<ProactiveHint>,
}

pub struct AwarenessService {
    enabled: AtomicBool,
    last_hint: Mutex<Option<ProactiveHint>>,
    last_status: Mutex<AwarenessStatus>,
}

impl Default for AwarenessService {
    fn default() -> Self {
        Self {
            enabled: AtomicBool::new(true),
            last_hint: Mutex::new(None),
            last_status: Mutex::new(AwarenessStatus {
                enabled: true,
                active_app: None,
                active_title: None,
                idle_seconds: 0,
                quiet_reason: None,
                last_hint: None,
            }),
        }
    }
}

lazy_static::lazy_static! {
    pub static ref GLOBAL_AWARENESS_SVC: Arc<AwarenessService> = Arc::new(AwarenessService::default());
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct LASTINPUTINFO {
    cb_size: u32,
    dw_time: u32,
}

#[cfg(target_os = "windows")]
#[link(name = "user32")]
extern "system" {
    fn GetLastInputInfo(plii: *mut LASTINPUTINFO) -> i32;
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount() -> u32;
}

fn get_idle_seconds() -> u64 {
    #[cfg(target_os = "windows")]
    unsafe {
        let mut lii = LASTINPUTINFO {
            cb_size: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dw_time: 0,
        };
        if GetLastInputInfo(&mut lii) != 0 {
            let now = GetTickCount();
            let elapsed_ms = now.wrapping_sub(lii.dw_time);
            return (elapsed_ms / 1000) as u64;
        }
    }
    0
}

fn detect_quiet_reason(win: &PlatformWindowInfo, screen_w: i32, screen_h: i32) -> Option<String> {
    let proc_lower = win.process_name.to_lowercase();
    let title_lower = win.title.to_lowercase();

    if proc_lower.contains("zoom")
        || proc_lower.contains("teams")
        || title_lower.contains("meet.google")
        || title_lower.contains("huddle")
    {
        return Some("Active call or meeting detected".to_string());
    }

    if !proc_lower.contains("joren")
        && win.bounds.width >= screen_w
        && win.bounds.height >= screen_h
        && screen_w > 0
    {
        return Some("Fullscreen app/video detected".to_string());
    }

    None
}

/// Evaluates foreground window metadata into an optional contextual ProactiveHint.
pub fn evaluate_window_for_hint(win: &PlatformWindowInfo, was_long_idle: bool) -> Option<ProactiveHint> {
    let title_lower = win.title.to_lowercase();
    let proc_lower = win.process_name.to_lowercase();
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;

    if proc_lower.contains("joren") {
        return None;
    }

    if title_lower.contains("error")
        || title_lower.contains("exception")
        || title_lower.contains("traceback")
        || title_lower.contains("crash")
        || title_lower.contains("build failed")
    {
        return Some(ProactiveHint {
            id: format!("hint_{}", now_ms),
            category: "troubleshoot".to_string(),
            title: "Issue detected in active workspace".to_string(),
            message: format!("Noticed '{}' in {}. Want Joren to inspect or debug?", win.title, win.process_name),
            suggested_prompt: format!("Take a screenshot of {} and help me fix the issue shown.", win.process_name),
            app_name: win.process_name.clone(),
            timestamp_ms: now_ms,
        });
    }

    if title_lower.contains("stackoverflow")
        || title_lower.contains("github")
        || title_lower.contains("documentation")
        || title_lower.contains("arxiv")
    {
        return Some(ProactiveHint {
            id: format!("hint_{}", now_ms),
            category: "research".to_string(),
            title: "Research helper ready".to_string(),
            message: format!("Researching in {}? Ask Joren to build an interactive Visual Hub brief.", win.title),
            suggested_prompt: "Research this topic and open a clean visual briefing with key takeaways.".to_string(),
            app_name: win.process_name.clone(),
            timestamp_ms: now_ms,
        });
    }

    if was_long_idle {
        return Some(ProactiveHint {
            id: format!("hint_{}", now_ms),
            category: "welcome_back".to_string(),
            title: "Welcome back".to_string(),
            message: "Back at your desk — ready to continue your workflow or run Agent Town.".to_string(),
            suggested_prompt: "Summarize my active tasks and memories so we can continue.".to_string(),
            app_name: win.process_name.clone(),
            timestamp_ms: now_ms,
        });
    }

    None
}

impl AwarenessService {
    pub fn get_status(&self) -> AwarenessStatus {
        let mut st = self
            .last_status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        st.enabled = self.enabled.load(Ordering::SeqCst);
        st.last_hint = self
            .last_hint
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        st
    }

    pub fn set_enabled(&self, enabled: bool) -> AwarenessStatus {
        self.enabled.store(enabled, Ordering::SeqCst);
        self.get_status()
    }
}

pub fn start_proactive_watcher(app: AppHandle, rt_handle: tokio::runtime::Handle) {
    if let Some(db_state) = app.try_state::<crate::db::DbState>() {
        if let Ok(conn) = db_state.conn.lock() {
            if let Ok(settings) = crate::db::get_all_settings(&conn) {
                let enabled = settings
                    .get("proactiveAwarenessEnabled")
                    .map(|v| v != "false")
                    .unwrap_or(true);
                GLOBAL_AWARENESS_SVC.set_enabled(enabled);
            }
        }
    }

    rt_handle.spawn(async move {
        let mut last_hint_at: Option<Instant> = Instant::now().checked_sub(Duration::from_secs(600));
        let mut last_category_key = String::new();
        let mut max_idle_seen = 0u64;

        loop {
            tokio::time::sleep(Duration::from_secs(8)).await;

            if !GLOBAL_AWARENESS_SVC.enabled.load(Ordering::SeqCst) {
                continue;
            }

            let idle_secs = get_idle_seconds();
            let returned_from_idle = max_idle_seen >= 240 && idle_secs < 10;
            if idle_secs > max_idle_seen {
                max_idle_seen = idle_secs;
            } else if idle_secs < 10 {
                max_idle_seen = 0;
            }

            #[cfg(target_os = "windows")]
            let (metrics_opt, win_opt) = {
                let adapter = WindowsPlatformAdapter::new();
                (
                    adapter.observe_screen().ok(),
                    adapter.get_active_window().ok().flatten(),
                )
            };
            #[cfg(not(target_os = "windows"))]
            let (metrics_opt, win_opt): (
                Option<crate::tools::domains::computer_platform::PlatformScreenMetrics>,
                Option<PlatformWindowInfo>,
            ) = (None, None);

            let quiet_reason = if let (Some(ref m), Some(ref w)) = (&metrics_opt, &win_opt) {
                detect_quiet_reason(w, m.primary_width, m.primary_height)
            } else {
                None
            };

            {
                let mut st = GLOBAL_AWARENESS_SVC
                    .last_status
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                st.idle_seconds = idle_secs;
                st.active_app = win_opt.as_ref().map(|w| w.process_name.clone());
                st.active_title = win_opt.as_ref().map(|w| w.title.clone());
                st.quiet_reason = quiet_reason.clone();
            }

            if quiet_reason.is_some() {
                continue;
            }

            if let Some(ref win) = win_opt {
                if let Some(hint) = evaluate_window_for_hint(win, returned_from_idle) {
                    let dedup_key = format!("{}:{}", hint.category, hint.app_name);
                    let cooldown_ok = match last_hint_at {
                        None => true,
                        Some(prev) => {
                            prev.elapsed() >= Duration::from_secs(300)
                                || (dedup_key != last_category_key
                                    && prev.elapsed() >= Duration::from_secs(60))
                        }
                    };
                    if cooldown_ok {
                        last_hint_at = Some(Instant::now());
                        last_category_key = dedup_key;
                        *GLOBAL_AWARENESS_SVC
                            .last_hint
                            .lock()
                            .unwrap_or_else(|e| e.into_inner()) = Some(hint.clone());
                        let _ = app.emit("joren-proactive-hint", hint);
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::domains::computer_platform::WindowBounds;

    #[test]
    fn test_evaluate_window_for_hint_troubleshoot() {
        let win = PlatformWindowInfo {
            handle: 1,
            title: "cargo build failed - error output".to_string(),
            process_name: "WindowsTerminal.exe".to_string(),
            pid: 100,
            bounds: WindowBounds {
                x: 0,
                y: 0,
                width: 900,
                height: 600,
            },
            is_minimized: false,
        };
        let hint = evaluate_window_for_hint(&win, false).expect("Expected troubleshoot hint");
        assert_eq!(hint.category, "troubleshoot");
    }
}
