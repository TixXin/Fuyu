import { Video } from "lucide-react";

export function SandboxCalendarPanel({ zh, onJoinMeeting }: { zh: boolean; onJoinMeeting: () => void }) {
  const days = [
    { d: 28, lunar: "十九" },
    { d: 29, lunar: "二十" },
    { d: 30, lunar: "廿一", today: true },
    { d: 1, lunar: "廿二" },
    { d: 2, lunar: "廿三" },
    { d: 3, lunar: "廿四" },
    { d: 4, lunar: "大雪", festival: true },
  ];

  return (
    <div className="real-panel real-calendar-panel">
      <div className="real-cal-meeting">
        <div>
          <span className="real-cal-badge mono">T-04:18 · LIVE</span>
          <strong>{zh ? "浮屿 v0.3.15 视觉与插件评审会" : "Fuyu v0.3.15 Design & Plugin Review"}</strong>
          <span className="real-cal-sub">15:00 – 15:45 · {zh ? "302 会议室 / 飞书会议" : "Room 302 / Online"}</span>
        </div>
        <button type="button" className="r-btn r-btn-allow" onClick={onJoinMeeting}>
          <Video size={13} /> {zh ? "一键入会" : "Join Now"}
        </button>
      </div>

      <div className="real-cal-strip">
        {days.map((item) => (
          <div key={item.d} className={`real-cal-day ${item.today ? "today" : ""}`}>
            <strong className="mono">{item.d}</strong>
            <span className={item.festival ? "festival" : ""}>{zh ? item.lunar : item.today ? "TODAY" : "DEC"}</span>
          </div>
        ))}
      </div>
    </div>
  );
}
