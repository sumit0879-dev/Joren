use crate::ai::capabilities::{Capability, CapabilitySet};
use crate::ai::errors::{normalize_http_error, sanitize_error_message, ProviderError};
use crate::ai::model::{Modality, ModelMetadata};
use crate::ai::provider::{
    ChatMessage, GenerateRequest, GenerateResponse, ModelDiscoveryCapability, Provider,
    RealtimeAudioCapability, StreamChunk, StreamingTextCapability, TextGenerationCapability,
    ToolCall, ToolChoice,
};
use reqwest::Client;
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

pub const GEMINI_PROVIDER_ID: &str = "gemini";
pub const GEMINI_PROVIDER_NAME: &str = "Google Gemini API";
pub const GEMINI_OPENAI_URL: &str =
    "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions";
pub const GEMINI_MODELS_URL: &str = "https://generativelanguage.googleapis.com/v1beta/models";
pub const GEMINI_DEFAULT_REALTIME_MODEL: &str = "gemini-2.5-flash-native-audio-preview-09-2025";

/// Adapter for Google Gemini API via OpenAI-compatible endpoint.
#[derive(Debug, Clone)]
pub struct GeminiAdapter {
    client: Client,
    endpoint: String,
    models_endpoint: String,
}

impl Default for GeminiAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl GeminiAdapter {
    pub fn new() -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            client,
            endpoint: GEMINI_OPENAI_URL.to_string(),
            models_endpoint: GEMINI_MODELS_URL.to_string(),
        }
    }

    fn default_models() -> Vec<ModelMetadata> {
        let text_stream_vision_tools_realtime = CapabilitySet::from_slice(&[
            Capability::TextGeneration,
            Capability::Streaming,
            Capability::Vision,
            Capability::ToolCalling,
            Capability::RealtimeAudio,
        ]);
        let text_stream_vision_tools = CapabilitySet::from_slice(&[
            Capability::TextGeneration,
            Capability::Streaming,
            Capability::Vision,
            Capability::ToolCalling,
        ]);
        let text_stream_tools = CapabilitySet::from_slice(&[
            Capability::TextGeneration,
            Capability::Streaming,
            Capability::ToolCalling,
        ]);

        vec![
            ModelMetadata::new(
                GEMINI_PROVIDER_ID,
                GEMINI_DEFAULT_REALTIME_MODEL,
                "Gemini 2.5 Flash Native Audio (Live S2S)",
                text_stream_vision_tools_realtime,
            )
            .with_modalities(vec![Modality::Text, Modality::Image, Modality::Audio])
            .with_context_window(1_000_000),
            ModelMetadata::new(
                GEMINI_PROVIDER_ID,
                "gemini-2.5-flash",
                "Gemini 2.5 Flash",
                text_stream_vision_tools.clone(),
            )
            .with_modalities(vec![Modality::Text, Modality::Image])
            .with_context_window(1_000_000),
            ModelMetadata::new(
                GEMINI_PROVIDER_ID,
                "gemini-2.5-flash-lite",
                "Gemini 2.5 Flash Lite",
                text_stream_tools.clone(),
            )
            .with_context_window(1_000_000),
            ModelMetadata::new(
                GEMINI_PROVIDER_ID,
                "gemini-2.5-pro",
                "Gemini 2.5 Pro",
                text_stream_vision_tools.clone(),
            )
            .with_modalities(vec![Modality::Text, Modality::Image])
            .with_context_window(2_000_000),
            ModelMetadata::new(
                GEMINI_PROVIDER_ID,
                "gemini-2.0-flash",
                "Gemini 2.0 Flash",
                text_stream_vision_tools.clone(),
            )
            .with_modalities(vec![Modality::Text, Modality::Image])
            .with_context_window(1_000_000),
            ModelMetadata::new(
                GEMINI_PROVIDER_ID,
                "gemini-2.0-flash-lite",
                "Gemini 2.0 Flash Lite",
                text_stream_tools,
            ),
            ModelMetadata::new(
                GEMINI_PROVIDER_ID,
                "gemini-1.5-flash",
                "Gemini 1.5 Flash",
                text_stream_vision_tools.clone(),
            )
            .with_modalities(vec![Modality::Text, Modality::Image]),
            ModelMetadata::new(
                GEMINI_PROVIDER_ID,
                "gemini-1.5-pro",
                "Gemini 1.5 Pro",
                text_stream_vision_tools.clone(),
            )
            .with_modalities(vec![Modality::Text, Modality::Image])
            .with_context_window(2_000_000),
            ModelMetadata::new(
                GEMINI_PROVIDER_ID,
                "gemini-3.7-flash",
                "Gemini 3.7 Flash",
                text_stream_vision_tools.clone(),
            ),
            ModelMetadata::new(
                GEMINI_PROVIDER_ID,
                "gemini-3.6-flash",
                "Gemini 3.6 Flash",
                text_stream_vision_tools.clone(),
            ),
            ModelMetadata::new(
                GEMINI_PROVIDER_ID,
                "gemini-3.1-pro",
                "Gemini 3.1 Pro",
                text_stream_vision_tools,
            ),
        ]
    }
}

