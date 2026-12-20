import { useCallback, useEffect, useMemo, useState } from "react";
import { islandRanBefore } from "../../lib/settings/installState";
import { runIslandAction } from "../../features/plugin-kernel/useIslandContributions";
import { useTranslation } from "../../i18n";
import {
  getGuideAppVersion,
  openFirstRunOnboardingWindow,
  openOnboardingWindow,
  openWhatsNewOnboardingWindow,
} from "../onboarding/api";
import {
  ONBOARDING_DIRECTOR_STORAGE_KEY,
  ONBOARDING_WELCOME_STORAGE_KEY,
  isNewerGuideVersion,
  parseDirectorCommand,
  parseWelcome,
  readGuideSeenVersion,
  writeGuideSeenVersion,
  type WelcomeKind,
} from "../onboarding/storage";
import { formatCollapsedGreeting, resolveEmptyIslandGreeting, setIslandFirstRunSession } from "./emptyIsland";
import type { IslandMode, IslandPage } from "./types";

const OPEN_DELAY_MS = 1_200;
const WELCOME_MS = 6_000;
const DIRECTOR_NOTIFY_MS = 3_200;
const WELCOME_SOURCE = "fuyu.onboarding";

let opened = false;

export type IslandDirectorHandlers = {
  openIslandPage: (page: IslandPage) => void;
  collapseIsland: () => void;
  tuckIsland: () => void;
  revealIsland: () => void;
};

export type EmptyGreetingNoticeController = {
  active: boolean;
  text: string | null;
  openGuide: () => void;
  dismiss: () => void;
};

export function useFirstRunGuide(
  director?: IslandDirectorHandlers,
  mode: IslandMode = "collapsed",
  isEmptyIsland = false,
): EmptyGreetingNoticeController {
  const t = useTranslation();
  const [firstRun] = useState(() => {
    const initial = !islandRanBefore();
    setIslandFirstRunSession(initial);
    return initial;
  });
  const [welcome, setWelcome] = useState<WelcomeKind | null>(null);
  const [dismissed, setDismissed] = useState(false);
  const greetingText = t.island.emptyGreeting;
  const name = greetingText.senderName;

  useEffect(() => {
    if (mode === "expanded") {
      setDismissed(true);
      setWelcome(null);
    }
  }, [mode]);

  useEffect(() => {
    if (opened) return;
    if (firstRun) {
      const timer = window.setTimeout(() => {
        opened = true;
        openFirstRunOnboardingWindow();
      }, OPEN_DELAY_MS);
      return () => window.clearTimeout(timer);
    }
    let cancelled = false;
    let timer = 0;
    void getGuideAppVersion()
      .then((version) => {
        if (cancelled || opened) return;
        const seen = readGuideSeenVersion();
        if (!seen) {
          writeGuideSeenVersion(version);
          return;
        }
        if (!isNewerGuideVersion(version, seen)) return;
        timer = window.setTimeout(() => {
          if (cancelled || opened) return;
          opened = true;
          openWhatsNewOnboardingWindow(seen);
        }, OPEN_DELAY_MS);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [firstRun]);

  useEffect(() => {
    if (!welcome) return;
    const timer = window.setTimeout(() => setWelcome(null), WELCOME_MS);
    return () => window.clearTimeout(timer);
  }, [welcome]);

  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key === ONBOARDING_WELCOME_STORAGE_KEY) {
        const kind = parseWelcome(event.newValue);
        if (!kind) return;
        const title = kind === "hello" ? greetingText.helloTitle : greetingText.readyTitle;
        const body = kind === "hello" ? greetingText.helloBody : greetingText.readyBody;
        const delivered = runIslandAction("notify", {
          pluginId: WELCOME_SOURCE,
          pluginName: { "zh-CN": name, en: name },
          title,
          body,
          durationMs: WELCOME_MS,
          actions: [],
          layout: "card",
        });
        if (!delivered) {
          setDismissed(false);
          setWelcome(kind);
        }
        return;
      }
      if (event.key === ONBOARDING_DIRECTOR_STORAGE_KEY && director) {
        const cmd = parseDirectorCommand(event.newValue);
        if (!cmd) return;
        if (cmd.action === "expand") {
          director.revealIsland();
          director.openIslandPage(cmd.page ?? "fuyu");
        } else if (cmd.action === "collapse") {
          director.revealIsland();
          director.collapseIsland();
        } else if (cmd.action === "tuck") {
          director.tuckIsland();
        } else if (cmd.action === "reveal") {
          director.revealIsland();
        } else if (cmd.action === "notify") {
          director.revealIsland();
          director.collapseIsland();
          runIslandAction("notify", {
            pluginId: WELCOME_SOURCE,
            pluginName: { "zh-CN": name, en: name },
            title: cmd.title,
            body: cmd.body,
            durationMs: DIRECTOR_NOTIFY_MS,
            actions: [],
            layout: "card",
          });
        }
      }
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, [greetingText, name, director]);

  const dismiss = useCallback(() => {
    setDismissed(true);
    setWelcome(null);
  }, []);

  const openGuide = useCallback(() => {
    dismiss();
    openOnboardingWindow();
  }, [dismiss]);

  return useMemo(() => {
    const active = resolveEmptyIslandGreeting({ firstRun, isEmptyIsland, welcome, dismissed });
    if (!active) return { active: false, text: null, openGuide, dismiss };
    const title = active.kind === "hello" ? greetingText.helloTitle : greetingText.readyTitle;
    const body = active.kind === "hello" ? greetingText.helloBody : greetingText.readyBody;
    return {
      active: true,
      text: formatCollapsedGreeting(title, body),
      openGuide,
      dismiss,
    };
  }, [dismiss, dismissed, firstRun, greetingText, isEmptyIsland, openGuide, welcome]);
}
