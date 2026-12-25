//! gemini_live.rs — Real Gemini Multimodal Live (`BidiGenerateContent`) WebSocket adapter.
//!
//! Features:
//! - Full-duplex PCM16LE audio streaming (16kHz mono inbound, 24kHz parsed outbound).
//! - Non-blocking function declarations sanitized for Gemini Live schemas.
//! - Multimodal JPEG video frame streaming (`realtimeInput.video`) & explicit text turns.
//! - Context window sliding compression & session resumption (`sessionResumptionUpdate`).
//! - Seamless `goAway` reconnection using saved resumption handles.
//! - Single writer task owning the WebSocket sink (zero mutexes held across `.await`).
//! - Multilingual stop-phrase detection on inbound transcriptions.

use super::adapter::{RealtimeProviderEvent, RealtimeSessionAdapter};
use super::frame::{AudioFrame, FrameDirection};
use crate::events::VoiceSessionId;
use crate::task::CancellationToken;
use crate::tools::{ToolDefinition, ToolExecutionResult};
use crate::voice::dsp::vad::is_stop_phrase;
use crate::voice::errors::VoiceError;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use futures::{SinkExt, StreamExt};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::{mpsc, Mutex as AsyncMutex};
use tokio_tungstenite::{connect_async, tungstenite::Message};

pub const GEMINI_LIVE_INPUT_RATE: u32 = 16_000;
pub const GEMINI_LIVE_DEFAULT_OUTPUT_RATE: u32 = 24_000;
const GEMINI_LIVE_WS_BASE: &str =
    "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
const MAX_GO_AWAY_RECONNECTS: u32 = 2;

enum OutboundCmd {
    Text(String),
    Close,
}

/// Real Gemini Multimodal Live WebSocket session adapter.
pub struct GeminiLiveAdapter {
    outbound_tx: mpsc::Sender<OutboundCmd>,
    inbound_rx: AsyncMutex<mpsc::Receiver<Result<RealtimeProviderEvent, VoiceError>>>,
    call_names: Arc<Mutex<HashMap<String, String>>>,
    resumption_handle: Arc<Mutex<Option<String>>>,
    generation_counter: Arc<Mutex<Arc<AtomicU64>>>,
    cancel_token: CancellationToken,
    closed: Arc<AtomicBool>,
}

impl GeminiLiveAdapter {
    /// Connects to Gemini Multimodal Live `BidiGenerateContent` WSS and sends the setup frame.
    pub async fn connect(
        api_key: String,
        model: String,
        system_prompt: String,
        tools: Vec<ToolDefinition>,
    ) -> Result<Self, VoiceError> {
        Self::connect_with_handle(api_key, model, system_prompt, tools, None).await
    }

    /// Connects to Gemini Multimodal Live with an optional session resumption handle.
    pub async fn connect_with_handle(
        api_key: String,
        model: String,
        system_prompt: String,
        tools: Vec<ToolDefinition>,
        initial_handle: Option<String>,
    ) -> Result<Self, VoiceError> {
        let key = api_key.trim().to_string();
        if key.is_empty() {
            return Err(VoiceError::ProviderUnavailable(
                "Gemini API key is required for Live S2S".to_string(),
            ));
        }

        let ws_url = format!(
            "{}?key={}",
            GEMINI_LIVE_WS_BASE,
            urlencoding::encode(&key)
        );

        let (ws_stream, _resp) = connect_async(&ws_url).await.map_err(|e| {
            VoiceError::ProviderUnavailable(format!("Gemini Live WebSocket connect failed: {}", e))
        })?;

        let (outbound_tx, outbound_rx) = mpsc::channel::<OutboundCmd>(128);
        let (inbound_tx, inbound_rx) =
            mpsc::channel::<Result<RealtimeProviderEvent, VoiceError>>(128);

        let call_names = Arc::new(Mutex::new(HashMap::<String, String>::new()));
        let resumption_handle = Arc::new(Mutex::new(initial_handle.clone()));
        let default_gen = Arc::new(AtomicU64::new(1));
        let generation_counter = Arc::new(Mutex::new(default_gen));
        let cancel_token = CancellationToken::new();
        let closed = Arc::new(AtomicBool::new(false));

        let setup_json = build_setup_payload(
            &model,
            &system_prompt,
            &tools,
            initial_handle.as_deref(),
        );

        // Spawn single IO supervisor task owning the WebSocket split sink & stream
        let call_names_task = Arc::clone(&call_names);
        let handle_task = Arc::clone(&resumption_handle);
        let gen_task = Arc::clone(&generation_counter);
        let cancel_task = cancel_token.clone();
        let closed_task = Arc::clone(&closed);

        tokio::spawn(async move {
            run_gemini_io_loop(
                ws_stream,
                ws_url,
                model,
                system_prompt,
                tools,
                setup_json,
                outbound_rx,
                inbound_tx,
                call_names_task,
                handle_task,
                gen_task,
                cancel_task,
                closed_task,
            )
            .await;
        });

        Ok(Self {
            outbound_tx,
            inbound_rx: AsyncMutex::new(inbound_rx),
            call_names,
            resumption_handle,
            generation_counter,
            cancel_token,
            closed,
        })
    }

