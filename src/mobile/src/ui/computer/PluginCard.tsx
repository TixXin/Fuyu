import { router } from "expo-router";
import { useState } from "react";
import { Pressable, StyleSheet, Switch, Text, View } from "react-native";
import { freshness, overflow, SHOWN_ITEMS } from "../../core/surfaceFreshness.ts";
import { iconFor } from "../../core/surfaceIcons.ts";
import { canCall, titleText, type Control, type SurfaceInfo, type Tone } from "../../core/surfaces.ts";
import { useLang, useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { useAgo } from "../useAgo.ts";
import { Chip, RoundButton, Tile } from "./Tile.tsx";
import { PluginCardList } from "./PluginCardList.tsx";
import { useSurfaceAction } from "./useSurfaceAction.ts";
import { surfaceCall } from "./useSurfaces.ts";

function toneColor(tone: Tone, palette: Palette): string {
  if (tone === "success") return palette.success;
  if (tone === "danger") return palette.danger;
  if (tone === "warning") return palette.wait;
  if (tone === "accent") return palette.run;
  return palette.text;
}

function ControlRow({ control, info, palette, act }: { control: Control; info: SurfaceInfo; palette: Palette; act: ReturnType<typeof useSurfaceAction> }) {
  const [value, setValue] = useState<number | boolean | null>(control.kind === "button" ? null : control.value);
  const dim = !canCall(info, control.method);
  const target = { plugin: info.plugin, surface: info.surface };
  const send = async (next?: number | boolean) => {
    const done = await act(control.method, () => surfaceCall(target, control.method, next === undefined ? { id: control.id } : { id: control.id, value: next }).then(() => true));
    if (done && next !== undefined) setValue(next);
  };
  if (control.kind === "button") return <Chip label={control.label} palette={palette} dim={dim} onPress={() => void send()} />;
  if (control.kind === "toggle") {
    return (
      <View style={styles.control}>
        <Text style={[styles.label, { color: palette.text }]}>{control.label}</Text>
        <Switch value={value === true} disabled={dim} onValueChange={(next) => void send(next)} />
      </View>
    );
  }
  const current = typeof value === "number" ? value : control.value;
  const clamp = (next: number) => Math.min(control.max, Math.max(control.min, Math.round(next / control.step) * control.step));
  return (
    <View style={styles.control}>
      <Text style={[styles.label, { color: palette.text }]}>{control.label}</Text>
      <Text style={[styles.value, { color: palette.textMuted }]}>{current}</Text>
      <RoundButton icon="minus" label={`${control.label} −`} palette={palette} dim={dim} onPress={() => void send(clamp(current - control.step))} />
      <RoundButton icon="plus" label={`${control.label} +`} palette={palette} dim={dim} onPress={() => void send(clamp(current + control.step))} />
    </View>
  );
}

export function PluginCard({ info, palette }: { info: SurfaceInfo; palette: Palette }) {
  const t = useText();
  const lang = useLang();
  const name = titleText(info.title, lang, info.plugin);
  const card = info.card;
  const title = card?.title ? `${card.title} · ${name}` : name;
  const act = useSurfaceAction(info, name);
  const wide = card?.kind === "list" || card?.kind === "controls";
  const ago = useAgo();
  const fresh = card ? freshness(info.updatedAt, card.staleAfterMs, Date.now()) : null;
  const stale = fresh?.stale === true;
  const hidden = card?.kind === "list" ? overflow(card.items.length) : 0;
  return (
    <Tile icon={iconFor(card?.kind === "status" ? card.icon : undefined)} title={title} palette={palette} wide={wide} off={!info.allowed.read}>
      <View style={[styles.body, stale && styles.stale]}>
      {!card ? (
        <Text style={[styles.small, { color: palette.subtle }]}>{info.error?.code === "UNSUPPORTED_VIEW" ? t("pcCardUnsupportedView") : info.error ? t("pcCardError") : t("pcPluginNoCard")}</Text>
      ) : card.kind === "status" ? (
        <>
          <Text numberOfLines={1} style={[styles.big, { color: toneColor(card.tone, palette) }]}>{card.value}</Text>
          {card.caption ? <Text numberOfLines={2} style={[styles.small, { color: palette.textMuted }]}>{card.caption}</Text> : null}
        </>
      ) : card.kind === "list" ? (
        card.items.length === 0 ? (
          <Text style={[styles.small, { color: palette.subtle }]}>{t("pcPluginEmpty")}</Text>
        ) : (
          <>
            <PluginCardList items={card.items.slice(0, SHOWN_ITEMS)} info={info} palette={palette} act={act} />
            {hidden > 0 ? (
              <Pressable accessibilityRole="button" onPress={() => router.push({ pathname: "/plugin-card", params: { plugin: info.plugin, surface: info.surface } })} style={styles.all}>
                <Text style={[styles.label, { color: palette.text }]}>{t("pcCardViewAll", { n: card.items.length })}</Text>
              </Pressable>
            ) : null}
          </>
        )
      ) : (
        <View style={styles.controls}>
          {card.controls.map((control) => (
            <ControlRow key={control.id} control={control} info={info} palette={palette} act={act} />
          ))}
        </View>
      )}
      </View>
      {card && fresh ? <Text numberOfLines={1} style={[styles.when, { color: stale ? palette.wait : palette.subtle }]}>{info.error ? t("pcCardError") : t(stale ? "pcCardStale" : "pcCardUpdated", { when: ago(fresh.at) })}</Text> : null}
    </Tile>
  );
}

const styles = StyleSheet.create({
  big: { fontSize: 18, fontWeight: "800" },
  small: { fontSize: 13 },
  label: { flex: 1, fontSize: 14, fontWeight: "600" },
  value: { fontSize: 14, fontVariant: ["tabular-nums"] },
  body: { gap: 8 },
  stale: { opacity: 0.55 },
  all: { paddingVertical: 4 },
  when: { fontSize: 12 },
  controls: { gap: 8 },
  control: { flexDirection: "row", alignItems: "center", gap: 8 },
});
