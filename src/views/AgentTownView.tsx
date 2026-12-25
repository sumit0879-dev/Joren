import React, { useEffect, useRef, useState } from 'react';
import ReactMarkdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import {
  Users,
  Play,
  Square,
  Send,
  Sparkles,
  CheckCircle2,
  XCircle,
  Clock,
  Circle,
  MessageSquare,
  FileCode2,
  Terminal,
  Eye,
  Cpu,
} from 'lucide-react';
import {
  getAgentTownState,
  startAgentTownMission,
  sendAgentTownMessage,
  stopAgentTownMission,
  onAgentTownUpdated,
  type AgentTownState,
  type TownAgent,
} from '../services/tauri';
import { useApp } from '../context/AppContext';

const PRESET_MISSIONS = [
  'Analyze Joren system diagnostics & optimization opportunities',
  'Research modern desktop AI browser UX & build a concise design brief',
  'Draft an automated QA test plan and security audit checklist',
];

const INITIAL_FALLBACK_STATE: AgentTownState = {
  mission_id: null,
  goal: null,
  status: 'idle',
  phase: 'Standby · Command Deck Ready',
  progress_pct: 0,
  agents: [
    {
      id: 'architect',
      name: 'Nova',
      role: 'Lead Architect',
      specialty: 'Decomposition, planning & synthesis',
      accent: '#22d3ee',
      status: 'idle',
      x: 150,
      y: 135,
      target_x: 150,
      target_y: 135,
      desk_x: 150,
      desk_y: 135,
      bubble_text: 'Standby in command bay',
      tasks_completed: 0,
    },
    {
      id: 'browser_scout',
      name: 'Vega',
      role: 'Browser Scout',
      specialty: 'Live web search & CEF inspection',
      accent: '#38bdf8',
      status: 'idle',
      x: 380,
      y: 120,
      target_x: 380,
      target_y: 120,
      desk_x: 380,
      desk_y: 120,
      bubble_text: 'CEF scouts armed',
      tasks_completed: 0,
    },
    {
      id: 'systems_engineer',
      name: 'Kael',
      role: 'Systems Engineer',
      specialty: 'Desktop automation, OS & code ops',
      accent: '#a855f7',
      status: 'idle',
      x: 610,
      y: 135,
      target_x: 610,
      target_y: 135,
      desk_x: 610,
      desk_y: 135,
      bubble_text: 'System telemetry nominal',
      tasks_completed: 0,
    },
    {
      id: 'qa_reviewer',
      name: 'Lyra',
      role: 'QA Reviewer',
      specialty: 'Verification, edge-case & risk audit',
      accent: '#34d399',
      status: 'idle',
      x: 230,
      y: 350,
      target_x: 230,
      target_y: 350,
      desk_x: 230,
      desk_y: 350,
      bubble_text: 'Verification suite ready',
      tasks_completed: 0,
    },
    {
      id: 'visual_designer',
      name: 'Orion',
      role: 'Visual Designer',
      specialty: 'Visual Hub dashboards & briefs',
      accent: '#f59e0b',
      status: 'idle',
      x: 530,
      y: 350,
      target_x: 530,
      target_y: 350,
      desk_x: 530,
      desk_y: 350,
      bubble_text: 'Canvas renderer hot',
      tasks_completed: 0,
    },
  ],
  tasks: [],
  messages: [],
  artifacts: [],
  final_summary: null,
};

