import React, { useEffect, useRef, useState } from 'react';
import { X, Maximize2, Minimize2, Sparkles, Table2, BarChart3, Code2, LayoutGrid } from 'lucide-react';
import { listen } from '../services/tauri';
import { browserController } from '../services/browserController';
import { useApp } from '../context/AppContext';

export interface VisualHubPayload {
  id: string;
  title: string;
  kind: 'html' | 'chart' | 'table' | 'mermaid' | 'cards';
  html?: string;
  summary?: string;
  data?: any;
  created_at?: number;
}

export const VisualHubPanel: React.FC = () => {
  const { activeTab } = useApp();
  const [visuals, setVisuals] = useState<VisualHubPayload[]>([]);
  const [activeVisualId, setActiveVisualId] = useState<string | null>(null);
  const [isOpen, setIsOpen] = useState(false);
  const [isExpanded, setIsExpanded] = useState(false);
  const panelRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    listen<VisualHubPayload>('joren-visual-show', (ev) => {
      if (cancelled) return;
      const payload = ev.payload;
      if (!payload || !payload.title) return;
      const item: VisualHubPayload = {
        ...payload,
        id: payload.id || `vis_${Date.now()}`,
        created_at: payload.created_at || Date.now(),
      };
      setVisuals((prev) => [item, ...prev.slice(0, 14)]);
      setActiveVisualId(item.id);
      setIsOpen(true);
    })
      .then((fn) => {
        if (cancelled) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});
    const onLocalVisual = (e: Event) => {
      const payload = (e as CustomEvent).detail as VisualHubPayload;
      if (!payload || !payload.title) return;
      const item: VisualHubPayload = {
        ...payload,
        id: payload.id || `vis_${Date.now()}`,
        created_at: payload.created_at || Date.now(),
      };
      setVisuals((prev) => [item, ...prev.slice(0, 14)]);
      setActiveVisualId(item.id);
      setIsOpen(true);
    };
    window.addEventListener('joren-visual-local', onLocalVisual);
    return () => {
      cancelled = true;
      window.removeEventListener('joren-visual-local', onLocalVisual);
      if (unlisten) unlisten();
    };
  }, []);

  // Keep native CEF HWND clipped beneath Visual Hub drawer if browser tab is visible
  const syncVisualClip = () => {
    if (!isOpen || activeTab !== 'browser' || !panelRef.current) {
      browserController.setClippingRegion([], 'visualhub');
      return;
    }
    const r = panelRef.current.getBoundingClientRect();
    browserController.setClippingRegion(
      [{ x: Math.round(r.left), y: Math.round(r.top), width: Math.round(r.width), height: Math.round(r.height) }],
      'visualhub'
    );
  };

  useEffect(() => {
    if (isOpen && activeTab === 'browser' && panelRef.current) {
      syncVisualClip();
      const t = setTimeout(syncVisualClip, 220);
      return () => {
        clearTimeout(t);
        browserController.setClippingRegion([], 'visualhub');
      };
    } else {
      browserController.setClippingRegion([], 'visualhub');
    }
  }, [isOpen, isExpanded, activeTab]);

  const active = visuals.find((v) => v.id === activeVisualId) || visuals[0] || null;
  if (!isOpen || !active) return null;

  const renderChart = (data: any) => {
    const items: Array<{ label: string; value: number }> = Array.isArray(data?.items)
      ? data.items
      : Array.isArray(data)
        ? data
        : [];
    const maxVal = Math.max(1, ...items.map((i) => Number(i.value) || 0));
    return (
      <div className="space-y-3 p-4 rounded-2xl bg-black/40 border border-white/10">
        {items.length === 0 ? (
          <div className="text-xs text-slate-400">No chart items provided.</div>
        ) : (
          items.map((item, idx) => {
            const val = Number(item.value) || 0;
            const pct = Math.min(100, Math.round((val / maxVal) * 100));
            return (
              <div key={idx} className="space-y-1">
                <div className="flex justify-between text-xs">
                  <span className="text-slate-200 font-medium">{String(item.label ?? idx)}</span>
                  <span className="font-mono text-cyan-300">{val}</span>
                </div>
                <div className="w-full h-2.5 rounded-full bg-white/5 overflow-hidden">
                  <div
                    className="h-full rounded-full bg-gradient-to-r from-cyan-500 to-blue-500 transition-all duration-500"
                    style={{ width: `${pct}%` }}
                  />
                </div>
              </div>
            );
          })
        )}
      </div>
    );
  };

  const renderTable = (data: any) => {
    const columns: string[] = Array.isArray(data?.columns) ? data.columns : [];
    const rows: any[][] = Array.isArray(data?.rows) ? data.rows : [];
    return (
      <div className="overflow-x-auto rounded-2xl border border-white/10 bg-black/40">
        <table className="w-full text-left text-xs border-collapse">
          {columns.length > 0 && (
            <thead className="bg-white/[0.05] text-cyan-300 font-mono">
              <tr>
                {columns.map((c, i) => (
                  <th key={i} className="px-3 py-2 border-b border-white/10">{String(c)}</th>
                ))}
              </tr>
            </thead>
          )}
          <tbody>
            {rows.map((row, ri) => (
              <tr key={ri} className="hover:bg-white/[0.03] border-b border-white/5 last:border-b-0">
                {Array.isArray(row) &&
                  row.map((cell, ci) => (
                    <td key={ci} className="px-3 py-2 text-slate-200">{String(cell ?? '')}</td>
                  ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    );
  };

  const renderCards = (data: any) => {
    const cards: Array<{ title: string; value?: string; subtitle?: string }> = Array.isArray(data?.cards)
      ? data.cards
      : Array.isArray(data)
        ? data
        : [];
    return (
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
        {cards.map((c, idx) => (
          <div key={idx} className="p-3.5 rounded-2xl bg-white/[0.04] border border-cyan-500/20">
            <div className="text-[11px] font-mono text-slate-400 uppercase">{c.title}</div>
            {c.value && <div className="text-lg font-bold text-white mt-1">{c.value}</div>}
            {c.subtitle && <div className="text-xs text-slate-300 mt-1">{c.subtitle}</div>}
          </div>
        ))}
      </div>
    );
  };

  const kindIcon = () => {
    if (active.kind === 'table') return <Table2 className="w-4 h-4 text-cyan-400" />;
    if (active.kind === 'chart') return <BarChart3 className="w-4 h-4 text-cyan-400" />;
    if (active.kind === 'cards') return <LayoutGrid className="w-4 h-4 text-cyan-400" />;
    if (active.kind === 'mermaid') return <Code2 className="w-4 h-4 text-cyan-400" />;
    return <Sparkles className="w-4 h-4 text-cyan-400" />;
  };

  return (
    <div
      ref={panelRef}
      onTransitionEnd={syncVisualClip}
      className={`fixed top-14 right-4 bottom-4 z-50 bg-[#080d1a]/98 backdrop-blur-2xl border border-cyan-500/35 rounded-2xl shadow-2xl flex flex-col overflow-hidden transition-all duration-200 ${
        isExpanded ? 'w-[76vw] max-w-5xl' : 'w-[460px] max-w-[92vw]'
      }`}
    >
      {/* Header */}
      <div className="px-4 py-3 border-b border-white/10 bg-[#0c1324] flex items-center justify-between gap-2">
        <div className="flex items-center gap-2 min-w-0">
          {kindIcon()}
          <div className="min-w-0">
            <div className="text-xs font-bold text-white truncate">{active.title}</div>
            <div className="text-[10px] font-mono text-cyan-400 uppercase">Joren Visual Hub • {active.kind}</div>
          </div>
        </div>
        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={() => setIsExpanded((p) => !p)}
            className="p-1.5 rounded-lg text-slate-400 hover:text-white hover:bg-white/10 transition"
            title={isExpanded ? 'Compact width' : 'Expand'}
          >
            {isExpanded ? <Minimize2 className="w-4 h-4" /> : <Maximize2 className="w-4 h-4" />}
          </button>
          <button
            type="button"
            onClick={() => setIsOpen(false)}
            className="p-1.5 rounded-lg text-slate-400 hover:text-rose-300 hover:bg-rose-500/15 transition"
            title="Close Visual Hub"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* History Switcher Strip */}
      {visuals.length > 1 && (
        <div className="px-3 py-2 border-b border-white/10 flex items-center gap-1.5 overflow-x-auto no-scrollbar bg-black/25">
          {visuals.map((v) => (
            <button
              key={v.id}
              type="button"
              onClick={() => setActiveVisualId(v.id)}
              className={`px-2.5 py-1 rounded-full text-[11px] shrink-0 transition ${
                v.id === active.id
                  ? 'bg-cyan-500/20 text-cyan-200 border border-cyan-500/40'
                  : 'bg-white/5 text-slate-400 hover:text-slate-200'
              }`}
            >
              {v.title}
            </button>
          ))}
        </div>
      )}

      {/* Body */}
      <div className="flex-1 overflow-y-auto p-4 space-y-4 custom-scrollbar">
        {active.summary && (
          <div className="text-xs text-slate-300 leading-relaxed bg-white/[0.03] border border-white/10 rounded-xl p-3">
            {active.summary}
          </div>
        )}

        {active.kind === 'html' && active.html ? (
          <iframe
            title={active.title}
            sandbox="allow-scripts"
            srcDoc={active.html}
            className="w-full min-h-[420px] rounded-2xl border border-white/10 bg-[#050811]"
          />
        ) : active.kind === 'chart' ? (
          renderChart(active.data)
        ) : active.kind === 'table' ? (
          renderTable(active.data)
        ) : active.kind === 'cards' ? (
          renderCards(active.data)
        ) : (
          <pre className="p-4 rounded-2xl bg-black/50 border border-white/10 text-xs font-mono text-emerald-300 overflow-x-auto whitespace-pre-wrap">
            {typeof active.data === 'string'
              ? active.data
              : JSON.stringify(active.data || active.html || {}, null, 2)}
          </pre>
        )}
      </div>
    </div>
  );
};
