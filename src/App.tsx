import React from 'react';
import { AppProvider, useApp } from './context/AppContext';
import { TopHudBar } from './components/TopHudBar';
import { TacticalNavRail } from './components/TacticalNavRail';
import { TelemetryDock } from './components/TelemetryDock';
import { LiveFloatingDock } from './components/LiveFloatingDock';
import { ToastContainer } from './components/Toast';
import { ApprovalModal } from './components/ApprovalModal';

import { VoiceStageView } from './views/VoiceStageView';
import { ChatView } from './views/ChatView';
import { BrowserView } from './views/BrowserView';
import { AgentTownView } from './views/AgentTownView';
import { MemoryBankView } from './views/MemoryBankView';
import { SkillsView } from './views/SkillsView';
import { PluginsView } from './views/PluginsView';
import { SettingsView } from './views/SettingsView';
import { NativeContextMenu } from './components/NativeContextMenu';
import { VisualHubPanel } from './components/VisualHubPanel';
import { ProactiveHintBanner } from './components/ProactiveHintBanner';
import { browserController } from './services/browserController';
import { onNavigateView } from './services/tauri';
import type { ViewTab } from './types';

const VALID_VIEWS: ViewTab[] = [
  'voice',
  'chat',
  'browser',
  'agent_town',
  'memory',
  'skills',
  'plugins',
  'settings',
];

const MainLayout: React.FC = () => {
  const { activeTab, setActiveTab, isTelemetryOpen, toggleTelemetry } = useApp();

  // Mark app as ready on window for native CEF smoke test and diagnostic probes
  React.useEffect(() => {
    (window as any).__JOREN_APP_READY__ = true;
    window.dispatchEvent(new CustomEvent('joren-app-ready', { detail: { timestamp: Date.now() } }));
    console.log('[JOREN] React application mounted and ready (__JOREN_APP_READY__ = true)');
  }, []);

  // Listen to programmatic view navigation events from Joren AI self-control
  React.useEffect(() => {
    let unlisten: (() => void) | undefined;
    onNavigateView((view) => {
      if (VALID_VIEWS.includes(view as ViewTab)) {
        setActiveTab(view as ViewTab);
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, [setActiveTab]);

  // Browser WebView Visibility Lifecycle
  React.useEffect(() => {
    if (activeTab !== 'browser') {
      browserController.hide().catch(() => {});
    } else {
      browserController.show().catch(() => {});
    }
  }, [activeTab]);

  // Global Keyboard Shortcuts (Ctrl+B for Inspector, Alt+1..8 for View switching)
  React.useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'b') {
        e.preventDefault();
        toggleTelemetry();
        return;
      }

      if (e.altKey && !e.ctrlKey && !e.metaKey) {
        const tabMap: Record<string, ViewTab> = {
          '1': 'voice',
          '2': 'chat',
          '3': 'browser',
          '4': 'agent_town',
          '5': 'skills',
          '6': 'memory',
          '7': 'plugins',
          '8': 'settings',
        };
        if (tabMap[e.key]) {
          e.preventDefault();
          setActiveTab(tabMap[e.key]);
        }
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [toggleTelemetry, setActiveTab]);

  return (
    <div className="flex flex-col h-screen w-screen overflow-hidden bg-[#0D0E11] text-[#F3F4F6] antialiased font-sans select-none">
      {/* Slim 44px Studio Header */}
      <TopHudBar
        isTelemetryOpen={isTelemetryOpen}
        onToggleTelemetry={toggleTelemetry}
      />

      {/* 3-Column Obsidian Studio Shell */}
      <div className="flex-1 flex overflow-hidden min-h-0 relative">
        <TacticalNavRail />

        <main className="flex-1 flex flex-col min-w-0 min-h-0 overflow-hidden relative bg-[#0D0E11]">
          {activeTab === 'voice' && <VoiceStageView />}
          {activeTab === 'chat' && <ChatView />}
          {activeTab === 'browser' && <BrowserView />}
          {activeTab === 'agent_town' && <AgentTownView />}
          {activeTab === 'memory' && <MemoryBankView />}
          {activeTab === 'skills' && <SkillsView />}
          {activeTab === 'plugins' && <PluginsView />}
          {activeTab === 'settings' && <SettingsView />}
        </main>

        {/* Right Inspector Drawer (default closed) */}
        <TelemetryDock
          isOpen={isTelemetryOpen}
          onClose={toggleTelemetry}
        />
      </div>

      {/* Cross-view Live Floating Dock */}
      <LiveFloatingDock />

      {/* Notifications & Overlays */}
      <ToastContainer />
      <ApprovalModal />
      <VisualHubPanel />
      <ProactiveHintBanner />
      <NativeContextMenu />
    </div>
  );
};

export const App: React.FC = () => {
  return (
    <AppProvider>
      <MainLayout />
    </AppProvider>
  );
};

export default App;