export const AgentTownView: React.FC = () => {
  const { showToast } = useApp();
  const [townState, setTownState] = useState<AgentTownState>(INITIAL_FALLBACK_STATE);
  const [goalInput, setGoalInput] = useState('');
  const [selectedAgentId, setSelectedAgentId] = useState<string>('architect');
  const [directMsgInput, setDirectMsgInput] = useState('');
  const [isSendingDirect, setIsSendingDirect] = useState(false);
  const [activeBottomTab, setActiveBottomTab] = useState<'comms' | 'tasks' | 'artifacts'>('comms');
  const canvasRef = useRef<HTMLCanvasElement>(null);

  // Interpolated render positions so agent movement is buttery 60fps
  const renderPosRef = useRef<Record<string, { x: number; y: number }>>({});
  const stateRef = useRef<AgentTownState>(townState);
  stateRef.current = townState;
  const selectedRef = useRef<string>(selectedAgentId);
  selectedRef.current = selectedAgentId;

  useEffect(() => {
    let cancelled = false;
    getAgentTownState()
      .then((s) => {
        if (!cancelled && s) setTownState(s);
      })
      .catch(() => {});

    let unlisten: (() => void) | undefined;
    onAgentTownUpdated((s) => {
      if (!cancelled) setTownState(s);
    }).then((u) => {
      if (cancelled) {
        u();
      } else {
        unlisten = u;
      }
    });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  // 2D Interactive Office Canvas Renderer
  useEffect(() => {
    let rafId = 0;
    const render = (ts: number) => {
      const canvas = canvasRef.current;
      if (canvas) {
        const ctx = canvas.getContext('2d');
        if (ctx) {
          const w = canvas.width;
          const h = canvas.height;
          const st = stateRef.current;

          // Clear dark command deck background
          ctx.fillStyle = '#060a13';
          ctx.fillRect(0, 0, w, h);

          // Blueprint perspective grid
          ctx.strokeStyle = 'rgba(34, 211, 238, 0.06)';
          ctx.lineWidth = 1;
          for (let gx = 0; gx <= w; gx += 38) {
            ctx.beginPath();
            ctx.moveTo(gx, 0);
            ctx.lineTo(gx, h);
            ctx.stroke();
          }
          for (let gy = 0; gy <= h; gy += 38) {
            ctx.beginPath();
            ctx.moveTo(0, gy);
            ctx.lineTo(w, gy);
            ctx.stroke();
          }

          // Room zone glow under center briefing table
          const pulse = 0.5 + 0.5 * Math.sin(ts / 650);
          const tableGrad = ctx.createRadialGradient(380, 235, 10, 380, 235, 130);
          tableGrad.addColorStop(0, `rgba(34, 211, 238, ${0.12 + pulse * 0.06})`);
          tableGrad.addColorStop(1, 'rgba(34, 211, 238, 0)');
          ctx.fillStyle = tableGrad;
          ctx.fillRect(240, 110, 280, 250);

          // Central Holographic Briefing Table
          ctx.save();
          ctx.fillStyle = '#0d172a';
          ctx.strokeStyle = 'rgba(34, 211, 238, 0.45)';
          ctx.lineWidth = 2;
          ctx.beginPath();
          ctx.roundRect(305, 195, 150, 76, 18);
          ctx.fill();
          ctx.stroke();

          ctx.fillStyle = 'rgba(34, 211, 238, 0.7)';
          ctx.font = 'bold 10px monospace';
          ctx.textAlign = 'center';
          ctx.fillText('JOREN BRIEFING DECK', 380, 228);
          ctx.fillStyle = 'rgba(148, 163, 184, 0.85)';
          ctx.font = '9px monospace';
          ctx.fillText(st.status.toUpperCase(), 380, 245);
          ctx.restore();

          // Draw Agent Workstations (Desks + Glowing Monitors)
          for (const agent of st.agents) {
            ctx.save();
            // Desk slab
            ctx.fillStyle = '#0b1322';
            ctx.strokeStyle = 'rgba(255,255,255,0.10)';
            ctx.lineWidth = 1.5;
            ctx.beginPath();
            ctx.roundRect(agent.desk_x - 42, agent.desk_y - 34, 84, 26, 6);
            ctx.fill();
            ctx.stroke();

            // Glowing Monitor
            const isWorking = agent.status === 'working' || agent.status === 'thinking';
            ctx.fillStyle = isWorking ? agent.accent : '#1e293b';
            ctx.fillRect(agent.desk_x - 20, agent.desk_y - 29, 40, 12);
            if (isWorking) {
              ctx.shadowColor = agent.accent;
              ctx.shadowBlur = 12;
              ctx.fillRect(agent.desk_x - 18, agent.desk_y - 27, 36, 8);
              ctx.shadowBlur = 0;
            }
            ctx.restore();
          }

          // Collaboration laser arcs between recent message sender & target
          const recentMsgs = st.messages.slice(-3);
          for (const m of recentMsgs) {
            if (Date.now() - m.timestamp_ms < 8000 && m.to_agent) {
              const fromA = st.agents.find((a) => a.id === m.from_agent);
              const toA = st.agents.find((a) => a.id === m.to_agent);
              if (fromA && toA) {
                const fp = renderPosRef.current[fromA.id] || { x: fromA.x, y: fromA.y };
                const tp = renderPosRef.current[toA.id] || { x: toA.x, y: toA.y };
                ctx.save();
                ctx.strokeStyle = 'rgba(56, 189, 248, 0.35)';
                ctx.setLineDash([5, 5]);
                ctx.lineDashOffset = -(ts / 30);
                ctx.lineWidth = 1.5;
                ctx.beginPath();
                ctx.moveTo(fp.x, fp.y);
                ctx.lineTo(tp.x, tp.y);
                ctx.stroke();
                ctx.restore();
              }
            }
          }

          // Draw Animated Agent Sprites
          for (const agent of st.agents) {
            const cur = renderPosRef.current[agent.id] || { x: agent.x, y: agent.y };
            cur.x += (agent.target_x - cur.x) * 0.14;
            cur.y += (agent.target_y - cur.y) * 0.14;
            renderPosRef.current[agent.id] = cur;

            const isSelected = selectedRef.current === agent.id;
            const isWorking = agent.status === 'working' || agent.status === 'thinking';
            const bob = isWorking || agent.status === 'walking' ? Math.sin(ts / 140) * 2.5 : 0;
            const ax = cur.x;
            const ay = cur.y + bob;

            ctx.save();
            // Selection / Active Halo
            if (isSelected || isWorking) {
              ctx.strokeStyle = isSelected ? '#ffffff' : agent.accent;
              ctx.lineWidth = isSelected ? 2.5 : 1.5;
              ctx.beginPath();
              ctx.arc(ax, ay + 6, 22 + (isWorking ? pulse * 3 : 0), 0, Math.PI * 2);
              ctx.stroke();
            }

            // Agent Avatar Body + Head
            ctx.fillStyle = agent.accent;
            ctx.shadowColor = agent.accent;
            ctx.shadowBlur = isWorking ? 14 : 6;
            ctx.beginPath();
            ctx.arc(ax, ay + 6, 15, 0, Math.PI * 2);
            ctx.fill();
            ctx.shadowBlur = 0;

            ctx.fillStyle = '#050811';
            ctx.font = 'bold 12px sans-serif';
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            ctx.fillText(agent.name.slice(0, 1), ax, ay + 6);

            // Name & Status Pill below sprite
            ctx.fillStyle = '#e2e8f0';
            ctx.font = 'bold 11px sans-serif';
            ctx.fillText(agent.name, ax, ay + 30);
            ctx.fillStyle = 'rgba(148, 163, 184, 0.9)';
            ctx.font = '9px monospace';
            ctx.fillText(`${agent.role}`, ax, ay + 42);

            // Hovering Speech Bubble
            if (agent.bubble_text) {
              const txt =
                agent.bubble_text.length > 28
                  ? `${agent.bubble_text.slice(0, 26)}…`
                  : agent.bubble_text;
              ctx.font = '10px sans-serif';
              const tw = ctx.measureText(txt).width + 16;
              const bx = Math.max(8, Math.min(w - tw - 8, ax - tw / 2));
              const by = ay - 36;
              ctx.fillStyle = 'rgba(15, 23, 42, 0.92)';
              ctx.strokeStyle = agent.accent;
              ctx.lineWidth = 1;
              ctx.beginPath();
              ctx.roundRect(bx, by, tw, 20, 8);
              ctx.fill();
              ctx.stroke();
              ctx.fillStyle = '#f8fafc';
              ctx.textAlign = 'center';
              ctx.textBaseline = 'middle';
              ctx.fillText(txt, bx + tw / 2, by + 10);
            }

            ctx.restore();
          }
        }
      }
      rafId = requestAnimationFrame(render);
    };

    rafId = requestAnimationFrame(render);
    return () => cancelAnimationFrame(rafId);
  }, []);

  const handleCanvasClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;

    // Account for object-contain letterboxing when mapping click coords to canvas coords
    const canvasAspect = canvas.width / canvas.height;
    const rectAspect = rect.width / rect.height;
    let renderW = rect.width;
    let renderH = rect.height;
    let offsetX = 0;
    let offsetY = 0;
    if (rectAspect > canvasAspect) {
      renderW = rect.height * canvasAspect;
      offsetX = (rect.width - renderW) / 2;
    } else if (rectAspect < canvasAspect) {
      renderH = rect.width / canvasAspect;
      offsetY = (rect.height - renderH) / 2;
    }
    const localX = e.clientX - rect.left - offsetX;
    const localY = e.clientY - rect.top - offsetY;
    if (localX < 0 || localY < 0 || localX > renderW || localY > renderH) return;

    const mx = localX * (canvas.width / renderW);
    const my = localY * (canvas.height / renderH);

    for (const agent of townState.agents) {
      const pos = renderPosRef.current[agent.id] || { x: agent.x, y: agent.y };
      const dist = Math.hypot(mx - pos.x, my - (pos.y + 6));
      if (dist <= 34) {
        setSelectedAgentId(agent.id);
        return;
      }
    }
  };

  const handleStartMission = async (goalOverride?: string) => {
    const targetGoal = (goalOverride ?? goalInput).trim();
    if (!targetGoal) {
      showToast('Enter a mission objective first', 'warning');
      return;
    }
    setGoalInput(targetGoal);
    try {
      const updated = await startAgentTownMission(targetGoal);
      setTownState(updated);
      setActiveBottomTab('comms');
    } catch (err: any) {
      showToast(`Agent Town error: ${err?.message || err}`, 'error');
    }
  };

  const handleStopMission = async () => {
    try {
      const updated = await stopAgentTownMission();
      setTownState(updated);
      showToast('Agent Town mission stopped', 'info');
    } catch (err: any) {
      showToast(`Failed to stop mission: ${err?.message || err}`, 'error');
    }
  };

  const handleDirectMessage = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!directMsgInput.trim() || isSendingDirect) return;
    setIsSendingDirect(true);
    try {
      const updated = await sendAgentTownMessage(selectedAgentId, directMsgInput.trim());
      setTownState(updated);
      setDirectMsgInput('');
    } catch (err: any) {
      showToast(`Failed messaging agent: ${err?.message || err}`, 'error');
    } finally {
      setIsSendingDirect(false);
    }
  };

  const selectedAgent: TownAgent | undefined =
    townState.agents.find((a) => a.id === selectedAgentId) || townState.agents[0];
  const isMissionRunning =
    townState.status === 'planning' ||
    townState.status === 'executing' ||
    townState.status === 'synthesizing';

  const escapeHtml = (s: string) =>
    s
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');

  const openArtifactInVisualHub = (title: string, content: string) => {
    const safeHtml = `<!DOCTYPE html><html><body style="font-family:system-ui,-apple-system,sans-serif;background:#090e1a;color:#e2e8f0;padding:20px;line-height:1.6;"><h2 style="color:#22d3ee;margin-top:0;">${escapeHtml(title)}</h2><pre style="white-space:pre-wrap;font-family:inherit;background:#0f172a;padding:16px;border-radius:12px;border:1px solid rgba(34,211,238,0.25);">${escapeHtml(content)}</pre></body></html>`;
    window.dispatchEvent(
      new CustomEvent('joren-visual-local', {
        detail: {
          title,
          kind: 'html',
          html: safeHtml,
          summary: 'Published from Joren Agent Town',
        },
      })
    );
  };

  return (
    <div className="h-full flex flex-col bg-[#040710] text-slate-100 overflow-hidden">
      {/* Header & Mission Launcher */}
      <div className="px-5 py-3 border-b border-white/10 bg-[#070b15]/90 flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <div className="w-9 h-9 rounded-xl bg-cyan-500/15 border border-cyan-500/35 flex items-center justify-center text-cyan-400">
            <Users className="w-5 h-5" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h2 className="text-sm font-bold tracking-wide text-white">Joren&apos;s Agent Town</h2>
              <span className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-cyan-500/15 text-cyan-300 border border-cyan-500/30">
                5 LIVE AGENTS
              </span>
            </div>
            <p className="text-[11px] font-mono text-slate-400">{townState.phase}</p>
          </div>
        </div>

        <div className="flex-1 max-w-2xl flex items-center gap-2">
          <input
            type="text"
            value={goalInput}
            onChange={(e) => setGoalInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') handleStartMission();
            }}
            placeholder="Assign a multi-agent mission (e.g., Audit repo & prepare visual briefing)..."
            className="flex-1 px-3.5 py-2 rounded-xl bg-slate-900/90 border border-white/10 text-xs text-slate-100 placeholder-slate-500 focus:outline-none focus:border-cyan-500/60"
          />
          {isMissionRunning ? (
            <button
              type="button"
              onClick={handleStopMission}
              className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-rose-600 hover:bg-rose-500 text-white text-xs font-bold transition cursor-pointer"
            >
              <Square className="w-3.5 h-3.5 fill-current" />
              <span>Stop</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => handleStartMission()}
              className="flex items-center gap-1.5 px-4 py-2 rounded-xl bg-cyan-500 hover:bg-cyan-400 text-slate-950 text-xs font-bold transition cursor-pointer"
            >
              <Play className="w-3.5 h-3.5 fill-current" />
              <span>Launch Squad</span>
            </button>
          )}
        </div>
      </div>

      {/* Quick Preset Missions + Progress Bar */}
      <div className="px-5 py-2 border-b border-white/5 bg-[#050811] flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="text-[10px] font-mono uppercase text-slate-500 mr-1">Quick Missions:</span>
          {PRESET_MISSIONS.map((preset) => (
            <button
              key={preset}
              type="button"
              onClick={() => handleStartMission(preset)}
              className="px-2.5 py-1 rounded-lg bg-white/[0.03] hover:bg-cyan-500/15 border border-white/10 hover:border-cyan-500/40 text-[11px] text-slate-300 hover:text-cyan-200 transition cursor-pointer"
            >
              {preset.slice(0, 44)}…
            </button>
          ))}
        </div>
        <div className="flex items-center gap-2 min-w-[160px]">
          <div className="flex-1 h-1.5 rounded-full bg-slate-800 overflow-hidden">
            <div
              className="h-full bg-gradient-to-r from-cyan-400 to-sky-500 transition-all duration-300"
              style={{ width: `${townState.progress_pct}%` }}
            />
          </div>
          <span className="text-[10px] font-mono text-cyan-300">{townState.progress_pct}%</span>
        </div>
      </div>

      {/* Main Split Workspace: Interactive 2D Office Canvas + Inspector Sidebar */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        {/* Left/Center: 2D Spatial Office + Bottom Feed Tabs */}
        <div className="flex-1 flex flex-col min-w-0 overflow-hidden">
          <div className="relative bg-[#060a13] border-b border-white/10 flex items-center justify-center p-3">
            <canvas
              ref={canvasRef}
              width={760}
              height={430}
              onClick={handleCanvasClick}
              className="w-full max-w-[820px] max-h-[340px] object-contain rounded-2xl border border-cyan-500/20 shadow-2xl cursor-pointer"
              title="Click any agent sprite to inspect or message directly"
            />
          </div>

          {/* Bottom Tab Strip: Comms | Task Board | Shared Deliverables */}
          <div className="px-4 py-2 border-b border-white/10 bg-[#070b15] flex items-center gap-2">
            {[
              { id: 'comms', label: `Live Comms (${townState.messages.length})`, icon: MessageSquare },
              { id: 'tasks', label: `Task Board (${townState.tasks.length})`, icon: Cpu },
              { id: 'artifacts', label: `Deliverables (${townState.artifacts.length})`, icon: FileCode2 },
            ].map((tab) => {
              const Icon = tab.icon;
              const active = activeBottomTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => setActiveBottomTab(tab.id as any)}
                  className={`flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium transition cursor-pointer ${
                    active
                      ? 'bg-cyan-500/20 text-cyan-200 border border-cyan-500/40'
                      : 'text-slate-400 hover:text-slate-200 hover:bg-white/5 border border-transparent'
                  }`}
                >
                  <Icon className="w-3.5 h-3.5" />
                  <span>{tab.label}</span>
                </button>
              );
            })}
          </div>

          <div className="flex-1 overflow-y-auto p-4 space-y-2.5">
            {activeBottomTab === 'comms' && (
              <>
                {townState.messages.length === 0 ? (
                  <div className="text-xs text-slate-500 font-mono text-center py-6">
                    Launch a mission above or click an agent on the floor to begin live squad collaboration.
                  </div>
                ) : (
                  [...townState.messages].reverse().map((m) => (
                    <div
                      key={m.id}
                      className="p-3 rounded-xl bg-slate-900/60 border border-white/10 text-xs flex flex-col gap-1"
                    >
                      <div className="flex items-center justify-between text-[10px] font-mono text-slate-400">
                        <span>
                          <strong className="text-cyan-300 uppercase">{m.from_agent}</strong>
                          {m.to_agent ? ` → ${m.to_agent.toUpperCase()}` : ''}
                        </span>
                        <span className="uppercase px-1.5 py-0.5 rounded bg-white/5">{m.kind}</span>
                      </div>
                      <div className="text-slate-200 leading-relaxed whitespace-pre-wrap">{m.content}</div>
                    </div>
                  ))
                )}
              </>
            )}

            {activeBottomTab === 'tasks' && (
              <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
                {townState.tasks.length === 0 ? (
                  <div className="col-span-3 text-xs text-slate-500 font-mono text-center py-6">
                    No active tasks dispatched yet.
                  </div>
                ) : (
                  townState.tasks.map((t) => {
                    const statusStyle =
                      t.status === 'completed'
                        ? 'text-emerald-400'
                        : t.status === 'failed'
                        ? 'text-rose-400'
                        : t.status === 'cancelled'
                        ? 'text-slate-400'
                        : t.status === 'running'
                        ? 'text-cyan-400'
                        : 'text-amber-400';
                    return (
                    <div key={t.id} className="p-3 rounded-xl bg-slate-900/70 border border-white/10 space-y-2">
                      <div className="flex items-center justify-between">
                        <span className="text-[10px] font-mono uppercase text-cyan-300">{t.assigned_to}</span>
                        <span className={`flex items-center gap-1 text-[10px] font-mono ${statusStyle}`}>
                          {t.status === 'completed' ? (
                            <CheckCircle2 className="w-3 h-3" />
                          ) : t.status === 'failed' || t.status === 'cancelled' ? (
                            <XCircle className="w-3 h-3" />
                          ) : t.status === 'running' ? (
                            <Clock className="w-3 h-3 animate-spin" />
                          ) : (
                            <Circle className="w-3 h-3" />
                          )}
                          {t.status}
                        </span>
                      </div>
                      <div className="text-xs font-semibold text-white">{t.title}</div>
                      {t.output && (
                        <div className="text-[11px] text-slate-300 max-h-36 overflow-y-auto prose prose-invert prose-xs">
                          <ReactMarkdown remarkPlugins={[remarkGfm]}>{t.output}</ReactMarkdown>
                        </div>
                      )}
                    </div>
                    );
                  })
                )}
              </div>
            )}

            {activeBottomTab === 'artifacts' && (
              <div className="space-y-3">
                {townState.artifacts.length === 0 ? (
                  <div className="text-xs text-slate-500 font-mono text-center py-6">
                    Completed Agent Town briefings and deliverables will appear here.
                  </div>
                ) : (
                  townState.artifacts.map((art) => (
                    <div key={art.id} className="p-4 rounded-xl bg-slate-900/80 border border-cyan-500/25 space-y-3">
                      <div className="flex items-center justify-between gap-2">
                        <div>
                          <div className="text-sm font-bold text-white">{art.title}</div>
                          <div className="text-[10px] font-mono text-cyan-300">By {art.author_agent}</div>
                        </div>
                        <button
                          type="button"
                          onClick={() => openArtifactInVisualHub(art.title, art.content)}
                          className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-cyan-500/20 hover:bg-cyan-500/30 border border-cyan-500/40 text-cyan-200 text-xs font-semibold transition cursor-pointer"
                        >
                          <Eye className="w-3.5 h-3.5" />
                          <span>Open in Visual Hub</span>
                        </button>
                      </div>
                      <div className="text-xs text-slate-200 prose prose-invert prose-sm max-w-none">
                        <ReactMarkdown remarkPlugins={[remarkGfm]}>{art.content}</ReactMarkdown>
                      </div>
                    </div>
                  ))
                )}
              </div>
            )}
          </div>
        </div>

        {/* Right Sidebar: Roster + Direct Agent Inspector */}
        <aside className="w-80 border-l border-white/10 bg-[#070b15] flex flex-col overflow-hidden shrink-0">
          <div className="p-3 border-b border-white/10">
            <div className="text-[10px] font-mono uppercase tracking-wider text-slate-400 mb-2">
              Squad Roster
            </div>
            <div className="space-y-1.5">
              {townState.agents.map((a) => (
                <button
                  key={a.id}
                  type="button"
                  onClick={() => setSelectedAgentId(a.id)}
                  className={`w-full px-3 py-2 rounded-xl text-left transition flex items-center justify-between border cursor-pointer ${
                    selectedAgentId === a.id
                      ? 'bg-cyan-500/15 border-cyan-500/45 text-white'
                      : 'bg-white/[0.02] border-white/5 text-slate-300 hover:bg-white/[0.05]'
                  }`}
                >
                  <div className="flex items-center gap-2.5 min-w-0">
                    <span
                      className="w-2.5 h-2.5 rounded-full shrink-0"
                      style={{ backgroundColor: a.accent }}
                    />
                    <div className="truncate">
                      <div className="text-xs font-bold truncate">{a.name} · {a.role}</div>
                      <div className="text-[10px] text-slate-400 truncate">{a.bubble_text || a.status}</div>
                    </div>
                  </div>
                  <span className="text-[9px] font-mono uppercase px-1.5 py-0.5 rounded bg-black/40 text-slate-300">
                    {a.status}
                  </span>
                </button>
              ))}
            </div>
          </div>

          <div className="flex-1 p-4 overflow-y-auto space-y-3">
            {selectedAgent ? (
              <>
                <div className="flex items-center justify-between">
                  <div>
                    <div className="text-sm font-bold text-white flex items-center gap-1.5">
                      <Sparkles className="w-3.5 h-3.5 text-cyan-400" />
                      <span>{selectedAgent.name}</span>
                    </div>
                    <div className="text-[11px] font-mono text-cyan-300">{selectedAgent.role}</div>
                  </div>
                  <span className="text-[10px] font-mono px-2 py-0.5 rounded-full bg-white/5 border border-white/10 text-slate-300">
                    Done: {selectedAgent.tasks_completed}
                  </span>
                </div>

                <div className="p-3 rounded-xl bg-black/40 border border-white/10 space-y-1.5">
                  <div className="text-[10px] font-mono uppercase text-slate-400 flex items-center gap-1">
                    <Terminal className="w-3 h-3 text-cyan-400" />
                    <span>Specialty</span>
                  </div>
                  <div className="text-xs text-slate-200">{selectedAgent.specialty}</div>
                </div>

                {selectedAgent.last_thought && (
                  <div className="p-3 rounded-xl bg-slate-900/70 border border-white/10 space-y-1.5">
                    <div className="text-[10px] font-mono uppercase text-cyan-400">Latest Output / Thought</div>
                    <div className="text-xs text-slate-300 whitespace-pre-wrap max-h-48 overflow-y-auto leading-relaxed">
                      {selectedAgent.last_thought}
                    </div>
                  </div>
                )}
              </>
            ) : (
              <div className="text-xs text-slate-500 font-mono text-center py-6">
                No agents available.
              </div>
            )}
          </div>

          <form onSubmit={handleDirectMessage} className="p-3 border-t border-white/10 bg-[#050811]">
            <div className="text-[10px] font-mono text-slate-400 mb-1.5">
              {selectedAgent ? `Direct Directive to @${selectedAgent.name}` : 'Select an agent'}
            </div>
            <div className="flex items-center gap-1.5">
              <input
                type="text"
                value={directMsgInput}
                onChange={(e) => setDirectMsgInput(e.target.value)}
                disabled={!selectedAgent}
                placeholder={selectedAgent ? `Ask ${selectedAgent.name}...` : 'No agent selected'}
                className="flex-1 px-2.5 py-1.5 rounded-lg bg-slate-900 border border-white/10 text-xs text-white focus:outline-none focus:border-cyan-500 disabled:opacity-50"
              />
              <button
                type="submit"
                disabled={isSendingDirect || !selectedAgent}
                className="p-1.5 rounded-lg bg-cyan-500 hover:bg-cyan-400 text-slate-950 transition disabled:opacity-50 cursor-pointer"
                title={selectedAgent ? `Send direct message to ${selectedAgent.name}` : 'No agent selected'}
              >
                <Send className="w-3.5 h-3.5" />
              </button>
            </div>
          </form>
        </aside>
      </div>
    </div>
  );
};
