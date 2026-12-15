import { StyleSheet, Text, View } from "react-native";
import { mergeSystem, stepLevel, type SystemState } from "../../core/computerData.ts";
import { canCall, type SurfaceInfo } from "../../core/surfaces.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { hapticSelect } from "../haptics.ts";
import type { IconName } from "../Icon.tsx";
import { Icon } from "../Icon.tsx";
import { Chip, RoundButton, Tile } from "./Tile.tsx";
import { useSurfaceAction } from "./useSurfaceAction.ts";
import { useSurfaceData } from "./useSurfaceData.ts";

const read = (value: unknown, current: SystemState | null) => mergeSystem(current, value);

function Stepper({
  icon,
  value,
  muted = false,
  label,
  decLabel,
  incLabel,
  palette,
  dim,
  onStep,
}: {
  icon: IconName;
  value: number | null;
  muted?: boolean;
  label: string;
  decLabel: string;
  incLabel: string;
  palette: Palette;
  dim: boolean;
  onStep: (by: number) => void;
}) {
  const fillWidth = `${Math.max(0, Math.min(100, value ?? 0))}%` as const;
  return (
    <View style={styles.block}>
      <View style={styles.stepper}>
        <Icon name={icon} size={16} color={muted ? palette.subtle : palette.textMuted} />
        <Text accessibilityLabel={label} style={[styles.value, { color: muted ? palette.textMuted : palette.text }]}>
          {value === null ? "–" : `${value}%`}
        </Text>
        <View style={styles.buttons}>
          <RoundButton
            icon="minus"
            label={decLabel}
            palette={palette}
            dim={dim}
            onPress={() => {
              hapticSelect();
              onStep(-10);
            }}
          />
          <RoundButton
            icon="plus"
            label={incLabel}
            palette={palette}
            dim={dim}
            onPress={() => {
              hapticSelect();
              onStep(10);
            }}
          />
        </View>
      </View>
      <View style={[styles.track, { backgroundColor: palette.group }]}>
        <View style={[styles.fill, { width: fillWidth, backgroundColor: muted ? palette.subtle : palette.ink }]} />
      </View>
    </View>
  );
}

export function SystemTile({ info, palette }: { info: SurfaceInfo; palette: Palette }) {
  const t = useText();
  const title = t("pcSystem");
  const { data, call } = useSurfaceData<SystemState>(info, "snapshot", read);
  const act = useSurfaceAction(info, title);
  const dim = !canCall(info, "setVolume");
  const run = (method: string, params: Record<string, unknown>) => void act(method, () => call(method, params));
  const volLabel = t("pcVolume");
  const brightLabel = t("pcBrightness");
  return (
    <Tile icon="volume" title={title} palette={palette} off={!info.allowed.read}>
      <Stepper
        icon="volume"
        value={data?.muted ? 0 : data?.volume ?? null}
        muted={data?.muted === true}
        label={volLabel}
        decLabel={t("a11yDecrease", { name: volLabel })}
        incLabel={t("a11yIncrease", { name: volLabel })}
        palette={palette}
        dim={dim}
        onStep={(by) => run("setVolume", { level: stepLevel(data?.volume ?? null, by) })}
      />
      {data?.brightnessSettable ? (
        <Stepper
          icon="sun"
          value={data.brightness}
          label={brightLabel}
          decLabel={t("a11yDecrease", { name: brightLabel })}
          incLabel={t("a11yIncrease", { name: brightLabel })}
          palette={palette}
          dim={dim}
          onStep={(by) => run("setBrightness", { level: stepLevel(data.brightness, by) })}
        />
      ) : null}
      <View style={styles.chips}>
        <Chip
          label={t("pcMute")}
          palette={palette}
          on={data?.muted === true}
          dim={dim}
          onPress={() => {
            hapticSelect();
            run("setMuted", { muted: !data?.muted });
          }}
        />
        <Chip
          label={t("pcKeepAwake")}
          palette={palette}
          on={data?.keepAwake === true}
          dim={dim}
          onPress={() => {
            hapticSelect();
            run("setKeepAwake", { active: !data?.keepAwake });
          }}
        />
      </View>
    </Tile>
  );
}

const styles = StyleSheet.create({
  block: { gap: 6 },
  stepper: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 6 },
  value: { flex: 1, minWidth: 44, fontSize: 15, fontWeight: "700", fontVariant: ["tabular-nums"] },
  buttons: { flexDirection: "row", gap: 6 },
  track: { height: 5, borderRadius: 3, overflow: "hidden" },
  fill: { height: "100%", borderRadius: 3 },
  chips: { flexDirection: "row", flexWrap: "wrap", gap: 6, marginTop: 2 },
});
