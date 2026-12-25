import React, { useEffect, useState } from 'react';
import { BookOpen, Plus, Trash2, Save, Check, Power, Sparkles } from 'lucide-react';
import { invoke, isTauri } from '../services/tauri';
import { useApp } from '../context/AppContext';

export interface SkillPlaybook {
  id: string;
  name: string;
  description: string;
  triggers: string[];
  allowed_tools: string[];
  body: string;
  raw_markdown: string;
  enabled: boolean;
  updated_at: number;
  path: string;
}

const DEFAULT_TEMPLATE = `---
name: New Workflow Playbook
description: Describe when Joren should activate this playbook and what steps to run.
triggers: [workflow, automate]
allowed_tools: [browser.navigate, joren.show_visual]
---

# Instructions

1. Gather required context or inspect target pages.
2. Execute requested actions safely and present the final result cleanly.
`;

export const SkillsView: React.FC = () => {
  const { showToast } = useApp();
  const [skills, setSkills] = useState<SkillPlaybook[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [editName, setEditName] = useState('');
  const [editMarkdown, setEditMarkdown] = useState(DEFAULT_TEMPLATE);
  const [isCreating, setIsCreating] = useState(false);

  const loadSkills = async (autoSelectFirst = true) => {
    if (!isTauri()) return;
    try {
      const list = await invoke<SkillPlaybook[]>('skills_list');
      setSkills(list || []);
      if (autoSelectFirst && !selectedId && list?.length > 0) {
        setSelectedId(list[0].id);
        setEditName(list[0].name);
        setEditMarkdown(list[0].raw_markdown);
      }
    } catch (err: any) {
      showToast(`Failed to load skills: ${err?.message || err}`, 'error');
    }
  };

  useEffect(() => {
    loadSkills();
  }, []);

  const selected = skills.find((s) => s.id === selectedId) || null;

  const handleSelect = (s: SkillPlaybook) => {
    setIsCreating(false);
    setSelectedId(s.id);
    setEditName(s.name);
    setEditMarkdown(s.raw_markdown);
  };

  const handleNew = () => {
    setIsCreating(true);
    setSelectedId(null);
    setEditName('My Custom Playbook');
    setEditMarkdown(DEFAULT_TEMPLATE);
  };

  const handleSave = async () => {
    if (!editName.trim() || !editMarkdown.trim()) return;
    try {
      const saved = await invoke<SkillPlaybook>('skills_save', {
        id: isCreating ? null : selectedId,
        name: editName.trim(),
        markdown: editMarkdown,
      });
      showToast(`Saved playbook "${saved.name}"`, 'success');
      setIsCreating(false);
      setSelectedId(saved.id);
      await loadSkills();
    } catch (err: any) {
      showToast(`Save failed: ${err?.message || err}`, 'error');
    }
  };

  const handleToggle = async (s: SkillPlaybook) => {
    try {
      await invoke<SkillPlaybook>('skills_toggle', {
        id: s.id,
        enabled: !s.enabled,
      });
      await loadSkills();
    } catch (err: any) {
      showToast(`Toggle failed: ${err?.message || err}`, 'error');
    }
  };

  const handleDelete = async (id: string) => {
    try {
      await invoke<boolean>('skills_delete', { id });
      showToast('Playbook removed', 'info');
      setSelectedId(null);
      setIsCreating(false);
      setEditName('');
      setEditMarkdown(DEFAULT_TEMPLATE);
      await loadSkills(false);
    } catch (err: any) {
      showToast(`Delete failed: ${err?.message || err}`, 'error');
    }
  };

  return (
    <div className="flex-1 flex h-full bg-[#0D0E11] text-[#F3F4F6] overflow-hidden">
      {/* Left Playbook List */}
      <div className="w-72 border-r border-white/[0.07] bg-[#14161B] flex flex-col">
        <div className="p-4 border-b border-white/[0.07] flex items-center justify-between">
          <div className="flex items-center gap-2">
            <BookOpen className="w-4 h-4 text-[#6E7BFF]" />
            <span className="text-sm font-semibold text-[#F3F4F6]">
              Skills
            </span>
          </div>
          <button
            type="button"
            onClick={handleNew}
            className="p-1.5 rounded-lg bg-[#6E7BFF]/15 hover:bg-[#6E7BFF]/25 border border-[#6E7BFF]/30 text-[#6E7BFF] transition"
            title="New playbook"
          >
            <Plus className="w-4 h-4" />
          </button>
        </div>

        <div className="flex-1 overflow-y-auto p-2.5 space-y-2 custom-scrollbar">
          {skills.length === 0 ? (
            <div className="p-4 text-xs text-[#6B7280] text-center">No playbooks yet.</div>
          ) : (
            skills.map((sk) => (
              <div
                key={sk.id}
                onClick={() => handleSelect(sk)}
                className={`p-3 rounded-xl border cursor-pointer transition ${
                  selectedId === sk.id && !isCreating
                    ? 'bg-[#6E7BFF]/10 border-[#6E7BFF]/40'
                    : 'bg-[#1C1F26]/50 border-white/[0.07] hover:border-white/[0.14] hover:bg-[#1C1F26]'
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs font-medium text-[#F3F4F6] truncate">{sk.name}</span>
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      handleToggle(sk);
                    }}
                    className={`p-1 rounded-md border transition ${
                      sk.enabled
                        ? 'bg-[#34D399]/12 border-[#34D399]/30 text-[#34D399]'
                        : 'bg-[#1C1F26] border-white/[0.08] text-[#6B7280]'
                    }`}
                    title={sk.enabled ? 'Enabled (Click to disable)' : 'Disabled (Click to enable)'}
                  >
                    <Power className="w-3 h-3" />
                  </button>
                </div>
                <div className="text-[11px] text-[#9CA3AF] mt-1 line-clamp-2">{sk.description}</div>
                {sk.triggers.length > 0 && (
                  <div className="flex flex-wrap gap-1 mt-2">
                    {sk.triggers.slice(0, 3).map((t) => (
                      <span
                        key={t}
                        className="text-[10px] font-mono px-1.5 py-0.5 rounded-md bg-[#0D0E11] text-[#9CA3AF] border border-white/[0.07]"
                      >
                        {t}
                      </span>
                    ))}
                  </div>
                )}
              </div>
            ))
          )}
        </div>
      </div>

      {/* Right Editor */}
      <div className="flex-1 flex flex-col min-w-0">
        <div className="px-5 py-3 border-b border-white/[0.07] bg-[#14161B] flex items-center justify-between gap-3">
          <div className="flex items-center gap-2.5 min-w-0 flex-1">
            <Sparkles className="w-4 h-4 text-[#6E7BFF] shrink-0" />
            <input
              type="text"
              value={editName}
              onChange={(e) => setEditName(e.target.value)}
              placeholder="Playbook title..."
              className="bg-transparent text-sm font-semibold text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none border-b border-transparent focus:border-[#6E7BFF]/60 px-1 py-0.5 flex-1 min-w-0"
            />
          </div>
          <div className="flex items-center gap-2 shrink-0">
            {selected && !isCreating && (
              <button
                type="button"
                onClick={() => handleDelete(selected.id)}
                className="px-3 py-1.5 rounded-xl bg-[#F25F5C]/12 hover:bg-[#F25F5C]/20 border border-[#F25F5C]/30 text-[#F25F5C] text-xs font-medium flex items-center gap-1.5 transition"
              >
                <Trash2 className="w-3.5 h-3.5" />
                Delete
              </button>
            )}
            <button
              type="button"
              onClick={handleSave}
              disabled={!editName.trim() || !editMarkdown.trim()}
              className="px-4 py-1.5 rounded-xl bg-[#6E7BFF] hover:bg-[#818CFF] text-white font-medium text-xs flex items-center gap-1.5 transition disabled:opacity-40 disabled:cursor-not-allowed"
            >
              <Save className="w-3.5 h-3.5" />
              Save playbook
            </button>
          </div>
        </div>

        <div className="flex-1 p-5 flex flex-col gap-3 min-h-0">
          {selected?.path && !isCreating && (
            <div className="text-[11px] font-mono text-[#6B7280] flex items-center gap-2">
              <Check className="w-3.5 h-3.5 text-[#34D399]" />
              Stored at: {selected.path}
            </div>
          )}
          <textarea
            value={editMarkdown}
            onChange={(e) => setEditMarkdown(e.target.value)}
            spellCheck={false}
            className="flex-1 w-full bg-[#14161B] border border-white/[0.08] focus:border-[#6E7BFF]/60 rounded-2xl p-4 font-mono text-xs leading-relaxed text-[#F3F4F6] focus:outline-none resize-none custom-scrollbar"
          />
        </div>
      </div>
    </div>
  );
};
