//! Real CEF browsers for user and AI tabs.
//! The main `joren://app` browser is never registered here, so show/hide
//! cannot blank the React shell.

use super::api::{cef_string_from_str, cef_string_userfree_to_string_and_free, get_cef_api};
use super::types::*;
use super::{host_hwnd, log_startup, JorenCefClient};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::os::raw::c_int;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TabGroupRec {
    pub id: String,
    pub profile_id: String,
    pub name: String,
    pub color: String,
    pub is_collapsed: bool,
    pub position: i32,
    pub created_at: i64,
    pub updated_at: i64,
    pub tab_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InternalRoute {
    NewTab,
    History,
    Bookmarks,
    Downloads,
    Settings,
    Profiles,
    Privacy,
}

fn is_forbidden_url_scheme(url: &str) -> Option<&'static str> {
    let lower = url.trim().to_ascii_lowercase();
    if lower.starts_with("joren://") || lower.starts_with("edith://") {
        Some("Access to privileged or unlisted internal route is forbidden")
    } else if lower.starts_with("javascript:")
        || lower.starts_with("vbscript:")
        || lower.starts_with("data:")
        || lower.starts_with("file:")
    {
        Some("Forbidden URL scheme")
    } else {
        None
    }
}

fn next_tab_id() -> String {
    static TAB_ID_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let seq = TAB_ID_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("tab_{}_{}", now_ms(), seq)
}

fn js_string_literal(s: &str) -> String {
    serde_json::to_string(s)
        .unwrap_or_else(|_| "\"\"".to_string())
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn match_allowed_internal_route(url: &str) -> Option<InternalRoute> {
    let trimmed = url.trim().trim_end_matches('/').to_ascii_lowercase();
    let norm = if let Some(stripped) = trimmed.strip_prefix("edith://") {
        format!("joren://{}", stripped)
    } else {
        trimmed
    };
    match norm.as_str() {
        "joren://newtab" | "about:blank" => Some(InternalRoute::NewTab),
        "joren://history" => Some(InternalRoute::History),
        "joren://bookmarks" => Some(InternalRoute::Bookmarks),
        "joren://downloads" => Some(InternalRoute::Downloads),
        "joren://settings" => Some(InternalRoute::Settings),
        "joren://profiles" => Some(InternalRoute::Profiles),
        "joren://privacy" => Some(InternalRoute::Privacy),
        _ => None,
    }
}

pub fn is_allowed_internal_url(url: &str) -> bool {
    match_allowed_internal_route(url).is_some()
}

struct TabRec {
    id: String,
    url: String,
    title: String,
    browser: usize,
    browser_id: i32,
    hwnd: isize,
    created_at: i64,
    profile_id: String,
    bounds: cef_rect_t,
    is_pinned: bool,
    group_id: Option<String>,
    zoom_level: f64,
    is_internal: bool,
    is_pending_creation: bool,
    is_loading: bool,
    can_go_back: bool,
    can_go_forward: bool,
    history_stack: Vec<String>,
    history_index: usize,
}

struct TabState {
    tabs: Vec<TabRec>,
    closing_tabs: Vec<TabRec>,
    active_id: Option<String>,
    visible: bool,
    pending: VecDeque<String>,
    groups: Vec<TabGroupRec>,
    closed_history: VecDeque<(String, String)>,
}

fn state() -> &'static Mutex<TabState> {
    static STATE: OnceLock<Mutex<TabState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(TabState {
            tabs: Vec::new(),
            closing_tabs: Vec::new(),
            active_id: None,
            visible: false,
            pending: VecDeque::new(),
            groups: Vec::new(),
            closed_history: VecDeque::new(),
        })
    })
}

static UI_THREAD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static UI_QUEUE: Mutex<Vec<Box<dyn FnOnce() + Send>>> = Mutex::new(Vec::new());

pub const WM_JOREN_EXEC: u32 = 0x8007;

pub fn set_ui_thread() {
    #[cfg(target_os = "windows")]
    {
        let id = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
        UI_THREAD.store(id, std::sync::atomic::Ordering::SeqCst);
    }
}

fn on_ui_thread() -> bool {
    #[cfg(target_os = "windows")]
    {
        let ui = UI_THREAD.load(std::sync::atomic::Ordering::SeqCst);
        if ui == 0 {
            return false;
        }
        let current = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
        return current == ui;
    }
    #[cfg(not(target_os = "windows"))]
    false
}

pub fn drain_ui_queue() {
    let jobs: Vec<_> = std::mem::take(&mut *UI_QUEUE.lock().unwrap());
    for job in jobs {
        job();
    }
}

fn post_ui(job: Box<dyn FnOnce() + Send>) {
    UI_QUEUE.lock().unwrap().push(job);
    #[cfg(target_os = "windows")]
    unsafe {
        let hwnd = host_hwnd();
        if hwnd != 0 {
            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                hwnd as *mut _,
                WM_JOREN_EXEC,
                0,
                0,
            );
        }
    }
}

fn run_on_ui<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    if on_ui_thread() {
        return Ok(f());
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    post_ui(Box::new(move || {
        let _ = tx.send(f());
    }));
    rx.recv_timeout(std::time::Duration::from_secs(12))
        .map_err(|_| "Timed out waiting for the CEF UI thread".to_string())
}

pub fn post_ui_or_run(f: impl FnOnce() + Send + 'static) {
    if on_ui_thread() {
        f();
    } else {
        post_ui(Box::new(f));
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn tab_nav_caps(browser_ptr: usize) -> (bool, bool, bool) {
    if browser_ptr == 0 {
        return (false, false, false);
    }
    unsafe {
        let b = browser_ptr as *mut _cef_browser_t;
        let can_back = (*b).can_go_back.map(|f| f(b) != 0).unwrap_or(false);
        let can_fwd = (*b).can_go_forward.map(|f| f(b) != 0).unwrap_or(false);
        let is_loading = (*b).is_loading.map(|f| f(b) != 0).unwrap_or(false);
        (can_back, can_fwd, is_loading)
    }
}

fn tab_json(tab: &TabRec, active: bool, visible: bool) -> serde_json::Value {
    let (cef_back, cef_fwd, cef_loading) = if tab.browser != 0 {
        tab_nav_caps(tab.browser)
    } else {
        (false, false, tab.is_pending_creation)
    };
    let stack_back = tab.history_index > 0;
    let stack_fwd = tab.history_index + 1 < tab.history_stack.len();
    let can_back = if tab.is_internal { stack_back } else { cef_back || stack_back || tab.can_go_back };
    let can_fwd = if tab.is_internal { stack_fwd } else { cef_fwd || stack_fwd || tab.can_go_forward };
    serde_json::json!({
        "id": tab.id,
        "label": format!("joren_tab_{}", tab.id),
        "url": tab.url,
        "title": if tab.title.is_empty() { "New Tab" } else { tab.title.as_str() },
        "is_active": active,
        "is_loading": cef_loading || tab.is_loading || tab.is_pending_creation,
        "can_go_back": can_back,
        "can_go_forward": can_fwd,
        "created_at": tab.created_at,
        "profile_id": tab.profile_id,
        "is_pinned": tab.is_pinned,
        "group_id": tab.group_id,
        "zoom_level": tab.zoom_level,
        "is_visible": visible,
        "is_internal": tab.is_internal,
    })
}

fn emit_browser_state_snapshot() {
    if let Ok(snapshot) = get_state() {
        if let Ok(payload) = serde_json::to_string(&snapshot) {
            super::dispatch_event_to_browser("browser-state-updated", &payload);
        }
    }
}

fn bounds_from(value: Option<&serde_json::Value>) -> cef_rect_t {
    let mut rect = cef_rect_t { x: 0, y: 0, width: 0, height: 0 };
    if let Some(v) = value {
        rect.x = v.get("x").and_then(|n| n.as_f64()).unwrap_or(0.0) as i32;
        rect.y = v.get("y").and_then(|n| n.as_f64()).unwrap_or(0.0) as i32;
        rect.width = v.get("width").and_then(|n| n.as_f64()).unwrap_or(0.0) as i32;
        rect.height = v.get("height").and_then(|n| n.as_f64()).unwrap_or(0.0) as i32;
    }
    rect
}

#[cfg(target_os = "windows")]
unsafe fn get_window_dpi(hwnd: isize) -> u32 {
    if hwnd == 0 {
        return 96;
    }
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    let user32 = GetModuleHandleA(b"user32.dll\0".as_ptr());
    if !user32.is_null() {
        let proc = GetProcAddress(user32, b"GetDpiForWindow\0".as_ptr());
        if let Some(proc) = proc {
            let func: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(proc);
            let dpi = func(hwnd as *mut c_void);
            if dpi > 0 {
                return dpi;
            }
        }
    }
    96
}

#[cfg(target_os = "windows")]
fn place_hwnd(hwnd: isize, bounds: cef_rect_t, show: bool) {
    if hwnd == 0 || bounds.width <= 0 || bounds.height <= 0 {
        if hwnd != 0 && !show {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(
                    hwnd as *mut _,
                    windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE,
                );
            }
        }
        return;
    }
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, ShowWindow, HWND_TOP, SWP_NOACTIVATE, SW_HIDE, SW_SHOWNOACTIVATE,
        };
        let host = host_hwnd();
        let scale = if host != 0 {
            let dpi = get_window_dpi(host);
            dpi as f64 / 96.0
        } else {
            1.0
        };

        let phys_x = (bounds.x as f64 * scale).round() as i32;
        let phys_y = (bounds.y as f64 * scale).round() as i32;
        let phys_w = (bounds.width as f64 * scale).round() as i32;
        let phys_h = (bounds.height as f64 * scale).round() as i32;

        SetWindowPos(
            hwnd as *mut _,
            HWND_TOP,
            phys_x,
            phys_y,
            phys_w,
            phys_h,
            SWP_NOACTIVATE,
        );
        ShowWindow(hwnd as *mut _, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}

#[cfg(not(target_os = "windows"))]
fn place_hwnd(_hwnd: isize, _bounds: cef_rect_t, _show: bool) {}

unsafe fn retain_browser(browser: *mut _cef_browser_t) {
    if browser.is_null() {
        return;
    }
    if let Some(add_ref) = (*browser).base.add_ref {
        add_ref(&mut (*browser).base);
    }
}

unsafe fn release_browser(ptr: usize) {
    if ptr == 0 {
        return;
    }
    let browser = ptr as *mut _cef_browser_t;
    if let Some(release) = (*browser).base.release {
        release(&mut (*browser).base);
    }
}

unsafe fn browser_url(browser: *mut _cef_browser_t) -> String {
    if browser.is_null() {
        return String::new();
    }
    let get_frame = match (*browser).get_main_frame {
        Some(f) => f,
        None => return String::new(),
    };
    let frame = get_frame(browser);
    if frame.is_null() {
        return String::new();
    }
    let url = if let Some(get_url) = (*frame).get_url {
        let raw = get_url(frame);
        cef_string_userfree_to_string_and_free(raw)
    } else {
        String::new()
    };
    if let Some(release) = (*frame).base.release {
        release(&mut (*frame).base);
    }
    url
}

unsafe fn load_url(browser: *mut _cef_browser_t, url: &str) {
    if browser.is_null() {
        return;
    }
    let Some(get_frame) = (*browser).get_main_frame else { return };
    let frame = get_frame(browser);
    if frame.is_null() {
        return;
    }
    if let Some(load) = (*frame).load_url {
        let cef_url = cef_string_from_str(url);
        load(frame, &cef_url);
    }
    if let Some(release) = (*frame).base.release {
        release(&mut (*frame).base);
    }
}

unsafe fn call_nav(browser: *mut _cef_browser_t, which: &str) {
    if browser.is_null() {
        return;
    }
    match which {
        "back" => {
            if let Some(f) = (*browser).go_back {
                f(browser);
            }
        }
        "forward" => {
            if let Some(f) = (*browser).go_forward {
                f(browser);
            }
        }
        "reload" => {
            if let Some(f) = (*browser).reload {
                f(browser);
            }
        }
        _ => {}
    }
}

unsafe fn exec_js(browser: *mut _cef_browser_t, script: &str) -> Result<(), String> {
    if browser.is_null() {
        return Err("Browser is not created yet".to_string());
    }
    let Some(get_frame) = (*browser).get_main_frame else {
        return Err("Browser has no main frame".to_string());
    };
    let frame = get_frame(browser);
    if frame.is_null() {
        return Err("Main frame is null".to_string());
    }
    let result = if let Some(exec) = (*frame).execute_java_script {
        let code = cef_string_from_str(script);
        let origin = cef_string_from_str("joren://app/tab-action");
        exec(frame, &code, &origin, 0);
        Ok(())
    } else {
        Err("execute_java_script is unavailable".to_string())
    };
    if let Some(release) = (*frame).base.release {
        release(&mut (*frame).base);
    }
    result
}

pub fn extract_title_from_url(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed == "about:blank" || trimmed == "joren://newtab" {
        return Some("New Tab".to_string());
    }
    if trimmed.starts_with("data:text/html") {
        if let Some(start) = trimmed.find("<title>") {
            let rest = &trimmed[start + 7..];
            if let Some(end) = rest.find("</title>") {
                return Some(rest[..end].to_string());
            }
        }
        return None;
    }
    if let Some(stripped) = trimmed.strip_prefix("http://").or_else(|| trimmed.strip_prefix("https://")) {
        let no_query = stripped.split(&['?', '#'][..]).next().unwrap_or(stripped).trim_end_matches('/');
        if let Some(last_seg) = no_query.rsplit('/').next().filter(|s| !s.is_empty() && no_query.contains('/')) {
            return Some(last_seg.to_string());
        }
        if !no_query.is_empty() {
            return Some(no_query.to_string());
        }
    }
    None
}

unsafe fn find_tab_idx_by_browser(tabs: &[TabRec], browser: *mut _cef_browser_t) -> Option<usize> {
    let bid = super::browser_identifier(browser);
    if bid != -1 {
        if let Some(pos) = tabs.iter().position(|t| t.browser_id == bid) {
            return Some(pos);
        }
    }
    let ptr = browser as usize;
    tabs.iter().position(|t| t.browser == ptr)
}

/// Called from the lifespan handler. Returns true when the browser is a website tab.
pub unsafe fn claim_created_browser(browser: *mut _cef_browser_t, hwnd: isize) -> bool {
    let pending_id = state().lock().unwrap().pending.pop_front();
    let Some(id) = pending_id else {
        return false;
    };
    retain_browser(browser);
    let url = browser_url(browser);
    let bid = super::browser_identifier(browser);
    let mut guard = state().lock().unwrap();
    if let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == id) {
        tab.browser = browser as usize;
        tab.browser_id = bid;
        tab.hwnd = hwnd;
        tab.is_pending_creation = false;
        if !url.is_empty() {
            tab.url = url;
        }
        if let Some(extracted) = extract_title_from_url(&tab.url) {
            tab.title = extracted;
        }
        let bounds = tab.bounds;
        let show = !tab.is_internal && guard.visible && guard.active_id.as_deref() == Some(id.as_str());
        drop(guard);
        place_hwnd(hwnd, bounds, show);
        let b = &*browser;
        if let Some(get_host) = b.get_host {
            let host = get_host(browser);
            if !host.is_null() {
                ensure_devtools_observer_on_host(browser as usize, host);
                if let Some(release) = (*host).base.release {
                    release(&mut (*host).base);
                }
            }
        }
        emit_browser_state_snapshot();
        log_startup("TAB", &format!("CEF tab '{id}' created bid={bid} hwnd={hwnd:#x} show={show}"));
    } else {
        drop(guard);
        release_browser(browser as usize);
    }
    true
}

