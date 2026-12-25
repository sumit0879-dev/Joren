import React, { useState, useEffect } from 'react';
import { useApp } from '../context/AppContext';
import * as tauriService from '../services/tauri';
import type { MemoryChunk } from '../types';
import {
  Brain,
  Search,
  Plus,
  Trash2,
  Database,
  Tag,
  Sparkles,
  RefreshCw,
  Layers,
  FileCode,
  Sliders,
  CheckCircle2,
} from 'lucide-react';

const knowledgeTemplates = [
  { label: 'Personal Context', source: 'user_profile', text: 'User is a senior software engineer developing high-performance Tauri applications with Rust and React.' },
  { label: 'Coding Guidelines', source: 'coding_rules', text: 'All TypeScript code must follow strict typing. Wrap all generated code in Markdown triple backticks.' },
  { label: 'Project Architecture', source: 'project_architecture', text: 'Joren uses Tauri 2 for system-level APIs, SQLite for state persistence, LanceDB for vector memory, and EdgeTTS for voice.' },
];

export const MemoryBankView: React.FC = () => {
  const { showToast } = useApp();
  const [memories, setMemories] = useState<MemoryChunk[]>([]);
  const [searchQuery, setSearchQuery] = useState('');
  const [lastSearchedQuery, setLastSearchedQuery] = useState('');
  const [searchResults, setSearchResults] = useState<MemoryChunk[]>([]);
  const [isSearching, setIsSearching] = useState(false);
  const [newText, setNewText] = useState('');
  const [newSource, setNewSource] = useState('user_knowledge');
  const [isAdding, setIsAdding] = useState(false);
  const [activeSourceFilter, setActiveSourceFilter] = useState<string>('all');
  const [confirmDeleteSource, setConfirmDeleteSource] = useState<string | null>(null);

  useEffect(() => {
    loadMemories();
  }, []);

  const loadMemories = async () => {
    try {
      const list = await tauriService.getMemories();
      setMemories(list);
    } catch (e) {
      console.error('Failed to load memories:', e);
    }
  };

  const handleSearch = async () => {
    const q = searchQuery.trim();
    if (!q) {
      setSearchResults([]);
      setLastSearchedQuery('');
      return;
    }
    try {
      setIsSearching(true);
      const res = await tauriService.searchMemory(q);
      setSearchResults(res);
      setLastSearchedQuery(q);
    } catch (e: any) {
      showToast('Search error: ' + (e.message || e), 'error');
    } finally {
      setIsSearching(false);
    }
  };

  const handleAddMemory = async () => {
    if (!newText.trim()) return;
    try {
      setIsAdding(true);
      await tauriService.saveToMemory(newText.trim(), newSource.trim() || 'user_knowledge');
      setNewText('');
      showToast('Knowledge chunk embedded and stored in LanceDB!', 'success');
      loadMemories();
    } catch (e: any) {
      showToast('Save error: ' + (e.message || e), 'error');
    } finally {
      setIsAdding(false);
    }
  };

  const handleDelete = async (source: string) => {
    try {
      await tauriService.deleteMemory(source);
      setConfirmDeleteSource(null);
      showToast("Memories from '" + source + "' deleted", 'info');
      loadMemories();
      if (lastSearchedQuery) {
        handleSearch();
      }
    } catch (e: any) {
      showToast('Delete error: ' + (e.message || e), 'error');
    }
  };

  const isShowingSearchResults = Boolean(searchQuery.trim() && lastSearchedQuery === searchQuery.trim());
  const baseList = isShowingSearchResults ? searchResults : memories;
  const filteredList = baseList.filter((m) => {
    if (activeSourceFilter === 'all') return true;
    return m.source.toLowerCase().includes(activeSourceFilter.toLowerCase());
  });

  const uniqueSources = Array.from(new Set(memories.map((m) => m.source.split(':')[0])));

  return (
    <div className="flex-1 flex flex-col h-full bg-[#0D0E11] overflow-hidden">
      {/* Header */}
      <div className="p-4 border-b border-white/[0.07] bg-[#14161B] flex flex-wrap items-center justify-between gap-4">
        <div className="flex items-center gap-3">
          <div className="p-2.5 rounded-xl bg-[#6E7BFF]/12 text-[#6E7BFF] border border-[#6E7BFF]/25">
            <Brain className="w-5 h-5" />
          </div>
          <div>
            <h3 className="text-sm font-semibold text-[#F3F4F6] flex items-center gap-2">
              <span>Memory</span>
              <span className="text-[11px] bg-[#1C1F26] text-[#9CA3AF] border border-white/[0.07] px-2 py-0.5 rounded-full font-normal">
                LanceDB · 384-dim embeddings
              </span>
            </h3>
            <p className="text-xs text-[#9CA3AF]">
              Persistent semantic knowledge retrieved automatically during conversations
            </p>
          </div>
        </div>

        <button
          onClick={loadMemories}
          className="px-3.5 py-1.5 rounded-xl bg-[#1C1F26] hover:bg-white/[0.08] text-[#F3F4F6] text-xs font-medium border border-white/[0.08] flex items-center gap-1.5 transition"
        >
          <RefreshCw className="w-3.5 h-3.5 text-[#9CA3AF]" />
          <span>Refresh</span>
        </button>
      </div>

      {/* Main Layout */}
      <div className="flex-1 flex overflow-hidden">
        {/* Left Side: Add Knowledge Form & Templates */}
        <div className="w-[380px] bg-[#14161B] border-r border-white/[0.07] p-5 flex flex-col justify-between overflow-y-auto custom-scrollbar space-y-4">
          <div className="space-y-4">
            <div className="flex items-center gap-2 text-xs font-semibold text-[#F3F4F6]">
              <Plus className="w-4 h-4 text-[#6E7BFF]" />
              <span>Add knowledge</span>
            </div>

            <div>
              <label className="text-xs font-medium text-[#9CA3AF] block mb-1.5">
                Source tag
              </label>
              <input
                type="text"
                value={newSource}
                onChange={(e) => setNewSource(e.target.value)}
                placeholder="e.g. project_docs, client_faq, personal"
                className="w-full px-3 py-2 rounded-xl bg-[#1C1F26] border border-white/[0.08] focus:border-[#6E7BFF]/60 text-xs font-mono text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none transition"
              />
            </div>

            <div>
              <label className="text-xs font-medium text-[#9CA3AF] block mb-1.5">
                Knowledge text
              </label>
              <textarea
                rows={5}
                value={newText}
                onChange={(e) => setNewText(e.target.value)}
                placeholder="Paste documentation, project guidelines, preferences, or facts to remember..."
                className="w-full p-3 rounded-xl bg-[#1C1F26] border border-white/[0.08] focus:border-[#6E7BFF]/60 text-xs text-[#F3F4F6] placeholder-[#6B7280] resize-none focus:outline-none transition"
              />
            </div>

            {/* Quick Templates */}
            <div>
              <label className="text-xs font-medium text-[#9CA3AF] block mb-2 flex items-center gap-1.5">
                <Sparkles className="w-3.5 h-3.5 text-[#6E7BFF]" />
                <span>Presets</span>
              </label>
              <div className="space-y-1.5">
                {knowledgeTemplates.map((kt, i) => (
                  <button
                    key={i}
                    onClick={() => {
                      setNewSource(kt.source);
                      setNewText(kt.text);
                    }}
                    className="w-full p-2.5 rounded-xl bg-[#1C1F26]/60 hover:bg-[#1C1F26] border border-white/[0.07] hover:border-white/[0.14] text-left transition"
                  >
                    <div className="text-xs font-medium text-[#F3F4F6]">{kt.label}</div>
                    <div className="text-[10px] text-[#6B7280] font-mono truncate mt-0.5">{kt.source}</div>
                  </button>
                ))}
              </div>
            </div>
          </div>

          <button
            onClick={handleAddMemory}
            disabled={isAdding || !newText.trim()}
            className="w-full mt-4 py-2.5 px-4 rounded-xl bg-[#6E7BFF] hover:bg-[#818CFF] text-white text-xs font-medium flex items-center justify-center gap-2 transition disabled:opacity-45"
          >
            <Sparkles className="w-4 h-4" />
            <span>Save to memory</span>
          </button>
        </div>

        {/* Right Side: Semantic Search & Chunks Viewer */}
        <div className="flex-1 p-6 flex flex-col overflow-hidden bg-[#0D0E11]">
          {/* Search bar & Filter Pills */}
          <div className="space-y-3 mb-6">
            <div className="flex items-center gap-2">
              <div className="relative flex-1">
                <Search className="w-4 h-4 text-[#6B7280] absolute left-3.5 top-2.5" />
                <input
                  type="text"
                  placeholder="Search stored memories semantically..."
                  value={searchQuery}
                  onChange={(e) => setSearchQuery(e.target.value)}
                  onKeyDown={(e) => e.key === 'Enter' && handleSearch()}
                  className="w-full pl-10 pr-4 py-2 rounded-xl bg-[#1C1F26] border border-white/[0.08] focus:border-[#6E7BFF]/60 text-xs text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none transition"
                />
              </div>
              <button
                onClick={handleSearch}
                disabled={isSearching}
                className="px-4 py-2 rounded-xl bg-[#6E7BFF]/15 text-[#F3F4F6] hover:bg-[#6E7BFF]/25 border border-[#6E7BFF]/35 text-xs font-medium transition disabled:opacity-50"
              >
                {isSearching ? 'Searching...' : 'Search'}
              </button>
            </div>

            {/* Source Tag Filter Chips */}
            <div className="flex flex-wrap gap-1.5 items-center">
              <span className="text-[11px] text-[#6B7280] mr-1">Filter:</span>
              <button
                onClick={() => setActiveSourceFilter('all')}
                className={
                  'px-2.5 py-1 rounded-full text-[11px] font-medium transition border ' +
                  (activeSourceFilter === 'all'
                    ? 'bg-[#6E7BFF]/15 border-[#6E7BFF]/40 text-[#F3F4F6]'
                    : 'bg-[#14161B] border-white/[0.07] text-[#9CA3AF] hover:text-[#F3F4F6]')
                }
              >
                All ({memories.length})
              </button>

              {uniqueSources.map((src) => (
                <button
                  key={src}
                  onClick={() => setActiveSourceFilter(src)}
                  className={
                    'px-2.5 py-1 rounded-full text-[11px] font-mono transition border ' +
                    (activeSourceFilter === src
                      ? 'bg-[#6E7BFF]/15 border-[#6E7BFF]/40 text-[#F3F4F6]'
                      : 'bg-[#14161B] border-white/[0.07] text-[#9CA3AF] hover:text-[#F3F4F6]')
                  }
                >
                  {src}
                </button>
              ))}
            </div>
          </div>

          {/* Chunks List */}
          <div className="flex-1 overflow-y-auto custom-scrollbar pb-32 space-y-3 pr-2">
            {filteredList.length === 0 ? (
              <div className="text-center py-16 text-[#6B7280] text-xs flex flex-col items-center gap-3">
                <Database className="w-10 h-10 text-[#6B7280]/60 mb-1" />
                <span className="font-medium text-[#9CA3AF]">No memories found</span>
                <span className="max-w-md text-[11px]">
                  Add knowledge on the left or chat with Joren to generate contextual memories automatically.
                </span>
              </div>
            ) : (
              filteredList.map((chunk, idx) => (
                <div
                  key={chunk.id || idx}
                  className="p-4 rounded-xl bg-[#14161B] border border-white/[0.07] hover:border-white/[0.14] transition group"
                >
                  <div className="flex items-center justify-between mb-2">
                    <div className="flex items-center gap-2">
                      <Tag className="w-3.5 h-3.5 text-[#6E7BFF]" />
                      <span className="font-mono text-xs text-[#F3F4F6] font-medium">
                        {chunk.source}
                      </span>
                      {chunk.score !== undefined && (
                        <span className="text-[10px] px-2 py-0.5 rounded-full bg-[#34D399]/12 text-[#34D399] border border-[#34D399]/30 font-mono font-medium">
                          {(100 - Math.min(100, chunk.score * 100)).toFixed(0)}% match
                        </span>
                      )}
                    </div>

                    {confirmDeleteSource === chunk.source ? (
                      <div className="flex items-center gap-1.5 text-[10px]">
                        <span className="text-[#F25F5C]">Delete all &ldquo;{chunk.source}&rdquo;?</span>
                        <button
                          type="button"
                          onClick={() => handleDelete(chunk.source)}
                          className="px-2 py-0.5 rounded-md bg-[#F25F5C] hover:opacity-90 text-white font-medium transition"
                        >
                          Confirm
                        </button>
                        <button
                          type="button"
                          onClick={() => setConfirmDeleteSource(null)}
                          className="px-2 py-0.5 rounded-md bg-[#1C1F26] hover:bg-white/[0.1] text-[#9CA3AF] transition"
                        >
                          Cancel
                        </button>
                      </div>
                    ) : (
                      <button
                        type="button"
                        onClick={() => setConfirmDeleteSource(chunk.source)}
                        className="opacity-0 group-hover:opacity-100 px-2 py-0.5 rounded-md text-[11px] text-[#6B7280] hover:text-[#F25F5C] hover:bg-[#F25F5C]/12 flex items-center gap-1 transition"
                        title={`Delete all memories from source "${chunk.source}"`}
                      >
                        <Trash2 className="w-3 h-3" />
                        <span>Delete source</span>
                      </button>
                    )}
                  </div>

                  <p className="text-xs text-[#9CA3AF] leading-relaxed font-sans select-text">
                    {chunk.text}
                  </p>
                </div>
              ))
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
