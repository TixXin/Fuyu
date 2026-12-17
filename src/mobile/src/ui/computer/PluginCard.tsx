import { router } from "expo-router";
import { useState } from "react";
import { Pressable, StyleSheet, Switch, Text, View } from "react-native";
import { freshness, overflow, SHOWN_ITEMS } from "../../core/surfaceFreshness.ts";
import { iconFor } from "../../core/surfaceIcons.ts";
import { canCall, titleText, type SurfaceInfo, type Tone } from "../../core/surfaces.ts";
import {
  actionMethodOf,
  iconNameOf,
  resolveViewText,
  viewFromLegacyCard,
  type ViewAction,
  type ViewControl,
} from "../../core/viewProtocol.ts";
import { useLang, useText } from "../../i18n/useText.ts";
import { openLink } from "../openLink.ts";
import type { Palette } from "../../theme/tokens.ts";
import { useAgo } from "../useAgo.ts";
import { runGated } from "./runGated.ts";
import { Chip, RoundButton, Tile } from "./Tile.tsx";
import { PluginCardList } from "./PluginCardList.tsx";
import { useSurfaceAction } from "./useSurfaceAction.ts";
import { surfaceCall } from "./useSurfaces.ts";

function toneColor(tone: Tone | undefined, palette: Palette): string {
  if (tone === "success") return palette.success;
  if (tone === "danger") return palette.danger;
  if (tone === "warning") return palette.wait;
  if (tone === "accent" || tone === "info") return palette.run;
  return palette.text;
}

function runAction(
  action: ViewAction,
  targetId: string,
  info: SurfaceInfo,
  act: ReturnType<typeof useSurfaceAction>,
  lang: "zh" | "en",
  nextValue?: number | boolean,
): Promise<boolean> {
  if (action.dispatch.kind === "openUrl") {
    openLink(action.dispatch.url, lang);
    return Promise.resolve(true);
  }
  const method = actionMethodOf(action);
  if (!method) return Promise.resolve(false);
  const target = { plugin: info.plugin, surface: info.surface };
  const params = nextValue === undefined ? { id: targetId } : { id: targetId, value: nextValue };
  return act(method, () => surfaceCall(target, method, params).then(() => true)).then((done) => Boolean(done));
}

function ControlRow({
  control,
  info,
  lang,
  palette,
  act,
}: {
  control: ViewControl;
  info: SurfaceInfo;
  lang: "zh" | "en";
  palette: Palette;
  act: ReturnType<typeof useSurfaceAction>;
}) {
  const t = useText();
  const [value, setValue] = useState<number | boolean | null>(control.kind === "button" ? null : control.value);
  const method = actionMethodOf(control.action);
  const dim = control.action.dispatch.kind !== "openUrl" && (!method || !canCall(info, method));
  const label = resolveViewText(control.label, lang, control.id);
  const send = (next?: number | boolean) =>
    runGated(control.action, label, t, async () => {
      const done = await runAction(control.action, control.id, info, act, lang, next);
      if (done && next !== undefined) setValue(next);
      return done;
    });
  if (control.kind === "button") return <Chip label={label} palette={palette} dim={dim} onPress={() => send()} />;
  if (control.kind === "toggle") {
    return (
      <View style={styles.control}>
        <Text style={[styles.label, { color: palette.text }]}>{label}</Text>
        <Switch value={value === true} disabled={dim} onValueChange={(next) => send(next)} />
      </View>
    );
  }
  const current = typeof value === "number" ? value : control.value;
  const clamp = (next: number) => Math.min(control.max, Math.max(control.min, Math.round(next / control.step) * control.step));
  return (
    <View style={styles.control}>
      <Text style={[styles.label, { color: palette.text }]}>{label}</Text>
      <Text style={[styles.value, { color: palette.textMuted }]}>{current}</Text>
      <RoundButton icon="minus" label={`${label} −`} palette={palette} dim={dim} onPress={() => send(clamp(current - control.step))} />
      <RoundButton icon="plus" label={`${label} +`} palette={palette} dim={dim} onPress={() => send(clamp(current + control.step))} />
    </View>
  );
}

