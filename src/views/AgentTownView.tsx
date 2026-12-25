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
  phase: 'Ready · Waiting for mission',
  progress_pct: 0,
  agents: [
    {
      id: 'architect',
      name: 'Nova',
      role: 'Lead Architect',
      specialty: 'Decomposition, planning & synthesis',
      accent: '#6E7BFF',
      status: 'idle',
      x: 150,
      y: 135,
      target_x: 150,
      target_y: 135,
      desk_x: 150,
      desk_y: 135,
      bubble_text: 'Ready to plan',
      tasks_completed: 0,
    },
    {
      id: 'browser_scout',
      name: 'Vega',
      role: 'Browser Scout',
      specialty: 'Live web search & page inspection',
      accent: '#818CFF',
      status: 'idle',
      x: 380,
      y: 120,
      target_x: 380,
      target_y: 120,
      desk_x: 380,
      desk_y: 120,
      bubble_text: 'Browser ready',
      tasks_completed: 0,
    },
    {
      id: 'systems_engineer',
      name: 'Kael',
      role: 'Systems Engineer',
      specialty: 'Desktop automation, OS & code ops',
      accent: '#A78BFA',
      status: 'idle',
      x: 610,
      y: 135,
      target_x: 610,
      target_y: 135,
      desk_x: 610,
      desk_y: 135,
      bubble_text: 'Systems nominal',
      tasks_completed: 0,
    },
    {
      id: 'qa_reviewer',
      name: 'Lyra',
      role: 'QA Reviewer',
      specialty: 'Verification, edge-case & risk audit',
      accent: '#34D399',
      status: 'idle',
      x: 230,
      y: 350,
      target_x: 230,
      target_y: 350,
      desk_x: 230,
      desk_y: 350,
      bubble_text: 'Checks ready',
      tasks_completed: 0,
    },
    {
      id: 'visual_designer',
      name: 'Orion',
      role: 'Visual Designer',
      specialty: 'Visual Hub dashboards & briefs',
      accent: '#F5A524',
      status: 'idle',
      x: 530,
      y: 350,
      target_x: 530,
      target_y: 350,
      desk_x: 530,
      desk_y: 350,
      bubble_text: 'Canvas ready',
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

          // Clear matte studio background
          ctx.fillStyle = '#0D0E11';
          ctx.fillRect(0, 0, w, h);

          // Subtle studio dot/hairline grid
          ctx.strokeStyle = 'rgba(255, 255, 255, 0.035)';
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

          // Calm indigo ambient glow under center table
          const pulse = 0.5 + 0.5 * Math.sin(ts / 650);
          const tableGrad = ctx.createRadialGradient(380, 235, 10, 380, 235, 130);
          tableGrad.addColorStop(0, `rgba(110, 123, 255, ${0.10 + pulse * 0.04})`);
          tableGrad.addColorStop(1, 'rgba(110, 123, 255, 0)');
          ctx.fillStyle = tableGrad;
          ctx.fillRect(240, 110, 280, 250);

          // Central Studio Table
          ctx.save();
          ctx.fillStyle = '#14161B';
          ctx.strokeStyle = 'rgba(110, 123, 255, 0.35)';
          ctx.lineWidth = 1.5;
          ctx.beginPath();
          ctx.roundRect(305, 195, 150, 76, 16);
          ctx.fill();
          ctx.stroke();

          ctx.fillStyle = '#F3F4F6';
          ctx.font = '600 10px sans-serif';
          ctx.textAlign = 'center';
          ctx.fillText('Joren Studio Table', 380, 228);
          ctx.fillStyle = '#9CA3AF';
          ctx.font = '9px monospace';
          ctx.fillText(st.status, 380, 245);
          ctx.restore();

          // Draw Agent Workstations (Desks + Monitors)
          for (const agent of st.agents) {
            ctx.save();
            // Desk slab
            ctx.fillStyle = '#14161B';
            ctx.strokeStyle = 'rgba(255,255,255,0.08)';
            ctx.lineWidth = 1.25;
            ctx.beginPath();
            ctx.roundRect(agent.desk_x - 42, agent.desk_y - 34, 84, 26, 6);
            ctx.fill();
            ctx.stroke();

            // Monitor
            const isWorking = agent.status === 'working' || agent.status === 'thinking';
            ctx.fillStyle = isWorking ? agent.accent : '#1C1F26';
            ctx.fillRect(agent.desk_x - 20, agent.desk_y - 29, 40, 12);
            if (isWorking) {
              ctx.shadowColor = agent.accent;
              ctx.shadowBlur = 10;
              ctx.fillRect(agent.desk_x - 18, agent.desk_y - 27, 36, 8);
              ctx.shadowBlur = 0;
            }
            ctx.restore();
          }

          // Collaboration arcs between recent message sender & target
          const recentMsgs = st.messages.slice(-3);
          for (const m of recentMsgs) {
            if (Date.now() - m.timestamp_ms < 8000 && m.to_agent) {
              const fromA = st.agents.find((a) => a.id === m.from_agent);
              const toA = st.agents.find((a) => a.id === m.to_agent);
              if (fromA && toA) {
                const fp = renderPosRef.current[fromA.id] || { x: fromA.x, y: fromA.y };
                const tp = renderPosRef.current[toA.id] || { x: toA.x, y: toA.y };
                ctx.save();
                ctx.strokeStyle = 'rgba(110, 123, 255, 0.45)';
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
              ctx.strokeStyle = isSelected ? '#F3F4F6' : agent.accent;
              ctx.lineWidth = isSelected ? 2 : 1.5;
              ctx.beginPath();
              ctx.arc(ax, ay + 6, 22 + (isWorking ? pulse * 3 : 0), 0, Math.PI * 2);
              ctx.stroke();
            }

            // Agent Avatar Body + Head
            ctx.fillStyle = agent.accent;
            ctx.shadowColor = agent.accent;
            ctx.shadowBlur = isWorking ? 12 : 4;
            ctx.beginPath();
            ctx.arc(ax, ay + 6, 15, 0, Math.PI * 2);
            ctx.fill();
            ctx.shadowBlur = 0;

            ctx.fillStyle = '#0D0E11';
            ctx.font = 'bold 12px sans-serif';
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            ctx.fillText(agent.name.slice(0, 1), ax, ay + 6);

            // Name & Status Pill below sprite
            ctx.fillStyle = '#F3F4F6';
            ctx.font = '600 11px sans-serif';
            ctx.fillText(agent.name, ax, ay + 30);
            ctx.fillStyle = '#9CA3AF';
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
              ctx.fillStyle = 'rgba(20, 22, 27, 0.94)';
              ctx.strokeStyle = 'rgba(255, 255, 255, 0.14)';
              ctx.lineWidth = 1;
              ctx.beginPath();
              ctx.roundRect(bx, by, tw, 20, 8);
              ctx.fill();
              ctx.stroke();
              ctx.fillStyle = '#F3F4F6';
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
    const safeHtml = `<!DOCTYPE html><html><body style="font-family:system-ui,-apple-system,sans-serif;background:#0D0E11;color:#F3F4F6;padding:20px;line-height:1.6;"><h2 style="color:#6E7BFF;margin-top:0;">${escapeHtml(title)}</h2><pre style="white-space:pre-wrap;font-family:inherit;background:#14161B;padding:16px;border-radius:12px;border:1px solid rgba(255,255,255,0.08);">${escapeHtml(content)}</pre></body></html>`;
    window.dispatchEvent(
      new CustomEvent('joren-visual-local', {
        detail: {
          title,
          kind: 'html',
          html: safeHtml,
          summary: 'Published from Agent Town',
        },
      })
    );
  };

  return (
    <div className="h-full flex flex-col bg-[#0D0E11] text-[#F3F4F6] overflow-hidden">
      {/* Header & Mission Launcher */}
      <div className="px-5 py-3 border-b border-white/[0.07] bg-[#14161B] flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <div className="w-9 h-9 rounded-xl bg-[#6E7BFF]/12 border border-[#6E7BFF]/25 flex items-center justify-center text-[#6E7BFF]">
            <Users className="w-5 h-5" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h2 className="text-sm font-semibold text-[#F3F4F6]">Agent Town</h2>
              <span className="px-2 py-0.5 rounded-full text-[11px] bg-[#1C1F26] text-[#9CA3AF] border border-white/[0.07]">
                5 agents
              </span>
            </div>
            <p className="text-[11px] text-[#9CA3AF]">{townState.phase}</p>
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
            placeholder="Assign a multi-agent goal (e.g. Audit repo & draft a brief)..."
            className="flex-1 px-3.5 py-2 rounded-xl bg-[#1C1F26] border border-white/[0.08] text-xs text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF]/60 transition"
          />
          {isMissionRunning ? (
            <button
              type="button"
              onClick={handleStopMission}
              className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-[#F25F5C] hover:opacity-90 text-white text-xs font-medium transition cursor-pointer"
            >
              <Square className="w-3.5 h-3.5 fill-current" />
              <span>Stop</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => handleStartMission()}
              className="flex items-center gap-1.5 px-4 py-2 rounded-xl bg-[#6E7BFF] hover:bg-[#818CFF] text-white text-xs font-medium transition cursor-pointer"
            >
              <Play className="w-3.5 h-3.5 fill-current" />
              <span>Start mission</span>
            </button>
          )}
        </div>
      </div>

      {/* Quick Preset Missions + Progress Bar */}
      <div className="px-5 py-2 border-b border-white/[0.07] bg-[#0D0E11] flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="text-[11px] text-[#6B7280] mr-1">Presets:</span>
          {PRESET_MISSIONS.map((preset) => (
            <button
              key={preset}
              type="button"
              onClick={() => handleStartMission(preset)}
              className="px-2.5 py-1 rounded-lg bg-[#14161B] hover:bg-[#1C1F26] border border-white/[0.07] hover:border-[#6E7BFF]/35 text-[11px] text-[#9CA3AF] hover:text-[#F3F4F6] transition cursor-pointer"
            >
              {preset.slice(0, 44)}…
            </button>
          ))}
        </div>
        <div className="flex items-center gap-2 min-w-[160px]">
          <div className="flex-1 h-1.5 rounded-full bg-[#1C1F26] overflow-hidden">
            <div
              className="h-full bg-[#6E7BFF] transition-all duration-300"
              style={{ width: `${townState.progress_pct}%` }}
            />
          </div>
          <span className="text-[11px] font-mono text-[#9CA3AF]">{townState.progress_pct}%</span>
        </div>
      </div>

      {/* Main Split Workspace: Interactive 2D Office Canvas + Inspector Sidebar */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        {/* Left/Center: 2D Spatial Office + Bottom Feed Tabs */}
        <div className="flex-1 flex flex-col min-w-0 overflow-hidden">
          <div className="relative bg-[#0D0E11] border-b border-white/[0.07] flex items-center justify-center p-3">
            <canvas
              ref={canvasRef}
              width={760}
              height={430}
              onClick={handleCanvasClick}
              className="w-full max-w-[820px] max-h-[340px] object-contain rounded-2xl border border-white/[0.07] cursor-pointer"
              title="Click any agent sprite to inspect or message directly"
            />
          </div>

          {/* Bottom Tab Strip: Comms | Task Board | Shared Deliverables */}
          <div className="px-4 py-2 border-b border-white/[0.07] bg-[#14161B] flex items-center gap-2">
            {[
              { id: 'comms', label: `Activity (${townState.messages.length})`, icon: MessageSquare },
              { id: 'tasks', label: `Tasks (${townState.tasks.length})`, icon: Cpu },
              { id: 'artifacts', label: `Deliverables (${townState.artifacts.length})`, icon: FileCode2 },
            ].map((tab) => {
              const Icon = tab.icon;
              const active = activeBottomTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => setActiveBottomTab(tab.id as any)}
                  className={`flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium transition cursor-pointer border ${
                    active
                      ? 'bg-[#6E7BFF]/15 text-[#F3F4F6] border-[#6E7BFF]/35'
                      : 'text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] border-transparent'
                  }`}
                >
                  <Icon className="w-3.5 h-3.5" />
                  <span>{tab.label}</span>
                </button>
              );
            })}
          </div>

          <div className="flex-1 overflow-y-auto p-4 space-y-2.5 custom-scrollbar">
            {activeBottomTab === 'comms' && (
              <>
                {townState.messages.length === 0 ? (
                  <div className="text-xs text-[#6B7280] text-center py-6">
                    Start a mission above or click an agent on the canvas to collaborate.
                  </div>
                ) : (
                  [...townState.messages].reverse().map((m) => (
                    <div
                      key={m.id}
                      className="p-3 rounded-xl bg-[#14161B] border border-white/[0.07] text-xs flex flex-col gap-1"
                    >
                      <div className="flex items-center justify-between text-[11px] font-mono text-[#9CA3AF]">
                        <span>
                          <strong className="text-[#6E7BFF]">{m.from_agent}</strong>
                          {m.to_agent ? ` → ${m.to_agent}` : ''}
                        </span>
                        <span className="px-1.5 py-0.5 rounded-md bg-[#1C1F26] text-[10px]">{m.kind}</span>
                      </div>
                      <div className="text-[#F3F4F6] leading-relaxed whitespace-pre-wrap">{m.content}</div>
                    </div>
                  ))
                )}
              </>
            )}

            {activeBottomTab === 'tasks' && (
              <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
                {townState.tasks.length === 0 ? (
                  <div className="col-span-3 text-xs text-[#6B7280] text-center py-6">
                    No active tasks yet.
                  </div>
                ) : (
                  townState.tasks.map((t) => {
                    const statusStyle =
                      t.status === 'completed'
                        ? 'text-[#34D399]'
                        : t.status === 'failed'
                        ? 'text-[#F25F5C]'
                        : t.status === 'cancelled'
                        ? 'text-[#9CA3AF]'
                        : t.status === 'running'
                        ? 'text-[#6E7BFF]'
                        : 'text-[#F5A524]';
                    return (
                    <div key={t.id} className="p-3.5 rounded-xl bg-[#14161B] border border-white/[0.07] space-y-2">
                      <div className="flex items-center justify-between">
                        <span className="text-[11px] font-mono text-[#6E7BFF]">{t.assigned_to}</span>
                        <span className={`flex items-center gap-1 text-[11px] font-mono ${statusStyle}`}>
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
                      <div className="text-xs font-medium text-[#F3F4F6]">{t.title}</div>
                      {t.output && (
                        <div className="text-[11px] text-[#9CA3AF] max-h-36 overflow-y-auto prose prose-invert prose-xs">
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
                  <div className="text-xs text-[#6B7280] text-center py-6">
                    Completed briefings and deliverables will appear here.
                  </div>
                ) : (
                  townState.artifacts.map((art) => (
                    <div key={art.id} className="p-4 rounded-xl bg-[#14161B] border border-white/[0.08] space-y-3">
                      <div className="flex items-center justify-between gap-2">
                        <div>
                          <div className="text-sm font-semibold text-[#F3F4F6]">{art.title}</div>
                          <div className="text-[11px] font-mono text-[#9CA3AF]">By {art.author_agent}</div>
                        </div>
                        <button
                          type="button"
                          onClick={() => openArtifactInVisualHub(art.title, art.content)}
                          className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[#6E7BFF]/15 hover:bg-[#6E7BFF]/25 border border-[#6E7BFF]/35 text-[#F3F4F6] text-xs font-medium transition cursor-pointer"
                        >
                          <Eye className="w-3.5 h-3.5 text-[#6E7BFF]" />
                          <span>Open in Visual Hub</span>
                        </button>
                      </div>
                      <div className="text-xs text-[#D1D5DB] prose prose-invert prose-sm max-w-none">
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
        <aside className="w-80 border-l border-white/[0.07] bg-[#14161B] flex flex-col overflow-hidden shrink-0">
          <div className="p-3 border-b border-white/[0.07]">
            <div className="text-xs font-medium text-[#9CA3AF] mb-2">
              Team
            </div>
            <div className="space-y-1.5">
              {townState.agents.map((a) => (
                <button
                  key={a.id}
                  type="button"
                  onClick={() => setSelectedAgentId(a.id)}
                  className={`w-full px-3 py-2 rounded-xl text-left transition flex items-center justify-between border cursor-pointer ${
                    selectedAgentId === a.id
                      ? 'bg-[#6E7BFF]/12 border-[#6E7BFF]/35 text-[#F3F4F6]'
                      : 'bg-[#1C1F26]/50 border-white/[0.06] text-[#9CA3AF] hover:bg-[#1C1F26] hover:text-[#F3F4F6]'
                  }`}
                >
                  <div className="flex items-center gap-2.5 min-w-0">
                    <span
                      className="w-2.5 h-2.5 rounded-full shrink-0"
                      style={{ backgroundColor: a.accent }}
                    />
                    <div className="truncate">
                      <div className="text-xs font-medium truncate text-[#F3F4F6]">{a.name} · {a.role}</div>
                      <div className="text-[11px] text-[#6B7280] truncate">{a.bubble_text || a.status}</div>
                    </div>
                  </div>
                  <span className="text-[10px] font-mono px-1.5 py-0.5 rounded-md bg-[#0D0E11] text-[#9CA3AF]">
                    {a.status}
                  </span>
                </button>
              ))}
            </div>
          </div>

          <div className="flex-1 p-4 overflow-y-auto space-y-3 custom-scrollbar">
            {selectedAgent ? (
              <>
                <div className="flex items-center justify-between">
                  <div>
                    <div className="text-sm font-semibold text-[#F3F4F6] flex items-center gap-1.5">
                      <Sparkles className="w-3.5 h-3.5 text-[#6E7BFF]" />
                      <span>{selectedAgent.name}</span>
                    </div>
                    <div className="text-[11px] text-[#9CA3AF]">{selectedAgent.role}</div>
                  </div>
                  <span className="text-[11px] font-mono px-2 py-0.5 rounded-full bg-[#1C1F26] border border-white/[0.07] text-[#9CA3AF]">
                    Done: {selectedAgent.tasks_completed}
                  </span>
                </div>

                <div className="p-3 rounded-xl bg-[#0D0E11] border border-white/[0.07] space-y-1.5">
                  <div className="text-[11px] font-medium text-[#9CA3AF] flex items-center gap-1.5">
                    <Terminal className="w-3 h-3 text-[#6E7BFF]" />
                    <span>Specialty</span>
                  </div>
                  <div className="text-xs text-[#F3F4F6]">{selectedAgent.specialty}</div>
                </div>

                {selectedAgent.last_thought && (
                  <div className="p-3 rounded-xl bg-[#1C1F26] border border-white/[0.07] space-y-1.5">
                    <div className="text-[11px] font-medium text-[#9CA3AF]">Latest output</div>
                    <div className="text-xs text-[#D1D5DB] whitespace-pre-wrap max-h-48 overflow-y-auto leading-relaxed">
                      {selectedAgent.last_thought}
                    </div>
                  </div>
                )}
              </>
            ) : (
              <div className="text-xs text-[#6B7280] text-center py-6">
                No agents available.
              </div>
            )}
          </div>

          <form onSubmit={handleDirectMessage} className="p-3 border-t border-white/[0.07] bg-[#0D0E11]">
            <div className="text-[11px] text-[#9CA3AF] mb-1.5">
              {selectedAgent ? `Message @${selectedAgent.name}` : 'Select an agent'}
            </div>
            <div className="flex items-center gap-1.5">
              <input
                type="text"
                value={directMsgInput}
                onChange={(e) => setDirectMsgInput(e.target.value)}
                disabled={!selectedAgent}
                placeholder={selectedAgent ? `Ask ${selectedAgent.name}...` : 'No agent selected'}
                className="flex-1 px-3 py-1.5 rounded-lg bg-[#1C1F26] border border-white/[0.08] text-xs text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF]/60 disabled:opacity-50"
              />
              <button
                type="submit"
                disabled={isSendingDirect || !selectedAgent}
                className="p-2 rounded-lg bg-[#6E7BFF] hover:bg-[#818CFF] text-white transition disabled:opacity-50 cursor-pointer"
                title={selectedAgent ? `Send message to ${selectedAgent.name}` : 'No agent selected'}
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