impl Provider for GeminiAdapter {
    fn id(&self) -> &str {
        GEMINI_PROVIDER_ID
    }

    fn name(&self) -> &str {
        GEMINI_PROVIDER_NAME
    }

    fn capabilities(&self) -> CapabilitySet {
        CapabilitySet::from_slice(&[
            Capability::TextGeneration,
            Capability::Streaming,
            Capability::Vision,
            Capability::ToolCalling,
            Capability::RealtimeAudio,
        ])
    }

    fn models(&self) -> Vec<ModelMetadata> {
        Self::default_models()
    }

    fn default_model(&self) -> Option<String> {
        Some("gemini-2.5-flash".to_string())
    }

    fn as_text_generation(&self) -> Option<&dyn TextGenerationCapability> {
        Some(self)
    }

    fn as_streaming_text(&self) -> Option<&dyn StreamingTextCapability> {
        Some(self)
    }

    fn as_model_discovery(&self) -> Option<&dyn ModelDiscoveryCapability> {
        Some(self)
    }

    fn as_realtime_audio(&self) -> Option<&dyn RealtimeAudioCapability> {
        Some(self)
    }
}

impl RealtimeAudioCapability for GeminiAdapter {
    fn default_realtime_model(&self) -> &str {
        GEMINI_DEFAULT_REALTIME_MODEL
    }
}

fn to_gemini_name(name: &str) -> String {
    name.replace('.', "__")
}

fn from_gemini_name(name: &str) -> String {
    name.replace("__", ".")
}

fn format_messages_for_gemini_wire(messages: &[ChatMessage]) -> Vec<serde_json::Value> {
    messages
        .iter()
        .map(|m| {
            let mut obj = serde_json::Map::new();
            obj.insert("role".to_string(), json!(m.role));

            if let Some(ref tool_calls) = m.tool_calls {
                let tc_json: Vec<serde_json::Value> = tool_calls
                    .iter()
                    .map(|tc| {
                        json!({
                            "id": tc.id,
                            "type": "function",
                            "function": {
                                "name": to_gemini_name(&tc.name),
                                "arguments": tc.arguments,
                            }
                        })
                    })
                    .collect();
                obj.insert("tool_calls".to_string(), json!(tc_json));
                if !m.content.is_empty() {
                    obj.insert("content".to_string(), json!(m.content));
                } else {
                    obj.insert("content".to_string(), serde_json::Value::Null);
                }
            } else if m.role == "tool" {
                obj.insert("content".to_string(), json!(m.content));
                if let Some(ref tcid) = m.tool_call_id {
                    obj.insert("tool_call_id".to_string(), json!(tcid));
                }
                if let Some(ref name) = m.name {
                    obj.insert("name".to_string(), json!(to_gemini_name(name)));
                }
            } else {
                if let Some(ref imgs) = m.images {
                    if !imgs.is_empty() {
                        let mut parts = vec![json!({
                            "type": "text",
                            "text": m.content
                        })];
                        for img in imgs {
                            parts.push(json!({
                                "type": "image_url",
                                "image_url": { "url": img }
                            }));
                        }
                        obj.insert("content".to_string(), Value::Array(parts));
                    } else {
                        obj.insert("content".to_string(), json!(m.content));
                    }
                } else {
                    obj.insert("content".to_string(), json!(m.content));
                }
                if let Some(ref name) = m.name {
                    obj.insert("name".to_string(), json!(name));
                }
            }

            serde_json::Value::Object(obj)
        })
        .collect()
}

