use crate::ai::adapters::{GeminiAdapter, OpenAICompatibleAdapter};
use crate::ai::provider::ModelDiscoveryCapability;
use crate::ai::registry::default_realtime_model;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FetchedModel {
    pub id: String,
    pub label: String,
}

/// Returns ONLY the 3 authoritative built-in Live S2S providers:
/// - `gemini`     (Google Gemini Live `BidiGenerateContent` WSS)
/// - `openai`     (OpenAI Realtime WSS)
/// - `openrouter` (OpenRouter Realtime WSS)
///
/// Models are discovered dynamically via `fetch_custom_models` and persisted in SQLite settings.
#[tauri::command]
pub fn get_providers() -> Result<Value, String> {
    let provider_list = vec![
        json!({
            "id": "gemini",
            "name": "Google Gemini (Live S2S)",
            "baseUrl": "https://generativelanguage.googleapis.com/v1beta",
            "supportsRealtime": true,
            "defaultRealtimeModel": default_realtime_model("gemini"),
            "models": [],
        }),
        json!({
            "id": "openai",
            "name": "OpenAI (Realtime S2S)",
            "baseUrl": "https://api.openai.com/v1",
            "supportsRealtime": true,
            "defaultRealtimeModel": default_realtime_model("openai"),
            "models": [],
        }),
        json!({
            "id": "openrouter",
            "name": "OpenRouter (Realtime S2S)",
            "baseUrl": "https://openrouter.ai/api/v1",
            "supportsRealtime": true,
            "defaultRealtimeModel": default_realtime_model("openrouter"),
            "models": [],
        }),
    ];

    Ok(json!({ "providers": provider_list }))
}

/// Dynamically discovers models for the 3 authoritative Live S2S providers:
/// - `gemini` (`https://generativelanguage.googleapis.com/v1beta/models`)
/// - `openai` (`https://api.openai.com/v1/models`)
/// - `openrouter` (`https://openrouter.ai/api/v1/models`)
#[tauri::command]
pub async fn fetch_custom_models(
    base_url: String,
    api_key: Option<String>,
) -> Result<Vec<FetchedModel>, String> {
    let raw_url = base_url.trim().trim_end_matches('/').to_string();
    let lower_url = raw_url.to_ascii_lowercase();
    let creds = api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let discovered = if lower_url == "gemini"
        || lower_url.contains("generativelanguage.googleapis.com")
    {
        GeminiAdapter::new()
            .discover_models(&creds)
            .await
            .map_err(|e| e.to_string())?
    } else if lower_url == "openai" || lower_url.contains("api.openai.com") {
        OpenAICompatibleAdapter::new(
            "openai",
            "OpenAI",
            "https://api.openai.com/v1",
            vec![],
            None,
        )
        .discover_models(&creds)
        .await
        .map_err(|e| e.to_string())?
    } else if lower_url == "openrouter" || lower_url.contains("openrouter.ai") {
        OpenAICompatibleAdapter::new(
            "openrouter",
            "OpenRouter",
            "https://openrouter.ai/api/v1",
            vec![],
            None,
        )
        .discover_models(&creds)
        .await
        .map_err(|e| e.to_string())?
    } else {
        return Err(format!(
            "Unsupported provider '{}'. Only Live S2S providers are supported: gemini, openai, openrouter.",
            raw_url
        ));
    };

    let mut result: Vec<FetchedModel> = discovered
        .into_iter()
        .map(|m| FetchedModel {
            id: m.model_id,
            label: m.display_name,
        })
        .collect();

    if result.is_empty() {
        return Err(
            "No models found in provider response. Check that your API key is correct and has access to models."
                .to_string(),
        );
    }

    result.sort_by(|a, b| a.label.cmp(&b.label));
    result.dedup_by(|a, b| a.id == b.id);
    Ok(result)
}
