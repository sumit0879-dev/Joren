//! uia/hooks.rs — Low-Level Keyboard/Mouse Takeover & Double-Esc Fail-Closed Hooks
//!
//! - Stamps every synthetic Joren `SendInput` event with `EVENT_TAG` in `dwExtraInfo`.
//! - Dedicated hook thread running `WH_KEYBOARD_LL` and `WH_MOUSE_LL` with message pump.
//! - Always chains `CallNextHookEx`.
//! - Double-Esc (2 `VK_ESCAPE` presses within 500ms) immediately pauses AI control
//!   and clears the overlay.
//! - Physical user mouse click or key press while AI is in `Execute` mode pauses AI control.
//! - `hooks_lost` fail-closed: if the hook thread terminates unexpectedly while AI control
//!   is active, AI control is immediately paused.

use crate::computer_control::{ComputerControlState, GLOBAL_COMPUTER_CONTROL_MGR};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Unique tag stamped into `dwExtraInfo` of Joren's synthetic `SendInput` calls (`"JOREN\x01"`).
pub const EVENT_TAG: usize = 0x4A4F_5245_4E01;

/// Double-Escape detection window in milliseconds.
pub const DOUBLE_ESC_WINDOW_MS: u64 = 500;

static HOOKS_ACTIVE: AtomicBool = AtomicBool::new(false);
static HOOKS_LOST: AtomicBool = AtomicBool::new(false);
static LAST_ESC_MS: AtomicU64 = AtomicU64::new(0);
static LAST_TAKEOVER_REASON_FLAG: AtomicBool = AtomicBool::new(false);

/// Diagnostic status of the low-level input safety hooks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookStatus {
    pub active: bool,
    pub hooks_lost: bool,
    pub last_esc_ms: u64,
    pub event_tag: usize,
}

#[allow(dead_code)]
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Pure helper: returns `true` when two Escape presses occur within `DOUBLE_ESC_WINDOW_MS`.
pub fn should_double_esc_trigger(prev_ms: u64, curr_ms: u64) -> bool {
    prev_ms > 0 && curr_ms >= prev_ms && (curr_ms - prev_ms) <= DOUBLE_ESC_WINDOW_MS
}

#[allow(dead_code)]
fn trigger_pause_and_clear(reason: &str, clear_overlay: bool) {
    let _ = GLOBAL_COMPUTER_CONTROL_MGR.pause_ai_control(Some(reason.to_string()));
    LAST_TAKEOVER_REASON_FLAG.store(true, Ordering::Release);
    if clear_overlay {
        let _ = crate::overlay::clear();
    }
}

/// Returns current safety-hook status.
pub fn hooks_status() -> HookStatus {
    HookStatus {
        active: HOOKS_ACTIVE.load(Ordering::Acquire),
        hooks_lost: HOOKS_LOST.load(Ordering::Acquire),
        last_esc_ms: LAST_ESC_MS.load(Ordering::Acquire),
        event_tag: EVENT_TAG,
    }
}

/// Returns true if the hook thread died unexpectedly while running.
pub fn is_hooks_lost() -> bool {
    HOOKS_LOST.load(Ordering::Acquire)
}