pub unsafe fn note_closed(browser: *mut _cef_browser_t) -> bool {
    if browser.is_null() {
        return false;
    }
    let bid = super::browser_identifier(browser);
    let ptr = browser as usize;
    let mut guard = state().lock().unwrap();
    if let Some(pos) = guard.closing_tabs.iter().position(|t| (bid != -1 && t.browser_id == bid) || t.browser == ptr) {
        let tab = guard.closing_tabs.remove(pos);
        let stored_ptr = tab.browser;
        drop(guard);
        cleanup_devtools_observer(stored_ptr);
        cleanup_devtools_observer(ptr);
        release_browser(stored_ptr);
        log_startup("TAB", &format!("CEF closing tab '{}' released OnBeforeClose", tab.id));
        return true;
    }
    if let Some(pos) = find_tab_idx_by_browser(&guard.tabs, browser) {
        let tab = guard.tabs.remove(pos);
        let stored_ptr = tab.browser;
        guard.closed_history.push_front((tab.id.clone(), tab.url.clone()));
        if guard.closed_history.len() > 30 {
            guard.closed_history.pop_back();
        }
        if guard.active_id.as_deref() == Some(tab.id.as_str()) {
            guard.active_id = guard.tabs.last().map(|t| t.id.clone());
        }
        drop(guard);
        cleanup_devtools_observer(stored_ptr);
        cleanup_devtools_observer(ptr);
        release_browser(stored_ptr);
        emit_browser_state_snapshot();
        log_startup("TAB", &format!("CEF tab '{}' closed externally", tab.id));
        true
    } else {
        false
    }
}

pub fn note_loading_state(browser: *mut _cef_browser_t, is_loading: bool, can_go_back: bool, can_go_forward: bool) {
    if browser.is_null() {
        return;
    }
    let updated = {
        let mut guard = state().lock().unwrap();
        let pos = unsafe { find_tab_idx_by_browser(&guard.tabs, browser) };
        if let Some(i) = pos {
            let tab = &mut guard.tabs[i];
            tab.is_loading = is_loading;
            tab.can_go_back = can_go_back;
            tab.can_go_forward = can_go_forward;
            true
        } else {
            false
        }
    };
    if updated {
        emit_browser_state_snapshot();
    }
}

pub fn note_title_change(browser: *mut _cef_browser_t, title: String) {
    if browser.is_null() || title.trim().is_empty() {
        return;
    }
    let updated = {
        let mut guard = state().lock().unwrap();
        let pos = unsafe { find_tab_idx_by_browser(&guard.tabs, browser) };
        if let Some(i) = pos {
            guard.tabs[i].title = title;
            true
        } else {
            false
        }
    };
    if updated {
        emit_browser_state_snapshot();
    }
}

pub fn note_navigation(browser: *mut _cef_browser_t, url: String) {
    if browser.is_null() || url.is_empty() {
        return;
    }
    let (tab_id, title) = {
        let mut guard = state().lock().unwrap();
        let pos = unsafe { find_tab_idx_by_browser(&guard.tabs, browser) };
        if let Some(i) = pos {
            let tab = &mut guard.tabs[i];
            tab.url = url.clone();
            tab.is_internal = is_allowed_internal_url(&url);
            if tab.history_stack.get(tab.history_index).map(|u| u != &url).unwrap_or(true) {
                tab.history_stack.truncate(tab.history_index + 1);
                tab.history_stack.push(url.clone());
                tab.history_index = tab.history_stack.len().saturating_sub(1);
            }
            if tab.title.is_empty() {
                if let Some(extracted) = extract_title_from_url(&url) {
                    tab.title = extracted;
                }
            }
            (Some(tab.id.clone()), tab.title.clone())
        } else {
            (None, String::new())
        }
    };

    if let Some(tid) = tab_id {
        if !url.starts_with("joren://") && !url.starts_with("about:") {
            let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
            let db_path = std::path::PathBuf::from(appdata).join("Joren").join("joren.db");
            if let Ok(conn) = rusqlite::Connection::open(&db_path) {
                let display_title = if title.is_empty() { &url } else { &title };
                let _ = crate::db::add_browser_history_entry(&conn, &url, display_title, Some(&tid));
            }
        }
        emit_browser_state_snapshot();
    }
}