impl TextGenerationCapability for GeminiAdapter {
    fn generate<'a>(
        &'a self,
        req: &'a GenerateRequest,
        creds: &'a Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<GenerateResponse, ProviderError>> + Send + 'a>> {
        Box::pin(async move {
            let api_key = creds.as_deref().unwrap_or("").trim();
            if api_key.is_empty() {
                return Err(ProviderError::AuthFailure {
                    message:
                        "Gemini API key is missing. Please configure your API key in Settings."
                            .to_string(),
                });
            }

            let mut body = json!({
                "model": req.model,
                "messages": format_messages_for_gemini_wire(&req.messages),
                "temperature": req.temperature,
                "stream": false
            });
            if let Some(max_tokens) = req.max_tokens {
                body["max_tokens"] = json!(max_tokens);
            }

            if let Some(ref tools) = req.tools {
                if !tools.is_empty() {
                    let tools_json: Vec<Value> = tools
                        .iter()
                        .map(|t| {
                            json!({
                                "type": "function",
                                "function": {
                                    "name": to_gemini_name(&t.name),
                                    "description": t.description,
                                    "parameters": t.parameters_schema,
                                }
                            })
                        })
                        .collect();
                    body["tools"] = json!(tools_json);

                    if let Some(ref choice) = req.tool_choice {
                        match choice {
                            ToolChoice::Auto => body["tool_choice"] = json!("auto"),
                            ToolChoice::None => body["tool_choice"] = json!("none"),
                            ToolChoice::Required => body["tool_choice"] = json!("required"),
                            ToolChoice::Specific(name) => {
                                body["tool_choice"] = json!({
                                    "type": "function",
                                    "function": { "name": to_gemini_name(name) }
                                })
                            }
                        }
                    }
                }
            }

            let res = self
                .client
                .post(&self.endpoint)
                .bearer_auth(api_key)
                .json(&body)
                .send()
                .await
                .map_err(|e| ProviderError::NetworkFailure {
                    message: format!(
                        "Failed to reach Gemini API: {}",
                        sanitize_error_message(&e.to_string())
                    ),
                })?;

            let status = res.status();
            if !status.is_success() {
                let text = res.text().await.unwrap_or_default();
                return Err(normalize_http_error(status, &text));
            }

            let val: Value = res
                .json()
                .await
                .map_err(|e| ProviderError::MalformedResponse {
                    message: format!(
                        "Failed to parse Gemini response: {}",
                        sanitize_error_message(&e.to_string())
                    ),
                })?;

            let text = val["choices"][0]["message"]["content"]
                .as_str()
                .unwrap_or_default()
                .to_string();

            let finish_reason = val["choices"][0]["finish_reason"]
                .as_str()
                .map(|s| s.to_string());

            let tool_calls = val["choices"][0]["message"]["tool_calls"]
                .as_array()
                .and_then(|arr| {
                    let list: Vec<ToolCall> = arr
                        .iter()
                        .filter_map(|tc| {
                            let id = tc["id"].as_str()?.to_string();
                            let raw_name = tc["function"]["name"].as_str()?;
                            let name = from_gemini_name(raw_name);
                            let args = if let Some(s) = tc["function"]["arguments"].as_str() {
                                s.to_string()
                            } else {
                                tc["function"]["arguments"].to_string()
                            };
                            Some(ToolCall::new(id, name, args))
                        })
                        .collect();
                    if list.is_empty() {
                        None
                    } else {
                        Some(list)
                    }
                });

            Ok(GenerateResponse {
                text,
                model: req.model.clone(),
                finish_reason,
                tool_calls,
            })
        })
    }
}

