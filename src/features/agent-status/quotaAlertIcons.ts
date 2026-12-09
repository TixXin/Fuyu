import { BellRing, Gauge, RotateCcw, Wallet } from "lucide-react";

export const QUOTA_ALERT_ICONS = { low: Gauge, reset: RotateCcw, budget: Wallet, officialReset: BellRing } as const;