fn create_tab_on_ui(id: String, url: String, bounds: cef_rect_t, profile_id: String) -> Result<serde_json::Value, String> {
    let host = host_hwnd();
    if host == 0 {
        return Err("Host window is not available".to_string());
    }
    let api = get_cef_api().ok_or_else(|| "CEF API is not loaded".to_string())?;
    {
        let mut guard = state().lock().unwrap();
        if !guard.pending.contains(&id) {
            guard.pending.push_back(id.clone());
        }
        if let Some(existing) = guard.tabs.iter_mut().find(|t| t.id == id) {
            existing.url = url.clone();
            existing.bounds = bounds;
            existing.is_internal = false;
            existing.is_pending_creation = true;
        } else {
            guard.tabs.push(TabRec {
                id: id.clone(),
                url: url.clone(),
                title: String::new(),
                browser: 0,
                browser_id: -1,
                hwnd: 0,
                created_at: now_ms(),
                profile_id,
                bounds,
                is_pinned: false,
                group_id: None,
                zoom_level: 1.0,
                is_internal: false,
                is_pending_creation: true,
                is_loading: true,
                can_go_back: false,
                can_go_forward: false,
                history_stack: vec![url.clone()],
                history_index: 0,
            });
        }
        guard.active_id = Some(id.clone());
        guard.visible = true;
    }

    unsafe {
        let mut win_info: cef_window_info_t = std::mem::zeroed();
        win_info.size = std::mem::size_of::<cef_window_info_t>();
        win_info.parent_window = super::types::HWND(host as *mut _);
        // WS_CHILD | WS_CLIPSIBLINGS. Stay hidden until the browser panel shows it.
        win_info.style = 0x40000000 | 0x04000000;
        win_info.bounds = bounds;

        let mut settings: cef_browser_settings_t = std::mem::zeroed();
        settings.size = std::mem::size_of::<cef_browser_settings_t>();
        settings.javascript = cef_state_t::STATE_ENABLED;

        let cef_url = cef_string_from_str(&url);
        let client = JorenCefClient::new();
        let created = (api.browser_host_create_browser)(
            &win_info,
            client,
            &cef_url,
            &settings,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        if created == 0 {
            let mut guard = state().lock().unwrap();
            guard.pending.retain(|p| p != &id);
            if let Some(t) = guard.tabs.iter_mut().find(|t| t.id == id) {
                t.is_pending_creation = false;
            }
            return Err("cef_browser_host_create_browser rejected the tab".to_string());
        }
    }
    log_startup("TAB", &format!("Requested CEF tab '{id}' url={url}"));
    let guard = state().lock().unwrap();
    let tab = guard.tabs.iter().find(|t| t.id == id).unwrap();
    Ok(tab_json(tab, true, guard.visible))
}

pub fn create_tab(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = args
        .get("tabId")
        .or_else(|| args.get("tab_id"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("tab_{}", now_ms()));
    let url = args
        .get("url")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("joren://newtab")
        .to_string();

    let bounds = bounds_from(args.get("bounds"));
    let profile = args
        .get("profileId")
        .or_else(|| args.get("profile_id"))
        .and_then(|v| v.as_str())
        .unwrap_or("profile_default")
        .to_string();

    // Check allowlisted internal route
    if let Some(route) = match_allowed_internal_route(&url) {
        let canonical_url = match route {
            InternalRoute::NewTab => "joren://newtab",
            InternalRoute::History => "joren://history",
            InternalRoute::Bookmarks => "joren://bookmarks",
            InternalRoute::Downloads => "joren://downloads",
            InternalRoute::Settings => "joren://settings",
            InternalRoute::Profiles => "joren://profiles",
            InternalRoute::Privacy => "joren://privacy",
        };
        let mut guard = state().lock().unwrap();
        if guard.tabs.iter().any(|t| t.id == id) {
            return Err(format!("Tab '{}' already exists", id));
        }
        let tab = TabRec {
            id: id.clone(),
            url: canonical_url.to_string(),
            title: match route {
                InternalRoute::NewTab => "New Tab".to_string(),
                InternalRoute::History => "History".to_string(),
                InternalRoute::Bookmarks => "Bookmarks".to_string(),
                InternalRoute::Downloads => "Downloads".to_string(),
                InternalRoute::Settings => "Settings".to_string(),
                InternalRoute::Profiles => "Profiles".to_string(),
                InternalRoute::Privacy => "Privacy".to_string(),
            },
            browser: 0,
            browser_id: -1,
            hwnd: 0,
            created_at: now_ms(),
            profile_id: profile,
            bounds,
            is_pinned: false,
            group_id: None,
            zoom_level: 1.0,
            is_internal: true,
            is_pending_creation: false,
            is_loading: false,
            can_go_back: false,
            can_go_forward: false,
            history_stack: vec![canonical_url.to_string()],
            history_index: 0,
        };
        guard.tabs.push(tab);
        guard.active_id = Some(id.clone());
        let tab_ref = guard.tabs.iter().find(|t| t.id == id).unwrap();
        log_startup("TAB", &format!("Created virtual internal tab '{id}' route={canonical_url}"));
        return Ok(tab_json(tab_ref, true, false));
    }

    // Security check against privileged, unlisted, or dangerous URL schemes (case-insensitive & trimmed)
    if let Some(reason) = is_forbidden_url_scheme(&url) {
        return Err(reason.to_string());
    }

    let id2 = id.clone();
    run_on_ui(move || create_tab_on_ui(id2, url, bounds, profile))?
}

pub fn navigate_tab(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = if let Some(id) = args.get("tabId").or_else(|| args.get("tab_id")).and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        id.to_string()
    } else {
        active_or(args)?
    };
    let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if url.is_empty() {
        return Err("browser navigation requires a url".to_string());
    }
    let url_lower = url.to_ascii_lowercase();
    let is_smoke_fixture = std::env::args().any(|a| a == "--smoke-test")
        && url_lower.starts_with("data:text/html,<html><head><title>jorene2etest</title>");
    if url_lower.starts_with("javascript:")
        || url_lower.starts_with("vbscript:")
        || (url_lower.starts_with("data:") && !is_smoke_fixture)
        || url_lower.starts_with("file:")
    {
        return Err("Forbidden URL scheme".to_string());
    }

    // Check allowlisted internal route
    if let Some(route) = match_allowed_internal_route(&url) {
        let canonical_url = match route {
            InternalRoute::NewTab => "joren://newtab",
            InternalRoute::History => "joren://history",
            InternalRoute::Bookmarks => "joren://bookmarks",
            InternalRoute::Downloads => "joren://downloads",
            InternalRoute::Settings => "joren://settings",
            InternalRoute::Profiles => "joren://profiles",
            InternalRoute::Privacy => "joren://privacy",
        };
        return run_on_ui(move || {
            let mut guard = state().lock().unwrap();
            let missing = format!("Unknown tab '{id}'");
            let tab = guard.tabs.iter_mut().find(|t| t.id == id).ok_or(missing)?;
            tab.url = canonical_url.to_string();
            tab.is_internal = true;
            if tab.history_stack.get(tab.history_index).map(|u| u != canonical_url).unwrap_or(true) {
                tab.history_stack.truncate(tab.history_index + 1);
                tab.history_stack.push(canonical_url.to_string());
                tab.history_index = tab.history_stack.len().saturating_sub(1);
            }
            tab.title = match route {
                InternalRoute::NewTab => "New Tab".to_string(),
                InternalRoute::History => "History".to_string(),
                InternalRoute::Bookmarks => "Bookmarks".to_string(),
                InternalRoute::Downloads => "Downloads".to_string(),
                InternalRoute::Settings => "Settings".to_string(),
                InternalRoute::Profiles => "Profiles".to_string(),
                InternalRoute::Privacy => "Privacy".to_string(),
            };
            let hwnd = tab.hwnd;
            let bounds = tab.bounds;
            drop(guard);
            if hwnd != 0 {
                place_hwnd(hwnd, bounds, false);
            }
            emit_browser_state_snapshot();
            log_startup("TAB", &format!("Navigated tab '{id}' to internal route {canonical_url} (native HWND hidden)"));
            Ok(serde_json::Value::String(canonical_url.to_string()))
        })?;
    }

    // Reject privileged or unlisted internal schemes (case-insensitive & trimmed)
    if !is_smoke_fixture {
        if let Some(reason) = is_forbidden_url_scheme(&url) {
            return Err(reason.to_string());
        }
    }

    // External URL navigation
    let id_clone = id.clone();
    let url_clone = url.clone();
    run_on_ui(move || {
        let (browser_ptr, hwnd, bounds, profile_id, needs_promotion) = {
            let mut guard = state().lock().unwrap();
            let missing = format!("Unknown tab '{id_clone}'");
            let tab = guard.tabs.iter_mut().find(|t| t.id == id_clone).ok_or(missing)?;
            tab.url = url_clone.clone();
            tab.is_internal = false;
            if tab.history_stack.get(tab.history_index).map(|u| u != &url_clone).unwrap_or(true) {
                tab.history_stack.truncate(tab.history_index + 1);
                tab.history_stack.push(url_clone.clone());
                tab.history_index = tab.history_stack.len().saturating_sub(1);
            }
            let needs_promotion = tab.browser == 0 && !tab.is_pending_creation;
            (tab.browser, tab.hwnd, tab.bounds, tab.profile_id.clone(), needs_promotion)
        };

        if needs_promotion {
            log_startup("TAB", &format!("Promoting virtual tab '{id_clone}' to native CEF browser with url={url_clone}"));
            create_tab_on_ui(id_clone, url_clone.clone(), bounds, profile_id)?;
            return Ok(serde_json::Value::String(url_clone));
        }

        if browser_ptr != 0 {
            unsafe { load_url(browser_ptr as *mut _cef_browser_t, &url_clone); }
            let guard = state().lock().unwrap();
            let show = guard.visible && guard.active_id.as_deref() == Some(&id_clone);
            drop(guard);
            if hwnd != 0 {
                place_hwnd(hwnd, bounds, show);
            }
        }
        Ok(serde_json::Value::String(url_clone))
    })?
}

fn nav(id: String, which: &'static str) -> Result<serde_json::Value, String> {
    let id_clone = id.clone();
    let res = run_on_ui(move || {
        let (ptr, is_internal, stack_target) = {
            let mut guard = state().lock().unwrap();
            let missing = format!("Unknown tab '{id}'");
            let tab = guard.tabs.iter_mut().find(|t| t.id == id).ok_or(missing)?;
            let mut target_url: Option<String> = None;
            if which == "back" {
                let cef_can_back = if tab.browser != 0 && !tab.is_internal {
                    unsafe { (*(tab.browser as *mut _cef_browser_t)).can_go_back.map(|f| f(tab.browser as *mut _cef_browser_t) != 0).unwrap_or(false) }
                } else {
                    false
                };
                if !cef_can_back && tab.history_index > 0 {
                    tab.history_index -= 1;
                    target_url = tab.history_stack.get(tab.history_index).cloned();
                }
            } else if which == "forward" {
                let cef_can_fwd = if tab.browser != 0 && !tab.is_internal {
                    unsafe { (*(tab.browser as *mut _cef_browser_t)).can_go_forward.map(|f| f(tab.browser as *mut _cef_browser_t) != 0).unwrap_or(false) }
                } else {
                    false
                };
                if !cef_can_fwd && tab.history_index + 1 < tab.history_stack.len() {
                    tab.history_index += 1;
                    target_url = tab.history_stack.get(tab.history_index).cloned();
                }
            }
            (tab.browser, tab.is_internal, target_url)
        };

        if let Some(ref url) = stack_target {
            drop(navigate_tab(&serde_json::json!({ "tabId": id_clone, "url": url })));
        } else if !is_internal && ptr != 0 {
            unsafe { call_nav(ptr as *mut _cef_browser_t, which); }
        }
        emit_browser_state_snapshot();
        Ok(serde_json::json!({ "success": true, "action": which }))
    })?;
    res
}

pub fn go_back(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    nav(id, "back")
}

pub fn go_forward(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    nav(id, "forward")
}

pub fn reload(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    nav(id, "reload")
}

fn active_or(args: &serde_json::Value) -> Result<String, String> {
    if let Some(id) = args.get("tabId").or_else(|| args.get("tab_id")).and_then(|v| v.as_str()) {
        if !id.is_empty() {
            return Ok(id.to_string());
        }
    }
    state()
        .lock()
        .unwrap()
        .active_id
        .clone()
        .ok_or_else(|| "No active browser tab".to_string())
}

pub fn hide_all() -> Result<serde_json::Value, String> {
    run_on_ui(|| {
        let mut guard = state().lock().unwrap();
        guard.visible = false;
        let hwnds: Vec<isize> = guard.tabs.iter().map(|t| t.hwnd).collect();
        drop(guard);
        for hwnd in hwnds {
            place_hwnd(hwnd, cef_rect_t { x: 0, y: 0, width: 0, height: 0 }, false);
        }
        log_startup("TAB", "Website tabs hidden; app shell remains visible");
        Ok(serde_json::json!({ "success": true, "hidden": "tabs-only" }))
    })?
}

pub fn show_active(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let bounds = bounds_from(args.get("bounds"));
    run_on_ui(move || {
        let mut guard = state().lock().unwrap();
        guard.visible = true;
        let active = guard.active_id.clone();
        let mut shown = None;
        let mut to_hide = Vec::new();
        for tab in guard.tabs.iter_mut() {
            let is_active = active.as_deref() == Some(tab.id.as_str());
            if is_active && bounds.width > 0 {
                tab.bounds = bounds;
            }
            if is_active && !tab.is_internal {
                shown = Some((tab.hwnd, tab.bounds));
            } else {
                to_hide.push((tab.hwnd, tab.bounds));
            }
        }
        drop(guard);
        for (hwnd, rect) in to_hide {
            place_hwnd(hwnd, rect, false);
        }
        if let Some((hwnd, rect)) = shown {
            place_hwnd(hwnd, rect, true);
            log_startup("TAB", &format!("Showed active website tab at {}x{}", rect.width, rect.height));
        }
        Ok(serde_json::json!({ "success": true }))
    })?
}

pub fn set_bounds(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let bounds = bounds_from(args.get("bounds"));
    run_on_ui(move || {
        let mut to_place = Vec::new();
        {
            let mut guard = state().lock().unwrap();
            let active = guard.active_id.clone();
            let visible = guard.visible;
            for tab in guard.tabs.iter_mut() {
                if active.as_deref() == Some(tab.id.as_str()) {
                    tab.bounds = bounds;
                    to_place.push((tab.hwnd, bounds, visible && !tab.is_internal));
                }
            }
        }
        for (hwnd, rect, should_show) in to_place {
            place_hwnd(hwnd, rect, should_show);
        }
        Ok(serde_json::json!({ "success": true }))
    })?
}

pub fn set_clipping_region(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let cutouts_opt = args.get("cutouts").and_then(|v| v.as_array()).cloned();
    run_on_ui(move || {
        let guard = state().lock().unwrap();
        let active = guard.tabs.iter().find(|t| guard.active_id.as_deref() == Some(&t.id));
        let Some(tab) = active else {
            return Ok(serde_json::json!({ "success": true, "clipped": false }));
        };
        #[cfg(target_os = "windows")]
        if tab.hwnd != 0 {
            use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, CombineRgn, DeleteObject, RGN_DIFF, SetWindowRgn};

            let host = host_hwnd();
            let scale = if host != 0 {
                let dpi = unsafe { get_window_dpi(host) };
                dpi as f64 / 96.0
            } else {
                1.0
            };

            let tab_x = (tab.bounds.x as f64 * scale).round() as i32;
            let tab_y = (tab.bounds.y as f64 * scale).round() as i32;
            let tab_w = (tab.bounds.width as f64 * scale).round() as i32;
            let tab_h = (tab.bounds.height as f64 * scale).round() as i32;

            if let Some(ref list) = cutouts_opt {
                if !list.is_empty() && tab_w > 0 && tab_h > 0 {
                    unsafe {
                        let base_rgn = CreateRectRgn(0, 0, tab_w, tab_h);
                        for item in list {
                            let cx = (item.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) * scale).round() as i32;
                            let cy = (item.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0) * scale).round() as i32;
                            let cw = (item.get("width").and_then(|v| v.as_f64()).unwrap_or(0.0) * scale).round() as i32;
                            let ch = (item.get("height").and_then(|v| v.as_f64()).unwrap_or(0.0) * scale).round() as i32;

                            let x1 = (cx - tab_x).max(0);
                            let y1 = (cy - tab_y).max(0);
                            let x2 = (cx + cw - tab_x).min(tab_w);
                            let y2 = (cy + ch - tab_y).min(tab_h);

                            if x2 > x1 && y2 > y1 {
                                let hole = CreateRectRgn(x1, y1, x2, y2);
                                CombineRgn(base_rgn, base_rgn, hole, RGN_DIFF);
                                DeleteObject(hole);
                            }
                        }
                        SetWindowRgn(tab.hwnd as *mut _, base_rgn, 1);
                    }
                    return Ok(serde_json::json!({ "success": true, "clipped": true }));
                }
            }
            unsafe {
                SetWindowRgn(tab.hwnd as *mut _, std::ptr::null_mut(), 1);
            }
        }
        Ok(serde_json::json!({ "success": true, "clipped": false }))
    })?
}

