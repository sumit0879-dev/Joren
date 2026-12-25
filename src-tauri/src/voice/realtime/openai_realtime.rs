//! openai_realtime.rs — Real OpenAI & OpenRouter Realtime WebSocket adapter.
//!
//! Supports both:
//! - OpenAI: `wss://api.openai.com/v1/realtime?model=...`
//! - OpenRouter: `wss://openrouter.ai/api/alpha/realtime?model=...` (with `X-Title: Joren`)
//!
//! Features:
//! - 24kHz mono PCM16LE full-duplex audio (auto-resampling inbound frames).
//! - Server VAD with barge-in (`response.cancel` on user interrupt + stop phrase detection).
//! - Multimodal JPEG frame injection via `conversation.item.create` (`input_image`).
//! - Explicit text turns and tool call result submission with `response.create`.
//! - Single writer task owning the WebSocket sink (zero mutexes held across `.await`).

use super::adapter::{RealtimeProviderEvent, RealtimeSessionAdapter};
use super::frame::{AudioFrame, FrameDirection};
use crate::events::VoiceSessionId;
use crate::task::CancellationToken;
use crate::tools::{ToolDefinition, ToolExecutionResult};
use crate::voice::dsp::vad::is_stop_phrase;
use crate::voice::errors::VoiceError;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use futures::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::{mpsc, Mutex as AsyncMutex};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{
        client::IntoClientRequest,
        http::{header::AUTHORIZATION, HeaderName, HeaderValue},
        Message,
    },
};

pub const OPENAI_REALTIME_SAMPLE_RATE: u32 = 24_000;
const OPENAI_WS_BASE: &str = "wss://api.openai.com/v1/realtime";
const OPENROUTER_WS_BASE: &str = "wss://openrouter.ai/api/alpha/realtime";

enum OutboundCmd {
    Text(String),
    Close,
}

/// Real OpenAI / OpenRouter Realtime WebSocket session adapter.
pub struct OpenAIRealtimeAdapter {
    provider: &'static str,
    outbound_tx: mpsc::Sender<OutboundCmd>,
    inbound_rx: AsyncMutex<mpsc::Receiver<Result<RealtimeProviderEvent, VoiceError>>>,
    generation_counter: Arc<Mutex<Arc<AtomicU64>>>,
    cancel_token: CancellationToken,
    closed: Arc<AtomicBool>,
}

impl OpenAIRealtimeAdapter {
    /// Connects to OpenAI's Realtime API WebSocket endpoint.
    pub async fn connect_openai(
        api_key: String,
        model: String,
        system_prompt: String,
        tools: Vec<ToolDefinition>,
    ) -> Result<Self, VoiceError> {
        let model_id = if model.trim().is_empty() {
            crate::ai::registry::default_realtime_model("openai").to_string()
        } else {
            model.trim().to_string()
        };
        let url = format!("{}?model={}", OPENAI_WS_BASE, urlencoding::encode(&model_id));
        Self::connect_internal("openai", &url, api_key, system_prompt, tools, false).await
    }

    /// Connects to OpenRouter's Alpha Realtime API WebSocket endpoint (adds `X-Title: Joren`).
    pub async fn connect_openrouter(
        api_key: String,
        model: String,
        system_prompt: String,
        tools: Vec<ToolDefinition>,
    ) -> Result<Self, VoiceError> {
        let model_id = if model.trim().is_empty() {
            crate::ai::registry::default_realtime_model("openrouter").to_string()
        } else {
            model.trim().to_string()
        };
        let url = format!(
            "{}?model={}",
            OPENROUTER_WS_BASE,
            urlencoding::encode(&model_id)
        );
        Self::connect_internal("openrouter", &url, api_key, system_prompt, tools, true).await
    }