#[cfg(target_os = "windows")]
mod win32_hooks {
    use super::*;
    use std::sync::mpsc;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW,
        TranslateMessage, UnhookWindowsHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, MSG,
        MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN,
        WM_QUIT, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
    };

    const VK_ESCAPE_CODE: u32 = 0x1B;

    static HOOK_THREAD_ID: AtomicU64 = AtomicU64::new(0);

    struct HookLostGuard;

    impl Drop for HookLostGuard {
        fn drop(&mut self) {
            HOOKS_ACTIVE.store(false, Ordering::Release);
            // Only mark lost if shutdown wasn't clean (thread exited unexpectedly)
            if HOOK_THREAD_ID.load(Ordering::Acquire) != 0 {
                HOOKS_LOST.store(true, Ordering::Release);
                if GLOBAL_COMPUTER_CONTROL_MGR.get_control_state()
                    == ComputerControlState::AiControlled
                {
                    trigger_pause_and_clear(
                        "Fail-closed: input safety hook thread terminated unexpectedly.",
                        true,
                    );
                }
            }
        }
    }

    fn is_ai_execute_active() -> bool {
        if GLOBAL_COMPUTER_CONTROL_MGR.get_control_state() != ComputerControlState::AiControlled {
            return false;
        }
        crate::tools::domains::computer_vision::get_control_mode()
            == crate::tools::domains::computer_vision::ControlMode::Execute
    }

    unsafe extern "system" fn keyboard_hook_proc(
        n_code: i32,
        w_param: WPARAM,
        l_param: LPARAM,
    ) -> LRESULT {
        if n_code == HC_ACTION as i32 && l_param != 0 {
            let msg = w_param as u32;
            if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
                let kbd = &*(l_param as *const KBDLLHOOKSTRUCT);
                // Ignore Joren's own injected events
                if kbd.dwExtraInfo != EVENT_TAG {
                    if kbd.vkCode == VK_ESCAPE_CODE {
                        let curr = now_ms();
                        let prev = LAST_ESC_MS.swap(curr, Ordering::AcqRel);
                        if should_double_esc_trigger(prev, curr) {
                            LAST_ESC_MS.store(0, Ordering::Release);
                            trigger_pause_and_clear(
                                "Operator pressed double-Esc emergency stop.",
                                true,
                            );
                        }
                    } else if is_ai_execute_active() {
                        trigger_pause_and_clear(
                            "Physical keyboard input detected during AI Execute mode.",
                            false,
                        );
                    }
                }
            }
        }
        CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param)
    }

    unsafe extern "system" fn mouse_hook_proc(
        n_code: i32,
        w_param: WPARAM,
        l_param: LPARAM,
    ) -> LRESULT {
        if n_code == HC_ACTION as i32 && l_param != 0 {
            let msg = w_param as u32;
            let is_click =
                msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN || msg == WM_MBUTTONDOWN;
            if is_click {
                let ms = &*(l_param as *const MSLLHOOKSTRUCT);
                if ms.dwExtraInfo != EVENT_TAG && is_ai_execute_active() {
                    trigger_pause_and_clear(
                        "Physical mouse click detected during AI Execute mode.",
                        false,
                    );
                }
            }
        }
        CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param)
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    pub fn ensure_installed() -> Result<(), String> {
        static INIT: OnceLock<Result<(), String>> = OnceLock::new();
        let res = INIT.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<Result<(), String>>();
            std::thread::Builder::new()
                .name("joren-input-hooks".to_string())
                .spawn(move || unsafe {
                    let tid = GetCurrentThreadId();
                    HOOK_THREAD_ID.store(tid as u64, Ordering::Release);
                    let _lost_guard = HookLostGuard;

                    let hmod = GetModuleHandleW(std::ptr::null());
                    let kbd_hook: HHOOK = SetWindowsHookExW(
                        WH_KEYBOARD_LL,
                        Some(keyboard_hook_proc),
                        hmod,
                        0,
                    );
                    if kbd_hook.is_null() {
                        let _ = tx.send(Err("SetWindowsHookExW(WH_KEYBOARD_LL) failed".to_string()));
                        return;
                    }

                    let mouse_hook: HHOOK =
                        SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), hmod, 0);
                    if mouse_hook.is_null() {
                        UnhookWindowsHookEx(kbd_hook);
                        let _ = tx.send(Err("SetWindowsHookExW(WH_MOUSE_LL) failed".to_string()));
                        return;
                    }

                    HOOKS_LOST.store(false, Ordering::Release);
                    HOOKS_ACTIVE.store(true, Ordering::Release);
                    let _ = tx.send(Ok(()));

                    let mut msg: MSG = std::mem::zeroed();
                    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }

                    UnhookWindowsHookEx(mouse_hook);
                    UnhookWindowsHookEx(kbd_hook);
                })
                .map_err(|e| format!("Failed to spawn hook thread: {}", e))?;

            rx.recv_timeout(std::time::Duration::from_secs(3))
                .map_err(|e| format!("Hook thread startup timed out: {}", e))?
        });
        res.clone()
    }

    pub fn stop() {
        let tid = HOOK_THREAD_ID.swap(0, Ordering::AcqRel) as u32;
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, 0, 0);
            }
        }
    }
}

/// Ensures the global low-level takeover & double-Esc hook thread is running.
pub fn ensure_hooks_installed() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        return win32_hooks::ensure_installed();
    }
    #[cfg(not(target_os = "windows"))]
    {
        HOOKS_ACTIVE.store(false, Ordering::Release);
        Ok(())
    }
}

/// Cleanly stops the low-level hook thread.
pub fn stop_hooks() {
    #[cfg(target_os = "windows")]
    win32_hooks::stop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_double_esc_window() {
        assert!(!should_double_esc_trigger(0, 1000));
        assert!(should_double_esc_trigger(1000, 1250));
        assert!(should_double_esc_trigger(1000, 1500));
        assert!(!should_double_esc_trigger(1000, 1501));
        assert!(!should_double_esc_trigger(2000, 1000));
    }

    #[test]
    fn test_event_tag_constant() {
        assert_eq!(EVENT_TAG, 0x4A4F_5245_4E01);
        assert_ne!(EVENT_TAG, 0);
    }
}
