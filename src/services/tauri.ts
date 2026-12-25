import type {
  Session,
  Message,
  Note,
  CustomApp,
  BuiltinApp,
  PluginWithState,
  ProviderDef,
  ProviderModel,
  WeatherResult,
  MemoryChunk,
  BrowserViewportBounds,
  BrowserInfo,
  BrowserTabInfo,
  BrowserMultiStateInfo,
  PageObservationSnapshot,
  ScreenshotResult,
  ElementInfo,
  BrowserActionResult,
  BrowserToolDefinition,
  BrowserToolExecutionResult,
  BrowserTaskState,
  BrowserTaskResult,
  BrowserActionContext,
  BrowserRiskAssessment,
  BrowserRiskAuditEntry,
  PendingBrowserActionApproval,
  BrowserTabWork,
  BrowserOrchestrationTask,
  BrowserSubtaskResult,
  BrowserOrchestrationResult,
  BrowserControlState,
  TabControlInfo,
  BrowserHistoryEntry,
  BrowserBookmarkFolder,
  BrowserBookmark,
  BrowserDownload,
  BrowserProfile,
  PrivacyStatus,
  PrivacyRule,
  TabPrivacyStats,
  FindResult,
  ReaderDocument,
  BrowserTabGroup,
  RecoveryReport,
  ControlMode,
  LiveSessionStatus,
  WakeEnrollmentStatus,
  McpServerStatus,
  UiaControlInfo,
  OverlayDrawShape,
  OverlayStatus,
} from '../types';
import type { EdithEventEnvelope } from '../events/types';
export * from '../events';

export type UnlistenFn = () => void;

export const isJoren = () => {
  return (
    typeof window !== 'undefined' &&
    ('__JOREN__' in window ||
      '__TAURI_INTERNALS__' in window ||
      window.location.protocol === 'joren:')
  );
};

export const isTauri = isJoren;

/**
 * Native IPC invoke mechanism using internal same-origin CEF endpoint:
 * POST /api/invoke with JSON body: { cmd: string, args: Record<string, any> }
 */
export async function invoke<T = any>(
  cmd: string,
  args: Record<string, any> = {}
): Promise<T> {
  if (typeof window === 'undefined') return undefined as any;

  if (isJoren()) {
    try {
      const res = await fetch('/api/invoke', {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({ cmd, args }),
      });

      if (!res.ok) {
        let errDetail = '';
        const rawText = await res.text();
        try {
          const errJson = JSON.parse(rawText);
          errDetail = errJson.error || JSON.stringify(errJson);
        } catch {
          errDetail = rawText;
        }
        throw new Error(`Command '${cmd}' failed (${res.status}): ${errDetail || res.statusText}`);
      }

      return (await res.json()) as T;
    } catch (err: any) {
      console.warn(`[JOREN IPC] invoke('${cmd}') failed:`, err);
      throw err;
    }
  }

  throw new Error(`Cannot invoke "${cmd}": Joren desktop runtime not detected`);
}

/**
 * Event listener mechanism receiving events dispatched by CEF host
 */
export function listen<T = any>(
  event: string,
  handler: (event: { event: string; id: number; payload: T }) => void
): Promise<UnlistenFn> {
  const listener = (e: Event) => {
    const custom = e as CustomEvent<{ event: string; payload: T }>;
    if (custom.detail && custom.detail.event === event) {
      handler({ event, id: 0, payload: custom.detail.payload });
    }
  };
  window.addEventListener('joren-event', listener);
  return Promise.resolve(() => {
    window.removeEventListener('joren-event', listener);
  });
}

// Canonical AI providers (Obsidian Studio: Gemini, OpenAI, OpenRouter — all support live realtime voice)
export const DEFAULT_PROVIDERS: ProviderDef[] = [
  {
    id: 'gemini',
    name: 'Google Gemini',
    models: [],
    supportsRealtime: true,
  },
  {
    id: 'openai',
    name: 'OpenAI',
    models: [],
    supportsRealtime: true,
  },
  {
    id: 'openrouter',
    name: 'OpenRouter',
    models: [],
    supportsRealtime: true,
  },
];

export const DEFAULT_PLUGINS: PluginWithState[] = [
  {
    id: 'web_search',
    name: 'Deep Web Search (Tavily)',
    description: "DuckDuckGo & Tavily AI web search. Type 'search [query]' to fetch live web sources.",
    category: 'utility',
    enabled: true,
  },
  {
    id: 'media_player',
    name: 'Media Player (YouTube)',
    description: "Searches and plays songs & videos on YouTube. Type 'play [song name]'.",
    category: 'media',
    enabled: true,
  },
  {
    id: 'app_launcher',
    name: 'Desktop App Launcher',
    description: "Launches system and custom registered apps. Type 'open [app name]'.",
    category: 'system',
    enabled: true,
  },
  {
    id: 'system_control',
    name: 'System Control (Audio & Windows)',
    description: "Volume up, volume down, and mute system audio. Say 'volume up' or 'mute'.",
    category: 'system',
    enabled: true,
  },
  {
    id: 'terminal',
    name: 'System Terminal',
    description: "Execute shell commands with output. Type 'cmd [command]' or 'terminal [command]'.",
    category: 'system',
    enabled: true,
  },
  {
    id: 'whatsapp',
    name: 'WhatsApp Integration',
    description: "Send WhatsApp messages via deep link. Type 'whatsapp [number] [message]'.",
    category: 'social',
    enabled: true,
  },
  {
    id: 'gmail',
    name: 'Email Integration',
    description: "Compose emails via default mail client. Type 'email [address] [message]'.",
    category: 'social',
    enabled: true,
  },
];

export const DEFAULT_BUILTIN_APPS: BuiltinApp[] = [
  { id: 'bi_notepad', name: 'notepad', path: 'notepad.exe', keywords: 'notepad,text,editor', builtin: true },
  { id: 'bi_calc', name: 'calculator', path: 'calc.exe', keywords: 'calculator,calc,math', builtin: true },
  { id: 'bi_chrome', name: 'chrome', path: 'chrome', keywords: 'chrome,browser,google', builtin: true },
  { id: 'bi_explorer', name: 'file explorer', path: 'explorer.exe', keywords: 'explorer,files,folder', builtin: true },
  { id: 'bi_cmd', name: 'command prompt', path: 'cmd.exe', keywords: 'cmd,command,prompt,terminal', builtin: true },
  { id: 'bi_taskmgr', name: 'task manager', path: 'taskmgr.exe', keywords: 'task,manager,process', builtin: true },
  { id: 'bi_settings', name: 'settings', path: 'ms-settings:', keywords: 'settings,control', builtin: true },
  { id: 'bi_paint', name: 'paint', path: 'mspaint.exe', keywords: 'paint,draw,art', builtin: true },
  { id: 'bi_vscode', name: 'vs code', path: 'code', keywords: 'vscode,code,editor,ide', builtin: true },
];

// LocalStorage helpers for browser/testing persistence with automatic legacy migration
const getStoredJson = <T>(key: string, fallback: T): T => {
  try {
    let val = localStorage.getItem(key);
    if (!val && key.startsWith('joren_')) {
      const legacyKey = key.replace('joren_', 'edith_');
      const legacyVal = localStorage.getItem(legacyKey);
      if (legacyVal) {
        val = legacyVal;
        try {
          localStorage.setItem(key, legacyVal);
        } catch {}
      }
    }
    return val ? JSON.parse(val) : fallback;
  } catch {
    return fallback;
  }
};

const setStoredJson = (key: string, value: any) => {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {}
};

// --- Settings ---
export async function getAllSettings(): Promise<Record<string, string>> {
  if (!isTauri()) {
    return getStoredJson<Record<string, string>>('joren_settings', {});
  }
  try {
    const res = await invoke<Record<string, string>>('get_all_settings');
    return res || {};
  } catch (e) {
    console.warn('getAllSettings fallback to localStorage:', e);
    return getStoredJson<Record<string, string>>('joren_settings', {});
  }
}

export async function saveSetting(key: string, value: string): Promise<void> {
  if (!isTauri()) {
    const current = getStoredJson<Record<string, string>>('joren_settings', {});
    current[key] = value;
    setStoredJson('joren_settings', current);
    return;
  }
  await invoke('save_setting', { key, value });
  const current = getStoredJson<Record<string, string>>('joren_settings', {});
  current[key] = value;
  setStoredJson('joren_settings', current);
}

export async function syncSettings(settings: Record<string, string>): Promise<void> {
  if (!isTauri()) {
    setStoredJson('joren_settings', settings);
    return;
  }
  await invoke('sync_settings', { settings });
  setStoredJson('joren_settings', settings);
}

// --- Sessions & History ---
export async function getAllSessions(): Promise<Session[]> {
  if (!isTauri()) {
    return getStoredJson<Session[]>('joren_sessions', [
      { id: 'session_default', title: 'General Chat' },
    ]);
  }
  try {
    const res = await invoke<Session[]>('get_all_sessions');
    return res && res.length > 0
      ? res
      : [{ id: 'session_default', title: 'General Chat' }];
  } catch (e) {
    return getStoredJson<Session[]>('joren_sessions', [
      { id: 'session_default', title: 'General Chat' },
    ]);
  }
}

export async function createSession(sessionId: string, title: string): Promise<void> {
  if (!isTauri()) {
    const list = getStoredJson<Session[]>('joren_sessions', []);
    if (!list.find((s) => s.id === sessionId)) {
      setStoredJson('joren_sessions', [{ id: sessionId, title }, ...list]);
    }
    return;
  }
  await invoke('create_session', { sessionId, title });
  const list = getStoredJson<Session[]>('joren_sessions', []);
  if (!list.find((s) => s.id === sessionId)) {
    setStoredJson('joren_sessions', [{ id: sessionId, title }, ...list]);
  }
}

export async function renameSession(sessionId: string, newTitle: string): Promise<void> {
  if (!isTauri()) {
    const list = getStoredJson<Session[]>('joren_sessions', []);
    setStoredJson(
      'joren_sessions',
      list.map((s) => (s.id === sessionId ? { ...s, title: newTitle } : s))
    );
    return;
  }
  await invoke('rename_session', { sessionId, newTitle });
  const list = getStoredJson<Session[]>('joren_sessions', []);
  setStoredJson(
    'joren_sessions',
    list.map((s) => (s.id === sessionId ? { ...s, title: newTitle } : s))
  );
}

export async function deleteSession(sessionId: string): Promise<void> {
  if (!isTauri()) {
    const list = getStoredJson<Session[]>('joren_sessions', []);
    setStoredJson(
      'joren_sessions',
      list.filter((s) => s.id !== sessionId)
    );
    return;
  }
  await invoke('delete_session', { sessionId });
  const list = getStoredJson<Session[]>('joren_sessions', []);
  setStoredJson(
    'joren_sessions',
    list.filter((s) => s.id !== sessionId)
  );
}

export async function getSessionMessages(sessionId: string): Promise<Message[]> {
  if (!isTauri()) {
    return getStoredJson<Message[]>('joren_msgs_' + sessionId, []);
  }
  try {
    const res = await invoke<Message[]>('get_session_messages', { sessionId });
    return res || [];
  } catch (e) {
    return getStoredJson<Message[]>('joren_msgs_' + sessionId, []);
  }
}

export async function saveSessionMessage(
  sessionId: string,
  role: string,
  text: string,
  time: string
): Promise<void> {
  const msgs = getStoredJson<Message[]>('joren_msgs_' + sessionId, []);
  msgs.push({ role: role as any, text, content: text, time, session_id: sessionId });
  setStoredJson('joren_msgs_' + sessionId, msgs);

  if (isTauri()) {
    try {
      await invoke('save_session_message', { sessionId, role, text, time });
    } catch (e) {
      console.warn('save_session_message invoke error:', e);
    }
  }
}

// --- Chat Command ---
export interface ChatCommandResult {
  response: string;
  type: string;
  stream_id?: string;
  turn_id?: string;
}