    /// Returns the latest server-issued session resumption handle, if any.
    pub fn resumption_handle(&self) -> Option<String> {
        self.resumption_handle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl RealtimeSessionAdapter for GeminiLiveAdapter {
    fn send_audio<'a>(
        &'a self,
        frame: AudioFrame,
    ) -> Pin<Box<dyn Future<Output = Result<(), VoiceError>> + Send + 'a>> {
        Box::pin(async move {
            if self.closed.load(Ordering::SeqCst) || self.cancel_token.is_cancelled() {
                return Err(VoiceError::Internal("Gemini Live session is closed".to_string()));
            }
            if frame.is_empty() {
                return Ok(());
            }

            let mono = frame.to_audio_buffer().to_mono();
            let resampled = if mono.sample_rate != GEMINI_LIVE_INPUT_RATE {
                mono.resample_linear(GEMINI_LIVE_INPUT_RATE)
            } else {
                mono
            };
            let pcm = resampled.to_i16_pcm();
            let b64 = BASE64.encode(&pcm);

            let payload = json!({
                "realtimeInput": {
                    "audio": {
                        "mimeType": "audio/pcm;rate=16000",
                        "data": b64
                    }
                }
            });

            self.outbound_tx
                .send(OutboundCmd::Text(payload.to_string()))
                .await
                .map_err(|_| VoiceError::Internal("Gemini Live writer channel closed".to_string()))
        })
    }

