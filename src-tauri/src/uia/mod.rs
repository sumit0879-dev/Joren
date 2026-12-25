//! uia/mod.rs — Native Rust Windows UI Automation (UIA) COM & Background Actions
//!
//! Architecture (adapted from MIT-licensed freefall `clients/windows/src/uia.rs`
//! and opensky `controls/map.js` specs):
//! - Dedicated MTA background worker thread with 2s timeout so a hung app NEVER freezes Joren.
//! - Bulk cached reads via `IUIAutomationCacheRequest` (10 properties, NEVER `ValuePattern.Value`).
//! - Dual password guard: Win32 `RealGetWindowClassW` + `ES_PASSWORD` AND UIA `IsPasswordPropertyId`.
//! - `TargetBinding { pid, start_time }` via `GetProcessTimes` to guard against PID reuse.
//! - `clean_name` secret scrubber for API keys, bearer tokens, emails, URLs, passwords, OTPs.
//! - 3-tier fuzzy control resolver (exact/substring, role keyword, ordinals).
//! - Background UIA actions (`invoke`, `toggle`, `select`, `expand`, `set_value`, `focus`)
//!   with `PostMessageW` fallback — pointer never moves!

pub mod hooks;

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

pub const MAX_NODES: usize = 1500;
pub const MAX_DEPTH: usize = 30;
pub const DEFAULT_MAX_CONTROLS: usize = 48;
pub const MAX_SCAN_CONTROLS: usize = 500;
pub const UIA_TIMEOUT_MS: u64 = 2000;

/// Process identity binding verified via `GetProcessTimes` to guard against PID reuse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetBinding {
    pub pid: u32,
    pub start_time: u64,
}

/// Scrubbed, serializable UI control discovered via Windows UI Automation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiaControl {
    pub ref_id: String,
    pub index: u32,
    pub role: String,
    pub name: String,
    pub automation_id: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub center_x: i32,
    pub center_y: i32,
    pub is_enabled: bool,
    pub is_password: bool,
    pub hwnd: u64,
    pub owner: Option<TargetBinding>,
}

// ============================================================================
// SECRET SCRUBBER (`clean_name`)
// ============================================================================