impl StreamingTextCapability for GeminiAdapter {
    fn stream<'a>(
        &'a self,
        req: &'a GenerateRequest,
        creds: &'a Option<String>,
        on_chunk: Box<dyn Fn(StreamChunk) + Send + Sync + 'a>,
    ) -> Pin<Box<dyn Future<Output = Result<GenerateResponse, ProviderError>> + Send + 'a>> {
        Box::pin(async move {
            let api_key = creds.as_deref().unwrap_or("").trim();
            if api_key.is_empty() {
                return Err(ProviderError::AuthFailure {
                    message:
                        "Gemini API key is missing. Please configure your API key in Settings."
                            .to_string(),
                });
            }

            let mut body = json!({
                "model": req.model,
                "messages": format_messages_for_gemini_wire(&req.messages),
                "temperature": req.temperature,
                "stream": true
            });
            if let Some(max_tokens) = req.max_tokens {
                body["max_tokens"] = json!(max_tokens);
            }

            if let Some(ref tools) = req.tools {
                if !tools.is_empty() {
                    let tools_json: Vec<Value> = tools
                        .iter()
                        .map(|t| {
                            json!({
                                "type": "function",
                                "function": {
                                    "name": to_gemini_name(&t.name),
                                    "description": t.description,
                                    "parameters": t.parameters_schema,
                                }
                            })
                        })
                        .collect();
                    body["tools"] = json!(tools_json);

                    if let Some(ref choice) = req.tool_choice {
                        match choice {
                            ToolChoice::Auto => body["tool_choice"] = json!("auto"),
                            ToolChoice::None => body["tool_choice"] = json!("none"),
                            ToolChoice::Required => body["tool_choice"] = json!("required"),
                            ToolChoice::Specific(name) => {
                                body["tool_choice"] = json!({
                                    "type": "function",
                                    "function": { "name": to_gemini_name(name) }
                                })
                            }
                        }
                    }
                }
            }

            let mut res = self
                .client
                .post(&self.endpoint)
                .bearer_auth(api_key)
                .json(&body)
                .send()
                .await
                .map_err(|e| ProviderError::NetworkFailure {
                    message: format!(
                        "Failed to reach Gemini API: {}",
                        sanitize_error_message(&e.to_string())
                    ),
                })?;

            let status = res.status();
            if !status.is_success() {
                let text = res.text().await.unwrap_or_default();
                return Err(normalize_http_error(status, &text));
            }

            let mut full_text = String::new();
            let mut finish_reason = None;
            let mut partial_tool_calls: std::collections::HashMap<usize, ToolCall> =
                std::collections::HashMap::new();
            let mut emitted_done = false;
            let mut byte_buf: Vec<u8> = Vec::new();

            let mut process_line = |raw_line: &[u8]| -> bool {
                let line = String::from_utf8_lossy(raw_line);
                let trimmed = line.trim();
                let Some(data_raw) = trimmed.strip_prefix("data:") else {
                    return false;
                };
                let data = data_raw.trim();
                if data == "[DONE]" {
                    if !emitted_done {
                        emitted_done = true;
                        on_chunk(StreamChunk {
                            text: String::new(),
                            is_done: true,
                            tool_calls: None,
                        });
                    }
                    return true;
                }

                if let Ok(parsed) = serde_json::from_str::<Value>(data) {
                    if let Some(content) = parsed["choices"][0]["delta"]["content"].as_str() {
                        full_text.push_str(content);
                        on_chunk(StreamChunk {
                            text: content.to_string(),
                            is_done: false,
                            tool_calls: None,
                        });
                    }
                    if let Some(delta_tool_calls) =
                        parsed["choices"][0]["delta"]["tool_calls"].as_array()
                    {
                        for tc in delta_tool_calls {
                            let idx = tc["index"].as_u64().unwrap_or(0) as usize;
                            let entry =
                                partial_tool_calls
                                    .entry(idx)
                                    .or_insert_with(|| ToolCall {
                                        id: String::new(),
                                        name: String::new(),
                                        arguments: String::new(),
                                    });
                            if let Some(id) = tc["id"].as_str() {
                                entry.id.push_str(id);
                            }
                            if let Some(name) = tc["function"]["name"].as_str() {
                                entry.name.push_str(&from_gemini_name(name));
                            }
                            if let Some(args) = tc["function"]["arguments"].as_str() {
                                entry.arguments.push_str(args);
                            }
                        }
                    }
                    if let Some(reason) = parsed["choices"][0]["finish_reason"].as_str() {
                        finish_reason = Some(reason.to_string());
                    }
                }
                false
            };

            'stream_loop: loop {
                match res.chunk().await {
                    Ok(Some(chunk)) => {
                        byte_buf.extend_from_slice(&chunk);
                        while let Some(nl_pos) = byte_buf.iter().position(|&b| b == b'\n') {
                            let mut line_bytes: Vec<u8> = byte_buf.drain(..=nl_pos).collect();
                            if line_bytes.last() == Some(&b'\n') {
                                line_bytes.pop();
                            }
                            if line_bytes.last() == Some(&b'\r') {
                                line_bytes.pop();
                            }
                            if process_line(&line_bytes) {
                                break 'stream_loop;
                            }
                        }
                    }
                    Ok(None) => {
                        if !byte_buf.is_empty() {
                            if byte_buf.last() == Some(&b'\r') {
                                byte_buf.pop();
                            }
                            let _ = process_line(&byte_buf);
                            byte_buf.clear();
                        }
                        break 'stream_loop;
                    }
                    Err(e) => {
                        return Err(ProviderError::NetworkFailure {
                            message: format!(
                                "Gemini stream interrupted: {}",
                                sanitize_error_message(&e.to_string())
                            ),
                        });
                    }
                }
            }

            if !emitted_done {
                on_chunk(StreamChunk {
                    text: String::new(),
                    is_done: true,
                    tool_calls: None,
                });
            }

            let final_tool_calls = if partial_tool_calls.is_empty() {
                None
            } else {
                let mut entries: Vec<_> = partial_tool_calls.into_iter().collect();
                entries.sort_by_key(|(k, _)| *k);
                Some(entries.into_iter().map(|(_, tc)| tc).collect())
            };

            Ok(GenerateResponse {
                text: full_text,
                model: req.model.clone(),
                finish_reason,
                tool_calls: final_tool_calls,
            })
        })
    }
}

