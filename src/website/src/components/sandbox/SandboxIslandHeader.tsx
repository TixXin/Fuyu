import {
  ListChecks,
  Music,
  Calendar,
  ClipboardList,
  Inbox,
  Settings,
  Bell,
  Languages,
  Timer,
  Minus,
} from "lucide-react";
import { JellyfishAvatar } from "../JellyfishAvatar";
import type { JellyMood, JellyStyle } from "../../data/siteData";

export type RealTabId =
  | "agent"
  | "todo"
  | "music"
  | "calendar"
  | "clipboard"
  | "shelf"
  | "messages"
  | "translate"
  | "timer"
  | "hud";

const LEFT_TABS: Array<{ id: RealTabId; icon?: typeof ListChecks; isJelly?: boolean; labelZh: string; labelEn: string }> = [
  { id: "agent", isJelly: true, labelZh: "AI Agent", labelEn: "AI Agent" },
  { id: "todo", icon: ListChecks, labelZh: "待办", labelEn: "Todos" },
  { id: "music", icon: Music, labelZh: "音乐", labelEn: "Music" },
  { id: "calendar", icon: Calendar, labelZh: "日历", labelEn: "Calendar" },
  { id: "clipboard", icon: ClipboardList, labelZh: "剪贴板", labelEn: "Clipboard" },
  { id: "shelf", icon: Inbox, labelZh: "文件中转", labelEn: "File Shelf" },
];

interface IslandHeaderBarProps {
  zh: boolean;
  tab: RealTabId;
  liveMood: JellyMood;
  jellyStyle: JellyStyle;
  unreadCount: number;
  onPickTab: (tab: RealTabId) => void;
  onCollapse: () => void;
}

export function IslandHeaderBar({ zh, tab, liveMood, jellyStyle, unreadCount, onPickTab, onCollapse }: IslandHeaderBarProps) {
  return (
    <div className="real-header-bar">
      <div className="real-header-left" role="tablist">
        {LEFT_TABS.map((item) => {
          const Icon = item.icon;
          return (
            <button
              key={item.id}
              type="button"
              role="tab"
              aria-selected={tab === item.id}
              className={`real-nav-ico ${tab === item.id ? "active" : ""}`}
              title={zh ? item.labelZh : item.labelEn}
              onClick={() => onPickTab(item.id)}
            >
              {item.isJelly ? (
                <JellyfishAvatar mood={liveMood} styleMode={jellyStyle} size={22} trackCursor={false} />
              ) : (
                Icon && <Icon size={17} />
              )}
            </button>
          );
        })}
      </div>

      <div className="real-header-right">
        <button
          type="button"
          className={`real-util-btn ${tab === "hud" ? "active" : ""}`}
          title={zh ? "系统 HUD 与水母设置" : "System HUD & Settings"}
          onClick={() => onPickTab("hud")}
        >
          <Settings size={15} />
        </button>
        <button
          type="button"
          className={`real-util-btn ${tab === "messages" ? "active" : ""}`}
          title={zh ? "消息中心" : "Messages"}
          onClick={() => onPickTab("messages")}
        >
          <Bell size={15} />
          {unreadCount > 0 && <span className="real-unread-dot" />}
        </button>
        <button
          type="button"
          className={`real-util-btn ${tab === "translate" ? "active" : ""}`}
          title={zh ? "快捷翻译" : "Quick Translate"}
          onClick={() => onPickTab("translate")}
        >
          <Languages size={15} />
        </button>
        <button
          type="button"
          className={`real-util-btn ${tab === "timer" ? "active" : ""}`}
          title={zh ? "专注计时" : "Focus Timer"}
          onClick={() => onPickTab("timer")}
        >
          <Timer size={15} />
        </button>
        <button type="button" className="real-util-btn" title={zh ? "收起小岛" : "Collapse Island"} onClick={onCollapse}>
          <Minus size={15} />
        </button>
      </div>
    </div>
  );
}
