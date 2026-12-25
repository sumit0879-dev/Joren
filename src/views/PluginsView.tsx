import React, { useState, useEffect } from 'react';
import { useApp } from '../context/AppContext';
import * as tauriService from '../services/tauri';
import type { BuiltinApp, CustomApp, WeatherResult, PluginWithState } from '../types';
import {
  Puzzle,
  Volume2,
  VolumeX,
  Volume1,
  Terminal,
  Send,
  Camera,
  CloudSun,
  Play,
  AppWindow,
  MessageCircle,
  Minimize2,
  Maximize2,
  Copy,
  Trash2,
  Layers,
  MapPin,
} from 'lucide-react';

const cityPresets = [
  { name: 'New Delhi', lat: 28.6139, lon: 77.2090 },
  { name: 'Mumbai', lat: 19.0760, lon: 72.8777 },
  { name: 'Bengaluru', lat: 12.9716, lon: 77.5946 },
  { name: 'London', lat: 51.5074, lon: -0.1278 },
  { name: 'New York', lat: 40.7128, lon: -74.0060 },
  { name: 'Tokyo', lat: 35.6762, lon: 139.6503 },
];

const terminalQuickCommands = [
  'dir',
  'ipconfig',
  'whoami',
  'systeminfo',
  'ping 8.8.8.8',
  'cargo --version',
  'node -v',
];