pub fn switch_tab(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = args.get("tabId").or_else(|| args.get("tab_id")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let bounds = bounds_from(args.get("bounds"));
    if id.is_empty() {
        return Err("browser_switch_tab requires tabId".to_string());
    }
    run_on_ui(move || {
        let mut guard = state().lock().unwrap();
        if !guard.tabs.iter().any(|t| t.id == id) {
            return Err(format!("Unknown tab '{id}'"));
        }
        guard.active_id = Some(id.clone());
        guard.visible = true;
        let snapshot: Vec<(String, isize, cef_rect_t, bool)> = guard
            .tabs
            .iter_mut()
            .map(|t| {
                if t.id == id && bounds.width > 0 {
                    t.bounds = bounds;
                }
                (t.id.clone(), t.hwnd, t.bounds, t.is_internal)
            })
            .collect();
        let active_tab = guard.tabs.iter().find(|t| t.id == id).unwrap();
        let json = tab_json(active_tab, true, true);
        drop(guard);
        for (tid, hwnd, rect, is_internal) in snapshot {
            let should_show = tid == id && !is_internal;
            place_hwnd(hwnd, rect, should_show);
        }
        Ok(json)
    })?
}

pub fn close_tab(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = args.get("tabId").or_else(|| args.get("tab_id")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    run_on_ui(move || {
        let (removed_tab, next_active_json) = {
            let mut guard = state().lock().unwrap();
            if let Some(pos) = guard.tabs.iter().position(|t| t.id == id) {
                let tab = guard.tabs.remove(pos);
                guard.closed_history.push_front((tab.id.clone(), tab.url.clone()));
                if guard.closed_history.len() > 30 {
                    guard.closed_history.pop_back();
                }
                if guard.active_id.as_deref() == Some(&id) {
                    guard.active_id = guard.tabs.last().map(|t| t.id.clone());
                }
                // Immediately hide its HWND
                #[cfg(target_os = "windows")]
                if tab.hwnd != 0 {
                    place_hwnd(tab.hwnd, tab.bounds, false);
                }

                let next_active = guard.tabs.iter().find(|t| guard.active_id.as_deref() == Some(&t.id));
                let json = next_active.map(|t| tab_json(t, true, guard.visible)).unwrap_or(serde_json::Value::Null);
                (Some(tab), json)
            } else {
                (None, serde_json::Value::Null)
            }
        };

        if let Some(tab) = removed_tab {
            if tab.browser != 0 {
                let ptr = tab.browser;
                {
                    let mut guard = state().lock().unwrap();
                    guard.closing_tabs.push(tab);
                }
                unsafe {
                    let browser = ptr as *mut _cef_browser_t;
                    if let Some(get_host) = (*browser).get_host {
                        let host = get_host(browser);
                        if !host.is_null() {
                            if let Some(close) = (*host).close_browser {
                                close(host, 1);
                            }
                            if let Some(release) = (*host).base.release {
                                release(&mut (*host).base);
                            }
                        }
                    }
                }
            }
            log_startup("TAB", &format!("Tab '{id}' removed and CEF close initiated"));
        }

        // Make sure next active tab is visible if browser view is currently open
        {
            let guard = state().lock().unwrap();
            if guard.visible {
                if let Some(active) = guard.tabs.iter().find(|t| guard.active_id.as_deref() == Some(&t.id)) {
                    #[cfg(target_os = "windows")]
                    if active.hwnd != 0 && !active.is_internal {
                        place_hwnd(active.hwnd, active.bounds, true);
                    }
                }
            }
        }

        Ok(next_active_json)
    })?
}

pub fn close_other_tabs(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let keep_id = active_or(args)?;
    run_on_ui(move || {
        let removed: Vec<TabRec> = {
            let mut guard = state().lock().unwrap();
            let mut keep = Vec::new();
            let mut drop_tabs = Vec::new();
            for tab in guard.tabs.drain(..) {
                if tab.id == keep_id {
                    keep.push(tab);
                } else {
                    drop_tabs.push(tab);
                }
            }
            guard.tabs = keep;
            guard.active_id = Some(keep_id);
            drop_tabs
        };

        for tab in removed {
            #[cfg(target_os = "windows")]
            if tab.hwnd != 0 {
                place_hwnd(tab.hwnd, tab.bounds, false);
            }
            if tab.browser != 0 {
                let ptr = tab.browser;
                {
                    let mut guard = state().lock().unwrap();
                    guard.closing_tabs.push(tab);
                }
                unsafe {
                    let b = ptr as *mut _cef_browser_t;
                    if let Some(gh) = (*b).get_host {
                        let h = gh(b);
                        if !h.is_null() {
                            if let Some(c) = (*h).close_browser {
                                c(h, 1);
                            }
                            if let Some(r) = (*h).base.release {
                                r(&mut (*h).base);
                            }
                        }
                    }
                }
            }
        }
        Ok(serde_json::json!({ "success": true, "closed_others": true }))
    })?
}

pub fn close_tabs_to_right(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    run_on_ui(move || {
        let removed: Vec<TabRec> = {
            let mut guard = state().lock().unwrap();
            if let Some(idx) = guard.tabs.iter().position(|t| t.id == id) {
                guard.tabs.split_off(idx + 1)
            } else {
                Vec::new()
            }
        };

        for tab in removed {
            #[cfg(target_os = "windows")]
            if tab.hwnd != 0 {
                place_hwnd(tab.hwnd, tab.bounds, false);
            }
            if tab.browser != 0 {
                let ptr = tab.browser;
                {
                    let mut guard = state().lock().unwrap();
                    guard.closing_tabs.push(tab);
                }
                unsafe {
                    let b = ptr as *mut _cef_browser_t;
                    if let Some(gh) = (*b).get_host {
                        let h = gh(b);
                        if !h.is_null() {
                            if let Some(c) = (*h).close_browser {
                                c(h, 1);
                            }
                            if let Some(r) = (*h).base.release {
                                r(&mut (*h).base);
                            }
                        }
                    }
                }
            }
        }
        Ok(serde_json::json!({ "success": true, "closed_to_right": true }))
    })?
}

pub fn duplicate_tab(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let (url, bounds, profile) = {
        let guard = state().lock().unwrap();
        let tab = guard.tabs.iter().find(|t| t.id == id).ok_or("Tab not found")?;
        (tab.url.clone(), tab.bounds, tab.profile_id.clone())
    };
    let new_id = format!("tab_{}", now_ms());
    run_on_ui(move || create_tab_on_ui(new_id, url, bounds, profile))?
}

pub fn reopen_last_closed_tab(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let last = {
        let mut guard = state().lock().unwrap();
        guard.closed_history.pop_front()
    };
    let bounds = bounds_from(args.get("bounds"));
    if let Some((_old_id, url)) = last {
        let new_id = format!("tab_{}", now_ms());
        run_on_ui(move || create_tab_on_ui(new_id, url, bounds, "profile_default".to_string()))?
    } else {
        Ok(serde_json::Value::Null)
    }
}

pub fn toggle_pin_tab(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let mut guard = state().lock().unwrap();
    let is_active = guard.active_id.as_deref() == Some(id.as_str());
    let visible = guard.visible;
    if let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == id) {
        tab.is_pinned = !tab.is_pinned;
        Ok(tab_json(tab, is_active, visible))
    } else {
        Err(format!("Unknown tab '{id}'"))
    }
}

pub fn save_session(_args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let guard = state().lock().unwrap();
    let snapshot: Vec<_> = guard.tabs.iter().map(|t| serde_json::json!({ "url": t.url, "title": t.title })).collect();
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    let path = std::path::PathBuf::from(appdata).join("Joren").join("last_session.json");
    let _ = std::fs::write(&path, serde_json::to_string_pretty(&snapshot).unwrap_or_default());
    Ok(serde_json::json!({ "success": true, "saved_tabs": snapshot.len() }))
}

pub fn restore_session(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    let path = std::path::PathBuf::from(appdata).join("Joren").join("last_session.json");
    if let Ok(bytes) = std::fs::read(&path) {
        if let Ok(val) = serde_json::from_slice::<Vec<serde_json::Value>>(&bytes) {
            let bounds = bounds_from(args.get("bounds"));
            let mut created = 0;
            for item in val {
                if let Some(url) = item.get("url").and_then(|u| u.as_str()) {
                    let trimmed = url.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if match_allowed_internal_route(trimmed).is_none()
                        && is_forbidden_url_scheme(trimmed).is_some()
                    {
                        log_startup("SECURITY", &format!("Skipping forbidden URL in restore_session: {}", trimmed));
                        continue;
                    }
                    let tid = next_tab_id();
                    let u = trimmed.to_string();
                    let _ = run_on_ui(move || create_tab_on_ui(tid, u, bounds, "profile_default".to_string()));
                    created += 1;
                }
            }
            return Ok(serde_json::json!({ "success": true, "restored_tabs": created }));
        }
    }
    Ok(serde_json::json!({ "success": false, "restored_tabs": 0 }))
}

pub fn tab_group_create(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = args.get("id").and_then(|v| v.as_str()).unwrap_or("grp_default").to_string();
    let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("New Group").to_string();
    let color = args.get("color").and_then(|v| v.as_str()).unwrap_or("#3b82f6").to_string();
    let profile_id = args.get("profileId").and_then(|v| v.as_str()).unwrap_or("default").to_string();
    let tab_ids: Vec<String> = args
        .get("tabIds")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|s| s.as_str().map(|x| x.to_string())).collect())
        .unwrap_or_default();
    let grp = TabGroupRec {
        id: id.clone(),
        profile_id,
        name,
        color,
        is_collapsed: false,
        position: 0,
        created_at: now_ms(),
        updated_at: now_ms(),
        tab_ids: tab_ids.clone(),
    };
    let mut guard = state().lock().unwrap();
    guard.groups.push(grp.clone());
    for tid in &tab_ids {
        if let Some(t) = guard.tabs.iter_mut().find(|x| x.id == *tid) {
            t.group_id = Some(id.clone());
        }
    }
    Ok(serde_json::to_value(grp).unwrap())
}

pub fn tab_group_rename(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = args.get("groupId").and_then(|v| v.as_str()).unwrap_or("");
    let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("Group").to_string();
    let mut guard = state().lock().unwrap();
    if let Some(grp) = guard.groups.iter_mut().find(|g| g.id == id) {
        grp.name = name;
        grp.updated_at = now_ms();
        Ok(serde_json::to_value(grp).unwrap())
    } else {
        Err(format!("Group '{id}' not found"))
    }
}

pub fn tab_group_delete(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = args.get("groupId").and_then(|v| v.as_str()).unwrap_or("");
    let mut guard = state().lock().unwrap();
    guard.groups.retain(|g| g.id != id);
    for t in guard.tabs.iter_mut() {
        if t.group_id.as_deref() == Some(id) {
            t.group_id = None;
        }
    }
    Ok(serde_json::json!({ "success": true }))
}

pub fn tab_group_list(_args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let guard = state().lock().unwrap();
    Ok(serde_json::to_value(&guard.groups).unwrap_or(serde_json::json!([])))
}

pub fn tab_group_set_collapsed(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = args.get("groupId").and_then(|v| v.as_str()).unwrap_or("");
    let collapsed = args.get("collapsed").and_then(|v| v.as_bool()).unwrap_or(true);
    let mut guard = state().lock().unwrap();
    if let Some(grp) = guard.groups.iter_mut().find(|g| g.id == id) {
        grp.is_collapsed = collapsed;
        Ok(serde_json::to_value(grp).unwrap())
    } else {
        Err(format!("Group '{id}' not found"))
    }
}

pub fn tab_group_move_tab(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let tab_id = args.get("tabId").and_then(|v| v.as_str()).unwrap_or("");
    let target_group_id = args.get("targetGroupId").and_then(|v| v.as_str()).map(|s| s.to_string());
    let mut guard = state().lock().unwrap();
    if let Some(t) = guard.tabs.iter_mut().find(|x| x.id == tab_id) {
        t.group_id = target_group_id.clone();
    }
    for g in guard.groups.iter_mut() {
        g.tab_ids.retain(|x| x != tab_id);
        if Some(g.id.as_str()) == target_group_id.as_deref() {
            g.tab_ids.push(tab_id.to_string());
        }
    }
    Ok(serde_json::json!({ "success": true }))
}

pub fn tab_group_remove_tab(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let tab_id = args.get("tabId").and_then(|v| v.as_str()).unwrap_or("");
    let mut guard = state().lock().unwrap();
    if let Some(t) = guard.tabs.iter_mut().find(|x| x.id == tab_id) {
        t.group_id = None;
    }
    for g in guard.groups.iter_mut() {
        g.tab_ids.retain(|x| x != tab_id);
    }
    Ok(serde_json::json!({ "success": true }))
}

pub fn tab_group_reorder(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let group_ids: Vec<String> = args
        .get("groupIds")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|s| s.as_str().map(|x| x.to_string())).collect())
        .unwrap_or_default();
    let mut guard = state().lock().unwrap();
    for (pos, gid) in group_ids.into_iter().enumerate() {
        if let Some(g) = guard.groups.iter_mut().find(|x| x.id == gid) {
            g.position = pos as i32;
        }
    }
    guard.groups.sort_by_key(|g| g.position);
    Ok(serde_json::to_value(&guard.groups).unwrap_or(serde_json::json!([])))
}

pub fn tab_group_close_tabs(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = args.get("groupId").and_then(|v| v.as_str()).unwrap_or("");
    let tab_ids: Vec<String> = {
        let guard = state().lock().unwrap();
        guard
            .groups
            .iter()
            .find(|g| g.id == id)
            .map(|g| g.tab_ids.clone())
            .unwrap_or_default()
    };
    for tid in tab_ids {
        let _ = close_tab(&serde_json::json!({ "tabId": tid }));
    }
    Ok(serde_json::json!({ "success": true }))
}

pub fn get_state() -> Result<serde_json::Value, String> {
    let guard = state().lock().unwrap();
    let tabs: Vec<_> = guard
        .tabs
        .iter()
        .map(|t| tab_json(t, guard.active_id.as_deref() == Some(t.id.as_str()), guard.visible))
        .collect();
    let bounds = guard
        .tabs
        .iter()
        .find(|t| guard.active_id.as_deref() == Some(t.id.as_str()))
        .map(|t| serde_json::json!({
            "x": t.bounds.x, "y": t.bounds.y, "width": t.bounds.width, "height": t.bounds.height
        }));
    Ok(serde_json::json!({
        "tabs": tabs,
        "active_tab_id": guard.active_id,
        "is_visible": guard.visible,
        "bounds": bounds,
    }))
}

pub fn run_script(args: &serde_json::Value, script: String) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    run_on_ui(move || {
        let missing = format!("Unknown tab '{id}'");
        let ptr = state()
            .lock()
            .unwrap()
            .tabs
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.browser)
            .ok_or(missing)?;
        unsafe { exec_js(ptr as *mut _cef_browser_t, &script) }?;
        Ok(serde_json::json!({
            "success": true,
            "executed": true,
            "tab_id": id,
        }))
    })?
}

pub fn active_url(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let guard = state().lock().unwrap();
    let missing = format!("Unknown tab '{id}'");
    let tab = guard.tabs.iter().find(|t| t.id == id).ok_or(missing)?;
    Ok(serde_json::Value::String(tab.url.clone()))
}

pub fn get_tab_title(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let guard = state().lock().unwrap();
    let tab = guard.tabs.iter().find(|t| t.id == id).ok_or("Tab not found")?;
    let title = if tab.title.is_empty() { "New Tab" } else { &tab.title };
    Ok(serde_json::Value::String(title.to_string()))
}

pub fn get_visible_text(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let guard = state().lock().unwrap();
    let tab = guard.tabs.iter().find(|t| t.id == id).ok_or("Tab not found")?;
    Ok(serde_json::Value::String(format!("{}\n{}", tab.title, tab.url)))
}

#[repr(C)]
pub struct JorenDevToolsObserver {
    pub base: _cef_dev_tools_message_observer_t,
    pub ref_count: std::sync::atomic::AtomicI32,
}

impl JorenDevToolsObserver {
    pub fn new() -> *mut _cef_dev_tools_message_observer_t {
        let mut base: _cef_dev_tools_message_observer_t = unsafe { std::mem::zeroed() };
        base.base.size = std::mem::size_of::<_cef_dev_tools_message_observer_t>();
        base.base.add_ref = Some(Self::add_ref);
        base.base.release = Some(Self::release);
        base.base.has_one_ref = Some(Self::has_one_ref);
        base.base.has_at_least_one_ref = Some(Self::has_at_least_one_ref);
        base.on_dev_tools_message = Some(Self::on_dev_tools_message);
        base.on_dev_tools_method_result = Some(Self::on_method_result);
        base.on_dev_tools_event = None;
        base.on_dev_tools_agent_attached = None;
        base.on_dev_tools_agent_detached = None;

        let obs = Box::new(Self {
            base,
            ref_count: std::sync::atomic::AtomicI32::new(1),
        });
        Box::into_raw(obs) as *mut _cef_dev_tools_message_observer_t
    }