impl ModelDiscoveryCapability for GeminiAdapter {
    fn discover_models<'a>(
        &'a self,
        creds: &'a Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ModelMetadata>, ProviderError>> + Send + 'a>> {
        Box::pin(async move {
            let api_key = creds.as_deref().unwrap_or("").trim();
            let mut req_builder = self.client.get(&self.models_endpoint);
            if !api_key.is_empty() {
                req_builder = req_builder.header("x-goog-api-key", api_key);
            }

            let res = req_builder
                .send()
                .await
                .map_err(|e| ProviderError::NetworkFailure {
                    message: format!(
                        "Failed to query Gemini models: {}",
                        sanitize_error_message(&e.to_string())
                    ),
                })?;

            let status = res.status();
            if !status.is_success() {
                let text = res.text().await.unwrap_or_default();
                return Err(normalize_http_error(status, &text));
            }

            let val: Value = res
                .json()
                .await
                .map_err(|e| ProviderError::MalformedResponse {
                    message: format!(
                        "Failed to parse Gemini models JSON: {}",
                        sanitize_error_message(&e.to_string())
                    ),
                })?;

            let mut discovered = Vec::new();
            let text_stream_vision_tools = CapabilitySet::from_slice(&[
                Capability::TextGeneration,
                Capability::Streaming,
                Capability::Vision,
                Capability::ToolCalling,
            ]);

            if let Some(data) = val.get("models").and_then(|d| d.as_array()) {
                for item in data {
                    if let Some(name) = item
                        .get("name")
                        .or_else(|| item.get("id"))
                        .and_then(|n| n.as_str())
                    {
                        let clean_id = name.strip_prefix("models/").unwrap_or(name);
                        let is_gen_model = item
                            .get("supportedGenerationMethods")
                            .and_then(|m| m.as_array())
                            .map(|methods| {
                                methods
                                    .iter()
                                    .any(|m| m.as_str() == Some("generateContent"))
                            })
                            .unwrap_or(true);

                        if is_gen_model {
                            let display_name = item
                                .get("displayName")
                                .and_then(|d| d.as_str())
                                .unwrap_or(clean_id);

                            let mut caps = text_stream_vision_tools.clone();
                            let id_lower = clean_id.to_ascii_lowercase();
                            let supports_realtime = id_lower.contains("native-audio")
                                || id_lower.contains("live")
                                || id_lower.contains("realtime");
                            let modalities = if supports_realtime {
                                caps.insert(Capability::RealtimeAudio);
                                vec![Modality::Text, Modality::Image, Modality::Audio]
                            } else {
                                vec![Modality::Text, Modality::Image]
                            };

                            discovered.push(
                                ModelMetadata::new(
                                    GEMINI_PROVIDER_ID,
                                    clean_id,
                                    display_name,
                                    caps,
                                )
                                .with_modalities(modalities),
                            );
                        }
                    }
                }
            }

            if discovered.is_empty() {
                return Err(ProviderError::MalformedResponse {
                    message: "No generation models returned by Gemini API.".to_string(),
                });
            }

            discovered.sort_by(|a, b| a.display_name.cmp(&b.display_name));
            Ok(discovered)
        })
    }
}
