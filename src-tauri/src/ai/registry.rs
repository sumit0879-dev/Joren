use super::adapters::gemini::GEMINI_DEFAULT_REALTIME_MODEL;
use super::adapters::{GeminiAdapter, OpenAICompatibleAdapter};
use super::capabilities::{Capability, CapabilitySet};
use super::errors::ProviderError;
use super::model::{Modality, ModelMetadata};
use super::provider::Provider;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// Authoritative built-in providers supporting Live S2S WebSockets, Vision, ToolCalling, and Streaming.
pub const AUTHORITATIVE_PROVIDERS: &[&str] = &["gemini", "openai", "openrouter"];

/// Returns the default Live S2S (Realtime Audio) model identifier for one of the
/// 3 authoritative providers (`gemini`, `openai`, `openrouter`).
pub fn default_realtime_model(provider_id: &str) -> &'static str {
    match provider_id {
        "gemini" => GEMINI_DEFAULT_REALTIME_MODEL,
        "openai" => "gpt-realtime-2.1",
        "openrouter" => "google/gemini-2.5-flash-native-audio-preview",
        _ => "",
    }
}

/// A lightweight summary of an available provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderSummary {
    pub id: String,
    pub name: String,
    pub capabilities: CapabilitySet,
    pub model_count: usize,
    pub default_model: Option<String>,
}

/// Central authoritative Provider Registry.
/// Single source of truth for provider identity, capabilities, and adapter resolution.
pub struct ProviderRegistry {
    providers: HashMap<String, Arc<dyn Provider>>,
}

impl Default for ProviderRegistry {
    fn default() -> Self {
        Self::standard_builtins()
    }
}

impl ProviderRegistry {
    pub fn new() -> Self {
        Self {
            providers: HashMap::new(),
        }
    }

    /// Initializes a registry pre-populated with ONLY the 3 authoritative Live S2S providers:
    /// 1. `gemini`     — Google Gemini (`BidiGenerateContent` WSS)
    /// 2. `openai`     — OpenAI (`Realtime` WSS)
    /// 3. `openrouter` — OpenRouter (`Realtime` WSS)
    pub fn standard_builtins() -> Self {
        let mut registry = Self::new();

        let full_s2s_caps = CapabilitySet::from_slice(&[
            Capability::TextGeneration,
            Capability::Streaming,
            Capability::ToolCalling,
            Capability::Vision,
            Capability::RealtimeAudio,
        ]);
        let text_stream_vision_tools = CapabilitySet::from_slice(&[
            Capability::TextGeneration,
            Capability::Streaming,
            Capability::ToolCalling,
            Capability::Vision,
        ]);

        // 1. Google Gemini (Gemini Live BidiGenerateContent WSS)
        registry.register(Arc::new(GeminiAdapter::new()));

        // 2. OpenAI (OpenAI Realtime WSS)
        let openai_models = vec![
            ModelMetadata::new(
                "openai",
                default_realtime_model("openai"),
                "GPT Realtime 2.1 (Live S2S)",
                full_s2s_caps.clone(),
            )
            .with_modalities(vec![Modality::Text, Modality::Image, Modality::Audio]),
            ModelMetadata::new(
                "openai",
                "gpt-4o",
                "GPT-4o",
                text_stream_vision_tools.clone(),
            )
            .with_modalities(vec![Modality::Text, Modality::Image]),
        ];
        registry.register(Arc::new(
            OpenAICompatibleAdapter::new(
                "openai",
                "OpenAI",
                "https://api.openai.com/v1",
                openai_models,
                Some("gpt-4o".to_string()),
            )
            .with_capabilities(full_s2s_caps.clone())
            .with_realtime_model(default_realtime_model("openai")),
        ));

        // 3. OpenRouter (OpenRouter Realtime WSS)
        let openrouter_models = vec![
            ModelMetadata::new(
                "openrouter",
                default_realtime_model("openrouter"),
                "Gemini 2.5 Flash Native Audio (Live S2S)",
                full_s2s_caps.clone(),
            )
            .with_modalities(vec![Modality::Text, Modality::Image, Modality::Audio]),
            ModelMetadata::new(
                "openrouter",
                "google/gemini-2.5-flash",
                "Google Gemini 2.5 Flash",
                text_stream_vision_tools,
            )
            .with_modalities(vec![Modality::Text, Modality::Image]),
        ];
        registry.register(Arc::new(
            OpenAICompatibleAdapter::new(
                "openrouter",
                "OpenRouter",
                "https://openrouter.ai/api/v1",
                openrouter_models,
                Some("google/gemini-2.5-flash".to_string()),
            )
            .with_capabilities(full_s2s_caps)
            .with_realtime_model(default_realtime_model("openrouter")),
        ));

        registry
    }

    /// Registers or updates a provider adapter.
    pub fn register(&mut self, provider: Arc<dyn Provider>) {
        self.providers.insert(provider.id().to_string(), provider);
    }

    /// Look up a provider by ID without failing.
    pub fn get(&self, provider_id: &str) -> Option<Arc<dyn Provider>> {
        self.providers.get(provider_id).cloned()
    }

    /// Resolves a provider by ID or returns a typed `ProviderError`.
    pub fn resolve_provider(&self, provider_id: &str) -> Result<Arc<dyn Provider>, ProviderError> {
        self.providers
            .get(provider_id)
            .cloned()
            .ok_or_else(|| ProviderError::InvalidRequest {
                message: format!(
                    "Unknown AI provider '{}'. Please select a valid provider in Settings.",
                    provider_id
                ),
            })
    }