/// Scrubs credentials, API keys, emails, URLs, passwords, OTPs, and long random tokens
/// out of UIA control names before exposing them to an LLM or overlay badge.
pub fn clean_name(raw: &str) -> String {
    static EMAIL_RE: OnceLock<Regex> = OnceLock::new();
    static URL_RE: OnceLock<Regex> = OnceLock::new();
    static PREFIX_KEY_RE: OnceLock<Regex> = OnceLock::new();
    static BEARER_RE: OnceLock<Regex> = OnceLock::new();
    static SENSITIVE_KV_RE: OnceLock<Regex> = OnceLock::new();
    static LONG_TOKEN_RE: OnceLock<Regex> = OnceLock::new();
    static OTP_DIGITS_RE: OnceLock<Regex> = OnceLock::new();
    static WS_RE: OnceLock<Regex> = OnceLock::new();

    let collapsed = WS_RE
        .get_or_init(|| Regex::new(r"\s+").unwrap())
        .replace_all(raw.trim(), " ");
    let mut s = collapsed.into_owned();
    if s.is_empty() {
        return s;
    }

    // 1. Bearer tokens
    s = BEARER_RE
        .get_or_init(|| Regex::new(r"(?i)\bbearer\s+[A-Za-z0-9._~+/=-]+").unwrap())
        .replace_all(&s, "Bearer [redacted]")
        .into_owned();

    // 2. Known API key prefixes (sk-, ghp_, gsk_, hf_, AIza, tvly-)
    s = PREFIX_KEY_RE
        .get_or_init(|| {
            Regex::new(r"(?i)\b(?:sk-|ghp_|gsk_|hf_|aiza|tvly-)[A-Za-z0-9_\-]{4,}").unwrap()
        })
        .replace_all(&s, "[redacted]")
        .into_owned();

    // 3. URLs containing ://
    s = URL_RE
        .get_or_init(|| Regex::new(r#"[A-Za-z][A-Za-z0-9+.-]*://[^\s"'<>]+"#).unwrap())
        .replace_all(&s, "[url]")
        .into_owned();

    // 4. Email addresses
    s = EMAIL_RE
        .get_or_init(|| Regex::new(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b").unwrap())
        .replace_all(&s, "[email]")
        .into_owned();

    // 5. Keyword=value or keyword: value for password/otp/token
    s = SENSITIVE_KV_RE
        .get_or_init(|| {
            Regex::new(r"(?i)\b(password|passwd|pwd|otp|token|secret)\s*[:=]\s*\S+").unwrap()
        })
        .replace_all(&s, "$1=[redacted]")
        .into_owned();

    // 6. Long opaque alphanumeric tokens (26+ chars)
    s = LONG_TOKEN_RE
        .get_or_init(|| Regex::new(r"\b[A-Za-z0-9_\-]{26,}\b").unwrap())
        .replace_all(&s, "[redacted]")
        .into_owned();

    // 7. 6+ consecutive digits (OTP / verification / account numbers)
    s = OTP_DIGITS_RE
        .get_or_init(|| Regex::new(r"\b\d{6,}\b").unwrap())
        .replace_all(&s, "[code]")
        .into_owned();

    // Bound length cleanly for LLM prompt hygiene
    if s.chars().count() > 100 {
        let mut cut: String = s.chars().take(97).collect();
        cut.push_str("...");
        cut
    } else {
        s
    }
}

// ============================================================================
// 3-TIER FUZZY CONTROL RESOLVER
// ============================================================================

fn parse_ordinal_index(query: &str, total: usize) -> Option<usize> {
    if total == 0 {
        return None;
    }
    let lower = query.trim().to_ascii_lowercase();
    let stripped = lower
        .strip_prefix("click ")
        .or_else(|| lower.strip_prefix("press "))
        .or_else(|| lower.strip_prefix("select "))
        .or_else(|| lower.strip_prefix("tap "))
        .or_else(|| lower.strip_prefix("number "))
        .or_else(|| lower.strip_prefix('#'))
        .unwrap_or(&lower)
        .trim();

    if let Ok(n) = stripped.parse::<usize>() {
        if n >= 1 && n <= total {
            return Some(n - 1);
        }
    }

    match stripped {
        "first" | "1st" => return Some(0),
        "second" | "2nd" => return (total >= 2).then_some(1),
        "third" | "3rd" => return (total >= 3).then_some(2),
        "fourth" | "4th" => return (total >= 4).then_some(3),
        "fifth" | "5th" => return (total >= 5).then_some(4),
        "sixth" | "6th" => return (total >= 6).then_some(5),
        "last" => return Some(total - 1),
        _ => {}
    }

    // Handle trailing ordinal inside short phrase like "the 2nd button"
    static ORD_RE: OnceLock<Regex> = OnceLock::new();
    if let Some(caps) = ORD_RE
        .get_or_init(|| Regex::new(r"\b(\d+)(?:st|nd|rd|th)\b").unwrap())
        .captures(&lower)
    {
        if let Ok(n) = caps[1].parse::<usize>() {
            if n >= 1 && n <= total {
                return Some(n - 1);
            }
        }
    }
    None
}

fn role_matches_keyword(role: &str, keyword: &str) -> bool {
    let r = role.to_ascii_lowercase();
    match keyword {
        "button" | "btn" => r == "button" || r == "splitbutton",
        "input" | "field" | "textbox" | "text" | "edit" | "box" => {
            r == "edit" || r == "document" || r == "combobox"
        }
        "search" => r == "edit" || r == "combobox" || r == "button",
        "link" | "hyperlink" | "url" => r == "hyperlink",
        "tab" => r == "tabitem",
        "checkbox" | "check" | "toggle" => r == "checkbox",
        "radio" => r == "radiobutton",
        "menu" | "menuitem" => r == "menuitem",
        "list" | "item" => r == "listitem" || r == "dataitem" || r == "treeitem",
        "dropdown" | "combo" | "combobox" => r == "combobox",
        _ => false,
    }
}

/// Resolves a user/model query against discovered UIA controls using 3 tiers:
/// 1. Exact ref_id or exact/substring match on scrubbed `name` / `automation_id`.
/// 2. Role keyword matching (`button`, `input`, `search`, `link`, `tab`, `checkbox`, ...).
/// 3. Ordinal references (`"first"`, `"second"`, `"1st"`, `"2nd"`, `"3rd"`, `"last"`, `"click 3"`).
pub fn resolve_control_fuzzy<'a>(controls: &'a [UiaControl], query: &str) -> Option<&'a UiaControl> {
    let q = query.trim();
    if q.is_empty() || controls.is_empty() {
        return None;
    }
    let ql = q.to_ascii_lowercase();

    // Tier 1a: Exact ref_id match
    if let Some(c) = controls.iter().find(|c| c.ref_id.eq_ignore_ascii_case(q)) {
        return Some(c);
    }

    // Tier 1b: Exact name or automation_id match
    if let Some(c) = controls.iter().find(|c| {
        (!c.name.is_empty() && c.name.eq_ignore_ascii_case(q))
            || (!c.automation_id.is_empty() && c.automation_id.eq_ignore_ascii_case(q))
    }) {
        return Some(c);
    }

    // Tier 3 (explicit pure numeric / ordinal like "click 3", "first", "last") before weak substring
    if let Some(idx) = parse_ordinal_index(&ql, controls.len()) {
        // Only short-circuit if the query isn't also naming a role
        let words: Vec<&str> = ql.split_whitespace().collect();
        if words.len() <= 2 && !words.iter().any(|w| role_matches_keyword("button", w) || role_matches_keyword("edit", w) || role_matches_keyword("hyperlink", w) || role_matches_keyword("tabitem", w) || role_matches_keyword("checkbox", w)) {
            return controls.get(idx);
        }
    }

    // Tier 1c: Substring match on name or automation_id (preferring enabled, shortest name)
    if let Some(c) = controls
        .iter()
        .filter(|c| {
            (!c.name.is_empty() && c.name.to_ascii_lowercase().contains(&ql))
                || (!c.automation_id.is_empty()
                    && c.automation_id.to_ascii_lowercase().contains(&ql))
        })
        .min_by_key(|c| (!c.is_enabled as usize, c.name.len()))
    {
        return Some(c);
    }

    // Tier 2: Role keyword (+ optional ordinal or extra keyword)
    let words: Vec<&str> = ql.split_whitespace().collect();
    let role_kw = words.iter().copied().find(|w| {
        matches!(
            *w,
            "button"
                | "btn"
                | "input"
                | "field"
                | "textbox"
                | "edit"
                | "search"
                | "link"
                | "hyperlink"
                | "tab"
                | "checkbox"
                | "check"
                | "toggle"
                | "radio"
                | "menu"
                | "menuitem"
                | "dropdown"
                | "combo"
                | "combobox"
        )
    });

    if let Some(rk) = role_kw {
        let role_matches: Vec<&UiaControl> = controls
            .iter()
            .filter(|c| {
                if rk == "search" {
                    let nl = c.name.to_ascii_lowercase();
                    let al = c.automation_id.to_ascii_lowercase();
                    role_matches_keyword(&c.role, rk)
                        && (nl.contains("search") || al.contains("search"))
                } else {
                    role_matches_keyword(&c.role, rk)
                }
            })
            .collect();

        if !role_matches.is_empty() {
            if let Some(ord) = parse_ordinal_index(&ql, role_matches.len()) {
                return role_matches.get(ord).copied();
            }
            return role_matches
                .iter()
                .copied()
                .find(|c| c.is_enabled)
                .or_else(|| role_matches.first().copied());
        }
    }

    // Tier 3 fallback: any ordinal anywhere in query
    parse_ordinal_index(&ql, controls.len()).and_then(|idx| controls.get(idx))
}

/// Formats up to `limit` controls into compact scrubbed prompt lines for the Vision loop.
pub fn format_controls_for_prompt(controls: &[UiaControl], limit: usize) -> String {
    let mut lines = Vec::new();
    for c in controls.iter().take(limit) {
        let label = if c.is_password {
            "[password]".to_string()
        } else if !c.name.is_empty() {
            c.name.clone()
        } else if !c.automation_id.is_empty() {
            format!("#{}", c.automation_id)
        } else {
            "(unnamed)".to_string()
        };
        lines.push(format!(
            "{} [{}] | {} | {} | ({},{})",
            c.ref_id, c.index, c.role, label, c.center_x, c.center_y
        ));
    }
    lines.join("\n")
}

// ============================================================================
// WINDOWS NATIVE UIA COM WORKER (dedicated MTA thread + 2s timeout)
// ============================================================================

#[cfg(target_os = "windows")]
mod win32_uia {
    use super::*;
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc;
    use windows::core::{Interface, BSTR};
    use windows::Win32::Foundation::{HWND as WinHWND, RECT};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationCacheRequest, IUIAutomationElement,
        IUIAutomationExpandCollapsePattern, IUIAutomationInvokePattern,
        IUIAutomationSelectionItemPattern, IUIAutomationTogglePattern,
        IUIAutomationValuePattern, UIA_AutomationIdPropertyId, UIA_BoundingRectanglePropertyId,
        UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId, UIA_ComboBoxControlTypeId,
        UIA_ControlTypePropertyId, UIA_DataItemControlTypeId, UIA_DocumentControlTypeId,
        UIA_EditControlTypeId, UIA_ExpandCollapsePatternId, UIA_GroupControlTypeId,
        UIA_HasKeyboardFocusPropertyId, UIA_HelpTextPropertyId, UIA_HyperlinkControlTypeId,
        UIA_ImageControlTypeId, UIA_InvokePatternId, UIA_IsEnabledPropertyId,
        UIA_IsPasswordPropertyId, UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId,
        UIA_NamePropertyId, UIA_NativeWindowHandlePropertyId, UIA_PaneControlTypeId,
        UIA_ProcessIdPropertyId, UIA_RadioButtonControlTypeId, UIA_SelectionItemPatternId,
        UIA_SliderControlTypeId, UIA_SpinnerControlTypeId, UIA_SplitButtonControlTypeId,
        UIA_TabItemControlTypeId, UIA_TextControlTypeId, UIA_TogglePatternId,
        UIA_TreeItemControlTypeId, UIA_ValuePatternId, UIA_WindowControlTypeId,
        UIA_CONTROLTYPE_ID,
    };

    const GWL_STYLE: i32 = -16;
    const ES_PASSWORD: i32 = 0x0020;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_CHAR: u32 = 0x0102;
    const MK_LBUTTON: usize = 0x0001;

    #[repr(C)]
    #[derive(Default, Copy, Clone)]
    struct FILETIME {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn GetWindowLongW(hwnd: isize, n_index: i32) -> i32;
        fn RealGetWindowClassW(hwnd: isize, psz_type: *mut u16, cch_type: u32) -> u32;
        fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
        fn ScreenToClient(hwnd: isize, lp_point: *mut POINT) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(desired_access: u32, inherit: i32, pid: u32) -> isize;
        fn CloseHandle(handle: isize) -> i32;
        fn GetProcessTimes(
            h_process: isize,
            creation: *mut FILETIME,
            exit: *mut FILETIME,
            kernel: *mut FILETIME,
            user: *mut FILETIME,
        ) -> i32;
    }

    #[repr(C)]
    #[derive(Default, Copy, Clone)]
    struct POINT {
        x: i32,
        y: i32,
    }

    static SCAN_SEQ: AtomicU64 = AtomicU64::new(1);

    pub fn bind_process(pid: u32) -> Option<TargetBinding> {
        if pid == 0 {
            return None;
        }
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h == 0 {
                return None;
            }
            let mut creation = FILETIME::default();
            let mut exit = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            let ok = GetProcessTimes(h, &mut creation, &mut exit, &mut kernel, &mut user);
            CloseHandle(h);
            if ok == 0 {
                return None;
            }
            let start_time = ((creation.dw_high_date_time as u64) << 32)
                | (creation.dw_low_date_time as u64);
            Some(TargetBinding { pid, start_time })
        }
    }

    pub fn verify_binding(expected: &TargetBinding) -> bool {
        match bind_process(expected.pid) {
            Some(curr) => curr.start_time == expected.start_time,
            None => false,
        }
    }

    fn is_win32_password_hwnd(hwnd: isize) -> bool {
        if hwnd == 0 {
            return false;
        }
        unsafe {
            let mut cls_buf = [0u16; 64];
            let len = RealGetWindowClassW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as u32);
            let cls = if len > 0 {
                String::from_utf16_lossy(&cls_buf[..len as usize]).to_ascii_lowercase()
            } else {
                String::new()
            };
            let style = GetWindowLongW(hwnd, GWL_STYLE);
            let is_edit = cls.contains("edit");
            is_edit && ((style & ES_PASSWORD) != 0)
        }
    }

    fn control_type_to_role(ct: UIA_CONTROLTYPE_ID) -> (&'static str, bool) {
        match ct {
            x if x == UIA_ButtonControlTypeId => ("button", true),
            x if x == UIA_SplitButtonControlTypeId => ("splitbutton", true),
            x if x == UIA_CheckBoxControlTypeId => ("checkbox", true),
            x if x == UIA_RadioButtonControlTypeId => ("radiobutton", true),
            x if x == UIA_ComboBoxControlTypeId => ("combobox", true),
            x if x == UIA_EditControlTypeId => ("edit", true),
            x if x == UIA_HyperlinkControlTypeId => ("hyperlink", true),
            x if x == UIA_ListItemControlTypeId => ("listitem", true),
            x if x == UIA_MenuItemControlTypeId => ("menuitem", true),
            x if x == UIA_TabItemControlTypeId => ("tabitem", true),
            x if x == UIA_TreeItemControlTypeId => ("treeitem", true),
            x if x == UIA_DataItemControlTypeId => ("dataitem", true),
            x if x == UIA_SliderControlTypeId => ("slider", true),
            x if x == UIA_SpinnerControlTypeId => ("spinner", true),
            x if x == UIA_DocumentControlTypeId => ("document", false),
            x if x == UIA_ImageControlTypeId => ("image", false),
            x if x == UIA_TextControlTypeId => ("text", false),
            x if x == UIA_GroupControlTypeId => ("group", false),
            x if x == UIA_PaneControlTypeId => ("pane", false),
            x if x == UIA_WindowControlTypeId => ("window", false),
            _ => ("control", false),
        }
    }

    fn rects_heavily_overlap(a: &UiaControl, b: &UiaControl) -> bool {
        let ax2 = a.x.saturating_add(a.width);
        let ay2 = a.y.saturating_add(a.height);
        let bx2 = b.x.saturating_add(b.width);
        let by2 = b.y.saturating_add(b.height);
        let ix = (ax2.min(bx2) - a.x.max(b.x)).max(0) as i64;
        let iy = (ay2.min(by2) - a.y.max(b.y)).max(0) as i64;
        let inter = ix * iy;
        if inter <= 0 {
            return false;
        }
        let area_a = (a.width.max(1) as i64) * (a.height.max(1) as i64);
        let area_b = (b.width.max(1) as i64) * (b.height.max(1) as i64);
        let min_area = area_a.min(area_b);
        inter * 100 >= min_area * 85
    }

    struct StoredElement {
        element: IUIAutomationElement,
        control: UiaControl,
        scan_tag: u64,
    }

    enum WorkerCmd {
        List {
            hwnd: Option<isize>,
            max_controls: usize,
            reply: mpsc::Sender<Result<Vec<UiaControl>, String>>,
        },
        Act {
            ref_id: String,
            action: String,
            value: Option<String>,
            reply: mpsc::Sender<Result<String, String>>,
        },
    }

    fn worker_tx() -> Result<std::sync::MutexGuard<'static, mpsc::Sender<WorkerCmd>>, String> {
        use std::sync::Mutex;
        static TX: OnceLock<Result<Mutex<mpsc::Sender<WorkerCmd>>, String>> = OnceLock::new();
        let res = TX.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<WorkerCmd>();
            std::thread::Builder::new()
                .name("joren-uia-mta".to_string())
                .spawn(move || unsafe {
                    run_mta_worker(rx);
                })
                .map_err(|e| format!("Failed to spawn UIA MTA worker: {}", e))?;
            Ok(Mutex::new(tx))
        });
        match res {
            Ok(m) => m.lock().map_err(|e| format!("UIA worker mutex poisoned: {}", e)),
            Err(e) => Err(e.clone()),
        }
    }

    unsafe fn build_cache_request(auto: &IUIAutomation) -> Result<IUIAutomationCacheRequest, String> {
        let req = auto
            .CreateCacheRequest()
            .map_err(|e| format!("CreateCacheRequest failed: {}", e))?;
        let props = [
            UIA_BoundingRectanglePropertyId, // 30001
            UIA_ProcessIdPropertyId,         // 30002
            UIA_ControlTypePropertyId,       // 30003
            UIA_NamePropertyId,              // 30005
            UIA_HasKeyboardFocusPropertyId,  // 30008
            UIA_IsEnabledPropertyId,         // 30010
            UIA_AutomationIdPropertyId,      // 30011
            UIA_HelpTextPropertyId,          // 30013
            UIA_IsPasswordPropertyId,        // 30019
            UIA_NativeWindowHandlePropertyId,// 30020
        ];
        for prop in props {
            let _ = req.AddProperty(prop);
        }
        // Explicitly NEVER add ValuePattern.Value (30045)
        Ok(req)
    }

    unsafe fn run_mta_worker(rx: mpsc::Receiver<WorkerCmd>) {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let auto: Option<IUIAutomation> =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok();
        let mut cache: HashMap<String, StoredElement> = HashMap::new();

        while let Ok(cmd) = rx.recv() {
            let Some(ref automation) = auto else {
                match cmd {
                    WorkerCmd::List { reply, .. } => {
                        let _ = reply.send(Err("CUIAutomation COM initialization failed".to_string()));
                    }
                    WorkerCmd::Act { reply, .. } => {
                        let _ = reply.send(Err("CUIAutomation COM initialization failed".to_string()));
                    }
                }
                continue;
            };

            match cmd {
                WorkerCmd::List {
                    hwnd,
                    max_controls,
                    reply,
                } => {
                    let result = scan_window(automation, hwnd, max_controls, &mut cache);
                    let _ = reply.send(result);
                }
                WorkerCmd::Act {
                    ref_id,
                    action,
                    value,
                    reply,
                } => {
                    let result = act_on_cached(&cache, &ref_id, &action, value.as_deref());
                    let _ = reply.send(result);
                }
            }
        }

        cache.clear();
        CoUninitialize();
    }

    unsafe fn scan_window(
        automation: &IUIAutomation,
        hwnd_opt: Option<isize>,
        max_controls: usize,
        store: &mut HashMap<String, StoredElement>,
    ) -> Result<Vec<UiaControl>, String> {
        let target_hwnd = hwnd_opt.unwrap_or_else(|| GetForegroundWindow());
        if target_hwnd == 0 {
            return Ok(Vec::new());
        }

        let mut root_pid = 0u32;
        GetWindowThreadProcessId(target_hwnd, &mut root_pid);
        let root_owner = bind_process(root_pid);

        let cache_req = build_cache_request(automation)?;
        let root = automation
            .ElementFromHandleBuildCache(WinHWND(target_hwnd as *mut c_void), &cache_req)
            .map_err(|e| format!("ElementFromHandleBuildCache failed: {}", e))?;

        let walker = automation
            .ControlViewWalker()
            .map_err(|e| format!("ControlViewWalker failed: {}", e))?;

        let scan_tag = SCAN_SEQ.fetch_add(1, Ordering::Relaxed);
        let capped = max_controls.clamp(1, MAX_SCAN_CONTROLS);

        let mut controls: Vec<UiaControl> = Vec::new();
        let mut new_store: HashMap<String, StoredElement> = HashMap::new();
        let mut visited = 0usize;

        // Iterative DFS stack: (element, depth)
        let mut stack: Vec<(IUIAutomationElement, usize)> = vec![(root, 0)];

        while let Some((el, depth)) = stack.pop() {
            if visited >= MAX_NODES || controls.len() >= capped {
                break;
            }
            visited += 1;

            if depth > 0 {
                let rect: RECT = el.CachedBoundingRectangle().unwrap_or(RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                });
                let width = rect.right - rect.left;
                let height = rect.bottom - rect.top;

                if width >= 8 && height >= 8 && width <= 4000 && height <= 4000 {
                    let ct = el.CachedControlType().unwrap_or(UIA_CONTROLTYPE_ID(0));
                    let (role, is_clickable) = control_type_to_role(ct);
                    if is_clickable {
                        let native_hwnd = el
                            .CachedNativeWindowHandle()
                            .map(|h| h.0 as isize)
                            .unwrap_or(0);
                        let uia_pwd = el
                            .CachedIsPassword()
                            .map(|b| b.as_bool())
                            .unwrap_or(false);
                        let win32_pwd = is_win32_password_hwnd(native_hwnd);
                        let is_password = uia_pwd || win32_pwd;

                        let raw_name = if is_password {
                            String::new()
                        } else {
                            el.CachedName().map(|b| b.to_string()).unwrap_or_default()
                        };
                        let raw_auto_id = el
                            .CachedAutomationId()
                            .map(|b| b.to_string())
                            .unwrap_or_default();
                        let name = clean_name(&raw_name);
                        let automation_id = clean_name(&raw_auto_id);

                        let is_enabled = el
                            .CachedIsEnabled()
                            .map(|b| b.as_bool())
                            .unwrap_or(true);
                        let pid = el
                            .CachedProcessId()
                            .map(|p| p.max(0) as u32)
                            .unwrap_or(root_pid);
                        let owner = if pid == root_pid {
                            root_owner
                        } else {
                            bind_process(pid)
                        };

                        let idx = (controls.len() + 1) as u32;
                        let ref_id = format!("c{:x}-{}", scan_tag, idx);
                        let candidate = UiaControl {
                            ref_id: ref_id.clone(),
                            index: idx,
                            role: role.to_string(),
                            name,
                            automation_id,
                            x: rect.left,
                            y: rect.top,
                            width,
                            height,
                            center_x: rect.left + width / 2,
                            center_y: rect.top + height / 2,
                            is_enabled,
                            is_password,
                            hwnd: if native_hwnd != 0 {
                                native_hwnd as u64
                            } else {
                                target_hwnd as u64
                            },
                            owner,
                        };

                        let overlaps = controls
                            .iter()
                            .any(|existing| rects_heavily_overlap(existing, &candidate));
                        if !overlaps {
                            new_store.insert(
                                ref_id,
                                StoredElement {
                                    element: el.clone(),
                                    control: candidate.clone(),
                                    scan_tag,
                                },
                            );
                            controls.push(candidate);
                        }
                    }
                }
            }

            if depth < MAX_DEPTH {
                if let Ok(first) = walker.GetFirstChildElementBuildCache(&el, &cache_req) {
                    let mut children = Vec::new();
                    let mut curr = Some(first);
                    let mut sib_count = 0usize;
                    while let Some(child) = curr {
                        sib_count += 1;
                        if sib_count > 120 {
                            break;
                        }
                        let next = walker.GetNextSiblingElementBuildCache(&child, &cache_req).ok();
                        children.push(child);
                        curr = next;
                    }
                    for child in children.into_iter().rev() {
                        stack.push((child, depth + 1));
                    }
                }
            }
        }

        // Preserve previously scanned cached ref_ids so joren_observe refs stay valid
        // across interleaved scans, while bounding retention to recent scans.
        store.extend(new_store);
        store.retain(|_, v| v.scan_tag.saturating_add(16) >= scan_tag);
        Ok(controls)
    }

    unsafe fn post_message_click(hwnd: isize, screen_x: i32, screen_y: i32) -> Result<String, String> {
        if hwnd == 0 {
            return Err("No valid HWND for PostMessageW fallback".to_string());
        }
        let mut pt = POINT {
            x: screen_x,
            y: screen_y,
        };
        let _ = ScreenToClient(hwnd, &mut pt);
        let lparam = (((pt.y & 0xFFFF) << 16) | (pt.x & 0xFFFF)) as isize;
        let ok_down = PostMessageW(hwnd, WM_LBUTTONDOWN, MK_LBUTTON, lparam);
        let ok_up = PostMessageW(hwnd, WM_LBUTTONUP, 0, lparam);
        if ok_down != 0 && ok_up != 0 {
            Ok(format!("PostMessageW click dispatched to HWND 0x{:x}", hwnd))
        } else {
            Err(format!("PostMessageW click failed for HWND 0x{:x}", hwnd))
        }
    }

    unsafe fn post_message_type(hwnd: isize, text: &str) -> Result<String, String> {
        if hwnd == 0 {
            return Err("No valid HWND for PostMessageW typing".to_string());
        }
        for unit in text.encode_utf16() {
            if PostMessageW(hwnd, WM_CHAR, unit as usize, 0) == 0 {
                return Err(format!("PostMessageW(WM_CHAR) failed for HWND 0x{:x}", hwnd));
            }
        }
        Ok(format!("PostMessageW typed {} UTF-16 units", text.encode_utf16().count()))
    }

    unsafe fn act_on_cached(
        store: &HashMap<String, StoredElement>,
        ref_id: &str,
        action: &str,
        value: Option<&str>,
    ) -> Result<String, String> {
        let entry = store
            .get(ref_id)
            .ok_or_else(|| format!("Control '{}' not found in UIA cache (rescan first)", ref_id))?;

        // Guard against PID reuse before ANY interaction
        if let Some(ref owner) = entry.control.owner {
            if !verify_binding(owner) {
                return Err(format!(
                    "TargetBinding mismatch for '{}' (process {} exited or reused)",
                    ref_id, owner.pid
                ));
            }
        }

        // Dual password guard — refuse completely!
        if entry.control.is_password || is_win32_password_hwnd(entry.control.hwnd as isize) {
            return Err(format!(
                "Refused UIA action '{}' on password field '{}'",
                action, ref_id
            ));
        }

        let el = &entry.element;
        match action.trim().to_ascii_lowercase().as_str() {
            "invoke" | "click" => {
                if let Ok(unk) = el.GetCurrentPattern(UIA_InvokePatternId) {
                    if let Ok(pat) = unk.cast::<IUIAutomationInvokePattern>() {
                        pat.Invoke()
                            .map_err(|e| format!("UIA Invoke failed: {}", e))?;
                        return Ok(format!("Invoked '{}' in background", ref_id));
                    }
                }
                post_message_click(
                    entry.control.hwnd as isize,
                    entry.control.center_x,
                    entry.control.center_y,
                )
            }
            "toggle" => {
                let unk = el
                    .GetCurrentPattern(UIA_TogglePatternId)
                    .map_err(|e| format!("TogglePattern unavailable: {}", e))?;
                let pat: IUIAutomationTogglePattern = unk
                    .cast()
                    .map_err(|e| format!("Cast TogglePattern failed: {}", e))?;
                pat.Toggle()
                    .map_err(|e| format!("UIA Toggle failed: {}", e))?;
                Ok(format!("Toggled '{}' in background", ref_id))
            }
            "select" => {
                let unk = el
                    .GetCurrentPattern(UIA_SelectionItemPatternId)
                    .map_err(|e| format!("SelectionItemPattern unavailable: {}", e))?;
                let pat: IUIAutomationSelectionItemPattern = unk
                    .cast()
                    .map_err(|e| format!("Cast SelectionItemPattern failed: {}", e))?;
                pat.Select()
                    .map_err(|e| format!("UIA Select failed: {}", e))?;
                Ok(format!("Selected '{}' in background", ref_id))
            }
            "expand" => {
                let unk = el
                    .GetCurrentPattern(UIA_ExpandCollapsePatternId)
                    .map_err(|e| format!("ExpandCollapsePattern unavailable: {}", e))?;
                let pat: IUIAutomationExpandCollapsePattern = unk
                    .cast()
                    .map_err(|e| format!("Cast ExpandCollapsePattern failed: {}", e))?;
                pat.Expand()
                    .map_err(|e| format!("UIA Expand failed: {}", e))?;
                Ok(format!("Expanded '{}' in background", ref_id))
            }
            "set_value" | "type" => {
                let val = value.ok_or_else(|| "set_value requires a value string".to_string())?;
                if let Ok(unk) = el.GetCurrentPattern(UIA_ValuePatternId) {
                    if let Ok(pat) = unk.cast::<IUIAutomationValuePattern>() {
                        let read_only = pat
                            .CurrentIsReadOnly()
                            .map(|b| b.as_bool())
                            .unwrap_or(false);
                        if read_only {
                            return Err(format!("Control '{}' is read-only", ref_id));
                        }
                        let bstr = BSTR::from(val);
                        pat.SetValue(&bstr)
                            .map_err(|e| format!("UIA SetValue failed: {}", e))?;
                        return Ok(format!("Set value on '{}' in background", ref_id));
                    }
                }
                post_message_type(entry.control.hwnd as isize, val)
            }
            "focus" => {
                el.SetFocus()
                    .map_err(|e| format!("UIA SetFocus failed: {}", e))?;
                Ok(format!("Focused '{}' in background", ref_id))
            }
            other => Err(format!("Unsupported UIA action '{}'", other)),
        }
    }

    pub fn list_controls(hwnd: Option<isize>, max_controls: usize) -> Result<Vec<UiaControl>, String> {
        let tx = worker_tx()?;
        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(WorkerCmd::List {
            hwnd,
            max_controls,
            reply: reply_tx,
        })
        .map_err(|e| format!("UIA worker send failed: {}", e))?;
        reply_rx
            .recv_timeout(std::time::Duration::from_millis(UIA_TIMEOUT_MS))
            .map_err(|_| format!("UIA scan timed out after {}ms", UIA_TIMEOUT_MS))?
    }

    pub fn act_control(ref_id: &str, action: &str, value: Option<&str>) -> Result<String, String> {
        let tx = worker_tx()?;
        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(WorkerCmd::Act {
            ref_id: ref_id.to_string(),
            action: action.to_string(),
            value: value.map(|s| s.to_string()),
            reply: reply_tx,
        })
        .map_err(|e| format!("UIA worker send failed: {}", e))?;
        reply_rx
            .recv_timeout(std::time::Duration::from_millis(UIA_TIMEOUT_MS))
            .map_err(|_| format!("UIA action timed out after {}ms", UIA_TIMEOUT_MS))?
    }
}

