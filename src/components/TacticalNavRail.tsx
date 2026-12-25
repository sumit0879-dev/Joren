import React from 'react';
import { useApp } from '../context/AppContext';
import type { ViewTab } from '../types';
import {
  AudioLines,
  MessageSquare,
  Globe,
  Users,
  BookOpen,
  Database,
  Wrench,
  Settings,
  Shield,
} from 'lucide-react';

interface NavItem {
  id: ViewTab;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
  shortcut: string;
}

const navItems: NavItem[] = [
  { id: 'voice', label: 'Voice', icon: AudioLines, shortcut: 'Alt+1' },
  { id: 'chat', label: 'Chat', icon: MessageSquare, shortcut: 'Alt+2' },
  { id: 'browser', label: 'Browser', icon: Globe, shortcut: 'Alt+3' },
  { id: 'agent_town', label: 'Agents', icon: Users, shortcut: 'Alt+4' },
  { id: 'skills', label: 'Skills', icon: BookOpen, shortcut: 'Alt+5' },
  { id: 'memory', label: 'Memory', icon: Database, shortcut: 'Alt+6' },
  { id: 'plugins', label: 'Tools', icon: Wrench, shortcut: 'Alt+7' },
  { id: 'settings', label: 'Settings', icon: Settings, shortcut: 'Alt+8' },
];

export const TacticalNavRail: React.FC = () => {
  const { activeTab, setActiveTab, controlMode } = useApp();

  const shieldTone =
    controlMode === 'execute'
      ? 'text-[#F5A524]'
      : controlMode === 'background'
      ? 'text-[#6E7BFF]'
      : 'text-[#34D399]';

  return (
    <aside className="w-16 bg-[#0D0E11] border-r border-white/[0.07] flex flex-col items-center py-3 select-none z-20 shrink-0 justify-between">
      <nav className="w-full flex flex-col items-center gap-1" aria-label="Primary navigation">
        {navItems.map((item) => {
          const Icon = item.icon;
          const isActive = activeTab === item.id;

          return (
            <div key={item.id} className="relative group w-full flex justify-center px-2">
              <button
                type="button"
                onClick={() => setActiveTab(item.id)}
                aria-label={`${item.label} (${item.shortcut})`}
                aria-current={isActive ? 'page' : undefined}
                className={`w-10 h-10 rounded-xl flex items-center justify-center transition-colors duration-150 cursor-pointer ${
                  isActive
                    ? 'bg-[#6E7BFF]/15 text-[#F3F4F6] border border-[#6E7BFF]/35'
                    : 'text-[#9CA3AF] hover:text-[#F3F4F6] hover:bg-[#1C1F26] border border-transparent'
                }`}
              >
                <Icon
                  className={`w-[18px] h-[18px] ${
                    isActive ? 'text-[#8C96FF]' : ''
                  }`}
                />
              </button>

              {/* Calm tooltip flyout */}
              <div className="absolute left-16 top-1/2 -translate-y-1/2 ml-2 px-2.5 py-1.5 rounded-lg bg-[#14161B] border border-white/[0.12] text-[#F3F4F6] shadow-studio-md opacity-0 invisible group-hover:opacity-100 group-hover:visible transition-opacity duration-100 z-50 pointer-events-none whitespace-nowrap flex items-center gap-2">
                <span className="text-[12px] font-medium">{item.label}</span>
                <span className="text-[10px] font-mono text-[#6B7280]">{item.shortcut}</span>
              </div>
            </div>
          );
        })}
      </nav>

      {/* Bottom privacy & safety shield */}
      <div className="w-full flex flex-col items-center pt-2 border-t border-white/[0.06] px-2">
        <button
          type="button"
          onClick={() => setActiveTab('settings')}
          className="w-10 h-10 rounded-xl bg-[#14161B] border border-white/[0.07] hover:border-white/[0.14] flex items-center justify-center transition cursor-pointer"
          title={`Control mode: ${controlMode} · Click to configure safety`}
          aria-label="Safety and control settings"
        >
          <Shield className={`w-4 h-4 ${shieldTone}`} />
        </button>
      </div>
    </aside>
  );
};