export async function chatCommand(
  message: string,
  sessionId: string,
  history: Array<{ role: string; text: string }>,
  appSettings: Record<string, any>,
  turnId?: string
): Promise<ChatCommandResult> {
  if (!isTauri()) {
    // Helpful simulation when running in pure browser
    const lower = message.toLowerCase();
    if (lower.startsWith('open ')) {
      return { response: 'Launched ' + message.slice(5) + ' (Simulated)', type: 'plugin', turn_id: turnId };
    }
    if (lower.startsWith('play ')) {
      window.open('https://www.youtube.com/results?search_query=' + encodeURIComponent(message.slice(5)), '_blank');
      return { response: 'Opening YouTube for: ' + message.slice(5), type: 'plugin', turn_id: turnId };
    }
    if (lower.startsWith('search ')) {
      return {
        response: '### 🌐 Search Results for "' + message.slice(7) + '"\n- **Source 1**: AI advancements demonstrate rapid reasoning speed.\n- **Source 2**: Multi-modal workflows are now integrated into modern desktops.',
        type: 'ai',
        turn_id: turnId,
      };
    }
    return {
      response: 'Hello! I am **Joren**. Voice-first desktop studio ready.\n\n```json\n{\n  "status": "connected",\n  "provider": "' + (appSettings.selectedProvider || 'gemini') + '",\n  "model": "' + (appSettings.selectedModel || 'gemini-2.5-flash') + '"\n}\n```\nHow may I assist you?',
      type: 'ai',
      turn_id: turnId,
    };
  }
  return await invoke<ChatCommandResult>('chat_command', {
    message,
    sessionId,
    history,
    appSettings,
    turnId,
  });
}

// --- Providers ---
export async function getProviders(): Promise<{ providers: ProviderDef[] }> {
  if (!isTauri()) {
    return { providers: DEFAULT_PROVIDERS };
  }
  try {
    const res = await invoke<{ providers: ProviderDef[] }>('get_providers');
    if (res && res.providers && res.providers.length > 0) {
      return res;
    }
    return { providers: DEFAULT_PROVIDERS };
  } catch (e) {
    return { providers: DEFAULT_PROVIDERS };
  }
}

// --- Local LLM Server ---
export async function loadLocalLlm(path: string, loadMode: string): Promise<void> {
  if (!isTauri()) return;
  return await invoke('load_local_llm', { path, loadMode });
}

export async function stopLocalLlm(): Promise<void> {
  if (!isTauri()) return;
  return await invoke('stop_local_llm');
}

export async function localChat(prompt: string, emitEvent?: string): Promise<string> {
  if (!isTauri()) return '';
  return await invoke('local_chat', { prompt, emitEvent });
}

// --- Security Approvals ---
export interface CommandProposalPayload {
  proposal_id: string;
  session_id: string;
  command: string;
  working_dir: string;
  risk_level: string;
  expires_at: number;
}

export async function onToolProposal(callback: (proposal: CommandProposalPayload) => void): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  try {
    return await listen<CommandProposalPayload>('tool-proposal', (event) => {
      callback(event.payload);
    });
  } catch {
    return () => {};
  }
}

// --- Plugins ---
export async function getPlugins(): Promise<PluginWithState[]> {
  if (!isTauri()) {
    return getStoredJson<PluginWithState[]>('joren_plugins', DEFAULT_PLUGINS);
  }
  try {
    const res = await invoke<PluginWithState[]>('get_plugins');
    return res && res.length > 0 ? res : DEFAULT_PLUGINS;
  } catch {
    return DEFAULT_PLUGINS;
  }
}

export async function togglePlugin(pluginId: string): Promise<boolean> {
  const current = getStoredJson<PluginWithState[]>('joren_plugins', DEFAULT_PLUGINS);
  let newState = true;
  const updated = current.map((p) => {
    if (p.id === pluginId) {
      newState = !p.enabled;
      return { ...p, enabled: newState };
    }
    return p;
  });
  setStoredJson('joren_plugins', updated);

  if (isTauri()) {
    try {
      return await invoke('toggle_plugin', { pluginId });
    } catch {
      return newState;
    }
  }
  return newState;
}

export async function getBuiltinApps(): Promise<BuiltinApp[]> {
  if (!isTauri()) return DEFAULT_BUILTIN_APPS;
  try {
    const res = await invoke<BuiltinApp[]>('get_builtin_apps');
    return res && res.length > 0 ? res : DEFAULT_BUILTIN_APPS;
  } catch {
    return DEFAULT_BUILTIN_APPS;
  }
}

export async function pluginSystemTerminal(cmd: string): Promise<string> {
  if (!isTauri()) {
    return 'Windows PowerShell [Simulated Mode]\nCommand: ' + cmd + '\nStatus: Success\nOutput: Ready';
  }
  return await invoke('plugin_system_terminal', { cmd });
}

export async function pluginSystemControl(action: string): Promise<string> {
  if (!isTauri()) return 'System control ' + action + ' executed (Simulated)';
  return await invoke('plugin_system_control', { action });
}

export async function pluginAppLauncher(appPath: string): Promise<string> {
  if (!isTauri()) return 'Launched ' + appPath;
  return await invoke('plugin_app_launcher', { appPath });
}

export async function pluginWebSearch(query: string, apiKey?: string): Promise<string> {
  if (!isTauri()) return 'Search results for: ' + query;
  return await invoke('plugin_web_search', { query, apiKey });
}

export async function pluginMediaPlayer(query: string): Promise<string> {
  if (!isTauri()) {
    window.open('https://www.youtube.com/results?search_query=' + encodeURIComponent(query), '_blank');
    return 'Playing: ' + query;
  }
  return await invoke('plugin_media_player', { query });
}

export async function pluginWhatsapp(number: string, message: string): Promise<string> {
  if (!isTauri()) {
    window.open('https://wa.me/' + number + '?text=' + encodeURIComponent(message), '_blank');
    return 'WhatsApp opened for ' + number;
  }
  return await invoke('plugin_whatsapp', { number, message });
}

export async function pluginGmail(email: string, message: string): Promise<string> {
  if (!isTauri()) {
    window.open('mailto:' + email + '?subject=Message%20from%20Joren&body=' + encodeURIComponent(message), '_blank');
    return 'Email opened for ' + email;
  }
  return await invoke('plugin_gmail', { email, message });
}

export async function takeScreenshot(): Promise<string> {
  if (!isTauri()) return '';
  return await invoke('take_screenshot');
}

// --- Personal Notes ---
export async function getPersonalNotes(): Promise<Note[]> {
  if (!isTauri()) {
    return getStoredJson<Note[]>('joren_notes', [
      { id: '1', content: '# Welcome to Joren Notes\n- Keep quick reminders and notes here.\n- Auto-saved to SQLite.' },
    ]);
  }
  try {
    const res = await invoke<Note[]>('get_personal_notes');
    return res && res.length > 0 ? res : [];
  } catch {
    return getStoredJson<Note[]>('joren_notes', []);
  }
}

export async function savePersonalNote(content: string): Promise<void> {
  if (!isTauri()) {
    setStoredJson('joren_notes', [{ id: '1', content }]);
    return;
  }
  await invoke('save_personal_note', { content });
  setStoredJson('joren_notes', [{ id: '1', content }]);
}

export async function deletePersonalNote(noteId: string): Promise<void> {
  if (!isTauri()) {
    setStoredJson('joren_notes', []);
    return;
  }
  await invoke('delete_personal_note', { noteId });
  setStoredJson('joren_notes', []);
}

// --- Custom Apps ---
export async function getCustomApps(): Promise<CustomApp[]> {
  if (!isTauri()) {
    return getStoredJson<CustomApp[]>('joren_custom_apps', [
      { id: 1, name: 'vscode', path: 'code', keywords: 'vscode,code,editor' },
      { id: 2, name: 'spotify', path: 'spotify.exe', keywords: 'spotify,music,songs' },
    ]);
  }
  try {
    const res = await invoke<CustomApp[]>('get_custom_apps');
    return res || [];
  } catch {
    return getStoredJson<CustomApp[]>('joren_custom_apps', []);
  }
}

export async function addCustomApp(name: string, path: string, keywords: string): Promise<void> {
  if (!isTauri()) {
    const current = getStoredJson<CustomApp[]>('joren_custom_apps', []);
    current.push({ id: Date.now(), name, path, keywords });
    setStoredJson('joren_custom_apps', current);
    return;
  }
  await invoke('add_custom_app', { name, path, keywords });
  const current = getStoredJson<CustomApp[]>('joren_custom_apps', []);
  current.push({ id: Date.now(), name, path, keywords });
  setStoredJson('joren_custom_apps', current);
}

export async function deleteCustomApp(appId: number): Promise<void> {
  if (!isTauri()) {
    const current = getStoredJson<CustomApp[]>('joren_custom_apps', []);
    setStoredJson(
      'joren_custom_apps',
      current.filter((a) => a.id !== appId)
    );
    return;
  }
  await invoke('delete_custom_app', { appId });
  const current = getStoredJson<CustomApp[]>('joren_custom_apps', []);
  setStoredJson(
    'joren_custom_apps',
    current.filter((a) => a.id !== appId)
  );
}

export async function launchApp(path: string): Promise<void> {
  if (!isTauri()) {
    console.log('Launch app simulated:', path);
    return;
  }
  return await invoke('launch_app', { path });
}

// --- TTS (Text to Speech) ---
let activeTtsAudio: HTMLAudioElement | null = null;

