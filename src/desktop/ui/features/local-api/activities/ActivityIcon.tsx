import { Activity, Bell, CircleCheck, CircleX, Download, FlaskConical, Hammer, RefreshCw, Rocket, SquareTerminal, Upload, type LucideIcon } from "lucide-react";
import type { LocalApiActivity } from "./activityModel.ts";

const ICONS: Readonly<Record<string, LucideIcon>> = {
  download: Download,
  upload: Upload,
  build: Hammer,
  test: FlaskConical,
  deploy: Rocket,
  sync: RefreshCw,
  terminal: SquareTerminal,
  bell: Bell,
};

export function ActivityIcon({ activity, size = 14 }: { activity: LocalApiActivity; size?: number }) {
  const Icon = activity.state === "success" ? CircleCheck : activity.state === "failed" ? CircleX : (activity.icon && ICONS[activity.icon]) || Activity;
  return <Icon className={`local-api-activity__icon local-api-activity__icon--${activity.state}`} size={size} strokeWidth={2} aria-hidden="true" />;
}