export function PluginCard({ info, palette }: { info: SurfaceInfo; palette: Palette }) {
  const t = useText();
  const lang = useLang();
  const name = titleText(info.title, lang, info.plugin);
  const doc = info.view ?? (info.card ? viewFromLegacyCard(info.card) : null);
  const docTitle = doc?.title ? resolveViewText(doc.title, lang) : "";
  const title = docTitle ? `${docTitle} · ${name}` : name;
  const act = useSurfaceAction(info, name);
  const block = doc?.block ?? null;
  const wide = block?.type === "list" || block?.type === "controls";
  const ago = useAgo();
  const staleLimit = doc?.staleAfterMs ?? (block?.type === "metric" ? block.staleAfterMs : undefined) ?? info.card?.staleAfterMs;
  const fresh = doc ? freshness(info.updatedAt, staleLimit, Date.now()) : null;
  const stale = fresh?.stale === true;
  const hidden = block?.type === "list" ? overflow(block.items.length) : 0;
  const tileIcon = iconFor(block?.type === "metric" ? iconNameOf(block.icon) : undefined);

  return (
    <Tile icon={tileIcon} title={title} palette={palette} wide={wide} off={!info.allowed.read}>
      <View style={[styles.body, stale && styles.stale]}>
        {!block ? (
          <Text style={[styles.small, { color: palette.subtle }]}>{info.error?.code === "UNSUPPORTED_VIEW" ? t("pcCardUnsupportedView") : info.error ? t("pcCardError") : t("pcPluginNoCard")}</Text>
        ) : block.type === "metric" ? (
          <>
            <View style={styles.metricRow}>
              <Text numberOfLines={1} style={[styles.big, { color: toneColor(block.tone, palette) }]}>{resolveViewText(block.value, lang)}</Text>
              {block.trend ? (
                <Text numberOfLines={1} style={[styles.small, { color: palette.textMuted }]}>
                  {block.trend.direction === "up" ? "▲" : block.trend.direction === "down" ? "▼" : "●"}
                  {block.trend.label ? ` ${resolveViewText(block.trend.label, lang)}` : ""}
                </Text>
              ) : null}
            </View>
            {block.caption ? <Text numberOfLines={2} style={[styles.small, { color: palette.textMuted }]}>{resolveViewText(block.caption, lang)}</Text> : null}
            {typeof block.progress === "number" ? (
              <View style={[styles.progress, { backgroundColor: palette.fill }]}>
                <View style={[styles.progressFill, { backgroundColor: palette.run, width: `${Math.max(0, Math.min(100, block.progress * 100))}%` }]} />
              </View>
            ) : null}
            {block.actions && block.actions.length > 0 ? (
              <View style={styles.actions}>
                {block.actions.map((action) => {
                  const method = actionMethodOf(action);
                  const dim = action.dispatch.kind !== "openUrl" && (!method || !canCall(info, method));
                  return (
                    <Chip
                      key={action.id}
                      label={resolveViewText(action.title, lang, action.id)}
                      palette={palette}
                      dim={dim}
                      onPress={() => runGated(action, resolveViewText(action.title, lang, action.id), t, () => runAction(action, action.id, info, act, lang))}
                    />
                  );
                })}
              </View>
            ) : null}
          </>
        ) : block.type === "list" ? (
          block.items.length === 0 ? (
            <Text style={[styles.small, { color: palette.subtle }]}>{t("pcPluginEmpty")}</Text>
          ) : (
            <>
              <PluginCardList items={block.items.slice(0, SHOWN_ITEMS)} info={info} palette={palette} act={act} />
              {hidden > 0 ? (
                <Pressable accessibilityRole="button" onPress={() => router.push({ pathname: "/plugin-card", params: { plugin: info.plugin, surface: info.surface } })} style={styles.all}>
                  <Text style={[styles.label, { color: palette.text }]}>{t("pcCardViewAll", { n: block.items.length })}</Text>
                </Pressable>
              ) : null}
            </>
          )
        ) : (
          <View style={styles.controls}>
            {block.items.map((control) => (
              <ControlRow key={control.id} control={control} info={info} lang={lang} palette={palette} act={act} />
            ))}
          </View>
        )}
      </View>
      {doc && fresh ? <Text numberOfLines={1} style={[styles.when, { color: stale ? palette.wait : palette.subtle }]}>{info.error ? t("pcCardError") : t(stale ? "pcCardStale" : "pcCardUpdated", { when: ago(fresh.at) })}</Text> : null}
    </Tile>
  );
}

const styles = StyleSheet.create({
  big: { fontSize: 18, fontWeight: "800" },
  small: { fontSize: 13 },
  label: { flex: 1, fontSize: 14, fontWeight: "600" },
  value: { fontSize: 14, fontVariant: ["tabular-nums"] },
  body: { gap: 8 },
  metricRow: { flexDirection: "row", alignItems: "baseline", gap: 6 },
  progress: { height: 5, borderRadius: 999, overflow: "hidden" },
  progressFill: { height: "100%", borderRadius: 999 },
  actions: { flexDirection: "row", flexWrap: "wrap", gap: 6 },
  stale: { opacity: 0.55 },
  all: { paddingVertical: 4 },
  when: { fontSize: 12 },
  controls: { gap: 8 },
  control: { flexDirection: "row", alignItems: "center", gap: 8 },
});