export async function ttsSpeak(text: string, voice?: string): Promise<void> {
  if (activeTtsAudio) {
    try {
      activeTtsAudio.pause();
      activeTtsAudio.currentTime = 0;
    } catch {}
    activeTtsAudio = null;
  }

  if (!isTauri()) {
    if ('speechSynthesis' in window) {
      window.speechSynthesis.cancel();
      const utterance = new SpeechSynthesisUtterance(text.replace(/[*`_~#]/g, ''));
      window.speechSynthesis.speak(utterance);
    }
    return;
  }

  try {
    await invoke<string>('tts_speak', { text, voice });
  } catch (err) {
    console.warn('Tauri native TTS synthesis error, falling back to Web Speech API:', err);
    if ('speechSynthesis' in window) {
      window.speechSynthesis.cancel();
      const utterance = new SpeechSynthesisUtterance(text.replace(/[*`_~#]/g, ''));
      window.speechSynthesis.speak(utterance);
    }
  }
}

export async function transcribeAudio(
  samples: number[],
  sampleRate: number,
  language = 'en'
): Promise<string> {
  if (!isJoren()) {
    throw new Error('Speech-to-text requires the Joren desktop runtime.');
  }
  return await invoke<string>('transcribe_audio', {
    samples,
    sampleRate,
    language,
  });
}

export async function ttsStop(): Promise<void> {
  if (activeTtsAudio) {
    try {
      activeTtsAudio.pause();
      activeTtsAudio.currentTime = 0;
    } catch {}
    activeTtsAudio = null;
  }
  if ('speechSynthesis' in window) {
    try {
      window.speechSynthesis.cancel();
    } catch {}
  }
  if (isTauri()) {
    try {
      await invoke('tts_stop');
    } catch {}
  }
}

// --- Vector Memory (LanceDB) ---
export async function saveToMemory(text: string, source: string): Promise<void> {
  const current = getStoredJson<MemoryChunk[]>('joren_memory', []);
  current.push({ id: 'mem_' + Date.now(), text, source, score: 0.12 });
  setStoredJson('joren_memory', current);
  if (isTauri()) {
    try {
      await invoke('save_to_memory_cmd', { text, source });
    } catch {}
  }
}

export async function searchMemory(query: string): Promise<MemoryChunk[]> {
  if (!isTauri()) {
    const current = getStoredJson<MemoryChunk[]>('joren_memory', [
      { id: '1', text: 'Joren is an advanced desktop assistant for high-productivity workflows.', source: 'system_core', score: 0.08 },
      { id: '2', text: 'Project built with Tauri 2, Rust backend and React frontend.', source: 'project_docs', score: 0.15 },
    ]);
    return current.filter((c) => c.text.toLowerCase().includes(query.toLowerCase()) || c.source.toLowerCase().includes(query.toLowerCase()));
  }
  try {
    const res = await invoke<MemoryChunk[]>('search_memory_cmd', { query });
    return res || [];
  } catch {
    return [];
  }
}

export async function getMemories(): Promise<MemoryChunk[]> {
  if (!isTauri()) {
    return getStoredJson<MemoryChunk[]>('joren_memory', [
      { id: '1', text: 'Joren is an advanced desktop assistant for high-productivity workflows.', source: 'system_core', score: 0.08 },
      { id: '2', text: 'Project built with Tauri 2, Rust backend and React frontend.', source: 'project_docs', score: 0.15 },
      { id: '3', text: 'Voice-first desktop AI studio with Gemini Live, OpenAI Realtime, and OpenRouter.', source: 'chat:session_1', score: 0.22 },
    ]);
  }
  try {
    const res = await invoke<MemoryChunk[]>('get_memories_cmd');
    return res || [];
  } catch {
    return [];
  }
}

export async function deleteMemory(source: string): Promise<void> {
  if (!isTauri()) {
    const current = getStoredJson<MemoryChunk[]>('joren_memory', []);
    setStoredJson('joren_memory', current.filter((c) => c.source !== source));
    return;
  }
  await invoke('delete_memory_cmd', { source });
  const current = getStoredJson<MemoryChunk[]>('joren_memory', []);
  setStoredJson('joren_memory', current.filter((c) => c.source !== source));
}

// --- Custom Providers & Models Fetching ---
export async function fetchCustomModels(baseUrl: string, apiKey?: string): Promise<ProviderModel[]> {
  if (!isTauri()) {
    try {
      const rawUrl = baseUrl.trim().replace(/\/chat\/completions\/?$/, '').replace(/\/$/, '');
      const trimmedKey = apiKey?.trim() || '';
      const isGemini = rawUrl.includes('generativelanguage.googleapis.com') || rawUrl === 'gemini';

      let url = rawUrl;
      const headers: Record<string, string> = {};

      if (isGemini) {
        url = trimmedKey
          ? `https://generativelanguage.googleapis.com/v1beta/models?key=${encodeURIComponent(trimmedKey)}`
          : 'https://generativelanguage.googleapis.com/v1beta/models';
      } else {
        if (!url.endsWith('/models')) {
          url = url + '/models';
        }
        if (trimmedKey) {
          headers['Authorization'] = `Bearer ${trimmedKey}`;
        }
      }

      const res = await fetch(url, { headers });
      if (!res.ok) {
        throw new Error(`HTTP ${res.status}`);
      }
      const data = await res.json();
      const list = data.data || data.models || [];
      return list
        .filter((m: any) => {
          if (m.supportedGenerationMethods) {
            return m.supportedGenerationMethods.includes('generateContent');
          }
          return true;
        })
        .map((m: any) => {
          const rawId = m.id || m.name || '';
          const cleanId = rawId.replace(/^models\//, '');
          return {
            id: cleanId,
            label: m.displayName || m.name || cleanId,
          };
        });
    } catch (err: any) {
      throw new Error(err.message || 'Failed to fetch models from endpoint');
    }
  }
  return await invoke<ProviderModel[]>('fetch_custom_models', { baseUrl, apiKey: apiKey || null });
}

// --- Weather ---
export async function getWeather(lat: number, lon: number): Promise<WeatherResult> {
  if (!isTauri()) {
    return { temperature: 28.5, weather_code: 1, condition: 'Clear Sky / Sunny' };
  }
  try {
    return await invoke('get_weather', { lat, lon });
  } catch {
    return { temperature: 28.5, weather_code: 1, condition: 'Partly Cloudy' };
  }
}

export async function getBaseDir(): Promise<string> {
  if (!isTauri()) return '.';
  return await invoke('get_base_dir');
}

// --- Event Subscriptions ---
export async function onJorenEvent(callback: (envelope: EdithEventEnvelope) => void): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  try {
    return await listen<EdithEventEnvelope>('joren-event', (event) => {
      callback(event.payload);
    });
  } catch {
    return () => {};
  }
}

export const onEdithEvent = onJorenEvent;

export async function onChatChunk(callback: (chunk: string) => void): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  try {
    return await listen<string>('chat-chunk', (event) => {
      callback(event.payload);
    });
  } catch {
    return () => {};
  }
}

export async function onNavigateView(callback: (view: string) => void): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  try {
    return await listen<{ view?: string } | string>('joren-navigate-view', (event) => {
      const targetView =
        typeof event.payload === 'string'
          ? event.payload
          : event.payload?.view;
      if (targetView) {
        callback(targetView);
      }
    });
  } catch {
    return () => {};
  }
}

export async function onModelProgress(callback: (msg: string) => void): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  try {
    return await listen<string>('model-progress', (event) => {
      callback(event.payload);
    });
  } catch {
    return () => {};
  }
}

export interface ComputerControlInfo {
  control_state: 'USER_CONTROLLED' | 'AI_CONTROLLED' | 'AI_PAUSED' | 'WAITING_FOR_APPROVAL' | 'TRANSITIONING';
  last_transition: number;
  ai_task_id?: string | null;
  reason?: string | null;
}

export interface VisionStepUpdate {
  taskId: string;
  step: number;
  maxSteps: number;
  thought: string;
  action: string;
  goal: string;
}

export async function getComputerControlInfo(): Promise<ComputerControlInfo | null> {
  if (!isTauri()) return null;
  try {
    return await invoke<ComputerControlInfo>('computer_get_control_info');
  } catch {
    return null;
  }
}

export async function pauseAiComputerControl(reason?: string): Promise<ComputerControlInfo | null> {
  if (!isTauri()) return null;
  return await invoke<ComputerControlInfo>('computer_pause_ai_control', { reason });
}

export async function resumeAiComputerControl(): Promise<ComputerControlInfo | null> {
  if (!isTauri()) return null;
  return await invoke<ComputerControlInfo>('computer_resume_ai_control');
}

export async function releaseAiComputerControl(): Promise<ComputerControlInfo | null> {
  if (!isTauri()) return null;
  return await invoke<ComputerControlInfo>('computer_release_ai_control');
}

export async function onComputerControlUpdated(callback: (info: ComputerControlInfo) => void): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  try {
    return await listen<ComputerControlInfo>('computer-control-updated', (event) => {
      callback(event.payload);
    });
  } catch {
    return () => {};
  }
}

export async function onVisionStepUpdated(callback: (step: VisionStepUpdate) => void): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  try {
    return await listen<VisionStepUpdate>('joren-computer-vision-step', (event) => {
      callback(event.payload);
    });
  } catch {
    return () => {};
  }
}

export interface WakeWordEvent {
  wakeWord: string;
  transcript: string;
  trailingCommand: string;
  timestamp: number;
}

export interface WakeWordStatus {
  enabled: boolean;
  listening: boolean;
  keyword: string;
  last_triggered_ms?: number | null;
  last_transcript?: string | null;
  error?: string | null;
}

export interface ProactiveHint {
  id: string;
  category: string;
  title: string;
  message: string;
  suggested_prompt: string;
  app_name: string;
  timestamp_ms: number;
}

export interface AwarenessStatus {
  enabled: boolean;
  active_app?: string | null;
  active_title?: string | null;
  idle_seconds: number;
  quiet_reason?: string | null;
  last_hint?: ProactiveHint | null;
}

export async function getWakeWordStatus(): Promise<WakeWordStatus | null> {
  if (!isTauri()) return null;
  return await invoke<WakeWordStatus>('wake_word_get_status');
}

export async function setWakeWordEnabled(enabled: boolean): Promise<WakeWordStatus | null> {
  if (!isTauri()) return null;
  return await invoke<WakeWordStatus>('wake_word_set_enabled', { enabled });
}

export async function onWakeWord(callback: (evt: WakeWordEvent) => void): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  try {
    return await listen<WakeWordEvent>('joren-wake-word', (event) => {
      callback(event.payload);
    });
  } catch {
    return () => {};
  }
}

export async function getAwarenessStatus(): Promise<AwarenessStatus | null> {
  if (!isTauri()) return null;
  return await invoke<AwarenessStatus>('awareness_get_status');
}

export async function setAwarenessEnabled(enabled: boolean): Promise<AwarenessStatus | null> {
  if (!isTauri()) return null;
  return await invoke<AwarenessStatus>('awareness_set_enabled', { enabled });
}

export async function onProactiveHint(callback: (hint: ProactiveHint) => void): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  try {
    return await listen<ProactiveHint>('joren-proactive-hint', (event) => {
      callback(event.payload);
    });
  } catch {
    return () => {};
  }
}

export interface TownAgent {
  id: string;
  name: string;
  role: string;
  specialty: string;
  accent: string;
  status: string;
  x: number;
  y: number;
  target_x: number;
  target_y: number;
  desk_x: number;
  desk_y: number;
  current_task?: string | null;
  bubble_text?: string | null;
  last_thought?: string | null;
  tasks_completed: number;
}

export interface TownTask {
  id: string;
  title: string;
  assigned_to: string;
  status: string;
  output?: string | null;
  updated_at_ms: number;
}

export interface TownMessage {
  id: string;
  from_agent: string;
  to_agent?: string | null;
  kind: string;
  content: string;
  timestamp_ms: number;
}

export interface TownArtifact {
  id: string;
  title: string;
  kind: string;
  author_agent: string;
  content: string;
  created_at_ms: number;
}

export interface AgentTownState {
  mission_id?: string | null;
  goal?: string | null;
  status: string;
  phase: string;
  progress_pct: number;
  agents: TownAgent[];
  tasks: TownTask[];
  messages: TownMessage[];
  artifacts: TownArtifact[];
  final_summary?: string | null;
}

export async function getAgentTownState(): Promise<AgentTownState | null> {
  if (!isTauri()) return null;
  return await invoke<AgentTownState>('agent_town_get_state');
}

export async function startAgentTownMission(goal: string): Promise<AgentTownState> {
  return await invoke<AgentTownState>('agent_town_start_mission', { goal });
}

export async function sendAgentTownMessage(agentId: string, message: string): Promise<AgentTownState> {
  return await invoke<AgentTownState>('agent_town_send_message', { agentId, message });
}

export async function stopAgentTownMission(): Promise<AgentTownState> {
  return await invoke<AgentTownState>('agent_town_stop_mission');
}

export async function onAgentTownUpdated(callback: (state: AgentTownState) => void): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  try {
    return await listen<AgentTownState>('joren-agent-town-update', (event) => {
      callback(event.payload);
    });
  } catch {
    return () => {};
  }
}

// --- Browser Webview2 Multi-Tab Controller Methods ---
export async function browserCreateTab(tabId: string, url?: string, bounds?: BrowserViewportBounds, profileId?: string): Promise<BrowserTabInfo> {
  if (!isTauri()) {
    return {
      id: tabId,
      label: `edith_tab_${tabId}`,
      url: url || 'https://example.com',
      title: 'Simulated Tab',
      is_active: true,
      is_loading: false,
      can_go_back: false,
      can_go_forward: false,
      created_at: Date.now(),
      profile_id: profileId || 'profile_default',
    };
  }
  return await invoke<BrowserTabInfo>('browser_create_tab', { tabId, url, bounds, profileId });
}

export async function browserSwitchTab(tabId: string, bounds?: BrowserViewportBounds): Promise<BrowserTabInfo> {
  if (!isTauri()) {
    return {
      id: tabId,
      label: `edith_tab_${tabId}`,
      url: 'https://example.com',
      title: 'Simulated Tab',
      is_active: true,
      is_loading: false,
      can_go_back: false,
      can_go_forward: false,
      created_at: Date.now(),
    };
  }
  return await invoke<BrowserTabInfo>('browser_switch_tab', { tabId, bounds });
}

export async function browserCloseTab(tabId: string): Promise<BrowserTabInfo | null> {
  if (!isTauri()) return null;
  return await invoke<BrowserTabInfo | null>('browser_close_tab', { tabId });
}

export async function browserNavigateTab(tabId: string, url: string): Promise<string> {
  if (!isTauri()) return url;
  return await invoke<string>('browser_navigate_tab', { tabId, url });
}

export async function browserGoBackTab(tabId: string): Promise<void> {
  if (!isTauri()) return;
  return await invoke('browser_go_back_tab', { tabId });
}

export async function browserGoForwardTab(tabId: string): Promise<void> {
  if (!isTauri()) return;
  return await invoke('browser_go_forward_tab', { tabId });
}

export async function browserReloadTab(tabId: string): Promise<void> {
  if (!isTauri()) return;
  return await invoke('browser_reload_tab', { tabId });
}

