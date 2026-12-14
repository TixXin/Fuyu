import { StyleSheet, Text, View } from "react-native";
import { readTrack, type Track } from "../../core/computerData.ts";
import { canCall, type SurfaceInfo } from "../../core/surfaces.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { RoundButton, Tile } from "./Tile.tsx";
import { useSurfaceAction } from "./useSurfaceAction.ts";
import { useSurfaceData } from "./useSurfaceData.ts";

const read = (value: unknown, current: Track | null) => readTrack(value) ?? current;

export function MediaTile({ info, palette }: { info: SurfaceInfo; palette: Palette }) {
  const t = useText();
  const title = t("pcMedia");
  const { data, call } = useSurfaceData<Track>(info, "nowPlaying", read);
  const act = useSurfaceAction(info, title);
  const press = (method: string) => void act(method, () => call(method));
  const dim = !canCall(info, "playPause");
  const idle = !data || !data.available || !data.title;
  return (
    <Tile icon="music" title={title} palette={palette} wide off={!info.allowed.read}>
      <View style={styles.row}>
        <View style={styles.text}>
          <Text numberOfLines={1} style={[styles.big, { color: idle ? palette.subtle : palette.text }]}>
            {idle ? t("pcMediaIdle") : data.title}
          </Text>
          {!idle && (data.artist || data.sourceApp) ? (
            <Text numberOfLines={1} style={[styles.small, { color: palette.textMuted }]}>
              {[data.artist, data.sourceApp].filter(Boolean).join(" · ")}
            </Text>
          ) : null}
        </View>
        <RoundButton icon="prev" label={t("pcPrevious")} palette={palette} dim={dim || idle || !data.canPrevious} onPress={() => press("previous")} />
        <RoundButton icon={data?.playing ? "pause" : "play"} label={data?.playing ? t("pcPause") : t("pcPlay")} palette={palette} ink dim={dim || idle} onPress={() => press("playPause")} />
        <RoundButton icon="next" label={t("pcNext")} palette={palette} dim={dim || idle || !data.canNext} onPress={() => press("next")} />
      </View>
    </Tile>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 8 },
  text: { flex: 1, minWidth: 140 },
  big: { fontSize: 17, fontWeight: "700" },
  small: { fontSize: 13, marginTop: 2 },
});