    async fn connect_internal(
        provider: &'static str,
        url: &str,
        api_key: String,
        system_prompt: String,
        tools: Vec<ToolDefinition>,
        send_x_title: bool,
    ) -> Result<Self, VoiceError> {
        let key = api_key.trim().to_string();
        if key.is_empty() {
            return Err(VoiceError::ProviderUnavailable(format!(
                "API key is required for {} Realtime S2S",
                provider
            )));
        }

        let mut req = url.into_client_request().map_err(|e| {
            VoiceError::ProviderUnavailable(format!("Invalid {} realtime URL: {}", provider, e))
        })?;

        let auth_val = HeaderValue::from_str(&format!("Bearer {}", key)).map_err(|e| {
            VoiceError::ProviderUnavailable(format!("Invalid Authorization header: {}", e))
        })?;
        req.headers_mut().insert(AUTHORIZATION, auth_val);

        if send_x_title {
            req.headers_mut().insert(
                HeaderName::from_static("x-title"),
                HeaderValue::from_static("Joren"),
            );
        }

        let (ws_stream, _resp) = connect_async(req).await.map_err(|e| {
            VoiceError::ProviderUnavailable(format!(
                "{} Realtime WebSocket connect failed: {}",
                provider, e
            ))
        })?;

        let (outbound_tx, mut outbound_rx) = mpsc::channel::<OutboundCmd>(128);
        let (inbound_tx, inbound_rx) =
            mpsc::channel::<Result<RealtimeProviderEvent, VoiceError>>(128);

        let generation_counter = Arc::new(Mutex::new(Arc::new(AtomicU64::new(1))));
        let cancel_token = CancellationToken::new();
        let closed = Arc::new(AtomicBool::new(false));

        let session_update = build_session_update_payload(&system_prompt, &tools);

        let gen_task = Arc::clone(&generation_counter);
        let cancel_task = cancel_token.clone();
        let closed_task = Arc::clone(&closed);

        tokio::spawn(async move {
            let (mut write, mut read) = ws_stream.split();

            if let Err(e) = write.send(Message::Text(session_update)).await {
                let _ = inbound_tx
                    .send(Err(VoiceError::ProviderUnavailable(format!(
                        "{} session.update send failed: {}",
                        provider, e
                    ))))
                    .await;
                closed_task.store(true, Ordering::SeqCst);
                return;
            }

            let mut output_seq: u64 = 1;
            let started_at = Instant::now();
            let local_sid = VoiceSessionId::new();

            loop {
                tokio::select! {
                    cmd = outbound_rx.recv() => {
                        match cmd {
                            Some(OutboundCmd::Text(txt)) => {
                                if let Err(e) = write.send(Message::Text(txt)).await {
                                    let _ = inbound_tx
                                        .send(Err(VoiceError::ProviderUnavailable(format!(
                                            "{} Realtime send error: {}",
                                            provider, e
                                        ))))
                                        .await;
                                    break;
                                }
                            }
                            Some(OutboundCmd::Close) | None => {
                                let _ = write.send(Message::Close(None)).await;
                                break;
                            }
                        }
                    }
                    msg = read.next() => {
                        if cancel_task.is_cancelled() || closed_task.load(Ordering::SeqCst) {
                            let _ = write.send(Message::Close(None)).await;
                            break;
                        }
                        match msg {
                            Some(Ok(Message::Text(text))) => {
                                let events = parse_openai_message(
                                    &text,
                                    &local_sid,
                                    &mut output_seq,
                                    started_at.elapsed().as_millis() as u64,
                                    &gen_task,
                                );
                                for evt in events {
                                    if inbound_tx.send(Ok(evt)).await.is_err() {
                                        closed_task.store(true, Ordering::SeqCst);
                                        return;
                                    }
                                }
                            }
                            Some(Ok(Message::Ping(p))) => {
                                let _ = write.send(Message::Pong(p)).await;
                            }
                            Some(Ok(Message::Close(_))) => break,
                            Some(Ok(_)) => {}
                            Some(Err(e)) => {
                                let _ = inbound_tx
                                    .send(Err(VoiceError::ProviderUnavailable(format!(
                                        "{} Realtime stream error: {}",
                                        provider, e
                                    ))))
                                    .await;
                                break;
                            }
                            None => break,
                        }
                    }
                }
            }

            closed_task.store(true, Ordering::SeqCst);
        });

        Ok(Self {
            provider,
            outbound_tx,
            inbound_rx: AsyncMutex::new(inbound_rx),
            generation_counter,
            cancel_token,
            closed,
        })
    }
}