export async function browserGetMultiState(): Promise<BrowserMultiStateInfo> {
  if (!isTauri()) {
    return {
      tabs: [],
      active_tab_id: null,
      is_visible: false,
    };
  }
  return await invoke<BrowserMultiStateInfo>('browser_get_multi_state');
}

export async function browserSetBoundsAll(bounds: BrowserViewportBounds): Promise<void> {
  if (!isTauri()) return;
  return await invoke('browser_set_bounds_all', { bounds });
}

export async function browserSetClippingRegion(cutouts: Array<{ x: number; y: number; width: number; height: number }>): Promise<void> {
  if (!isTauri()) return;
  return await invoke('browser_set_clipping_region', { cutouts });
}

export async function browserHideAll(): Promise<void> {
  if (!isTauri()) return;
  return await invoke('browser_hide_all');
}

export async function browserShowActive(bounds?: BrowserViewportBounds): Promise<void> {
  if (!isTauri()) return;
  return await invoke('browser_show_active', { bounds });
}

export async function browserGetTabUrl(tabId: string): Promise<string> {
  if (!isTauri()) return 'https://example.com';
  return await invoke<string>('browser_get_tab_url', { tabId });
}

export async function browserGetTabTitle(tabId: string): Promise<string> {
  if (!isTauri()) return 'Tab Title';
  return await invoke<string>('browser_get_tab_title', { tabId });
}

export async function browserGetTabVisibleText(tabId: string): Promise<string> {
  if (!isTauri()) {
    return 'Sample simulated visible text content.';
  }
  return await invoke<string>('browser_get_tab_visible_text', { tabId });
}

export async function browserObserveTab(
  tabId: string,
  scope?: string
): Promise<PageObservationSnapshot> {
  if (!isTauri()) {
    return {
      tab_id: tabId,
      url: 'https://example.com',
      title: 'Example Domain (Simulated)',
      generation: 1,
      fingerprint: 'fp_simulated_01',
      viewport: { width: 1024, height: 768, scroll_x: 0, scroll_y: 0, page_width: 1024, page_height: 768 },
      visible_text: 'Example Domain. This domain is for use in illustrative examples in documents.',
      selected_text: undefined,
      regions: [
        {
          region_type: 'main',
          label: 'Main Content',
          elements_count: 5,
        },
      ],
      headings: [
        {
          level: 1,
          text: 'Example Domain',
        },
      ],
      interactive_elements: [
        {
          id: 'id_more_info',
          tag: 'a',
          role: 'link',
          accessible_name: 'More information...',
          text: 'More information...',
          href: 'https://www.iana.org/domains/example',
          disabled: false,
          visible: true,
          interactable: true,
          value_available: true,
          bounding_box: { x: 100, y: 200, width: 150, height: 24 },
        },
      ],
      forms: [],
      links: [
        {
          text: 'More information...',
          href: 'https://www.iana.org/domains/example',
          visible: true,
          is_external: true,
        },
      ],
      timestamp: Date.now(),
    };
  }
  return await invoke<PageObservationSnapshot>('browser_observe_tab', { tabId, scope });
}

export async function browserScreenshotTab(tabId: string, bounds?: BrowserViewportBounds): Promise<ScreenshotResult> {
  if (!isTauri()) {
    return {
      tab_id: tabId,
      data_url: 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
      width: 800,
      height: 600,
    };
  }
  return await invoke<ScreenshotResult>('browser_screenshot_tab', { tabId, bounds });
}

export async function browserReopenLastClosedTab(bounds?: BrowserViewportBounds): Promise<BrowserTabInfo | null> {
  if (!isTauri()) return null;
  return await invoke<BrowserTabInfo | null>('browser_reopen_last_closed_tab', { bounds });
}

// --- Phase 4A Browser Interaction / Action Layer Methods ---
export async function browserClickElement(tabId: string, elementId: string): Promise<BrowserActionResult> {
  if (!isTauri()) {
    return {
      success: true,
      action: 'click',
      tab_id: tabId,
      element_id: elementId,
      page_changed: true,
      url_changed: false,
      resulting_url: 'https://example.com',
    };
  }
  return await invoke<BrowserActionResult>('browser_click_element', { tabId, elementId });
}

export async function browserTypeElement(
  tabId: string,
  elementId: string,
  text: string,
  clearFirst?: boolean
): Promise<BrowserActionResult> {
  if (!isTauri()) {
    return {
      success: true,
      action: 'type',
      tab_id: tabId,
      element_id: elementId,
      page_changed: true,
      url_changed: false,
      resulting_url: 'https://example.com',
    };
  }
  return await invoke<BrowserActionResult>('browser_type_element', {
    tabId,
    elementId,
    text,
    clearFirst: clearFirst ?? true,
  });
}

export async function browserScroll(
  tabId: string,
  direction: string,
  amount?: number
): Promise<BrowserActionResult> {
  if (!isTauri()) {
    return {
      success: true,
      action: `scroll_${direction}`,
      tab_id: tabId,
      page_changed: true,
      url_changed: false,
    };
  }
  return await invoke<BrowserActionResult>('browser_scroll', { tabId, direction, amount });
}

export async function browserPressKey(tabId: string, key: string): Promise<BrowserActionResult> {
  if (!isTauri()) {
    return {
      success: true,
      action: `press_key_${key}`,
      tab_id: tabId,
      page_changed: true,
      url_changed: false,
    };
  }
  return await invoke<BrowserActionResult>('browser_press_key', { tabId, key });
}

export async function browserFocusElement(tabId: string, elementId: string): Promise<BrowserActionResult> {
  if (!isTauri()) {
    return {
      success: true,
      action: 'focus',
      tab_id: tabId,
      element_id: elementId,
      page_changed: false,
      url_changed: false,
    };
  }
  return await invoke<BrowserActionResult>('browser_focus_element', { tabId, elementId });
}

export async function browserWait(
  tabId: string,
  condition: string,
  target?: string,
  timeoutMs?: number
): Promise<BrowserActionResult> {
  if (!isTauri()) {
    return {
      success: true,
      action: `wait_${condition}`,
      tab_id: tabId,
      element_id: target,
      page_changed: false,
      url_changed: false,
    };
  }
  return await invoke<BrowserActionResult>('browser_wait', { tabId, condition, target, timeoutMs });
}

export async function browserSelectOption(
  tabId: string,
  elementId: string,
  value: string
): Promise<BrowserActionResult> {
  if (!isTauri()) {
    return {
      success: true,
      action: 'select_option',
      tab_id: tabId,
      element_id: elementId,
      page_changed: true,
      url_changed: false,
    };
  }
  return await invoke<BrowserActionResult>('browser_select_option', { tabId, elementId, value });
}

// --- Legacy Phase 1 Delegate Methods ---
export async function browserCreate(url?: string, bounds?: BrowserViewportBounds): Promise<BrowserInfo> {
  if (!isTauri()) {
    return {
      is_created: true,
      is_visible: true,
      current_url: url || 'https://example.com',
      title: 'Example Domain (Simulated)',
      bounds,
    };
  }
  return await invoke<BrowserInfo>('browser_create', { url, bounds });
}

export async function browserDestroy(): Promise<void> {
  if (!isTauri()) return;
  return await invoke('browser_destroy');
}

export async function browserShow(): Promise<void> {
  if (!isTauri()) return;
  return await invoke('browser_show');
}

export async function browserHide(): Promise<void> {
  if (!isTauri()) return;
  return await invoke('browser_hide');
}

export async function browserNavigate(url: string): Promise<string> {
  if (!isTauri()) return url;
  return await invoke<string>('browser_navigate', { url });
}

export async function browserGoBack(): Promise<void> {
  if (!isTauri()) return;
  return await invoke('browser_go_back');
}

export async function browserGoForward(): Promise<void> {
  if (!isTauri()) return;
  return await invoke('browser_go_forward');
}

export async function browserReload(): Promise<void> {
  if (!isTauri()) return;
  return await invoke('browser_reload');
}

export async function browserSetBounds(bounds: BrowserViewportBounds): Promise<void> {
  if (!isTauri()) return;
  return await invoke('browser_set_bounds', { bounds });
}

export async function browserGetUrl(): Promise<string> {
  if (!isTauri()) return 'https://example.com';
  return await invoke<string>('browser_get_url');
}

export async function browserGetTitle(): Promise<string> {
  if (!isTauri()) return 'Example Domain';
  return await invoke<string>('browser_get_title');
}

export async function browserGetVisibleText(): Promise<string> {
  if (!isTauri()) {
    return 'Example Domain. This domain is for use in illustrative examples in documents.';
  }
  return await invoke<string>('browser_get_visible_text');
}

// --- Phase 4B AI Browser Tool Integration APIs ---
export async function browserGetToolDefinitions(): Promise<BrowserToolDefinition[]> {
  if (!isTauri()) {
    return [];
  }
  return await invoke<BrowserToolDefinition[]>('browser_get_tool_definitions_cmd');
}

export async function browserExecuteTool(
  toolName: string,
  argumentsObj: Record<string, any>
): Promise<BrowserToolExecutionResult> {
  if (!isTauri()) {
    return {
      success: true,
      tool_name: toolName,
      data: { simulated: true },
      duration_ms: 1,
    };
  }
  return await invoke<BrowserToolExecutionResult>('browser_execute_tool_cmd', {
    toolName,
    arguments: argumentsObj,
  });
}

// --- Phase 4C Autonomous Browser Agent APIs ---
export async function browserAgentRunTask(
  goal: string,
  maxSteps?: number,
  timeoutMs?: number
): Promise<BrowserTaskResult> {
  if (!isTauri()) {
    return {
      task_id: 'sim_task',
      status: 'Completed',
      goal,
      summary: 'Simulated task execution in non-Tauri mode.',
      steps_taken: 1,
      duration_ms: 100,
      final_tab_id: 'tab_a',
    };
  }
  return await invoke<BrowserTaskResult>('browser_agent_run_task', {
    goal,
    maxSteps,
    timeoutMs,
  });
}

export async function browserAgentCancelTask(taskId: string): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_agent_cancel_task', { taskId });
}

export async function browserAgentGetCurrentTask(): Promise<BrowserTaskState | null> {
  if (!isTauri()) return null;
  return await invoke<BrowserTaskState | null>('browser_agent_get_current_task');
}

// --- Phase 5.3 Browser Action Risk & Safety Engine APIs ---
export async function browserAssessActionRisk(
  context: BrowserActionContext
): Promise<BrowserRiskAssessment> {
  if (!isTauri()) {
    return {
      risk_level: 'LOW',
      decision: 'ALLOW',
      policy_code: 'SAFE_INTERACTION',
      reason: 'Simulated assessment in web preview mode.',
      user_explanation: 'Action permitted.',
    };
  }
  return await invoke<BrowserRiskAssessment>('browser_assess_action_risk', { context });
}

export async function browserGetRiskAuditLog(): Promise<BrowserRiskAuditEntry[]> {
  if (!isTauri()) return [];
  return await invoke<BrowserRiskAuditEntry[]>('browser_get_risk_audit_log');
}

export async function browserResolveActionApproval(
  approvalId: string,
  decision: string
): Promise<PendingBrowserActionApproval> {
  if (!isTauri()) {
    return {
      approval_id: approvalId,
      context: { tool_name: 'browser_click', tab_id: 'tab_a' },
      assessment: {
        risk_level: 'HIGH',
        decision: 'REQUIRE_APPROVAL',
        policy_code: 'DESTRUCTIVE_ACTION',
        reason: 'Simulated',
        user_explanation: 'Simulated approval resolution.',
      },
      created_at: Date.now(),
      status: decision,
    };
  }
  return await invoke<PendingBrowserActionApproval>('browser_resolve_action_approval', {
    approvalId,
    decision,
  });
}

