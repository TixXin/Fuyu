import type { updateZh } from "./updateZh.ts";

export const updateEn: Record<keyof typeof updateZh, string> = {
  updateCheckTitle: "Check for updates",
  updateChecking: "Checking…",
  updateUpToDate: "You're on the latest version (v{version})",
  updateAvailableTitle: "Update available (v{version})",
  updateAvailableHint: "New version v{version}",
  updateAvailableBody: "You're on v{current}. Download v{latest} from GitHub.",
  updateAvailableBodyWithNotes: "You're on v{current}. Download v{latest} from GitHub.\n\n{notes}",
  updateDownloadAction: "Download on GitHub",
  updateOpenDownloadsAction: "Open download page",
  updateRateLimitedTitle: "Can't check right now",
  updateRateLimitedBody: "GitHub rate limit reached. Try again later or open the download page directly.",
  updateFailedTitle: "Update check failed",
  updateFailedBody: "Couldn't reach GitHub. Check your connection or open the download page directly.",
};
