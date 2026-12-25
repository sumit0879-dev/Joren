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

  // --- Keyboard Shortcuts Matrix Dispatcher ---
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
    <div className="flex flex-col h-full w-full bg-[#202124] text-slate-100 select-none overflow-hidden font-sans">
      {/* ========================================================================= */}
      {/* 1. CHROME TAB STRIP                                                       */}
      {/* ========================================================================= */}
      <div className="h-[38px] bg-[#131720] flex items-end px-2 pt-1.5 gap-1 shrink-0 z-30 relative border-b border-white/[0.04]">
        {/* Tab Search Dropdown Trigger */}
        <div className="relative mb-1 shrink-0" ref={tabSearchRef}>
          <button
            type="button"
            onClick={() => setIsTabSearchOpen((p) => !p)}
            className="w-7 h-7 rounded-full flex items-center justify-center text-slate-400 hover:text-slate-100 hover:bg-white/[0.08] transition"
            title="Search Tabs"
            aria-label="Search Tabs"
          >
            <ChevronDown className="w-3.5 h-3.5" />
          </button>
          {isTabSearchOpen && (
            <div className="absolute top-9 left-0 w-72 max-h-80 overflow-y-auto rounded-2xl bg-[#202124]/98 backdrop-blur-2xl border border-white/12 shadow-2xl p-2 z-50 flex flex-col gap-1">
              <div className="px-2 py-1 text-[11px] font-semibold text-slate-400 border-b border-white/10">
                Open Tabs ({browserState.tabs.length})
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
                      ? 'bg-blue-500/20 text-blue-200'
                      : 'hover:bg-white/[0.06] text-slate-300'
                  }`}
                >
                  <Globe className="w-3.5 h-3.5 shrink-0 text-slate-400" />
                  <div className="min-w-0 flex-1">
                    <div className="truncate font-medium">{t.title || 'New Tab'}</div>
                    <div className="truncate text-[10px] text-slate-500">{t.url}</div>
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
                    ? 'bg-[#202124] text-white rounded-t-xl z-10 shadow-[0_-1px_6px_rgba(0,0,0,0.35)] border-t border-x border-white/[0.08]'
                    : 'bg-transparent text-slate-400 hover:text-slate-200 hover:bg-white/[0.06] rounded-t-lg mb-0.5 h-[28px]'
                }`}
                title={tab.title || tab.url}
              >
                {grp && (
                  <span
                    className="w-1.5 h-3.5 rounded-full shrink-0"
                    style={{ backgroundColor: grp.color || '#60a5fa' }}
                  />
                )}
                {tab.is_loading ? (
                  <Loader2 className="w-3.5 h-3.5 text-blue-400 animate-spin shrink-0" />
                ) : tab.favicon ? (
                  <img src={tab.favicon} alt="" className="w-3.5 h-3.5 rounded-sm shrink-0 object-contain" />
                ) : (
                  <Globe className={`w-3.5 h-3.5 shrink-0 ${isActive ? 'text-blue-400' : 'text-slate-500'}`} />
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
                    className={`rounded-full p-0.5 text-slate-400 hover:text-white hover:bg-white/15 transition shrink-0 ${
                      isActive ? 'opacity-80 hover:opacity-100' : 'opacity-0 group-hover:opacity-100'
                    }`}
                    title="Close Tab (Ctrl+W)"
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
            className="w-7 h-7 mb-0.5 ml-1 rounded-full flex items-center justify-center text-slate-300 hover:text-white hover:bg-white/[0.1] transition shrink-0"
            title="New Tab (Ctrl+T)"
            aria-label="New Tab"
          >
            <Plus className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* ========================================================================= */}
      {/* 2. CHROME NAVIGATION & PILL OMNIBOX TOOLBAR                               */}
      {/* ========================================================================= */}
      <div className="h-[44px] bg-[#202124] border-b border-white/[0.06] px-2.5 flex items-center gap-1.5 shrink-0 z-30">
        <div className="flex items-center gap-0.5 shrink-0">
          <button
            type="button"
            onClick={() => browserController.goBack()}
            disabled={!canGoBack}
            className={`w-8 h-8 rounded-full flex items-center justify-center transition ${
              canGoBack
                ? 'text-slate-200 hover:bg-white/[0.1] active:bg-white/[0.16] cursor-pointer'
                : 'text-slate-600 opacity-45 cursor-not-allowed'
            }`}
            title="Click to go back (Alt+Left)"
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
                ? 'text-slate-200 hover:bg-white/[0.1] active:bg-white/[0.16] cursor-pointer'
                : 'text-slate-600 opacity-45 cursor-not-allowed'
            }`}
            title="Click to go forward (Alt+Right)"
            aria-label="Forward"
          >
            <ArrowRight className="w-4 h-4" />
          </button>
          <button
            type="button"
            onClick={() => browserController.reload()}
            className="w-8 h-8 rounded-full flex items-center justify-center text-slate-200 hover:bg-white/[0.1] active:bg-white/[0.16] transition cursor-pointer"
            title={isLoading ? 'Reload / Stop (Ctrl+R)' : 'Reload this page (Ctrl+R / F5)'}
            aria-label="Reload"
          >
            <RotateCw className={`w-4 h-4 ${isLoading ? 'animate-spin text-blue-400' : ''}`} />
          </button>
          <button
            type="button"
            onClick={() => handleNavigate(undefined, 'joren://newtab')}
            className="w-8 h-8 rounded-full flex items-center justify-center text-slate-300 hover:text-white hover:bg-white/[0.1] transition cursor-pointer"
            title="Open Home / New Tab"
            aria-label="Home"
          >
            <Home className="w-4 h-4" />
          </button>
        </div>

        {/* Chrome Pill Omnibox */}
        <form onSubmit={handleNavigate} className="flex-1 min-w-[200px] flex items-center">
          <div className="w-full h-[32px] flex items-center bg-[#121620] hover:bg-[#161b28] border border-white/[0.08] focus-within:border-blue-400/75 focus-within:bg-[#0d111a] focus-within:ring-2 focus-within:ring-blue-500/20 rounded-full px-3 transition">
            <button
              type="button"
              onClick={handleSecurityMenu}
              className="w-6 h-6 -ml-1 mr-1.5 rounded-full hover:bg-white/[0.08] flex items-center justify-center shrink-0 transition"
              title="View site information & privacy"
              aria-label="Site Security"
            >
              {activeTab?.url?.startsWith('https://') ? (
                <Lock className="w-3.5 h-3.5 text-emerald-400" />
              ) : isInternalPage ? (
                <Search className="w-3.5 h-3.5 text-blue-400" />
              ) : (
                <Shield className="w-3.5 h-3.5 text-amber-400" />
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
              className="w-full bg-transparent text-[13px] text-slate-100 placeholder-slate-400 focus:outline-none font-sans"
              spellCheck={false}
            />

            {activeTab && activeTab.zoom_level && Math.abs(activeTab.zoom_level - 1.0) > 0.02 && (
              <button
                type="button"
                onClick={handleZoomReset}
                className="px-2 py-0.5 rounded-full bg-white/10 hover:bg-white/20 text-[11px] text-slate-200 font-medium mr-1 shrink-0"
                title="Reset zoom (Ctrl+0)"
              >
                {Math.round(activeTab.zoom_level * 100)}%
              </button>
            )}

            <button
              type="button"
              onClick={handleToggleBookmarkActiveTab}
              className={`w-6 h-6 -mr-1 rounded-full flex items-center justify-center transition shrink-0 hover:bg-white/[0.1] ${
                isActiveTabBookmarked ? 'text-blue-400' : 'text-slate-400 hover:text-slate-200'
              }`}
              title={isActiveTabBookmarked ? 'Edit / Remove bookmark' : 'Bookmark this tab (Ctrl+D)'}
              aria-label="Bookmark"
            >
              <Star className={`w-3.5 h-3.5 ${isActiveTabBookmarked ? 'fill-current' : ''}`} />
            </button>
          </div>
        </form>

        {/* Right: Chrome Actions & 3-Dot Menu */}
        <div className="flex items-center gap-0.5 shrink-0 relative">
          {!isInternalPage && (
            <button
              type="button"
              onClick={() => handleToggleReaderMode(activeTab?.id)}
              className={`w-8 h-8 rounded-full flex items-center justify-center transition cursor-pointer ${
                activeTab?.is_reader_mode
                  ? 'bg-blue-500/20 text-blue-300'
                  : 'text-slate-300 hover:text-white hover:bg-white/[0.1]'
              }`}
              title="Toggle Reader View"
              aria-label="Reader Mode"
            >
              <BookOpen className="w-4 h-4" />
            </button>
          )}

          <button
            ref={downloadsBtnRef}
            type="button"
            onClick={handleDownloadsMenu}
            className="relative w-8 h-8 rounded-full flex items-center justify-center text-slate-300 hover:text-white hover:bg-white/[0.1] transition cursor-pointer"
            title="Downloads (Ctrl+J)"
            aria-label="Downloads"
          >
            <Download className="w-4 h-4" />
            {activeDownloadsCount > 0 && (
              <span className="absolute top-1.5 right-1.5 w-2 h-2 bg-blue-400 rounded-full animate-pulse" />
            )}
          </button>

          <button
            type="button"
            onClick={handleHistoryMenu}
            className="w-8 h-8 rounded-full flex items-center justify-center text-slate-300 hover:text-white hover:bg-white/[0.1] transition cursor-pointer"
            title="History (Ctrl+H)"
            aria-label="History"
          >
            <History className="w-4 h-4" />
          </button>

          <button
            type="button"
            onClick={handleProfilesMenu}
            className="h-7 px-2 rounded-full bg-white/[0.06] hover:bg-white/[0.12] border border-white/[0.08] flex items-center gap-1.5 text-xs text-slate-200 transition cursor-pointer mx-0.5"
            title={`Profile: ${activeProfileName}`}
            aria-label="Profiles"
          >
            <User className="w-3.5 h-3.5 text-blue-400" />
            <span className="hidden md:inline max-w-[70px] truncate text-[11px] font-medium">{activeProfileName}</span>
          </button>

          <button
            ref={overflowBtnRef}
            type="button"
            onClick={handleOverflowMenu}
            className="w-8 h-8 rounded-full flex items-center justify-center text-slate-300 hover:text-white hover:bg-white/[0.1] transition cursor-pointer"
            title="Customize and control Joren Browser"
            aria-label="More"
          >
            <MoreVertical className="w-4 h-4" />
          </button>

          {/* In-place Floating Downloads Drawer */}
          {isDownloadsDrawerOpen && (
            <div
              ref={downloadsDrawerRef}
              className="absolute top-10 right-10 w-80 sm:w-96 max-h-[460px] bg-[#202124]/98 backdrop-blur-2xl border border-white/12 rounded-2xl shadow-2xl z-50 p-3 flex flex-col gap-2"
            >
              <div className="flex items-center justify-between pb-2 border-b border-white/10">
                <span className="font-semibold text-xs text-white flex items-center gap-1.5">
                  <Download className="w-3.5 h-3.5 text-blue-400" />
                  <span>Recent downloads</span>
                </span>
                <button
                  type="button"
                  onClick={() => {
                    const newId = `tab_${Date.now()}`;
                    browserController.createTab(newId, 'joren://downloads');
                    setIsDownloadsDrawerOpen(false);
                  }}
                  className="text-[11px] text-blue-400 hover:underline cursor-pointer"
                >
                  View All
                </button>
              </div>
              <div className="flex-1 overflow-y-auto space-y-2 max-h-72 custom-scrollbar pr-1">
                {downloadsList.length === 0 ? (
                  <div className="text-center py-6 text-slate-400 text-xs">No active or recent downloads</div>
                ) : (
                  downloadsList.slice(0, 10).map((d) => (
                    <div key={d.id} className="p-2.5 rounded-xl bg-white/[0.04] border border-white/5 flex flex-col gap-1 text-xs">
                      <div className="flex items-center justify-between">
                        <span className="font-medium text-slate-200 truncate mr-2" title={d.filename}>{d.filename}</span>
                        <span className={`text-[10px] uppercase font-bold ${d.status === 'COMPLETED' ? 'text-emerald-400' : d.status === 'DOWNLOADING' ? 'text-blue-400 animate-pulse' : 'text-slate-400'}`}>
                          {d.status}
                        </span>
                      </div>
                      <div className="flex items-center justify-between text-[10px] text-slate-400">
                        <span className="truncate max-w-[200px]">{d.url}</span>
                        <span>{Math.round(d.progress * 100)}%</span>
                      </div>
                    </div>
                  ))
                )}
              </div>
            </div>
          )}

          {/* Chrome 3-Dot Overflow Menu */}
          {isOverflowMenuOpen && (
            <div
              ref={overflowMenuRef}
              className="absolute top-10 right-0 w-64 bg-[#202124]/98 backdrop-blur-2xl border border-white/12 rounded-2xl shadow-2xl z-50 p-1.5 text-xs flex flex-col gap-0.5"
            >
              <button
                type="button"
                onClick={() => {
                  handleCreateNewTab();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-white/[0.08] text-slate-200 flex items-center justify-between cursor-pointer"
              >
                <span>New tab</span>
                <span className="text-[10px] text-slate-500">Ctrl+T</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  handleReopenTab();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-white/[0.08] text-slate-200 flex items-center justify-between cursor-pointer"
              >
                <span>Reopen closed tab</span>
                <span className="text-[10px] text-slate-500">Ctrl+Shift+T</span>
              </button>
              <div className="h-px bg-white/10 my-1" />
              <button
                type="button"
                onClick={() => {
                  setShowBookmarksBar((p) => !p);
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-white/[0.08] text-slate-200 flex items-center justify-between cursor-pointer"
              >
                <span>{showBookmarksBar ? 'Hide bookmarks bar' : 'Show bookmarks bar'}</span>
                <span className="text-[10px] text-slate-500">Ctrl+Shift+B</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  const newId = `tab_${Date.now()}`;
                  browserController.createTab(newId, 'joren://bookmarks');
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-white/[0.08] text-slate-200 flex items-center justify-between cursor-pointer"
              >
                <span>Bookmarks</span>
                <span className="text-[10px] text-slate-500">Ctrl+Shift+O</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  const newId = `tab_${Date.now()}`;
                  browserController.createTab(newId, 'joren://history');
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-white/[0.08] text-slate-200 flex items-center justify-between cursor-pointer"
              >
                <span>History</span>
                <span className="text-[10px] text-slate-500">Ctrl+H</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setIsDownloadsDrawerOpen(true);
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-white/[0.08] text-slate-200 flex items-center justify-between cursor-pointer"
              >
                <span>Downloads</span>
                <span className="text-[10px] text-slate-500">Ctrl+J</span>
              </button>
              <div className="h-px bg-white/10 my-1" />
              <button
                type="button"
                onClick={() => {
                  handleZoomIn();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-white/[0.08] text-slate-200 flex items-center justify-between cursor-pointer"
              >
                <span>Zoom in</span>
                <span className="text-[10px] text-slate-500">Ctrl++</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  handleZoomOut();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-white/[0.08] text-slate-200 flex items-center justify-between cursor-pointer"
              >
                <span>Zoom out</span>
                <span className="text-[10px] text-slate-500">Ctrl+-</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  handleZoomReset();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-white/[0.08] text-slate-200 flex items-center justify-between cursor-pointer"
              >
                <span>Reset zoom</span>
                <span className="text-[10px] text-slate-500">Ctrl+0</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  handleOpenFind();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-white/[0.08] text-slate-200 flex items-center justify-between cursor-pointer"
              >
                <span>Find in page...</span>
                <span className="text-[10px] text-slate-500">Ctrl+F</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  handlePrint();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-white/[0.08] text-slate-200 flex items-center justify-between cursor-pointer"
              >
                <span>Print...</span>
                <span className="text-[10px] text-slate-500">Ctrl+P</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  handleSavePageHtml();
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-white/[0.08] text-slate-200 flex items-center justify-between cursor-pointer"
              >
                <span>Save page as...</span>
                <span className="text-[10px] text-slate-500">Ctrl+S</span>
              </button>
              <div className="h-px bg-white/10 my-1" />
              <button
                type="button"
                onClick={() => {
                  const newId = `tab_${Date.now()}`;
                  browserController.createTab(newId, 'joren://settings');
                  setIsOverflowMenuOpen(false);
                }}
                className="w-full px-3 py-2 rounded-lg text-left hover:bg-white/[0.08] text-slate-200 flex items-center justify-between cursor-pointer"
              >
                <span>Settings</span>
              </button>
            </div>
          )}
        </div>
      </div>

      {/* ========================================================================= */}
      {/* 2B. CHROME BOOKMARKS BAR (Collapsible)                                    */}
      {/* ========================================================================= */}
      {showBookmarksBar && (
        <div className="h-[30px] bg-[#202124] border-b border-white/[0.06] px-3 flex items-center gap-1.5 overflow-x-auto no-scrollbar shrink-0 z-20">
          {bookmarksList.length === 0 ? (
            <span className="text-[11px] text-slate-500">
              Click the ★ icon in the address bar to add bookmarks here
            </span>
          ) : (
            bookmarksList.slice(0, 12).map((bm) => (
              <button
                key={bm.id}
                type="button"
                onClick={() => handleNavigate(undefined, bm.url)}
                className="flex items-center gap-1.5 px-2.5 py-1 rounded-full hover:bg-white/[0.08] text-[11px] text-slate-200 max-w-[160px] shrink-0 transition"
                title={bm.url}
              >
                <Globe className="w-3 h-3 text-blue-400 shrink-0" />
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
        className="flex-1 w-full bg-[#12151e] relative overflow-hidden flex flex-col items-center justify-start"
      >
        {/* Tier C: Chrome-Style Clean Internal Pages */}
        {isNewTab ? (
          <div className="w-full h-full overflow-y-auto px-6 py-12 flex flex-col items-center animate-fadeIn z-20 bg-gradient-to-b from-[#171a24] to-[#0f1219]">
            <div className="max-w-2xl w-full flex flex-col items-center gap-7 mt-6">
              <div className="flex flex-col items-center text-center gap-2">
                <h1 className="text-4xl font-semibold tracking-tight text-white">Joren</h1>
                <div className="flex items-center gap-1.5 bg-white/[0.05] p-1 rounded-full border border-white/[0.08] text-[11px]">
                  {(['google', 'duckduckgo', 'bing'] as SearchEngineId[]).map((eng) => (
                    <button
                      key={eng}
                      type="button"
                      onClick={() => handleSetSearchEngine(eng)}
                      className={`px-3 py-0.5 rounded-full capitalize transition ${
                        activeEngineId === eng
                          ? 'bg-blue-500 text-white font-medium shadow-sm'
                          : 'text-slate-400 hover:text-white'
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
                <div className="w-full flex items-center bg-[#242834] hover:bg-[#2a2f3d] border border-white/[0.1] focus-within:border-blue-400 rounded-full px-5 py-3 shadow-xl transition">
                  <Search className="w-4 h-4 text-slate-400 mr-3 shrink-0" />
                  <input
                    type="text"
                    value={newTabSearchQuery}
                    onChange={(e) => setNewTabSearchQuery(e.target.value)}
                    placeholder={`Search ${activeSearchEngine.name} or type a URL`}
                    className="bg-transparent text-sm text-white placeholder-slate-400 focus:outline-none flex-1 font-sans"
                    autoFocus
                  />
                </div>
              </form>

              <div className="w-full grid grid-cols-3 sm:grid-cols-6 gap-3 pt-2">
                {[
                  { name: 'Google', url: 'https://www.google.com', icon: Globe, color: 'text-blue-400' },
                  { name: 'GitHub', url: 'https://github.com', icon: Code2, color: 'text-purple-400' },
                  { name: 'YouTube', url: 'https://www.youtube.com', icon: Search, color: 'text-rose-400' },
                  { name: 'Wikipedia', url: 'https://en.wikipedia.org', icon: Globe, color: 'text-slate-200' },
                  { name: 'Rust Docs', url: 'https://doc.rust-lang.org', icon: Terminal, color: 'text-amber-400' },
                  { name: 'ChatGPT', url: 'https://chatgpt.com', icon: Cpu, color: 'text-emerald-400' },
                ].map((item) => (
                  <button
                    key={item.name}
                    type="button"
                    onClick={() => handleNavigate(undefined, item.url)}
                    className="flex flex-col items-center justify-center p-3 rounded-2xl hover:bg-white/[0.06] transition group"
                  >
                    <div className="w-11 h-11 rounded-full bg-[#242834] border border-white/[0.08] flex items-center justify-center mb-2 group-hover:scale-105 transition">
                      <item.icon className={`w-5 h-5 ${item.color}`} />
                    </div>
                    <span className="text-xs text-slate-300 group-hover:text-white truncate max-w-full">{item.name}</span>
                  </button>
                ))}
              </div>

              <div className="w-full grid grid-cols-1 md:grid-cols-2 gap-4 mt-2">
                <div className="p-4 rounded-2xl bg-[#1b1f2b]/90 border border-white/[0.08] flex flex-col gap-2.5">
                  <div className="flex items-center justify-between">
                    <div className="flex items-center gap-2 text-xs font-semibold text-slate-200">
                      <Bookmark className="w-3.5 h-3.5 text-blue-400" />
                      Bookmarks ({bookmarksList.length})
                    </div>
                    <button
                      type="button"
                      onClick={() => handleNavigate(undefined, 'joren://bookmarks')}
                      className="text-[11px] text-blue-400 hover:text-blue-300"
                    >
                      Manage →
                    </button>
                  </div>
                  {bookmarksList.length === 0 ? (
                    <div className="text-center py-5 text-slate-500 text-xs">No bookmarks saved yet</div>
                  ) : (
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-1.5">
                      {bookmarksList.slice(0, 6).map((bm) => (
                        <div
                          key={bm.id}
                          onClick={() => handleNavigate(undefined, bm.url)}
                          className="flex items-center gap-2 p-2 rounded-xl bg-black/25 hover:bg-white/[0.06] cursor-pointer transition"
                        >
                          <Star className="w-3 h-3 text-blue-400 shrink-0" />
                          <div className="truncate flex-1">
                            <div className="text-xs text-slate-200 truncate">{bm.title}</div>
                            <div className="text-[10px] text-slate-500 truncate">{bm.url}</div>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                <div className="p-4 rounded-2xl bg-[#1b1f2b]/90 border border-white/[0.08] flex flex-col gap-2.5">
                  <div className="flex items-center justify-between">
                    <div className="flex items-center gap-2 text-xs font-semibold text-slate-200">
                      <History className="w-3.5 h-3.5 text-slate-400" />
                      Recent tabs & history ({historyList.length})
                    </div>
                    <button
                      type="button"
                      onClick={() => handleNavigate(undefined, 'joren://history')}
                      className="text-[11px] text-blue-400 hover:text-blue-300"
                    >
                      View all →
                    </button>
                  </div>
                  {historyList.length === 0 ? (
                    <div className="text-center py-5 text-slate-500 text-xs">No recent browsing history</div>
                  ) : (
                    <div className="flex flex-col gap-1">
                      {historyList.slice(0, 5).map((entry) => (
                        <div
                          key={entry.id}
                          onClick={() => handleNavigate(undefined, entry.url)}
                          className="flex items-center justify-between p-1.5 rounded-xl hover:bg-white/[0.06] cursor-pointer transition"
                        >
                          <div className="flex items-center gap-2 truncate flex-1">
                            <Globe className="w-3.5 h-3.5 text-slate-400 shrink-0" />
                            <div className="truncate flex-1">
                              <div className="text-xs text-slate-200 truncate">{entry.title}</div>
                              <div className="text-[10px] text-slate-500 truncate">{entry.url}</div>
                            </div>
                          </div>
                          <span className="text-[10px] text-slate-500 shrink-0 ml-2">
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
          /* --- edith://history --- */
          <div className="w-full h-full overflow-y-auto p-8 flex flex-col items-center animate-fadeIn z-20 font-mono">
            <div className="max-w-3xl w-full flex flex-col gap-5">
              <div className="flex items-center justify-between border-b border-white/10 pb-4">
                <div className="flex items-center gap-2.5 text-lg font-bold text-cyan-300">
                  <History className="w-5 h-5 text-cyan-400" />
                  Browsing History ({historyList.length} items)
                </div>
                {confirmClearHistory ? (
                  <div className="flex items-center gap-1.5 text-xs">
                    <span className="text-red-300">Clear all?</span>
                    <button
                      type="button"
                      onClick={async () => {
                        await browserController.clearHistory();
                        setConfirmClearHistory(false);
                        fetchHistory();
                        showToast('Browsing history cleared.', 'info');
                      }}
                      className="px-2.5 py-1 rounded-lg bg-red-600 hover:bg-red-500 text-white font-bold transition"
                    >
                      Confirm
                    </button>
                    <button
                      type="button"
                      onClick={() => setConfirmClearHistory(false)}
                      className="px-2.5 py-1 rounded-lg bg-white/10 hover:bg-white/20 text-slate-300 transition"
                    >
                      Cancel
                    </button>
                  </div>
                ) : (
                  <button
                    type="button"
                    onClick={() => setConfirmClearHistory(true)}
                    className="flex items-center gap-1.5 px-3 py-1 rounded-lg bg-red-950/40 hover:bg-red-900/40 text-red-300 border border-red-500/30 text-xs transition"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                    Clear All History
                  </button>
                )}
              </div>

              {/* History Search */}
              <div className="relative flex items-center">
                <Search className="w-4 h-4 text-slate-400 absolute left-3" />
                <input
                  type="text"
                  value={historySearchQuery}
                  onChange={(e) => {
                    setHistorySearchQuery(e.target.value);
                    fetchHistory(e.target.value);
                  }}
                  placeholder="Search history by title or URL..."
                  className="w-full bg-[#080e1c] border border-white/10 rounded-xl pl-9 pr-3 py-2 text-xs text-white placeholder-slate-500 focus:outline-none focus:border-cyan-500/50"
                />
              </div>

              {/* History Items */}
              {historyList.length === 0 ? (
                <div className="text-center py-12 text-slate-500 text-xs">No matching history entries found.</div>
              ) : (
                <div className="flex flex-col gap-1.5">
                  {historyList.map((item) => (
                    <div
                      key={item.id}
                      className="flex items-center justify-between p-2.5 rounded-xl bg-black/40 border border-white/5 hover:border-cyan-500/30 group transition"
                    >
                      <div
                        onClick={() => handleNavigate(undefined, item.url)}
                        className="flex items-center gap-2.5 truncate flex-1 cursor-pointer"
                      >
                        <Globe className="w-4 h-4 text-cyan-400 shrink-0" />
                        <div className="truncate flex-1">
                          <div className="text-xs text-slate-200 font-medium truncate group-hover:text-cyan-200">{item.title}</div>
                          <div className="text-[10px] text-slate-500 truncate">{item.url}</div>
                        </div>
                      </div>
                      <div className="flex items-center gap-3 shrink-0 ml-3">
                        <span className="text-[10px] text-slate-500">
                          {new Date(item.last_visited_at).toLocaleDateString([], { month: 'short', day: 'numeric' })}{' '}
                          {new Date(item.last_visited_at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}
                        </span>
                        <button
                          onClick={async () => {
                            await browserController.deleteHistory(item.id);
                            fetchHistory(historySearchQuery);
                          }}
                          className="text-slate-600 hover:text-red-400 p-1 transition"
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
          /* --- edith://bookmarks --- */
          <div className="w-full h-full overflow-y-auto p-8 flex flex-col items-center animate-fadeIn z-20 font-mono">
            <div className="max-w-3xl w-full flex flex-col gap-5">
              <div className="flex items-center justify-between border-b border-white/10 pb-4">
                <div className="flex items-center gap-2.5 text-lg font-bold text-amber-300">
                  <Bookmark className="w-5 h-5 text-amber-400" />
                  Saved Bookmarks ({bookmarksList.length})
                </div>
                <button
                  onClick={() => setShowAddBookmarkModal(true)}
                  className="flex items-center gap-1.5 px-3 py-1 rounded-lg bg-amber-500/20 hover:bg-amber-500/30 text-amber-300 border border-amber-500/30 text-xs transition"
                >
                  <Plus className="w-3.5 h-3.5" />
                  Add Bookmark
                </button>
              </div>

              {/* Bookmarks Search */}
              <div className="relative flex items-center">
                <Search className="w-4 h-4 text-slate-400 absolute left-3" />
                <input
                  type="text"
                  value={bookmarksSearchQuery}
                  onChange={(e) => {
                    setBookmarksSearchQuery(e.target.value);
                    fetchBookmarks(e.target.value);
                  }}
                  placeholder="Search bookmarks..."
                  className="w-full bg-[#080e1c] border border-white/10 rounded-xl pl-9 pr-3 py-2 text-xs text-white placeholder-slate-500 focus:outline-none focus:border-amber-500/50"
                />
              </div>

              {/* Bookmarks List */}
              {bookmarksList.length === 0 ? (
                <div className="text-center py-12 text-slate-500 text-xs">No bookmarks saved yet.</div>
              ) : (
                <div className="flex flex-col gap-1.5">
                  {bookmarksList.map((bm) => (
                    <div
                      key={bm.id}
                      className="flex items-center justify-between p-2.5 rounded-xl bg-black/40 border border-white/5 hover:border-amber-500/30 group transition"
                    >
                      <div
                        onClick={() => handleNavigate(undefined, bm.url)}
                        className="flex items-center gap-2.5 truncate flex-1 cursor-pointer"
                      >
                        <Bookmark className="w-4 h-4 text-amber-400 shrink-0" />
                        <div className="truncate flex-1">
                          <div className="text-xs text-slate-200 font-medium truncate group-hover:text-amber-200">{bm.title}</div>
                          <div className="text-[10px] text-slate-500 truncate">{bm.url}</div>
                        </div>
                      </div>
                      <div className="flex items-center gap-2 shrink-0 ml-3">
                        <button
                          onClick={async () => {
                            await browserController.deleteBookmark(bm.id);
                            fetchBookmarks(bookmarksSearchQuery);
                          }}
                          className="text-slate-600 hover:text-red-400 p-1 transition"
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
          /* --- edith://downloads --- */
          <div className="w-full h-full overflow-y-auto p-8 flex flex-col items-center animate-fadeIn z-20 font-mono">
            <div className="max-w-3xl w-full flex flex-col gap-5">
              <div className="flex items-center justify-between border-b border-white/10 pb-4">
                <div className="flex items-center gap-2.5 text-lg font-bold text-emerald-300">
                  <Download className="w-5 h-5 text-emerald-400" />
                  Downloads Manager ({downloadsList.length} items)
                </div>
                <div className="flex items-center gap-2">
                  <button
                    onClick={async () => {
                      await browserController.clearDownloads();
                      fetchDownloads();
                    }}
                    className="flex items-center gap-1.5 px-3 py-1 rounded-lg bg-white/5 hover:bg-white/10 text-slate-300 border border-white/10 text-xs transition"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                    Clear Records
                  </button>
                </div>
              </div>

              {/* Downloads List */}
              {downloadsList.length === 0 ? (
                <div className="text-center py-12 text-slate-500 text-xs">No downloads recorded yet.</div>
              ) : (
                <div className="flex flex-col gap-2">
                  {downloadsList.map((dl) => (
                    <div
                      key={dl.id}
                      className="flex flex-col p-3 rounded-xl bg-black/40 border border-white/5 hover:border-emerald-500/30 gap-1.5 transition"
                    >
                      <div className="flex items-center justify-between">
                        <div className="flex items-center gap-2 truncate flex-1">
                          <FileText className="w-4 h-4 text-emerald-400 shrink-0" />
                          <span className="text-xs text-slate-200 font-bold truncate">{dl.filename}</span>
                        </div>
                        <span className={`text-[9px] px-1.5 py-0.5 rounded font-bold ${
                          dl.status === 'COMPLETED'
                            ? 'bg-emerald-950 text-emerald-400 border border-emerald-500/40'
                            : dl.status === 'DOWNLOADING'
                            ? 'bg-cyan-950 text-cyan-300 border border-cyan-500/40 animate-pulse'
                            : 'bg-red-950 text-red-400 border border-red-500/40'
                        }`}>
                          {dl.status}
                        </span>
                      </div>

                      {dl.status === 'DOWNLOADING' && (
                        <div className="w-full bg-black/60 rounded-full h-1.5 overflow-hidden border border-white/10 my-1">
                          <div
                            className="bg-emerald-400 h-full transition-all duration-200"
                            style={{ width: `${Math.round(dl.progress * 100)}%` }}
                          />
                        </div>
                      )}

                      <div className="flex items-center justify-between text-[10px] text-slate-500 mt-1">
                        <span>{(dl.received_bytes / 1024).toFixed(1)} KB{dl.total_bytes ? ` / ${(dl.total_bytes / 1024).toFixed(1)} KB` : ''}</span>
                        <div className="flex items-center gap-2">
                          {dl.status === 'COMPLETED' && (
                            <>
                              <button
                                onClick={() => browserController.openDownloadedFile(dl.id)}
                                className="text-emerald-400 hover:text-emerald-300 flex items-center gap-1"
                              >
                                <ExternalLink className="w-3 h-3" /> Open
                              </button>
                              <button
                                onClick={() => browserController.showDownloadInFolder(dl.id)}
                                className="text-slate-400 hover:text-white flex items-center gap-1"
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
          /* --- edith://settings --- */
          <div className="w-full h-full overflow-y-auto p-8 flex flex-col items-center animate-fadeIn z-20 font-mono">
            <div className="max-w-2xl w-full flex flex-col gap-6">
              <div className="border-b border-white/10 pb-4">
                <div className="flex items-center gap-2.5 text-lg font-bold text-cyan-300">
                  <Settings className="w-5 h-5 text-cyan-400" />
                  Browser Settings
                </div>
                <div className="text-xs text-slate-500 mt-1">
                  Manage search engine preferences, browsing data, and browser startup.
                </div>
              </div>

              {/* 1. Default Search Engine */}
              <div className="p-4 rounded-2xl bg-[#040813]/80 border border-white/10 flex flex-col gap-3">
                <div className="font-bold text-xs text-slate-200 flex items-center gap-2">
                  <Search className="w-4 h-4 text-cyan-400" />
                  Default Search Engine
                </div>
                <div className="text-[11px] text-slate-400">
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
                          ? 'bg-cyan-950/40 border-cyan-500/50 text-cyan-200'
                          : 'bg-black/40 border-white/5 text-slate-300 hover:border-white/20'
                      }`}
                    >
                      <input
                        type="radio"
                        name="search_engine"
                        checked={activeEngineId === engine.id}
                        onChange={() => handleSetSearchEngine(engine.id)}
                        className="mt-0.5"
                      />
                      <div className="flex flex-col gap-0.5">
                        <span className="font-bold text-xs">{engine.name}</span>
                        <span className="text-[10px] text-slate-500">{engine.desc}</span>
                      </div>
                    </label>
                  ))}
                </div>
              </div>

              {/* 2. Browsing Data */}
              <div className="p-4 rounded-2xl bg-[#040813]/80 border border-white/10 flex flex-col gap-3">
                <div className="font-bold text-xs text-slate-200 flex items-center gap-2">
                  <Trash2 className="w-4 h-4 text-red-400" />
                  Browsing Data & Storage
                </div>
                <div className="text-[11px] text-slate-400">
                  Clear local session data, history records, and browser downloads:
                </div>
                <div className="flex items-center gap-2.5 mt-1">
                  <button
                    onClick={async () => {
                      await browserController.clearHistory();
                      fetchHistory();
                      showToast('Browsing history cleared.', 'info');
                    }}
                    className="px-3 py-1.5 rounded-xl bg-white/5 hover:bg-white/10 text-slate-200 border border-white/10 text-xs transition"
                  >
                    Clear History
                  </button>
                  <button
                    onClick={async () => {
                      await browserController.clearDownloads();
                      fetchDownloads();
                      showToast('Download records cleared.', 'info');
                    }}
                    className="px-3 py-1.5 rounded-xl bg-white/5 hover:bg-white/10 text-slate-200 border border-white/10 text-xs transition"
                  >
                    Clear Downloads
                  </button>
                </div>
              </div>

              {/* 3. About Browser */}
              <div className="p-4 rounded-2xl bg-[#040813]/80 border border-white/10 flex flex-col gap-2 text-xs text-slate-400">
                <div className="font-bold text-slate-200">About Joren Browser</div>
                <div>Engine: Chromium Embedded Framework (CEF 156) + Joren Core</div>
                <div>Isolation: Active profile directory ({activeProfileName})</div>
              </div>
            </div>
          </div>
        ) : isProfilesPage ? (
          /* --- joren://profiles --- */
          <div className="w-full h-full overflow-y-auto p-8 flex flex-col items-center animate-fadeIn z-20 font-mono">
            <div className="max-w-3xl w-full flex flex-col gap-5">
              <div className="flex items-center justify-between border-b border-white/10 pb-4">
                <div className="flex items-center gap-2.5 text-lg font-bold text-blue-300">
                  <Users className="w-5 h-5 text-blue-400" />
                  Browser Profiles ({profilesList.length})
                </div>
                <button
                  type="button"
                  onClick={fetchProfiles}
                  className="px-3 py-1 rounded-lg bg-white/5 hover:bg-white/10 text-slate-300 border border-white/10 text-xs transition"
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
                  className="flex-1 bg-[#080e1c] border border-white/10 rounded-xl px-3 py-2 text-xs text-white placeholder-slate-500 focus:outline-none focus:border-blue-500/50"
                />
                <button
                  type="submit"
                  disabled={!newProfileName.trim()}
                  className="px-4 py-2 rounded-xl bg-blue-500 hover:bg-blue-400 text-slate-950 font-bold text-xs transition disabled:opacity-40 flex items-center gap-1.5"
                >
                  <Plus className="w-3.5 h-3.5" />
                  Create Profile
                </button>
              </form>

              {isFetchingProfiles && profilesList.length === 0 ? (
                <div className="text-center py-10 text-slate-500 text-xs">Loading profiles...</div>
              ) : profilesList.length === 0 ? (
                <div className="text-center py-10 text-slate-500 text-xs">No profiles found.</div>
              ) : (
                <div className="flex flex-col gap-2">
                  {profilesList.map((profile) => (
                    <div
                      key={profile.id}
                      className={`p-3.5 rounded-xl border flex items-center justify-between gap-3 transition ${
                        profile.is_active
                          ? 'bg-blue-950/35 border-blue-500/50'
                          : 'bg-black/40 border-white/5 hover:border-white/20'
                      }`}
                    >
                      <div className="flex items-center gap-3 min-w-0">
                        <div className="w-9 h-9 rounded-full bg-blue-500/15 border border-blue-500/30 flex items-center justify-center shrink-0">
                          <User className="w-4 h-4 text-blue-300" />
                        </div>
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <span className="text-xs font-bold text-white truncate">{profile.name}</span>
                            <span className="text-[9px] px-1.5 py-0.5 rounded bg-white/5 text-slate-300 uppercase">
                              {profile.profile_type}
                            </span>
                            {profile.is_active && (
                              <span className="text-[9px] px-1.5 py-0.5 rounded bg-emerald-500/20 text-emerald-300 border border-emerald-500/30 font-bold">
                                ACTIVE
                              </span>
                            )}
                          </div>
                          <div className="text-[10px] text-slate-500 truncate mt-0.5">{profile.user_data_dir}</div>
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
                            className="px-3 py-1 rounded-lg bg-blue-500/20 hover:bg-blue-500/30 text-blue-200 border border-blue-500/30 text-[11px] font-semibold transition"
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
                            className="p-1.5 rounded-lg text-slate-500 hover:text-rose-400 hover:bg-rose-500/10 transition"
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
          <div className="w-full h-full overflow-y-auto p-8 flex flex-col items-center animate-fadeIn z-20 font-mono">
            <div className="max-w-3xl w-full flex flex-col gap-5">
              <div className="flex items-center justify-between border-b border-white/10 pb-4">
                <div className="flex items-center gap-2.5 text-lg font-bold text-emerald-300">
                  <ShieldCheck className="w-5 h-5 text-emerald-400" />
                  Privacy &amp; Content Blocking
                </div>
                <button
                  type="button"
                  onClick={() => fetchPrivacyStatus(activeTab?.id)}
                  className="px-3 py-1 rounded-lg bg-white/5 hover:bg-white/10 text-slate-300 border border-white/10 text-xs transition"
                >
                  Refresh
                </button>
              </div>

              {!privacyStatus ? (
                <div className="text-center py-10 text-slate-500 text-xs">Loading privacy status...</div>
              ) : (
                <>
                  <div className="p-4 rounded-2xl bg-[#040813]/80 border border-white/10 flex items-center justify-between gap-4">
                    <div>
                      <div className="text-xs font-bold text-white">Shields &amp; Tracker Protection</div>
                      <div className="text-[11px] text-slate-400 mt-0.5">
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
                      className={`px-4 py-1.5 rounded-xl text-xs font-bold transition shrink-0 ${
                        privacyStatus.enabled
                          ? 'bg-emerald-500 text-slate-950'
                          : 'bg-slate-800 text-slate-400'
                      }`}
                    >
                      {privacyStatus.enabled ? 'ENABLED' : 'DISABLED'}
                    </button>
                  </div>

                  <div className="grid grid-cols-2 sm:grid-cols-4 gap-3 text-xs">
                    <div className="p-3 rounded-xl bg-black/40 border border-white/5">
                      <div className="text-[10px] text-slate-500 uppercase">Rules Loaded</div>
                      <div className="text-base font-bold text-cyan-300 mt-1">{privacyStatus.total_rules_loaded}</div>
                    </div>
                    <div className="p-3 rounded-xl bg-black/40 border border-white/5">
                      <div className="text-[10px] text-slate-500 uppercase">Block Ads</div>
                      <div className={`text-sm font-bold mt-1 ${privacyStatus.block_ads ? 'text-emerald-400' : 'text-slate-500'}`}>
                        {privacyStatus.block_ads ? 'ON' : 'OFF'}
                      </div>
                    </div>
                    <div className="p-3 rounded-xl bg-black/40 border border-white/5">
                      <div className="text-[10px] text-slate-500 uppercase">Block Trackers</div>
                      <div className={`text-sm font-bold mt-1 ${privacyStatus.block_trackers ? 'text-emerald-400' : 'text-slate-500'}`}>
                        {privacyStatus.block_trackers ? 'ON' : 'OFF'}
                      </div>
                    </div>
                    <div className="p-3 rounded-xl bg-black/40 border border-white/5">
                      <div className="text-[10px] text-slate-500 uppercase">DNT / GPC</div>
                      <div className="text-sm font-bold text-slate-200 mt-1">
                        {privacyStatus.send_dnt ? 'DNT' : '—'} / {privacyStatus.send_gpc ? 'GPC' : '—'}
                      </div>
                    </div>
                  </div>

                  {privacyStatus.tab_stats && (
                    <div className="p-4 rounded-2xl bg-[#040813]/80 border border-white/10 space-y-2 text-xs">
                      <div className="font-bold text-slate-200">Current Tab Stats</div>
                      <div className="text-[11px] text-slate-400">Origin: {privacyStatus.tab_stats.current_origin || 'N/A'}</div>
                      <div className="flex items-center gap-4 text-[11px]">
                        <span>Blocked total: <strong className="text-emerald-400">{privacyStatus.tab_stats.blocked_total}</strong></span>
                        <span>Ads: <strong className="text-cyan-300">{privacyStatus.tab_stats.blocked_ads}</strong></span>
                        <span>Trackers: <strong className="text-amber-300">{privacyStatus.tab_stats.blocked_trackers}</strong></span>
                      </div>
                    </div>
                  )}

                  <div className="p-4 rounded-2xl bg-[#040813]/80 border border-white/10 space-y-3 text-xs">
                    <div className="font-bold text-slate-200">
                      Allowlisted Domains ({privacyStatus.allowlisted_domains.length})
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
                        className="flex-1 bg-black/50 border border-white/10 rounded-xl px-3 py-1.5 text-xs text-white placeholder-slate-500 focus:outline-none focus:border-emerald-500/50"
                      />
                      <button
                        type="submit"
                        disabled={!newAllowlistDomain.trim()}
                        className="px-3.5 py-1.5 rounded-xl bg-emerald-500/20 hover:bg-emerald-500/30 border border-emerald-500/40 text-emerald-200 font-bold transition disabled:opacity-40"
                      >
                        Add
                      </button>
                    </form>
                    {privacyStatus.allowlisted_domains.length === 0 ? (
                      <div className="text-[11px] text-slate-500">No domains allowlisted.</div>
                    ) : (
                      <div className="flex flex-wrap gap-2">
                        {privacyStatus.allowlisted_domains.map((domain) => (
                          <span
                            key={domain}
                            className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-white/5 border border-white/10 text-[11px] text-slate-200"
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
                              className="text-slate-400 hover:text-rose-400 transition"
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

        {/* Phase 5.6F-A Floating Find in Page HUD */}
        {showFindHud && (
          <div className="absolute top-2 right-4 z-40 bg-[#080d1a]/95 border border-cyan-500/40 backdrop-blur-xl shadow-2xl rounded-xl p-1.5 flex items-center gap-2 font-mono text-xs animate-fadeIn text-slate-200">
            <div className="flex items-center gap-1.5 px-2 py-1 bg-black/60 border border-white/10 rounded-lg">
              <Search className="w-3.5 h-3.5 text-cyan-400" />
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
                placeholder="Find in page (Ctrl+F)..."
                className="bg-transparent border-none text-xs text-white placeholder-slate-500 focus:outline-none w-44"
              />
              {findResult && findQuery && (
                <span className={`text-[10px] px-1.5 py-0.5 rounded font-bold ${
                  findResult.match_found
                    ? 'bg-cyan-950 text-cyan-300 border border-cyan-500/30'
                    : 'bg-red-950 text-red-300 border border-red-500/30'
                }`}>
                  {findResult.match_found ? `${findResult.active_match_ordinal}/${findResult.matches_count}` : '0/0'}
                </span>
              )}
            </div>

            <button
              onClick={() => handleFind(false)}
              title="Previous Match (Shift+Enter)"
              disabled={!findQuery}
              className="p-1 rounded hover:bg-white/10 text-slate-300 hover:text-white disabled:opacity-30 transition"
            >
              <ChevronUp className="w-4 h-4" />
            </button>
            <button
              onClick={() => handleFind(true)}
              title="Next Match (Enter)"
              disabled={!findQuery}
              className="p-1 rounded hover:bg-white/10 text-slate-300 hover:text-white disabled:opacity-30 transition"
            >
              <ChevronDown className="w-4 h-4" />
            </button>
            <button
              onClick={() => setFindCaseSensitive(!findCaseSensitive)}
              title="Match Case"
              className={`px-1.5 py-0.5 rounded text-[10px] font-bold border transition ${
                findCaseSensitive ? 'bg-cyan-500/20 border-cyan-400 text-cyan-300' : 'bg-white/5 border-transparent text-slate-400 hover:text-slate-200'
              }`}
            >
              Aa
            </button>
            <button
              onClick={handleCloseFind}
              title="Close (Escape)"
              className="p-1 rounded hover:bg-red-950/60 hover:text-red-300 text-slate-400 transition"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        )}

        {/* Save Toast */}
        {saveStatusToast && (
          <div className="absolute top-3 left-1/2 transform -translate-x-1/2 z-50 bg-[#06111f] border border-cyan-500/50 text-cyan-200 px-4 py-2 rounded-xl shadow-2xl backdrop-blur-md text-xs font-mono flex items-center gap-2 animate-fadeIn">
            <CheckCircle2 className="w-4 h-4 text-cyan-400" />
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
              ? 'bg-black text-[#e0e0e0]'
              : 'bg-[#0a0f1d] text-slate-100'
          }`}>
            <div className={`sticky top-0 z-10 px-6 py-2 border-b backdrop-blur-md flex items-center justify-between ${
              readerTheme === 'light' || readerTheme === 'sepia' ? 'border-black/10 bg-white/80' : 'border-white/10'
            }`}>
              <span className="font-bold text-xs">Reader Mode</span>
              <button
                onClick={() => handleToggleReaderMode(activeTab?.id)}
                className={`px-2 py-1 rounded text-xs ${
                  readerTheme === 'light' || readerTheme === 'sepia'
                    ? 'bg-black/10 hover:bg-black/20 text-slate-900'
                    : 'bg-white/10 hover:bg-white/20'
                }`}
              >
                Exit
              </button>
            </div>
            <div className="max-w-2xl mx-auto px-6 py-10">
              <h1 className="text-2xl font-bold mb-4">{readerDocs[activeTab?.id || '']?.title}</h1>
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
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 backdrop-blur-sm animate-fadeIn">
          <div className="bg-[#080e1c] border border-white/10 rounded-2xl p-5 max-w-md w-full mx-4 shadow-2xl flex flex-col gap-4 font-mono text-xs">
            <div className="flex items-center justify-between">
              <span className="font-bold text-amber-300 flex items-center gap-2">
                <Bookmark className="w-4 h-4 text-amber-400" /> Add Bookmark
              </span>
              <button onClick={() => setShowAddBookmarkModal(false)} className="text-slate-400 hover:text-white">
                <X className="w-4 h-4" />
              </button>
            </div>
            <div className="flex flex-col gap-3">
              <div>
                <label className="text-slate-400 text-[10px] block mb-1">Title</label>
                <input
                  type="text"
                  value={newBookmarkTitle}
                  onChange={(e) => setNewBookmarkTitle(e.target.value)}
                  placeholder="Bookmark Title..."
                  className="w-full bg-black/60 border border-white/10 rounded-xl px-3 py-2 text-white placeholder-slate-500 focus:outline-none focus:border-amber-500/50"
                />
              </div>
              <div>
                <label className="text-slate-400 text-[10px] block mb-1">URL</label>
                <input
                  type="text"
                  value={newBookmarkUrl}
                  onChange={(e) => setNewBookmarkUrl(e.target.value)}
                  placeholder="https://..."
                  className="w-full bg-black/60 border border-white/10 rounded-xl px-3 py-2 text-white placeholder-slate-500 focus:outline-none focus:border-amber-500/50"
                />
              </div>
            </div>
            <div className="flex items-center justify-end gap-2 mt-2">
              <button
                onClick={() => setShowAddBookmarkModal(false)}
                className="px-3 py-1.5 rounded-xl bg-white/5 hover:bg-white/10 text-slate-300"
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
                className="px-4 py-1.5 rounded-xl bg-amber-500 hover:bg-amber-400 text-black font-bold"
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
          className="fixed z-50 bg-[#0d1527] border border-cyan-500/30 rounded-xl py-1.5 shadow-2xl backdrop-blur-md font-mono text-xs text-slate-200 min-w-[200px]"
          style={{ top: contextMenu.y, left: contextMenu.x }}
          onClick={(e) => e.stopPropagation()}
        >
          <button
            onClick={() => { handleCreateNewTab('joren://newtab'); setContextMenu(null); }}
            className="w-full text-left px-3 py-1.5 hover:bg-cyan-500/20 hover:text-cyan-300 flex items-center justify-between"
          >
            <span>New Tab</span>
            <span className="text-slate-500 text-[10px]">Ctrl+T</span>
          </button>
          <button
            onClick={() => { browserController.reload(); setContextMenu(null); }}
            className="w-full text-left px-3 py-1.5 hover:bg-cyan-500/20 hover:text-cyan-300 flex items-center justify-between"
          >
            <span>Reload</span>
            <span className="text-slate-500 text-[10px]">Ctrl+R</span>
          </button>
          <button
            onClick={() => { handleDuplicateTab(contextMenu.tabId); setContextMenu(null); }}
            className="w-full text-left px-3 py-1.5 hover:bg-cyan-500/20 hover:text-cyan-300"
          >
            Duplicate Tab
          </button>
          <button
            onClick={() => { handleTogglePinTab(contextMenu.tabId); setContextMenu(null); }}
            className="w-full text-left px-3 py-1.5 hover:bg-cyan-500/20 hover:text-cyan-300"
          >
            {browserState.tabs.find((t) => t.id === contextMenu.tabId)?.is_pinned ? 'Unpin Tab' : 'Pin Tab'}
          </button>
          <div className="h-px bg-white/10 my-1" />
          <button
            onClick={() => {
              const tab = browserState.tabs.find((t) => t.id === contextMenu.tabId);
              if (tab?.url) navigator.clipboard.writeText(tab.url);
              setContextMenu(null);
            }}
            className="w-full text-left px-3 py-1.5 hover:bg-cyan-500/20 hover:text-cyan-300"
          >
            Copy Tab URL
          </button>
          <div className="h-px bg-white/10 my-1" />
          <button
            onClick={() => { handleCloseTab(undefined, contextMenu.tabId); setContextMenu(null); }}
            className="w-full text-left px-3 py-1.5 hover:bg-red-500/20 hover:text-red-300 flex items-center justify-between"
          >
            <span>Close Tab</span>
            <span className="text-slate-500 text-[10px]">Ctrl+W</span>
          </button>
          <button
            onClick={() => { handleCloseOtherTabs(contextMenu.tabId); setContextMenu(null); }}
            className="w-full text-left px-3 py-1.5 hover:bg-red-500/20 hover:text-red-300"
          >
            Close Other Tabs
          </button>
          <button
            onClick={() => { handleCloseTabsToRight(contextMenu.tabId); setContextMenu(null); }}
            className="w-full text-left px-3 py-1.5 hover:bg-red-500/20 hover:text-red-300"
          >
            Close Tabs to Right
          </button>
        </div>
      )}
    </div>
  );
};