    /// Lists summaries of all currently registered providers.
    pub fn list_providers(&self) -> Vec<ProviderSummary> {
        let mut list: Vec<ProviderSummary> = self
            .providers
            .values()
            .map(|p| ProviderSummary {
                id: p.id().to_string(),
                name: p.name().to_string(),
                capabilities: p.capabilities(),
                model_count: p.models().len(),
                default_model: p.default_model(),
            })
            .collect();

        list.sort_by(|a, b| a.name.cmp(&b.name));
        list
    }

    /// Lists models available for a specific provider.
    pub fn list_models(&self, provider_id: &str) -> Result<Vec<ModelMetadata>, ProviderError> {
        let provider = self.resolve_provider(provider_id)?;
        Ok(provider.models())
    }

    /// Calculates effective capabilities for a provider and optional model.
    /// Effective capabilities = Provider capabilities ∩ Model capabilities.
    pub fn query_effective_capabilities(
        &self,
        provider_id: &str,
        model_id: Option<&str>,
    ) -> Result<CapabilitySet, ProviderError> {
        let provider = self.resolve_provider(provider_id)?;
        let provider_caps = provider.capabilities();

        if let Some(m_id) = model_id {
            if let Some(model_meta) = provider.models().into_iter().find(|m| m.model_id == m_id) {
                return Ok(provider_caps.intersection(&model_meta.capabilities));
            }
        }

        Ok(provider_caps)
    }

    /// Custom provider registration is intentionally disabled so only the 3 authoritative
    /// Live S2S providers (`gemini`, `openai`, `openrouter`) remain active.
    /// Signature is preserved for backwards compatibility with existing callers.
    pub fn load_custom_providers(&mut self, custom_providers_json: &str) {
        let trimmed = custom_providers_json.trim();
        if trimmed.is_empty() || trimmed == "[]" {
            return;
        }
        eprintln!(
            "[ProviderRegistry] Custom providers are disabled; only the 3 built-in Live S2S providers (gemini, openai, openrouter) are active."
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_registry_builtins() {
        let reg = ProviderRegistry::standard_builtins();
        let list = reg.list_providers();
        assert_eq!(list.len(), 3, "Registry must expose exactly 3 Live S2S providers");

        for id in AUTHORITATIVE_PROVIDERS {
            let provider = reg.get(id).expect("authoritative provider must be registered");
            let caps = provider.capabilities();
            assert!(caps.has(Capability::RealtimeAudio));
            assert!(caps.has(Capability::Vision));
            assert!(caps.has(Capability::ToolCalling));
            assert!(caps.has(Capability::Streaming));
            assert!(caps.has(Capability::TextGeneration));
            let rt = provider
                .as_realtime_audio()
                .expect("authoritative provider must expose RealtimeAudioCapability");
            assert_eq!(rt.default_realtime_model(), default_realtime_model(id));
        }

        for removed in [
            "groq",
            "local",
            "together",
            "deepseek",
            "cerebras",
            "sambanova",
            "mistral",
            "huggingface",
            "nonexistent",
        ] {
            assert!(reg.get(removed).is_none(), "removed provider '{}' must not exist", removed);
        }
    }

    #[test]
    fn test_default_realtime_model_helper() {
        assert_eq!(
            default_realtime_model("gemini"),
            "gemini-2.5-flash-native-audio-preview-09-2025"
        );
        assert_eq!(default_realtime_model("openai"), "gpt-realtime-2.1");
        assert_eq!(
            default_realtime_model("openrouter"),
            "google/gemini-2.5-flash-native-audio-preview"
        );
        assert_eq!(default_realtime_model("groq"), "");
    }

    #[test]
    fn test_resolve_provider_error() {
        let reg = ProviderRegistry::standard_builtins();
        let err = match reg.resolve_provider("invalid_provider") {
            Err(e) => e,
            Ok(_) => panic!("Expected error for invalid provider"),
        };
        match err {
            ProviderError::InvalidRequest { message } => {
                assert!(message.contains("Unknown AI provider 'invalid_provider'"));
            }
            _ => panic!("Expected InvalidRequest, got {:?}", err),
        }
    }

    #[test]
    fn test_custom_provider_loading_disabled() {
        let mut reg = ProviderRegistry::standard_builtins();
        let custom_json = r#"[
            {
                "id": "my_vllm",
                "name": "Local vLLM Server",
                "baseUrl": "http://localhost:8000/v1",
                "models": [
                    {"id": "custom-model", "label": "Custom Model"}
                ]
            }
        ]"#;

        reg.load_custom_providers(custom_json);
        assert!(reg.get("my_vllm").is_none());
        assert_eq!(reg.list_providers().len(), 3);
    }

    #[test]
    fn test_query_effective_capabilities() {
        let reg = ProviderRegistry::standard_builtins();
        // gemini-2.5-flash-lite supports Text, Streaming, ToolCalling (no Vision / RealtimeAudio)
        let lite_caps = reg
            .query_effective_capabilities("gemini", Some("gemini-2.5-flash-lite"))
            .unwrap();
        assert!(lite_caps.has(Capability::TextGeneration));
        assert!(lite_caps.has(Capability::Streaming));
        assert!(lite_caps.has(Capability::ToolCalling));
        assert!(!lite_caps.has(Capability::Vision));
        assert!(!lite_caps.has(Capability::RealtimeAudio));

        // Realtime models expose RealtimeAudio
        let rt_caps = reg
            .query_effective_capabilities("gemini", Some(default_realtime_model("gemini")))
            .unwrap();
        assert!(rt_caps.has(Capability::RealtimeAudio));

        let openai_rt_caps = reg
            .query_effective_capabilities("openai", Some(default_realtime_model("openai")))
            .unwrap();
        assert!(openai_rt_caps.has(Capability::RealtimeAudio));
        assert!(openai_rt_caps.has(Capability::Vision));
    }
}
