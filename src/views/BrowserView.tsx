import React, { useState, useEffect, useRef, useCallback, useMemo } from 'react';
import {
  ArrowLeft,
  ArrowRight,
  RotateCw,
  Search,
  Globe,
  Lock,
  Plus,
  X,
  Check,
  CheckCircle2,
  AlertTriangle,
  Star,
  Bookmark,
  History,
  Trash2,
  Download,
  Folder,
  ExternalLink,
  FileText,
  XCircle,
  Users,
  User,
  Edit2,
  Pin,
  PinOff,
  Copy,
  Terminal,
  Cpu,
  Printer,
  ZoomIn,
  ZoomOut,
  ChevronUp,
  ChevronDown,
  BookOpen,
  FileDown,
  ChevronRight,
  Shield,
  ShieldCheck,
  MoreVertical,
  Layers,
  Settings,
  Code2,
  FolderPlus,
  Loader2,
  Home,
} from 'lucide-react';
import { browserController, SEARCH_ENGINES } from '../services/browserController';
import { useApp } from '../context/AppContext';
import { isTauri, listen } from '../services/tauri';
import type {
  SearchEngineId,
  SearchEngineConfig,
  BrowserTabInfo,
  BrowserMultiStateInfo,
  BrowserViewportBounds,
  BrowserHistoryEntry,
  BrowserBookmark,
  BrowserDownload,
  BrowserProfile,
  PrivacyStatus,
  FindResult,
  ReaderDocument,
  BrowserTabGroup,
} from '../types';

const sanitizeReaderHtml = (rawHtml: string): string => {
  if (!rawHtml || typeof DOMParser === 'undefined') return '';
  const doc = new DOMParser().parseFromString(rawHtml, 'text/html');
  const blockedTags = [
    'script',
    'style',
    'iframe',
    'object',
    'embed',
    'svg',
    'math',
    'link',
    'meta',
    'base',
    'form',
    'input',
    'button',
    'textarea',
    'select',
    'noscript',
    'template',
  ];
  for (const tag of blockedTags) {
    doc.querySelectorAll(tag).forEach((el) => el.remove());
  }
  const urlAttrs = ['href', 'src', 'xlink:href', 'formaction', 'action'];
  const dangerousScheme = /^(javascript|vbscript|data):/i;
  doc.querySelectorAll('*').forEach((el) => {
    for (const attr of Array.from(el.attributes)) {
      const name = attr.name.toLowerCase();
      if (name.startsWith('on') || name === 'srcdoc') {
        el.removeAttribute(attr.name);
        continue;
      }
      if (urlAttrs.includes(name)) {
        const cleaned = attr.value.replace(/[\x00-\x20\x7f]+/g, '');
        if (dangerousScheme.test(cleaned)) {
          el.removeAttribute(attr.name);
        }
      }
    }
  });
  return doc.body.innerHTML;
};

