import React, { useState, useEffect, useCallback, useRef } from 'react';
import { useApp } from '../context/AppContext';
import * as tauriService from '../services/tauri';
import { eventRouter } from '../events';
import type { McpServerStatus } from '../types';
import {
  X,
  Camera,
  RefreshCw,
  Layers,
  Shield,
  Plug,
  AlertTriangle,
  Eraser,
} from 'lucide-react';

interface TelemetryDockProps {
  isOpen: boolean;
  onClose: () => void;
}

export const TelemetryDock: React.FC<TelemetryDockProps> = ({ isOpen, onClose }) => {
  const {
    settings,
    showToast,
    isSpeaking,
    controlMode,
    overlayState,
    refreshOverlayStatus,
    clearOverlay,
    liveStatus,
  } = useApp();

  const [runtimeStatus, setRuntimeStatus] = useState<tauriService.RuntimeStatusSummary | null>(null);
  const [activeTasks, setActiveTasks] = useState<tauriService.TaskSnapshot[]>([]);
  const [mcpInfo, setMcpInfo] = useState<McpServerStatus | null>(null);
  const [memoryUsageMb, setMemoryUsageMb] = useState<number | null>(null);

  const fetchTelemetry = useCallback(async () => {
    try {
      const [status, tasks, mcp] = await Promise.all([
        tauriService.runtimeGetStatus(),
        tauriService.taskListActive(),
        tauriService.mcpStatus().catch(() => null),
      ]);
      setRuntimeStatus(status);
      setActiveTasks(tasks);
      setMcpInfo(mcp);
      refreshOverlayStatus();

      if (typeof performance !== 'undefined' && (performance as any).memory) {
        const mem = (performance as any).memory;
        setMemoryUsageMb(Math.round(mem.usedJSHeapSize / (1024 * 1024)));
      }
    } catch (err) {
      console.warn('[Inspector] Poll failed:', err);
    }
  }, [refreshOverlayStatus]);

  const lastFetchRef = useRef<number>(0);
  const pendingFetchTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const scheduleFetchTelemetry = useCallback(() => {
    const now = Date.now();
    const elapsed = now - lastFetchRef.current;
    if (elapsed >= 1000) {
      lastFetchRef.current = now;
      fetchTelemetry();
    } else if (!pendingFetchTimerRef.current) {
      pendingFetchTimerRef.current = setTimeout(() => {
        pendingFetchTimerRef.current = null;
        lastFetchRef.current = Date.now();
        fetchTelemetry();
      }, 1000 - elapsed);
    }
  }, [fetchTelemetry]);

  useEffect(() => {
    if (!isOpen) return;
    lastFetchRef.current = Date.now();
    fetchTelemetry();

    const unsub = eventRouter.onAny((envelope) => {
      const cat = envelope.payload?.category;
      if (cat === 'runtime' || cat === 'task' || cat === 'security_policy' || cat === 'voice') {
        scheduleFetchTelemetry();
      }
    });

    const interval = setInterval(fetchTelemetry, 3000);
    return () => {
      unsub();
      clearInterval(interval);
      if (pendingFetchTimerRef.current) {
        clearTimeout(pendingFetchTimerRef.current);
        pendingFetchTimerRef.current = null;
      }
    };
  }, [isOpen, fetchTelemetry, scheduleFetchTelemetry]);

  const formatUptime = (secs: number) => {
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    const s = secs % 60;
    if (h > 0) return `${h}h ${m}m`;
    if (m > 0) return `${m}m ${s}s`;
    return `${s}s`;
  };

  const pendingApprovals = runtimeStatus?.pending_approval_count ?? 0;
  const uptimeSeconds = runtimeStatus?.uptime_seconds ?? 0;

  if (!isOpen) return null;

  return (
    <aside className="w-72 bg-[#14161B] border-l border-white/[0.07] flex flex-col z-20 shrink-0 select-none overflow-hidden">
      {/* Header */}
      <div className="px-4 py-3 border-b border-white/[0.07] flex items-center justify-between shrink-0">
        <div>
          <h3 className="text-[13px] font-semibold text-[#F3F4F6]">Inspector</h3>
          <p className="text-[11px] text-[#6B7280]">Runtime & controls</p>
        </div>
        <button
          type="button"
          onClick={onClose}
          aria-label="Close Inspector"
          className="p-1.5 rounded-lg text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] transition cursor-pointer"
        >
          <X className="w-4 h-4" />
        </button>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto custom-scrollbar divide-y divide-white/[0.07]">
        {/* Runtime state */}
        <section className="p-4 space-y-2.5">
          <div className="flex items-center gap-2 text-[12px] font-medium text-[#9CA3AF]">
            <Shield className="w-3.5 h-3.5 text-[#6E7BFF]" />
            <span>Runtime state</span>
          </div>

          <div className="grid grid-cols-2 gap-2">
            <div className="p-2.5 rounded-lg bg-[#1C1F26] border border-white/[0.06]">
              <div className="text-[11px] text-[#6B7280]">Mode</div>
              <div className="text-[12px] font-medium text-[#F3F4F6] capitalize mt-0.5">
                {controlMode}
              </div>
            </div>
            <div className="p-2.5 rounded-lg bg-[#1C1F26] border border-white/[0.06]">
              <div className="text-[11px] text-[#6B7280]">Uptime</div>
              <div className="text-[12px] font-mono text-[#F3F4F6] mt-0.5">
                {formatUptime(uptimeSeconds)}
              </div>
            </div>
          </div>

          <div className="p-2.5 rounded-lg bg-[#1C1F26] border border-white/[0.06] space-y-1">
            <div className="flex items-center justify-between text-[11px]">
              <span className="text-[#6B7280]">Provider</span>
              <span className="text-[#9CA3AF] capitalize">{settings.selectedProvider || 'gemini'}</span>
            </div>
            <div className="text-[12px] font-mono text-[#F3F4F6] truncate">
              {settings.selectedModel || 'gemini-2.5-flash'}
            </div>
            <div className="flex items-center justify-between text-[11px] pt-1 border-t border-white/[0.05]">
              <span className="text-[#6B7280]">Voice</span>
              <span className={liveStatus.active || isSpeaking ? 'text-[#F5A524]' : 'text-[#9CA3AF]'}>
                {isSpeaking ? 'Speaking' : liveStatus.active ? 'Live' : 'Idle'}
              </span>
            </div>
            {memoryUsageMb !== null && (
              <div className="flex items-center justify-between text-[11px]">
                <span className="text-[#6B7280]">Heap</span>
                <span className="font-mono text-[#9CA3AF]">{memoryUsageMb} MB</span>
              </div>
            )}
          </div>

          {pendingApprovals > 0 && (
            <div className="p-2.5 rounded-lg bg-[#F5A524]/10 border border-[#F5A524]/30 flex items-center justify-between text-[12px] text-[#F5A524]">
              <span className="flex items-center gap-1.5">
                <AlertTriangle className="w-3.5 h-3.5" />
                Approvals pending
              </span>
              <span className="font-mono font-medium">{pendingApprovals}</span>
            </div>
          )}
        </section>

        {/* Overlay & MCP status */}
        <section className="p-4 space-y-2.5">
          <div className="flex items-center gap-2 text-[12px] font-medium text-[#9CA3AF]">
            <Plug className="w-3.5 h-3.5 text-[#6E7BFF]" />
            <span>Overlay & MCP</span>
          </div>

          <div className="p-2.5 rounded-lg bg-[#1C1F26] border border-white/[0.06] space-y-1.5 text-[12px]">
            <div className="flex items-center justify-between">
              <span className="text-[#9CA3AF]">Overlay</span>
              <span className={overlayState.visible ? 'text-[#F5A524]' : 'text-[#6B7280]'}>
                {overlayState.visible ? `${overlayState.activeShapes} active` : 'Hidden'}
              </span>
            </div>
            <div className="flex items-center justify-between">
              <span className="text-[#9CA3AF]">Number badges</span>
              <span className={overlayState.numbersShown ? 'text-[#34D399]' : 'text-[#6B7280]'}>
                {overlayState.numbersShown ? 'On' : 'Off'}
              </span>
            </div>
            <div className="flex items-center justify-between">
              <span className="text-[#9CA3AF]">Local MCP</span>
              <span className={mcpInfo?.running ? 'text-[#34D399]' : 'text-[#6B7280]'}>
                {mcpInfo?.running ? `:${mcpInfo.port}` : 'Stopped'}
              </span>
            </div>
          </div>

          {overlayState.visible && (
            <button
              type="button"
              onClick={clearOverlay}
              className="w-full py-1.5 rounded-lg bg-[#1C1F26] hover:bg-[#252933] border border-white/[0.08] text-[12px] text-[#F3F4F6] flex items-center justify-center gap-1.5 transition cursor-pointer"
            >
              <Eraser className="w-3.5 h-3.5 text-[#9CA3AF]" />
              <span>Clear overlay</span>
            </button>
          )}
        </section>

        {/* Active tasks */}
        <section className="p-4 space-y-2.5">
          <div className="flex items-center justify-between text-[12px] font-medium text-[#9CA3AF]">
            <span className="flex items-center gap-2">
              <Layers className="w-3.5 h-3.5 text-[#6E7BFF]" />
              <span>Active tasks</span>
            </span>
            <span className="font-mono text-[11px] text-[#6B7280]">{activeTasks.length}</span>
          </div>

          {activeTasks.length > 0 ? (
            <div className="space-y-2">
              {activeTasks.map((t) => (
                <div
                  key={t.task_id}
                  className="p-2.5 rounded-lg bg-[#1C1F26] border border-white/[0.06] space-y-1"
                >
                  <div className="text-[12px] text-[#F3F4F6] truncate">{t.goal || t.task_id}</div>
                  <div className="flex items-center justify-between text-[11px] text-[#6B7280]">
                    <span>
                      Step {t.progress.step}/{t.progress.max_steps}
                    </span>
                    <span className="text-[#8C96FF]">{t.status}</span>
                  </div>
                </div>
              ))}
            </div>
          ) : (
            <p className="text-[12px] text-[#6B7280]">No background tasks running.</p>
          )}
        </section>

        {/* Actions */}
        <section className="p-4 grid grid-cols-2 gap-2">
          <button
            type="button"
            onClick={async () => {
              try {
                await tauriService.takeScreenshot();
                showToast('Snapshot saved', 'success');
              } catch (e: any) {
                showToast('Snapshot error: ' + (e?.message || e), 'error');
              }
            }}
            className="py-2 px-3 rounded-lg bg-[#1C1F26] hover:bg-[#252933] border border-white/[0.08] text-[12px] text-[#F3F4F6] flex items-center justify-center gap-1.5 transition cursor-pointer"
          >
            <Camera className="w-3.5 h-3.5 text-[#9CA3AF]" />
            <span>Snapshot</span>
          </button>

          <button
            type="button"
            onClick={() => {
              fetchTelemetry();
              showToast('Inspector refreshed', 'info');
            }}
            className="py-2 px-3 rounded-lg bg-[#1C1F26] hover:bg-[#252933] border border-white/[0.08] text-[12px] text-[#F3F4F6] flex items-center justify-center gap-1.5 transition cursor-pointer"
          >
            <RefreshCw className="w-3.5 h-3.5 text-[#9CA3AF]" />
            <span>Refresh</span>
          </button>
        </section>
      </div>
    </aside>
  );
};
