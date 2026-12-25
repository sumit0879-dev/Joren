use super::types::{ActionRequest, ActionTarget, PolicyOutcome, RiskLevel};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::RwLock;
use uuid::Uuid;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// An immutable, privacy-sanitized security audit record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditRecord {
    /// Unique identifier for this audit entry
    pub event_id: String,
    /// Epoch timestamp in milliseconds
    pub timestamp_ms: u64,
    /// Correlated session ID
    pub session_id: Option<String>,
    /// Correlated turn ID
    pub turn_id: Option<String>,
    /// Correlated task ID
    pub task_id: Option<String>,
    /// Target action domain
    pub action_domain: String,
    /// Target action operation
    pub action_operation: String,
    /// Target evaluated
    pub target: ActionTarget,
    /// Sanitized arguments (sensitive tokens and secrets redacted)
    pub sanitized_arguments: serde_json::Value,
    /// Risk level evaluated
    pub risk_level: RiskLevel,
    /// Policy outcome decided
    pub outcome: PolicyOutcome,
    /// Evaluated decision reason or justification
    pub reason: String,
    /// Associated approval request ID, if any
    pub approval_id: Option<String>,
    /// Policy configuration version at decision time
    pub policy_version: u32,
}

impl AuditRecord {
    pub fn new(
        session_id: Option<String>,
        turn_id: Option<String>,
        task_id: Option<String>,
        req: &ActionRequest,
        risk_level: RiskLevel,
        outcome: PolicyOutcome,
        reason: impl Into<String>,
        approval_id: Option<String>,
        policy_version: u32,
    ) -> Self {
        Self {
            event_id: Uuid::new_v4().to_string(),
            timestamp_ms: now_ms(),
            session_id,
            turn_id,
            task_id,
            action_domain: req.domain.clone(),
            action_operation: req.operation.clone(),
            target: req.target.clone(),
            sanitized_arguments: sanitize_value(&req.arguments),
            risk_level,
            outcome,
            reason: reason.into(),
            approval_id,
            policy_version,
        }
    }
}

/// Sensitive field names that must be redacted in audit trails to prevent credential leakage.
const SENSITIVE_KEYS: &[&str] = &[
    "password",
    "token",
    "secret",
    "api_key",
    "apikey",
    "auth",
    "authorization",
    "cookie",
    "bearer",
    "private_key",
    "credential",
    "access_token",
    "refresh_token",
    "id_token",
];

fn is_sensitive_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    SENSITIVE_KEYS.iter().any(|k| lower.contains(k))
}

fn is_token_delimiter(c: char) -> bool {
    c.is_whitespace() || matches!(c, '"' | '\'' | '&' | ',' | ';' | ')' | ']' | '}')
}

fn redact_after_prefix_loop(
    input: &str,
    prefix: &str,
    case_insensitive: bool,
    keep_prefix: bool,
    allow_preceding_alnum: bool,
    allow_preceding_underscore: bool,
) -> String {
    let mut result = String::with_capacity(input.len());
    let prefix_cmp = if case_insensitive {
        prefix.to_ascii_lowercase()
    } else {
        prefix.to_string()
    };
    let lower = if case_insensitive {
        input.to_ascii_lowercase()
    } else {
        String::new()
    };
    let haystack = if case_insensitive {
        lower.as_str()
    } else {
        input
    };
    let mut cursor = 0usize;

    while cursor < input.len() {
        let Some(rel_pos) = haystack[cursor..].find(&prefix_cmp) else {
            result.push_str(&input[cursor..]);
            break;
        };
        let pos = cursor + rel_pos;

        // Boundary check so words like "task-", "risk-", "monkey=" are not false-positived
        let prev_char = input[..pos].chars().next_back();
        let boundary_ok = match prev_char {
            None => true,
            Some(c) if c == '_' => allow_preceding_underscore,
            Some(c) if c.is_ascii_alphanumeric() => allow_preceding_alnum,
            Some(_) => true,
        };

        let after_prefix = pos + prefix_cmp.len();
        if !boundary_ok || after_prefix > input.len() || !input.is_char_boundary(pos) || !input.is_char_boundary(after_prefix) {
            result.push_str(&input[cursor..after_prefix.min(input.len())]);
            cursor = after_prefix.min(input.len());
            continue;
        }

        // Skip already-redacted placeholders
        if input[after_prefix..].starts_with("[REDACTED]") {
            let skip_end = after_prefix + "[REDACTED]".len();
            result.push_str(&input[cursor..skip_end]);
            cursor = skip_end;
            continue;
        }

        let token_end = input[after_prefix..]
            .find(is_token_delimiter)
            .map(|p| after_prefix + p)
            .unwrap_or(input.len());

        result.push_str(&input[cursor..pos]);
        if keep_prefix {
            result.push_str(&input[pos..after_prefix]);
        } else {
            result.push_str(prefix);
        }
        result.push_str("[REDACTED]");
        cursor = token_end;
    }

    result
}

