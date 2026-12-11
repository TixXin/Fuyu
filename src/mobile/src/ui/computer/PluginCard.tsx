import { useState } from "react";
import { StyleSheet, Switch, Text, View } from "react-native";
import { canCall, titleText, type Control, type SurfaceInfo, type Tone } from "../../core/surfaces.ts";
import { useLang, useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import type { IconName } from "../Icon.tsx";
import { Icon } from "../Icon.tsx";
import { Chip, RoundButton, Tile } from "./Tile.tsx";
import { useSurfaceAction } from "./useSurfaceAction.ts";
import { surfaceCall } from "./useSurfaces.ts";

function iconFor(name: string | undefined): IconName {
  if (!name) return "box";
  if (name.startsWith("sun")) return "sun";
  if (name.startsWith("cloud") || name === "snowflake") return "cloud";
  return "box";
}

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
  const title = card?.title ? `${card.title} · ${t("pcPluginTag")}` : `${name} · ${t("pcPluginTag")}`;
  const act = useSurfaceAction(info, name);
  const wide = card?.kind === "list" || card?.kind === "controls";
  return (
    <Tile icon={iconFor(card?.kind === "status" ? card.icon : undefined)} title={title} palette={palette} wide={wide} off={!info.allowed.read}>
      {!card ? (
        <Text style={[styles.small, { color: palette.subtle }]}>{t("pcPluginNoCard")}</Text>
      ) : card.kind === "status" ? (
        <>
          <Text numberOfLines={1} style={[styles.big, { color: toneColor(card.tone, palette) }]}>{card.value}</Text>
          {card.caption ? <Text numberOfLines={2} style={[styles.small, { color: palette.textMuted }]}>{card.caption}</Text> : null}
        </>
      ) : card.kind === "list" ? (
        card.items.length === 0 ? (
          <Text style={[styles.small, { color: palette.subtle }]}>{t("pcPluginEmpty")}</Text>
        ) : (
          card.items.slice(0, 5).map((item) => (
            <View key={item.id} style={styles.item}>
              <Icon name="right" size={12} color={palette.subtle} />
              <View style={styles.itemText}>
                <Text numberOfLines={1} style={[styles.label, { color: palette.text }]}>{item.title}</Text>
                {item.caption ? <Text numberOfLines={1} style={[styles.small, { color: palette.textMuted }]}>{item.caption}</Text> : null}
              </View>
              {item.action ? (
                <Chip label={item.action.label} palette={palette} dim={!canCall(info, item.action.method)} onPress={() => void act(item.action?.method ?? "", () => surfaceCall({ plugin: info.plugin, surface: info.surface }, item.action?.method ?? "", { id: item.id }))} />
              ) : null}
            </View>
          ))
        )
      ) : (
        <View style={styles.controls}>
          {card.controls.map((control) => (
            <ControlRow key={control.id} control={control} info={info} palette={palette} act={act} />
          ))}
        </View>
      )}
    </Tile>
  );
}

const styles = StyleSheet.create({
  big: { fontSize: 18, fontWeight: "800" },
  small: { fontSize: 13 },
  label: { flex: 1, fontSize: 14, fontWeight: "600" },
  value: { fontSize: 14, fontVariant: ["tabular-nums"] },
  item: { flexDirection: "row", alignItems: "center", gap: 8 },
  itemText: { flex: 1, minWidth: 0 },
  controls: { gap: 8 },
  control: { flexDirection: "row", alignItems: "center", gap: 8 },
});
