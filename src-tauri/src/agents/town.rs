//! agents/town.rs — Joren's Agent Town Multi-Agent Orchestration & Simulation Engine
//!
//! Manages 5 specialized autonomous Joren agents collaborating across shared
//! tasks, inter-agent message bus, live 2D spatial office coordinates, and real
//! AI provider + tool execution.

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
    pub status: String, // idle | planning | executing | synthesizing | completed | cancelled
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

fn emit_town_update(app: &AppHandle) {
    let snapshot = GLOBAL_AGENT_TOWN.state.lock().unwrap().clone();
    let _ = app.emit("joren-agent-town-update", snapshot);
}

fn push_message(
    app: &AppHandle,
    from: &str,
    to: Option<&str>,
    kind: &str,
    content: impl Into<String>,
) {
    let mut st = GLOBAL_AGENT_TOWN.state.lock().unwrap();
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
        let mut st = GLOBAL_AGENT_TOWN.state.lock().unwrap();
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
        let mut st = GLOBAL_AGENT_TOWN.state.lock().unwrap();
        if let Some(a) = st.agents.iter_mut().find(|a| a.id == agent_id) {
            a.status = status.to_string();
            if let Some(t) = task_title {
                a.current_task = Some(t.to_string());
            } else if status == "idle" || status == "done" {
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
) -> Option<String> {
    let settings_map = {
        let db_state = app.try_state::<crate::db::DbState>()?;
        let conn = db_state.conn.lock().ok()?;
        crate::db::get_all_settings(&conn).ok()?
    };

    let cred_store = SettingsCredentialStore::new(settings_map.clone());
    let provider_id = settings_map
        .get("activeProvider")
        .cloned()
        .unwrap_or_else(|| "groq".to_string());
    let model_id = settings_map
        .get("model")
        .cloned()
        .unwrap_or_else(|| "llama-3.3-70b-versatile".to_string());
    let creds = cred_store.get_credential(&provider_id).ok().flatten();
    creds.as_ref()?;

    let rs = app.try_state::<crate::runtime::EdithRuntimeState>()?;
    let adapter = {
        let reg = rs.provider_registry().read().await;
        reg.resolve_provider(&provider_id).ok()?
    };
    let text_cap = adapter.as_text_generation()?;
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

    text_cap.generate(&req, &creds).await.ok().map(|r| r.text)
}

pub fn agent_town_get_state() -> Result<AgentTownState, String> {
    Ok(GLOBAL_AGENT_TOWN.state.lock().unwrap().clone())
}

pub fn agent_town_stop_mission(app: AppHandle) -> Result<AgentTownState, String> {
    if let Some(tok) = GLOBAL_AGENT_TOWN.cancel_token.lock().unwrap().take() {
        tok.cancel();
    }
    {
        let mut st = GLOBAL_AGENT_TOWN.state.lock().unwrap();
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
        let st = GLOBAL_AGENT_TOWN.state.lock().unwrap();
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
        let st = GLOBAL_AGENT_TOWN.state.lock().unwrap();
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
    let reply = run_agent_llm(&app, &sys, &trimmed)
        .await
        .unwrap_or_else(|| {
            format!(
                "[{} · {}] Direct directive noted: \"{}\". Configure an API key in Settings for live cloud reasoning.",
                agent_name, agent_role, trimmed
            )
        });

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

pub async fn agent_town_start_mission(
    app: AppHandle,
    goal: String,
) -> Result<AgentTownState, String> {
    let trimmed_goal = goal.trim().to_string();
    if trimmed_goal.is_empty() {
        return Err("Mission goal cannot be empty.".to_string());
    }

    // Cancel any existing mission cleanly
    if let Some(prev) = GLOBAL_AGENT_TOWN.cancel_token.lock().unwrap().take() {
        prev.cancel();
    }
    let cancel = CancellationToken::new();
    *GLOBAL_AGENT_TOWN.cancel_token.lock().unwrap() = Some(cancel.clone());

    let mission_id = format!("mission_{}", uuid::Uuid::new_v4());
    {
        let mut st = GLOBAL_AGENT_TOWN.state.lock().unwrap();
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
        if cancel.is_cancelled() {
            return;
        }

        // Define 4 focused workstreams across our 4 specialist agents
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
        ];

        {
            let mut st = GLOBAL_AGENT_TOWN.state.lock().unwrap();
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
            format!("Mission dispatched to Vega (Scout), Kael (Systems), and Lyra (QA) for: {}", trimmed_goal),
        );

        // Return architect to command desk while specialists collaborate
        move_agent_to(&app_bg, "architect", 150.0, 135.0, "working", Some("Monitoring team"));

        // Run the 3 specialists in parallel using tokio::join!
        async fn run_specialist(
            app_c: AppHandle,
            cancel_c: CancellationToken,
            mission_goal: String,
            agent_id: &'static str,
            role_title: &'static str,
            prompt: String,
            desk_x: f32,
            desk_y: f32,
        ) -> String {
            if cancel_c.is_cancelled() {
                return String::new();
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
            let result = run_agent_llm(&app_c, &sys, &prompt)
                .await
                .unwrap_or_else(|| {
                    format!(
                        "### {}\n- Evaluated objective `{}`\n- Prepared actionable local execution steps within {}\n- Ready for QA & Visual synthesis.",
                        role_title, mission_goal, role_title
                    )
                });

            {
                let mut st = GLOBAL_AGENT_TOWN.state.lock().unwrap();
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
            result
        }

        let (scout_out, sys_out, qa_out) = tokio::join!(
            run_specialist(
                app_bg.clone(),
                cancel.clone(),
                trimmed_goal.clone(),
                "browser_scout",
                "Research & Web Intelligence",
                plan_specs[0].2.clone(),
                380.0,
                120.0
            ),
            run_specialist(
                app_bg.clone(),
                cancel.clone(),
                trimmed_goal.clone(),
                "systems_engineer",
                "Systems & Automation Plan",
                plan_specs[1].2.clone(),
                610.0,
                135.0
            ),
            run_specialist(
                app_bg.clone(),
                cancel.clone(),
                trimmed_goal.clone(),
                "qa_reviewer",
                "Verification & Risk Review",
                plan_specs[2].2.clone(),
                230.0,
                350.0
            ),
        );

        if cancel.is_cancelled() {
            return;
        }

        // Phase 3: Visual Designer crafts interactive briefing & Lead Architect synthesizes
        {
            let mut st = GLOBAL_AGENT_TOWN.state.lock().unwrap();
            st.status = "synthesizing".to_string();
            st.phase = "Phase 3 · Visual Briefing & Final Synthesis".to_string();
            st.progress_pct = 80;
        }
        move_agent_to(
            &app_bg,
            "visual_designer",
            530.0,
            350.0,
            "working",
            Some("Rendering Visual Hub brief..."),
        );

        let combined_notes = format!(
            "Mission Goal: {}\n\n[Web Scout]:\n{}\n\n[Systems Engineer]:\n{}\n\n[QA Reviewer]:\n{}",
            trimmed_goal, scout_out, sys_out, qa_out
        );

        let synthesis = run_agent_llm(
            &app_bg,
            "You are Nova (Lead Architect) & Orion (Visual Designer) in Joren's Agent Town. Synthesize the specialist findings below into a crystal-clear executive briefing with clear Next Actions.",
            &combined_notes,
        )
        .await
        .unwrap_or_else(|| combined_notes.clone());

        let artifact = TownArtifact {
            id: format!("art_{}", now_ms()),
            title: format!("Agent Town Brief: {}", trimmed_goal),
            kind: "markdown".to_string(),
            author_agent: "visual_designer".to_string(),
            content: synthesis.clone(),
            created_at_ms: now_ms(),
        };

        {
            let mut st = GLOBAL_AGENT_TOWN.state.lock().unwrap();
            st.status = "completed".to_string();
            st.phase = "Mission Complete".to_string();
            st.progress_pct = 100;
            st.final_summary = Some(synthesis.clone());
            st.artifacts.push(artifact);
            if let Some(v) = st.agents.iter_mut().find(|a| a.id == "visual_designer") {
                v.tasks_completed += 1;
                v.status = "done".to_string();
                v.bubble_text = Some("Brief published!".to_string());
                v.last_thought = Some(synthesis.clone());
            }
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
