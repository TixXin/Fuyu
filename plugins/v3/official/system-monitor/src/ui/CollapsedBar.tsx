import type { Context } from "@fuyu/plugin-base";
import type { HoldInterest } from "../presence.ts";
import { useSystemMonitor } from "../useSystemMonitor.ts";
import { barCells } from "./barCells.ts";

function NetworkCell({ rates }: { rates: { down: string; up: string } }) {
  return (
    <span className="fuyu-sysmon-bar__cell fuyu-sysmon-bar__cell--network">
      <span className="fuyu-sysmon-bar__rate fuyu-sysmon-bar__rate--down">
        <i>↓</i>
        {rates.down}
      </span>
      <span className="fuyu-sysmon-bar__rate fuyu-sysmon-bar__rate--up">
        <i>↑</i>
        {rates.up}
      </span>
    </span>
  );
}

export function CollapsedBar({ host, hold, visible }: { host: Context["host"]; hold: HoldInterest; visible: boolean }) {
  const { state, locale } = useSystemMonitor(host, visible ? "bar" : "once", hold);
  const cells = barCells(state, locale);
  if (cells.length === 0) return null;
  return (
    <span className="fuyu-sysmon-bar" title={cells.map((cell) => cell.title).join(" · ")}>
      {cells.map((cell) =>
        cell.rates ? (
          <NetworkCell key={cell.key} rates={cell.rates} />
        ) : (
          <span key={cell.key} className={`fuyu-sysmon-bar__cell fuyu-sysmon-bar__cell--${cell.level}`}>
            <b>{cell.value}</b>
            <em>{cell.label}</em>
          </span>
        ),
      )}
    </span>
  );
}
