//! computer_platform.rs — Platform Abstraction & Windows Win32 Desktop Adapter
//!
//! Encapsulates low-level platform APIs for screen observation, window enumeration,
//! cursor movement, mouse clicks, and keyboard inputs behind the `ComputerPlatform` trait.

use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlatformWindowInfo {
    pub handle: u64,
    pub title: String,
    pub process_name: String,
    pub pid: u32,
    pub bounds: WindowBounds,
    pub is_minimized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlatformScreenMetrics {
    pub primary_width: i32,
    pub primary_height: i32,
    pub screen_count: usize,
    pub cursor_x: i32,
    pub cursor_y: i32,
    pub active_window: Option<PlatformWindowInfo>,
}

/// Abstract contract for platform-specific desktop automation capabilities.
pub trait ComputerPlatform: Send + Sync {
    fn observe_screen(&self) -> Result<PlatformScreenMetrics, String>;
    fn screenshot(&self, target: &str) -> Result<String, String>;
    fn get_active_window(&self) -> Result<Option<PlatformWindowInfo>, String>;
    fn list_windows(&self) -> Result<Vec<PlatformWindowInfo>, String>;
    fn focus_window(&self, title: &str, process_name: Option<&str>) -> Result<bool, String>;
    fn close_window(&self, title: &str, process_name: Option<&str>) -> Result<bool, String>;
    fn move_cursor(&self, x: i32, y: i32) -> Result<(), String>;
    fn click(&self, button: &str, x: Option<i32>, y: Option<i32>) -> Result<(), String>;
    fn double_click(&self, x: Option<i32>, y: Option<i32>) -> Result<(), String>;
    fn right_click(&self, x: Option<i32>, y: Option<i32>) -> Result<(), String>;
    fn scroll(&self, direction: &str, amount: i32, x: Option<i32>, y: Option<i32>) -> Result<(), String>;
    fn drag(&self, start_x: i32, start_y: i32, end_x: i32, end_y: i32) -> Result<(), String>;
    fn type_text(&self, text: &str) -> Result<(), String>;
    fn press_key(&self, key: &str) -> Result<(), String>;
    fn hotkey(&self, keys: &[String]) -> Result<(), String>;
}

// ============================================================================
// WINDOWS NATIVE PLATFORM ADAPTER
// ============================================================================

#[cfg(target_os = "windows")]
pub struct WindowsPlatformAdapter;

#[cfg(target_os = "windows")]
#[repr(C)]
#[derive(Default, Copy, Clone)]
struct POINT {
    x: i32,
    y: i32,
}

#[cfg(target_os = "windows")]
#[repr(C)]
#[derive(Default, Copy, Clone)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[cfg(target_os = "windows")]
#[repr(C)]
#[derive(Copy, Clone)]
struct MOUSEINPUT {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[cfg(target_os = "windows")]
#[repr(C)]
#[derive(Copy, Clone)]
struct KEYBDINPUT {
    w_vk: u16,
    w_scan: u16,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[cfg(target_os = "windows")]
#[repr(C)]
union INPUT_UNION {
    mi: MOUSEINPUT,
    ki: KEYBDINPUT,
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct INPUT {
    r#type: u32,
    u: INPUT_UNION,
}

#[cfg(target_os = "windows")]
#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> isize;
    fn GetWindowTextW(hwnd: isize, lpString: *mut u16, nMaxCount: i32) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, lpdwProcessId: *mut u32) -> u32;
    fn EnumWindows(
        lpEnumFunc: unsafe extern "system" fn(isize, isize) -> i32,
        lParam: isize,
    ) -> i32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn BringWindowToTop(hwnd: isize) -> i32;
    fn AttachThreadInput(idAttach: u32, idAttachTo: u32, fAttach: i32) -> i32;
    fn ShowWindow(hwnd: isize, nCmdShow: i32) -> i32;
    fn PostMessageW(hwnd: isize, msg: u32, wParam: usize, lParam: isize) -> i32;
    fn GetCursorPos(lpPoint: *mut POINT) -> i32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn ClipCursor(lpRect: *const RECT) -> i32;
    fn SendInput(cInputs: u32, pInputs: *const INPUT, cbSize: i32) -> u32;
    fn GetAsyncKeyState(vKey: i32) -> i16;
    fn GetWindowRect(hwnd: isize, lpRect: *mut RECT) -> i32;
    fn GetSystemMetrics(nIndex: i32) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
    fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> isize;
    fn CloseHandle(hObject: isize) -> i32;
    fn QueryFullProcessImageNameW(
        hProcess: isize,
        dwFlags: u32,
        lpExeName: *mut u16,
        lpdwSize: *mut u32,
    ) -> i32;
}

#[cfg(target_os = "windows")]
const SM_CXSCREEN: i32 = 0;
#[cfg(target_os = "windows")]
const SM_CYSCREEN: i32 = 1;
#[cfg(target_os = "windows")]
const SM_XVIRTUALSCREEN: i32 = 76;
#[cfg(target_os = "windows")]
const SM_YVIRTUALSCREEN: i32 = 77;
#[cfg(target_os = "windows")]
const SM_CXVIRTUALSCREEN: i32 = 78;
#[cfg(target_os = "windows")]
const SM_CYVIRTUALSCREEN: i32 = 79;
#[cfg(target_os = "windows")]
const SW_RESTORE: i32 = 9;
#[cfg(target_os = "windows")]
const WM_CLOSE: u32 = 0x0010;

#[cfg(target_os = "windows")]
const MOUSEEVENTF_MOVE: u32 = 0x0001;
#[cfg(target_os = "windows")]
const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
#[cfg(target_os = "windows")]
const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
#[cfg(target_os = "windows")]
const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
#[cfg(target_os = "windows")]
const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
#[cfg(target_os = "windows")]
const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
#[cfg(target_os = "windows")]
const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
#[cfg(target_os = "windows")]
const MOUSEEVENTF_WHEEL: u32 = 0x0800;
#[cfg(target_os = "windows")]
const MOUSEEVENTF_HWHEEL: u32 = 0x1000;
#[cfg(target_os = "windows")]
const MOUSEEVENTF_VIRTUALDESK: u32 = 0x4000;
#[cfg(target_os = "windows")]
const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;
#[cfg(target_os = "windows")]
const KEYEVENTF_KEYUP: u32 = 0x0002;
#[cfg(target_os = "windows")]
const KEYEVENTF_UNICODE: u32 = 0x0004;
#[cfg(target_os = "windows")]
const INPUT_MOUSE: u32 = 0;
#[cfg(target_os = "windows")]
const INPUT_KEYBOARD: u32 = 1;

/// Recommended patch verification dimensions for post-action pixel-diff checks.
pub const PATCH_CHECK_W: usize = 240;
pub const PATCH_CHECK_H: usize = 108;

/// Converts a virtual-desktop pixel coordinate into Win32 `MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK`
/// normalized space using exact pixel-center math (from MIT-licensed freefall spec):
/// `((rel * 2 + 1) * 65_536) / (2 * extent)`
pub fn virtual_desktop_absolute(px: i32, origin: i32, extent: i32) -> i32 {
    let ext = (extent as i64).max(1);
    let rel = (px as i64 - origin as i64).clamp(0, ext - 1);
    let abs = ((rel * 2 + 1) * 65_536) / (2 * ext);
    abs.clamp(0, 65_535) as i32
}

/// Returns `true` when two RGB24 frames match inside the given rectangle within <= 0.3% pixel noise.
pub fn patch_matches(
    before_rgb: &[u8],
    after_rgb: &[u8],
    width: usize,
    height: usize,
    x: usize,
    y: usize,
    patch_w: usize,
    patch_h: usize,
) -> bool {
    if width == 0 || height == 0 || before_rgb.len() < width * height * 3 || after_rgb.len() < width * height * 3 {
        return false;
    }
    let x0 = x.min(width);
    let y0 = y.min(height);
    let x1 = x.saturating_add(patch_w).min(width);
    let y1 = y.saturating_add(patch_h).min(height);
    let total = (x1 - x0) * (y1 - y0);
    if total == 0 {
        return false;
    }
    let mut diff_px = 0usize;
    for row in y0..y1 {
        for col in x0..x1 {
            let idx = (row * width + col) * 3;
            let dr = (before_rgb[idx] as i16 - after_rgb[idx] as i16).abs();
            let dg = (before_rgb[idx + 1] as i16 - after_rgb[idx + 1] as i16).abs();
            let db = (before_rgb[idx + 2] as i16 - after_rgb[idx + 2] as i16).abs();
            if dr > 8 || dg > 8 || db > 8 {
                diff_px += 1;
            }
        }
    }
    // Allow <= 0.3% pixel noise
    diff_px * 1000 <= total * 3
}

/// Detects whether a scroll moved pixels in the expected direction by comparing
/// directional shift error against zero-shift error across a central sample grid.
pub fn scroll_moved(
    before_rgb: &[u8],
    after_rgb: &[u8],
    width: usize,
    height: usize,
    direction: &str,
) -> bool {
    if width < 16 || height < 16 {
        return false;
    }
    let needed = width * height * 3;
    if before_rgb.len() < needed || after_rgb.len() < needed {
        return false;
    }
    let (dx_sign, dy_sign): (isize, isize) = match direction.to_ascii_lowercase().as_str() {
        "down" => (0, -1),  // content moves upward on screen
        "up" => (0, 1),     // content moves downward on screen
        "right" => (-1, 0), // content moves leftward
        "left" => (1, 0),   // content moves rightward
        _ => (0, -1),
    };

    let sample_err = |sx: isize, sy: isize| -> (u64, u64) {
        let mut total_err = 0u64;
        let mut samples = 0u64;
        let step_x = (width / 24).max(1);
        let step_y = (height / 24).max(1);
        let mut y = height / 6;
        while y < (height * 5) / 6 {
            let mut x = width / 6;
            while x < (width * 5) / 6 {
                let ny = y as isize + sy;
                let nx = x as isize + sx;
                if nx >= 0 && ny >= 0 && (nx as usize) < width && (ny as usize) < height {
                    let i0 = (y * width + x) * 3;
                    let i1 = (ny as usize * width + nx as usize) * 3;
                    total_err += (before_rgb[i0] as i32 - after_rgb[i1] as i32).unsigned_abs() as u64
                        + (before_rgb[i0 + 1] as i32 - after_rgb[i1 + 1] as i32).unsigned_abs() as u64
                        + (before_rgb[i0 + 2] as i32 - after_rgb[i1 + 2] as i32).unsigned_abs() as u64;
                    samples += 1;
                }
                x += step_x;
            }
            y += step_y;
        }
        (total_err, samples)
    };

    let (zero_err, samples) = sample_err(0, 0);
    if samples == 0 || zero_err == 0 {
        return false;
    }
    let avg_zero = zero_err as f64 / samples as f64;
    if avg_zero < 2.0 {
        // Frame barely changed at all
        return false;
    }

    let max_shift = if dy_sign != 0 {
        (height / 3).min(240) as isize
    } else {
        (width / 3).min(240) as isize
    };
    let mut best_shifted = u64::MAX;
    let mut shift = 8isize;
    while shift <= max_shift {
        let (err, _) = sample_err(dx_sign * shift, dy_sign * shift);
        if err < best_shifted {
            best_shifted = err;
        }
        shift += 8;
    }
    (best_shifted as f64) < (zero_err as f64) * 0.85
}

/// Returns `true` for common Chromium/Firefox/CEF browsers where plain `\n` submits forms.
pub fn is_browser_process(process_name: &str) -> bool {
    let lower = process_name.to_ascii_lowercase();
    [
        "chrome", "msedge", "edge", "firefox", "brave", "opera", "vivaldi", "arc", "cef", "joren",
    ]
    .iter()
    .any(|b| lower.contains(b))
}

/// Fail-safe global interrupt check: returns true if operator is holding ESC.
pub fn is_abort_hotkey_pressed() -> bool {
    #[cfg(target_os = "windows")]
    unsafe {
        return (GetAsyncKeyState(0x1B) as u16 & 0x8000) != 0;
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

#[cfg(target_os = "windows")]
impl WindowsPlatformAdapter {
    pub fn new() -> Self {
        Self
    }

    fn get_process_name_for_pid(pid: u32) -> String {
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle != 0 {
                let mut buf = [0u16; 1024];
                let mut size = buf.len() as u32;
                let res = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
                CloseHandle(handle);
                if res != 0 {
                    let path = String::from_utf16_lossy(&buf[..size as usize]);
                    if let Some(name) = std::path::Path::new(&path).file_name() {
                        return name.to_string_lossy().to_string();
                    }
                    return path;
                }
            }
        }
        format!("pid_{}", pid)
    }

    fn get_window_info_from_hwnd(hwnd: isize) -> Option<PlatformWindowInfo> {
        if hwnd == 0 {
            return None;
        }
        unsafe {
            let mut buf = [0u16; 512];
            let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            let title = if len > 0 {
                String::from_utf16_lossy(&buf[..len as usize])
            } else {
                String::new()
            };

            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let process_name = Self::get_process_name_for_pid(pid);

            let mut rect = RECT::default();
            GetWindowRect(hwnd, &mut rect);
            let bounds = WindowBounds {
                x: rect.left,
                y: rect.top,
                width: (rect.right - rect.left).max(0),
                height: (rect.bottom - rect.top).max(0),
            };

            let is_minimized = IsIconic(hwnd) != 0;

            Some(PlatformWindowInfo {
                handle: hwnd as u64,
                title,
                process_name,
                pid,
                bounds,
                is_minimized,
            })
        }
    }

    fn key_to_vk(key: &str) -> Option<u8> {
        match key.to_lowercase().as_str() {
            "enter" | "return" => Some(0x0D),
            "tab" => Some(0x09),
            "escape" | "esc" => Some(0x1B),
            "backspace" | "back" => Some(0x08),
            "space" => Some(0x20),
            "up" => Some(0x26),
            "down" => Some(0x28),
            "left" => Some(0x25),
            "right" => Some(0x27),
            "home" => Some(0x24),
            "end" => Some(0x23),
            "pageup" => Some(0x21),
            "pagedown" => Some(0x22),
            "delete" | "del" => Some(0x2E),
            "ctrl" | "control" => Some(0x11),
            "alt" => Some(0x12),
            "shift" => Some(0x10),
            "win" | "windows" | "super" => Some(0x5B),
            "f1" => Some(0x70),
            "f2" => Some(0x71),
            "f3" => Some(0x72),
            "f4" => Some(0x73),
            "f5" => Some(0x74),
            "f6" => Some(0x75),
            "f7" => Some(0x76),
            "f8" => Some(0x77),
            "f9" => Some(0x78),
            "f10" => Some(0x79),
            "f11" => Some(0x7A),
            "f12" => Some(0x7B),
            "a" => Some(0x41),
            "b" => Some(0x42),
            "c" => Some(0x43),
            "d" => Some(0x44),
            "e" => Some(0x45),
            "f" => Some(0x46),
            "g" => Some(0x47),
            "h" => Some(0x48),
            "i" => Some(0x49),
            "j" => Some(0x4A),
            "k" => Some(0x4B),
            "l" => Some(0x4C),
            "m" => Some(0x4D),
            "n" => Some(0x4E),
            "o" => Some(0x4F),
            "p" => Some(0x50),
            "q" => Some(0x51),
            "r" => Some(0x52),
            "s" => Some(0x53),
            "t" => Some(0x54),
            "u" => Some(0x55),
            "v" => Some(0x56),
            "w" => Some(0x57),
            "x" => Some(0x58),
            "y" => Some(0x59),
            "z" => Some(0x5A),
            "0" | "num0" => Some(0x30),
            "1" | "num1" => Some(0x31),
            "2" | "num2" => Some(0x32),
            "3" | "num3" => Some(0x33),
            "4" | "num4" => Some(0x34),
            "5" | "num5" => Some(0x35),
            "6" | "num6" => Some(0x36),
            "7" | "num7" => Some(0x37),
            "8" | "num8" => Some(0x38),
            "9" | "num9" => Some(0x39),
            "capslock" => Some(0x14),
            "insert" => Some(0x2D),
            "printscreen" | "prtsc" => Some(0x2C),
            ";" => Some(0xBA),
            "=" | "+" => Some(0xBB),
            "," => Some(0xBC),
            "-" => Some(0xBD),
            "." => Some(0xBE),
            "/" => Some(0xBF),
            "`" => Some(0xC0),
            "[" => Some(0xDB),
            "\\" => Some(0xDC),
            "]" => Some(0xDD),
            "'" => Some(0xDE),
            _ => None,
        }
    }
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn enum_windows_callback(hwnd: isize, lparam: isize) -> i32 {
    if lparam == 0 {
        return 0;
    }
    let list = &mut *(lparam as *mut Vec<PlatformWindowInfo>);
    if IsWindowVisible(hwnd) != 0 {
        if let Some(info) = WindowsPlatformAdapter::get_window_info_from_hwnd(hwnd) {
            if !info.title.trim().is_empty() && info.bounds.width > 0 && info.bounds.height > 0 {
                list.push(info);
            }
        }
    }
    1
}

#[cfg(target_os = "windows")]
impl WindowsPlatformAdapter {
    fn send_mouse_input(dx: i32, dy: i32, mouse_data: u32, dw_flags: u32) {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            u: INPUT_UNION {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouse_data,
                    dw_flags,
                    time: 0,
                    dw_extra_info: crate::uia::hooks::EVENT_TAG,
                },
            },
        };
        unsafe {
            SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
        }
    }

    fn send_vk_input(vk: u16, key_up: bool) {
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            u: INPUT_UNION {
                ki: KEYBDINPUT {
                    w_vk: vk,
                    w_scan: 0,
                    dw_flags: if key_up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dw_extra_info: crate::uia::hooks::EVENT_TAG,
                },
            },
        };
        unsafe {
            SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
        }
    }

    fn send_shift_enter() {
        // Shift+Enter inserts a newline inside browsers/chats without submitting
        Self::send_vk_input(0x10, false); // VK_SHIFT down
        std::thread::sleep(std::time::Duration::from_millis(8));
        Self::send_vk_input(0x0D, false); // VK_RETURN down
        std::thread::sleep(std::time::Duration::from_millis(12));
        Self::send_vk_input(0x0D, true); // VK_RETURN up
        std::thread::sleep(std::time::Duration::from_millis(8));
        Self::send_vk_input(0x10, true); // VK_SHIFT up
    }

    fn get_cursor_home() -> Option<POINT> {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) } != 0 {
            Some(pt)
        } else {
            None
        }
    }
}