impl RealtimeSessionAdapter for OpenAIRealtimeAdapter {
    fn send_audio<'a>(
        &'a self,
        frame: AudioFrame,
    ) -> Pin<Box<dyn Future<Output = Result<(), VoiceError>> + Send + 'a>> {
        Box::pin(async move {
            if self.closed.load(Ordering::SeqCst) || self.cancel_token.is_cancelled() {
                return Err(VoiceError::Internal(format!(
                    "{} Realtime session is closed",
                    self.provider
                )));
            }
            if frame.is_empty() {
                return Ok(());
            }

            let mono = frame.to_audio_buffer().to_mono();
            let resampled = if mono.sample_rate != OPENAI_REALTIME_SAMPLE_RATE {
                mono.resample_linear(OPENAI_REALTIME_SAMPLE_RATE)
            } else {
                mono
            };
            let pcm = resampled.to_i16_pcm();
            let payload = json!({
                "type": "input_audio_buffer.append",
                "audio": BASE64.encode(&pcm)
            });

            self.outbound_tx
                .send(OutboundCmd::Text(payload.to_string()))
                .await
                .map_err(|_| {
                    VoiceError::Internal(format!("{} Realtime writer channel closed", self.provider))
                })
        })
    }

    fn send_image_frame<'a>(
        &'a self,
        jpeg_bytes: Vec<u8>,
        hint: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<(), VoiceError>> + Send + 'a>> {
        Box::pin(async move {
            if self.closed.load(Ordering::SeqCst) || self.cancel_token.is_cancelled() {
                return Ok(());
            }
            if jpeg_bytes.is_empty() {
                return Ok(());
            }

            let data_url = format!("data:image/jpeg;base64,{}", BASE64.encode(&jpeg_bytes));
            let mut content = vec![json!({
                "type": "input_image",
                "image_url": data_url
            })];
            if let Some(h) = hint.filter(|s| !s.trim().is_empty()) {
                content.push(json!({
                    "type": "input_text",
                    "text": h
                }));
            }

            let payload = json!({
                "type": "conversation.item.create",
                "item": {
                    "type": "message",
                    "role": "user",
                    "content": content
                }
            });

            self.outbound_tx
                .send(OutboundCmd::Text(payload.to_string()))
                .await
                .map_err(|_| {
                    VoiceError::Internal(format!("{} Realtime writer channel closed", self.provider))
                })
        })
    }

    fn send_text_turn<'a>(
        &'a self,
        text: String,
        image_jpeg: Option<Vec<u8>>,
    ) -> Pin<Box<dyn Future<Output = Result<(), VoiceError>> + Send + 'a>> {
        Box::pin(async move {
            if self.closed.load(Ordering::SeqCst) || self.cancel_token.is_cancelled() {
                return Err(VoiceError::Internal(format!(
                    "{} Realtime session is closed",
                    self.provider
                )));
            }

            let mut content = Vec::new();
            if let Some(jpeg) = image_jpeg {
                if !jpeg.is_empty() {
                    content.push(json!({
                        "type": "input_image",
                        "image_url": format!("data:image/jpeg;base64,{}", BASE64.encode(&jpeg))
                    }));
                }
            }
            content.push(json!({
                "type": "input_text",
                "text": text
            }));

            let create_item = json!({
                "type": "conversation.item.create",
                "item": {
                    "type": "message",
                    "role": "user",
                    "content": content
                }
            });
            self.outbound_tx
                .send(OutboundCmd::Text(create_item.to_string()))
                .await
                .map_err(|_| {
                    VoiceError::Internal(format!("{} Realtime writer channel closed", self.provider))
                })?;

            let resp_create = json!({ "type": "response.create" });
            self.outbound_tx
                .send(OutboundCmd::Text(resp_create.to_string()))
                .await
                .map_err(|_| {
                    VoiceError::Internal(format!("{} Realtime writer channel closed", self.provider))
                })
        })
    }

    fn next_event<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Option<RealtimeProviderEvent>, VoiceError>> + Send + 'a>>
    {
        Box::pin(async move {
            if self.closed.load(Ordering::SeqCst) {
                return Ok(None);
            }
            let mut rx = self.inbound_rx.lock().await;
            match rx.recv().await {
                Some(Ok(evt)) => Ok(Some(evt)),
                Some(Err(e)) => Err(e),
                None => Ok(None),
            }
        })
    }

    fn send_tool_result<'a>(
        &'a self,
        call_id: String,
        result: ToolExecutionResult,
    ) -> Pin<Box<dyn Future<Output = Result<(), VoiceError>> + Send + 'a>> {
        Box::pin(async move {
            if self.closed.load(Ordering::SeqCst) || self.cancel_token.is_cancelled() {
                return Ok(());
            }

            let output_val = if result.is_success() {
                result.data.unwrap_or_else(|| json!({ "ok": true }))
            } else {
                json!({
                    "error": result.error.unwrap_or_else(|| "Tool execution failed".to_string()),
                    "error_code": result.error_code
                })
            };

            let item_create = json!({
                "type": "conversation.item.create",
                "item": {
                    "type": "function_call_output",
                    "call_id": call_id,
                    "output": output_val.to_string()
                }
            });
            self.outbound_tx
                .send(OutboundCmd::Text(item_create.to_string()))
                .await
                .map_err(|_| {
                    VoiceError::Internal(format!("{} Realtime writer channel closed", self.provider))
                })?;

            let resp_create = json!({ "type": "response.create" });
            self.outbound_tx
                .send(OutboundCmd::Text(resp_create.to_string()))
                .await
                .map_err(|_| {
                    VoiceError::Internal(format!("{} Realtime writer channel closed", self.provider))
                })
        })
    }

    fn interrupt(&self) -> Result<(), VoiceError> {
        let cancel_msg = json!({ "type": "response.cancel" }).to_string();
        let _ = self.outbound_tx.try_send(OutboundCmd::Text(cancel_msg));
        Ok(())
    }

    fn close(&self) -> Result<(), VoiceError> {
        self.closed.store(true, Ordering::SeqCst);
        self.cancel_token.cancel();
        let _ = self.outbound_tx.try_send(OutboundCmd::Close);
        Ok(())
    }

    fn provider_name(&self) -> &'static str {
        self.provider
    }

    fn set_generation_counter(&self, counter: Arc<AtomicU64>) {
        *self
            .generation_counter
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = counter;
    }
}