    unsafe extern "C" fn add_ref(base: *mut _cef_base_ref_counted_t) {
        let this = (base as *mut Self).as_ref().unwrap();
        this.ref_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    unsafe extern "C" fn release(base: *mut _cef_base_ref_counted_t) -> c_int {
        let this = (base as *mut Self).as_ref().unwrap();
        let prev = this.ref_count.fetch_sub(1, std::sync::atomic::Ordering::Release);
        if prev == 1 {
            std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
            let _ = Box::from_raw(base as *mut Self);
            1
        } else {
            0
        }
    }

    unsafe extern "C" fn has_one_ref(base: *mut _cef_base_ref_counted_t) -> c_int {
        let this = (base as *mut Self).as_ref().unwrap();
        if this.ref_count.load(std::sync::atomic::Ordering::Relaxed) == 1 { 1 } else { 0 }
    }

    unsafe extern "C" fn has_at_least_one_ref(base: *mut _cef_base_ref_counted_t) -> c_int {
        let this = (base as *mut Self).as_ref().unwrap();
        if this.ref_count.load(std::sync::atomic::Ordering::Relaxed) >= 1 { 1 } else { 0 }
    }

    unsafe extern "C" fn on_dev_tools_message(
        _self: *mut _cef_dev_tools_message_observer_t,
        _browser: *mut _cef_browser_t,
        message: *const c_void,
        message_size: usize,
    ) -> c_int {
        if message.is_null() || message_size == 0 {
            return 0;
        }
        let slice = std::slice::from_raw_parts(message as *const u8, message_size);
        if let Ok(val) = serde_json::from_slice::<serde_json::Value>(slice) {
            if let Some(id) = val.get("id").and_then(|v| v.as_i64()) {
                let id = id as i32;
                if let Some(err) = val.get("error") {
                    notify_devtools_result(id, false, Some(err.clone()));
                    return 1;
                } else if let Some(res) = val.get("result") {
                    notify_devtools_result(id, true, Some(res.clone()));
                    return 1;
                }
            }
        }
        0
    }

    unsafe extern "C" fn on_method_result(
        _self: *mut _cef_dev_tools_message_observer_t,
        _browser: *mut _cef_browser_t,
        message_id: c_int,
        success: c_int,
        result: *const c_void,
        result_size: usize,
    ) {
        let res_slice = if !result.is_null() && result_size > 0 {
            std::slice::from_raw_parts(result as *const u8, result_size)
        } else {
            &[]
        };
        let val = serde_json::from_slice::<serde_json::Value>(res_slice).ok();
        notify_devtools_result(message_id, success != 0, val);
    }
}

type DevToolsCallback = Box<dyn FnOnce(Result<serde_json::Value, String>) + Send>;
static PENDING_DEVTOOLS: Mutex<Option<HashMap<i32, DevToolsCallback>>> = Mutex::new(None);
static NEXT_DEVTOOLS_ID: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(100);
static REGISTERED_HOSTS: Mutex<Option<HashMap<usize, usize>>> = Mutex::new(None);
static GLOBAL_DEVTOOLS_OBSERVER: OnceLock<usize> = OnceLock::new();

fn cleanup_devtools_observer(browser_ptr: usize) {
    if browser_ptr == 0 {
        return;
    }
    let reg_opt = {
        let mut guard = REGISTERED_HOSTS.lock().unwrap();
        guard.as_mut().and_then(|map| map.remove(&browser_ptr))
    };
    if let Some(reg_ptr) = reg_opt {
        if reg_ptr != 0 {
            unsafe {
                let reg = reg_ptr as *mut _cef_registration_t;
                if let Some(release) = (*reg).base.release {
                    release(&mut (*reg).base);
                }
            }
        }
    }
}

fn notify_devtools_result(id: i32, success: bool, val: Option<serde_json::Value>) {
    let mut guard = PENDING_DEVTOOLS.lock().unwrap();
    if let Some(map) = guard.as_mut() {
        if let Some(cb) = map.remove(&id) {
            let res = if success {
                Ok(val.unwrap_or(serde_json::Value::Null))
            } else {
                let err_msg = val
                    .as_ref()
                    .and_then(|v| v.get("message"))
                    .and_then(|m| m.as_str())
                    .unwrap_or("DevTools command failed")
                    .to_string();
                Err(err_msg)
            };
            cb(res);
        }
    }
}

unsafe fn ensure_devtools_observer_on_host(browser_ptr: usize, host: *mut _cef_browser_host_t) {
    if browser_ptr == 0 || host.is_null() {
        return;
    }
    let mut guard = REGISTERED_HOSTS.lock().unwrap();
    let map = guard.get_or_insert_with(HashMap::new);
    if !map.contains_key(&browser_ptr) {
        let obs_ptr = *GLOBAL_DEVTOOLS_OBSERVER.get_or_init(|| {
            JorenDevToolsObserver::new() as usize
        }) as *mut _cef_dev_tools_message_observer_t;

        let h = &*host;
        if let Some(add_obs) = h.add_dev_tools_message_observer {
            let reg = add_obs(host, obs_ptr);
            if !reg.is_null() {
                map.insert(browser_ptr, reg as usize);
            }
        }
    }
}

pub fn send_devtools_cmd(
    tab_id: &str,
    method: &str,
    params: serde_json::Value,
    timeout_ms: u64,
) -> Result<serde_json::Value, String> {
    let msg_id = NEXT_DEVTOOLS_ID.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let msg = serde_json::json!({
        "id": msg_id,
        "method": method,
        "params": params,
    });
    let msg_str = serde_json::to_string(&msg).map_err(|e| e.to_string())?;

    let (tx, rx) = std::sync::mpsc::channel();
    {
        let mut guard = PENDING_DEVTOOLS.lock().unwrap();
        let map = guard.get_or_insert_with(HashMap::new);
        map.insert(
            msg_id,
            Box::new(move |res| {
                let _ = tx.send(res);
            }),
        );
    }

    let tid = tab_id.to_string();
    let res_sub = run_on_ui(move || {
        let guard = state().lock().unwrap();
        let browser_ptr = guard
            .tabs
            .iter()
            .find(|t| t.id == tid)
            .map(|t| t.browser);
        drop(guard);

        let ptr = match browser_ptr {
            Some(p) if p != 0 => p,
            _ => {
                notify_devtools_result(msg_id, false, Some(serde_json::json!({ "message": format!("Tab '{}' browser not ready", tid) })));
                return Ok::<(), String>(());
            }
        };

        unsafe {
            let browser = ptr as *mut _cef_browser_t;
            if browser.is_null() {
                notify_devtools_result(msg_id, false, Some(serde_json::json!({ "message": "Browser is null" })));
                return Ok::<(), String>(());
            }
            let b = &*browser;
            let host = if let Some(get_host) = b.get_host {
                get_host(browser)
            } else {
                std::ptr::null_mut()
            };
            if host.is_null() {
                notify_devtools_result(msg_id, false, Some(serde_json::json!({ "message": "Browser host is null" })));
                return Ok::<(), String>(());
            }

            ensure_devtools_observer_on_host(ptr, host);

            let h = &*host;
            if let Some(send_fn) = h.send_dev_tools_message {
                let bytes = msg_str.as_bytes();
                let sent = send_fn(host, bytes.as_ptr() as *const c_void, bytes.len());
                if sent == 0 {
                    notify_devtools_result(msg_id, false, Some(serde_json::json!({ "message": "send_dev_tools_message returned 0" })));
                }
            } else {
                notify_devtools_result(msg_id, false, Some(serde_json::json!({ "message": "send_dev_tools_message not available" })));
            }
            if let Some(release) = (*host).base.release {
                release(&mut (*host).base);
            }
        }
        Ok::<(), String>(())
    });

    if let Err(e) = res_sub {
        let mut guard = PENDING_DEVTOOLS.lock().unwrap();
        if let Some(map) = guard.as_mut() {
            map.remove(&msg_id);
        }
        return Err(e);
    }

    match rx.recv_timeout(std::time::Duration::from_millis(timeout_ms)) {
        Ok(res) => res,
        Err(_) => {
            let mut guard = PENDING_DEVTOOLS.lock().unwrap();
            if let Some(map) = guard.as_mut() {
                map.remove(&msg_id);
            }
            Err(format!("DevTools command '{}' timed out after {}ms", method, timeout_ms))
        }
    }
}

pub fn eval_script(tab_id: &str, script: &str) -> Result<serde_json::Value, String> {
    let params = serde_json::json!({
        "expression": script,
        "returnByValue": true,
        "awaitPromise": true,
    });
    let res = send_devtools_cmd(tab_id, "Runtime.evaluate", params, 4000)?;
    if let Some(err) = res.get("exceptionDetails") {
        let text = err.get("text").and_then(|t| t.as_str()).unwrap_or("Script evaluation threw exception");
        return Err(text.to_string());
    }
    if let Some(result) = res.get("result") {
        if let Some(val) = result.get("value") {
            return Ok(val.clone());
        }
    }
    Ok(serde_json::Value::Null)
}

#[cfg(target_os = "windows")]
fn capture_tab_hwnd(hwnd: isize) -> Result<(Vec<u8>, u32, u32), String> {
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, BitBlt, GetDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

    if hwnd == 0 {
        return Err("Tab HWND is 0".to_string());
    }
    unsafe {
        let hwnd_ptr = hwnd as windows_sys::Win32::Foundation::HWND;
        let mut rect: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
        GetClientRect(hwnd_ptr, &mut rect);
        let width = (rect.right - rect.left).max(1) as u32;
        let height = (rect.bottom - rect.top).max(1) as u32;

        let hdc_window = GetDC(hwnd_ptr);
        if hdc_window.is_null() {
            return Err("Failed to get DC for tab window".to_string());
        }
        let hdc_mem = CreateCompatibleDC(hdc_window);
        let hbmp = CreateCompatibleBitmap(hdc_window, width as i32, height as i32);
        let old_bmp = SelectObject(hdc_mem, hbmp);

        BitBlt(hdc_mem, 0, 0, width as i32, height as i32, hdc_window, 0, 0, SRCCOPY);

        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = width as i32;
        bmi.bmiHeader.biHeight = -(height as i32);
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        let mut bgra_buf = vec![0u8; (width * height * 4) as usize];
        GetDIBits(
            hdc_mem,
            hbmp,
            0,
            height,
            bgra_buf.as_mut_ptr() as *mut c_void,
            &mut bmi,
            DIB_RGB_COLORS,
        );

        SelectObject(hdc_mem, old_bmp);
        DeleteObject(hbmp);
        DeleteDC(hdc_mem);
        ReleaseDC(hwnd_ptr, hdc_window);

        for chunk in bgra_buf.chunks_exact_mut(4) {
            let b = chunk[0];
            let r = chunk[2];
            chunk[0] = r;
            chunk[2] = b;
            chunk[3] = 255;
        }

        let mut png_bytes = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
        image::ImageEncoder::write_image(
            encoder,
            &bgra_buf,
            width,
            height,
            image::ExtendedColorType::Rgba8,
        ).map_err(|e| format!("Failed to encode tab PNG: {}", e))?;

        Ok((png_bytes, width, height))
    }
}

pub fn observe_tab(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let (url, initial_title) = {
        let guard = state().lock().unwrap();
        if let Some(tab) = guard.tabs.iter().find(|t| t.id == id) {
            let t = if !tab.title.is_empty() && tab.title != "New Tab" {
                tab.title.clone()
            } else if let Some(extracted) = extract_title_from_url(&tab.url) {
                extracted
            } else if tab.title.is_empty() {
                "New Tab".to_string()
            } else {
                tab.title.clone()
            };
            (tab.url.clone(), t)
        } else {
            return Err(format!("Unknown tab '{id}'"));
        }
    };

    let script = r#"
        (function() {
            var interactive = [];
            var selectors = 'a[href], button, input, textarea, select, [role="button"], [role="link"], [role="textbox"], [role="checkbox"], [role="radio"], [role="combobox"], [tabindex]:not([tabindex="-1"])';
            var nodes = document.querySelectorAll(selectors);
            for (var i = 0; i < nodes.length; i++) {
                var n = nodes[i];
                var eid = n.getAttribute('data-joren-eid');
                if (!eid) {
                    eid = 'e_' + (i + 1);
                    n.setAttribute('data-joren-eid', eid);
                }
                var rect = n.getBoundingClientRect();
                var style = window.getComputedStyle(n);
                var vis = (style.display !== 'none' && style.visibility !== 'hidden' && style.opacity !== '0' && rect.width > 0 && rect.height > 0);
                var tag = n.tagName.toLowerCase();
                var inputType = n.getAttribute('type') || (tag === 'textarea' ? 'textarea' : undefined);
                var isPwd = (inputType === 'password');
                var text = (n.innerText || n.value || '').trim().slice(0, 200);
                var accName = n.getAttribute('aria-label') || n.getAttribute('placeholder') || text || undefined;
                
                interactive.push({
                    id: eid,
                    tag: tag,
                    role: n.getAttribute('role') || undefined,
                    accessible_name: accName,
                    text: text,
                    aria_label: n.getAttribute('aria-label') || undefined,
                    href: n.getAttribute('href') || undefined,
                    input_type: inputType,
                    placeholder: n.getAttribute('placeholder') || undefined,
                    value_available: !isPwd && n.value !== undefined,
                    disabled: !!n.disabled,
                    checked: !!n.checked,
                    selected: !!n.selected,
                    visible: vis,
                    interactable: vis && !n.disabled,
                    is_password: isPwd,
                    bounding_box: {
                        x: Math.round(rect.x),
                        y: Math.round(rect.y),
                        width: Math.round(rect.width),
                        height: Math.round(rect.height)
                    }
                });
            }

            var headings = [];
            var hNodes = document.querySelectorAll('h1, h2, h3, h4, h5, h6');
            for (var j = 0; j < hNodes.length; j++) {
                var h = hNodes[j];
                headings.push({
                    level: parseInt(h.tagName.substring(1), 10),
                    text: (h.innerText || '').trim(),
                    id: h.id || undefined
                });
            }

            var links = [];
            var aNodes = document.querySelectorAll('a[href]');
            for (var k = 0; k < aNodes.length; k++) {
                var a = aNodes[k];
                var r = a.getBoundingClientRect();
                var isVis = (r.width > 0 && r.height > 0);
                var href = a.href || '';
                links.push({
                    text: (a.innerText || '').trim().slice(0, 100),
                    href: href,
                    visible: isVis,
                    is_external: href.startsWith('http') && !href.includes(window.location.host)
                });
            }

            var forms = [];
            var fNodes = document.querySelectorAll('form');
            for (var f = 0; f < fNodes.length; f++) {
                var form = fNodes[f];
                var controls = [];
                var inputs = form.querySelectorAll('input, select, textarea');
                for (var c = 0; c < inputs.length; c++) {
                    var inp = inputs[c];
                    controls.push({
                        element_id: inp.getAttribute('data-joren-eid') || inp.id || ('f_' + c),
                        field_type: inp.getAttribute('type') || inp.tagName.toLowerCase(),
                        placeholder: inp.getAttribute('placeholder') || undefined
                    });
                }
                forms.push({
                    id: form.id || undefined,
                    name: form.name || undefined,
                    action: form.action || undefined,
                    method: (form.method || 'GET').toUpperCase(),
                    controls: controls
                });
            }

            var bodyText = (document.body ? document.body.innerText : '').trim().slice(0, 50000);

            return {
                url: window.location.href,
                title: document.title,
                visible_text: bodyText,
                interactive_elements: interactive,
                headings: headings,
                links: links,
                forms: forms,
                timestamp: Date.now()
            };
        })()
    "#;

    if let Ok(eval_val) = eval_script(&id, script) {
        if eval_val.is_object() {
            let mut obj = eval_val;
            if let Some(m) = obj.as_object_mut() {
                m.insert("tab_id".to_string(), serde_json::json!(id));
                if let Some(t) = m.get("title").and_then(|t| t.as_str()) {
                    if !t.is_empty() {
                        let mut guard = state().lock().unwrap();
                        if let Some(tab) = guard.tabs.iter_mut().find(|x| x.id == id) {
                            tab.title = t.to_string();
                        }
                    }
                }
            }
            return Ok(obj);
        }
    }

    let effective_title = if initial_title != "New Tab" && !initial_title.is_empty() {
        initial_title
    } else if let Some(extracted) = extract_title_from_url(&url) {
        extracted
    } else {
        initial_title
    };

    Ok(serde_json::json!({
        "tab_id": id,
        "url": url,
        "title": effective_title,
        "visible_text": format!("{effective_title}\n{url}"),
        "interactive_elements": [],
        "headings": [
            { "level": 1, "text": effective_title }
        ],
        "links": [
            { "text": effective_title, "href": url, "visible": true, "is_external": false }
        ],
        "forms": [],
        "timestamp": now_ms()
    }))
}

pub fn click_element(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let element_id = args.get("elementId").or_else(|| args.get("element_id")).and_then(|v| v.as_str()).unwrap_or("");
    if element_id.is_empty() {
        return Err("click_element requires elementId".to_string());
    }
    let eid_json = js_string_literal(element_id);
    let script = format!(
        r#"(function(){{
            var q = {eid_json};
            var t = null;
            try {{ t = document.querySelector(q); }} catch(e) {{}}
            if (!t) {{
                var esc = (window.CSS && CSS.escape) ? CSS.escape(q) : q.replace(/"/g, '\\"');
                t = document.querySelector('[data-joren-eid="' + esc + '"]') || document.getElementById(q);
            }}
            if (!t) return {{ found: false }};
            t.scrollIntoView({{ block: 'center', inline: 'center', behavior: 'instant' }});
            t.focus();
            t.click();
            return {{ found: true }};
        }})()"#
    );
    match eval_script(&id, &script)? {
        v if v.get("found").and_then(|f| f.as_bool()) == Some(false) => {
            Err(format!("Element '{}' not found in tab '{}'", element_id, id))
        }
        _ => {
            Ok(serde_json::json!({
                "success": true,
                "action": "click",
                "tab_id": id,
                "element_id": element_id,
                "page_changed": true,
                "url_changed": false
            }))
        }
    }
}