// --- Phase 5.4 Autonomous Multi-Tab Task Orchestration APIs ---
export async function browserOrchestratorRunTask(
  goal: string,
  subtaskGoals?: string[],
  globalMaxSteps?: number,
  timeoutMs?: number
): Promise<BrowserOrchestrationResult> {
  if (!isTauri()) {
    return {
      orchestration_id: 'sim_orch_1',
      status: 'COMPLETED',
      goal,
      subtask_results: [
        {
          work_id: 'work_1',
          tab_id: 'tab_a',
          status: 'COMPLETED',
          summary: 'Simulated subtask 1 completed.',
          evidence: ['Title: Simulated'],
          steps_taken: 1,
          started_at: Date.now() - 50,
          completed_at: Date.now(),
          duration_ms: 50,
        },
      ],
      combined_summary: 'Master Goal completed in simulated environment.',
      completed_count: 1,
      failed_count: 0,
      duration_ms: 100,
    };
  }
  return await invoke<BrowserOrchestrationResult>('browser_orchestrator_run_task', {
    goal,
    subtaskGoals,
    globalMaxSteps,
    timeoutMs,
  });
}

export async function browserOrchestratorCancelTask(orchestrationId: string): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_orchestrator_cancel_task', { orchestrationId });
}

export async function browserOrchestratorGetCurrentTask(): Promise<BrowserOrchestrationTask | null> {
  if (!isTauri()) return null;
  return await invoke<BrowserOrchestrationTask | null>('browser_orchestrator_get_current_task');
}

// --- Phase 5.5 Human <-> AI Browser Control / Takeover APIs ---
export async function browserRequestAiControl(tabId: string, taskId?: string): Promise<TabControlInfo> {
  if (!isTauri()) {
    return {
      tab_id: tabId,
      control_state: 'AI_CONTROLLED',
      last_transition: Date.now(),
      ai_task_id: taskId,
      reason: 'Simulated AI control',
    };
  }
  return await invoke<TabControlInfo>('browser_request_ai_control', { tabId, taskId });
}

export async function browserTakeoverTab(tabId: string, reason?: string): Promise<TabControlInfo> {
  if (!isTauri()) {
    return {
      tab_id: tabId,
      control_state: 'USER_CONTROLLED',
      last_transition: Date.now(),
      ai_task_id: undefined,
      reason: reason || 'Simulated human takeover',
    };
  }
  return await invoke<TabControlInfo>('browser_takeover_tab', { tabId, reason });
}

export async function browserReleaseAiControl(tabId: string): Promise<TabControlInfo> {
  if (!isTauri()) {
    return {
      tab_id: tabId,
      control_state: 'USER_CONTROLLED',
      last_transition: Date.now(),
      ai_task_id: undefined,
      reason: 'Simulated AI release',
    };
  }
  return await invoke<TabControlInfo>('browser_release_ai_control', { tabId });
}

export async function browserPauseAiControl(tabId: string): Promise<TabControlInfo> {
  if (!isTauri()) {
    return {
      tab_id: tabId,
      control_state: 'AI_PAUSED',
      last_transition: Date.now(),
      ai_task_id: undefined,
      reason: 'Simulated AI pause',
    };
  }
  return await invoke<TabControlInfo>('browser_pause_ai_control', { tabId });
}

export async function browserResumeAiControl(tabId: string): Promise<TabControlInfo> {
  if (!isTauri()) {
    return {
      tab_id: tabId,
      control_state: 'AI_CONTROLLED',
      last_transition: Date.now(),
      ai_task_id: undefined,
      reason: 'Simulated AI resume',
    };
  }
  return await invoke<TabControlInfo>('browser_resume_ai_control', { tabId });
}

export async function browserGetTabControlInfo(tabId: string): Promise<TabControlInfo> {
  if (!isTauri()) {
    return {
      tab_id: tabId,
      control_state: 'USER_CONTROLLED',
      last_transition: Date.now(),
      ai_task_id: undefined,
      reason: 'Default user control',
    };
  }
  return await invoke<TabControlInfo>('browser_get_tab_control_info', { tabId });
}

export async function browserGetAllTabControls(): Promise<TabControlInfo[]> {
  if (!isTauri()) return [];
  return await invoke<TabControlInfo[]>('browser_get_all_tab_controls');
}

// --- Phase 5.6A Browser History & Bookmarks APIs ---
export async function browserHistoryAdd(
  url: string,
  title: string,
  tabId?: string
): Promise<BrowserHistoryEntry> {
  if (!isTauri()) {
    return {
      id: 'mock-' + Date.now(),
      url,
      title: title || url,
      visited_at: Date.now(),
      tab_id: tabId,
      visit_count: 1,
      last_visited_at: Date.now(),
    };
  }
  return await invoke<BrowserHistoryEntry>('browser_history_add', { url, title, tabId });
}

export async function browserHistoryGetRecent(limit?: number): Promise<BrowserHistoryEntry[]> {
  if (!isTauri()) return [];
  return await invoke<BrowserHistoryEntry[]>('browser_history_get_recent', { limit });
}

export async function browserHistorySearch(query: string, limit?: number): Promise<BrowserHistoryEntry[]> {
  if (!isTauri()) return [];
  return await invoke<BrowserHistoryEntry[]>('browser_history_search', { query, limit });
}

export async function browserHistoryDelete(id: string): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_history_delete', { id });
}

export async function browserHistoryClear(): Promise<number> {
  if (!isTauri()) return 0;
  return await invoke<number>('browser_history_clear');
}

export async function browserBookmarkAdd(
  title: string,
  url: string,
  folderId?: string,
  favicon?: string
): Promise<BrowserBookmark> {
  if (!isTauri()) {
    return {
      id: 'bm-' + Date.now(),
      title,
      url,
      folder_id: folderId,
      favicon,
      created_at: Date.now(),
      updated_at: Date.now(),
    };
  }
  return await invoke<BrowserBookmark>('browser_bookmark_add', { title, url, folderId, favicon });
}

export async function browserBookmarkUpdate(
  id: string,
  title: string,
  url: string,
  folderId?: string
): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_bookmark_update', { id, title, url, folderId });
}

export async function browserBookmarkDelete(id: string): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_bookmark_delete', { id });
}

export async function browserBookmarksList(): Promise<BrowserBookmark[]> {
  if (!isTauri()) return [];
  return await invoke<BrowserBookmark[]>('browser_bookmarks_list');
}

export async function browserBookmarksSearch(query: string): Promise<BrowserBookmark[]> {
  if (!isTauri()) return [];
  return await invoke<BrowserBookmark[]>('browser_bookmarks_search', { query });
}

export async function browserBookmarkIsBookmarked(url: string): Promise<boolean> {
  if (!isTauri()) return false;
  return await invoke<boolean>('browser_bookmark_is_bookmarked', { url });
}

export async function browserBookmarkCreateFolder(name: string, parentId?: string): Promise<BrowserBookmarkFolder> {
  if (!isTauri()) {
    return {
      id: 'folder-' + Date.now(),
      name,
      parent_id: parentId,
      created_at: Date.now(),
    };
  }
  return await invoke<BrowserBookmarkFolder>('browser_bookmark_create_folder', { name, parentId });
}

export async function browserBookmarkDeleteFolder(folderId: string): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_bookmark_delete_folder', { folderId });
}

// --- Phase 5.6B Browser Download Manager Tauri Methods ---
export async function browserDownloadStart(
  url: string,
  tabId?: string,
  suggestedFilename?: string
): Promise<BrowserDownload> {
  if (!isTauri()) {
    return {
      id: 'mock-dl-' + Date.now(),
      url,
      filename: suggestedFilename || 'mock_file.bin',
      suggested_filename: suggestedFilename || 'mock_file.bin',
      destination: '/mock/downloads/' + (suggestedFilename || 'mock_file.bin'),
      received_bytes: 0,
      progress: 0,
      status: 'DOWNLOADING',
      started_at: Date.now(),
      tab_id: tabId,
    };
  }
  return await invoke<BrowserDownload>('browser_download_start', {
    url,
    tabId,
    suggestedFilename,
  });
}

export async function browserDownloadCancel(downloadId: string): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_download_cancel', { downloadId });
}

export async function browserDownloadList(limit?: number): Promise<BrowserDownload[]> {
  if (!isTauri()) return [];
  return await invoke<BrowserDownload[]>('browser_download_list', { limit });
}

export async function browserDownloadGet(downloadId: string): Promise<BrowserDownload | null> {
  if (!isTauri()) return null;
  return await invoke<BrowserDownload | null>('browser_download_get', { downloadId });
}

export async function browserDownloadDeleteRecord(downloadId: string): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_download_delete_record', { downloadId });
}

export async function browserDownloadClearRecords(): Promise<number> {
  if (!isTauri()) return 0;
  return await invoke<number>('browser_download_clear_records');
}

export async function browserDownloadShowInFolder(downloadId: string): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_download_show_in_folder', { downloadId });
}

export async function browserDownloadOpenFile(downloadId: string): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_download_open_file', { downloadId });
}

// --- Phase 5.6C: Browser Profile Manager Methods ---
export async function browserProfilesList(): Promise<BrowserProfile[]> {
  if (!isTauri()) {
    return [
      {
        id: 'profile_default',
        name: 'Default Profile',
        profile_type: 'DEFAULT',
        user_data_dir: 'profiles/profile_default',
        created_at: 1700000000000,
        updated_at: 1700000000000,
        is_default: true,
        is_active: true,
      },
    ];
  }
  return await invoke<BrowserProfile[]>('browser_profiles_list');
}

export async function browserProfileGet(profileId: string): Promise<BrowserProfile | null> {
  if (!isTauri()) return null;
  return await invoke<BrowserProfile | null>('browser_profile_get', { profileId });
}

export async function browserProfileCreate(name: string, profileType?: string): Promise<BrowserProfile> {
  if (!isTauri()) {
    return {
      id: `profile_${Date.now()}`,
      name,
      profile_type: (profileType as any) || 'USER',
      user_data_dir: `profiles/profile_${Date.now()}`,
      created_at: Date.now(),
      updated_at: Date.now(),
      is_default: false,
      is_active: false,
    };
  }
  return await invoke<BrowserProfile>('browser_profile_create', { name, profileType });
}

export async function browserProfileSwitch(profileId: string): Promise<BrowserProfile> {
  if (!isTauri()) {
    return {
      id: profileId,
      name: 'Switched Profile',
      profile_type: 'USER',
      user_data_dir: `profiles/${profileId}`,
      created_at: Date.now(),
      updated_at: Date.now(),
      is_default: profileId === 'profile_default',
      is_active: true,
    };
  }
  return await invoke<BrowserProfile>('browser_profile_switch', { profileId });
}

export async function browserProfileRename(profileId: string, newName: string): Promise<BrowserProfile> {
  if (!isTauri()) {
    return {
      id: profileId,
      name: newName,
      profile_type: 'USER',
      user_data_dir: `profiles/${profileId}`,
      created_at: Date.now(),
      updated_at: Date.now(),
      is_default: profileId === 'profile_default',
      is_active: true,
    };
  }
  return await invoke<BrowserProfile>('browser_profile_rename', { profileId, newName });
}

export async function browserProfileDelete(profileId: string): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_profile_delete', { profileId });
}

export async function browserProfileCreateTemporary(taskId: string): Promise<BrowserProfile> {
  if (!isTauri()) {
    return {
      id: `agent_${taskId}`,
      name: `AI Task ${taskId}`,
      profile_type: 'AGENT_TEMPORARY',
      user_data_dir: `temporary/agent_${taskId}`,
      created_at: Date.now(),
      updated_at: Date.now(),
      is_default: false,
      is_active: false,
    };
  }
  return await invoke<BrowserProfile>('browser_profile_create_temporary', { taskId });
}

export async function browserProfileCleanupTemporary(profileId: string): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_profile_cleanup_temporary', { profileId });
}

// ============================================================================
// Phase 5.6D: Tab UX, Pinning, Duplication, Session Restore Invocations
// ============================================================================

export async function browserDuplicateTab(tabId: string, bounds?: BrowserViewportBounds): Promise<BrowserTabInfo> {
  if (!isTauri()) {
    return {
      id: `tab_${Date.now()}`,
      label: `tab_${Date.now()}`,
      url: 'https://example.com',
      title: 'Duplicated Tab',
      is_active: true,
      is_loading: false,
      can_go_back: false,
      can_go_forward: false,
      created_at: Date.now(),
      is_pinned: false,
    };
  }
  return await invoke<BrowserTabInfo>('browser_duplicate_tab', { tabId, bounds });
}

