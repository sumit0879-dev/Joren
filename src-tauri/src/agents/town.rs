//! agents/town.rs — Joren's Agent Town Multi-Agent Orchestration & Simulation Engine
//!
//! Manages 5 specialized Joren agent personas (1 Lead Architect + 4 specialists)
//! collaborating across shared tasks, inter-agent message bus, and live 2D spatial
//! office coordinates using coordinated LLM reasoning passes (`tools: None`).
//! Direct browser/desktop/shell tool invocation is not performed here.

use crate::ai::credentials::{CredentialStore, SettingsCredentialStore};
use crate::ai::provider::{ChatMessage, GenerateRequest};
use crate::task::CancellationToken;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TownAgent {
    pub id: String,
    pub name: String,
    pub role: String,
    pub specialty: String,
    pub accent: String,
    pub status: String, // idle | walking | thinking | working | reviewing | done | error
    pub x: f32,
    pub y: f32,
    pub target_x: f32,
    pub target_y: f32,
    pub desk_x: f32,
    pub desk_y: f32,
    pub current_task: Option<String>,
    pub bubble_text: Option<String>,
    pub last_thought: Option<String>,
    pub tasks_completed: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TownTask {
    pub id: String,
    pub title: String,
    pub assigned_to: String,
    pub status: String, // pending | running | completed | failed
    pub output: Option<String>,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TownMessage {
    pub id: String,
    pub from_agent: String,
    pub to_agent: Option<String>,
    pub kind: String, // directive | progress | handoff | review | direct | system
    pub content: String,
    pub timestamp_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TownArtifact {
    pub id: String,
    pub title: String,
    pub kind: String, // markdown | html | json
    pub author_agent: String,
    pub content: String,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentTownState {
    pub mission_id: Option<String>,
    pub goal: Option<String>,
    pub status: String, // idle | planning | executing | synthesizing | completed | failed | cancelled
    pub phase: String,
    pub progress_pct: u8,
    pub agents: Vec<TownAgent>,
    pub tasks: Vec<TownTask>,
    pub messages: Vec<TownMessage>,
    pub artifacts: Vec<TownArtifact>,
    pub final_summary: Option<String>,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn default_agents() -> Vec<TownAgent> {
    vec![
        TownAgent {
            id: "architect".to_string(),
            name: "Nova".to_string(),
            role: "Lead Architect".to_string(),
            specialty: "Decomposition, planning & synthesis".to_string(),
            accent: "#22d3ee".to_string(),
            status: "idle".to_string(),
            x: 150.0,
            y: 135.0,
            target_x: 150.0,
            target_y: 135.0,
            desk_x: 150.0,
            desk_y: 135.0,
            current_task: None,
            bubble_text: Some("Standby in command bay".to_string()),
            last_thought: None,
            tasks_completed: 0,
        },
        TownAgent {
            id: "browser_scout".to_string(),
            name: "Vega".to_string(),
            role: "Browser Scout".to_string(),
            specialty: "Live web search & CEF inspection".to_string(),
            accent: "#38bdf8".to_string(),
            status: "idle".to_string(),
            x: 380.0,
            y: 120.0,
            target_x: 380.0,
            target_y: 120.0,
            desk_x: 380.0,
            desk_y: 120.0,
            current_task: None,
            bubble_text: Some("CEF scouts armed".to_string()),
            last_thought: None,
            tasks_completed: 0,
        },
        TownAgent {
            id: "systems_engineer".to_string(),
            name: "Kael".to_string(),
            role: "Systems Engineer".to_string(),
            specialty: "Desktop automation, OS & code ops".to_string(),
            accent: "#a855f7".to_string(),
            status: "idle".to_string(),
            x: 610.0,
            y: 135.0,
            target_x: 610.0,
            target_y: 135.0,
            desk_x: 610.0,
            desk_y: 135.0,
            current_task: None,
            bubble_text: Some("System telemetry nominal".to_string()),
            last_thought: None,
            tasks_completed: 0,
        },
        TownAgent {
            id: "qa_reviewer".to_string(),
            name: "Lyra".to_string(),
            role: "QA Reviewer".to_string(),
            specialty: "Verification, edge-case & risk audit".to_string(),
            accent: "#34d399".to_string(),
            status: "idle".to_string(),
            x: 230.0,
            y: 350.0,
            target_x: 230.0,
            target_y: 350.0,
            desk_x: 230.0,
            desk_y: 350.0,
            current_task: None,
            bubble_text: Some("Verification suite ready".to_string()),
            last_thought: None,
            tasks_completed: 0,
        },
        TownAgent {
            id: "visual_designer".to_string(),
            name: "Orion".to_string(),
            role: "Visual Designer".to_string(),
            specialty: "Visual Hub dashboards & briefs".to_string(),
            accent: "#f59e0b".to_string(),
            status: "idle".to_string(),
            x: 530.0,
            y: 350.0,
            target_x: 530.0,
            target_y: 350.0,
            desk_x: 530.0,
            desk_y: 350.0,
            current_task: None,
            bubble_text: Some("Canvas renderer hot".to_string()),
            last_thought: None,
            tasks_completed: 0,
        },
    ]
}

struct TownRuntime {
    state: Mutex<AgentTownState>,
    cancel_token: Mutex<Option<CancellationToken>>,
}

impl Default for TownRuntime {
    fn default() -> Self {
        Self {
            state: Mutex::new(AgentTownState {
                mission_id: None,
                goal: None,
                status: "idle".to_string(),
                phase: "Standby".to_string(),
                progress_pct: 0,
                agents: default_agents(),
                tasks: Vec::new(),
                messages: Vec::new(),
                artifacts: Vec::new(),
                final_summary: None,
            }),
            cancel_token: Mutex::new(None),
        }
    }
}

lazy_static::lazy_static! {
    static ref GLOBAL_AGENT_TOWN: Arc<TownRuntime> = Arc::new(TownRuntime::default());
}

fn lock_state() -> std::sync::MutexGuard<'static, AgentTownState> {
    GLOBAL_AGENT_TOWN
        .state
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn lock_cancel() -> std::sync::MutexGuard<'static, Option<CancellationToken>> {
    GLOBAL_AGENT_TOWN
        .cancel_token
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn is_mission_current(mission_id: &str, cancel: &CancellationToken) -> bool {
    !cancel.is_cancelled() && lock_state().mission_id.as_deref() == Some(mission_id)
}

fn emit_town_update(app: &AppHandle) {
    let snapshot = lock_state().clone();
    let _ = app.emit("joren-agent-town-update", snapshot);
}

fn push_message(
    app: &AppHandle,
    from: &str,
    to: Option<&str>,
    kind: &str,
    content: impl Into<String>,
) {
    let mut st = lock_state();
    st.messages.push(TownMessage {
        id: format!("msg_{}", uuid::Uuid::new_v4()),
        from_agent: from.to_string(),
        to_agent: to.map(|s| s.to_string()),
        kind: kind.to_string(),
        content: content.into(),
        timestamp_ms: now_ms(),
    });
    if st.messages.len() > 80 {
        let excess = st.messages.len() - 80;
        st.messages.drain(0..excess);
    }
    drop(st);
    emit_town_update(app);
}

fn move_agent_to(app: &AppHandle, agent_id: &str, x: f32, y: f32, status: &str, bubble: Option<&str>) {
    {
        let mut st = lock_state();
        if let Some(a) = st.agents.iter_mut().find(|a| a.id == agent_id) {
            a.target_x = x;
            a.target_y = y;
            a.x = x;
            a.y = y;
            a.status = status.to_string();
            if let Some(b) = bubble {
                a.bubble_text = Some(b.to_string());
            }
        }
    }
    emit_town_update(app);
}

fn update_agent_work(
    app: &AppHandle,
    agent_id: &str,
    status: &str,
    task_title: Option<&str>,
    bubble: Option<&str>,
    thought: Option<&str>,
) {
    {
        let mut st = lock_state();
        if let Some(a) = st.agents.iter_mut().find(|a| a.id == agent_id) {
            a.status = status.to_string();
            if let Some(t) = task_title {
                a.current_task = Some(t.to_string());
            } else if status == "idle" || status == "done" || status == "error" {
                a.current_task = None;
            }
            if let Some(b) = bubble {
                a.bubble_text = Some(b.to_string());
            }
            if let Some(th) = thought {
                a.last_thought = Some(th.to_string());
            }
        }
    }
    emit_town_update(app);
}

async fn run_agent_llm(
    app: &AppHandle,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String, String> {
    let settings_map = {
        let db_state = app
            .try_state::<crate::db::DbState>()
            .ok_or_else(|| "Database state unavailable.".to_string())?;
        let conn = db_state
            .conn
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::db::get_all_settings(&conn)
            .map_err(|e| format!("Failed to read settings: {}", e))?
    };

    let cred_store = SettingsCredentialStore::new(settings_map.clone());
    let provider_id = settings_map
        .get("selectedProvider")
        .or_else(|| settings_map.get("activeProvider"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "groq".to_string());
    let model_id = settings_map
        .get("selectedModel")
        .or_else(|| settings_map.get("model"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "llama-3.3-70b-versatile".to_string());
    let creds = cred_store
        .get_credential(&provider_id)
        .map_err(|e| crate::ai::errors::sanitize_error_message(&e.to_string()))?;
    if creds.is_none() && provider_id != "local" {
        return Err(format!(
            "No API key configured for provider '{}'. Configure it in Settings.",
            provider_id
        ));
    }

    let rs = app
        .try_state::<crate::runtime::EdithRuntimeState>()
        .ok_or_else(|| "Runtime state unavailable.".to_string())?;
    let adapter = {
        let reg = rs.provider_registry().read().await;
        reg.resolve_provider(&provider_id)
            .map_err(|e| crate::ai::errors::sanitize_error_message(&e.to_string()))?
    };
    let text_cap = adapter
        .as_text_generation()
        .ok_or_else(|| format!("Provider '{}' does not support text generation.", provider_id))?;
    let req = GenerateRequest {
        model: model_id,
        messages: vec![
            ChatMessage::system(system_prompt.to_string()),
            ChatMessage::user(user_prompt.to_string()),
        ],
        temperature: 0.4,
        max_tokens: Some(900),
        stream: false,
        tools: None,
        tool_choice: None,
    };

    text_cap
        .generate(&req, &creds)
        .await
        .map(|r| r.text)
        .map_err(|e| crate::ai::errors::sanitize_error_message(&e.to_string()))
}

pub fn agent_town_get_state() -> Result<AgentTownState, String> {
    Ok(lock_state().clone())
}

pub fn agent_town_stop_mission(app: AppHandle) -> Result<AgentTownState, String> {
    if let Some(tok) = lock_cancel().take() {
        tok.cancel();
    }
    {
        let mut st = lock_state();
        if st.status == "planning" || st.status == "executing" || st.status == "synthesizing" {
            st.status = "cancelled".to_string();
            st.phase = "Stopped by operator".to_string();
        }
        for a in st.agents.iter_mut() {
            a.x = a.desk_x;
            a.y = a.desk_y;
            a.target_x = a.desk_x;
            a.target_y = a.desk_y;
            a.status = "idle".to_string();
            a.current_task = None;
            a.bubble_text = Some("Standby".to_string());
        }
    }
    emit_town_update(&app);
    agent_town_get_state()
}

pub async fn agent_town_send_message(
    app: AppHandle,
    agent_id: String,
    message: String,
) -> Result<AgentTownState, String> {
    let trimmed = message.trim().to_string();
    if trimmed.is_empty() {
        return Err("Message cannot be empty".to_string());
    }

    let (agent_name, agent_role, agent_specialty, desk_x, desk_y) = {
        let st = lock_state();
        let ag = st
            .agents
            .iter()
            .find(|a| a.id == agent_id)
            .ok_or_else(|| format!("Unknown agent '{}'", agent_id))?;
        (
            ag.name.clone(),
            ag.role.clone(),
            ag.specialty.clone(),
            ag.desk_x,
            ag.desk_y,
        )
    };

    push_message(&app, "operator", Some(&agent_id), "direct", &trimmed);
    move_agent_to(
        &app,
        &agent_id,
        desk_x,
        desk_y,
        "thinking",
        Some("Reading direct directive..."),
    );

    let mission_ctx = {
        let st = lock_state();
        format!(
            "Current mission: {:?} (phase: {}). Recent tasks: {}",
            st.goal,
            st.phase,
            st.tasks.len()
        )
    };

    let sys = format!(
        "You are {}, the {} in Joren's Agent Town. Specialty: {}. {}. Respond concisely and actionably.",
        agent_name, agent_role, agent_specialty, mission_ctx
    );
    match run_agent_llm(&app, &sys, &trimmed).await {
        Ok(reply) => {
            update_agent_work(
                &app,
                &agent_id,
                "idle",
                None,
                Some("Replied to operator"),
                Some(&reply),
            );
            push_message(&app, &agent_id, Some("operator"), "direct", reply);
            agent_town_get_state()
        }
        Err(err) => {
            update_agent_work(
                &app,
                &agent_id,
                "error",
                None,
                Some("LLM request failed"),
                Some(&err),
            );
            push_message(
                &app,
                &agent_id,
                Some("operator"),
                "system",
                format!("[{} · {}] Failed to respond: {}", agent_name, agent_role, err),
            );
            Err(err)
        }
    }
}

pub async fn agent_town_start_mission(
    app: AppHandle,
    goal: String,
) -> Result<AgentTownState, String> {
    let trimmed_goal = goal.trim().to_string();
    if trimmed_goal.is_empty() {
        return Err("Mission goal cannot be empty.".to_string());
    }

    // Cancel any existing mission cleanly
    if let Some(prev) = lock_cancel().take() {
        prev.cancel();
    }
    let cancel = CancellationToken::new();
    *lock_cancel() = Some(cancel.clone());

    let mission_id = format!("mission_{}", uuid::Uuid::new_v4());
    {
        let mut st = lock_state();
        let mut agents = default_agents();
        for (idx, a) in agents.iter_mut().enumerate() {
            if let Some(old) = st.agents.get(idx) {
                a.tasks_completed = old.tasks_completed;
            }
        }
        *st = AgentTownState {
            mission_id: Some(mission_id.clone()),
            goal: Some(trimmed_goal.clone()),
            status: "planning".to_string(),
            phase: "Phase 1 · Briefing & Decomposition".to_string(),
            progress_pct: 10,
            agents,
            tasks: Vec::new(),
            messages: vec![TownMessage {
                id: format!("msg_{}", uuid::Uuid::new_v4()),
                from_agent: "operator".to_string(),
                to_agent: Some("architect".to_string()),
                kind: "directive".to_string(),
                content: trimmed_goal.clone(),
                timestamp_ms: now_ms(),
            }],
            artifacts: Vec::new(),
            final_summary: None,
        };
    }
    emit_town_update(&app);

    let app_bg = app.clone();
    tokio::spawn(async move {
        // Walk Lead Architect to Briefing Table center (380, 235)
        move_agent_to(
            &app_bg,
            "architect",
            380.0,
            235.0,
            "thinking",
            Some("Decomposing mission plan..."),
        );
        tokio::time::sleep(std::time::Duration::from_millis(450)).await;
        if !is_mission_current(&mission_id, &cancel) {
            return;
        }

        // Define 4 focused workstreams across all 4 specialist agents
        let plan_specs = vec![
            (
                "browser_scout",
                "Research & external web intelligence",
                format!(
                    "Analyze web/external research angles, sources, and facts needed for: {}",
                    trimmed_goal
                ),
            ),
            (
                "systems_engineer",
                "Technical architecture & desktop execution strategy",
                format!(
                    "Design system steps, commands, files, or Windows automation approach for: {}",
                    trimmed_goal
                ),
            ),
            (
                "qa_reviewer",
                "Risk audit, edge cases & verification checklist",
                format!(
                    "Identify security checks, failure modes, and verification tests for: {}",
                    trimmed_goal
                ),
            ),
            (
                "visual_designer",
                "Visual layout & briefing structure",
                format!(
                    "Propose a clear visual layout, key metrics, and scannable sections for presenting results on: {}",
                    trimmed_goal
                ),
            ),
        ];

        {
            let mut st = lock_state();
            if st.mission_id.as_deref() != Some(mission_id.as_str()) || cancel.is_cancelled() {
                return;
            }
            st.status = "executing".to_string();
            st.phase = "Phase 2 · Parallel Specialist Execution".to_string();
            st.progress_pct = 30;
            for (agent_id, title, _) in &plan_specs {
                st.tasks.push(TownTask {
                    id: format!("task_{}_{}", agent_id, now_ms()),
                    title: title.to_string(),
                    assigned_to: agent_id.to_string(),
                    status: "running".to_string(),
                    output: None,
                    updated_at_ms: now_ms(),
                });
            }
        }
        push_message(
            &app_bg,
            "architect",
            None,
            "handoff",
            format!(
                "Mission dispatched to Vega (Scout), Kael (Systems), Lyra (QA), and Orion (Visual) for: {}",
                trimmed_goal
            ),
        );

        // Return architect to command desk while specialists collaborate
        move_agent_to(
            &app_bg,
            "architect",
            150.0,
            135.0,
            "working",
            Some("Monitoring team"),
        );

        // Run all 4 specialists in parallel using tokio::join!
        async fn run_specialist(
            app_c: AppHandle,
            mission_id_c: String,
            cancel_c: CancellationToken,
            agent_id: &'static str,
            role_title: &'static str,
            prompt: String,
            desk_x: f32,
            desk_y: f32,
        ) -> Result<String, String> {
            if !is_mission_current(&mission_id_c, &cancel_c) {
                return Err("Mission cancelled".to_string());
            }
            move_agent_to(
                &app_c,
                agent_id,
                380.0,
                245.0,
                "walking",
                Some("Picking up brief..."),
            );
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
            if !is_mission_current(&mission_id_c, &cancel_c) {
                return Err("Mission cancelled".to_string());
            }
            move_agent_to(
                &app_c,
                agent_id,
                desk_x,
                desk_y,
                "working",
                Some("Executing specialist analysis..."),
            );
            update_agent_work(
                &app_c,
                agent_id,
                "working",
                Some(role_title),
                Some("Working..."),
                Some(&prompt),
            );

            let sys = format!(
                "You are a specialist agent ({}) inside Joren's Agent Town. Produce a tight, high-signal, factual Markdown section (5-8 bullets max) covering your exact specialty for this mission.",
                role_title
            );
            let llm_res = run_agent_llm(&app_c, &sys, &prompt).await;
            if !is_mission_current(&mission_id_c, &cancel_c) {
                return Err("Mission cancelled".to_string());
            }

            match llm_res {
                Ok(result) => {
                    {
                        let mut st = lock_state();
                        if st.mission_id.as_deref() != Some(mission_id_c.as_str())
                            || cancel_c.is_cancelled()
                        {
                            return Err("Mission cancelled".to_string());
                        }
                        if let Some(t) = st.tasks.iter_mut().find(|t| t.assigned_to == agent_id) {
                            t.status = "completed".to_string();
                            t.output = Some(result.clone());
                            t.updated_at_ms = now_ms();
                        }
                        if let Some(a) = st.agents.iter_mut().find(|a| a.id == agent_id) {
                            a.tasks_completed += 1;
                            a.status = "done".to_string();
                            a.current_task = None;
                            a.bubble_text = Some("Deliverable ready".to_string());
                            a.last_thought = Some(result.clone());
                        }
                    }
                    push_message(
                        &app_c,
                        agent_id,
                        Some("architect"),
                        "progress",
                        format!("Completed {} deliverable.", role_title),
                    );
                    Ok(result)
                }
                Err(err) => {
                    {
                        let mut st = lock_state();
                        if st.mission_id.as_deref() != Some(mission_id_c.as_str())
                            || cancel_c.is_cancelled()
                        {
                            return Err("Mission cancelled".to_string());
                        }
                        if let Some(t) = st.tasks.iter_mut().find(|t| t.assigned_to == agent_id) {
                            t.status = "failed".to_string();
                            t.output = Some(format!("Error: {}", err));
                            t.updated_at_ms = now_ms();
                        }
                        if let Some(a) = st.agents.iter_mut().find(|a| a.id == agent_id) {
                            a.status = "error".to_string();
                            a.current_task = None;
                            a.bubble_text = Some("Task failed".to_string());
                            a.last_thought = Some(err.clone());
                        }
                    }
                    push_message(
                        &app_c,
                        agent_id,
                        Some("architect"),
                        "system",
                        format!("{} failed: {}", role_title, err),
                    );
                    Err(err)
                }
            }
        }

        let (scout_out, sys_out, qa_out, vis_out) = tokio::join!(
            run_specialist(
                app_bg.clone(),
                mission_id.clone(),
                cancel.clone(),
                "browser_scout",
                "Research & Web Intelligence",
                plan_specs[0].2.clone(),
                380.0,
                120.0
            ),
            run_specialist(
                app_bg.clone(),
                mission_id.clone(),
                cancel.clone(),
                "systems_engineer",
                "Systems & Automation Plan",
                plan_specs[1].2.clone(),
                610.0,
                135.0
            ),
            run_specialist(
                app_bg.clone(),
                mission_id.clone(),
                cancel.clone(),
                "qa_reviewer",
                "Verification & Risk Review",
                plan_specs[2].2.clone(),
                230.0,
                350.0
            ),
            run_specialist(
                app_bg.clone(),
                mission_id.clone(),
                cancel.clone(),
                "visual_designer",
                "Visual Layout & Briefing Design",
                plan_specs[3].2.clone(),
                530.0,
                350.0
            ),
        );

        if !is_mission_current(&mission_id, &cancel) {
            return;
        }

        let all_results = [
            ("Web Scout", &scout_out),
            ("Systems Engineer", &sys_out),
            ("QA Reviewer", &qa_out),
            ("Visual Designer", &vis_out),
        ];
        let succeeded_count = all_results.iter().filter(|(_, r)| r.is_ok()).count();
        if succeeded_count == 0 {
            let first_err = all_results
                .iter()
                .find_map(|(_, r)| r.as_ref().err().cloned())
                .unwrap_or_else(|| "All specialist tasks failed.".to_string());
            {
                let mut st = lock_state();
                if st.mission_id.as_deref() != Some(mission_id.as_str()) || cancel.is_cancelled() {
                    return;
                }
                st.status = "failed".to_string();
                st.phase = "Mission Failed".to_string();
                st.progress_pct = 100;
                st.final_summary = Some(format!("Mission failed: {}", first_err));
                if let Some(a) = st.agents.iter_mut().find(|a| a.id == "architect") {
                    a.status = "error".to_string();
                    a.bubble_text = Some("Mission failed".to_string());
                    a.last_thought = Some(first_err.clone());
                }
            }
            push_message(
                &app_bg,
                "architect",
                None,
                "system",
                format!("Mission failed — no specialist succeeded: {}", first_err),
            );
            emit_town_update(&app_bg);
            return;
        }

        // Phase 3: Lead Architect synthesizes specialist outputs
        {
            let mut st = lock_state();
            if st.mission_id.as_deref() != Some(mission_id.as_str()) || cancel.is_cancelled() {
                return;
            }
            st.status = "synthesizing".to_string();
            st.phase = "Phase 3 · Visual Briefing & Final Synthesis".to_string();
            st.progress_pct = 80;
        }
        emit_town_update(&app_bg);

        let format_section = |label: &str, res: &Result<String, String>| -> String {
            match res {
                Ok(text) => format!("[{}]:\n{}", label, text),
                Err(err) => format!("[{} — FAILED]:\n{}", label, err),
            }
        };

        let combined_notes = format!(
            "Mission Goal: {}\n\n{}\n\n{}\n\n{}\n\n{}",
            trimmed_goal,
            format_section("Web Scout", &scout_out),
            format_section("Systems Engineer", &sys_out),
            format_section("QA Reviewer", &qa_out),
            format_section("Visual Designer", &vis_out),
        );

        let synth_res = run_agent_llm(
            &app_bg,
            "You are Nova (Lead Architect) & Orion (Visual Designer) in Joren's Agent Town. Synthesize the specialist findings below into a crystal-clear executive briefing with clear Next Actions. Explicitly note any specialist section marked FAILED.",
            &combined_notes,
        )
        .await;

        if !is_mission_current(&mission_id, &cancel) {
            return;
        }

        let synthesis = match synth_res {
            Ok(s) => s,
            Err(err) => {
                {
                    let mut st = lock_state();
                    if st.mission_id.as_deref() != Some(mission_id.as_str())
                        || cancel.is_cancelled()
                    {
                        return;
                    }
                    st.status = "failed".to_string();
                    st.phase = "Synthesis Failed".to_string();
                    st.progress_pct = 100;
                    st.final_summary = Some(format!(
                        "Final synthesis failed ({}):\n\n{}",
                        err, combined_notes
                    ));
                    if let Some(a) = st.agents.iter_mut().find(|a| a.id == "architect") {
                        a.status = "error".to_string();
                        a.bubble_text = Some("Synthesis failed".to_string());
                        a.last_thought = Some(err.clone());
                    }
                }
                push_message(
                    &app_bg,
                    "architect",
                    None,
                    "system",
                    format!("Final synthesis failed: {}", err),
                );
                emit_town_update(&app_bg);
                return;
            }
        };

        let artifact = TownArtifact {
            id: format!("art_{}", now_ms()),
            title: format!("Agent Town Brief: {}", trimmed_goal),
            kind: "markdown".to_string(),
            author_agent: "visual_designer".to_string(),
            content: synthesis.clone(),
            created_at_ms: now_ms(),
        };

        {
            let mut st = lock_state();
            if st.mission_id.as_deref() != Some(mission_id.as_str()) || cancel.is_cancelled() {
                return;
            }
            st.status = "completed".to_string();
            st.phase = if succeeded_count == all_results.len() {
                "Mission Complete".to_string()
            } else {
                format!(
                    "Mission Complete ({}/{} specialists succeeded)",
                    succeeded_count,
                    all_results.len()
                )
            };
            st.progress_pct = 100;
            st.final_summary = Some(synthesis.clone());
            st.artifacts.push(artifact);
            if let Some(a) = st.agents.iter_mut().find(|a| a.id == "architect") {
                a.tasks_completed += 1;
                a.status = "done".to_string();
                a.bubble_text = Some("Mission accomplished!".to_string());
                a.last_thought = Some(synthesis.clone());
            }
        }
        push_message(
            &app_bg,
            "architect",
            None,
            "review",
            "Mission complete! Shared deliverable published in Agent Town Artifacts.",
        );
        emit_town_update(&app_bg);

        // Emit helpful Visual Hub event too so user can view report cleanly
        let _ = app_bg.emit(
            "joren-agent-town-complete",
            json!({
                "mission_id": mission_id,
                "goal": trimmed_goal,
                "summary": synthesis
            }),
        );
    });

    agent_town_get_state()
}