// ============================================================================
// PUBLIC API
// ============================================================================

/// Scans the target (or foreground) window via native Windows UIA COM with a 2s timeout.
pub fn uia_list_controls(hwnd: Option<isize>, max_controls: usize) -> Result<Vec<UiaControl>, String> {
    #[cfg(target_os = "windows")]
    {
        win32_uia::list_controls(hwnd, max_controls)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hwnd, max_controls);
        Ok(Vec::new())
    }
}

/// Performs a background UIA action (`invoke`, `toggle`, `select`, `expand`, `set_value`, `focus`)
/// on a previously discovered control without moving the user's cursor.
pub fn uia_act_control(ref_id: &str, action: &str, value: Option<&str>) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        win32_uia::act_control(ref_id, action, value)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (ref_id, action, value);
        Err("Windows UIA is only available on Windows".to_string())
    }
}

// ============================================================================
// UNIT TESTS
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_controls() -> Vec<UiaControl> {
        vec![
            UiaControl {
                ref_id: "c1-1".to_string(),
                index: 1,
                role: "edit".to_string(),
                name: "Search the web".to_string(),
                automation_id: "searchBox".to_string(),
                x: 100,
                y: 50,
                width: 300,
                height: 32,
                center_x: 250,
                center_y: 66,
                is_enabled: true,
                is_password: false,
                hwnd: 1,
                owner: None,
            },
            UiaControl {
                ref_id: "c1-2".to_string(),
                index: 2,
                role: "button".to_string(),
                name: "Submit".to_string(),
                automation_id: "btnSubmit".to_string(),
                x: 410,
                y: 50,
                width: 80,
                height: 32,
                center_x: 450,
                center_y: 66,
                is_enabled: true,
                is_password: false,
                hwnd: 1,
                owner: None,
            },
            UiaControl {
                ref_id: "c1-3".to_string(),
                index: 3,
                role: "button".to_string(),
                name: "Cancel".to_string(),
                automation_id: "btnCancel".to_string(),
                x: 500,
                y: 50,
                width: 80,
                height: 32,
                center_x: 540,
                center_y: 66,
                is_enabled: true,
                is_password: false,
                hwnd: 1,
                owner: None,
            },
            UiaControl {
                ref_id: "c1-4".to_string(),
                index: 4,
                role: "hyperlink".to_string(),
                name: "Learn more".to_string(),
                automation_id: "".to_string(),
                x: 100,
                y: 120,
                width: 120,
                height: 20,
                center_x: 160,
                center_y: 130,
                is_enabled: true,
                is_password: false,
                hwnd: 1,
                owner: None,
            },
        ]
    }

    #[test]
    fn test_clean_name_scrubs_secrets() {
        assert!(!clean_name("Key sk-1234567890abcdef").contains("sk-1234567890"));
        assert!(!clean_name("ghp_abcdefghijklmno").contains("ghp_"));
        assert!(!clean_name("Bearer eyJhbGciOiJIUzI1NiJ9.abc").contains("eyJhbGci"));
        assert!(!clean_name("gsk_abcdef123456").contains("gsk_"));
        assert!(!clean_name("hf_abcdef123456").contains("hf_"));
        assert!(!clean_name("AIzaSyD1234567890").contains("AIzaSyD"));
        assert!(!clean_name("tvly-1234567890").contains("tvly-"));
        assert!(!clean_name("Contact alice@example.com now").contains("alice@example.com"));
        assert!(!clean_name("Open https://secret.example.com/tok?x=1").contains("secret.example.com"));
        assert!(!clean_name("password=MySuperSecret1!").contains("MySuperSecret1"));
        assert!(!clean_name("OTP: 482910").contains("482910"));
        assert!(!clean_name("tok ABCDEFGHIJKLMNOPQRSTUVWXYZ012345").contains("ABCDEFGHIJKLMNOPQRSTUVWXYZ"));
        assert_eq!(clean_name("  Save   Changes  "), "Save Changes");
    }

    #[test]
    fn test_resolve_control_fuzzy_3_tiers() {
        let ctrls = sample_controls();

        // Tier 1: exact ref_id, name, automation_id, substring
        assert_eq!(resolve_control_fuzzy(&ctrls, "c1-2").unwrap().name, "Submit");
        assert_eq!(resolve_control_fuzzy(&ctrls, "submit").unwrap().ref_id, "c1-2");
        assert_eq!(resolve_control_fuzzy(&ctrls, "btnCancel").unwrap().ref_id, "c1-3");
        assert_eq!(resolve_control_fuzzy(&ctrls, "learn").unwrap().ref_id, "c1-4");

        // Tier 2: role keywords
        assert_eq!(resolve_control_fuzzy(&ctrls, "search").unwrap().ref_id, "c1-1");
        assert_eq!(resolve_control_fuzzy(&ctrls, "link").unwrap().ref_id, "c1-4");
        assert_eq!(resolve_control_fuzzy(&ctrls, "2nd button").unwrap().ref_id, "c1-3");

        // Tier 3: ordinals
        assert_eq!(resolve_control_fuzzy(&ctrls, "first").unwrap().ref_id, "c1-1");
        assert_eq!(resolve_control_fuzzy(&ctrls, "second").unwrap().ref_id, "c1-2");
        assert_eq!(resolve_control_fuzzy(&ctrls, "3rd").unwrap().ref_id, "c1-3");
        assert_eq!(resolve_control_fuzzy(&ctrls, "last").unwrap().ref_id, "c1-4");
        assert_eq!(resolve_control_fuzzy(&ctrls, "click 3").unwrap().ref_id, "c1-3");
    }

    #[test]
    fn test_format_controls_for_prompt_redacts_password() {
        let mut ctrls = sample_controls();
        ctrls.push(UiaControl {
            ref_id: "c1-5".to_string(),
            index: 5,
            role: "edit".to_string(),
            name: "ShouldNeverShow".to_string(),
            automation_id: "pwd".to_string(),
            x: 0,
            y: 0,
            width: 100,
            height: 24,
            center_x: 50,
            center_y: 12,
            is_enabled: true,
            is_password: true,
            hwnd: 1,
            owner: None,
        });
        let formatted = format_controls_for_prompt(&ctrls, 10);
        assert!(formatted.contains("[password]"));
        assert!(!formatted.contains("ShouldNeverShow"));
    }
}