export async function browserTogglePinTab(tabId: string): Promise<BrowserTabInfo> {
  if (!isTauri()) {
    return {
      id: tabId,
      label: tabId,
      url: 'https://example.com',
      title: 'Pinned Tab',
      is_active: true,
      is_loading: false,
      can_go_back: false,
      can_go_forward: false,
      created_at: Date.now(),
      is_pinned: true,
    };
  }
  return await invoke<BrowserTabInfo>('browser_toggle_pin_tab', { tabId });
}

export async function browserCloseOtherTabs(tabId: string): Promise<string[]> {
  if (!isTauri()) return [];
  return await invoke<string[]>('browser_close_other_tabs', { tabId });
}

export async function browserCloseTabsToRight(tabId: string): Promise<string[]> {
  if (!isTauri()) return [];
  return await invoke<string[]>('browser_close_tabs_to_right', { tabId });
}

export async function browserSaveSession(): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_save_session');
}

export async function browserRestoreSession(bounds?: BrowserViewportBounds): Promise<BrowserTabInfo[]> {
  if (!isTauri()) return [];
  return await invoke<BrowserTabInfo[]>('browser_restore_session', { bounds });
}

export async function browserRunStartupRecovery(): Promise<RecoveryReport> {
  if (!isTauri()) {
    return {
      recovered_tabs: 0,
      skipped_tabs: 0,
      repaired_groups: 0,
      invalidated_approvals: 0,
      interrupted_downloads: 0,
      interrupted_agent_tasks: 0,
      profile_issues: [],
      database_issues: [],
      recovery_time_ms: 2,
      notice: null,
    };
  }
  return await invoke<RecoveryReport>('browser_run_startup_recovery');
}

// --- Phase 5.6E Privacy & Content Blocking IPC ---

export async function browserPrivacyGetStatus(
  tabId?: string,
  profileId?: string
): Promise<PrivacyStatus> {
  if (!isTauri()) {
    return {
      enabled: true,
      block_ads: true,
      block_trackers: true,
      send_dnt: true,
      send_gpc: true,
      total_rules_loaded: 48,
      allowlisted_domains: [],
      tab_stats: tabId
        ? {
            tab_id: tabId,
            blocked_ads: 0,
            blocked_trackers: 0,
            blocked_total: 0,
            current_origin: '',
            is_site_allowlisted: false,
          }
        : undefined,
    };
  }
  return await invoke<PrivacyStatus>('browser_privacy_get_status', {
    tabId,
    profileId,
  });
}

export async function browserPrivacyToggleProtection(
  enabled: boolean,
  profileId?: string
): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_privacy_toggle_protection', {
    enabled,
    profileId,
  });
}

export async function browserPrivacyAllowlistDomain(
  domain: string,
  profileId?: string
): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_privacy_allowlist_domain', {
    domain,
    profileId,
  });
}

export async function browserPrivacyRemoveAllowlist(
  domain: string,
  profileId?: string
): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_privacy_remove_allowlist', {
    domain,
    profileId,
  });
}

export async function browserPrivacyAddBlockRule(
  pattern: string,
  ruleType?: string,
  category?: string,
  profileId?: string
): Promise<string> {
  if (!isTauri()) return 'mock_rule_' + Date.now();
  return await invoke<string>('browser_privacy_add_block_rule', {
    pattern,
    ruleType,
    category,
    profileId,
  });
}

export async function browserPrivacyRemoveBlockRule(
  ruleId: string
): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_privacy_remove_block_rule', {
    ruleId,
  });
}

export async function browserPrivacyListRules(
  profileId?: string
): Promise<PrivacyRule[]> {
  if (!isTauri()) return [];
  return await invoke<PrivacyRule[]>('browser_privacy_list_rules', {
    profileId,
  });
}

export async function browserPrivacyGetTabStats(
  tabId: string
): Promise<TabPrivacyStats> {
  if (!isTauri()) {
    return {
      tab_id: tabId,
      blocked_ads: 0,
      blocked_trackers: 0,
      blocked_total: 0,
      current_origin: '',
      is_site_allowlisted: false,
    };
  }
  return await invoke<TabPrivacyStats>('browser_privacy_get_tab_stats', {
    tabId,
  });
}

export async function browserPrivacyResetStats(
  tabId: string
): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_privacy_reset_stats', { tabId });
}

// --- Phase 5.6F-A Advanced Browser Utilities IPC ---

export async function browserFindInPage(
  tabId: string,
  query: string,
  forward?: boolean,
  caseSensitive?: boolean
): Promise<FindResult> {
  if (!isTauri()) {
    return {
      query,
      match_found: !!query,
      matches_count: query ? 1 : 0,
      active_match_ordinal: query ? 1 : 0,
    };
  }
  return await invoke<FindResult>('browser_find_in_page', {
    tabId,
    query,
    forward,
    caseSensitive,
  });
}

export async function browserClearFind(tabId: string): Promise<boolean> {
  if (!isTauri()) return true;
  return await invoke<boolean>('browser_clear_find', { tabId });
}

export async function browserZoomSet(
  tabId: string,
  level: number
): Promise<number> {
  if (!isTauri()) return level;
  return await invoke<number>('browser_zoom_set', { tabId, level });
}

export async function browserZoomIn(tabId: string): Promise<number> {
  if (!isTauri()) return 1.1;
  return await invoke<number>('browser_zoom_in', { tabId });
}

export async function browserZoomOut(tabId: string): Promise<number> {
  if (!isTauri()) return 0.9;
  return await invoke<number>('browser_zoom_out', { tabId });
}

export async function browserZoomReset(tabId: string): Promise<number> {
  if (!isTauri()) return 1.0;
  return await invoke<number>('browser_zoom_reset', { tabId });
}

export async function browserPrintTab(tabId: string): Promise<boolean> {
  if (!isTauri()) {
    window.print();
    return true;
  }
  return await invoke<boolean>('browser_print_tab', { tabId });
}

export async function browserOpenLinkTab(
  url: string,
  sourceTabId?: string,
  bounds?: BrowserViewportBounds
): Promise<BrowserTabInfo> {
  if (!isTauri()) {
    return {
      id: `tab_${Date.now()}`,
      label: 'tab_link',
      url,
      title: url,
      is_active: true,
      is_loading: false,
      can_go_back: false,
      can_go_forward: false,
      created_at: Date.now(),
      zoom_level: 1.0,
    };
  }
  return await invoke<BrowserTabInfo>('browser_open_link_tab', {
    url,
    sourceTabId,
    bounds,
  });
}

// --- Phase 5.6F-B: Save Page + PDF + Reader Mode ---

export async function browserSavePageHtml(tabId: string, customFilename?: string): Promise<string> {
  if (!isTauri()) {
    return 'C:\\Users\\User\\Downloads\\mock_saved_page.html';
  }
  return await invoke<string>('browser_save_page_html', { tabId, customFilename });
}

export async function browserReaderExtract(tabId: string): Promise<ReaderDocument> {
  if (!isTauri()) {
    return {
      tab_id: tabId,
      url: 'https://example.com',
      title: 'Mock Reader Article',
      byline: 'Joren Intelligence',
      published_time: new Date().toLocaleDateString(),
      excerpt: 'Extracted mock reader document content.',
      content_html: '<p>This is a simulated reader view article extracted cleanly without external scripts.</p>',
      text_content: 'This is a simulated reader view article extracted cleanly without external scripts.',
      word_count: 14,
      reading_time_minutes: 1,
      images: [],
      extracted_at: Date.now(),
    };
  }
  return await invoke<ReaderDocument>('browser_reader_extract', { tabId });
}

export async function browserReaderModeEnter(tabId: string): Promise<ReaderDocument> {
  if (!isTauri()) {
    return browserReaderExtract(tabId);
  }
  return await invoke<ReaderDocument>('browser_reader_mode_enter', { tabId });
}

export async function browserReaderModeExit(tabId: string): Promise<boolean> {
  if (!isTauri()) {
    return true;
  }
  return await invoke<boolean>('browser_reader_mode_exit', { tabId });
}

export async function browserReaderModeGet(tabId: string): Promise<ReaderDocument | null> {
  if (!isTauri()) {
    return null;
  }
  return await invoke<ReaderDocument | null>('browser_reader_mode_get', { tabId });
}

// --- Phase 5.6F-C: Tab Groups & Advanced Tab Management ---

export async function browserTabGroupCreate(
  name: string,
  profileId?: string,
  color?: string
): Promise<BrowserTabGroup> {
  if (!isTauri()) {
    return {
      id: `group_${Date.now()}`,
      profile_id: profileId || 'profile_default',
      name,
      color: color || 'blue',
      is_collapsed: false,
      position: 0,
      created_at: Date.now(),
      updated_at: Date.now(),
    };
  }
  return await invoke<BrowserTabGroup>('browser_tab_group_create', { name, profileId, color });
}

export async function browserTabGroupRename(
  groupId: string,
  name: string,
  color?: string
): Promise<BrowserTabGroup> {
  if (!isTauri()) {
    return {
      id: groupId,
      profile_id: 'profile_default',
      name,
      color: color || 'blue',
      is_collapsed: false,
      position: 0,
      created_at: Date.now(),
      updated_at: Date.now(),
    };
  }
  return await invoke<BrowserTabGroup>('browser_tab_group_rename', { groupId, name, color });
}

export async function browserTabGroupDelete(groupId: string): Promise<boolean> {
  if (!isTauri()) {
    return true;
  }
  return await invoke<boolean>('browser_tab_group_delete', { groupId });
}

export async function browserTabGroupList(profileId?: string): Promise<BrowserTabGroup[]> {
  if (!isTauri()) {
    return [];
  }
  return await invoke<BrowserTabGroup[]>('browser_tab_group_list', { profileId });
}

export async function browserTabGroupSetCollapsed(
  groupId: string,
  isCollapsed: boolean
): Promise<boolean> {
  if (!isTauri()) {
    return true;
  }
  return await invoke<boolean>('browser_tab_group_set_collapsed', { groupId, isCollapsed });
}

export async function browserTabGroupMoveTab(
  tabId: string,
  groupId: string
): Promise<BrowserTabInfo> {
  if (!isTauri()) {
    return {
      id: tabId,
      label: 'tab_sim',
      url: 'https://example.com',
      title: 'Example',
      is_active: true,
      is_loading: false,
      can_go_back: false,
      can_go_forward: false,
      created_at: Date.now(),
      group_id: groupId,
    };
  }
  return await invoke<BrowserTabInfo>('browser_tab_group_move_tab', { tabId, groupId });
}

export async function browserTabGroupRemoveTab(tabId: string): Promise<BrowserTabInfo> {
  if (!isTauri()) {
    return {
      id: tabId,
      label: 'tab_sim',
      url: 'https://example.com',
      title: 'Example',
      is_active: true,
      is_loading: false,
      can_go_back: false,
      can_go_forward: false,
      created_at: Date.now(),
      group_id: null,
    };
  }
  return await invoke<BrowserTabInfo>('browser_tab_group_remove_tab', { tabId });
}

export async function browserTabGroupReorder(groupIds: string[]): Promise<boolean> {
  if (!isTauri()) {
    return true;
  }
  return await invoke<boolean>('browser_tab_group_reorder', { groupIds });
}

export async function browserTabGroupCloseTabs(groupId: string): Promise<string[]> {
  if (!isTauri()) {
    return [];
  }
  return await invoke<string[]>('browser_tab_group_close_tabs', { groupId });
}

// --- Phase 8 Runtime State & Self-Knowledge APIs ---

export interface RuntimeStatusSummary {
  session_id?: string | null;
  active_turn_id?: string | null;
  autonomy_state: string;
  security_mode: string;
  policy_version?: number;
  active_task_count?: number;
  active_tasks_count?: number;
  active_execution_count?: number;
  active_tool_executions_count?: number;
  pending_approval_count?: number;
  active_provider?: string;
  active_model?: string;
  uptime_seconds: number;
  voice?: {
    state?: string;
    active_session_id?: string | null;
    is_speaking?: boolean;
    is_listening?: boolean;
    current_input_device?: string | null;
    current_output_device?: string | null;
  } | null;
  timestamp?: string;
  has_active_turns?: boolean;
  active_turn_ids?: string[];
}

export interface ToolDomainSummary {
  domain: string;
  count: number;
  tools: string[];
}

