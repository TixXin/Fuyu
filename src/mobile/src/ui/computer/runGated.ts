import { hapticSuccess } from "../haptics.ts";
import { confirmAction } from "../confirm.ts";
import { announcePolite } from "../useStatusAnnouncements.ts";
import type { TextKey } from "../../i18n/zh.ts";
import { destructiveConfirm, needsConfirm } from "./destructiveAction.ts";

type Translate = (key: TextKey, params?: Record<string, string | number>) => string;
type Gated = { destructive?: unknown; dispatch: { kind: string } };

export function runGated(action: Gated, label: string, t: Translate, run: () => Promise<boolean> | void): void {
  if (!needsConfirm(action)) {
    void run();
    return;
  }
  const prompt = destructiveConfirm(t, label);
  confirmAction(prompt.title, prompt.body, { ok: prompt.ok, cancel: prompt.cancel }, () => {
    void Promise.resolve(run()).then((done) => {
      if (done === false) return;
      hapticSuccess();
      announcePolite(t("pcDestructiveDone", { name: label }));
    });
  });
}