    fn send_image_frame<'a>(
        &'a self,
        jpeg_bytes: Vec<u8>,
        _hint: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<(), VoiceError>> + Send + 'a>> {
        Box::pin(async move {
            if self.closed.load(Ordering::SeqCst) || self.cancel_token.is_cancelled() {
                return Ok(());
            }
            if jpeg_bytes.is_empty() {
                return Ok(());
            }
            let b64 = BASE64.encode(&jpeg_bytes);
            let payload = json!({
                "realtimeInput": {
                    "video": {
                        "mimeType": "image/jpeg",
                        "data": b64
                    }
                }
            });
            self.outbound_tx
                .send(OutboundCmd::Text(payload.to_string()))
                .await
                .map_err(|_| VoiceError::Internal("Gemini Live writer channel closed".to_string()))
        })
    }

    fn send_text_turn<'a>(
        &'a self,
        text: String,
        image_jpeg: Option<Vec<u8>>,
    ) -> Pin<Box<dyn Future<Output = Result<(), VoiceError>> + Send + 'a>> {
        Box::pin(async move {
            if self.closed.load(Ordering::SeqCst) || self.cancel_token.is_cancelled() {
                return Err(VoiceError::Internal("Gemini Live session is closed".to_string()));
            }
            let mut parts = Vec::new();
            if let Some(jpeg) = image_jpeg {
                if !jpeg.is_empty() {
                    parts.push(json!({
                        "inlineData": {
                            "mimeType": "image/jpeg",
                            "data": BASE64.encode(&jpeg)
                        }
                    }));
                }
            }
            parts.push(json!({ "text": text }));

            let payload = json!({
                "clientContent": {
                    "turns": [{
                        "role": "user",
                        "parts": parts
                    }],
                    "turnComplete": true
                }
            });
            self.outbound_tx
                .send(OutboundCmd::Text(payload.to_string()))
                .await
                .map_err(|_| VoiceError::Internal("Gemini Live writer channel closed".to_string()))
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

            let tracked_name = {
                let mut map = self.call_names.lock().unwrap_or_else(|e| e.into_inner());
                map.remove(&call_id)
            }
            .unwrap_or_else(|| result.tool_name.clone());

            let result_val = if result.is_success() {
                result.data.unwrap_or_else(|| json!({ "ok": true }))
            } else {
                json!({
                    "error": result.error.unwrap_or_else(|| "Tool execution failed".to_string()),
                    "error_code": result.error_code
                })
            };

            let silent = result_val
                .get("silent")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let mut fn_resp = Map::new();
            fn_resp.insert("id".to_string(), json!(call_id));
            fn_resp.insert("name".to_string(), json!(tracked_name));
            fn_resp.insert("response".to_string(), json!({ "result": result_val }));
            if silent {
                fn_resp.insert("scheduling".to_string(), json!("SILENT"));
            }

            let payload = json!({
                "toolResponse": {
                    "functionResponses": [Value::Object(fn_resp)]
                }
            });

            self.outbound_tx
                .send(OutboundCmd::Text(payload.to_string()))
                .await
                .map_err(|_| VoiceError::Internal("Gemini Live writer channel closed".to_string()))
        })
    }

    fn interrupt(&self) -> Result<(), VoiceError> {
        // Gemini Live handles barge-in server-side via automaticActivityDetection.
        Ok(())
    }

    fn close(&self) -> Result<(), VoiceError> {
        self.closed.store(true, Ordering::SeqCst);
        self.cancel_token.cancel();
        let _ = self.outbound_tx.try_send(OutboundCmd::Close);
        Ok(())
    }

    fn provider_name(&self) -> &'static str {
        "gemini"
    }

    fn set_generation_counter(&self, counter: Arc<AtomicU64>) {
        *self
            .generation_counter
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = counter;
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_gemini_io_loop(
    initial_ws: tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    ws_url: String,
    model: String,
    system_prompt: String,
    tools: Vec<ToolDefinition>,
    initial_setup: String,
    mut outbound_rx: mpsc::Receiver<OutboundCmd>,
    inbound_tx: mpsc::Sender<Result<RealtimeProviderEvent, VoiceError>>,
    call_names: Arc<Mutex<HashMap<String, String>>>,
    resumption_handle: Arc<Mutex<Option<String>>>,
    generation_counter: Arc<Mutex<Arc<AtomicU64>>>,
    cancel_token: CancellationToken,
    closed: Arc<AtomicBool>,
) {
    let mut current_ws = initial_ws;
    let mut current_setup = initial_setup;
    let mut reconnects: u32 = 0;
    let mut output_seq: u64 = 1;
    let started_at = Instant::now();
    let local_sid = VoiceSessionId::new();

    loop {
        let (mut write, mut read) = current_ws.split();

        if let Err(e) = write.send(Message::Text(current_setup.clone())).await {
            let _ = inbound_tx
                .send(Err(VoiceError::ProviderUnavailable(format!(
                    "Gemini Live setup send failed: {}",
                    e
                ))))
                .await;
            break;
        }

        let mut go_away_received = false;

        loop {
            tokio::select! {
                cmd = outbound_rx.recv() => {
                    match cmd {
                        Some(OutboundCmd::Text(txt)) => {
                            if let Err(e) = write.send(Message::Text(txt)).await {
                                let _ = inbound_tx.send(Err(VoiceError::ProviderUnavailable(
                                    format!("Gemini Live send error: {}", e),
                                ))).await;
                                closed.store(true, Ordering::SeqCst);
                                return;
                            }
                        }
                        Some(OutboundCmd::Close) | None => {
                            let _ = write.send(Message::Close(None)).await;
                            closed.store(true, Ordering::SeqCst);
                            return;
                        }
                    }
                }
                msg = read.next() => {
                    if cancel_token.is_cancelled() || closed.load(Ordering::SeqCst) {
                        let _ = write.send(Message::Close(None)).await;
                        return;
                    }
                    match msg {
                        Some(Ok(Message::Text(text))) => {
                            let events = parse_gemini_message(
                                &text,
                                &local_sid,
                                &mut output_seq,
                                started_at.elapsed().as_millis() as u64,
                                &call_names,
                                &resumption_handle,
                                &generation_counter,
                                &mut go_away_received,
                            );
                            for evt in events {
                                if inbound_tx.send(Ok(evt)).await.is_err() {
                                    closed.store(true, Ordering::SeqCst);
                                    return;
                                }
                            }
                        }
                        Some(Ok(Message::Binary(bin))) => {
                            if let Ok(text) = String::from_utf8(bin) {
                                let events = parse_gemini_message(
                                    &text,
                                    &local_sid,
                                    &mut output_seq,
                                    started_at.elapsed().as_millis() as u64,
                                    &call_names,
                                    &resumption_handle,
                                    &generation_counter,
                                    &mut go_away_received,
                                );
                                for evt in events {
                                    if inbound_tx.send(Ok(evt)).await.is_err() {
                                        closed.store(true, Ordering::SeqCst);
                                        return;
                                    }
                                }
                            }
                        }
                        Some(Ok(Message::Ping(p))) => {
                            let _ = write.send(Message::Pong(p)).await;
                        }
                        Some(Ok(Message::Close(_))) => {
                            break;
                        }
                        Some(Ok(_)) => {}
                        Some(Err(e)) => {
                            let _ = inbound_tx
                                .send(Err(VoiceError::ProviderUnavailable(format!(
                                    "Gemini Live stream error: {}",
                                    e
                                ))))
                                .await;
                            break;
                        }
                        None => {
                            break;
                        }
                    }

                    if go_away_received {
                        break;
                    }
                }
            }
        }

        if cancel_token.is_cancelled() || closed.load(Ordering::SeqCst) {
            return;
        }

        let handle_opt = resumption_handle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();

        if go_away_received && reconnects < MAX_GO_AWAY_RECONNECTS && handle_opt.is_some() {
            reconnects += 1;
            match connect_async(&ws_url).await {
                Ok((new_ws, _)) => {
                    current_ws = new_ws;
                    current_setup =
                        build_setup_payload(&model, &system_prompt, &tools, handle_opt.as_deref());
                    continue;
                }
                Err(e) => {
                    let _ = inbound_tx
                        .send(Ok(RealtimeProviderEvent::Error {
                            message: format!("Gemini Live reconnect failed: {}", e),
                        }))
                        .await;
                }
            }
        } else if go_away_received && handle_opt.is_none() {
            let _ = inbound_tx
                .send(Ok(RealtimeProviderEvent::Error {
                    message: "Gemini Live session ended (goAway without resumption handle)."
                        .to_string(),
                }))
                .await;
        }

        closed.store(true, Ordering::SeqCst);
        return;
    }
}

/// Builds the exact Gemini Live `BidiGenerateContent` `setup` JSON payload.
pub fn build_setup_payload(
    model: &str,
    system_prompt: &str,
    tools: &[ToolDefinition],
    resumption_handle: Option<&str>,
) -> String {
    let trimmed = model.trim();
    let full_model = if trimmed.starts_with("models/") {
        trimmed.to_string()
    } else if trimmed.is_empty() {
        "models/gemini-2.5-flash-native-audio-preview-09-2025".to_string()
    } else {
        format!("models/{}", trimmed)
    };

    let mut setup = Map::new();
    setup.insert("model".to_string(), json!(full_model));
    setup.insert(
        "generationConfig".to_string(),
        json!({
            "responseModalities": ["AUDIO"],
            "mediaResolution": "MEDIA_RESOLUTION_HIGH"
        }),
    );

    if !system_prompt.trim().is_empty() {
        setup.insert(
            "systemInstruction".to_string(),
            json!({
                "parts": [{ "text": system_prompt }]
            }),
        );
    }

    setup.insert("inputAudioTranscription".to_string(), json!({}));
    setup.insert("outputAudioTranscription".to_string(), json!({}));
    setup.insert(
        "realtimeInputConfig".to_string(),
        json!({
            "automaticActivityDetection": {
                "silenceDurationMs": 260
            }
        }),
    );
    setup.insert(
        "contextWindowCompression".to_string(),
        json!({
            "slidingWindow": {}
        }),
    );

    if let Some(handle) = resumption_handle.filter(|h| !h.trim().is_empty()) {
        setup.insert("sessionResumption".to_string(), json!({ "handle": handle }));
    } else {
        setup.insert("sessionResumption".to_string(), json!({}));
    }

    if !tools.is_empty() {
        let decls: Vec<Value> = tools
            .iter()
            .map(|t| {
                json!({
                    "name": t.name,
                    "description": t.description,
                    "behavior": "NON_BLOCKING",
                    "parameters": sanitize_gemini_schema(&t.parameters_schema)
                })
            })
            .collect();
        setup.insert(
            "tools".to_string(),
            json!([{ "functionDeclarations": decls }]),
        );
    }

    json!({ "setup": Value::Object(setup) }).to_string()
}

/// Strips JSON Schema fields unsupported by Gemini Live function declarations.
pub fn sanitize_gemini_schema(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::new();
            let mut nullable = false;

            for (k, v) in map {
                match k.as_str() {
                    "$schema"
                    | "$id"
                    | "$defs"
                    | "definitions"
                    | "additionalProperties"
                    | "default"
                    | "title"
                    | "examples"
                    | "const" => continue,
                    "type" => {
                        if let Value::Array(arr) = v {
                            let mut primary: Option<String> = None;
                            for item in arr {
                                if let Some(s) = item.as_str() {
                                    if s == "null" {
                                        nullable = true;
                                    } else if primary.is_none() {
                                        primary = Some(s.to_string());
                                    }
                                }
                            }
                            if let Some(t) = primary {
                                out.insert("type".to_string(), Value::String(t));
                            }
                        } else {
                            out.insert(k.clone(), v.clone());
                        }
                    }
                    "properties" => {
                        if let Value::Object(props) = v {
                            let mut clean_props = Map::new();
                            for (pk, pv) in props {
                                clean_props.insert(pk.clone(), sanitize_gemini_schema(pv));
                            }
                            out.insert("properties".to_string(), Value::Object(clean_props));
                        }
                    }
                    "items" => {
                        out.insert("items".to_string(), sanitize_gemini_schema(v));
                    }
                    "anyOf" | "oneOf" | "allOf" => {
                        if let Value::Array(arr) = v {
                            let had_null = arr.iter().any(|item| {
                                item.get("type").and_then(|t| t.as_str()) == Some("null")
                            });
                            let cleaned: Vec<Value> = arr
                                .iter()
                                .filter(|item| {
                                    item.get("type").and_then(|t| t.as_str()) != Some("null")
                                })
                                .map(sanitize_gemini_schema)
                                .collect();
                            if cleaned.len() == 1 {
                                if had_null {
                                    nullable = true;
                                }
                                if let Some(Value::Object(branch_map)) = cleaned.into_iter().next() {
                                    for (bk, bv) in branch_map {
                                        out.entry(bk).or_insert(bv);
                                    }
                                }
                            } else {
                                out.insert(k.clone(), Value::Array(cleaned));
                            }
                        }
                    }
                    _ => {
                        out.insert(k.clone(), sanitize_gemini_schema(v));
                    }
                }
            }

            if nullable {
                out.insert("nullable".to_string(), Value::Bool(true));
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(sanitize_gemini_schema).collect()),
        other => other.clone(),
    }
}