export interface CapabilitiesSummary {
  domains: ToolDomainSummary[];
  total_tools: number;
  providers_available: string[];
  active_provider: string | null;
  policy_mode: string;
  supports_browser_control: boolean;
  supports_computer_control: boolean;
  supports_self_inspection: boolean;
}

export async function runtimeGetStatus(): Promise<RuntimeStatusSummary | null> {
  if (!isTauri()) {
    return {
      autonomy_state: 'idle',
      active_tasks_count: 0,
      active_tool_executions_count: 0,
      has_active_turns: false,
      active_turn_ids: [],
      security_mode: 'Standard',
      uptime_seconds: 42,
      timestamp: new Date().toISOString(),
    };
  }
  try {
    return await invoke<RuntimeStatusSummary>('runtime_get_status');
  } catch (err) {
    console.error('Failed to get runtime status:', err);
    return null;
  }
}

export interface TaskSnapshot {
  task_id: string;
  task_type: string;
  owner: string;
  goal: string;
  status: string;
  progress: {
    step: number;
    max_steps: number;
    status_text: string;
  };
  created_at_ms: number;
  started_at_ms?: number | null;
  completed_at_ms?: number | null;
  error?: string | null;
  result_summary?: string | null;
}

export async function taskListActive(): Promise<TaskSnapshot[]> {
  if (!isTauri()) {
    return [];
  }
  try {
    return await invoke<TaskSnapshot[]>('task_list_active');
  } catch (err) {
    console.error('Failed to list active tasks:', err);
    return [];
  }
}

export async function runtimeGetCapabilities(): Promise<CapabilitiesSummary | null> {
  if (!isTauri()) {
    return {
      domains: [
        { domain: 'edith', count: 11, tools: ['edith.get_status', 'edith.get_capabilities'] },
      ],
      total_tools: 11,
      providers_available: ['simulated'],
      active_provider: 'simulated',
      policy_mode: 'Standard',
      supports_browser_control: true,
      supports_computer_control: true,
      supports_self_inspection: true,
    };
  }
  try {
    return await invoke<CapabilitiesSummary>('runtime_get_capabilities');
  } catch (err) {
    console.error('Failed to get runtime capabilities:', err);
    return null;
  }
}

export interface AudioDeviceInfo {
  id: string;
  opaque_id: string;
  name: string;
  is_default: boolean;
  sample_rates: number[];
  channels: number;
}

export interface AudioDevicesSummary {
  input_devices: AudioDeviceInfo[];
  output_devices: AudioDeviceInfo[];
  active_input_id?: string;
  active_output_id?: string;
}

export interface DuplexVoiceState {
  session: 'disabled' | 'idle' | 'connecting' | 'connected' | 'reconnecting' | 'fallback' | 'error';
  input: 'inactive' | 'listening_ambient' | 'user_speaking' | 'muted';
  output: 'silent' | 'assistant_speaking' | 'interrupted_ducking';
  processing: 'idle' | 'model_inferring' | 'model_streaming' | 'tool_executing';
  active_turn_id?: string;
  generation_id: number;
}

export interface VoiceStatusSummary {
  is_active: boolean;
  mode?: string;
  state: string;
  session_id?: string;
  active_turn_id?: string;
  stt_provider: string;
  tts_provider: string;
  realtime_provider?: string;
  transport_type?: string;
  reconnect_attempt?: number;
  is_muted: boolean;
  last_error?: string;
  duplex_state?: DuplexVoiceState;
  active_input_device_id?: string;
  active_output_device_id?: string;
  active_input_device_name?: string;
  active_output_device_name?: string;
}

export async function voiceSessionStart(conversationId: string): Promise<string> {
  if (!isTauri()) {
    return 'browser-voice-session-' + Date.now();
  }
  return await invoke<string>('voice_session_start', { conversationId });
}

export async function voiceSessionSubmitTranscript(
  sessionId: string,
  transcript: string,
  confidence?: number,
  language?: string,
  providerId?: string,
  modelId?: string,
  appSettings?: Record<string, any>
): Promise<string> {
  if (!isTauri()) {
    return 'Browser simulated response for voice transcript: ' + transcript;
  }
  return await invoke<string>('voice_session_submit_transcript', {
    sessionId,
    transcript,
    confidence,
    language,
    providerId,
    modelId,
    appSettings,
  });
}

export async function voiceSessionCancel(sessionId: string, reason?: string): Promise<void> {
  if (!isTauri()) return;
  try {
    await invoke('voice_session_cancel', { sessionId, reason });
  } catch (e) {
    console.warn('Failed to cancel voice session:', e);
  }
}

export async function voiceStopPlayback(): Promise<void> {
  if (!isTauri()) {
    if ('speechSynthesis' in window) {
      window.speechSynthesis.cancel();
    }
    return;
  }
  try {
    await invoke('voice_stop_playback');
  } catch (e) {
    console.warn('Failed to stop voice playback:', e);
  }
}

export async function voiceGetStatus(): Promise<VoiceStatusSummary | null> {
  if (!isTauri()) {
    return {
      is_active: false,
      mode: 'fallback',
      state: 'idle',
      stt_provider: 'browser-speech-api',
      tts_provider: 'browser-speech-synthesis',
      is_muted: false,
    };
  }
  try {
    return await invoke<VoiceStatusSummary>('voice_get_status');
  } catch (e) {
    console.warn('Failed to get voice status:', e);
    return null;
  }
}

export async function realtimeVoiceStart(
  conversationId: string,
  providerId?: string,
  model?: string,
  screenShare?: boolean
): Promise<string> {
  if (!isTauri()) {
    return 'browser-realtime-session-' + Date.now();
  }
  return await invoke<string>('realtime_voice_start', {
    conversationId,
    providerId,
    modelId: model,
    screenShare,
  });
}

export async function realtimeVoiceStop(): Promise<void> {
  if (!isTauri()) return;
  try {
    await invoke('realtime_voice_stop');
  } catch (e) {
    console.warn('Failed to stop realtime voice:', e);
  }
}

export async function realtimeVoiceSetScreenShare(enabled: boolean): Promise<boolean> {
  if (!isTauri()) return enabled;
  try {
    const res = await invoke<boolean>('realtime_voice_set_screen_share', { enabled });
    return typeof res === 'boolean' ? res : enabled;
  } catch (e) {
    console.warn('realtime_voice_set_screen_share failed:', e);
    throw e;
  }
}

export async function realtimeVoiceSendText(text: string): Promise<void> {
  if (!isTauri()) return;
  await invoke('realtime_voice_send_text', { text });
}

export async function realtimeVoiceStatus(): Promise<LiveSessionStatus> {
  if (!isTauri()) {
    return {
      active: false,
      state: 'idle',
      provider: 'gemini',
      model: null,
      screenShare: false,
      sessionId: null,
      latencyMs: null,
      lastError: null,
    };
  }
  try {
    const raw = await invoke<any>('realtime_voice_status');
    return {
      active: Boolean(raw?.active ?? raw?.is_active),
      state: raw?.state || (raw?.is_active ? 'listening' : 'idle'),
      provider: raw?.provider || raw?.realtime_provider || 'gemini',
      model: raw?.model || null,
      mode: raw?.mode ?? null,
      screenShare: Boolean(raw?.screenShare ?? raw?.screen_share ?? false),
      sessionId: raw?.sessionId ?? raw?.session_id ?? null,
      latencyMs: raw?.latencyMs ?? raw?.latency_ms ?? null,
      framesSent: Number(raw?.framesSent ?? raw?.frames_sent ?? 0),
      framesSkipped: Number(raw?.framesSkipped ?? raw?.frames_skipped ?? 0),
      lastError: raw?.lastError ?? raw?.last_error ?? raw?.error ?? null,
    };
  } catch {
    const fallback = await realtimeVoiceGetStatus();
    return {
      active: Boolean(fallback?.is_active),
      state: fallback?.is_active ? 'listening' : 'idle',
      provider: fallback?.realtime_provider || 'gemini',
      model: null,
      screenShare: false,
      sessionId: fallback?.session_id ?? null,
      latencyMs: null,
      lastError: fallback?.last_error ?? null,
    };
  }
}

export async function realtimeVoiceGetStatus(): Promise<VoiceStatusSummary | null> {
  if (!isTauri()) {
    return {
      is_active: false,
      mode: 'realtime',
      state: 'idle',
      stt_provider: 'realtime_audio',
      tts_provider: 'gemini-live',
      is_muted: false,
    };
  }
  try {
    return await invoke<VoiceStatusSummary>('realtime_voice_get_status');
  } catch (e) {
    console.warn('Failed to get realtime voice status:', e);
    return null;
  }
}

// --- Skydive Overlay Commands ---
export async function overlayDraw(shapes: OverlayDrawShape[]): Promise<OverlayStatus> {
  if (!isTauri()) {
    return {
      visible: shapes.length > 0,
      activeShapes: shapes.length,
      numbersShown: false,
      excludedFromCapture: true,
    };
  }
  const res = await invoke<any>('overlay_draw', { commands: shapes });
  return {
    visible: Boolean(res?.visible ?? res?.active ?? shapes.length > 0),
    activeShapes: Number(
      res?.activeShapes ??
        res?.active_shapes ??
        res?.shape_count ??
        res?.applied ??
        res?.count ??
        res?.drawn ??
        shapes.length
    ),
    numbersShown: Boolean(res?.numbersShown ?? res?.numbers_shown ?? false),
    excludedFromCapture: Boolean(
      res?.excludedFromCapture ??
        res?.excluded_from_capture ??
        res?.exclude_from_capture ??
        true
    ),
    error: res?.error ?? null,
  };
}

export async function overlayClear(): Promise<OverlayStatus> {
  if (!isTauri()) {
    return {
      visible: false,
      activeShapes: 0,
      numbersShown: false,
      excludedFromCapture: true,
    };
  }
  try {
    const res = await invoke<any>('overlay_clear');
    return {
      visible: Boolean(res?.visible ?? res?.active ?? false),
      activeShapes: Number(
        res?.activeShapes ??
          res?.active_shapes ??
          res?.shape_count ??
          res?.applied ??
          res?.count ??
          0
      ),
      numbersShown: Boolean(res?.numbersShown ?? res?.numbers_shown ?? false),
      excludedFromCapture: Boolean(
        res?.excludedFromCapture ??
          res?.excluded_from_capture ??
          res?.exclude_from_capture ??
          true
      ),
      error: res?.error ?? null,
    };
  } catch {
    return {
      visible: false,
      activeShapes: 0,
      numbersShown: false,
      excludedFromCapture: true,
    };
  }
}

export async function overlayShowNumbers(enabled: boolean, maxCount = 48): Promise<OverlayStatus> {
  if (!isTauri()) {
    return {
      visible: enabled,
      activeShapes: enabled ? maxCount : 0,
      numbersShown: enabled,
      excludedFromCapture: true,
    };
  }
  if (!enabled) {
    return overlayClear();
  }
  const res = await invoke<any>('overlay_show_numbers', { maxControls: maxCount });
  return {
    visible: Boolean(res?.visible ?? res?.active ?? enabled),
    activeShapes: Number(
      res?.activeShapes ??
        res?.active_shapes ??
        res?.shape_count ??
        res?.applied ??
        res?.count ??
        (enabled ? maxCount : 0)
    ),
    numbersShown: Boolean(res?.numbersShown ?? res?.numbers_shown ?? enabled),
    excludedFromCapture: Boolean(
      res?.excludedFromCapture ??
        res?.excluded_from_capture ??
        res?.exclude_from_capture ??
        true
    ),
    error: res?.error ?? null,
  };
}

export async function overlayStatus(): Promise<OverlayStatus> {
  if (!isTauri()) {
    return {
      visible: false,
      activeShapes: 0,
      numbersShown: false,
      excludedFromCapture: true,
    };
  }
  try {
    const res = await invoke<any>('overlay_status');
    return {
      visible: Boolean(res?.visible ?? res?.active ?? false),
      activeShapes: Number(
        res?.activeShapes ??
          res?.active_shapes ??
          res?.shape_count ??
          res?.applied ??
          res?.count ??
          0
      ),
      numbersShown: Boolean(res?.numbersShown ?? res?.numbers_shown ?? false),
      excludedFromCapture: Boolean(
        res?.excludedFromCapture ??
          res?.excluded_from_capture ??
          res?.exclude_from_capture ??
          true
      ),
      error: res?.error ?? null,
    };
  } catch {
    return {
      visible: false,
      activeShapes: 0,
      numbersShown: false,
      excludedFromCapture: true,
    };
  }
}