pub fn type_element(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let element_id = args.get("elementId").or_else(|| args.get("element_id")).and_then(|v| v.as_str()).unwrap_or("");
    if element_id.is_empty() {
        return Err("type_element requires elementId".to_string());
    }
    let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
    let clear_first = args.get("clearFirst").and_then(|v| v.as_bool()).unwrap_or(true);
    let eid_json = js_string_literal(element_id);
    let text_json = js_string_literal(text);
    let script = format!(
        r#"(function(){{
            var q = {eid_json};
            var txt = {text_json};
            var t = null;
            try {{ t = document.querySelector(q); }} catch(e) {{}}
            if (!t) {{
                var esc = (window.CSS && CSS.escape) ? CSS.escape(q) : q.replace(/"/g, '\\"');
                t = document.querySelector('[data-joren-eid="' + esc + '"]') || document.getElementById(q);
            }}
            if (!t) return {{ found: false }};
            t.focus();
            var nextVal = {clear_flag} ? txt : ((t.value || '') + txt);
            try {{
                var proto = t.tagName === 'TEXTAREA' ? window.HTMLTextAreaElement.prototype : window.HTMLInputElement.prototype;
                var setter = Object.getOwnPropertyDescriptor(proto, 'value');
                if (setter && setter.set) {{ setter.set.call(t, nextVal); }} else {{ t.value = nextVal; }}
            }} catch(_) {{ t.value = nextVal; }}
            t.dispatchEvent(new Event('input', {{ bubbles: true }}));
            t.dispatchEvent(new Event('change', {{ bubbles: true }}));
            return {{ found: true }};
        }})()"#,
        clear_flag = if clear_first { "true" } else { "false" }
    );
    match eval_script(&id, &script)? {
        v if v.get("found").and_then(|f| f.as_bool()) == Some(false) => {
            Err(format!("Element '{}' not found in tab '{}'", element_id, id))
        }
        _ => {
            Ok(serde_json::json!({
                "success": true,
                "action": "type",
                "tab_id": id,
                "element_id": element_id,
                "page_changed": true,
                "url_changed": false
            }))
        }
    }
}

pub fn select_option(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let element_id = args.get("elementId").or_else(|| args.get("element_id")).and_then(|v| v.as_str()).unwrap_or("");
    if element_id.is_empty() {
        return Err("select_option requires elementId".to_string());
    }
    let value = args.get("value").and_then(|v| v.as_str()).unwrap_or("");
    let eid_json = js_string_literal(element_id);
    let val_json = js_string_literal(value);
    let script = format!(
        r#"(function(){{
            var q = {eid_json};
            var t = null;
            try {{ t = document.querySelector(q); }} catch(e) {{}}
            if (!t) {{
                var esc = (window.CSS && CSS.escape) ? CSS.escape(q) : q.replace(/"/g, '\\"');
                t = document.querySelector('[data-joren-eid="' + esc + '"]') || document.getElementById(q);
            }}
            if (!t) return {{ found: false }};
            t.value = {val_json};
            t.dispatchEvent(new Event('change', {{ bubbles: true }}));
            return {{ found: true }};
        }})()"#
    );
    match eval_script(&id, &script)? {
        v if v.get("found").and_then(|f| f.as_bool()) == Some(false) => {
            Err(format!("Element '{}' not found in tab '{}'", element_id, id))
        }
        _ => {
            Ok(serde_json::json!({
                "success": true,
                "action": "select_option",
                "tab_id": id,
                "element_id": element_id,
                "page_changed": true,
                "url_changed": false
            }))
        }
    }
}

pub fn focus_element(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let element_id = args.get("elementId").or_else(|| args.get("element_id")).and_then(|v| v.as_str()).unwrap_or("");
    if element_id.is_empty() {
        return Err("focus_element requires elementId".to_string());
    }
    let eid_json = js_string_literal(element_id);
    let script = format!(
        r#"(function(){{
            var q = {eid_json};
            var t = null;
            try {{ t = document.querySelector(q); }} catch(e) {{}}
            if (!t) {{
                var esc = (window.CSS && CSS.escape) ? CSS.escape(q) : q.replace(/"/g, '\\"');
                t = document.querySelector('[data-joren-eid="' + esc + '"]') || document.getElementById(q);
            }}
            if (!t) return {{ found: false }};
            t.focus();
            return {{ found: true }};
        }})()"#
    );
    match eval_script(&id, &script)? {
        v if v.get("found").and_then(|f| f.as_bool()) == Some(false) => {
            Err(format!("Element '{}' not found in tab '{}'", element_id, id))
        }
        _ => {
            Ok(serde_json::json!({
                "success": true,
                "action": "focus",
                "tab_id": id,
                "element_id": element_id,
                "page_changed": false,
                "url_changed": false
            }))
        }
    }
}

pub fn scroll(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let dy = if let Some(direction) = args.get("direction").and_then(|v| v.as_str()) {
        let amt = args.get("amount").and_then(|v| v.as_f64()).unwrap_or(400.0) as i32;
        if direction.eq_ignore_ascii_case("up") { -amt } else { amt }
    } else {
        args.get("deltaY").and_then(|v| v.as_f64()).unwrap_or(400.0) as i32
    };
    let _ = run_script(args, format!("window.scrollBy(0,{dy});"));
    Ok(serde_json::json!({
        "success": true,
        "action": "scroll",
        "tab_id": id,
        "page_changed": true,
        "url_changed": false
    }))
}

pub fn press_key(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let key = args.get("key").and_then(|v| v.as_str()).unwrap_or("Enter");
    let vk: c_int = match key {
        "Enter" | "Return" => 0x0D,
        "Escape" | "Esc" => 0x1B,
        "Tab" => 0x09,
        "Backspace" => 0x08,
        "Delete" => 0x2E,
        "ArrowUp" => 0x26,
        "ArrowDown" => 0x28,
        "ArrowLeft" => 0x25,
        "ArrowRight" => 0x27,
        "Home" => 0x24,
        "End" => 0x23,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "Space" | " " => 0x20,
        _ => 0x0D,
    };
    let id_clone = id.clone();
    let _ = run_on_ui(move || {
        let ptr = state().lock().unwrap().tabs.iter().find(|t| t.id == id_clone).map(|t| t.browser).unwrap_or(0);
        if ptr != 0 {
            unsafe {
                let b = ptr as *mut _cef_browser_t;
                if let Some(gh) = (*b).get_host {
                    let host = gh(b);
                    if !host.is_null() {
                        if let Some(send_key) = (*host).send_key_event {
                            let mut ev_down: cef_key_event_t = std::mem::zeroed();
                            ev_down.size = std::mem::size_of::<cef_key_event_t>();
                            ev_down.type_ = cef_key_event_type_t::KEYEVENT_RAWKEYDOWN;
                            ev_down.windows_key_code = vk;
                            send_key(host, &ev_down);
                            if vk == 0x0D || vk == 0x20 {
                                let mut ev_ch: cef_key_event_t = std::mem::zeroed();
                                ev_ch.size = std::mem::size_of::<cef_key_event_t>();
                                ev_ch.type_ = cef_key_event_type_t::KEYEVENT_CHAR;
                                ev_ch.windows_key_code = vk;
                                ev_ch.character = vk as u16;
                                send_key(host, &ev_ch);
                            }
                            let mut ev_up: cef_key_event_t = std::mem::zeroed();
                            ev_up.size = std::mem::size_of::<cef_key_event_t>();
                            ev_up.type_ = cef_key_event_type_t::KEYEVENT_KEYUP;
                            ev_up.windows_key_code = vk;
                            send_key(host, &ev_up);
                        }
                        if let Some(rel) = (*host).base.release {
                            rel(&mut (*host).base);
                        }
                    }
                }
            }
        }
    });
    let key_json = js_string_literal(key);
    let _ = run_script(
        args,
        format!("document.activeElement&&document.activeElement.dispatchEvent(new KeyboardEvent('keydown',{{key:{key_json},bubbles:true}}));"),
    );
    Ok(serde_json::json!({
        "success": true,
        "action": format!("press_key_{key}"),
        "tab_id": id,
        "page_changed": true,
        "url_changed": false
    }))
}

pub fn wait_for_condition(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let condition = args.get("condition").and_then(|v| v.as_str()).unwrap_or("page_loaded");
    let target = args.get("target").or_else(|| args.get("expected")).and_then(|v| v.as_str()).unwrap_or("");
    let timeout_ms = args.get("timeout_ms").or_else(|| args.get("timeout")).and_then(|v| v.as_u64()).unwrap_or(5000);

    let start = std::time::Instant::now();
    let target_json = js_string_literal(target);

    let check_script = match condition {
        "element_text" => {
            let sel = args.get("selector").or_else(|| args.get("target")).and_then(|v| v.as_str()).unwrap_or("");
            let exp = args.get("expected_text").or_else(|| args.get("expected")).and_then(|v| v.as_str()).unwrap_or("");
            let sel_json = js_string_literal(sel);
            let exp_json = js_string_literal(exp);
            format!(
                r#"(function() {{
                    var q = {sel_json};
                    var el = null;
                    try {{ el = document.querySelector(q); }} catch(e) {{}}
                    if (!el) {{
                        var esc = (window.CSS && CSS.escape) ? CSS.escape(q) : q.replace(/"/g, '\\"');
                        el = document.querySelector('[data-joren-eid="' + esc + '"]') || document.getElementById(q);
                    }}
                    if (!el) return false;
                    return (el.innerText || el.value || '').includes({exp_json});
                }})()"#
            )
        },
        "element_exists" => format!(
            r#"(function() {{
                var q = {target_json};
                var el = null;
                try {{ el = document.querySelector(q); }} catch(e) {{}}
                if (!el) {{
                    var esc = (window.CSS && CSS.escape) ? CSS.escape(q) : q.replace(/"/g, '\\"');
                    el = document.querySelector('[data-joren-eid="' + esc + '"]') || document.getElementById(q);
                }}
                return !!el;
            }})()"#
        ),
        "element_visible" => format!(
            r#"(function() {{
                var q = {target_json};
                var el = null;
                try {{ el = document.querySelector(q); }} catch(e) {{}}
                if (!el) {{
                    var esc = (window.CSS && CSS.escape) ? CSS.escape(q) : q.replace(/"/g, '\\"');
                    el = document.querySelector('[data-joren-eid="' + esc + '"]') || document.getElementById(q);
                }}
                if (!el) return false;
                var r = el.getBoundingClientRect();
                return r.width > 0 && r.height > 0;
            }})()"#
        ),
        "url_contains" => format!("window.location.href.includes({target_json})"),
        "url_matches" => format!("window.location.href === {target_json}"),
        _ => "document.readyState === 'complete'".to_string(),
    };

    while start.elapsed().as_millis() < timeout_ms as u128 {
        if let Ok(res) = eval_script(&id, &check_script) {
            if res.as_bool() == Some(true) {
                return Ok(serde_json::json!({
                    "success": true,
                    "action": "wait",
                    "tab_id": id,
                    "condition": condition,
                    "elapsed_ms": start.elapsed().as_millis()
                }));
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }

    Err(format!(
        "Timed out waiting for condition '{}' (target='{}') after {}ms in tab '{}'",
        condition, target, timeout_ms, id
    ))
}

pub fn screenshot_tab(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args).unwrap_or_else(|_| "active".to_string());

    // 1. Try modern DevTools Page.captureScreenshot first
    let devtools_res = send_devtools_cmd(&id, "Page.captureScreenshot", serde_json::json!({ "format": "png" }), 4000);
    if let Ok(res) = devtools_res {
        if let Some(b64) = res.get("data").and_then(|d| d.as_str()) {
            return Ok(serde_json::json!({
                "tab_id": id,
                "data_url": format!("data:image/png;base64,{}", b64),
                "width": 1280,
                "height": 720,
            }));
        }
    }

    // 2. Fallback to tab HWND GDI capture (strictly isolated to the tab window, never full desktop)
    #[cfg(target_os = "windows")]
    {
        let tab_hwnd = {
            let guard = state().lock().unwrap();
            guard.tabs.iter().find(|t| t.id == id).map(|t| t.hwnd).unwrap_or(0)
        };
        if tab_hwnd != 0 {
            if let Ok((png_bytes, w, h)) = capture_tab_hwnd(tab_hwnd) {
                let base64_str = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &png_bytes);
                return Ok(serde_json::json!({
                    "tab_id": id,
                    "data_url": format!("data:image/png;base64,{}", base64_str),
                    "width": w,
                    "height": h,
                }));
            }
        }
    }

    Err(format!("Failed to capture screenshot for tab '{}'", id))
}

