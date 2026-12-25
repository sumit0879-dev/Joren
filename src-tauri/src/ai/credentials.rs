use super::errors::ProviderError;
use std::collections::HashMap;
use std::fmt;

/// An abstract credential store interface for resolving provider API keys/tokens.
/// Provider adapters MUST NOT know where credentials physically reside.
pub trait CredentialStore: Send + Sync {
    /// Resolves the credential (API key or bearer token) for the specified provider ID.
    fn get_credential(&self, provider_id: &str) -> Result<Option<String>, ProviderError>;
}

/// A credential store backed by E.D.I.T.H.'s settings key-value map.
/// Strictly resolves `apiKey_<provider>` / `api_key_<provider>` (and optional env vars)
/// for the 3 authoritative Live S2S providers: `gemini`, `openai`, `openrouter`.
#[derive(Clone, Default)]
pub struct SettingsCredentialStore {
    settings: HashMap<String, String>,
}

impl fmt::Debug for SettingsCredentialStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut keys: Vec<&String> = self.settings.keys().collect();
        keys.sort();
        f.debug_struct("SettingsCredentialStore")
            .field("setting_count", &self.settings.len())
            .field("keys", &keys)
            .finish()
    }
}

impl SettingsCredentialStore {
    pub fn new(settings: HashMap<String, String>) -> Self {
        Self { settings }
    }

    pub fn from_json_value(value: &serde_json::Value) -> Self {
        let mut map = HashMap::new();
        if let Some(obj) = value.as_object() {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    map.insert(k.clone(), s.to_string());
                } else {
                    map.insert(k.clone(), v.to_string());
                }
            }
        }
        Self { settings: map }
    }
}

impl CredentialStore for SettingsCredentialStore {
    fn get_credential(&self, provider_id: &str) -> Result<Option<String>, ProviderError> {
        // 1. Direct setting key variations: apiKey_<id>, api_key_<id>
        let direct_candidates = [
            format!("apiKey_{}", provider_id),
            format!("api_key_{}", provider_id),
        ];

        for key in direct_candidates {
            if let Some(val) = self.settings.get(&key) {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    return Ok(Some(trimmed.to_string()));
                }
            }
        }

        // 2. Environment variable fallback (optional for local/server setups)
        let env_var = match provider_id {
            "gemini" => "GEMINI_API_KEY",
            "openai" => "OPENAI_API_KEY",
            "openrouter" => "OPENROUTER_API_KEY",
            _ => "",
        };

        if !env_var.is_empty() {
            if let Ok(env_key) = std::env::var(env_var) {
                let trimmed = env_key.trim();
                if !trimmed.is_empty() {
                    return Ok(Some(trimmed.to_string()));
                }
            }
        }

        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_direct_key() {
        let mut settings = HashMap::new();
        settings.insert("apiKey_gemini".to_string(), "AIza_test123".to_string());
        settings.insert("apiKey_openrouter".to_string(), "sk-or-test456".to_string());
        let store = SettingsCredentialStore::new(settings);

        assert_eq!(
            store.get_credential("gemini").unwrap(),
            Some("AIza_test123".to_string())
        );
        assert_eq!(
            store.get_credential("openrouter").unwrap(),
            Some("sk-or-test456".to_string())
        );
        assert_eq!(store.get_credential("openai").unwrap(), None);
    }

    #[test]
    fn test_no_google_alias_fallback() {
        let mut settings = HashMap::new();
        settings.insert("apiKey_google".to_string(), "wrong_alias_key".to_string());
        let store = SettingsCredentialStore::new(settings);
        assert_eq!(store.get_credential("gemini").unwrap(), None);
    }

    #[test]
    fn test_debug_redacts_secrets() {
        let mut settings = HashMap::new();
        settings.insert(
            "apiKey_openai".to_string(),
            "sk-super_secret_value".to_string(),
        );
        let store = SettingsCredentialStore::new(settings);
        let debug_str = format!("{:?}", store);
        assert!(!debug_str.contains("sk-super_secret_value"));
        assert!(debug_str.contains("apiKey_openai"));
    }

    #[test]
    fn test_no_generic_apikey_cross_provider_fallback() {
        let mut settings = HashMap::new();
        settings.insert("apiKey".to_string(), "gsk_generic_secret".to_string());
        let store = SettingsCredentialStore::new(settings);
        assert_eq!(store.get_credential("openai").unwrap(), None);
    }
}
