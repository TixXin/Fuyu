import { Alert, StyleSheet, Text, View } from "react-native";
import { readActions, readRun, type ActionInfo } from "../../core/computerData.ts";
import { canCall, titleText, type SurfaceInfo } from "../../core/surfaces.ts";
import { useLang, useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Chip, Tile } from "./Tile.tsx";
import { useSurfaceAction } from "./useSurfaceAction.ts";
import { useSurfaceData } from "./useSurfaceData.ts";
import { surfaceCall } from "./useSurfaces.ts";

const read = (value: unknown) => readActions(value);

export function ActionsTile({ info, palette }: { info: SurfaceInfo; palette: Palette }) {
  const t = useText();
  const lang = useLang();
  const title = t("pcActions");
  const { data } = useSurfaceData<ActionInfo[]>(info, "list", read);
  const act = useSurfaceAction(info, title);
  const actions = data ?? [];
  const dim = !canCall(info, "run");

  const run = async (action: ActionInfo, name: string) => {
    const value = await act("run", () => surfaceCall({ plugin: info.plugin, surface: info.surface }, "run", { id: action.id }));
    if (!value) return;
    const result = readRun(value);
    if (result.state === "done") Alert.alert(t("pcRanTitle", { name }), result.output ?? t("pcRanDone"));
    else if (result.state.startsWith("needs-")) Alert.alert(t("pcRanTitle", { name }), t("pcRanNeedsComputer"));
    else Alert.alert(t("pcRanTitle", { name }), result.error ?? t("pcRanFailed"));
  };

  const ask = (action: ActionInfo) => {
    const name = titleText(action.title, lang, action.id);
    if (dim) return void act("run", async () => null);
    Alert.alert(t("pcRunAsk", { name }), t("pcRunAskBody"), [
      { text: t("pcCancel"), style: "cancel" },
      { text: t("pcRun"), onPress: () => void run(action, name) },
    ]);
  };

  return (
    <Tile icon="zap" title={title} palette={palette} off={!info.allowed.read}>
      {actions.length ? (
        <View style={styles.chips}>
          {actions.slice(0, 6).map((action) => (
            <Chip key={action.id} label={titleText(action.title, lang, action.id)} palette={palette} dim={dim} onPress={() => ask(action)} />
          ))}
        </View>
      ) : (
        <Text style={[styles.small, { color: palette.subtle }]}>{t("pcNoActions")}</Text>
      )}
    </Tile>
  );
}

const styles = StyleSheet.create({
  chips: { flexDirection: "row", flexWrap: "wrap", gap: 6 },
  small: { fontSize: 13 },
});
