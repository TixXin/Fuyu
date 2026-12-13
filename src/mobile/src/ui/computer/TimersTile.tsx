import { useEffect, useState } from "react";
import { StyleSheet, Text, View } from "react-native";
import { clockText, leadTimer, readTimers, shownMs, type TimerInfo } from "../../core/computerData.ts";
import { canCall, type SurfaceInfo } from "../../core/surfaces.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { confirmAction } from "../confirm.ts";
import { Chip, RoundButton, Tile } from "./Tile.tsx";
import { useSurfaceAction } from "./useSurfaceAction.ts";
import { useSurfaceData } from "./useSurfaceData.ts";

const read = (value: unknown, current: TimerInfo[] | null) => (value && typeof value === "object" && "timers" in value ? readTimers(value) : current);

function useNow(running: boolean) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!running) return undefined;
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [running]);
  return running ? now : Date.now();
}

export function TimersTile({ info, palette }: { info: SurfaceInfo; palette: Palette }) {
  const t = useText();
  const title = t("pcTimers");
  const { data, call } = useSurfaceData<TimerInfo[]>(info, "list", read);
  const act = useSurfaceAction(info, title);
  const lead = leadTimer(data ?? []);
  const now = useNow(lead?.runningSince != null);
  const dim = !canCall(info, "pause");
  const run = (method: string, params?: Record<string, unknown>) => void act(method, () => call(method, params));
  const askRemove = (id: string) => {
    if (dim) return void act("remove", async () => null);
    confirmAction(
      t("pcRemoveTimerAsk"),
      t("pcRemoveTimerBody"),
      { ok: t("pcRemoveTimerConfirm"), cancel: t("pcCancel") },
      () => run("remove", { id }),
    );
  };
  return (
    <Tile icon="timer" title={title} palette={palette} off={!info.allowed.read}>
      {lead ? (
        <>
          <Text style={[styles.clock, { color: lead.alerted ? palette.danger : palette.text }]}>{lead.alerted ? t("pcTimerRinging") : clockText(shownMs(lead, now))}</Text>
          <Text numberOfLines={1} style={[styles.small, { color: palette.textMuted }]}>
            {t(lead.kind === "countdown" ? "pcCountdown" : "pcStopwatch")}
            {(data?.length ?? 0) > 1 ? ` · ${t("pcTimersMore", { n: (data?.length ?? 1) - 1 })}` : ""}
          </Text>
          <View style={styles.row}>
            {lead.alerted ? (
              <Chip label={t("pcSilence")} palette={palette} on dim={dim} onPress={() => run("dismissRinging")} />
            ) : (
              <>
                <RoundButton icon={lead.runningSince !== null ? "pause" : "play"} label={lead.runningSince !== null ? t("pcPause") : t("pcResume")} palette={palette} ink dim={dim} onPress={() => run(lead.runningSince !== null ? "pause" : "resume", { id: lead.id })} />
                {lead.kind === "countdown" ? <RoundButton icon="plus" label={t("pcExtend")} palette={palette} dim={dim} onPress={() => run("extend", { id: lead.id })} /> : null}
                <RoundButton icon="trash" label={t("pcRemoveTimer")} palette={palette} dim={dim} onPress={() => askRemove(lead.id)} />
              </>
            )}
          </View>
        </>
      ) : (
        <>
          <Text style={[styles.small, { color: palette.subtle }]}>{t("pcNoTimers")}</Text>
          <View style={styles.row}>
            <Chip label={t("pcStartMinutes", { n: 25 })} palette={palette} dim={dim} onPress={() => run("start", { minutes: 25 })} />
          </View>
        </>
      )}
    </Tile>
  );
}

const styles = StyleSheet.create({
  clock: { fontSize: 24, fontWeight: "800", fontVariant: ["tabular-nums"] },
  small: { fontSize: 13 },
  row: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 6 },
});
