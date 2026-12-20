import { router } from "expo-router";
import { StyleSheet, Text } from "react-native";
import { useRpc } from "../../core/useRpc.ts";
import { useText } from "../../i18n/useText.ts";
import type { Palette } from "../../theme/tokens.ts";
import { Tile } from "./Tile.tsx";

type TodoSummary = { todos?: { completed?: boolean }[] };

export function TodosTile({ palette, online }: { palette: Palette; online: boolean }) {
  const t = useText();
  const day = useRpc<TodoSummary>("todos.list", undefined, ["todos.changed"], online);
  const items = day.data?.todos;
  const open = items ? items.filter((item) => !item.completed).length : null;
  const summary = open === null ? t("pcTodosHint") : open === 0 ? t("todosNone") : t("todosLeft", { n: open });
  return (
    <Tile icon="list" title={t("tabTodos")} palette={palette} wide onPress={() => router.push("/todos")}>
      <Text numberOfLines={2} style={[styles.text, { color: open !== null && open > 0 ? palette.text : palette.textMuted }]}>
        {summary}
      </Text>
    </Tile>
  );
}

const styles = StyleSheet.create({
  text: { fontSize: 14, fontWeight: "600" },
});
