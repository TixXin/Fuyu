import { useState } from "react";
import { Alert, FlatList, Pressable, RefreshControl, StyleSheet, Text, TextInput, View } from "react-native";
import { connection, errorCode } from "../../src/core/connection.ts";
import { errorKey, useConnection } from "../../src/core/useConnection.ts";
import { useRpc } from "../../src/core/useRpc.ts";
import { dayKind, shiftDate } from "../../src/core/todoDays.ts";
import { useText } from "../../src/i18n/useText.ts";
import { useTheme } from "../../src/theme/useTheme.ts";
import { EmptyState } from "../../src/ui/EmptyState.tsx";
import { Icon } from "../../src/ui/Icon.tsx";
import { Screen } from "../../src/ui/Screen.tsx";
import { DayBar, useDayLabel } from "../../src/ui/todos/DayBar.tsx";

type Todo = { id: string; title: string; completed: boolean; createdAt: number; project?: string; deadline?: string };
type Day = { date: string; todos: Todo[]; scheduled?: Todo[]; activeTodoId: string | null };

export default function TodosScreen() {
  const t = useText();
  const palette = useTheme();
  const online = useConnection().state === "online";
  const dayLabel = useDayLabel();
  const [today, setToday] = useState<string | null>(null);
  const [offset, setOffset] = useState(0);
  const kind = today ? dayKind(offset) : "today";
  const date = today && offset !== 0 ? shiftDate(today, offset) : null;
  const day = useRpc<Day>("todos.list", date ? { date } : undefined, ["todos.changed"]);
  const shown = day.data && (date ? day.data.date === date : !today || day.data.date === today) ? day.data : null;
  if (!today && !date && day.data) setToday(day.data.date);
  const [draft, setDraft] = useState("");
  const [flipped, setFlipped] = useState<Record<string, boolean>>({});
  const source = kind === "future" ? (shown?.scheduled ?? []).map((todo) => ({ ...todo, completed: false })) : (shown?.todos ?? []);
  const all = source.map((todo) => (todo.id in flipped ? { ...todo, completed: flipped[todo.id] } : todo));
  const todos = [...all.filter((todo) => !todo.completed), ...all.filter((todo) => todo.completed)];
  const open = todos.filter((todo) => !todo.completed).length;
  const missing = kind === "past" && !shown && day.error !== null;
  const count = !shown ? null : kind === "today" ? t("todosLeft", { n: open }) : kind === "past" ? t("todosDoneOf", { done: todos.length - open, n: todos.length }) : null;

  const call = async (method: string, params: Record<string, unknown>) => {
    const client = connection.rpc;
    if (!client) return false;
    try {
      await client.request(method, params);
      await day.reload();
      return true;
    } catch (failure) {
      const key = errorKey(errorCode(failure));
      Alert.alert(t("todosFailed"), key ? t(key) : undefined);
      return false;
    }
  };
  const add = async () => {
    const title = draft.trim();
    if (!title) return;
    setDraft("");
    if (!(await call("todos.add", date && kind === "future" ? { title, date } : { title }))) setDraft(title);
  };
  const toggle = async (todo: Todo) => {
    setFlipped((current) => ({ ...current, [todo.id]: !todo.completed }));
    await call("todos.update", { id: todo.id, completed: !todo.completed });
    setFlipped((current) => {
      const next = { ...current };
      delete next[todo.id];
      return next;
    });
  };
  const remove = (todo: Todo) =>
    Alert.alert(t("todosRemoveTitle"), todo.title, [
      { text: t("cancel"), style: "cancel" },
      { text: t("todosRemove"), style: "destructive", onPress: () => void call("todos.remove", { id: todo.id }) },
    ]);

  return (
    <Screen title={t("tabTodos")} right={count ? <Text style={[styles.count, { color: palette.textMuted }]}>{count}</Text> : null}>
      {today ? (
        <DayBar
          today={today}
          offset={offset}
          onChange={(next) => {
            setFlipped({});
            setOffset(next);
          }}
        />
      ) : null}
      {kind === "past" ? null : (
      <View style={[styles.add, { backgroundColor: palette.surface, borderColor: palette.border }]}>
        <TextInput
          value={draft}
          onChangeText={setDraft}
          editable={online}
          placeholder={kind === "future" && today ? t("todosPlaceholderFor", { day: dayLabel(today, offset) }) : t("todosPlaceholder")}
          placeholderTextColor={palette.subtle}
          returnKeyType="done"
          onSubmitEditing={add}
          style={[styles.input, { color: palette.text }]}
        />
        <Pressable accessibilityRole="button" accessibilityLabel={t("todosAdd")} disabled={!draft.trim() || !online} onPress={add} style={[styles.plus, { backgroundColor: palette.ink, opacity: draft.trim() && online ? 1 : 0.35 }]}>
          <Icon name="plus" size={18} color={palette.onInk} />
        </Pressable>
      </View>
      )}
      {!online && day.data === null ? (
        <EmptyState message={t("pairedOfflineBody")} />
      ) : (
        <FlatList
          data={todos}
          keyExtractor={(item) => item.id}
          contentContainerStyle={todos.length ? styles.list : styles.fill}
          refreshControl={<RefreshControl refreshing={day.refreshing} onRefresh={day.reload} tintColor={palette.textMuted} />}
          ListEmptyComponent={<View style={styles.fill}>{missing ? <EmptyState message={t("todosNoRecord")} /> : shown ? <EmptyState message={kind === "today" ? t("todosNone") : kind === "past" ? t("todosNoneThatDay") : t("todosNonePlanned")} /> : null}</View>}
          renderItem={({ item }) => (
            <Pressable
              accessibilityRole={kind === "today" ? "checkbox" : "text"}
              accessibilityState={kind === "today" ? { checked: item.completed } : undefined}
              disabled={!online || kind === "past"}
              onPress={kind === "today" ? () => void toggle(item) : undefined}
              onLongPress={kind === "past" ? undefined : () => remove(item)}
              style={[styles.row, { backgroundColor: palette.surface, borderColor: palette.border }]}>
              <View style={[styles.box, kind === "future" ? [styles.planned, { borderColor: palette.subtle }] : item.completed ? { backgroundColor: palette.success, borderColor: palette.success } : { borderColor: palette.subtle }]}>{item.completed ? <Icon name="check" size={14} color="#ffffff" /> : null}</View>
              <View style={styles.main}>
                <Text style={[styles.title, { color: item.completed ? palette.subtle : palette.text }, item.completed ? styles.done : null]}>{item.title}</Text>
                {item.project || item.deadline ? <Text style={[styles.meta, { color: palette.textMuted }]}>{[item.project, item.deadline].filter(Boolean).join(" · ")}</Text> : null}
              </View>
              {kind === "today" && shown?.activeTodoId === item.id ? <View style={[styles.active, { backgroundColor: palette.run }]} /> : null}
            </Pressable>
          )}
          ListFooterComponent={todos.length ? <Text style={[styles.hint, { color: palette.subtle }]}>{kind === "today" ? t("todosHint") : kind === "future" ? t("todosHintPlanned") : t("todosHintPast")}</Text> : undefined}
        />
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  count: { fontSize: 13, fontWeight: "600" },
  add: { flexDirection: "row", alignItems: "center", gap: 8, marginHorizontal: 16, marginTop: 6, marginBottom: 8, paddingLeft: 16, paddingRight: 6, borderRadius: 24, borderWidth: StyleSheet.hairlineWidth },
  input: { flex: 1, height: 48, fontSize: 15 },
  plus: { width: 36, height: 36, borderRadius: 18, alignItems: "center", justifyContent: "center" },
  list: { paddingHorizontal: 16, paddingTop: 4, paddingBottom: 32, gap: 8 },
  fill: { flexGrow: 1 },
  row: { flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 14, paddingVertical: 14, borderRadius: 18, borderWidth: StyleSheet.hairlineWidth },
  box: { width: 22, height: 22, borderRadius: 7, borderWidth: 1.5, alignItems: "center", justifyContent: "center" },
  main: { flex: 1, minWidth: 0 },
  title: { fontSize: 15, lineHeight: 21 },
  done: { textDecorationLine: "line-through" },
  meta: { fontSize: 12, marginTop: 2 },
  planned: { borderStyle: "dashed", borderRadius: 11 },
  active: { width: 8, height: 8, borderRadius: 4 },
  hint: { fontSize: 12, textAlign: "center", marginTop: 10 },
});
