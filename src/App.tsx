import React from 'react';
import { AppProvider, useApp } from './context/AppContext';
import { TopHudBar } from './components/TopHudBar';
import { TacticalNavRail } from './components/TacticalNavRail';
import { TelemetryDock } from './components/TelemetryDock';
import { ToastContainer } from './components/Toast';
import { ApprovalModal } from './components/ApprovalModal';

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
      const validViews = ['chat', 'browser', 'agent_town', 'memory', 'skills', 'plugins', 'settings'];
      if (validViews.includes(view)) {
        setActiveTab(view as any);
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, [setActiveTab]);

  // Browser WebView Visibility Lifecycle: Ensure native child webviews are hidden when navigating away, and restored when navigating back
  React.useEffect(() => {
    if (activeTab !== 'browser') {
      browserController.hide().catch(() => {});
    } else {
      browserController.show().catch(() => {});
    }
  }, [activeTab]);

  // Global Keyboard Shortcuts (Ctrl+B for Telemetry Dock, Alt+1..4 for Tab navigation)
  React.useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      // Toggle Telemetry Dock: Ctrl+B / Cmd+B
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'b') {
        e.preventDefault();
        toggleTelemetry();
        return;
      }

      // Quick Tab Switching: Alt+1 through Alt+7
      if (e.altKey && !e.ctrlKey && !e.metaKey) {
        const tabMap: Record<string, typeof activeTab> = {
          '1': 'chat',
          '2': 'browser',
          '3': 'agent_town',
          '4': 'memory',
          '5': 'skills',
          '6': 'plugins',
          '7': 'settings',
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
    <div className="flex flex-col h-screen w-screen overflow-hidden bg-[#000000] text-slate-100 antialiased font-sans select-none">
      {/* Top 48px HUD Header */}
      <TopHudBar
        isTelemetryOpen={isTelemetryOpen}
        onToggleTelemetry={toggleTelemetry}
      />

      {/* 3-Column Tactical HUD Body */}
      <div className="flex-1 flex overflow-hidden min-h-0 relative">
        {/* Column 1: Left 64px Icon Navigation Rail */}
        <TacticalNavRail />

        {/* Column 2: Adaptive Center Stage Viewport */}
        <main className="flex-1 flex flex-col min-w-0 min-h-0 overflow-hidden relative bg-[#000000]">
          {activeTab === 'chat' && <ChatView />}
          {activeTab === 'browser' && <BrowserView />}
          {activeTab === 'agent_town' && <AgentTownView />}
          {activeTab === 'memory' && <MemoryBankView />}
          {activeTab === 'skills' && <SkillsView />}
          {activeTab === 'plugins' && <PluginsView />}
          {activeTab === 'settings' && <SettingsView />}
        </main>

        {/* Column 3: Right Telemetry Dock (Expanded w-72 / Collapsed w-12) */}
        <TelemetryDock
          isOpen={isTelemetryOpen}
          onClose={toggleTelemetry}
        />
      </div>

      {/* Floating System Notifications */}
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