export const BrowserView: React.FC = () => {
  const { isTelemetryOpen, showToast } = useApp();
  const [browserState, setBrowserState] = useState<BrowserMultiStateInfo>({
    tabs: [],
    active_tab_id: null,
    is_visible: false,
  });
  const [inputUrl, setInputUrl] = useState('');
  const [isLoading, setIsLoading] = useState(false);
  const [isOmniboxFocused, setIsOmniboxFocused] = useState(false);

  // Search Engine state (Google by default, persistent)
  const [activeEngineId, setActiveEngineId] = useState<SearchEngineId>(() => browserController.getSearchEngineId());
  const activeSearchEngine = useMemo(() => (SEARCH_ENGINES as Record<string, SearchEngineConfig>)[activeEngineId] || SEARCH_ENGINES.google, [activeEngineId]);

  // History, Bookmarks, Downloads, Profiles, Privacy states
  const [historyList, setHistoryList] = useState<BrowserHistoryEntry[]>([]);
  const [isFetchingHistory, setIsFetchingHistory] = useState(false);
  const [historySearchQuery, setHistorySearchQuery] = useState('');

  const [bookmarksList, setBookmarksList] = useState<BrowserBookmark[]>([]);
  const [isFetchingBookmarks, setIsFetchingBookmarks] = useState(false);
  const [bookmarksSearchQuery, setBookmarksSearchQuery] = useState('');
  const [showAddBookmarkModal, setShowAddBookmarkModal] = useState(false);
  const [newBookmarkTitle, setNewBookmarkTitle] = useState('');
  const [newBookmarkUrl, setNewBookmarkUrl] = useState('');

  const [downloadsList, setDownloadsList] = useState<BrowserDownload[]>([]);
  const [isFetchingDownloads, setIsFetchingDownloads] = useState(false);

  const [profilesList, setProfilesList] = useState<BrowserProfile[]>([]);
  const [isFetchingProfiles, setIsFetchingProfiles] = useState(false);

  const [privacyStatus, setPrivacyStatus] = useState<PrivacyStatus | null>(null);
  const [newProfileName, setNewProfileName] = useState('');
  const [newAllowlistDomain, setNewAllowlistDomain] = useState('');
  const [confirmClearHistory, setConfirmClearHistory] = useState(false);

  // Utilities: Find in Page, Reader Mode, Zoom, Save
  const [showFindHud, setShowFindHud] = useState(false);
  const [findQuery, setFindQuery] = useState('');
  const [findResult, setFindResult] = useState<FindResult | null>(null);
  const [findCaseSensitive, setFindCaseSensitive] = useState(false);
  const findInputRef = useRef<HTMLInputElement>(null);

  const [readerDocs, setReaderDocs] = useState<Record<string, ReaderDocument>>({});
  const [isExtractingReader, setIsExtractingReader] = useState(false);
  const [readerFontSize, setReaderFontSize] = useState<number>(18);
  const [readerLineWidth, setReaderLineWidth] = useState<'narrow' | 'normal' | 'wide'>('normal');
  const [readerTheme, setReaderTheme] = useState<'dark' | 'sepia' | 'onyx' | 'light'>('dark');
  const [saveStatusToast, setSaveStatusToast] = useState<string | null>(null);

  // Tab Groups
  const [tabGroups, setTabGroups] = useState<BrowserTabGroup[]>([]);
  const [showCreateGroupModal, setShowCreateGroupModal] = useState(false);
  const [targetTabForGroup, setTargetTabForGroup] = useState<string | null>(null);
  const [newGroupName, setNewGroupName] = useState('');
  const [newGroupColor, setNewGroupColor] = useState('blue');
  const [groupContextMenu, setGroupContextMenu] = useState<{ groupId: string; x: number; y: number } | null>(null);

  // New Tab search
  const [newTabSearchQuery, setNewTabSearchQuery] = useState('');

  // Context Menu state & dismiss listener
  const [contextMenu, setContextMenu] = useState<{ x: number; y: number; tabId: string } | null>(null);

  // In-place floating overlays (Downloads drawer, Overflow menu & Tab Search)
  const [isDownloadsDrawerOpen, setIsDownloadsDrawerOpen] = useState(false);
  const [isOverflowMenuOpen, setIsOverflowMenuOpen] = useState(false);
  const [isTabSearchOpen, setIsTabSearchOpen] = useState(false);
  const [showBookmarksBar, setShowBookmarksBar] = useState(true);
  const downloadsDrawerRef = useRef<HTMLDivElement>(null);
  const downloadsBtnRef = useRef<HTMLButtonElement>(null);
  const overflowMenuRef = useRef<HTMLDivElement>(null);
  const overflowBtnRef = useRef<HTMLButtonElement>(null);
  const tabSearchRef = useRef<HTMLDivElement>(null);
  const contextMenuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!contextMenu) return;
    const handleClose = () => setContextMenu(null);
    window.addEventListener('click', handleClose);
    return () => window.removeEventListener('click', handleClose);
  }, [contextMenu]);

  // Click-outside listener for floating drawers
  useEffect(() => {
    const handleClickOutside = (e: MouseEvent) => {
      const target = e.target as Node;
      if (
        isDownloadsDrawerOpen &&
        downloadsDrawerRef.current &&
        !downloadsDrawerRef.current.contains(target) &&
        !downloadsBtnRef.current?.contains(target)
      ) {
        setIsDownloadsDrawerOpen(false);
      }
      if (
        isOverflowMenuOpen &&
        overflowMenuRef.current &&
        !overflowMenuRef.current.contains(target) &&
        !overflowBtnRef.current?.contains(target)
      ) {
        setIsOverflowMenuOpen(false);
      }
      if (
        isTabSearchOpen &&
        tabSearchRef.current &&
        !tabSearchRef.current.contains(target)
      ) {
        setIsTabSearchOpen(false);
      }
    };
    if (isDownloadsDrawerOpen || isOverflowMenuOpen || isTabSearchOpen) {
      document.addEventListener('mousedown', handleClickOutside);
    }
    return () => {
      document.removeEventListener('mousedown', handleClickOutside);
    };
  }, [isDownloadsDrawerOpen, isOverflowMenuOpen, isTabSearchOpen]);

  // Viewport & Omnibox Refs
  const viewportRef = useRef<HTMLDivElement>(null);
  const omniboxInputRef = useRef<HTMLInputElement>(null);
  const isSyncingRef = useRef(false);
  const pendingBoundsRef = useRef<BrowserViewportBounds | null>(null);
  const rafIdRef = useRef<number | null>(null);

  const activeTab = useMemo(
    () => browserState.tabs.find((t) => t.id === browserState.active_tab_id),
    [browserState.tabs, browserState.active_tab_id]
  );

  const canGoBack = activeTab?.can_go_back || false;
  const canGoForward = activeTab?.can_go_forward || false;

  // Airspace Surface Clipping synchronization for overlays
  useEffect(() => {
    const cutouts: Array<{ x: number; y: number; width: number; height: number }> = [];
    if (isDownloadsDrawerOpen && downloadsDrawerRef.current) {
      const r = downloadsDrawerRef.current.getBoundingClientRect();
      cutouts.push({ x: Math.round(r.left), y: Math.round(r.top), width: Math.round(r.width), height: Math.round(r.height) });
    }
    if (isOverflowMenuOpen && overflowMenuRef.current) {
      const r = overflowMenuRef.current.getBoundingClientRect();
      cutouts.push({ x: Math.round(r.left), y: Math.round(r.top), width: Math.round(r.width), height: Math.round(r.height) });
    }
    if (contextMenu && contextMenuRef.current) {
      const r = contextMenuRef.current.getBoundingClientRect();
      cutouts.push({ x: Math.round(r.left), y: Math.round(r.top), width: Math.round(r.width), height: Math.round(r.height) });
    }
    if (isTabSearchOpen && tabSearchRef.current) {
      const r = tabSearchRef.current.getBoundingClientRect();
      cutouts.push({ x: Math.round(r.left), y: Math.round(r.top), width: Math.round(r.width), height: Math.round(r.height) });
    }
    browserController.setClippingRegion(cutouts, 'browser');
  }, [isDownloadsDrawerOpen, isOverflowMenuOpen, isTabSearchOpen, contextMenu]);

  const activeProfileName = useMemo(() => {
    const active = profilesList.find((p) => p.is_active);
    return active ? active.name : activeTab?.profile_id || 'Default';
  }, [profilesList, activeTab?.profile_id]);

  const activeDownloadsCount = useMemo(
    () => downloadsList.filter((d) => d.status === 'DOWNLOADING').length,
    [downloadsList]
  );

  const isActiveTabBookmarked = useMemo(() => {
    if (!activeTab || !activeTab.url || activeTab.url.startsWith('joren://') || activeTab.url.startsWith('edith://')) return false;
    return bookmarksList.some((bm) => bm.url === activeTab.url);
  }, [activeTab, bookmarksList]);

  // Determine internal tab pages
  const isNewTab = !activeTab || !activeTab.url || activeTab.url === 'joren://newtab' || activeTab.url === 'edith://newtab' || activeTab.url === 'about:blank';
  const isHistoryPage = activeTab?.url === 'joren://history' || activeTab?.url === 'edith://history';
  const isBookmarksPage = activeTab?.url === 'joren://bookmarks' || activeTab?.url === 'edith://bookmarks';
  const isDownloadsPage = activeTab?.url === 'joren://downloads' || activeTab?.url === 'edith://downloads';
  const isSettingsPage = activeTab?.url === 'joren://settings' || activeTab?.url === 'edith://settings';
  const isProfilesPage = activeTab?.url === 'joren://profiles' || activeTab?.url === 'edith://profiles';
  const isPrivacyPage = activeTab?.url === 'joren://privacy' || activeTab?.url === 'edith://privacy';
  const isInternalPage = isNewTab || isHistoryPage || isBookmarksPage || isDownloadsPage || isSettingsPage || isProfilesPage || isPrivacyPage;

  // --- Data Fetching Callbacks ---
  const fetchHistory = useCallback(async (query?: string) => {
    setIsFetchingHistory(true);
    try {
      const res = query && query.trim()
        ? await browserController.searchHistory(query.trim())
        : await browserController.getHistory(50);
      setHistoryList(res);
    } catch (e) {
      console.warn('Failed to fetch history', e);
    } finally {
      setIsFetchingHistory(false);
    }
  }, []);

  const fetchBookmarks = useCallback(async (query?: string) => {
    setIsFetchingBookmarks(true);
    try {
      const res = query && query.trim()
        ? await browserController.searchBookmarks(query.trim())
        : await browserController.getBookmarks();
      setBookmarksList(res);
    } catch (e) {
      console.warn('Failed to fetch bookmarks', e);
    } finally {
      setIsFetchingBookmarks(false);
    }
  }, []);

  const fetchDownloads = useCallback(async () => {
    setIsFetchingDownloads(true);
    try {
      const res = await browserController.getDownloads(50);
      setDownloadsList(res);
    } catch (e) {
      console.warn('Failed to fetch downloads', e);
    } finally {
      setIsFetchingDownloads(false);
    }
  }, []);

  const fetchProfiles = useCallback(async () => {
    setIsFetchingProfiles(true);
    try {
      const res = await browserController.getProfiles();
      setProfilesList(res);
    } catch (e) {
      console.warn('Failed to fetch profiles', e);
    } finally {
      setIsFetchingProfiles(false);
    }
  }, []);

  const fetchPrivacyStatus = useCallback(async (tabId?: string) => {
    try {
      const status = await browserController.getPrivacyStatus(tabId);
      setPrivacyStatus(status);
    } catch (e) {
      console.warn('Failed to fetch privacy status', e);
    }
  }, []);

  const fetchTabGroups = useCallback(async (profileId?: string) => {
    try {
      const groups = await browserController.listTabGroups(profileId);
      setTabGroups(groups);
    } catch (e) {
      console.warn('Failed to fetch tab groups:', e);
    }
  }, []);

  // --- Viewport Bounds Synchronization ---
  const performSync = useCallback(async (bounds: BrowserViewportBounds) => {
    if (isSyncingRef.current) {
      pendingBoundsRef.current = bounds;
      return;
    }
    isSyncingRef.current = true;
    try {
      await browserController.setBoundsAll(bounds);
    } catch (e) {
      console.warn('Failed to sync browser bounds:', e);
    } finally {
      isSyncingRef.current = false;
      if (pendingBoundsRef.current) {
        const next = pendingBoundsRef.current;
        pendingBoundsRef.current = null;
        performSync(next);
      }
    }
  }, []);

  const syncBounds = useCallback(() => {
    if (rafIdRef.current !== null) {
      cancelAnimationFrame(rafIdRef.current);
    }
    rafIdRef.current = requestAnimationFrame(() => {
      rafIdRef.current = null;
      if (!viewportRef.current) return;
      const rect = viewportRef.current.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        const bounds: BrowserViewportBounds = {
          x: Math.round(rect.left),
          y: Math.round(rect.top),
          width: Math.round(rect.width),
          height: Math.round(rect.height),
        };
        performSync(bounds);
      }
    });
  }, [performSync]);

  // Synchronize on mount, telemetry change, and window resize
  useEffect(() => {
    syncBounds();
    const t1 = setTimeout(() => syncBounds(), 150);
    const t2 = setTimeout(() => syncBounds(), 350);
    return () => {
      clearTimeout(t1);
      clearTimeout(t2);
    };
  }, [isTelemetryOpen, syncBounds]);

  // Sync CEF HWND bounds whenever bookmarks bar toggles
  useEffect(() => {
    syncBounds();
    const t = setTimeout(() => syncBounds(), 80);
    return () => clearTimeout(t);
  }, [showBookmarksBar, syncBounds]);

  const shortcutHandlersRef = useRef<{
    handleCreateNewTab: (url?: string) => void;
    handleReopenTab: () => void;
    handleCloseTab: () => void;
    handleOpenFind: () => void;
  } | null>(null);

  // Listen to shortcuts forwarded from native CEF child website HWNDs
  useEffect(() => {
    if (!isTauri()) return;
    let unsub: (() => void) | undefined;
    listen<{ action?: string }>('joren-browser-shortcut', (ev) => {
      const action = ev.payload?.action;
      if (action === 'focus_omnibox') {
        omniboxInputRef.current?.focus();
        omniboxInputRef.current?.select();
      } else if (action === 'new_tab') {
        shortcutHandlersRef.current?.handleCreateNewTab('joren://newtab');
      } else if (action === 'reopen_tab') {
        shortcutHandlersRef.current?.handleReopenTab();
      } else if (action === 'close_tab') {
        shortcutHandlersRef.current?.handleCloseTab();
      } else if (action === 'find') {
        shortcutHandlersRef.current?.handleOpenFind();
      }
    }).then((fn) => { unsub = fn; }).catch(() => {});
    return () => { if (unsub) unsub(); };
  }, []);

  // Subscribe to BrowserController state changes
  useEffect(() => {
    const unsub = browserController.subscribe((s) => {
      setBrowserState(s);
      const active = s.tabs.find((t) => t.id === s.active_tab_id);
      setIsLoading(active?.is_loading || false);
      setActiveEngineId(browserController.getSearchEngineId());
    });

    // Initial data fetch
    fetchHistory();
    fetchBookmarks();
    fetchDownloads();
    fetchProfiles();
    fetchPrivacyStatus();
    fetchTabGroups();

    // Initial tab creation if none exist
    const initTabs = async () => {
      try {
        const current = await browserController.refreshMultiState();
        if (current.tabs.length === 0) {
          let b: BrowserViewportBounds | undefined;
          if (viewportRef.current) {
            const rect = viewportRef.current.getBoundingClientRect();
            if (rect.width > 0 && rect.height > 0) {
              b = { x: Math.round(rect.left), y: Math.round(rect.top), width: Math.round(rect.width), height: Math.round(rect.height) };
            }
          }
          await browserController.createTab('tab_1', 'joren://newtab', b);
        }
      } catch (err) {
        console.error('Failed to initialize browser tabs:', err);
      }
    };
    initTabs();

    const ro = new ResizeObserver(() => syncBounds());
    if (viewportRef.current) ro.observe(viewportRef.current);
    window.addEventListener('resize', syncBounds);

    return () => {
      unsub();
      ro.disconnect();
      window.removeEventListener('resize', syncBounds);
    };
  }, [fetchHistory, fetchBookmarks, fetchDownloads, fetchProfiles, fetchTabGroups, syncBounds]);

  // Synchronize Omnibox URL with active tab
  useEffect(() => {
    if (!isOmniboxFocused && activeTab) {
      if (activeTab.url === 'joren://newtab' || activeTab.url === 'edith://newtab' || !activeTab.url) {
        setInputUrl('');
      } else {
        setInputUrl(activeTab.url);
      }
    }
  }, [activeTab?.url, activeTab?.id, isOmniboxFocused]);

  // --- Search Engine Selection Handler ---
  const handleSetSearchEngine = useCallback((id: SearchEngineId) => {
    browserController.setSearchEngineId(id);
    setActiveEngineId(id);
  }, []);

  // --- Navigation Handlers ---
  const handleNavigate = useCallback(async (e?: React.FormEvent, targetUrl?: string) => {
    if (e) e.preventDefault();
    const raw = targetUrl || inputUrl;
    if (!raw || !raw.trim()) return;

    const activeId = browserState.active_tab_id;
    let b: BrowserViewportBounds | undefined;
    if (viewportRef.current) {
      const rect = viewportRef.current.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        b = { x: Math.round(rect.left), y: Math.round(rect.top), width: Math.round(rect.width), height: Math.round(rect.height) };
      }
    }

    setIsLoading(true);
    try {
      if (!activeId || browserState.tabs.length === 0) {
        // Fallback: create tab if none exists
        const newId = `tab_${Date.now()}`;
        await browserController.createTab(newId, raw.trim(), b);
      } else {
        await browserController.navigateTab(activeId, raw.trim());
      }
      fetchHistory();
    } catch (err) {
      console.error('Navigation error:', err);
    } finally {
      setIsLoading(false);
      omniboxInputRef.current?.blur();
    }
  }, [inputUrl, browserState.active_tab_id, browserState.tabs.length, fetchHistory]);

  const handleCreateNewTab = useCallback(async (url = 'joren://newtab') => {
    try {
      const newId = `tab_${Date.now()}`;
      let b: BrowserViewportBounds | undefined;
      if (viewportRef.current) {
        const rect = viewportRef.current.getBoundingClientRect();
        if (rect.width > 0 && rect.height > 0) {
          b = { x: Math.round(rect.left), y: Math.round(rect.top), width: Math.round(rect.width), height: Math.round(rect.height) };
        }
      }
      await browserController.createTab(newId, url, b);
      browserController.saveSession();
    } catch (err) {
      console.error('Failed to create tab:', err);
    }
  }, []);

  const handleCloseTab = useCallback(async (e?: React.MouseEvent, tabId?: string) => {
    if (e) e.stopPropagation();
    const targetId = tabId || browserState.active_tab_id;
    if (!targetId) return;
    try {
      await browserController.closeTab(targetId);
      browserController.saveSession();
    } catch (err) {
      console.error('Failed to close tab:', err);
    }
  }, [browserState.active_tab_id]);

  const handleSwitchTab = useCallback(async (tabId: string) => {
    if (tabId === browserState.active_tab_id) return;
    try {
      let b;
      if (viewportRef.current) {
        const rect = viewportRef.current.getBoundingClientRect();
        b = { x: Math.round(rect.left), y: Math.round(rect.top), width: Math.round(rect.width), height: Math.round(rect.height) };
      }
      await browserController.switchTab(tabId, b);
      fetchPrivacyStatus(tabId);
    } catch (err) {
      console.error('Failed to switch tab:', err);
    }
  }, [browserState.active_tab_id, fetchPrivacyStatus]);

  const handleDuplicateTab = useCallback(async (tabId: string) => {
    try {
      await browserController.duplicateTab(tabId);
      browserController.saveSession();
    } catch (err) {
      console.error('Failed to duplicate tab:', err);
    }
  }, []);

  const handleTogglePinTab = useCallback(async (tabId: string) => {
    try {
      await browserController.togglePinTab(tabId);
    } catch (err) {
      console.error('Failed to pin tab:', err);
    }
  }, []);

  const handleCloseOtherTabs = useCallback(async (tabId: string) => {
    try {
      await browserController.closeOtherTabs(tabId);
      browserController.saveSession();
    } catch (err) {
      console.error('Failed to close other tabs:', err);
    }
  }, []);

  const handleCloseTabsToRight = useCallback(async (tabId: string) => {
    try {
      await browserController.closeTabsToRight(tabId);
      browserController.saveSession();
    } catch (err) {
      console.error('Failed to close tabs to right:', err);
    }
  }, []);

  const handleReopenTab = useCallback(async () => {
    try {
      await browserController.reopenLastClosedTab();
      browserController.saveSession();
    } catch (err) {
      console.error('Failed to reopen closed tab:', err);
    }
  }, []);

  const handleToggleBookmarkActiveTab = useCallback(async () => {
    if (!activeTab || !activeTab.url || activeTab.url.startsWith('joren://') || activeTab.url.startsWith('edith://')) return;
    try {
      const existing = bookmarksList.find((b) => b.url === activeTab.url);
      if (existing) {
        await browserController.deleteBookmark(existing.id);
      } else {
        await browserController.addBookmark(activeTab.title || activeTab.url, activeTab.url);
      }
      fetchBookmarks();
    } catch (err) {
      console.error('Failed to toggle bookmark:', err);
    }
  }, [activeTab, bookmarksList, fetchBookmarks]);

  const handlePrint = useCallback(async () => {
    if (!browserState.active_tab_id) return;
    try {
      await browserController.printTab(browserState.active_tab_id);
    } catch (e) {
      console.error('Print failed:', e);
    }
  }, [browserState.active_tab_id]);

  const handleZoomIn = useCallback(async () => {
    if (!browserState.active_tab_id) return;
    await browserController.zoomIn(browserState.active_tab_id);
  }, [browserState.active_tab_id]);

  const handleZoomOut = useCallback(async () => {
    if (!browserState.active_tab_id) return;
    await browserController.zoomOut(browserState.active_tab_id);
  }, [browserState.active_tab_id]);

  const handleZoomReset = useCallback(async () => {
    if (!browserState.active_tab_id) return;
    await browserController.zoomReset(browserState.active_tab_id);
  }, [browserState.active_tab_id]);

  const handleToggleReaderMode = useCallback(async (tabId?: string) => {
    const targetId = tabId || browserState.active_tab_id;
    if (!targetId) return;
    const tab = browserState.tabs.find((t) => t.id === targetId);
    if (!tab) return;

    if (tab.is_reader_mode) {
      await browserController.readerModeExit(targetId);
    } else {
      setIsExtractingReader(true);
      try {
        const doc = await browserController.readerModeEnter(targetId);
        setReaderDocs((prev) => ({ ...prev, [targetId]: doc }));
      } catch (e) {
        console.error('Failed to enter reader mode:', e);
      } finally {
        setIsExtractingReader(false);
      }
    }
  }, [browserState.tabs, browserState.active_tab_id]);

  const handleSavePageHtml = useCallback(async (tabId?: string) => {
    const targetId = tabId || browserState.active_tab_id;
    if (!targetId) return;
    try {
      const path = await browserController.savePageHtml(targetId);
      setSaveStatusToast(`Saved: ${path}`);
      setTimeout(() => setSaveStatusToast(null), 4000);
      fetchDownloads();
    } catch (e) {
      console.error('Failed to save page:', e);
    }
  }, [browserState.active_tab_id, fetchDownloads]);

  const handleOpenFind = useCallback(() => {
    setShowFindHud(true);
    setTimeout(() => {
      findInputRef.current?.focus();
      findInputRef.current?.select();
    }, 50);
  }, []);

  shortcutHandlersRef.current = {
    handleCreateNewTab,
    handleReopenTab,
    handleCloseTab,
    handleOpenFind,
  };

  const handleCloseFind = useCallback(async () => {
    setShowFindHud(false);
    setFindQuery('');
    setFindResult(null);
    if (browserState.active_tab_id) {
      await browserController.clearFind(browserState.active_tab_id);
    }
  }, [browserState.active_tab_id]);

  const handleFind = useCallback(async (forward = true) => {
    if (!browserState.active_tab_id || !findQuery.trim()) return;
    try {
      const res = await browserController.findInPage(
        browserState.active_tab_id,
        findQuery,
        forward,
        findCaseSensitive
      );
      setFindResult(res);
    } catch (e) {
      console.warn('Find execution failed:', e);
    }
  }, [browserState.active_tab_id, findQuery, findCaseSensitive]);

  // --- Tier A & Tier B Native Menus (Zero Airspace Occlusion & Zero Webpage Shifting) ---

  // 1. Tab Context Menu (clamped to viewport bounds)
  const handleTabContextMenu = useCallback((e: React.MouseEvent, tabId: string) => {
    e.preventDefault();
    e.stopPropagation();
    const menuW = 210;
    const menuH = 260;
    const x = Math.max(8, Math.min(e.clientX, window.innerWidth - menuW - 8));
    const y = Math.max(8, Math.min(e.clientY, window.innerHeight - menuH - 8));
    setContextMenu({ x, y, tabId });
  }, []);

  // 2. History Quick Handler: Open in a new tab without displacing active website
  const handleHistoryMenu = useCallback(async (e: React.MouseEvent) => {
    e.preventDefault();
    const newId = `tab_${Date.now()}`;
    await browserController.createTab(newId, 'joren://history');
  }, []);

  // 3. Bookmarks Quick Handler: Open in a new tab without displacing active website
  const handleBookmarksMenu = useCallback(async (e: React.MouseEvent) => {
    e.preventDefault();
    const newId = `tab_${Date.now()}`;
    await browserController.createTab(newId, 'joren://bookmarks');
  }, []);

  // 4. Downloads Quick Handler: Toggle in-place floating drawer
  const handleDownloadsMenu = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    setIsDownloadsDrawerOpen((prev) => !prev);
    setIsOverflowMenuOpen(false);
  }, []);

  // 5. Profiles Quick Handler
  const handleProfilesMenu = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    handleNavigate(undefined, 'joren://profiles');
  }, [handleNavigate]);

  // 6. Security / Lock Icon Quick Handler
  const handleSecurityMenu = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    handleNavigate(undefined, 'joren://privacy');
  }, [handleNavigate]);

  // 7. Overflow / More Menu Handler: Toggle floating actions dropdown
  const handleOverflowMenu = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    setIsOverflowMenuOpen((prev) => !prev);
    setIsDownloadsDrawerOpen(false);
  }, []);

  // --- Keyboard Shortcuts Dispatcher ---
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      // Check if user is typing inside an editable field outside omnibox
      const target = e.target as HTMLElement;
      const isInput = target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable);
      const isOmnibox = target === omniboxInputRef.current;

      // Global navigation shortcuts
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'l') {
        e.preventDefault();
        omniboxInputRef.current?.focus();
        omniboxInputRef.current?.select();
        return;
      }

      if (e.altKey && e.key.toLowerCase() === 'd') {
        e.preventDefault();
        omniboxInputRef.current?.focus();
        omniboxInputRef.current?.select();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 't') {
        e.preventDefault();
        handleCreateNewTab('joren://newtab');
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 't') {
        e.preventDefault();
        handleReopenTab();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'w') {
        e.preventDefault();
        handleCloseTab();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key === 'Tab') {
        e.preventDefault();
        const tabs = browserState.tabs;
        if (tabs.length > 1) {
          const idx = tabs.findIndex((t) => t.id === browserState.active_tab_id);
          const nextIdx = e.shiftKey
            ? (idx - 1 + tabs.length) % tabs.length
            : (idx + 1) % tabs.length;
          handleSwitchTab(tabs[nextIdx].id);
        }
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'r') {
        e.preventDefault();
        browserController.reload();
        return;
      }

      if (e.key === 'F5') {
        e.preventDefault();
        browserController.reload();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'h') {
        e.preventDefault();
        handleNavigate(undefined, 'joren://history');
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'j') {
        e.preventDefault();
        handleNavigate(undefined, 'joren://downloads');
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'b') {
        e.preventDefault();
        setShowBookmarksBar((p) => !p);
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'o') {
        e.preventDefault();
        handleNavigate(undefined, 'joren://bookmarks');
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'd') {
        e.preventDefault();
        handleToggleBookmarkActiveTab();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
        e.preventDefault();
        handleOpenFind();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'p') {
        e.preventDefault();
        handlePrint();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
        e.preventDefault();
        handleSavePageHtml();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && (e.key === '=' || e.key === '+')) {
        e.preventDefault();
        handleZoomIn();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && (e.key === '-' || e.key === '_')) {
        e.preventDefault();
        handleZoomOut();
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key === '0') {
        e.preventDefault();
        handleZoomReset();
        return;
      }

      // Alt+Left / Alt+Right history navigation (only if not typing in web forms)
      if (e.altKey && e.key === 'ArrowLeft' && !isInput) {
        e.preventDefault();
        browserController.goBack();
        return;
      }

      if (e.altKey && e.key === 'ArrowRight' && !isInput) {
        e.preventDefault();
        browserController.goForward();
        return;
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [handleCreateNewTab, handleReopenTab, handleCloseTab, browserState.tabs, browserState.active_tab_id, handleSwitchTab, handleNavigate, handleToggleBookmarkActiveTab, handleOpenFind, handlePrint, handleSavePageHtml, handleZoomIn, handleZoomOut, handleZoomReset]);

  // Omnibox Escape & Enter Handling
  const handleOmniboxKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      if (activeTab) {
        setInputUrl(activeTab.url === 'joren://newtab' || activeTab.url === 'edith://newtab' ? '' : activeTab.url);
      }
      omniboxInputRef.current?.blur();
    }
  };

  return (
    <div className="flex flex-col h-full w-full bg-[#0D0E11] text-[#F3F4F6] select-none overflow-hidden font-sans">
      {/* ========================================================================= */}
      {/* 1. STUDIO TAB STRIP                                                       */}
      {/* ========================================================================= */}
      <div className="h-[38px] bg-[#0D0E11] flex items-end px-2 pt-1.5 gap-1 shrink-0 z-30 relative border-b border-white/[0.06]">
        {/* Tab Search Dropdown Trigger */}
        <div className="relative mb-1 shrink-0" ref={tabSearchRef}>
          <button
            type="button"
            onClick={() => setIsTabSearchOpen((p) => !p)}
            className="w-7 h-7 rounded-full flex items-center justify-center text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] transition"
            title="Search tabs"
            aria-label="Search tabs"
          >
            <ChevronDown className="w-3.5 h-3.5" />
          </button>
          {isTabSearchOpen && (
            <div className="absolute top-9 left-0 w-72 max-h-80 overflow-y-auto rounded-2xl bg-[#14161B]/98 backdrop-blur-xl border border-white/[0.08] shadow-[0_16px_40px_rgba(0,0,0,0.55)] p-2 z-50 flex flex-col gap-1">
              <div className="px-2 py-1 text-[11px] font-medium text-[#9CA3AF] border-b border-white/[0.07]">
                Open tabs ({browserState.tabs.length})
              </div>
              {browserState.tabs.map((t) => (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => {
                    handleSwitchTab(t.id);
                    setIsTabSearchOpen(false);
                  }}
                  className={`w-full px-2.5 py-2 rounded-xl flex items-center gap-2 text-left text-xs transition ${
                    t.id === browserState.active_tab_id
                      ? 'bg-[#6E7BFF]/15 text-[#F3F4F6]'
                      : 'hover:bg-[#1C1F26] text-[#9CA3AF] hover:text-[#F3F4F6]'
                  }`}
                >
                  <Globe className={`w-3.5 h-3.5 shrink-0 ${t.id === browserState.active_tab_id ? 'text-[#6E7BFF]' : 'text-[#6B7280]'}`} />
                  <div className="min-w-0 flex-1">
                    <div className="truncate font-medium">{t.title || 'New tab'}</div>
                    <div className="truncate text-[10px] text-[#6B7280]">{t.url}</div>
                  </div>
                </button>
              ))}
            </div>
          )}
        </div>

        {/* Scrollable Tabs Row */}
        <div className="flex items-end gap-0.5 flex-1 min-w-0 overflow-x-auto no-scrollbar">
          {browserState.tabs.map((tab) => {
            const isActive = tab.id === browserState.active_tab_id;
            const grp = tabGroups.find((g) => g.id === tab.group_id);
            return (
              <div
                key={tab.id}
                onClick={() => handleSwitchTab(tab.id)}
                onContextMenu={(e) => handleTabContextMenu(e, tab.id)}
                className={`group relative flex items-center gap-2 px-3 h-[32px] text-xs transition-all cursor-pointer select-none ${
                  tab.is_pinned ? 'max-w-[44px] min-w-[40px] justify-center px-2' : 'max-w-[215px] min-w-[110px] flex-1'
                } ${
                  isActive
                    ? 'bg-[#14161B] text-[#F3F4F6] rounded-t-xl z-10 border-t border-x border-white/[0.08] after:absolute after:bottom-0 after:inset-x-3 after:h-[2px] after:rounded-full after:bg-[#6E7BFF]'
                    : 'bg-transparent text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26]/70 rounded-t-lg mb-0.5 h-[28px]'
                }`}
                title={tab.title || tab.url}
              >
                {grp && (
                  <span
                    className="w-1.5 h-3.5 rounded-full shrink-0"
                    style={{ backgroundColor: grp.color || '#6E7BFF' }}
                  />
                )}
                {tab.is_loading ? (
                  <Loader2 className="w-3.5 h-3.5 text-[#6E7BFF] animate-spin shrink-0" />
                ) : tab.favicon ? (
                  <img src={tab.favicon} alt="" className="w-3.5 h-3.5 rounded-sm shrink-0 object-contain" />
                ) : (
                  <Globe className={`w-3.5 h-3.5 shrink-0 ${isActive ? 'text-[#6E7BFF]' : 'text-[#6B7280]'}`} />
                )}

                {!tab.is_pinned && (
                  <span className="truncate flex-1 font-normal text-[12px] tracking-tight">
                    {tab.title && tab.title !== 'Simulated Tab'
                      ? tab.title
                      : (tab.url === 'joren://newtab' || tab.url === 'edith://newtab' || !tab.url ? 'New Tab' : tab.url)}
                  </span>
                )}

                {!tab.is_pinned && (
                  <button
                    type="button"
                    onClick={(e) => handleCloseTab(e, tab.id)}
                    className={`rounded-full p-0.5 text-[#6B7280] hover:text-[#F3F4F6] hover:bg-white/[0.1] transition shrink-0 ${
                      isActive ? 'opacity-80 hover:opacity-100' : 'opacity-0 group-hover:opacity-100'
                    }`}
                    title="Close tab (Ctrl+W)"
                  >
                    <X className="w-3 h-3" />
                  </button>
                )}
              </div>
            );
          })}

          <button
            type="button"
            onClick={() => handleCreateNewTab('joren://newtab')}
            className="w-7 h-7 mb-0.5 ml-1 rounded-full flex items-center justify-center text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] transition shrink-0"
            title="New tab (Ctrl+T)"
            aria-label="New tab"
          >
            <Plus className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* ========================================================================= */}
      {/* 2. STUDIO NAVIGATION & PILL OMNIBOX TOOLBAR                               */}
      {/* ========================================================================= */}
      <div className="h-[44px] bg-[#14161B] border-b border-white/[0.07] px-2.5 flex items-center gap-1.5 shrink-0 z-30">
        <div className="flex items-center gap-0.5 shrink-0">
          <button
            type="button"
            onClick={() => browserController.goBack()}
            disabled={!canGoBack}
            className={`w-8 h-8 rounded-full flex items-center justify-center transition ${
              canGoBack
                ? 'text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] cursor-pointer'
                : 'text-[#6B7280]/40 cursor-not-allowed'
            }`}
            title="Go back (Alt+Left)"
            aria-label="Back"
          >
            <ArrowLeft className="w-4 h-4" />
          </button>
          <button
            type="button"
            onClick={() => browserController.goForward()}
            disabled={!canGoForward}
            className={`w-8 h-8 rounded-full flex items-center justify-center transition ${
              canGoForward
                ? 'text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] cursor-pointer'
                : 'text-[#6B7280]/40 cursor-not-allowed'
            }`}
            title="Go forward (Alt+Right)"
            aria-label="Forward"
          >
            <ArrowRight className="w-4 h-4" />
          </button>
          <button
            type="button"
            onClick={() => browserController.reload()}
            className="w-8 h-8 rounded-full flex items-center justify-center text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] transition cursor-pointer"
            title={isLoading ? 'Reload / Stop (Ctrl+R)' : 'Reload this page (Ctrl+R / F5)'}
            aria-label="Reload"
          >
            <RotateCw className={`w-4 h-4 ${isLoading ? 'animate-spin text-[#6E7BFF]' : ''}`} />
          </button>
          <button
            type="button"
            onClick={() => handleNavigate(undefined, 'joren://newtab')}
            className="w-8 h-8 rounded-full flex items-center justify-center text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] transition cursor-pointer"
            title="Home / New tab"
            aria-label="Home"
          >
            <Home className="w-4 h-4" />
          </button>
        </div>

        {/* Studio Pill Omnibox */}
        <form onSubmit={handleNavigate} className="flex-1 min-w-[200px] flex items-center">
          <div className="w-full h-[32px] flex items-center bg-[#1C1F26] hover:bg-[#22262F] border border-white/[0.07] focus-within:border-[#6E7BFF]/70 focus-within:bg-[#0D0E11] focus-within:ring-2 focus-within:ring-[#6E7BFF]/20 rounded-full px-3 transition">
            <button
              type="button"
              onClick={handleSecurityMenu}
              className="w-6 h-6 -ml-1 mr-1.5 rounded-full hover:bg-white/[0.06] flex items-center justify-center shrink-0 transition"
              title="Site information & privacy"
              aria-label="Site Security"
            >
              {activeTab?.url?.startsWith('https://') ? (
                <Lock className="w-3.5 h-3.5 text-[#34D399]" />
              ) : isInternalPage ? (
                <Search className="w-3.5 h-3.5 text-[#6E7BFF]" />
              ) : (
                <Shield className="w-3.5 h-3.5 text-[#F5A524]" />
              )}
            </button>

            <input
              ref={omniboxInputRef}
              type="text"
              value={inputUrl}
              onFocus={() => {
                setIsOmniboxFocused(true);
                omniboxInputRef.current?.select();
              }}
              onBlur={() => {
                setIsOmniboxFocused(false);
                if (!inputUrl.trim() && activeTab) {
                  setInputUrl(activeTab.url === 'joren://newtab' || activeTab.url === 'edith://newtab' ? '' : activeTab.url);
                }
              }}
              onChange={(e) => setInputUrl(e.target.value)}
              onKeyDown={handleOmniboxKeyDown}
              placeholder={`Search ${activeSearchEngine.name} or type a URL`}
              className="w-full bg-transparent text-[13px] text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none font-sans"
              spellCheck={false}
            />

            {activeTab && activeTab.zoom_level && Math.abs(activeTab.zoom_level - 1.0) > 0.02 && (
              <button
                type="button"
                onClick={handleZoomReset}
                className="px-2 py-0.5 rounded-full bg-white/[0.08] hover:bg-white/[0.14] text-[11px] text-[#F3F4F6] font-medium mr-1 shrink-0"
                title="Reset zoom (Ctrl+0)"
              >
                {Math.round(activeTab.zoom_level * 100)}%
              </button>
            )}

            <button
              type="button"
              onClick={handleToggleBookmarkActiveTab}
              className={`w-6 h-6 -mr-1 rounded-full flex items-center justify-center transition shrink-0 hover:bg-white/[0.08] ${
                isActiveTabBookmarked ? 'text-[#6E7BFF]' : 'text-[#6B7280] hover:text-[#F3F4F6]'
              }`}
              title={isActiveTabBookmarked ? 'Remove bookmark' : 'Bookmark this tab (Ctrl+D)'}
              aria-label="Bookmark"
            >
              <Star className={`w-3.5 h-3.5 ${isActiveTabBookmarked ? 'fill-current' : ''}`} />
            </button>
          </div>
        </form>

        {/* Right: Studio Actions & Overflow Menu */}
        <div className="flex items-center gap-0.5 shrink-0 relative">
          {!isInternalPage && (
            <button
              type="button"
              onClick={() => handleToggleReaderMode(activeTab?.id)}
              className={`w-8 h-8 rounded-full flex items-center justify-center transition cursor-pointer ${
                activeTab?.is_reader_mode
                  ? 'bg-[#6E7BFF]/15 text-[#6E7BFF]'
                  : 'text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26]'
              }`}
              title="Toggle Reader Mode"
              aria-label="Reader Mode"
            >
              <BookOpen className="w-4 h-4" />
            </button>
          )}

          <button
            ref={downloadsBtnRef}
            type="button"
            onClick={handleDownloadsMenu}
            className="relative w-8 h-8 rounded-full flex items-center justify-center text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] transition cursor-pointer"
            title="Downloads (Ctrl+J)"
            aria-label="Downloads"
          >
            <Download className="w-4 h-4" />
            {activeDownloadsCount > 0 && (
              <span className="absolute top-1.5 right-1.5 w-2 h-2 bg-[#6E7BFF] rounded-full animate-pulse" />
            )}
          </button>

          <button
            type="button"
            onClick={handleHistoryMenu}
            className="w-8 h-8 rounded-full flex items-center justify-center text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] transition cursor-pointer"
            title="History (Ctrl+H)"
            aria-label="History"
          >
            <History className="w-4 h-4" />
          </button>

          <button
            type="button"
            onClick={handleProfilesMenu}
            className="h-7 px-2.5 rounded-full bg-[#1C1F26] hover:bg-white/[0.09] border border-white/[0.07] flex items-center gap-1.5 text-xs text-[#F3F4F6] transition cursor-pointer mx-0.5"
            title={`Profile: ${activeProfileName}`}
            aria-label="Profiles"
          >
            <User className="w-3.5 h-3.5 text-[#6E7BFF]" />
            <span className="hidden md:inline max-w-[70px] truncate text-[11px] font-medium">{activeProfileName}</span>
          </button>

          <button
            ref={overflowBtnRef}
            type="button"
            onClick={handleOverflowMenu}
            className="w-8 h-8 rounded-full flex items-center justify-center text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] transition cursor-pointer"
            title="Browser menu"
            aria-label="More"
          >
            <MoreVertical className="w-4 h-4" />
          </button>

          {/* In-place Floating Downloads Drawer */}
          {isDownloadsDrawerOpen && (
            <div
              ref={downloadsDrawerRef}
              className="absolute top-10 right-10 w-80 sm:w-96 max-h-[460px] bg-[#14161B]/98 backdrop-blur-xl border border-white/[0.08] rounded-2xl shadow-[0_20px_50px_rgba(0,0,0,0.55)] z-50 p-3 flex flex-col gap-2"
            >
              <div className="flex items-center justify-between pb-2 border-b border-white/[0.07]">
                <span className="font-semibold text-xs text-[#F3F4F6] flex items-center gap-1.5">
                  <Download className="w-3.5 h-3.5 text-[#6E7BFF]" />
                  <span>Recent downloads</span>
                </span>
                <button
                  type="button"
                  onClick={() => {
                    const newId = `tab_${Date.now()}`;
                    browserController.createTab(newId, 'joren://downloads');
                    setIsDownloadsDrawerOpen(false);
                  }}
                  className="text-[11px] text-[#6E7BFF] hover:underline cursor-pointer"
                >
                  View all
                </button>
              </div>
              <div className="flex-1 overflow-y-auto space-y-2 max-h-72 custom-scrollbar pr-1">
                {downloadsList.length === 0 ? (
                  <div className="text-center py-6 text-[#6B7280] text-xs">No active or recent downloads</div>
                ) : (
                  downloadsList.slice(0, 10).map((d) => (
                    <div key={d.id} className="p-2.5 rounded-xl bg-[#1C1F26] border border-white/[0.07] flex flex-col gap-1 text-xs">
                      <div className="flex items-center justify-between">
                        <span className="font-medium text-[#F3F4F6] truncate mr-2" title={d.filename}>{d.filename}</span>
                        <span className={`text-[10px] uppercase font-medium ${d.status === 'COMPLETED' ? 'text-[#34D399]' : d.status === 'DOWNLOADING' ? 'text-[#6E7BFF] animate-pulse' : 'text-[#9CA3AF]'}`}>
                          {d.status}
                        </span>
                      </div>
                      <div className="flex items-center justify-between text-[10px] text-[#6B7280]">
                        <span className="truncate max-w-[200px]">{d.url}</span>
                        <span>{Math.round(d.progress * 100)}%</span>
                      </div>
                    </div>
                  ))
                )}
              </div>
            </div>
          )}

          {/* Overflow Menu */}
          {isOverflowMenuOpen && (
            <div
              ref={overflowMenuRef}
              className="absolute top-10 right-0 w-64 bg-[#14161B]/98 backdrop-blur-xl border border-white/[0.08] rounded-2xl shadow-[0_20px_50px_rgba(0,0,0,0.55)] z-50 p-1.5 text-xs flex flex-col gap-0.5"
            >
              <button
                type="button"
                onClick={() => {
                  handleCreateNewTab();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-[#1C1F26] text-[#F3F4F6] flex items-center justify-between cursor-pointer"
              >
                <span>New tab</span>
                <span className="text-[10px] font-mono text-[#6B7280]">Ctrl+T</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  handleReopenTab();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-[#1C1F26] text-[#F3F4F6] flex items-center justify-between cursor-pointer"
              >
                <span>Reopen closed tab</span>
                <span className="text-[10px] font-mono text-[#6B7280]">Ctrl+Shift+T</span>
              </button>
              <div className="h-px bg-white/[0.07] my-1" />
              <button
                type="button"
                onClick={() => {
                  setShowBookmarksBar((p) => !p);
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-[#1C1F26] text-[#F3F4F6] flex items-center justify-between cursor-pointer"
              >
                <span>{showBookmarksBar ? 'Hide bookmarks bar' : 'Show bookmarks bar'}</span>
                <span className="text-[10px] font-mono text-[#6B7280]">Ctrl+Shift+B</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  const newId = `tab_${Date.now()}`;
                  browserController.createTab(newId, 'joren://bookmarks');
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-[#1C1F26] text-[#F3F4F6] flex items-center justify-between cursor-pointer"
              >
                <span>Bookmarks</span>
                <span className="text-[10px] font-mono text-[#6B7280]">Ctrl+Shift+O</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  const newId = `tab_${Date.now()}`;
                  browserController.createTab(newId, 'joren://history');
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-[#1C1F26] text-[#F3F4F6] flex items-center justify-between cursor-pointer"
              >
                <span>History</span>
                <span className="text-[10px] font-mono text-[#6B7280]">Ctrl+H</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setIsDownloadsDrawerOpen(true);
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-[#1C1F26] text-[#F3F4F6] flex items-center justify-between cursor-pointer"
              >
                <span>Downloads</span>
                <span className="text-[10px] font-mono text-[#6B7280]">Ctrl+J</span>
              </button>
              <div className="h-px bg-white/[0.07] my-1" />
              <button
                type="button"
                onClick={() => {
                  handleZoomIn();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-[#1C1F26] text-[#F3F4F6] flex items-center justify-between cursor-pointer"
              >
                <span>Zoom in</span>
                <span className="text-[10px] font-mono text-[#6B7280]">Ctrl++</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  handleZoomOut();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-[#1C1F26] text-[#F3F4F6] flex items-center justify-between cursor-pointer"
              >
                <span>Zoom out</span>
                <span className="text-[10px] font-mono text-[#6B7280]">Ctrl+-</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  handleZoomReset();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-[#1C1F26] text-[#F3F4F6] flex items-center justify-between cursor-pointer"
              >
                <span>Reset zoom</span>
                <span className="text-[10px] font-mono text-[#6B7280]">Ctrl+0</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  handleOpenFind();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-[#1C1F26] text-[#F3F4F6] flex items-center justify-between cursor-pointer"
              >
                <span>Find in page...</span>
                <span className="text-[10px] font-mono text-[#6B7280]">Ctrl+F</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  handlePrint();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-[#1C1F26] text-[#F3F4F6] flex items-center justify-between cursor-pointer"
              >
                <span>Print...</span>
                <span className="text-[10px] font-mono text-[#6B7280]">Ctrl+P</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  handleSavePageHtml();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-[#1C1F26] text-[#F3F4F6] flex items-center justify-between cursor-pointer"
              >
                <span>Save page as...</span>
                <span className="text-[10px] font-mono text-[#6B7280]">Ctrl+S</span>
              </button>
              <div className="h-px bg-white/[0.07] my-1" />
              <button
                type="button"
                onClick={() => {
                  const newId = `tab_${Date.now()}`;
                  browserController.createTab(newId, 'joren://settings');
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-[#1C1F26] text-[#F3F4F6] flex items-center justify-between cursor-pointer"
              >
                <span>Settings</span>
              </button>
            </div>
          )}
        </div>
      </div>

      {/* ========================================================================= */}
      {/* 2B. BOOKMARKS BAR (Collapsible)                                           */}
      {/* ========================================================================= */}
      {showBookmarksBar && (
        <div className="h-[30px] bg-[#14161B] border-b border-white/[0.07] px-3 flex items-center gap-1.5 overflow-x-auto no-scrollbar shrink-0 z-20">
          {bookmarksList.length === 0 ? (
            <span className="text-[11px] text-[#6B7280]">
              Click the star icon in the address bar to save bookmarks here
            </span>
          ) : (
            bookmarksList.slice(0, 12).map((bm) => (
              <button
                key={bm.id}
                type="button"
                onClick={() => handleNavigate(undefined, bm.url)}
                className="flex items-center gap-1.5 px-2.5 py-1 rounded-full hover:bg-[#1C1F26] text-[11px] text-[#9CA3AF] hover:text-[#F3F4F6] max-w-[160px] shrink-0 transition"
                title={bm.url}
              >
                <Globe className="w-3 h-3 text-[#6E7BFF] shrink-0" />
                <span className="truncate">{bm.title || bm.url}</span>
              </button>
            ))
          )}
        </div>
      )}

      {/* ========================================================================= */}
      {/* 3. FIXED CONTENT VIEWPORT (Single Surface for CEF Child HWNDs)            */}
      {/* ========================================================================= */}
      <div
        ref={viewportRef}
        id="joren-browser-viewport-container"
        className="flex-1 w-full bg-[#0D0E11] relative overflow-hidden flex flex-col items-center justify-start"
      >
        {/* Internal Pages */}
        {isNewTab ? (
          <div className="w-full h-full overflow-y-auto px-6 py-12 flex flex-col items-center animate-fadeIn z-20 bg-[#0D0E11]">
            <div className="max-w-2xl w-full flex flex-col items-center gap-7 mt-6">
              <div className="flex flex-col items-center text-center gap-3">
                <h1 className="text-4xl font-semibold tracking-tight text-[#F3F4F6]">Joren</h1>
                <div className="flex items-center gap-1 bg-[#14161B] p-1 rounded-full border border-white/[0.07] text-[11px]">
                  {(['google', 'duckduckgo', 'bing'] as SearchEngineId[]).map((eng) => (
                    <button
                      key={eng}
                      type="button"
                      onClick={() => handleSetSearchEngine(eng)}
                      className={`px-3 py-0.5 rounded-full capitalize transition ${
                        activeEngineId === eng
                          ? 'bg-[#6E7BFF] text-white font-medium'
                          : 'text-[#9CA3AF] hover:text-[#F3F4F6]'
                      }`}
                    >
                      {eng}
                    </button>
                  ))}
                </div>
              </div>

              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  if (newTabSearchQuery.trim()) {
                    handleNavigate(e, newTabSearchQuery.trim());
                  }
                }}
                className="w-full max-w-xl relative flex items-center"
              >
                <div className="w-full flex items-center bg-[#1C1F26] hover:bg-[#22262F] border border-white/[0.08] focus-within:border-[#6E7BFF]/70 focus-within:ring-2 focus-within:ring-[#6E7BFF]/20 rounded-full px-5 py-3 transition">
                  <Search className="w-4 h-4 text-[#6B7280] mr-3 shrink-0" />
                  <input
                    type="text"
                    value={newTabSearchQuery}
                    onChange={(e) => setNewTabSearchQuery(e.target.value)}
                    placeholder={`Search ${activeSearchEngine.name} or type a URL`}
                    className="bg-transparent text-sm text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none flex-1 font-sans"
                    autoFocus
                  />
                </div>
              </form>

              <div className="w-full grid grid-cols-3 sm:grid-cols-6 gap-3 pt-2">
                {[
                  { name: 'Google', url: 'https://www.google.com', icon: Globe, color: 'text-[#6E7BFF]' },
                  { name: 'GitHub', url: 'https://github.com', icon: Code2, color: 'text-[#A78BFA]' },
                  { name: 'YouTube', url: 'https://www.youtube.com', icon: Search, color: 'text-[#F25F5C]' },
                  { name: 'Wikipedia', url: 'https://en.wikipedia.org', icon: Globe, color: 'text-[#F3F4F6]' },
                  { name: 'Rust Docs', url: 'https://doc.rust-lang.org', icon: Terminal, color: 'text-[#F5A524]' },
                  { name: 'ChatGPT', url: 'https://chatgpt.com', icon: Cpu, color: 'text-[#34D399]' },
                ].map((item) => (
                  <button
                    key={item.name}
                    type="button"
                    onClick={() => handleNavigate(undefined, item.url)}
                    className="flex flex-col items-center justify-center p-3 rounded-2xl hover:bg-[#14161B] transition group"
                  >
                    <div className="w-11 h-11 rounded-full bg-[#1C1F26] border border-white/[0.07] flex items-center justify-center mb-2 group-hover:border-[#6E7BFF]/40 transition">
                      <item.icon className={`w-5 h-5 ${item.color}`} />
                    </div>
                    <span className="text-xs text-[#9CA3AF] group-hover:text-[#F3F4F6] truncate max-w-full">{item.name}</span>
                  </button>
                ))}
              </div>

              <div className="w-full grid grid-cols-1 md:grid-cols-2 gap-4 mt-2">
                <div className="p-4 rounded-2xl bg-[#14161B] border border-white/[0.07] flex flex-col gap-2.5">
                  <div className="flex items-center justify-between">
                    <div className="flex items-center gap-2 text-xs font-semibold text-[#F3F4F6]">
                      <Bookmark className="w-3.5 h-3.5 text-[#6E7BFF]" />
                      Bookmarks ({bookmarksList.length})
                    </div>
                    <button
                      type="button"
                      onClick={() => handleNavigate(undefined, 'joren://bookmarks')}
                      className="text-[11px] text-[#6E7BFF] hover:underline"
                    >
                      Manage →
                    </button>
                  </div>
                  {bookmarksList.length === 0 ? (
                    <div className="text-center py-5 text-[#6B7280] text-xs">No bookmarks saved yet</div>
                  ) : (
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-1.5">
                      {bookmarksList.slice(0, 6).map((bm) => (
                        <div
                          key={bm.id}
                          onClick={() => handleNavigate(undefined, bm.url)}
                          className="flex items-center gap-2 p-2 rounded-xl bg-[#1C1F26]/60 hover:bg-[#1C1F26] cursor-pointer transition"
                        >
                          <Star className="w-3 h-3 text-[#6E7BFF] shrink-0" />
                          <div className="truncate flex-1">
                            <div className="text-xs text-[#F3F4F6] truncate">{bm.title}</div>
                            <div className="text-[10px] text-[#6B7280] truncate">{bm.url}</div>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                <div className="p-4 rounded-2xl bg-[#14161B] border border-white/[0.07] flex flex-col gap-2.5">
                  <div className="flex items-center justify-between">
                    <div className="flex items-center gap-2 text-xs font-semibold text-[#F3F4F6]">
                      <History className="w-3.5 h-3.5 text-[#9CA3AF]" />
                      Recent history ({historyList.length})
                    </div>
                    <button
                      type="button"
                      onClick={() => handleNavigate(undefined, 'joren://history')}
                      className="text-[11px] text-[#6E7BFF] hover:underline"
                    >
                      View all →
                    </button>
                  </div>
                  {historyList.length === 0 ? (
                    <div className="text-center py-5 text-[#6B7280] text-xs">No recent browsing history</div>
                  ) : (
                    <div className="flex flex-col gap-1">
                      {historyList.slice(0, 5).map((entry) => (
                        <div
                          key={entry.id}
                          onClick={() => handleNavigate(undefined, entry.url)}
                          className="flex items-center justify-between p-1.5 rounded-xl hover:bg-[#1C1F26] cursor-pointer transition"
                        >
                          <div className="flex items-center gap-2 truncate flex-1">
                            <Globe className="w-3.5 h-3.5 text-[#6B7280] shrink-0" />
                            <div className="truncate flex-1">
                              <div className="text-xs text-[#F3F4F6] truncate">{entry.title}</div>
                              <div className="text-[10px] text-[#6B7280] truncate">{entry.url}</div>
                            </div>
                          </div>
                          <span className="text-[10px] text-[#6B7280] shrink-0 ml-2">
                            {new Date(entry.last_visited_at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}
                          </span>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            </div>
          </div>
        ) : isHistoryPage ? (
          /* --- joren://history --- */
          <div className="w-full h-full overflow-y-auto p-8 flex flex-col items-center animate-fadeIn z-20 bg-[#0D0E11]">
            <div className="max-w-3xl w-full flex flex-col gap-5">
              <div className="flex items-center justify-between border-b border-white/[0.07] pb-4">
                <div className="flex items-center gap-2.5 text-base font-semibold text-[#F3F4F6]">
                  <History className="w-5 h-5 text-[#6E7BFF]" />
                  History ({historyList.length})
                </div>
                {confirmClearHistory ? (
                  <div className="flex items-center gap-1.5 text-xs">
                    <span className="text-[#F25F5C]">Clear all?</span>
                    <button
                      type="button"
                      onClick={async () => {
                        await browserController.clearHistory();
                        setConfirmClearHistory(false);
                        fetchHistory();
                        showToast('Browsing history cleared.', 'info');
                      }}
                      className="px-2.5 py-1 rounded-lg bg-[#F25F5C] hover:opacity-90 text-white font-medium transition"
                    >
                      Confirm
                    </button>
                    <button
                      type="button"
                      onClick={() => setConfirmClearHistory(false)}
                      className="px-2.5 py-1 rounded-lg bg-[#1C1F26] hover:bg-white/[0.1] text-[#9CA3AF] transition"
                    >
                      Cancel
                    </button>
                  </div>
                ) : (
                  <button
                    type="button"
                    onClick={() => setConfirmClearHistory(true)}
                    className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[#F25F5C]/12 hover:bg-[#F25F5C]/20 text-[#F25F5C] border border-[#F25F5C]/30 text-xs font-medium transition"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                    Clear history
                  </button>
                )}
              </div>

              {/* History Search */}
              <div className="relative flex items-center">
                <Search className="w-4 h-4 text-[#6B7280] absolute left-3" />
                <input
                  type="text"
                  value={historySearchQuery}
                  onChange={(e) => {
                    setHistorySearchQuery(e.target.value);
                    fetchHistory(e.target.value);
                  }}
                  placeholder="Search history by title or URL..."
                  className="w-full bg-[#1C1F26] border border-white/[0.08] rounded-xl pl-9 pr-3 py-2 text-xs text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF]/60"
                />
              </div>

              {/* History Items */}
              {historyList.length === 0 ? (
                <div className="text-center py-12 text-[#6B7280] text-xs">No matching history entries found.</div>
              ) : (
                <div className="flex flex-col gap-1.5">
                  {historyList.map((item) => (
                    <div
                      key={item.id}
                      className="flex items-center justify-between p-3 rounded-xl bg-[#14161B] border border-white/[0.07] hover:border-white/[0.14] group transition"
                    >
                      <div
                        onClick={() => handleNavigate(undefined, item.url)}
                        className="flex items-center gap-2.5 truncate flex-1 cursor-pointer"
                      >
                        <Globe className="w-4 h-4 text-[#6E7BFF] shrink-0" />
                        <div className="truncate flex-1">
                          <div className="text-xs text-[#F3F4F6] font-medium truncate group-hover:text-[#6E7BFF]">{item.title}</div>
                          <div className="text-[11px] text-[#6B7280] truncate">{item.url}</div>
                        </div>
                      </div>
                      <div className="flex items-center gap-3 shrink-0 ml-3">
                        <span className="text-[11px] font-mono text-[#6B7280]">
                          {new Date(item.last_visited_at).toLocaleDateString([], { month: 'short', day: 'numeric' })}{' '}
                          {new Date(item.last_visited_at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}
                        </span>
                        <button
                          onClick={async () => {
                            await browserController.deleteHistory(item.id);
                            fetchHistory(historySearchQuery);
                          }}
                          className="text-[#6B7280] hover:text-[#F25F5C] p-1 transition"
                          title="Remove from history"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>
        ) : isBookmarksPage ? (
          /* --- joren://bookmarks --- */
          <div className="w-full h-full overflow-y-auto p-8 flex flex-col items-center animate-fadeIn z-20 bg-[#0D0E11]">
            <div className="max-w-3xl w-full flex flex-col gap-5">
              <div className="flex items-center justify-between border-b border-white/[0.07] pb-4">
                <div className="flex items-center gap-2.5 text-base font-semibold text-[#F3F4F6]">
                  <Bookmark className="w-5 h-5 text-[#F5A524]" />
                  Bookmarks ({bookmarksList.length})
                </div>
                <button
                  onClick={() => setShowAddBookmarkModal(true)}
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[#6E7BFF] hover:bg-[#818CFF] text-white text-xs font-medium transition"
                >
                  <Plus className="w-3.5 h-3.5" />
                  Add bookmark
                </button>
              </div>

              {/* Bookmarks Search */}
              <div className="relative flex items-center">
                <Search className="w-4 h-4 text-[#6B7280] absolute left-3" />
                <input
                  type="text"
                  value={bookmarksSearchQuery}
                  onChange={(e) => {
                    setBookmarksSearchQuery(e.target.value);
                    fetchBookmarks(e.target.value);
                  }}
                  placeholder="Search bookmarks..."
                  className="w-full bg-[#1C1F26] border border-white/[0.08] rounded-xl pl-9 pr-3 py-2 text-xs text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF]/60"
                />
              </div>

              {/* Bookmarks List */}
              {bookmarksList.length === 0 ? (
                <div className="text-center py-12 text-[#6B7280] text-xs">No bookmarks saved yet.</div>
              ) : (
                <div className="flex flex-col gap-1.5">
                  {bookmarksList.map((bm) => (
                    <div
                      key={bm.id}
                      className="flex items-center justify-between p-3 rounded-xl bg-[#14161B] border border-white/[0.07] hover:border-white/[0.14] group transition"
                    >
                      <div
                        onClick={() => handleNavigate(undefined, bm.url)}
                        className="flex items-center gap-2.5 truncate flex-1 cursor-pointer"
                      >
                        <Bookmark className="w-4 h-4 text-[#F5A524] shrink-0" />
                        <div className="truncate flex-1">
                          <div className="text-xs text-[#F3F4F6] font-medium truncate group-hover:text-[#6E7BFF]">{bm.title}</div>
                          <div className="text-[11px] text-[#6B7280] truncate">{bm.url}</div>
                        </div>
                      </div>
                      <div className="flex items-center gap-2 shrink-0 ml-3">
                        <button
                          onClick={async () => {
                            await browserController.deleteBookmark(bm.id);
                            fetchBookmarks(bookmarksSearchQuery);
                          }}
                          className="text-[#6B7280] hover:text-[#F25F5C] p-1 transition"
                          title="Delete bookmark"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>
        ) : isDownloadsPage ? (
          /* --- joren://downloads --- */
          <div className="w-full h-full overflow-y-auto p-8 flex flex-col items-center animate-fadeIn z-20 bg-[#0D0E11]">
            <div className="max-w-3xl w-full flex flex-col gap-5">
              <div className="flex items-center justify-between border-b border-white/[0.07] pb-4">
                <div className="flex items-center gap-2.5 text-base font-semibold text-[#F3F4F6]">
                  <Download className="w-5 h-5 text-[#34D399]" />
                  Downloads ({downloadsList.length})
                </div>
                <div className="flex items-center gap-2">
                  <button
                    onClick={async () => {
                      await browserController.clearDownloads();
                      fetchDownloads();
                    }}
                    className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-[#1C1F26] hover:bg-white/[0.09] text-[#9CA3AF] hover:text-[#F3F4F6] border border-white/[0.08] text-xs font-medium transition"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                    Clear records
                  </button>
                </div>
              </div>

              {/* Downloads List */}
              {downloadsList.length === 0 ? (
                <div className="text-center py-12 text-[#6B7280] text-xs">No downloads recorded yet.</div>
              ) : (
                <div className="flex flex-col gap-2">
                  {downloadsList.map((dl) => (
                    <div
                      key={dl.id}
                      className="flex flex-col p-3.5 rounded-xl bg-[#14161B] border border-white/[0.07] hover:border-white/[0.14] gap-1.5 transition"
                    >
                      <div className="flex items-center justify-between">
                        <div className="flex items-center gap-2 truncate flex-1">
                          <FileText className="w-4 h-4 text-[#34D399] shrink-0" />
                          <span className="text-xs text-[#F3F4F6] font-medium truncate">{dl.filename}</span>
                        </div>
                        <span className={`text-[10px] px-2 py-0.5 rounded-full font-medium border ${
                          dl.status === 'COMPLETED'
                            ? 'bg-[#34D399]/12 text-[#34D399] border-[#34D399]/30'
                            : dl.status === 'DOWNLOADING'
                            ? 'bg-[#6E7BFF]/12 text-[#6E7BFF] border-[#6E7BFF]/30 animate-pulse'
                            : 'bg-[#F25F5C]/12 text-[#F25F5C] border-[#F25F5C]/30'
                        }`}>
                          {dl.status}
                        </span>
                      </div>

                      {dl.status === 'DOWNLOADING' && (
                        <div className="w-full bg-[#1C1F26] rounded-full h-1.5 overflow-hidden my-1">
                          <div
                            className="bg-[#6E7BFF] h-full transition-all duration-200"
                            style={{ width: `${Math.round(dl.progress * 100)}%` }}
                          />
                        </div>
                      )}

                      <div className="flex items-center justify-between text-[11px] font-mono text-[#6B7280] mt-1">
                        <span>{(dl.received_bytes / 1024).toFixed(1)} KB{dl.total_bytes ? ` / ${(dl.total_bytes / 1024).toFixed(1)} KB` : ''}</span>
                        <div className="flex items-center gap-3 font-sans">
                          {dl.status === 'COMPLETED' && (
                            <>
                              <button
                                onClick={() => browserController.openDownloadedFile(dl.id)}
                                className="text-[#34D399] hover:opacity-80 flex items-center gap-1"
                              >
                                <ExternalLink className="w-3 h-3" /> Open
                              </button>
                              <button
                                onClick={() => browserController.showDownloadInFolder(dl.id)}
                                className="text-[#9CA3AF] hover:text-[#F3F4F6] flex items-center gap-1"
                              >
                                <Folder className="w-3 h-3" /> Folder
                              </button>
                            </>
                          )}
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>
        ) : isSettingsPage ? (
          /* --- joren://settings --- */
          <div className="w-full h-full overflow-y-auto p-8 flex flex-col items-center animate-fadeIn z-20 bg-[#0D0E11]">
            <div className="max-w-2xl w-full flex flex-col gap-5">
              <div className="border-b border-white/[0.07] pb-4">
                <div className="flex items-center gap-2.5 text-base font-semibold text-[#F3F4F6]">
                  <Settings className="w-5 h-5 text-[#6E7BFF]" />
                  Browser settings
                </div>
                <div className="text-xs text-[#9CA3AF] mt-1">
                  Manage search engine preferences, browsing data, and startup options.
                </div>
              </div>

              {/* 1. Default Search Engine */}
              <div className="p-4 rounded-2xl bg-[#14161B] border border-white/[0.07] flex flex-col gap-3">
                <div className="font-semibold text-xs text-[#F3F4F6] flex items-center gap-2">
                  <Search className="w-4 h-4 text-[#6E7BFF]" />
                  Default search engine
                </div>
                <div className="text-xs text-[#9CA3AF]">
                  Select the search engine used for queries entered into the address bar or start page:
                </div>
                <div className="flex flex-col gap-2 mt-1">
                  {[
                    { id: 'google' as SearchEngineId, name: 'Google (Default)', desc: 'Fast, comprehensive global search engine', url: 'https://www.google.com' },
                    { id: 'duckduckgo' as SearchEngineId, name: 'DuckDuckGo', desc: 'Privacy-focused search engine with zero tracking', url: 'https://duckduckgo.com' },
                    { id: 'bing' as SearchEngineId, name: 'Microsoft Bing', desc: 'Microsoft web search with rich media integration', url: 'https://www.bing.com' },
                  ].map((engine) => (
                    <label
                      key={engine.id}
                      onClick={() => handleSetSearchEngine(engine.id)}
                      className={`flex items-start gap-3 p-3 rounded-xl border cursor-pointer transition ${
                        activeEngineId === engine.id
                          ? 'bg-[#6E7BFF]/12 border-[#6E7BFF]/40 text-[#F3F4F6]'
                          : 'bg-[#1C1F26]/50 border-white/[0.06] text-[#9CA3AF] hover:border-white/[0.14]'
                      }`}
                    >
                      <input
                        type="radio"
                        name="search_engine"
                        checked={activeEngineId === engine.id}
                        onChange={() => handleSetSearchEngine(engine.id)}
                        className="mt-0.5 accent-[#6E7BFF]"
                      />
                      <div className="flex flex-col gap-0.5">
                        <span className="font-medium text-xs text-[#F3F4F6]">{engine.name}</span>
                        <span className="text-[11px] text-[#9CA3AF]">{engine.desc}</span>
                      </div>
                    </label>
                  ))}
                </div>
              </div>

              {/* 2. Browsing Data */}
              <div className="p-4 rounded-2xl bg-[#14161B] border border-white/[0.07] flex flex-col gap-3">
                <div className="font-semibold text-xs text-[#F3F4F6] flex items-center gap-2">
                  <Trash2 className="w-4 h-4 text-[#F25F5C]" />
                  Browsing data & storage
                </div>
                <div className="text-xs text-[#9CA3AF]">
                  Clear local session data, history records, and browser downloads:
                </div>
                <div className="flex items-center gap-2.5 mt-1">
                  <button
                    onClick={async () => {
                      await browserController.clearHistory();
                      fetchHistory();
                      showToast('Browsing history cleared.', 'info');
                    }}
                    className="px-3 py-1.5 rounded-xl bg-[#1C1F26] hover:bg-white/[0.09] text-[#F3F4F6] border border-white/[0.08] text-xs font-medium transition"
                  >
                    Clear history
                  </button>
                  <button
                    onClick={async () => {
                      await browserController.clearDownloads();
                      fetchDownloads();
                      showToast('Download records cleared.', 'info');
                    }}
                    className="px-3 py-1.5 rounded-xl bg-[#1C1F26] hover:bg-white/[0.09] text-[#F3F4F6] border border-white/[0.08] text-xs font-medium transition"
                  >
                    Clear downloads
                  </button>
                </div>
              </div>

              {/* 3. About Browser */}
              <div className="p-4 rounded-2xl bg-[#14161B] border border-white/[0.07] flex flex-col gap-1.5 text-xs text-[#9CA3AF]">
                <div className="font-semibold text-[#F3F4F6]">About Joren Browser</div>
                <div>Engine: Chromium Embedded Framework (CEF 156) + Joren Core</div>
                <div>Isolation: Active profile directory ({activeProfileName})</div>
              </div>
            </div>
          </div>
        ) : isProfilesPage ? (
          /* --- joren://profiles --- */
          <div className="w-full h-full overflow-y-auto p-8 flex flex-col items-center animate-fadeIn z-20 bg-[#0D0E11]">
            <div className="max-w-3xl w-full flex flex-col gap-5">
              <div className="flex items-center justify-between border-b border-white/[0.07] pb-4">
                <div className="flex items-center gap-2.5 text-base font-semibold text-[#F3F4F6]">
                  <Users className="w-5 h-5 text-[#6E7BFF]" />
                  Profiles ({profilesList.length})
                </div>
                <button
                  type="button"
                  onClick={fetchProfiles}
                  className="px-3 py-1.5 rounded-lg bg-[#1C1F26] hover:bg-white/[0.09] text-[#F3F4F6] border border-white/[0.08] text-xs font-medium transition"
                >
                  Refresh
                </button>
              </div>

              <form
                onSubmit={async (e) => {
                  e.preventDefault();
                  const name = newProfileName.trim();
                  if (!name) return;
                  try {
                    await browserController.createProfile(name, 'USER');
                    setNewProfileName('');
                    await fetchProfiles();
                    showToast(`Profile "${name}" created.`, 'success');
                  } catch (err: any) {
                    showToast(`Failed to create profile: ${err?.message || err}`, 'error');
                  }
                }}
                className="flex items-center gap-2"
              >
                <input
                  type="text"
                  value={newProfileName}
                  onChange={(e) => setNewProfileName(e.target.value)}
                  placeholder="New profile name (e.g. Work, Research)..."
                  className="flex-1 bg-[#1C1F26] border border-white/[0.08] rounded-xl px-3 py-2 text-xs text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF]/60"
                />
                <button
                  type="submit"
                  disabled={!newProfileName.trim()}
                  className="px-4 py-2 rounded-xl bg-[#6E7BFF] hover:bg-[#818CFF] text-white font-medium text-xs transition disabled:opacity-40 flex items-center gap-1.5"
                >
                  <Plus className="w-3.5 h-3.5" />
                  Create profile
                </button>
              </form>

              {isFetchingProfiles && profilesList.length === 0 ? (
                <div className="text-center py-10 text-[#6B7280] text-xs">Loading profiles...</div>
              ) : profilesList.length === 0 ? (
                <div className="text-center py-10 text-[#6B7280] text-xs">No profiles found.</div>
              ) : (
                <div className="flex flex-col gap-2">
                  {profilesList.map((profile) => (
                    <div
                      key={profile.id}
                      className={`p-3.5 rounded-xl border flex items-center justify-between gap-3 transition ${
                        profile.is_active
                          ? 'bg-[#6E7BFF]/10 border-[#6E7BFF]/40'
                          : 'bg-[#14161B] border-white/[0.07] hover:border-white/[0.14]'
                      }`}
                    >
                      <div className="flex items-center gap-3 min-w-0">
                        <div className="w-9 h-9 rounded-full bg-[#6E7BFF]/12 border border-[#6E7BFF]/25 flex items-center justify-center shrink-0">
                          <User className="w-4 h-4 text-[#6E7BFF]" />
                        </div>
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <span className="text-xs font-semibold text-[#F3F4F6] truncate">{profile.name}</span>
                            <span className="text-[10px] px-1.5 py-0.5 rounded-md bg-[#1C1F26] text-[#9CA3AF]">
                              {profile.profile_type}
                            </span>
                            {profile.is_active && (
                              <span className="text-[10px] px-2 py-0.5 rounded-full bg-[#34D399]/12 text-[#34D399] border border-[#34D399]/30 font-medium">
                                Active
                              </span>
                            )}
                          </div>
                          <div className="text-[10px] font-mono text-[#6B7280] truncate mt-0.5">{profile.user_data_dir}</div>
                        </div>
                      </div>
                      <div className="flex items-center gap-2 shrink-0">
                        {!profile.is_active && (
                          <button
                            type="button"
                            onClick={async () => {
                              try {
                                await browserController.switchProfile(profile.id);
                                await fetchProfiles();
                                showToast(`Switched to profile "${profile.name}".`, 'info');
                              } catch (err: any) {
                                showToast(`Failed to switch profile: ${err?.message || err}`, 'error');
                              }
                            }}
                            className="px-3 py-1 rounded-lg bg-[#6E7BFF]/15 hover:bg-[#6E7BFF]/25 text-[#F3F4F6] border border-[#6E7BFF]/35 text-[11px] font-medium transition"
                          >
                            Switch
                          </button>
                        )}
                        {!profile.is_default && (
                          <button
                            type="button"
                            onClick={async () => {
                              try {
                                await browserController.deleteProfile(profile.id);
                                await fetchProfiles();
                                showToast(`Deleted profile "${profile.name}".`, 'info');
                              } catch (err: any) {
                                showToast(`Failed to delete profile: ${err?.message || err}`, 'error');
                              }
                            }}
                            className="p-1.5 rounded-lg text-[#6B7280] hover:text-[#F25F5C] hover:bg-[#F25F5C]/12 transition"
                            title="Delete profile"
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        )}
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>
        ) : isPrivacyPage ? (
          /* --- joren://privacy --- */
          <div className="w-full h-full overflow-y-auto p-8 flex flex-col items-center animate-fadeIn z-20 bg-[#0D0E11]">
            <div className="max-w-3xl w-full flex flex-col gap-5">
              <div className="flex items-center justify-between border-b border-white/[0.07] pb-4">
                <div className="flex items-center gap-2.5 text-base font-semibold text-[#F3F4F6]">
                  <ShieldCheck className="w-5 h-5 text-[#34D399]" />
                  Privacy &amp; content blocking
                </div>
                <button
                  type="button"
                  onClick={() => fetchPrivacyStatus(activeTab?.id)}
                  className="px-3 py-1.5 rounded-lg bg-[#1C1F26] hover:bg-white/[0.09] text-[#F3F4F6] border border-white/[0.08] text-xs font-medium transition"
                >
                  Refresh
                </button>
              </div>

              {!privacyStatus ? (
                <div className="text-center py-10 text-[#6B7280] text-xs">Loading privacy status...</div>
              ) : (
                <>
                  <div className="p-4 rounded-2xl bg-[#14161B] border border-white/[0.07] flex items-center justify-between gap-4">
                    <div>
                      <div className="text-xs font-semibold text-[#F3F4F6]">Shields &amp; tracker protection</div>
                      <div className="text-xs text-[#9CA3AF] mt-0.5">
                        Blocks ads, known trackers, and sends privacy preference signals (DNT / GPC).
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={async () => {
                        try {
                          const next = !privacyStatus.enabled;
                          await browserController.togglePrivacyProtection(next);
                          await fetchPrivacyStatus(activeTab?.id);
                          showToast(`Privacy protection ${next ? 'enabled' : 'disabled'}.`, 'info');
                        } catch (err: any) {
                          showToast(`Failed to update privacy setting: ${err?.message || err}`, 'error');
                        }
                      }}
                      className={`px-4 py-1.5 rounded-full text-xs font-medium transition shrink-0 border ${
                        privacyStatus.enabled
                          ? 'bg-[#34D399]/15 text-[#34D399] border-[#34D399]/35'
                          : 'bg-[#1C1F26] text-[#9CA3AF] border-white/[0.08]'
                      }`}
                    >
                      {privacyStatus.enabled ? 'On' : 'Off'}
                    </button>
                  </div>

                  <div className="grid grid-cols-2 sm:grid-cols-4 gap-3 text-xs">
                    <div className="p-3.5 rounded-xl bg-[#14161B] border border-white/[0.07]">
                      <div className="text-[11px] text-[#9CA3AF]">Rules loaded</div>
                      <div className="text-base font-semibold text-[#F3F4F6] mt-1 font-mono">{privacyStatus.total_rules_loaded}</div>
                    </div>
                    <div className="p-3.5 rounded-xl bg-[#14161B] border border-white/[0.07]">
                      <div className="text-[11px] text-[#9CA3AF]">Block ads</div>
                      <div className={`text-sm font-semibold mt-1 ${privacyStatus.block_ads ? 'text-[#34D399]' : 'text-[#6B7280]'}`}>
                        {privacyStatus.block_ads ? 'On' : 'Off'}
                      </div>
                    </div>
                    <div className="p-3.5 rounded-xl bg-[#14161B] border border-white/[0.07]">
                      <div className="text-[11px] text-[#9CA3AF]">Block trackers</div>
                      <div className={`text-sm font-semibold mt-1 ${privacyStatus.block_trackers ? 'text-[#34D399]' : 'text-[#6B7280]'}`}>
                        {privacyStatus.block_trackers ? 'On' : 'Off'}
                      </div>
                    </div>
                    <div className="p-3.5 rounded-xl bg-[#14161B] border border-white/[0.07]">
                      <div className="text-[11px] text-[#9CA3AF]">DNT / GPC</div>
                      <div className="text-sm font-semibold text-[#F3F4F6] mt-1 font-mono">
                        {privacyStatus.send_dnt ? 'DNT' : '—'} / {privacyStatus.send_gpc ? 'GPC' : '—'}
                      </div>
                    </div>
                  </div>

                  {privacyStatus.tab_stats && (
                    <div className="p-4 rounded-2xl bg-[#14161B] border border-white/[0.07] space-y-2 text-xs">
                      <div className="font-semibold text-[#F3F4F6]">Current tab stats</div>
                      <div className="text-[11px] font-mono text-[#9CA3AF]">Origin: {privacyStatus.tab_stats.current_origin || 'N/A'}</div>
                      <div className="flex items-center gap-4 text-xs text-[#9CA3AF]">
                        <span>Blocked total: <strong className="text-[#34D399] font-mono">{privacyStatus.tab_stats.blocked_total}</strong></span>
                        <span>Ads: <strong className="text-[#6E7BFF] font-mono">{privacyStatus.tab_stats.blocked_ads}</strong></span>
                        <span>Trackers: <strong className="text-[#F5A524] font-mono">{privacyStatus.tab_stats.blocked_trackers}</strong></span>
                      </div>
                    </div>
                  )}

                  <div className="p-4 rounded-2xl bg-[#14161B] border border-white/[0.07] space-y-3 text-xs">
                    <div className="font-semibold text-[#F3F4F6]">
                      Allowlisted domains ({privacyStatus.allowlisted_domains.length})
                    </div>
                    <form
                      onSubmit={async (e) => {
                        e.preventDefault();
                        const domain = newAllowlistDomain.trim();
                        if (!domain) return;
                        try {
                          await browserController.allowlistDomain(domain);
                          setNewAllowlistDomain('');
                          await fetchPrivacyStatus(activeTab?.id);
                          showToast(`Allowlisted "${domain}".`, 'success');
                        } catch (err: any) {
                          showToast(`Failed to allowlist domain: ${err?.message || err}`, 'error');
                        }
                      }}
                      className="flex items-center gap-2"
                    >
                      <input
                        type="text"
                        value={newAllowlistDomain}
                        onChange={(e) => setNewAllowlistDomain(e.target.value)}
                        placeholder="example.com"
                        className="flex-1 bg-[#1C1F26] border border-white/[0.08] rounded-xl px-3 py-1.5 text-xs text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF]/60"
                      />
                      <button
                        type="submit"
                        disabled={!newAllowlistDomain.trim()}
                        className="px-3.5 py-1.5 rounded-xl bg-[#6E7BFF] hover:bg-[#818CFF] text-white font-medium transition disabled:opacity-40"
                      >
                        Add
                      </button>
                    </form>
                    {privacyStatus.allowlisted_domains.length === 0 ? (
                      <div className="text-[11px] text-[#6B7280]">No domains allowlisted.</div>
                    ) : (
                      <div className="flex flex-wrap gap-2">
                        {privacyStatus.allowlisted_domains.map((domain) => (
                          <span
                            key={domain}
                            className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-[#1C1F26] border border-white/[0.07] text-[11px] font-mono text-[#F3F4F6]"
                          >
                            <span>{domain}</span>
                            <button
                              type="button"
                              onClick={async () => {
                                try {
                                  await browserController.removeAllowlistDomain(domain);
                                  await fetchPrivacyStatus(activeTab?.id);
                                  showToast(`Removed "${domain}" from allowlist.`, 'info');
                                } catch (err: any) {
                                  showToast(`Failed to remove domain: ${err?.message || err}`, 'error');
                                }
                              }}
                              className="text-[#6B7280] hover:text-[#F25F5C] transition"
                              title="Remove from allowlist"
                            >
                              <X className="w-3 h-3" />
                            </button>
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                </>
              )}
            </div>
          </div>
        ) : null}

        {/* Floating Find in Page HUD */}
        {showFindHud && (
          <div className="absolute top-2 right-4 z-40 bg-[#14161B]/98 border border-white/[0.1] backdrop-blur-xl shadow-[0_16px_40px_rgba(0,0,0,0.5)] rounded-xl p-1.5 flex items-center gap-1.5 text-xs animate-fadeIn text-[#F3F4F6]">
            <div className="flex items-center gap-1.5 px-2.5 py-1 bg-[#1C1F26] border border-white/[0.08] rounded-lg">
              <Search className="w-3.5 h-3.5 text-[#6E7BFF]" />
              <input
                ref={findInputRef}
                type="text"
                value={findQuery}
                onChange={(e) => setFindQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    handleFind(!e.shiftKey);
                  } else if (e.key === 'Escape') {
                    e.preventDefault();
                    handleCloseFind();
                  }
                }}
                placeholder="Find in page..."
                className="bg-transparent border-none text-xs text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none w-44"
              />
              {findResult && findQuery && (
                <span className={`text-[10px] font-mono px-1.5 py-0.5 rounded font-medium ${
                  findResult.match_found
                    ? 'bg-[#6E7BFF]/15 text-[#6E7BFF]'
                    : 'bg-[#F25F5C]/15 text-[#F25F5C]'
                }`}>
                  {findResult.match_found ? `${findResult.active_match_ordinal}/${findResult.matches_count}` : '0/0'}
                </span>
              )}
            </div>

            <button
              onClick={() => handleFind(false)}
              title="Previous match (Shift+Enter)"
              disabled={!findQuery}
              className="p-1 rounded-lg hover:bg-[#1C1F26] text-[#9CA3AF] hover:text-[#F3F4F6] disabled:opacity-30 transition"
            >
              <ChevronUp className="w-4 h-4" />
            </button>
            <button
              onClick={() => handleFind(true)}
              title="Next match (Enter)"
              disabled={!findQuery}
              className="p-1 rounded-lg hover:bg-[#1C1F26] text-[#9CA3AF] hover:text-[#F3F4F6] disabled:opacity-30 transition"
            >
              <ChevronDown className="w-4 h-4" />
            </button>
            <button
              onClick={() => setFindCaseSensitive(!findCaseSensitive)}
              title="Match case"
              className={`px-1.5 py-0.5 rounded-md text-[10px] font-mono font-semibold border transition ${
                findCaseSensitive ? 'bg-[#6E7BFF]/15 border-[#6E7BFF]/40 text-[#6E7BFF]' : 'bg-[#1C1F26] border-transparent text-[#9CA3AF] hover:text-[#F3F4F6]'
              }`}
            >
              Aa
            </button>
            <button
              onClick={handleCloseFind}
              title="Close (Escape)"
              className="p-1 rounded-lg hover:bg-[#F25F5C]/15 hover:text-[#F25F5C] text-[#9CA3AF] transition"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        )}

        {/* Save Toast */}
        {saveStatusToast && (
          <div className="absolute top-3 left-1/2 transform -translate-x-1/2 z-50 bg-[#14161B] border border-white/[0.1] text-[#F3F4F6] px-4 py-2 rounded-xl shadow-[0_12px_32px_rgba(0,0,0,0.45)] backdrop-blur-md text-xs flex items-center gap-2 animate-fadeIn">
            <CheckCircle2 className="w-4 h-4 text-[#34D399]" />
            <span>{saveStatusToast}</span>
          </div>
        )}

        {/* Reader Mode Surface */}
        {activeTab?.is_reader_mode && !isInternalPage && (
          <div className={`absolute inset-0 z-30 overflow-y-auto flex flex-col transition-colors duration-200 ${
            readerTheme === 'light'
              ? 'bg-white text-slate-900'
              : readerTheme === 'sepia'
              ? 'bg-[#f4ecd8] text-[#5b4636]'
              : readerTheme === 'onyx'
              ? 'bg-[#090A0D] text-[#E5E7EB]'
              : 'bg-[#0D0E11] text-[#F3F4F6]'
          }`}>
            <div className={`sticky top-0 z-10 px-6 py-2.5 border-b backdrop-blur-md flex items-center justify-between ${
              readerTheme === 'light' || readerTheme === 'sepia' ? 'border-black/10 bg-white/80' : 'border-white/[0.07] bg-[#14161B]/90'
            }`}>
              <span className="font-semibold text-xs">Reader Mode</span>
              <button
                onClick={() => handleToggleReaderMode(activeTab?.id)}
                className={`px-3 py-1 rounded-lg text-xs font-medium transition ${
                  readerTheme === 'light' || readerTheme === 'sepia'
                    ? 'bg-slate-900/10 hover:bg-slate-900/20 text-slate-900'
                    : 'bg-[#1C1F26] hover:bg-white/[0.1] text-[#F3F4F6] border border-white/[0.07]'
                }`}
              >
                Exit
              </button>
            </div>
            <div className="max-w-2xl mx-auto px-6 py-10">
              <h1 className="text-2xl font-semibold tracking-tight mb-4">{readerDocs[activeTab?.id || '']?.title}</h1>
              <div
                dangerouslySetInnerHTML={{
                  __html: sanitizeReaderHtml(readerDocs[activeTab?.id || '']?.content_html || ''),
                }}
                className={`prose max-w-none text-sm leading-relaxed ${
                  readerTheme === 'light' || readerTheme === 'sepia' ? 'prose-slate' : 'prose-invert'
                }`}
              />
            </div>
          </div>
        )}
      </div>

      {/* Add Bookmark Modal */}
      {showAddBookmarkModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#0D0E11]/80 backdrop-blur-sm animate-fadeIn">
          <div className="bg-[#14161B] border border-white/[0.1] rounded-2xl p-5 max-w-md w-full mx-4 shadow-[0_24px_64px_rgba(0,0,0,0.6)] flex flex-col gap-4 text-xs">
            <div className="flex items-center justify-between">
              <span className="font-semibold text-sm text-[#F3F4F6] flex items-center gap-2">
                <Bookmark className="w-4 h-4 text-[#F5A524]" /> Add bookmark
              </span>
              <button onClick={() => setShowAddBookmarkModal(false)} className="text-[#6B7280] hover:text-[#F3F4F6]">
                <X className="w-4 h-4" />
              </button>
            </div>
            <div className="flex flex-col gap-3">
              <div>
                <label className="text-[#9CA3AF] text-[11px] block mb-1">Title</label>
                <input
                  type="text"
                  value={newBookmarkTitle}
                  onChange={(e) => setNewBookmarkTitle(e.target.value)}
                  placeholder="Bookmark title..."
                  className="w-full bg-[#1C1F26] border border-white/[0.08] rounded-xl px-3 py-2 text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF]/60"
                />
              </div>
              <div>
                <label className="text-[#9CA3AF] text-[11px] block mb-1">URL</label>
                <input
                  type="text"
                  value={newBookmarkUrl}
                  onChange={(e) => setNewBookmarkUrl(e.target.value)}
                  placeholder="https://..."
                  className="w-full bg-[#1C1F26] border border-white/[0.08] rounded-xl px-3 py-2 text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none focus:border-[#6E7BFF]/60"
                />
              </div>
            </div>
            <div className="flex items-center justify-end gap-2 mt-2">
              <button
                onClick={() => setShowAddBookmarkModal(false)}
                className="px-3.5 py-1.5 rounded-xl bg-[#1C1F26] hover:bg-white/[0.09] text-[#9CA3AF] hover:text-[#F3F4F6] font-medium"
              >
                Cancel
              </button>
              <button
                onClick={async () => {
                  if (newBookmarkUrl.trim()) {
                    await browserController.addBookmark(newBookmarkTitle.trim() || newBookmarkUrl.trim(), newBookmarkUrl.trim());
                    setShowAddBookmarkModal(false);
                    setNewBookmarkTitle('');
                    setNewBookmarkUrl('');
                    fetchBookmarks();
                  }
                }}
                className="px-4 py-1.5 rounded-xl bg-[#6E7BFF] hover:bg-[#818CFF] text-white font-medium"
              >
                Save
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Tab Context Menu */}
      {contextMenu && (
        <div
          ref={contextMenuRef}
          className="fixed z-50 bg-[#14161B]/98 border border-white/[0.08] rounded-xl py-1.5 shadow-[0_16px_40px_rgba(0,0,0,0.55)] backdrop-blur-xl text-xs text-[#F3F4F6] min-w-[200px]"
          style={{ top: contextMenu.y, left: contextMenu.x }}
          onClick={(e) => e.stopPropagation()}
        >
          <button
            onClick={() => { handleCreateNewTab('joren://newtab'); setContextMenu(null); }}
            className="w-full text-left px-3 py-1.5 hover:bg-[#1C1F26] flex items-center justify-between"
          >
            <span>New tab</span>
            <span className="text-[#6B7280] font-mono text-[10px]">Ctrl+T</span>
          </button>
          <button
            onClick={() => { browserController.reload(); setContextMenu(null); }}
            className="w-full text-left px-3 py-1.5 hover:bg-[#1C1F26] flex items-center justify-between"
          >
            <span>Reload</span>
            <span className="text-[#6B7280] font-mono text-[10px]">Ctrl+R</span>
          </button>
          <button
            onClick={() => { handleDuplicateTab(contextMenu.tabId); setContextMenu(null); }}
            className="w-full text-left px-3 py-1.5 hover:bg-[#1C1F26]"
          >
            Duplicate tab
          </button>
          <button
            onClick={() => { handleTogglePinTab(contextMenu.tabId); setContextMenu(null); }}
            className="w-full text-left px-3 py-1.5 hover:bg-[#1C1F26]"
          >
            {browserState.tabs.find((t) => t.id === contextMenu.tabId)?.is_pinned ? 'Unpin tab' : 'Pin tab'}
          </button>
          <div className="h-px bg-white/[0.07] my-1" />
          <button
            onClick={() => {
              const tab = browserState.tabs.find((t) => t.id === contextMenu.tabId);
              if (tab?.url) navigator.clipboard.writeText(tab.url);
              setContextMenu(null);
            }}
            className="w-full text-left px-3 py-1.5 hover:bg-[#1C1F26]"
          >
            Copy tab URL
          </button>
          <div className="h-px bg-white/[0.07] my-1" />
          <button
            onClick={() => { handleCloseTab(undefined, contextMenu.tabId); setContextMenu(null); }}
            className="w-full text-left px-3 py-1.5 hover:bg-[#F25F5C]/12 hover:text-[#F25F5C] flex items-center justify-between"
          >
            <span>Close tab</span>
            <span className="text-[#6B7280] font-mono text-[10px]">Ctrl+W</span>
          </button>
          <button
            onClick={() => { handleCloseOtherTabs(contextMenu.tabId); setContextMenu(null); }}
            className="w-full text-left px-3 py-1.5 hover:bg-[#F25F5C]/12 hover:text-[#F25F5C]"
          >
            Close other tabs
          </button>
          <button
            onClick={() => { handleCloseTabsToRight(contextMenu.tabId); setContextMenu(null); }}
            className="w-full text-left px-3 py-1.5 hover:bg-[#F25F5C]/12 hover:text-[#F25F5C]"
          >
            Close tabs to right
          </button>
        </div>
      )}
    </div>
  );
};