// --- Windows UI Automation (Background Mode) ---
export async function uiaListControls(windowTitle?: string): Promise<UiaControlInfo[]> {
  if (!isTauri()) return [];
  try {
    const res = await invoke<any[]>('uia_list_controls', {
      windowTitle: windowTitle || null,
    });
    if (!Array.isArray(res)) return [];
    return res.map((raw) => {
      const role = raw?.role ?? raw?.controlType ?? raw?.control_type ?? 'control';
      return {
        id: String(raw?.id ?? raw?.ref_id ?? ''),
        index: typeof raw?.index === 'number' ? raw.index : undefined,
        name: String(raw?.name ?? ''),
        role,
        controlType: role,
        automationId: raw?.automationId ?? raw?.automation_id ?? '',
        enabled: Boolean(raw?.enabled ?? raw?.is_enabled ?? true),
        isPassword: Boolean(raw?.isPassword ?? raw?.is_password ?? false),
        offscreen: typeof raw?.offscreen === 'boolean' ? raw.offscreen : undefined,
        bounds:
          raw?.bounds ??
          (typeof raw?.x === 'number' && typeof raw?.y === 'number'
            ? {
                x: Number(raw.x),
                y: Number(raw.y),
                width: Number(raw.width ?? 0),
                height: Number(raw.height ?? 0),
              }
            : undefined),
      };
    });
  } catch (e) {
    console.warn('uia_list_controls failed:', e);
    return [];
  }
}

export async function uiaActControl(
  controlId: string,
  action: 'invoke' | 'focus' | 'set_value' | 'toggle',
  value?: string
): Promise<{ success: boolean; message?: string }> {
  if (!isTauri()) {
    return { success: true, message: `Simulated ${action} on ${controlId}` };
  }
  const res = await invoke<any>('uia_act_control', {
    refId: controlId,
    action,
    value: value ?? null,
  });
  return {
    success: Boolean(res?.success ?? res?.ok),
    message: res?.message,
  };
}

// --- Computer Control Mode (Guide / Background / Execute) ---
export async function computerSetMode(mode: ControlMode): Promise<ControlMode> {
  if (!isTauri()) {
    setStoredJson('joren_control_mode', mode);
    return mode;
  }
  try {
    const res = await invoke<any>('computer_set_mode', { mode });
    const resolved: ControlMode =
      res === 'guide' || res === 'background' || res === 'execute'
        ? res
        : res?.mode === 'guide' || res?.mode === 'background' || res?.mode === 'execute'
        ? res.mode
        : mode;
    setStoredJson('joren_control_mode', resolved);
    return resolved;
  } catch (e) {
    console.warn('computer_set_mode fallback to local storage:', e);
    setStoredJson('joren_control_mode', mode);
    return mode;
  }
}

export async function computerGetMode(): Promise<ControlMode> {
  const cached = getStoredJson<ControlMode>('joren_control_mode', 'guide');
  if (!isTauri()) return cached;
  try {
    const res = await invoke<any>('computer_get_mode');
    if (res === 'guide' || res === 'background' || res === 'execute') return res;
    if (res?.mode === 'guide' || res?.mode === 'background' || res?.mode === 'execute') {
      return res.mode;
    }
    return cached;
  } catch {
    return cached;
  }
}

// --- Offline "Joren" Wake Word Enrollment ---
export async function wakeWordEnrollSample(
  sampleIndex: number,
  samples?: number[],
  sampleRate?: number
): Promise<WakeEnrollmentStatus> {
  if (!isTauri()) {
    const nextCount = Math.min(3, Math.max(1, sampleIndex));
    const status: WakeEnrollmentStatus = {
      enrolled: nextCount >= 3,
      samplesCount: nextCount,
      requiredSamples: 3,
      keyword: 'Joren',
      offlineOnly: true,
      enabled: true,
    };
    setStoredJson('joren_wake_enrollment', status);
    return status;
  }
  const res = await invoke<any>('wake_word_enroll_sample', {
    durationMs: 2500,
    sampleIndex,
    samples: samples ?? null,
    sampleRate: sampleRate ?? null,
  });
  const count = Number(
    res?.samplesCount ?? res?.samples_count ?? res?.enrollment_count ?? sampleIndex
  );
  const req = Number(
    res?.requiredSamples ?? res?.required_samples ?? res?.enrollment_required ?? 3
  );
  return {
    enrolled: Boolean(res?.enrolled ?? count >= req),
    samplesCount: count,
    requiredSamples: req,
    keyword: res?.keyword || 'Joren',
    offlineOnly: Boolean(
      res?.offlineOnly ??
        res?.offline_only ??
        (res?.mode !== undefined ? res.mode === 'offline_mfcc_dtw' : true)
    ),
    enabled: Boolean(res?.enabled ?? true),
    lastTriggeredMs: res?.lastTriggeredMs ?? res?.last_triggered_ms ?? null,
    error: res?.error ?? null,
  };
}

export async function wakeWordClearEnrollment(): Promise<WakeEnrollmentStatus> {
  if (!isTauri()) {
    const cleared: WakeEnrollmentStatus = {
      enrolled: false,
      samplesCount: 0,
      requiredSamples: 3,
      keyword: 'Joren',
      offlineOnly: true,
      enabled: false,
    };
    setStoredJson('joren_wake_enrollment', cleared);
    return cleared;
  }
  const res = await invoke<any>('wake_word_clear_enrollment');
  return {
    enrolled: Boolean(res?.enrolled ?? false),
    samplesCount: Number(res?.samplesCount ?? res?.samples_count ?? 0),
    requiredSamples: Number(res?.requiredSamples ?? res?.required_samples ?? 3),
    keyword: res?.keyword || 'Joren',
    offlineOnly: true,
    enabled: Boolean(res?.enabled ?? false),
    error: res?.error ?? null,
  };
}

export async function wakeWordGetEnrollmentStatus(): Promise<WakeEnrollmentStatus> {
  if (!isTauri()) {
    return getStoredJson<WakeEnrollmentStatus>('joren_wake_enrollment', {
      enrolled: false,
      samplesCount: 0,
      requiredSamples: 3,
      keyword: 'Joren',
      offlineOnly: true,
      enabled: false,
    });
  }
  try {
    const res = await invoke<any>('wake_word_get_enrollment_status');
    const count = Number(
      res?.samplesCount ?? res?.samples_count ?? res?.enrollment_count ?? 0
    );
    const req = Number(
      res?.requiredSamples ?? res?.required_samples ?? res?.enrollment_required ?? 3
    );
    return {
      enrolled: Boolean(res?.enrolled ?? count >= req),
      samplesCount: count,
      requiredSamples: req,
      keyword: res?.keyword || 'Joren',
      offlineOnly: Boolean(
        res?.offlineOnly ??
          res?.offline_only ??
          (res?.mode !== undefined ? res.mode === 'offline_mfcc_dtw' : true)
      ),
      enabled: Boolean(res?.enabled ?? false),
      lastTriggeredMs: res?.lastTriggeredMs ?? res?.last_triggered_ms ?? null,
      error: res?.error ?? null,
    };
  } catch {
    return {
      enrolled: false,
      samplesCount: 0,
      requiredSamples: 3,
      keyword: 'Joren',
      offlineOnly: true,
      enabled: false,
    };
  }
}

// --- Local MCP Server (127.0.0.1:8766) ---
export async function mcpStart(port = 8766): Promise<McpServerStatus> {
  if (!isTauri()) {
    return {
      running: true,
      host: '127.0.0.1',
      port,
      endpointUrl: `http://127.0.0.1:${port}/mcp`,
      bearerToken: 'jrn_preview_local_token_0000',
      connectedClients: 0,
      toolCount: 0,
    };
  }
  const res = await invoke<any>('mcp_start', { port });
  return {
    running: Boolean(res?.running ?? true),
    host: res?.host || '127.0.0.1',
    port: Number(res?.port ?? port),
    endpointUrl:
      res?.endpointUrl || res?.endpoint_url || res?.endpoint || `http://127.0.0.1:${port}/mcp`,
    bearerToken: res?.bearerToken ?? res?.bearer_token ?? res?.token ?? res?.token_preview ?? null,
    connectedClients: Number(res?.connectedClients ?? res?.connected_clients ?? 0),
    toolCount: Number(res?.toolCount ?? res?.tool_count ?? 0),
    error: res?.error ?? null,
  };
}

export async function mcpStop(): Promise<McpServerStatus> {
  if (!isTauri()) {
    return {
      running: false,
      host: '127.0.0.1',
      port: 8766,
      endpointUrl: 'http://127.0.0.1:8766/mcp',
      bearerToken: null,
      connectedClients: 0,
      toolCount: 0,
    };
  }
  const res = await invoke<any>('mcp_stop');
  return {
    running: Boolean(res?.running ?? false),
    host: res?.host || '127.0.0.1',
    port: Number(res?.port ?? 8766),
    endpointUrl:
      res?.endpointUrl || res?.endpoint_url || res?.endpoint || 'http://127.0.0.1:8766/mcp',
    bearerToken: res?.bearerToken ?? res?.bearer_token ?? null,
    connectedClients: 0,
    toolCount: Number(res?.toolCount ?? res?.tool_count ?? 0),
    error: res?.error ?? null,
  };
}

export async function mcpStatus(): Promise<McpServerStatus> {
  if (!isTauri()) {
    return {
      running: false,
      host: '127.0.0.1',
      port: 8766,
      endpointUrl: 'http://127.0.0.1:8766/mcp',
      bearerToken: null,
      connectedClients: 0,
      toolCount: 0,
    };
  }
  try {
    const res = await invoke<any>('mcp_status');
    return {
      running: Boolean(res?.running ?? false),
      host: res?.host || '127.0.0.1',
      port: Number(res?.port ?? 8766),
      endpointUrl:
        res?.endpointUrl || res?.endpoint_url || res?.endpoint || 'http://127.0.0.1:8766/mcp',
      bearerToken: res?.bearerToken ?? res?.bearer_token ?? res?.token ?? res?.token_preview ?? null,
      connectedClients: Number(res?.connectedClients ?? res?.connected_clients ?? 0),
      toolCount: Number(res?.toolCount ?? res?.tool_count ?? 0),
      error: res?.error ?? null,
    };
  } catch {
    return {
      running: false,
      host: '127.0.0.1',
      port: 8766,
      endpointUrl: 'http://127.0.0.1:8766/mcp',
      bearerToken: null,
      connectedClients: 0,
      toolCount: 0,
    };
  }
}

export async function voiceListDevices(): Promise<AudioDevicesSummary> {
  if (!isTauri()) {
    return {
      input_devices: [
        {
          id: 'in_mock_default',
          opaque_id: 'in_mock_default',
          name: 'Default Microphone (Browser)',
          is_default: true,
          sample_rates: [16000, 48000],
          channels: 1,
        },
      ],
      output_devices: [
        {
          id: 'out_mock_default',
          opaque_id: 'out_mock_default',
          name: 'Default Speakers (Browser)',
          is_default: true,
          sample_rates: [24000, 48000],
          channels: 2,
        },
      ],
      active_input_id: 'in_mock_default',
      active_output_id: 'out_mock_default',
    };
  }
  return await invoke<AudioDevicesSummary>('voice_list_devices');
}

export async function voiceSetInputDevice(deviceId?: string | null): Promise<void> {
  if (!isTauri()) return;
  await invoke('voice_set_input_device', { deviceId: deviceId || null });
}

export async function voiceSetOutputDevice(deviceId?: string | null): Promise<void> {
  if (!isTauri()) return;
  await invoke('voice_set_output_device', { deviceId: deviceId || null });
}

export async function voiceGetDeviceStatus(): Promise<AudioDevicesSummary> {
  if (!isTauri()) {
    return voiceListDevices();
  }
  return await invoke<AudioDevicesSummary>('voice_get_device_status');
}