/// Redacts API keys, bearer tokens, and secret query/assignment values from free-form text.
/// Handles repeated occurrences across the entire string without false-positiving on
/// common words like "task-", "risk-", or "monkey=".
pub fn redact_sensitive_text(text: &str) -> String {
    let mut result = text.to_string();

    // 1. Authorization bearer tokens (keep "Bearer " label, redact the following token)
    result = redact_after_prefix_loop(&result, "Bearer ", true, true, false, false);

    // 2. Well-known API key prefixes (bounded so e.g. "task-" or "risk-" don't match "sk-")
    for prefix in ["gsk_", "hf_", "sk-proj-", "sk-ant-", "xai-", "sk-", "AIza", "tvly-"] {
        result = redact_after_prefix_loop(&result, prefix, false, true, false, false);
    }

    // 3. Key/value assignments such as api_key=..., token=..., password=...
    for kv in ["api_key=", "apikey=", "access_token=", "refresh_token=", "token=", "password="] {
        result = redact_after_prefix_loop(&result, kv, true, true, false, true);
    }

    // 4. Bare query parameter key=... (disallow preceding alphanumeric/underscore so monkey= is safe)
    result = redact_after_prefix_loop(&result, "key=", true, true, false, false);

    result
}

/// Recursively traverses a JSON value and redacts sensitive keys and secret-bearing string values.
pub fn sanitize_value(val: &serde_json::Value) -> serde_json::Value {
    match val {
        serde_json::Value::Object(map) => {
            let mut sanitized_map = serde_json::Map::new();
            for (k, v) in map {
                if is_sensitive_key(k) {
                    sanitized_map.insert(
                        k.clone(),
                        serde_json::Value::String("[REDACTED]".to_string()),
                    );
                } else {
                    sanitized_map.insert(k.clone(), sanitize_value(v));
                }
            }
            serde_json::Value::Object(sanitized_map)
        }
        serde_json::Value::Array(arr) => {
            let sanitized_arr: Vec<serde_json::Value> = arr.iter().map(sanitize_value).collect();
            serde_json::Value::Array(sanitized_arr)
        }
        serde_json::Value::String(s) => serde_json::Value::String(redact_sensitive_text(s)),
        _ => val.clone(),
    }
}

/// Thread-safe in-memory security audit trail with fixed-capacity ring buffer.
#[derive(Debug, Clone)]
pub struct SecurityAuditTrail {
    capacity: usize,
    entries: Arc<RwLock<VecDeque<AuditRecord>>>,
}

impl Default for SecurityAuditTrail {
    fn default() -> Self {
        Self::new(500)
    }
}

impl SecurityAuditTrail {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: Arc::new(RwLock::new(VecDeque::with_capacity(capacity))),
        }
    }

    /// Records a new audit entry, evicting the oldest record if capacity is reached.
    pub async fn record(&self, entry: AuditRecord) {
        let mut guard = self.entries.write().await;
        if guard.len() >= self.capacity {
            guard.pop_front();
        }
        guard.push_back(entry);
    }

    /// Retrieves up to `limit` recent audit records in descending chronological order.
    pub async fn get_recent(&self, limit: usize) -> Vec<AuditRecord> {
        let guard = self.entries.read().await;
        guard.iter().rev().take(limit).cloned().collect()
    }

    /// Returns the current number of stored audit records.
    pub async fn len(&self) -> usize {
        self.entries.read().await.len()
    }

    /// Clears all audit records.
    pub async fn clear(&self) {
        self.entries.write().await.clear();
    }
}