#[cfg(target_os = "windows")]
impl ComputerPlatform for WindowsPlatformAdapter {
    fn observe_screen(&self) -> Result<PlatformScreenMetrics, String> {
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let mut pt = POINT::default();
        unsafe {
            GetCursorPos(&mut pt);
        }
        let active_window = self.get_active_window().unwrap_or(None);
        let screen_count = screenshots::Screen::all().map(|s| s.len()).unwrap_or(1);

        Ok(PlatformScreenMetrics {
            primary_width: w,
            primary_height: h,
            screen_count,
            cursor_x: pt.x,
            cursor_y: pt.y,
            active_window,
        })
    }

    fn screenshot(&self, target: &str) -> Result<String, String> {
        let screens =
            screenshots::Screen::all().map_err(|e| format!("Failed to query screens: {}", e))?;

        let active_win = if target.eq_ignore_ascii_case("active_window") {
            self.get_active_window().ok().flatten()
        } else {
            None
        };

        let screen = if let Some(ref win) = active_win {
            let cx = win.bounds.x.saturating_add(win.bounds.width / 2);
            let cy = win.bounds.y.saturating_add(win.bounds.height / 2);
            screenshots::Screen::from_point(cx, cy)
                .ok()
                .or_else(|| screens.first().copied())
                .ok_or("No screen display detected.")?
        } else {
            let screen_idx = if let Some(rest) = target.strip_prefix("screen:") {
                rest.trim().parse::<usize>().unwrap_or(0)
            } else {
                0
            };
            *screens
                .get(screen_idx)
                .or_else(|| screens.first())
                .ok_or("No screen display detected.")?
        };

        let capture = screen
            .capture()
            .map_err(|e| format!("Failed screen capture: {}", e))?;

        let mut img =
            image::RgbaImage::from_raw(capture.width(), capture.height(), capture.into_raw())
                .ok_or("Failed to construct image buffer.")?;

        if let Some(win) = active_win {
            // Compute window coordinates relative to the monitor containing its center
            let rel_x = win.bounds.x.saturating_sub(screen.display_info.x);
            let rel_y = win.bounds.y.saturating_sub(screen.display_info.y);
            let x = rel_x.max(0) as u32;
            let y = rel_y.max(0) as u32;
            let adj_w = win.bounds.width.saturating_add(rel_x.min(0)).max(0) as u32;
            let adj_h = win.bounds.height.saturating_add(rel_y.min(0)).max(0) as u32;
            let w = adj_w.min(img.width().saturating_sub(x));
            let h = adj_h.min(img.height().saturating_sub(y));
            if w > 0 && h > 0 {
                let cropped = image::imageops::crop_imm(&img, x, y, w, h).to_image();
                img = cropped;
            }
        }

        let mut dyn_img = image::DynamicImage::ImageRgba8(img);
        if dyn_img.width() > 1280 {
            let ratio = 1280.0 / dyn_img.width() as f32;
            let new_h = ((dyn_img.height() as f32) * ratio).round().max(1.0) as u32;
            dyn_img = dyn_img.resize(1280, new_h, image::imageops::FilterType::Triangle);
        }
        let mut buf = Cursor::new(Vec::new());
        dyn_img
            .write_to(&mut buf, image::ImageFormat::Jpeg)
            .map_err(|e| format!("Image JPEG encoding failed: {}", e))?;
        let b64 = BASE64_STANDARD.encode(buf.into_inner());
        Ok(format!("data:image/jpeg;base64,{}", b64))
    }

