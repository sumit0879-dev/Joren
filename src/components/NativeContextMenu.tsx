import React, { useEffect, useState, useRef } from 'react';
import { Copy, Scissors, ClipboardPaste, CheckSquare, Globe, Trash2 } from 'lucide-react';
import { browserController } from '../services/browserController';
import { useApp } from '../context/AppContext';

interface ContextMenuState {
  x: number;
  y: number;
  isEditable: boolean;
  hasSelection: boolean;
  selectedText: string;
  targetEl: HTMLInputElement | HTMLTextAreaElement | HTMLElement | null;
}

export const NativeContextMenu: React.FC = () => {
  const { setActiveTab } = useApp();
  const [menu, setMenu] = useState<ContextMenuState | null>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const handleContextMenu = (e: MouseEvent) => {
      // Allow custom component context menus (e.g. browser tab strip) that stopped propagation
      if (e.defaultPrevented) return;
      e.preventDefault();

      const target = e.target as HTMLElement | null;
      const isInputOrTextarea =
        target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;
      const isContentEditable = Boolean(target?.isContentEditable);
      const isEditable = isInputOrTextarea || isContentEditable;

      let selectedText = '';
      if (isInputOrTextarea) {
        const start = target.selectionStart ?? 0;
        const end = target.selectionEnd ?? 0;
        selectedText = target.value.slice(start, end);
      } else {
        selectedText = window.getSelection()?.toString() || '';
      }

      const hasSelection = selectedText.trim().length > 0;

      // Desktop-native rule: only show edit/copy menu on editable inputs or text selections
      if (!isEditable && !hasSelection) {
        setMenu(null);
        return;
      }

      const menuW = 190;
      const menuH = isEditable ? 180 : 88;
      const clampedX = Math.min(e.clientX, window.innerWidth - menuW - 8);
      const clampedY = Math.min(e.clientY, window.innerHeight - menuH - 8);

      setMenu({
        x: Math.max(8, clampedX),
        y: Math.max(8, clampedY),
        isEditable,
        hasSelection,
        selectedText,
        targetEl: target,
      });
    };

    const closeMenu = (e: MouseEvent) => {
      if (menuRef.current && menuRef.current.contains(e.target as Node)) return;
      setMenu(null);
    };

    const closeOnEscape = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMenu(null);
    };

    const handleBlur = () => setMenu(null);

    document.addEventListener('contextmenu', handleContextMenu);
    document.addEventListener('mousedown', closeMenu);
    window.addEventListener('keydown', closeOnEscape);
    window.addEventListener('blur', handleBlur);

    return () => {
      document.removeEventListener('contextmenu', handleContextMenu);
      document.removeEventListener('mousedown', closeMenu);
      window.removeEventListener('keydown', closeOnEscape);
      window.removeEventListener('blur', handleBlur);
    };
  }, []);

  if (!menu) return null;

  const execEdit = async (action: 'cut' | 'copy' | 'paste' | 'selectAll' | 'delete') => {
    const el = menu.targetEl;
    setMenu(null);
    if (!el) return;

    if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) {
      el.focus();
      const start = el.selectionStart ?? 0;
      const end = el.selectionEnd ?? 0;
      const selected = el.value.slice(start, end);

      if (action === 'copy' && selected) {
        await navigator.clipboard.writeText(selected).catch(() => {});
      } else if (action === 'cut' && selected) {
        await navigator.clipboard.writeText(selected).catch(() => {});
        const nextVal = el.value.slice(0, start) + el.value.slice(end);
        const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
        const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
        setter?.call(el, nextVal);
        el.dispatchEvent(new Event('input', { bubbles: true }));
        el.setSelectionRange(start, start);
      } else if (action === 'paste') {
        const clip = await navigator.clipboard.readText().catch(() => '');
        if (clip) {
          const nextVal = el.value.slice(0, start) + clip + el.value.slice(end);
          const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
          const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
          setter?.call(el, nextVal);
          el.dispatchEvent(new Event('input', { bubbles: true }));
          const caret = start + clip.length;
          el.setSelectionRange(caret, caret);
        }
      } else if (action === 'delete' && end > start) {
        const nextVal = el.value.slice(0, start) + el.value.slice(end);
        const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
        const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
        setter?.call(el, nextVal);
        el.dispatchEvent(new Event('input', { bubbles: true }));
        el.setSelectionRange(start, start);
      } else if (action === 'selectAll') {
        el.select();
      }
      return;
    }

    if (action === 'copy') {
      await navigator.clipboard.writeText(menu.selectedText).catch(() => {});
    } else if (action === 'selectAll') {
      document.execCommand('selectAll');
    } else if (action === 'paste') {
      const clip = await navigator.clipboard.readText().catch(() => '');
      if (clip) document.execCommand('insertText', false, clip);
    }
  };

  const handleSearchInBrowser = async () => {
    const q = menu.selectedText.trim();
    setMenu(null);
    if (!q) return;
    const targetUrl = /^https?:\/\//i.test(q) ? q : browserController.formatSearchUrl(q);
    await browserController.createTab(`tab_${Date.now()}`, targetUrl).catch(() => {});
    setActiveTab('browser');
  };

  return (
    <div
      ref={menuRef}
      style={{ top: menu.y, left: menu.x }}
      className="fixed z-[9999] w-48 rounded-xl bg-[#14161B]/98 backdrop-blur-xl border border-white/[0.08] shadow-[0_16px_40px_rgba(0,0,0,0.55)] py-1.5 text-xs text-[#F3F4F6] select-none"
    >
      {menu.isEditable && (
        <button
          type="button"
          onClick={() => execEdit('cut')}
          disabled={!menu.hasSelection}
          className="w-full px-3 py-1.5 flex items-center gap-2.5 hover:bg-[#1C1F26] hover:text-[#F3F4F6] disabled:opacity-40 disabled:pointer-events-none transition text-left"
        >
          <Scissors className="w-3.5 h-3.5 text-[#9CA3AF]" />
          <span className="flex-1">Cut</span>
          <span className="text-[10px] font-mono text-[#6B7280]">Ctrl+X</span>
        </button>
      )}
      {menu.hasSelection && (
        <button
          type="button"
          onClick={() => execEdit('copy')}
          className="w-full px-3 py-1.5 flex items-center gap-2.5 hover:bg-[#1C1F26] hover:text-[#F3F4F6] transition text-left"
        >
          <Copy className="w-3.5 h-3.5 text-[#9CA3AF]" />
          <span className="flex-1">Copy</span>
          <span className="text-[10px] font-mono text-[#6B7280]">Ctrl+C</span>
        </button>
      )}
      {menu.isEditable && (
        <>
          <button
            type="button"
            onClick={() => execEdit('paste')}
            className="w-full px-3 py-1.5 flex items-center gap-2.5 hover:bg-[#1C1F26] hover:text-[#F3F4F6] transition text-left"
          >
            <ClipboardPaste className="w-3.5 h-3.5 text-[#9CA3AF]" />
            <span className="flex-1">Paste</span>
            <span className="text-[10px] font-mono text-[#6B7280]">Ctrl+V</span>
          </button>
          {menu.hasSelection && (
            <button
              type="button"
              onClick={() => execEdit('delete')}
              className="w-full px-3 py-1.5 flex items-center gap-2.5 hover:bg-[#F25F5C]/12 hover:text-[#F25F5C] transition text-left"
            >
              <Trash2 className="w-3.5 h-3.5 text-[#9CA3AF]" />
              <span className="flex-1">Delete</span>
            </button>
          )}
          <div className="h-px bg-white/[0.07] my-1" />
          <button
            type="button"
            onClick={() => execEdit('selectAll')}
            className="w-full px-3 py-1.5 flex items-center gap-2.5 hover:bg-[#1C1F26] hover:text-[#F3F4F6] transition text-left"
          >
            <CheckSquare className="w-3.5 h-3.5 text-[#9CA3AF]" />
            <span className="flex-1">Select all</span>
            <span className="text-[10px] font-mono text-[#6B7280]">Ctrl+A</span>
          </button>
        </>
      )}
      {!menu.isEditable && menu.hasSelection && (
        <button
          type="button"
          onClick={handleSearchInBrowser}
          className="w-full px-3 py-1.5 flex items-center gap-2.5 hover:bg-[#6E7BFF]/15 hover:text-[#F3F4F6] transition text-left"
        >
          <Globe className="w-3.5 h-3.5 text-[#6E7BFF]" />
          <span className="flex-1 truncate">Open in Joren Browser</span>
        </button>
      )}
    </div>
  );
};
