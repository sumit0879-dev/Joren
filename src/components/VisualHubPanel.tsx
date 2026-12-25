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
      <div className="space-y-3 p-4 rounded-xl bg-[#0D0E11] border border-white/[0.07]">
        {items.length === 0 ? (
          <div className="text-xs text-[#9CA3AF]">No chart items provided.</div>
        ) : (
          items.map((item, idx) => {
            const val = Number(item.value) || 0;
            const pct = Math.min(100, Math.round((val / maxVal) * 100));
            return (
              <div key={idx} className="space-y-1.5">
                <div className="flex justify-between text-xs">
                  <span className="text-[#F3F4F6] font-medium">{String(item.label ?? idx)}</span>
                  <span className="font-mono text-[#6E7BFF]">{val}</span>
                </div>
                <div className="w-full h-2 rounded-full bg-[#1C1F26] overflow-hidden">
                  <div
                    className="h-full rounded-full bg-[#6E7BFF] transition-all duration-500"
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
      <div className="overflow-x-auto rounded-xl border border-white/[0.07] bg-[#0D0E11]">
        <table className="w-full text-left text-xs border-collapse">
          {columns.length > 0 && (
            <thead className="bg-[#1C1F26] text-[#9CA3AF] font-medium">
              <tr>
                {columns.map((c, i) => (
                  <th key={i} className="px-3 py-2 border-b border-white/[0.07]">{String(c)}</th>
                ))}
              </tr>
            </thead>
          )}
          <tbody>
            {rows.map((row, ri) => (
              <tr key={ri} className="hover:bg-[#1C1F26]/60 border-b border-white/[0.05] last:border-b-0">
                {Array.isArray(row) &&
                  row.map((cell, ci) => (
                    <td key={ci} className="px-3 py-2 text-[#F3F4F6]">{String(cell ?? '')}</td>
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
          <div key={idx} className="p-3.5 rounded-xl bg-[#1C1F26] border border-white/[0.07]">
            <div className="text-[11px] font-medium text-[#9CA3AF]">{c.title}</div>
            {c.value && <div className="text-lg font-semibold text-[#F3F4F6] mt-1">{c.value}</div>}
            {c.subtitle && <div className="text-xs text-[#9CA3AF] mt-1">{c.subtitle}</div>}
          </div>
        ))}
      </div>
    );
  };

  const kindIcon = () => {
    if (active.kind === 'table') return <Table2 className="w-4 h-4 text-[#6E7BFF]" />;
    if (active.kind === 'chart') return <BarChart3 className="w-4 h-4 text-[#6E7BFF]" />;
    if (active.kind === 'cards') return <LayoutGrid className="w-4 h-4 text-[#6E7BFF]" />;
    if (active.kind === 'mermaid') return <Code2 className="w-4 h-4 text-[#6E7BFF]" />;
    return <Sparkles className="w-4 h-4 text-[#6E7BFF]" />;
  };

  return (
    <div
      ref={panelRef}
      onTransitionEnd={syncVisualClip}
      className={`fixed top-14 right-4 bottom-4 z-50 bg-[#14161B]/98 backdrop-blur-xl border border-white/[0.08] rounded-2xl shadow-[0_20px_50px_rgba(0,0,0,0.55)] flex flex-col overflow-hidden transition-all duration-200 ${
        isExpanded ? 'w-[76vw] max-w-5xl' : 'w-[440px] max-w-[92vw]'
      }`}
    >
      {/* Header */}
      <div className="px-4 py-3 border-b border-white/[0.07] bg-[#14161B] flex items-center justify-between gap-2">
        <div className="flex items-center gap-2.5 min-w-0">
          {kindIcon()}
          <div className="min-w-0">
            <div className="text-xs font-semibold text-[#F3F4F6] truncate">{active.title}</div>
            <div className="text-[11px] text-[#9CA3AF]">Visual Hub · {active.kind}</div>
          </div>
        </div>
        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={() => setIsExpanded((p) => !p)}
            className="p-1.5 rounded-lg text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] transition"
            title={isExpanded ? 'Compact width' : 'Expand'}
          >
            {isExpanded ? <Minimize2 className="w-4 h-4" /> : <Maximize2 className="w-4 h-4" />}
          </button>
          <button
            type="button"
            onClick={() => setIsOpen(false)}
            className="p-1.5 rounded-lg text-[#9CA3AF] hover:text-[#F25F5C] hover:bg-[#F25F5C]/12 transition"
            title="Close Visual Hub"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* History Switcher Strip */}
      {visuals.length > 1 && (
        <div className="px-3 py-2 border-b border-white/[0.07] flex items-center gap-1.5 overflow-x-auto no-scrollbar bg-[#0D0E11]/60">
          {visuals.map((v) => (
            <button
              key={v.id}
              type="button"
              onClick={() => setActiveVisualId(v.id)}
              className={`px-2.5 py-1 rounded-full text-[11px] shrink-0 transition border ${
                v.id === active.id
                  ? 'bg-[#6E7BFF]/15 text-[#F3F4F6] border-[#6E7BFF]/40'
                  : 'bg-[#1C1F26] border-white/[0.06] text-[#9CA3AF] hover:text-[#F3F4F6]'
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
          <div className="text-xs text-[#9CA3AF] leading-relaxed bg-[#1C1F26] border border-white/[0.07] rounded-xl p-3">
            {active.summary}
          </div>
        )}

        {active.kind === 'html' && active.html ? (
          <iframe
            title={active.title}
            sandbox="allow-scripts"
            srcDoc={active.html}
            className="w-full min-h-[420px] rounded-xl border border-white/[0.07] bg-[#0D0E11]"
          />
        ) : active.kind === 'chart' ? (
          renderChart(active.data)
        ) : active.kind === 'table' ? (
          renderTable(active.data)
        ) : active.kind === 'cards' ? (
          renderCards(active.data)
        ) : (
          <pre className="p-4 rounded-xl bg-[#0D0E11] border border-white/[0.07] text-xs font-mono text-[#E5E7EB] overflow-x-auto whitespace-pre-wrap">
            {typeof active.data === 'string'
              ? active.data
              : JSON.stringify(active.data || active.html || {}, null, 2)}
          </pre>
        )}
      </div>
    </div>
  );
};