    fn get_active_window(&self) -> Result<Option<PlatformWindowInfo>, String> {
        let hwnd = unsafe { GetForegroundWindow() };
        Ok(Self::get_window_info_from_hwnd(hwnd))
    }

    fn list_windows(&self) -> Result<Vec<PlatformWindowInfo>, String> {
        let mut list: Vec<PlatformWindowInfo> = Vec::new();
        let ptr = &mut list as *mut Vec<PlatformWindowInfo> as isize;
        unsafe {
            EnumWindows(enum_windows_callback, ptr);
        }
        Ok(list)
    }

    fn focus_window(&self, title: &str, process_name: Option<&str>) -> Result<bool, String> {
        let windows = self.list_windows()?;
        let target = windows.into_iter().find(|w| {
            let title_match = w.title.to_lowercase().contains(&title.to_lowercase());
            if let Some(p) = process_name {
                title_match && w.process_name.to_lowercase().contains(&p.to_lowercase())
            } else {
                title_match
            }
        });

        if let Some(win) = target {
            let hwnd = win.handle as isize;
            unsafe {
                let fg = GetForegroundWindow();
                let mut pid_tmp = 0u32;
                let fg_tid = if fg != 0 {
                    GetWindowThreadProcessId(fg, &mut pid_tmp)
                } else {
                    0
                };
                let cur_tid = GetCurrentThreadId();
                let attached = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, 1) != 0;
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                BringWindowToTop(hwnd);
                let fg_ok = SetForegroundWindow(hwnd) != 0;
                if attached {
                    AttachThreadInput(cur_tid, fg_tid, 0);
                }
                if !fg_ok {
                    return Err(format!("SetForegroundWindow failed for '{}'.", win.title));
                }
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn close_window(&self, title: &str, process_name: Option<&str>) -> Result<bool, String> {
        let windows = self.list_windows()?;
        let title_lower = title.to_lowercase();
        let target = windows.into_iter().find(|w| {
            let title_match = w.title.to_lowercase().contains(&title_lower);
            if let Some(p) = process_name {
                title_match && w.process_name.to_lowercase().contains(&p.to_lowercase())
            } else {
                title_match
            }
        });

        if let Some(win) = target {
            // Safety guard: prevent closing protected core system or host windows
            let proc_lower = win.process_name.to_lowercase();
            const PROTECTED: &[&str] = &[
                "explorer", "joren", "edith", "dwm", "csrss", "taskmgr", "winlogon",
            ];
            if PROTECTED.iter().any(|p| proc_lower.contains(p)) {
                return Err(format!(
                    "Closing protected core system window '{}' is strictly prohibited.",
                    win.process_name
                ));
            }
            let posted = unsafe { PostMessageW(win.handle as isize, WM_CLOSE, 0, 0) };
            if posted == 0 {
                return Err(format!(
                    "PostMessageW(WM_CLOSE) failed for window '{}'.",
                    win.title
                ));
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn move_cursor(&self, x: i32, y: i32) -> Result<(), String> {
        let (vx, vy, vw, vh) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };
        let clamped_x = if vw > 0 { x.clamp(vx, vx + vw - 1) } else { x };
        let clamped_y = if vh > 0 { y.clamp(vy, vy + vh - 1) } else { y };
        if vw > 0 && vh > 0 {
            let abs_x = virtual_desktop_absolute(clamped_x, vx, vw);
            let abs_y = virtual_desktop_absolute(clamped_y, vy, vh);
            Self::send_mouse_input(
                abs_x,
                abs_y,
                0,
                MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
            );
        }
        let ok = unsafe { SetCursorPos(clamped_x, clamped_y) };
        if ok == 0 {
            return Err(format!(
                "SetCursorPos({}, {}) failed.",
                clamped_x, clamped_y
            ));
        }
        Ok(())
    }

    fn click(&self, button: &str, x: Option<i32>, y: Option<i32>) -> Result<(), String> {
        let home = if x.is_some() && y.is_some() {
            Self::get_cursor_home()
        } else {
            None
        };
        if let (Some(cx), Some(cy)) = (x, y) {
            self.move_cursor(cx, cy)?;
        }
        let (down, up) = match button.to_lowercase().as_str() {
            "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
            _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        };
        Self::send_mouse_input(0, 0, 0, down);
        std::thread::sleep(std::time::Duration::from_millis(15));
        Self::send_mouse_input(0, 0, 0, up);
        if let Some(prev) = home {
            std::thread::sleep(std::time::Duration::from_millis(10));
            let _ = unsafe { SetCursorPos(prev.x, prev.y) };
        }
        Ok(())
    }

    fn double_click(&self, x: Option<i32>, y: Option<i32>) -> Result<(), String> {
        let home = if x.is_some() && y.is_some() {
            Self::get_cursor_home()
        } else {
            None
        };
        if let (Some(cx), Some(cy)) = (x, y) {
            self.move_cursor(cx, cy)?;
        }
        Self::send_mouse_input(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
        std::thread::sleep(std::time::Duration::from_millis(15));
        Self::send_mouse_input(0, 0, 0, MOUSEEVENTF_LEFTUP);
        std::thread::sleep(std::time::Duration::from_millis(50));
        Self::send_mouse_input(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
        std::thread::sleep(std::time::Duration::from_millis(15));
        Self::send_mouse_input(0, 0, 0, MOUSEEVENTF_LEFTUP);
        if let Some(prev) = home {
            std::thread::sleep(std::time::Duration::from_millis(10));
            let _ = unsafe { SetCursorPos(prev.x, prev.y) };
        }
        Ok(())
    }

    fn right_click(&self, x: Option<i32>, y: Option<i32>) -> Result<(), String> {
        self.click("right", x, y)
    }

    fn scroll(&self, direction: &str, amount: i32, x: Option<i32>, y: Option<i32>) -> Result<(), String> {
        struct ClipCursorGuard;
        impl Drop for ClipCursorGuard {
            fn drop(&mut self) {
                unsafe {
                    ClipCursor(std::ptr::null());
                }
            }
        }

        let home = Self::get_cursor_home();
        if let (Some(cx), Some(cy)) = (x, y) {
            self.move_cursor(cx, cy)?;
        }
        // Pin cursor during Chrome/CEF wheel events so focus doesn't drift mid-scroll
        let target_pt = Self::get_cursor_home();
        let _clip_guard = if let Some(tp) = target_pt {
            let pin = RECT {
                left: tp.x,
                top: tp.y,
                right: tp.x + 1,
                bottom: tp.y + 1,
            };
            unsafe {
                ClipCursor(&pin);
            }
            Some(ClipCursorGuard)
        } else {
            None
        };

        let ticks = amount.max(1).saturating_mul(120);
        let dir = direction.to_lowercase();
        let (flags, data) = match dir.as_str() {
            "up" => (MOUSEEVENTF_WHEEL, ticks as u32),
            "down" => (MOUSEEVENTF_WHEEL, ticks.saturating_neg() as u32),
            "right" => (MOUSEEVENTF_HWHEEL, ticks as u32),
            "left" => (MOUSEEVENTF_HWHEEL, ticks.saturating_neg() as u32),
            _ => (MOUSEEVENTF_WHEEL, ticks.saturating_neg() as u32),
        };
        Self::send_mouse_input(0, 0, data, flags);
        // 100ms Chrome/CEF wheel settle
        std::thread::sleep(std::time::Duration::from_millis(100));
        drop(_clip_guard);

        if let Some(prev) = home {
            let _ = unsafe { SetCursorPos(prev.x, prev.y) };
        }
        Ok(())
    }

    fn drag(&self, start_x: i32, start_y: i32, end_x: i32, end_y: i32) -> Result<(), String> {
        struct MouseLeftUpGuard;
        impl Drop for MouseLeftUpGuard {
            fn drop(&mut self) {
                WindowsPlatformAdapter::send_mouse_input(0, 0, 0, MOUSEEVENTF_LEFTUP);
            }
        }

        self.move_cursor(start_x, start_y)?;
        std::thread::sleep(std::time::Duration::from_millis(25));
        Self::send_mouse_input(0, 0, 0, MOUSEEVENTF_LEFTDOWN);
        let _up_guard = MouseLeftUpGuard;

        let steps = 12;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            let nx = start_x + ((end_x - start_x) as f32 * t).round() as i32;
            let ny = start_y + ((end_y - start_y) as f32 * t).round() as i32;
            self.move_cursor(nx, ny)?;
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        Ok(())
    }

    fn type_text(&self, text: &str) -> Result<(), String> {
        let is_browser = self
            .get_active_window()
            .ok()
            .flatten()
            .map(|w| is_browser_process(&w.process_name))
            .unwrap_or(false);

        for ch in text.chars() {
            if ch == '\r' {
                continue;
            } else if ch == '\n' {
                if is_browser {
                    Self::send_shift_enter();
                } else {
                    self.press_key("enter")?;
                }
            } else if ch == '\t' {
                self.press_key("tab")?;
            } else {
                let mut utf16_buf = [0u16; 2];
                for &unit in ch.encode_utf16(&mut utf16_buf).iter() {
                    let inputs = [
                        INPUT {
                            r#type: INPUT_KEYBOARD,
                            u: INPUT_UNION {
                                ki: KEYBDINPUT {
                                    w_vk: 0,
                                    w_scan: unit,
                                    dw_flags: KEYEVENTF_UNICODE,
                                    time: 0,
                                    dw_extra_info: crate::uia::hooks::EVENT_TAG,
                                },
                            },
                        },
                        INPUT {
                            r#type: INPUT_KEYBOARD,
                            u: INPUT_UNION {
                                ki: KEYBDINPUT {
                                    w_vk: 0,
                                    w_scan: unit,
                                    dw_flags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                                    time: 0,
                                    dw_extra_info: crate::uia::hooks::EVENT_TAG,
                                },
                            },
                        },
                    ];
                    unsafe {
                        SendInput(2, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
                    }
                    // 15ms per-code-point delay prevents dropped chars in Notepad/UWP editors
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
                continue;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        Ok(())
    }

    fn press_key(&self, key: &str) -> Result<(), String> {
        let vk =
            Self::key_to_vk(key).ok_or_else(|| format!("Unsupported keyboard key: '{}'", key))?;
        Self::send_vk_input(vk as u16, false);
        std::thread::sleep(std::time::Duration::from_millis(15));
        Self::send_vk_input(vk as u16, true);
        Ok(())
    }

    fn hotkey(&self, keys: &[String]) -> Result<(), String> {
        let mut vks = Vec::new();
        for k in keys {
            let vk = Self::key_to_vk(k)
                .ok_or_else(|| format!("Unsupported hotkey component: '{}'", k))?;
            vks.push(vk);
        }

        // Press in order
        for &vk in &vks {
            Self::send_vk_input(vk as u16, false);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // Release in reverse order
        for &vk in vks.iter().rev() {
            Self::send_vk_input(vk as u16, true);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        Ok(())
    }
}

// ============================================================================
// MOCK PLATFORM ADAPTER (For Testing & Cross-Platform Builds)
// ============================================================================

pub struct MockPlatformAdapter {
    pub windows: Mutex<Vec<PlatformWindowInfo>>,
    pub cursor: Mutex<(i32, i32)>,
    pub typed_log: Mutex<Vec<String>>,
    pub key_log: Mutex<Vec<String>>,
}

impl Default for MockPlatformAdapter {
    fn default() -> Self {
        Self {
            windows: Mutex::new(vec![
                PlatformWindowInfo {
                    handle: 1001,
                    title: "Notepad".to_string(),
                    process_name: "notepad.exe".to_string(),
                    pid: 1234,
                    bounds: WindowBounds {
                        x: 100,
                        y: 100,
                        width: 800,
                        height: 600,
                    },
                    is_minimized: false,
                },
                PlatformWindowInfo {
                    handle: 1002,
                    title: "Calculator".to_string(),
                    process_name: "calc.exe".to_string(),
                    pid: 5678,
                    bounds: WindowBounds {
                        x: 200,
                        y: 200,
                        width: 400,
                        height: 500,
                    },
                    is_minimized: false,
                },
            ]),
            cursor: Mutex::new((100, 100)),
            typed_log: Mutex::new(Vec::new()),
            key_log: Mutex::new(Vec::new()),
        }
    }
}

impl MockPlatformAdapter {
    pub fn new() -> Self {
        Self::default()
    }
}

impl ComputerPlatform for MockPlatformAdapter {
    fn observe_screen(&self) -> Result<PlatformScreenMetrics, String> {
        let (cx, cy) = *self.cursor.lock().unwrap();
        let win = self.windows.lock().unwrap().first().cloned();
        Ok(PlatformScreenMetrics {
            primary_width: 1920,
            primary_height: 1080,
            screen_count: 1,
            cursor_x: cx,
            cursor_y: cy,
            active_window: win,
        })
    }

    fn screenshot(&self, target: &str) -> Result<String, String> {
        Ok(format!(
            "data:image/jpeg;base64,MOCK_SCREENSHOT_DATA_{}",
            target
        ))
    }

    fn get_active_window(&self) -> Result<Option<PlatformWindowInfo>, String> {
        Ok(self.windows.lock().unwrap().first().cloned())
    }

    fn list_windows(&self) -> Result<Vec<PlatformWindowInfo>, String> {
        Ok(self.windows.lock().unwrap().clone())
    }

    fn focus_window(&self, title: &str, _process_name: Option<&str>) -> Result<bool, String> {
        let mut list = self.windows.lock().unwrap();
        if let Some(pos) = list
            .iter()
            .position(|w| w.title.to_lowercase().contains(&title.to_lowercase()))
        {
            let win = list.remove(pos);
            list.insert(0, win);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn close_window(&self, title: &str, process_name: Option<&str>) -> Result<bool, String> {
        let mut list = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        let title_lower = title.to_lowercase();
        if let Some(pos) = list.iter().position(|w| {
            let title_match = w.title.to_lowercase().contains(&title_lower);
            if let Some(p) = process_name {
                title_match && w.process_name.to_lowercase().contains(&p.to_lowercase())
            } else {
                title_match
            }
        }) {
            list.remove(pos);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn move_cursor(&self, x: i32, y: i32) -> Result<(), String> {
        let mut c = self.cursor.lock().unwrap();
        *c = (x, y);
        Ok(())
    }

    fn click(&self, button: &str, x: Option<i32>, y: Option<i32>) -> Result<(), String> {
        if let (Some(cx), Some(cy)) = (x, y) {
            self.move_cursor(cx, cy)?;
        }
        self.key_log
            .lock()
            .unwrap()
            .push(format!("click:{}", button));
        Ok(())
    }

    fn double_click(&self, x: Option<i32>, y: Option<i32>) -> Result<(), String> {
        self.click("left", x, y)?;
        self.click("left", None, None)
    }

    fn right_click(&self, x: Option<i32>, y: Option<i32>) -> Result<(), String> {
        self.click("right", x, y)
    }

    fn scroll(&self, direction: &str, amount: i32, x: Option<i32>, y: Option<i32>) -> Result<(), String> {
        if let (Some(cx), Some(cy)) = (x, y) {
            self.move_cursor(cx, cy)?;
        }
        self.key_log
            .lock()
            .unwrap()
            .push(format!("scroll:{}:{}", direction, amount));
        Ok(())
    }

    fn drag(&self, start_x: i32, start_y: i32, end_x: i32, end_y: i32) -> Result<(), String> {
        self.move_cursor(end_x, end_y)?;
        self.key_log
            .lock()
            .unwrap()
            .push(format!("drag:({},{})->({},{})", start_x, start_y, end_x, end_y));
        Ok(())
    }

    fn type_text(&self, text: &str) -> Result<(), String> {
        self.typed_log.lock().unwrap().push(text.to_string());
        Ok(())
    }

    fn press_key(&self, key: &str) -> Result<(), String> {
        self.key_log.lock().unwrap().push(key.to_string());
        Ok(())
    }

    fn hotkey(&self, keys: &[String]) -> Result<(), String> {
        self.key_log.lock().unwrap().push(keys.join("+"));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_virtual_desktop_absolute_pixel_centers() {
        // Single 1920px wide screen: left edge pixel center is 1/3840 * 65536 = 17
        assert_eq!(virtual_desktop_absolute(0, 0, 1920), 17);
        // Rightmost pixel center is (3839 * 65536) / 3840 = 65518
        assert_eq!(virtual_desktop_absolute(1919, 0, 1920), 65_518);
        // Secondary monitor shifted left at origin -1920
        assert_eq!(virtual_desktop_absolute(-1920, -1920, 3840), 8);
        // Clamping out-of-range coordinates
        assert_eq!(virtual_desktop_absolute(-5000, 0, 1920), 17);
        assert_eq!(virtual_desktop_absolute(99999, 0, 1920), 65_518);
    }

    #[test]
    fn test_patch_matches_noise_tolerance() {
        let w = 100usize;
        let h = 100usize;
        let before = vec![120u8; w * h * 3];
        let mut after_tiny_noise = before.clone();
        // Change 2 pixels out of 10000 (0.02% <= 0.3%)
        after_tiny_noise[0] = 250;
        after_tiny_noise[3] = 250;
        assert!(patch_matches(&before, &after_tiny_noise, w, h, 0, 0, 100, 100));

        // Change 200 pixels out of 10000 (2% > 0.3%)
        let mut after_changed = before.clone();
        for p in 0..200 {
            after_changed[p * 3] = 250;
        }
        assert!(!patch_matches(&before, &after_changed, w, h, 0, 0, 100, 100));
    }

    #[test]
    fn test_scroll_moved_detects_vertical_shift() {
        let w = 96usize;
        let h = 96usize;
        let mut before = vec![0u8; w * h * 3];
        let mut after = vec![0u8; w * h * 3];

        // Paint high-contrast horizontal stripe pattern shifting upward by 16px (scroll "down")
        for y in 0..h {
            let val_b = if (y / 8) % 3 == 0 { 220u8 } else { 20u8 };
            let src_y = (y + 16) % h;
            let val_a = if (src_y / 8) % 3 == 0 { 220u8 } else { 20u8 };
            for x in 0..w {
                let idx = (y * w + x) * 3;
                before[idx] = val_b;
                before[idx + 1] = val_b;
                before[idx + 2] = val_b;
                after[idx] = val_a;
                after[idx + 1] = val_a;
                after[idx + 2] = val_a;
            }
        }
        assert!(scroll_moved(&before, &after, w, h, "down"));
        assert!(!scroll_moved(&before, &before, w, h, "down"));
    }

    #[test]
    fn test_is_browser_process() {
        assert!(is_browser_process("chrome.exe"));
        assert!(is_browser_process("msedge.exe"));
        assert!(is_browser_process("firefox.exe"));
        assert!(!is_browser_process("notepad.exe"));
    }
}