fn parse_pcm_sample_rate(mime_type: &str) -> u32 {
    for part in mime_type.split(';') {
        let trimmed = part.trim();
        if let Some(rest) = trimmed.strip_prefix("rate=") {
            if let Ok(rate) = rest.trim().parse::<u32>() {
                if (8000..=96000).contains(&rate) {
                    return rate;
                }
            }
        }
    }
    GEMINI_LIVE_DEFAULT_OUTPUT_RATE
}

#[allow(clippy::too_many_arguments)]
fn parse_gemini_message(
    raw: &str,
    session_id: &VoiceSessionId,
    output_seq: &mut u64,
    timestamp_ms: u64,
    call_names: &Arc<Mutex<HashMap<String, String>>>,
    resumption_handle: &Arc<Mutex<Option<String>>>,
    generation_counter: &Arc<Mutex<Arc<AtomicU64>>>,
    go_away_received: &mut bool,
) -> Vec<RealtimeProviderEvent> {
    let mut events = Vec::new();
    let val: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(e) => {
            events.push(RealtimeProviderEvent::Error {
                message: format!("Malformed Gemini Live JSON: {}", e),
            });
            return events;
        }
    };

    if val.get("setupComplete").is_some() {
        events.push(RealtimeProviderEvent::Connected);
    }

    if let Some(new_handle) = val
        .get("sessionResumptionUpdate")
        .and_then(|u| u.get("newHandle"))
        .and_then(|h| h.as_str())
    {
        if !new_handle.trim().is_empty() {
            *resumption_handle
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(new_handle.to_string());
        }
    }

    if val.get("goAway").is_some() {
        *go_away_received = true;
    }

    if let Some(err) = val.get("error") {
        let msg = err
            .get("message")
            .and_then(|m| m.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| err.to_string());
        events.push(RealtimeProviderEvent::Error { message: msg });
    }

    if let Some(calls) = val
        .get("toolCall")
        .and_then(|tc| tc.get("functionCalls"))
        .and_then(|fc| fc.as_array())
    {
        let mut names = call_names.lock().unwrap_or_else(|e| e.into_inner());
        for call in calls {
            let call_id = call
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("call_{}", uuid::Uuid::new_v4()));
            let tool_name = call
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let arguments = call
                .get("args")
                .cloned()
                .unwrap_or_else(|| Value::Object(Map::new()));
            if !tool_name.is_empty() {
                names.insert(call_id.clone(), tool_name.clone());
                events.push(RealtimeProviderEvent::ToolCall {
                    call_id,
                    tool_name,
                    arguments,
                });
            }
        }
    }

    if let Some(sc) = val.get("serverContent") {
        if let Some(text) = sc
            .get("inputTranscription")
            .and_then(|it| it.get("text"))
            .and_then(|t| t.as_str())
        {
            if !text.is_empty() {
                events.push(RealtimeProviderEvent::TranscriptDelta {
                    text: text.to_string(),
                    is_final: false,
                });
                if is_stop_phrase(text) {
                    events.push(RealtimeProviderEvent::Interrupted {
                        reason: "stop_phrase".to_string(),
                    });
                }
            }
        }

        if let Some(text) = sc
            .get("outputTranscription")
            .and_then(|ot| ot.get("text"))
            .and_then(|t| t.as_str())
        {
            if !text.is_empty() {
                events.push(RealtimeProviderEvent::AssistantTranscriptDelta {
                    text: text.to_string(),
                    is_final: false,
                });
            }
        }

        if let Some(parts) = sc
            .get("modelTurn")
            .and_then(|mt| mt.get("parts"))
            .and_then(|p| p.as_array())
        {
            let current_gen = {
                let g = generation_counter
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                g.load(Ordering::SeqCst)
            };

            for part in parts {
                if part
                    .get("thought")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                {
                    continue;
                }

                if let Some(inline) = part.get("inlineData") {
                    let mime = inline
                        .get("mimeType")
                        .and_then(|m| m.as_str())
                        .unwrap_or("");
                    if mime.starts_with("audio/pcm") {
                        if let Some(data_b64) = inline.get("data").and_then(|d| d.as_str()) {
                            if let Ok(pcm_bytes) = BASE64.decode(data_b64) {
                                let rate = parse_pcm_sample_rate(mime);
                                let seq = *output_seq;
                                *output_seq += 1;
                                let frame = AudioFrame::from_i16_pcm(
                                    &pcm_bytes,
                                    session_id.clone(),
                                    seq,
                                    timestamp_ms,
                                    rate,
                                    1,
                                    FrameDirection::Output,
                                    current_gen,
                                );
                                events.push(RealtimeProviderEvent::AudioDelta { frame });
                            }
                        }
                    }
                } else if let Some(text) = part.get("text").and_then(|t| t.as_str()) {
                    if !text.is_empty() {
                        events.push(RealtimeProviderEvent::AssistantTranscriptDelta {
                            text: text.to_string(),
                            is_final: false,
                        });
                    }
                }
            }
        }

        if sc
            .get("interrupted")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            events.push(RealtimeProviderEvent::Interrupted {
                reason: "server_vad".to_string(),
            });
        }

        let interaction_status = sc
            .get("interactionStatus")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if sc
            .get("turnComplete")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            && interaction_status != "IN_PROGRESS"
        {
            events.push(RealtimeProviderEvent::TurnComplete);
        }
    }

    events
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_gemini_schema_strips_unsupported_fields() {
        let raw = json!({
            "$schema": "http://json-schema.org/draft-07/schema#",
            "type": "object",
            "additionalProperties": false,
            "title": "Weather",
            "properties": {
                "city": {
                    "type": ["string", "null"],
                    "default": "London",
                    "description": "City name"
                }
            },
            "required": ["city"]
        });

        let clean = sanitize_gemini_schema(&raw);
        assert!(clean.get("$schema").is_none());
        assert!(clean.get("additionalProperties").is_none());
        assert!(clean.get("title").is_none());
        let city = clean.get("properties").unwrap().get("city").unwrap();
        assert_eq!(city.get("type").unwrap().as_str(), Some("string"));
        assert_eq!(city.get("nullable").unwrap().as_bool(), Some(true));
        assert!(city.get("default").is_none());

        let any_of_schema = json!({
            "description": "Optional count",
            "anyOf": [
                { "type": "integer", "minimum": 1 },
                { "type": "null" }
            ]
        });
        let merged = sanitize_gemini_schema(&any_of_schema);
        assert_eq!(merged.get("description").and_then(|v| v.as_str()), Some("Optional count"));
        assert_eq!(merged.get("type").and_then(|v| v.as_str()), Some("integer"));
        assert_eq!(merged.get("minimum").and_then(|v| v.as_i64()), Some(1));
        assert_eq!(merged.get("nullable").and_then(|v| v.as_bool()), Some(true));
        assert!(merged.get("anyOf").is_none());
    }

    #[test]
    fn test_parse_pcm_sample_rate() {
        assert_eq!(parse_pcm_sample_rate("audio/pcm;rate=24000"), 24000);
        assert_eq!(parse_pcm_sample_rate("audio/pcm; rate=16000"), 16000);
        assert_eq!(parse_pcm_sample_rate("audio/pcm"), 24000);
    }

    #[test]
    fn test_build_setup_payload_format() {
        let payload_str = build_setup_payload("gemini-2.5-flash", "You are Joren.", &[], Some("h1"));
        let v: Value = serde_json::from_str(&payload_str).unwrap();
        let setup = v.get("setup").unwrap();
        assert_eq!(setup["model"], "models/gemini-2.5-flash");
        assert_eq!(setup["generationConfig"]["responseModalities"][0], "AUDIO");
        assert_eq!(setup["generationConfig"]["mediaResolution"], "MEDIA_RESOLUTION_HIGH");
        assert_eq!(
            setup["realtimeInputConfig"]["automaticActivityDetection"]["silenceDurationMs"],
            260
        );
        assert_eq!(setup["sessionResumption"]["handle"], "h1");
    }
}