pub fn zoom_set(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let level = args.get("level").or_else(|| args.get("zoom")).and_then(|v| v.as_f64()).unwrap_or(1.0);
    let mut guard = state().lock().unwrap();
    if let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == id) {
        tab.zoom_level = level;
    }
    drop(guard);
    let _ = run_script(args, format!("document.body.style.zoom={level};"));
    Ok(serde_json::json!({ "success": true, "zoom": level }))
}

pub fn zoom_in(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let mut lvl = 1.0;
    {
        let mut guard = state().lock().unwrap();
        if let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == id) {
            tab.zoom_level = (tab.zoom_level + 0.1).min(3.0);
            lvl = tab.zoom_level;
        }
    }
    let _ = run_script(args, format!("document.body.style.zoom={lvl};"));
    Ok(serde_json::json!({ "success": true, "zoom": lvl }))
}

pub fn zoom_out(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let mut lvl = 1.0;
    {
        let mut guard = state().lock().unwrap();
        if let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == id) {
            tab.zoom_level = (tab.zoom_level - 0.1).max(0.3);
            lvl = tab.zoom_level;
        }
    }
    let _ = run_script(args, format!("document.body.style.zoom={lvl};"));
    Ok(serde_json::json!({ "success": true, "zoom": lvl }))
}

pub fn zoom_reset(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    {
        let mut guard = state().lock().unwrap();
        if let Some(tab) = guard.tabs.iter_mut().find(|t| t.id == id) {
            tab.zoom_level = 1.0;
        }
    }
    let _ = run_script(args, "document.body.style.zoom=1.0;".to_string());
    Ok(serde_json::json!({ "success": true, "zoom": 1.0 }))
}

pub fn find_in_page(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let query = args.get("query").or_else(|| args.get("text")).and_then(|v| v.as_str()).unwrap_or("");
    let forward = args.get("forward").and_then(|v| v.as_bool()).unwrap_or(true);
    let case_sensitive = args.get("caseSensitive").and_then(|v| v.as_bool()).unwrap_or(false);
    let query_json = js_string_literal(query);
    let script = format!(
        r#"(function(){{
            var q={query_json}; if(!q) return {{match_found:false,matches_count:0,active_match_ordinal:0}};
            var bodyText = document.body ? (document.body.innerText || '') : '';
            var flags = {cs} ? 'g' : 'gi';
            var rx = new RegExp(q.replace(/[.*+?^${{}}()|[\]\\]/g, '\\$&'), flags);
            var count = (bodyText.match(rx) || []).length;
            var ok = window.find(q, {cs}, {back}, true);
            return {{ match_found: ok || count > 0, matches_count: count, active_match_ordinal: count > 0 ? 1 : 0 }};
        }})()"#,
        cs = if case_sensitive { "true" } else { "false" },
        back = if forward { "false" } else { "true" }
    );
    if let Ok(res) = eval_script(&id, &script) {
        return Ok(serde_json::json!({
            "success": true,
            "match_found": res.get("match_found").and_then(|v| v.as_bool()).unwrap_or(false),
            "matches_count": res.get("matches_count").and_then(|v| v.as_i64()).unwrap_or(0),
            "active_match_ordinal": res.get("active_match_ordinal").and_then(|v| v.as_i64()).unwrap_or(0),
        }));
    }
    Ok(serde_json::json!({ "success": true, "match_found": false, "matches_count": 0, "active_match_ordinal": 0 }))
}

pub fn clear_find(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = run_script(args, "window.getSelection().removeAllRanges();".to_string());
    Ok(serde_json::json!({ "success": true }))
}

pub fn print_tab(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = run_script(args, "window.print();".to_string());
    Ok(serde_json::json!({ "success": true }))
}

pub fn save_page_html(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    if let Ok(res) = eval_script(&id, "document.documentElement ? document.documentElement.outerHTML : ''") {
        if let Some(html) = res.as_str() {
            if !html.is_empty() {
                return Ok(serde_json::Value::String(html.to_string()));
            }
        }
    }
    let guard = state().lock().unwrap();
    let tab = guard.tabs.iter().find(|t| t.id == id).ok_or("Tab not found")?;
    let safe_title = html_escape(&tab.title);
    let safe_url = html_escape(&tab.url);
    let html = format!("<!DOCTYPE html><html><head><title>{}</title></head><body><h1>{}</h1><p>{}</p></body></html>", safe_title, safe_title, safe_url);
    Ok(serde_json::Value::String(html))
}

pub fn open_link_tab(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let url = args
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://example.com")
        .trim()
        .to_string();
    if url.is_empty() {
        return Err("open_link_tab requires a non-empty url".to_string());
    }
    if match_allowed_internal_route(&url).is_none() {
        if let Some(reason) = is_forbidden_url_scheme(&url) {
            return Err(reason.to_string());
        }
    }
    let bounds = bounds_from(args.get("bounds"));
    let new_id = next_tab_id();
    run_on_ui(move || create_tab_on_ui(new_id, url, bounds, "profile_default".to_string()))?
}

pub fn reader_extract(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let id = active_or(args)?;
    let script = r#"(function(){
        function escHtml(s){ return String(s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;').replace(/'/g,'&#39;'); }
        var title = document.title || '';
        var article = document.querySelector('article, main, [role="main"]') || document.body;
        var text = article ? (article.innerText || '').trim() : '';
        var paras = Array.from((article || document).querySelectorAll('h1,h2,h3,p,li')).map(function(el){
            var tag = el.tagName.toLowerCase();
            var content = (el.innerText || '').trim();
            return content ? '<' + tag + '>' + escHtml(content) + '</' + tag + '>' : '';
        }).filter(Boolean).slice(0, 120).join('');
        return { title: title, content_html: paras || ('<p>' + escHtml(text.slice(0, 8000)) + '</p>'), text_content: text.slice(0, 20000), length: text.length };
    })()"#;
    if let Ok(res) = eval_script(&id, script) {
        let title = res.get("title").and_then(|v| v.as_str()).unwrap_or("Reader Article").to_string();
        let html = res.get("content_html").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let text = res.get("text_content").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let length = res.get("length").and_then(|v| v.as_u64()).unwrap_or(0);
        return Ok(serde_json::json!({
            "title": if title.is_empty() { "Reader Article" } else { &title },
            "byline": "Joren Reader",
            "content": html,
            "content_html": html,
            "text_content": text,
            "length": length
        }));
    }
    let guard = state().lock().unwrap();
    let tab = guard.tabs.iter().find(|t| t.id == id).ok_or("Tab not found")?;
    let safe_url_html = format!("<p>{}</p>", html_escape(&tab.url));
    Ok(serde_json::json!({
        "title": if tab.title.is_empty() { "Reader Article" } else { &tab.title },
        "byline": "Joren Reader",
        "content": safe_url_html,
        "content_html": safe_url_html,
        "text_content": tab.url.clone(),
        "length": tab.url.len()
    }))
}

pub fn reader_mode_enter(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = run_script(args, "document.body.classList.add('joren-reader-mode');".to_string());
    Ok(serde_json::json!({ "success": true, "reader_mode": true }))
}

pub fn reader_mode_exit(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    let _ = run_script(args, "document.body.classList.remove('joren-reader-mode');".to_string());
    Ok(serde_json::json!({ "success": true, "reader_mode": false }))
}

pub fn reader_mode_get(args: &serde_json::Value) -> Result<serde_json::Value, String> {
    reader_extract(args)
}

