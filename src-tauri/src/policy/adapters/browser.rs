use crate::policy::context::PolicyContext;
use crate::policy::types::{
    ActionRequest, ActionTarget, PolicyConstraints, PolicyOutcome, RiskLevel,
};

/// Evaluates browser automation actions and DOM interaction proposals.
pub struct BrowserAdapter;

fn sanitize_url_for_scheme_check(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .collect::<String>()
        .to_lowercase()
}

fn is_safe_data_uri(normalized: &str) -> bool {
    const SAFE_DATA_PREFIXES: &[&str] = &[
        "data:image/png",
        "data:image/jpeg",
        "data:image/jpg",
        "data:image/gif",
        "data:image/webp",
        "data:image/bmp",
        "data:text/plain",
    ];
    SAFE_DATA_PREFIXES.iter().any(|prefix| {
        normalized.strip_prefix(prefix).map_or(false, |rest| {
            rest.is_empty() || rest.starts_with(';') || rest.starts_with(',')
        })
    })
}

fn extract_url_host(normalized_http_url: &str) -> Option<String> {
    let without_scheme = normalized_http_url
        .strip_prefix("https://")
        .or_else(|| normalized_http_url.strip_prefix("http://"))?;
    let authority = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, hp)| hp)
        .unwrap_or(authority);
    if host_port.is_empty() {
        return None;
    }
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        // IPv6 literal
        rest.split(']').next()?.to_string()
    } else {
        host_port
            .split(':')
            .next()
            .unwrap_or("")
            .trim_end_matches('.')
            .to_string()
    };
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

fn host_matches_pattern(host: &str, pattern: &str) -> bool {
    let mut p = pattern.trim().to_lowercase();
    if let Some(rest) = p.strip_prefix("https://").or_else(|| p.strip_prefix("http://")) {
        p = rest.split(['/', '?', '#']).next().unwrap_or("").to_string();
    }
    let p = p
        .trim_start_matches("*.")
        .trim_start_matches('.')
        .trim_end_matches('.');
    if p.is_empty() {
        return false;
    }
    host == p || host.ends_with(&format!(".{}", p))
}

impl BrowserAdapter {
    /// Evaluates a navigation URL against scheme, network, and domain policy constraints.
    pub fn evaluate_url(
        target_url: &str,
        constraints: &PolicyConstraints,
    ) -> (RiskLevel, PolicyOutcome, String) {
        let lower_url = sanitize_url_for_scheme_check(target_url);

        // Prohibit dangerous URI schemes (after stripping control chars and whitespace)
        if lower_url.starts_with("javascript:") {
            return (
                RiskLevel::Critical,
                PolicyOutcome::Blocked,
                "Arbitrary JavaScript execution via javascript: URL scheme is strictly prohibited."
                    .to_string(),
            );
        }

        if lower_url.starts_with("file:") {
            return (
                RiskLevel::Critical,
                PolicyOutcome::Blocked,
                "Local filesystem navigation via file: URL scheme is strictly prohibited."
                    .to_string(),
            );
        }

        if lower_url.starts_with("vbscript:") {
            return (
                RiskLevel::Critical,
                PolicyOutcome::Blocked,
                "Unsafe script execution URI scheme (vbscript:) is prohibited.".to_string(),
            );
        }

        if lower_url.starts_with("data:") {
            if !is_safe_data_uri(&lower_url) {
                return (
                    RiskLevel::Critical,
                    PolicyOutcome::Blocked,
                    "Unsafe data: URI MIME type is prohibited (blocks HTML, SVG, XHTML, JS, XML, etc.).".to_string(),
                );
            }
            return (
                RiskLevel::Low,
                PolicyOutcome::Allow,
                "Safe static data: URI permitted.".to_string(),
            );
        }

        // Check external native protocol handlers
        if !lower_url.starts_with("http://")
            && !lower_url.starts_with("https://")
            && !lower_url.starts_with("about:")
            && lower_url.contains(':')
        {
            return (
                RiskLevel::High,
                PolicyOutcome::Blocked,
                format!(
                    "External native protocol '{}' is blocked from autonomous execution.",
                    lower_url.split(':').next().unwrap_or("")
                ),
            );
        }

        if lower_url.starts_with("http://") || lower_url.starts_with("https://") {
            // Network constraint check
            if !constraints.allow_network_access {
                return (
                    RiskLevel::High,
                    PolicyOutcome::Blocked,
                    "Network access is disabled in current policy constraints.".to_string(),
                );
            }

            let Some(host) = extract_url_host(&lower_url) else {
                return (
                    RiskLevel::High,
                    PolicyOutcome::Blocked,
                    "Malformed HTTP/HTTPS URL: missing valid host.".to_string(),
                );
            };

            if constraints
                .blocked_domains
                .iter()
                .any(|d| host_matches_pattern(&host, d))
            {
                return (
                    RiskLevel::High,
                    PolicyOutcome::Blocked,
                    format!("Domain '{}' is blocked by policy constraints.", host),
                );
            }

            if !constraints.allowed_domains.is_empty()
                && !constraints
                    .allowed_domains
                    .iter()
                    .any(|d| host_matches_pattern(&host, d))
            {
                return (
                    RiskLevel::High,
                    PolicyOutcome::Blocked,
                    format!(
                        "Domain '{}' is not in the allowed_domains policy list.",
                        host
                    ),
                );
            }
        }

        (
            RiskLevel::Low,
            PolicyOutcome::Allow,
            "Standard HTTP/HTTPS navigation approved.".to_string(),
        )
    }