export const PluginsView: React.FC = () => {
  const { plugins, togglePlugin, showToast } = useApp();

  const [categoryFilter, setCategoryFilter] = useState<string>('all');
  const [builtinApps, setBuiltinApps] = useState<BuiltinApp[]>([]);
  const [customApps, setCustomApps] = useState<CustomApp[]>([]);
  const [terminalCmd, setTerminalCmd] = useState('');
  const [terminalOutput, setTerminalOutput] = useState('');
  const [isExecutingCmd, setIsExecutingCmd] = useState(false);

  // Weather state
  const [selectedCity, setSelectedCity] = useState(cityPresets[0]);
  const [weatherData, setWeatherData] = useState<WeatherResult | null>(null);
  const [isFetchingWeather, setIsFetchingWeather] = useState(false);

  // WhatsApp state
  const [waNumber, setWaNumber] = useState('');
  const [waMessage, setWaMessage] = useState('');

  // Screenshot state
  const [screenshotB64, setScreenshotB64] = useState<string | null>(null);

  const effectivePlugins = plugins.length > 0 ? plugins : tauriService.DEFAULT_PLUGINS;

  useEffect(() => {
    tauriService.getBuiltinApps().then(setBuiltinApps).catch((e) => console.warn('Failed to load builtin apps:', e));
    tauriService.getCustomApps().then(setCustomApps).catch((e) => console.warn('Failed to load custom apps:', e));
    fetchCityWeather(cityPresets[0]);
  }, []);

  const fetchCityWeather = async (city: typeof cityPresets[0]) => {
    setSelectedCity(city);
    try {
      setIsFetchingWeather(true);
      const res = await tauriService.getWeather(city.lat, city.lon);
      setWeatherData(res);
    } catch (e: any) {
      showToast('Weather error: ' + (e.message || e), 'error');
    } finally {
      setIsFetchingWeather(false);
    }
  };

  const handleRunTerminal = async (cmdToRun?: string) => {
    const cmd = (cmdToRun || terminalCmd).trim();
    if (!cmd) return;
    try {
      setIsExecutingCmd(true);
      const res = await tauriService.pluginSystemTerminal(cmd);
      setTerminalOutput(res);
    } catch (e: any) {
      setTerminalOutput('Error: ' + (e.message || e));
    } finally {
      setIsExecutingCmd(false);
    }
  };

  const handleSystemControl = async (action: string) => {
    try {
      const res = await tauriService.pluginSystemControl(action);
      showToast(res, 'info');
    } catch (e: any) {
      showToast('System control error: ' + (e.message || e), 'error');
    }
  };

  const handleTakeScreenshot = async () => {
    try {
      const b64 = await tauriService.takeScreenshot();
      setScreenshotB64(b64);
      showToast('Screen captured!', 'success');
    } catch (e: any) {
      showToast('Screenshot error: ' + (e.message || e), 'error');
    }
  };

  const handleLaunch = async (path: string) => {
    try {
      await tauriService.launchApp(path);
      showToast('Launched ' + path, 'success');
    } catch (e: any) {
      showToast('Launch failed: ' + (e.message || e), 'error');
    }
  };

  const handleSendWhatsapp = async () => {
    if (!waNumber.trim() || !waMessage.trim()) return;
    try {
      const res = await tauriService.pluginWhatsapp(waNumber.trim(), waMessage.trim());
      showToast(res, 'success');
    } catch (e: any) {
      showToast('WhatsApp error: ' + (e.message || e), 'error');
    }
  };

  const filteredPlugins = effectivePlugins.filter((p) => {
    if (categoryFilter === 'all') return true;
    return p.category === categoryFilter;
  });

  return (
    <div className="flex-1 flex flex-col h-full bg-[#0D0E11] overflow-y-auto custom-scrollbar p-6 pb-32 space-y-6">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between pb-4 border-b border-white/[0.07] gap-4">
        <div className="flex items-center gap-3">
          <div className="p-2.5 rounded-xl bg-[#6E7BFF]/12 text-[#6E7BFF] border border-[#6E7BFF]/25">
            <Puzzle className="w-5 h-5" />
          </div>
          <div>
            <h2 className="text-base font-semibold text-[#F3F4F6]">Tools</h2>
            <p className="text-xs text-[#9CA3AF]">
              Manage plugins, desktop automations, and system controls
            </p>
          </div>
        </div>

        {/* Category Filters */}
        <div className="flex items-center gap-1 p-1 rounded-xl bg-[#14161B] border border-white/[0.07]">
          {['all', 'system', 'utility', 'media', 'developer', 'social'].map((cat) => (
            <button
              key={cat}
              onClick={() => setCategoryFilter(cat)}
              className={
                'px-3 py-1 rounded-lg text-xs font-medium capitalize transition ' +
                (categoryFilter === cat
                  ? 'bg-[#6E7BFF] text-white'
                  : 'text-[#9CA3AF] hover:text-[#F3F4F6]')
              }
            >
              {cat}
            </button>
          ))}
        </div>
      </div>

      {/* Installed Plugins Grid */}
      <div>
        <h3 className="text-xs font-semibold text-[#9CA3AF] mb-3 flex items-center gap-2">
          <Layers className="w-4 h-4 text-[#6E7BFF]" />
          <span>Active plugins ({effectivePlugins.filter((p) => p.enabled).length}/{effectivePlugins.length})</span>
        </h3>

        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-3.5">
          {filteredPlugins.map((plugin) => (
            <div
              key={plugin.id}
              className={
                'p-4 rounded-xl bg-[#14161B] transition border flex flex-col justify-between ' +
                (plugin.enabled
                  ? 'border-[#6E7BFF]/30'
                  : 'border-white/[0.06] opacity-65')
              }
            >
              <div>
                <div className="flex items-center justify-between gap-2 mb-2">
                  <span className="text-xs font-semibold text-[#F3F4F6] truncate">{plugin.name}</span>
                  <button
                    onClick={() => togglePlugin(plugin.id)}
                    className={
                      'px-2.5 py-0.5 rounded-full text-[11px] font-medium transition shrink-0 ' +
                      (plugin.enabled
                        ? 'bg-[#34D399]/15 text-[#34D399] border border-[#34D399]/30'
                        : 'bg-[#1C1F26] text-[#9CA3AF] border border-white/[0.07]')
                    }
                  >
                    {plugin.enabled ? 'On' : 'Off'}
                  </button>
                </div>
                <p className="text-[11px] text-[#9CA3AF] leading-relaxed mb-3">
                  {plugin.description}
                </p>
              </div>

              <div className="flex items-center justify-between pt-2 border-t border-white/[0.06] text-[10px]">
                <span className="text-[#6B7280] font-mono capitalize">
                  {plugin.category}
                </span>
              </div>
            </div>
          ))}
        </div>
      </div>

      {/* Quick Tools & Execution Widgets */}
      <div className="grid grid-cols-1 lg:grid-cols-3 gap-5 pt-4 border-t border-white/[0.07]">
        {/* Widget 1: System Audio Control */}
        <div className="p-5 rounded-2xl bg-[#14161B] border border-white/[0.07] space-y-4">
          <h4 className="text-xs font-semibold text-[#F3F4F6] flex items-center gap-2">
            <Volume2 className="w-4 h-4 text-[#6E7BFF]" />
            <span>System audio</span>
          </h4>

          <div className="grid grid-cols-3 gap-2">
            <button
              onClick={() => handleSystemControl('volume_up')}
              className="p-3 rounded-xl bg-[#1C1F26] hover:bg-[#6E7BFF]/15 hover:text-[#F3F4F6] text-xs font-medium text-[#9CA3AF] transition flex flex-col items-center gap-1.5 border border-white/[0.07] hover:border-[#6E7BFF]/30"
            >
              <Volume2 className="w-4 h-4 text-[#6E7BFF]" />
              <span>Vol up</span>
            </button>
            <button
              onClick={() => handleSystemControl('volume_down')}
              className="p-3 rounded-xl bg-[#1C1F26] hover:bg-[#6E7BFF]/15 hover:text-[#F3F4F6] text-xs font-medium text-[#9CA3AF] transition flex flex-col items-center gap-1.5 border border-white/[0.07] hover:border-[#6E7BFF]/30"
            >
              <Volume1 className="w-4 h-4 text-[#6E7BFF]" />
              <span>Vol down</span>
            </button>
            <button
              onClick={() => handleSystemControl('mute')}
              className="p-3 rounded-xl bg-[#1C1F26] hover:bg-[#F25F5C]/15 hover:text-[#F25F5C] text-xs font-medium text-[#9CA3AF] transition flex flex-col items-center gap-1.5 border border-white/[0.07] hover:border-[#F25F5C]/30"
            >
              <VolumeX className="w-4 h-4 text-[#F25F5C]" />
              <span>Mute</span>
            </button>
          </div>

          {/* Screenshot tool */}
          <div className="pt-3 border-t border-white/[0.07] space-y-2.5">
            <button
              onClick={handleTakeScreenshot}
              className="w-full py-2.5 px-3 rounded-xl bg-[#6E7BFF]/15 hover:bg-[#6E7BFF]/25 text-[#F3F4F6] border border-[#6E7BFF]/30 text-xs font-medium flex items-center justify-center gap-2 transition"
            >
              <Camera className="w-4 h-4 text-[#6E7BFF]" />
              <span>Capture screen</span>
            </button>
            {screenshotB64 && (
              <div className="rounded-xl overflow-hidden border border-white/[0.08] max-h-36">
                <img src={screenshotB64} alt="Screen Preview" className="w-full object-cover" />
              </div>
            )}
          </div>
        </div>

        {/* Widget 2: Live Weather & Deep Links */}
        <div className="p-5 rounded-2xl bg-[#14161B] border border-white/[0.07] space-y-4">
          <h4 className="text-xs font-semibold text-[#F3F4F6] flex items-center gap-2">
            <CloudSun className="w-4 h-4 text-[#F5A524]" />
            <span>Weather & messaging</span>
          </h4>

          {/* City Weather Selector */}
          <div className="p-3.5 rounded-xl bg-[#0D0E11] border border-white/[0.07] space-y-2">
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs font-semibold text-[#F3F4F6] flex items-center gap-1.5 shrink-0">
                <MapPin className="w-3.5 h-3.5 text-[#F5A524]" />
                <span>{selectedCity.name}</span>
              </span>
              <div className="flex flex-wrap gap-1 justify-end">
                {cityPresets.map((city) => (
                  <button
                    key={city.name}
                    onClick={() => fetchCityWeather(city)}
                    className={
                      'px-1.5 py-0.5 rounded-md text-[10px] transition ' +
                      (selectedCity.name === city.name
                        ? 'bg-[#F5A524]/15 text-[#F5A524] font-medium'
                        : 'text-[#6B7280] hover:text-[#F3F4F6]')
                    }
                  >
                    {city.name.split(' ')[0]}
                  </button>
                ))}
              </div>
            </div>

            {weatherData ? (
              <div className="flex items-center justify-between pt-1">
                <div>
                  <div className="text-2xl font-semibold text-[#F3F4F6]">{weatherData.temperature}°C</div>
                  <div className="text-xs text-[#F5A524] font-medium">{weatherData.condition}</div>
                </div>
                <CloudSun className="w-9 h-9 text-[#F5A524]" />
              </div>
            ) : (
              <div className="text-xs text-[#6B7280]">
                {isFetchingWeather ? 'Updating weather...' : 'No weather data'}
              </div>
            )}
          </div>

          {/* WhatsApp Direct Sender */}
          <div className="space-y-2 pt-3 border-t border-white/[0.07]">
            <label className="text-[11px] font-medium text-[#34D399] flex items-center gap-1.5">
              <MessageCircle className="w-3.5 h-3.5" />
              <span>WhatsApp direct message</span>
            </label>
            <input
              type="text"
              placeholder="Phone (e.g. 9876543210)"
              value={waNumber}
              onChange={(e) => setWaNumber(e.target.value)}
              className="w-full px-3 py-1.5 rounded-lg bg-[#1C1F26] border border-white/[0.08] focus:border-[#6E7BFF]/60 text-xs font-mono text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none transition"
            />
            <div className="flex gap-2">
              <input
                type="text"
                placeholder="Message text..."
                value={waMessage}
                onChange={(e) => setWaMessage(e.target.value)}
                className="flex-1 px-3 py-1.5 rounded-lg bg-[#1C1F26] border border-white/[0.08] focus:border-[#6E7BFF]/60 text-xs text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none transition"
              />
              <button
                onClick={handleSendWhatsapp}
                className="px-3.5 py-1.5 rounded-lg bg-[#34D399] hover:opacity-90 text-[#0D0E11] text-xs font-semibold transition"
              >
                Send
              </button>
            </div>
          </div>
        </div>

        {/* Widget 3: Terminal Command Runner */}
        <div className="p-5 rounded-2xl bg-[#14161B] border border-white/[0.07] space-y-3 flex flex-col justify-between">
          <div>
            <div className="flex items-center justify-between mb-2.5">
              <h4 className="text-xs font-semibold text-[#F3F4F6] flex items-center gap-2">
                <Terminal className="w-4 h-4 text-[#6E7BFF]" />
                <span>Terminal runner</span>
              </h4>
              {terminalOutput && (
                <button
                  onClick={() => setTerminalOutput('')}
                  className="text-[11px] text-[#9CA3AF] hover:text-[#F3F4F6] flex items-center gap-1"
                >
                  <Trash2 className="w-3 h-3" />
                  <span>Clear</span>
                </button>
              )}
            </div>

            {/* Quick command pills */}
            <div className="flex flex-wrap gap-1.5 mb-2.5">
              {terminalQuickCommands.map((qc) => (
                <button
                  key={qc}
                  onClick={() => {
                    setTerminalCmd(qc);
                    handleRunTerminal(qc);
                  }}
                  className="px-2 py-0.5 rounded-md bg-[#1C1F26] hover:bg-[#6E7BFF]/15 text-[10px] font-mono text-[#9CA3AF] hover:text-[#F3F4F6] transition border border-white/[0.07]"
                >
                  {qc}
                </button>
              ))}
            </div>

            <div className="flex gap-2 mb-2.5">
              <input
                type="text"
                placeholder="dir, ipconfig, ping..."
                value={terminalCmd}
                onChange={(e) => setTerminalCmd(e.target.value)}
                onKeyDown={(e) => e.key === 'Enter' && handleRunTerminal()}
                className="flex-1 px-3 py-1.5 rounded-lg bg-[#1C1F26] border border-white/[0.08] focus:border-[#6E7BFF]/60 text-xs font-mono text-[#F3F4F6] placeholder-[#6B7280] focus:outline-none transition"
              />
              <button
                onClick={() => handleRunTerminal()}
                disabled={isExecutingCmd || !terminalCmd.trim()}
                className="px-3.5 py-1.5 rounded-lg bg-[#6E7BFF] hover:bg-[#818CFF] text-white text-xs font-medium transition disabled:opacity-45"
              >
                {isExecutingCmd ? '...' : 'Run'}
              </button>
            </div>

            <div className="h-36 overflow-y-auto p-3 rounded-xl bg-[#0D0E11] border border-white/[0.07] font-mono text-[11px] text-[#34D399] selection:bg-[#6E7BFF]/30 whitespace-pre-wrap custom-scrollbar">
              {terminalOutput || 'Type a shell command or click a preset above...'}
            </div>
          </div>

          <div className="text-[11px] text-[#6B7280]">
            Runs in background via <code className="font-mono text-[#9CA3AF]">plugin_system_terminal</code>
          </div>
        </div>
      </div>

      {/* Builtin & Custom App Launchers Hub */}
      <div className="pt-4 border-t border-white/[0.07]">
        <h3 className="text-xs font-semibold text-[#9CA3AF] mb-3 flex items-center gap-2">
          <AppWindow className="w-4 h-4 text-[#6E7BFF]" />
          <span>App launchers ({builtinApps.length + customApps.length})</span>
        </h3>

        <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-5 lg:grid-cols-7 gap-2.5">
          {builtinApps.map((app) => (
            <button
              key={app.id}
              onClick={() => handleLaunch(app.path)}
              className="p-3 rounded-xl bg-[#14161B] hover:bg-[#1C1F26] border border-white/[0.07] hover:border-[#6E7BFF]/35 text-left transition group"
            >
              <div className="text-xs font-medium text-[#F3F4F6] group-hover:text-[#6E7BFF] capitalize truncate">
                {app.name}
              </div>
              <div className="text-[10px] text-[#6B7280] font-mono truncate">{app.path}</div>
            </button>
          ))}

          {customApps.map((app) => (
            <button
              key={app.id}
              onClick={() => handleLaunch(app.path)}
              className="p-3 rounded-xl bg-[#14161B] hover:bg-[#1C1F26] border border-[#6E7BFF]/20 hover:border-[#6E7BFF]/45 text-left transition group"
            >
              <div className="text-xs font-medium text-[#F3F4F6] group-hover:text-[#6E7BFF] capitalize truncate">
                {app.name}
              </div>
              <div className="text-[10px] text-[#6B7280] font-mono truncate">{app.path}</div>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
};