/// Unified dispatcher for the 22 extended Playwright-parity CDP/DOM browser tools.
pub fn execute_playwright_op(
    op: &str,
    args: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let tid = if let Some(t) = args.get("tab_id").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
        t.to_string()
    } else {
        active_or(args)?
    };

    match op {
        "snapshot" => {
            let max_elems = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(120).min(300);
            let script = format!(
                r#"(function(){{
                    var els = Array.from(document.querySelectorAll('a,button,input,select,textarea,[role="button"],[role="link"],[role="textbox"],h1,h2,h3,form'));
                    var list = els.slice(0, {limit}).map(function(el, i){{
                        var r = el.getBoundingClientRect();
                        return {{
                            index: i,
                            tag: el.tagName.toLowerCase(),
                            role: el.getAttribute('role') || '',
                            id: el.id || '',
                            name: el.getAttribute('name') || '',
                            type: el.getAttribute('type') || '',
                            text: (el.innerText || el.value || el.getAttribute('aria-label') || el.getAttribute('placeholder') || '').trim().slice(0, 120),
                            href: el.getAttribute('href') || '',
                            visible: r.width > 0 && r.height > 0,
                            rect: {{ x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) }}
                        }};
                    }});
                    return {{
                        url: location.href,
                        title: document.title,
                        viewport: {{ width: window.innerWidth, height: window.innerHeight, scrollX: window.scrollX, scrollY: window.scrollY }},
                        element_count: list.length,
                        elements: list
                    }};
                }})()"#,
                limit = max_elems
            );
            eval_script(&tid, &script)
        }

        "get_html" => {
            if let Some(sel) = args.get("selector").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                let sel_json = serde_json::to_string(sel).unwrap_or_else(|_| "\"\"".to_string());
                let script = format!(
                    "(function(){{ var el = document.querySelector({}); return {{ found: !!el, html: el ? el.outerHTML : null }}; }})()",
                    sel_json
                );
                eval_script(&tid, &script)
            } else {
                let html = eval_script(&tid, "document.documentElement ? document.documentElement.outerHTML : ''")?;
                Ok(serde_json::json!({ "found": true, "html": html }))
            }
        }

        "extract_text" => {
            let max_chars = args.get("max_chars").and_then(|v| v.as_u64()).unwrap_or(20000);
            let sel_json = args
                .get("selector")
                .and_then(|v| v.as_str())
                .map(|s| serde_json::to_string(s).unwrap_or_else(|_| "null".to_string()))
                .unwrap_or_else(|| "null".to_string());
            let script = format!(
                "(function(){{ var s={sel}; var el=s ? document.querySelector(s) : document.body; var t=el ? (el.innerText || el.textContent || '') : ''; return {{ found: !!el, text: t.slice(0, {cap}), total_length: t.length }}; }})()",
                sel = sel_json,
                cap = max_chars
            );
            eval_script(&tid, &script)
        }

        "query_selector" => {
            let sel = args.get("selector").and_then(|v| v.as_str()).ok_or("Missing 'selector'")?;
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(25).min(100);
            let sel_json = serde_json::to_string(sel).unwrap_or_else(|_| "\"\"".to_string());
            let script = format!(
                r#"(function(){{
                    var items = Array.from(document.querySelectorAll({sel})).slice(0, {limit}).map(function(el){{
                        var r = el.getBoundingClientRect();
                        return {{
                            tag: el.tagName.toLowerCase(),
                            id: el.id || '',
                            className: String(el.className || ''),
                            text: (el.innerText || el.value || '').trim().slice(0, 200),
                            href: el.getAttribute('href') || '',
                            visible: r.width > 0 && r.height > 0,
                            rect: {{ x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) }}
                        }};
                    }});
                    return {{ count: items.length, matches: items }};
                }})()"#,
                sel = sel_json,
                limit = limit
            );
            eval_script(&tid, &script)
        }

        "execute_script" => {
            let script = args.get("script").and_then(|v| v.as_str()).ok_or("Missing 'script'")?;
            let result = eval_script(&tid, script)?;
            Ok(serde_json::json!({ "success": true, "result": result }))
        }

        "hover" => {
            let sel = args
                .get("selector")
                .or_else(|| args.get("element_id"))
                .and_then(|v| v.as_str())
                .ok_or("Missing 'selector' or 'element_id'")?;
            let sel_json = serde_json::to_string(sel).unwrap_or_else(|_| "\"\"".to_string());
            let script = format!(
                r#"(function(){{
                    var q = {sel};
                    var el = document.querySelector(q) || document.getElementById(q) || document.querySelector('[data-joren-id="' + q + '"]');
                    if (!el) return null;
                    el.scrollIntoView({{ block: 'center', inline: 'center' }});
                    var r = el.getBoundingClientRect();
                    el.dispatchEvent(new MouseEvent('mouseover', {{ bubbles: true }}));
                    el.dispatchEvent(new MouseEvent('mouseenter', {{ bubbles: false }}));
                    return {{ x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) }};
                }})()"#,
                sel = sel_json
            );
            let coords = eval_script(&tid, &script)?;
            if let (Some(x), Some(y)) = (
                coords.get("x").and_then(|v| v.as_i64()),
                coords.get("y").and_then(|v| v.as_i64()),
            ) {
                let _ = send_devtools_cmd(
                    &tid,
                    "Input.dispatchMouseEvent",
                    serde_json::json!({ "type": "mouseMoved", "x": x, "y": y }),
                    2000,
                );
                Ok(serde_json::json!({ "success": true, "hovered": sel, "x": x, "y": y }))
            } else {
                Err(format!("Element '{}' not found for hover", sel))
            }
        }

        "scroll_into_view" => {
            let sel = args
                .get("selector")
                .or_else(|| args.get("element_id"))
                .and_then(|v| v.as_str())
                .ok_or("Missing 'selector'")?;
            let sel_json = serde_json::to_string(sel).unwrap_or_else(|_| "\"\"".to_string());
            let script = format!(
                r#"(function(){{
                    var q = {sel};
                    var el = document.querySelector(q) || document.getElementById(q);
                    if (!el) return {{ found: false }};
                    el.scrollIntoView({{ behavior: 'smooth', block: 'center', inline: 'center' }});
                    return {{ found: true }};
                }})()"#,
                sel = sel_json
            );
            eval_script(&tid, &script)
        }

        "highlight" => {
            let sel = args.get("selector").and_then(|v| v.as_str()).ok_or("Missing 'selector'")?;
            let ms = args.get("duration_ms").and_then(|v| v.as_u64()).unwrap_or(2000).min(10000);
            let sel_json = serde_json::to_string(sel).unwrap_or_else(|_| "\"\"".to_string());
            let script = format!(
                r#"(function(){{
                    var els = Array.from(document.querySelectorAll({sel})).slice(0, 20);
                    els.forEach(function(el){{
                        var prev = el.style.outline;
                        el.style.outline = '3px solid #22d3ee';
                        setTimeout(function(){{ el.style.outline = prev; }}, {ms});
                    }});
                    return {{ highlighted: els.length }};
                }})()"#,
                sel = sel_json,
                ms = ms
            );
            eval_script(&tid, &script)
        }

        "fill_form" => {
            let fields = args.get("fields").ok_or("Missing 'fields'")?;
            let fields_json = serde_json::to_string(fields).unwrap_or_else(|_| "[]".to_string());
            let script = format!(
                r#"(function(){{
                    var input = {fields};
                    var pairs = Array.isArray(input) ? input : Object.keys(input).map(function(k){{ return {{ selector: k, value: String(input[k]) }}; }});
                    var filled = [];
                    var skipped = [];
                    pairs.forEach(function(item){{
                        var sel = item.selector;
                        var el = document.querySelector(sel) || document.getElementById(sel);
                        if (!el) {{ skipped.push({{ selector: sel, reason: 'not_found' }}); return; }}
                        var t = (el.getAttribute('type') || '').toLowerCase();
                        if (t === 'password') {{ skipped.push({{ selector: sel, reason: 'password_blocked' }}); return; }}
                        var proto = el.tagName === 'TEXTAREA' ? window.HTMLTextAreaElement.prototype : window.HTMLInputElement.prototype;
                        var setter = Object.getOwnPropertyDescriptor(proto, 'value');
                        if (setter && setter.set) setter.set.call(el, item.value);
                        else el.value = item.value;
                        el.dispatchEvent(new Event('input', {{ bubbles: true }}));
                        el.dispatchEvent(new Event('change', {{ bubbles: true }}));
                        filled.push(sel);
                    }});
                    return {{ filled: filled, skipped: skipped }};
                }})()"#,
                fields = fields_json
            );
            eval_script(&tid, &script)
        }

        "drag_drop" => {
            let src = args.get("source_selector").and_then(|v| v.as_str()).ok_or("Missing 'source_selector'")?;
            let dst = args.get("target_selector").and_then(|v| v.as_str()).ok_or("Missing 'target_selector'")?;
            let src_json = serde_json::to_string(src).unwrap_or_else(|_| "\"\"".to_string());
            let dst_json = serde_json::to_string(dst).unwrap_or_else(|_| "\"\"".to_string());
            let script = format!(
                r#"(function(){{
                    var s = document.querySelector({src});
                    var d = document.querySelector({dst});
                    if (!s || !d) return {{ ok: false }};
                    var sr = s.getBoundingClientRect();
                    var dr = d.getBoundingClientRect();
                    return {{
                        ok: true,
                        sx: Math.round(sr.left + sr.width/2),
                        sy: Math.round(sr.top + sr.height/2),
                        dx: Math.round(dr.left + dr.width/2),
                        dy: Math.round(dr.top + dr.height/2)
                    }};
                }})()"#,
                src = src_json,
                dst = dst_json
            );
            let pts = eval_script(&tid, &script)?;
            if pts.get("ok").and_then(|v| v.as_bool()) != Some(true) {
                return Err("Source or target element not found for drag_drop".to_string());
            }
            let sx = pts["sx"].as_i64().unwrap_or(0);
            let sy = pts["sy"].as_i64().unwrap_or(0);
            let dx = pts["dx"].as_i64().unwrap_or(0);
            let dy = pts["dy"].as_i64().unwrap_or(0);
            let _ = send_devtools_cmd(&tid, "Input.dispatchMouseEvent", serde_json::json!({"type":"mousePressed","x":sx,"y":sy,"button":"left","clickCount":1}), 2000);
            let _ = send_devtools_cmd(&tid, "Input.dispatchMouseEvent", serde_json::json!({"type":"mouseMoved","x":(sx+dx)/2,"y":(sy+dy)/2,"button":"left"}), 2000);
            let _ = send_devtools_cmd(&tid, "Input.dispatchMouseEvent", serde_json::json!({"type":"mouseMoved","x":dx,"y":dy,"button":"left"}), 2000);
            let _ = send_devtools_cmd(&tid, "Input.dispatchMouseEvent", serde_json::json!({"type":"mouseReleased","x":dx,"y":dy,"button":"left","clickCount":1}), 2000);
            Ok(serde_json::json!({ "success": true, "from": { "x": sx, "y": sy }, "to": { "x": dx, "y": dy } }))
        }

        "upload_file" => {
            let sel = args.get("selector").and_then(|v| v.as_str()).ok_or("Missing 'selector'")?;
            let path = args.get("file_path").and_then(|v| v.as_str()).ok_or("Missing 'file_path'")?;
            if !std::path::Path::new(path).exists() {
                return Err(format!("Local file does not exist: {}", path));
            }
            let doc = send_devtools_cmd(&tid, "DOM.getDocument", serde_json::json!({ "depth": 0 }), 3000)?;
            let root_id = doc
                .pointer("/root/nodeId")
                .and_then(|v| v.as_i64())
                .ok_or("Failed to obtain DOM root nodeId")?;
            let q = send_devtools_cmd(&tid, "DOM.querySelector", serde_json::json!({ "nodeId": root_id, "selector": sel }), 3000)?;
            let node_id = q
                .get("nodeId")
                .and_then(|v| v.as_i64())
                .filter(|&id| id > 0)
                .ok_or_else(|| format!("File input '{}' not found", sel))?;
            send_devtools_cmd(&tid, "DOM.setFileInputFiles", serde_json::json!({ "nodeId": node_id, "files": [path] }), 3000)?;
            Ok(serde_json::json!({ "success": true, "selector": sel, "file_path": path }))
        }

        "handle_dialog" => {
            let accept = args.get("accept").and_then(|v| v.as_bool()).unwrap_or(true);
            let prompt_text = args.get("prompt_text").and_then(|v| v.as_str());
            let mut params = serde_json::json!({ "accept": accept });
            if let Some(pt) = prompt_text {
                params["promptText"] = serde_json::Value::String(pt.to_string());
            }
            let res = send_devtools_cmd(&tid, "Page.handleJavaScriptDialog", params, 3000);
            Ok(serde_json::json!({ "success": res.is_ok(), "accept": accept }))
        }

        "save_pdf" => {
            let filename = args
                .get("filename")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("joren_page_export.pdf");
            let clean_name = std::path::Path::new(filename)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("joren_page_export.pdf");
            let pdf_res = send_devtools_cmd(
                &tid,
                "Page.printToPDF",
                serde_json::json!({ "printBackground": true }),
                12000,
            )?;
            let b64 = pdf_res
                .get("data")
                .and_then(|v| v.as_str())
                .ok_or("CDP printToPDF returned no PDF data")?;
            use base64::Engine as _;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .map_err(|e| format!("Failed decoding PDF base64: {}", e))?;
            let downloads = std::env::var_os("USERPROFILE")
                .map(|h| std::path::PathBuf::from(h).join("Downloads"))
                .unwrap_or_else(std::env::temp_dir);
            let _ = std::fs::create_dir_all(&downloads);
            let dest = downloads.join(clean_name);
            std::fs::write(&dest, &bytes).map_err(|e| format!("Failed writing PDF: {}", e))?;
            Ok(serde_json::json!({
                "success": true,
                "saved_path": dest.to_string_lossy(),
                "bytes": bytes.len()
            }))
        }

        "get_cookies" => {
            let mut params = serde_json::json!({});
            if let Some(url) = args.get("url").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                params["urls"] = serde_json::json!([url]);
            }
            send_devtools_cmd(&tid, "Network.getCookies", params, 3000)
        }

        "set_cookie" => {
            let name = args.get("name").and_then(|v| v.as_str()).ok_or("Missing 'name'")?;
            let value = args.get("value").and_then(|v| v.as_str()).ok_or("Missing 'value'")?;
            let mut params = serde_json::json!({ "name": name, "value": value });
            if let Some(u) = args.get("url").and_then(|v| v.as_str()) {
                params["url"] = serde_json::json!(u);
            }
            if let Some(d) = args.get("domain").and_then(|v| v.as_str()) {
                params["domain"] = serde_json::json!(d);
            }
            if let Some(p) = args.get("path").and_then(|v| v.as_str()) {
                params["path"] = serde_json::json!(p);
            }
            send_devtools_cmd(&tid, "Network.setCookie", params, 3000)
        }

        "clear_cookies" => {
            send_devtools_cmd(&tid, "Network.clearBrowserCookies", serde_json::json!({}), 3000)?;
            Ok(serde_json::json!({ "success": true, "cleared": true }))
        }

        "get_storage" => {
            let (kind, obj) = match args.get("storage_type").and_then(|v| v.as_str()).unwrap_or("local") {
                "local" => ("local", "localStorage"),
                "session" => ("session", "sessionStorage"),
                other => return Err(format!("Unsupported storage_type '{}'; expected 'local' or 'session'", other)),
            };
            let script = format!(
                "(function(){{ var s = window.{obj}; var out = {{}}; for (var i=0;i<s.length;i++){{ var k=s.key(i); out[k]=s.getItem(k); }} return {{ storage_type: '{kind}', entries: out }}; }})()",
                obj = obj,
                kind = kind
            );
            eval_script(&tid, &script)
        }

        "set_storage" => {
            let obj = match args.get("storage_type").and_then(|v| v.as_str()).unwrap_or("local") {
                "local" => "localStorage",
                "session" => "sessionStorage",
                other => return Err(format!("Unsupported storage_type '{}'; expected 'local' or 'session'", other)),
            };
            let key = args.get("key").and_then(|v| v.as_str()).ok_or("Missing 'key'")?;
            let value = args.get("value").and_then(|v| v.as_str()).ok_or("Missing 'value'")?;
            let kj = js_string_literal(key);
            let vj = js_string_literal(value);
            let script = format!(
                "(function(){{ window.{obj}.setItem({kj}, {vj}); return {{ success: true }}; }})()",
                obj = obj,
                kj = kj,
                vj = vj
            );
            eval_script(&tid, &script)
        }

        "clear_storage" => {
            let obj = match args.get("storage_type").and_then(|v| v.as_str()).unwrap_or("local") {
                "local" => "localStorage",
                "session" => "sessionStorage",
                other => return Err(format!("Unsupported storage_type '{}'; expected 'local' or 'session'", other)),
            };
            let script = format!("(function(){{ window.{}.clear(); return {{ success: true, cleared: true }}; }})()", obj);
            eval_script(&tid, &script)
        }

        "emulate_device" => {
            if args.get("reset").and_then(|v| v.as_bool()).unwrap_or(false) {
                let _ = send_devtools_cmd(&tid, "Emulation.clearDeviceMetricsOverride", serde_json::json!({}), 2000);
                return Ok(serde_json::json!({ "success": true, "reset": true }));
            }
            let width = args.get("width").and_then(|v| v.as_i64()).unwrap_or(390);
            let height = args.get("height").and_then(|v| v.as_i64()).unwrap_or(844);
            let mobile = args.get("mobile").and_then(|v| v.as_bool()).unwrap_or(width < 768);
            let scale = args.get("scale").and_then(|v| v.as_f64()).unwrap_or(2.0);
            let _ = send_devtools_cmd(
                &tid,
                "Emulation.setDeviceMetricsOverride",
                serde_json::json!({
                    "width": width,
                    "height": height,
                    "deviceScaleFactor": scale,
                    "mobile": mobile
                }),
                3000,
            )?;
            Ok(serde_json::json!({ "success": true, "width": width, "height": height, "mobile": mobile }))
        }

        "emulate_media" => {
            let color_scheme = args.get("color_scheme").and_then(|v| v.as_str()).unwrap_or("dark");
            let media = args.get("media").and_then(|v| v.as_str()).unwrap_or("screen");
            let _ = send_devtools_cmd(
                &tid,
                "Emulation.setEmulatedMedia",
                serde_json::json!({
                    "media": media,
                    "features": [{ "name": "prefers-color-scheme", "value": color_scheme }]
                }),
                2000,
            )?;
            Ok(serde_json::json!({ "success": true, "media": media, "color_scheme": color_scheme }))
        }

        "set_offline" => {
            let offline = args.get("offline").and_then(|v| v.as_bool()).unwrap_or(false);
            let _ = send_devtools_cmd(
                &tid,
                "Network.emulateNetworkConditions",
                serde_json::json!({
                    "offline": offline,
                    "latency": if offline { 0 } else { 20 },
                    "downloadThroughput": if offline { 0 } else { -1 },
                    "uploadThroughput": if offline { 0 } else { -1 }
                }),
                2000,
            )?;
            Ok(serde_json::json!({ "success": true, "offline": offline }))
        }

        other => Err(format!("Unsupported Playwright CEF operation '{}'", other)),
    }
}