    pub fn evaluate(
        req: &ActionRequest,
        _ctx: &PolicyContext,
        constraints: &PolicyConstraints,
    ) -> (RiskLevel, PolicyOutcome, String) {
        let op = req.operation.trim().to_lowercase();

        // 1. Evaluate URL / Navigation Actions
        if op == "navigate"
            || op == "open_url"
            || op == "browser_open_url"
            || op == "new_tab"
            || op == "browser_new_tab"
        {
            let url_str = match &req.target {
                ActionTarget::Url(u) => Some(u.clone()),
                _ => req
                    .arguments
                    .get("url")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
            };

            if let Some(target_url) = url_str {
                return Self::evaluate_url(&target_url, constraints);
            } else if op == "new_tab" || op == "browser_new_tab" {
                return (
                    RiskLevel::Low,
                    PolicyOutcome::Allow,
                    "Opening blank new tab approved.".to_string(),
                );
            }
        }

        // 2. Read-only, Passive Observation & Low-Risk Interaction Tools
        if matches!(
            op.as_str(),
            "get_tabs"
                | "get_active_tab"
                | "observe"
                | "screenshot"
                | "switch_tab"
                | "close_tab"
                | "back"
                | "forward"
                | "reload"
                | "scroll"
                | "press_key"
                | "focus"
                | "wait"
                | "select_option"
                | "history_recent"
                | "history_search"
                | "bookmarks_list"
                | "bookmarks_search"
                | "downloads_recent"
                | "download_get"
                | "extract"
                | "snapshot"
                | "get_html"
                | "extract_text"
                | "query_selector"
                | "hover"
                | "scroll_into_view"
                | "highlight"
                | "emulate_device"
                | "emulate_media"
                | "set_offline"
        ) {
            return (
                RiskLevel::Low,
                PolicyOutcome::Allow,
                "Passive observation or standard navigation action permitted.".to_string(),
            );
        }

        // 2b. Destructive or Sensitive Storage, Cookie & Download Operations
        if matches!(
            op.as_str(),
            "get_cookies"
                | "get_storage"
                | "history_delete"
                | "history_clear"
                | "bookmark_remove"
                | "download_cancel"
                | "download_start"
                | "save_page"
                | "save_pdf"
                | "print"
                | "upload_file"
                | "execute_script"
                | "clear_cookies"
                | "clear_storage"
        ) {
            return (
                RiskLevel::High,
                PolicyOutcome::ConfirmationRequired,
                format!(
                    "Sensitive or high-consequence browser operation '{}' requires explicit operator confirmation.",
                    op
                ),
            );
        }

        // 3. Typing Security & Sensitive Input Analysis
        if op == "type" || op == "browser_type" {
            let is_password = req
                .arguments
                .get("is_password")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let text_to_type = req
                .arguments
                .get("text")
                .or_else(|| req.arguments.get("text_to_type"))
                .and_then(|v| v.as_str())
                .unwrap_or("");

            let mut selector_or_name = match &req.target {
                ActionTarget::BrowserElement {
                    selector,
                    element_id,
                    ..
                } => selector
                    .clone()
                    .or_else(|| element_id.clone())
                    .unwrap_or_default(),
                _ => String::new(),
            };
            if selector_or_name.is_empty() {
                selector_or_name = req
                    .arguments
                    .get("selector")
                    .or_else(|| req.arguments.get("element_id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
            }

            let lower_selector = selector_or_name.to_lowercase();
            let is_password_field = is_password
                || lower_selector.contains("password")
                || lower_selector.contains("passwd")
                || lower_selector.contains("pwd");

            if is_password_field {
                return (
                    RiskLevel::Critical,
                    PolicyOutcome::ConfirmationRequired,
                    "Target is a sensitive credential / password field. Explicit operator confirmation required."
                        .to_string(),
                );
            }

            // Financial & Card credentials
            let lower_text = text_to_type.to_lowercase();
            if lower_selector.contains("cvv")
                || lower_selector.contains("cvc")
                || lower_selector.contains("creditcard")
                || lower_selector.contains("cardnumber")
                || lower_text.contains("card")
            {
                return (
                    RiskLevel::High,
                    PolicyOutcome::ConfirmationRequired,
                    "Target involves payment or credit card details. Explicit operator confirmation required."
                        .to_string(),
                );
            }

            return (
                RiskLevel::Medium,
                PolicyOutcome::Allow,
                "Standard text input action permitted.".to_string(),
            );
        }

        // 4. Click Actions & High-Risk Buttons
        if op == "click" || op == "browser_click" {
            let mut element_text = match &req.target {
                ActionTarget::BrowserElement { text, .. } => text.clone().unwrap_or_default(),
                _ => String::new(),
            };
            if element_text.is_empty() {
                element_text = req
                    .arguments
                    .get("element_text")
                    .or_else(|| req.arguments.get("text"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
            }

            let lower_text = element_text.to_lowercase();

            // Financial transaction triggers
            if lower_text.contains("buy now")
                || lower_text.contains("place order")
                || lower_text.contains("pay")
                || lower_text.contains("checkout")
                || lower_text.contains("purchase")
                || lower_text.contains("confirm payment")
            {
                return (
                    RiskLevel::High,
                    PolicyOutcome::ConfirmationRequired,
                    format!(
                        "Clicking financial transaction button '{}' requires explicit operator confirmation.",
                        element_text
                    ),
                );
            }

            // Destructive actions
            if lower_text.contains("delete account")
                || lower_text.contains("cancel subscription")
                || lower_text.contains("wipe data")
                || lower_text.contains("destroy")
            {
                return (
                    RiskLevel::High,
                    PolicyOutcome::ConfirmationRequired,
                    format!(
                        "Clicking destructive action button '{}' requires explicit operator confirmation.",
                        element_text
                    ),
                );
            }

            return (
                RiskLevel::Low,
                PolicyOutcome::Allow,
                "Standard UI interaction click permitted.".to_string(),
            );
        }

        // Default browser action fallback (fail-closed)
        (
            RiskLevel::High,
            PolicyOutcome::ConfirmationRequired,
            format!(
                "Unknown browser operation '{}' requires explicit operator confirmation.",
                op
            ),
        )
    }
}