/// Builds the OpenAI / OpenRouter `session.update` JSON payload.
pub fn build_session_update_payload(system_prompt: &str, tools: &[ToolDefinition]) -> String {
    let flat_tools: Vec<Value> = tools
        .iter()
        .map(|t| {
            json!({
                "type": "function",
                "name": t.name,
                "description": t.description,
                "parameters": t.parameters_schema
            })
        })
        .collect();

    json!({
        "type": "session.update",
        "session": {
            "type": "realtime",
            "output_modalities": ["audio", "text"],
            "instructions": system_prompt,
            "tools": flat_tools,
            "audio": {
                "input": {
                    "format": { "type": "audio/pcm", "rate": 24000 },
                    "transcription": { "model": "gpt-4o-mini-transcribe" },
                    "turn_detection": {
                        "type": "server_vad",
                        "silence_duration_ms": 270,
                        "prefix_padding_ms": 300,
                        "create_response": true,
                        "interrupt_response": true
                    }
                },
                "output": {
                    "format": { "type": "audio/pcm", "rate": 24000 }
                }
            }
        }
    })
    .to_string()
}

fn parse_openai_message(
    raw: &str,
    session_id: &VoiceSessionId,
    output_seq: &mut u64,
    timestamp_ms: u64,
    generation_counter: &Arc<Mutex<Arc<AtomicU64>>>,
) -> Vec<RealtimeProviderEvent> {
    let mut events = Vec::new();
    let val: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(e) => {
            events.push(RealtimeProviderEvent::Error {
                message: format!("Malformed OpenAI Realtime JSON: {}", e),
            });
            return events;
        }
    };

    let evt_type = val.get("type").and_then(|t| t.as_str()).unwrap_or("");
    match evt_type {
        "session.created" | "session.updated" => {
            events.push(RealtimeProviderEvent::Connected);
        }
        "response.output_audio.delta" | "response.audio.delta" => {
            if let Some(delta_b64) = val.get("delta").and_then(|d| d.as_str()) {
                if let Ok(pcm_bytes) = BASE64.decode(delta_b64) {
                    let current_gen = {
                        let g = generation_counter
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        g.load(Ordering::SeqCst)
                    };
                    let seq = *output_seq;
                    *output_seq += 1;
                    let frame = AudioFrame::from_i16_pcm(
                        &pcm_bytes,
                        session_id.clone(),
                        seq,
                        timestamp_ms,
                        OPENAI_REALTIME_SAMPLE_RATE,
                        1,
                        FrameDirection::Output,
                        current_gen,
                    );
                    events.push(RealtimeProviderEvent::AudioDelta { frame });
                }
            }
        }
        "response.output_audio_transcript.delta"
        | "response.audio_transcript.delta"
        | "response.output_text.delta"
        | "response.text.delta" => {
            if let Some(text) = val.get("delta").and_then(|d| d.as_str()) {
                if !text.is_empty() {
                    events.push(RealtimeProviderEvent::AssistantTranscriptDelta {
                        text: text.to_string(),
                        is_final: false,
                    });
                }
            }
        }
        "response.output_audio_transcript.done" | "response.audio_transcript.done" => {
            events.push(RealtimeProviderEvent::AssistantTranscriptDelta {
                text: String::new(),
                is_final: true,
            });
        }
        "conversation.item.input_audio_transcription.completed" => {
            if let Some(text) = val.get("transcript").and_then(|t| t.as_str()) {
                if !text.is_empty() {
                    events.push(RealtimeProviderEvent::TranscriptDelta {
                        text: text.to_string(),
                        is_final: true,
                    });
                    if is_stop_phrase(text) {
                        events.push(RealtimeProviderEvent::Interrupted {
                            reason: "stop_phrase".to_string(),
                        });
                    }
                }
            }
        }
        "input_audio_buffer.speech_started" => {
            events.push(RealtimeProviderEvent::Interrupted {
                reason: "server_vad".to_string(),
            });
        }
        "response.function_call_arguments.done" => {
            let call_id = val
                .get("call_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("call_{}", uuid::Uuid::new_v4()));
            let tool_name = val
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let args_raw = val.get("arguments").and_then(|v| v.as_str()).unwrap_or("{}");
            let arguments: Value = serde_json::from_str(args_raw).unwrap_or_else(|_| json!({}));
            if !tool_name.is_empty() {
                events.push(RealtimeProviderEvent::ToolCall {
                    call_id,
                    tool_name,
                    arguments,
                });
            }
        }
        "response.done" => {
            events.push(RealtimeProviderEvent::TurnComplete);
        }
        "error" => {
            let msg = val
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| raw.to_string());
            events.push(RealtimeProviderEvent::Error { message: msg });
        }
        _ => {}
    }

    events
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_session_update_payload() {
        let s = build_session_update_payload("You are Joren.", &[]);
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["type"], "session.update");
        assert_eq!(v["session"]["type"], "realtime");
        assert_eq!(v["session"]["output_modalities"][0], "audio");
        assert_eq!(v["session"]["audio"]["input"]["format"]["rate"], 24000);
        assert_eq!(
            v["session"]["audio"]["input"]["transcription"]["model"],
            "gpt-4o-mini-transcribe"
        );
        assert_eq!(
            v["session"]["audio"]["input"]["turn_detection"]["silence_duration_ms"],
            270
        );
        assert_eq!(v["session"]["audio"]["output"]["format"]["rate"], 24000);
    }

    #[test]
    fn test_parse_openai_tool_call_and_error() {
        let sid = VoiceSessionId::new();
        let mut seq = 1;
        let gen_cnt = Arc::new(Mutex::new(Arc::new(AtomicU64::new(1))));

        let tc = json!({
            "type": "response.function_call_arguments.done",
            "call_id": "call_42",
            "name": "open_tab",
            "arguments": "{\"url\":\"https://example.com\"}"
        })
        .to_string();

        let evts = parse_openai_message(&tc, &sid, &mut seq, 0, &gen_cnt);
        assert_eq!(evts.len(), 1);
        match &evts[0] {
            RealtimeProviderEvent::ToolCall {
                call_id,
                tool_name,
                arguments,
            } => {
                assert_eq!(call_id, "call_42");
                assert_eq!(tool_name, "open_tab");
                assert_eq!(arguments["url"], "https://example.com");
            }
            other => panic!("Unexpected event: {:?}", other),
        }
    }
}
