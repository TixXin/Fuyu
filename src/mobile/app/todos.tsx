import { router } from "expo-router";
import { useEffect, useState } from "react";
import { Alert, FlatList, Pressable, RefreshControl, StyleSheet, Text, TextInput, View } from "react-native";
import { connection, errorCode } from "../src/core/connection.ts";
import { dayKind, shiftDate } from "../src/core/todoDays.ts";
import { errorKey, useConnection } from "../src/core/useConnection.ts";
import { useRpc } from "../src/core/useRpc.ts";
import { useLang, useText } from "../src/i18n/useText.ts";
import { useTheme } from "../src/theme/useTheme.ts";
import { ComputerSwitcher } from "../src/ui/computer/ComputerSwitcher.tsx";
import { FONT_SCALE_CAPSULE } from "../src/ui/fontScale.ts";
import { hapticSuccess, hapticWarn } from "../src/ui/haptics.ts";
import { Icon } from "../src/ui/Icon.tsx";
import { Screen } from "../src/ui/Screen.tsx";
import { ScreenState, useAboutMethods, useLoadTimeout } from "../src/ui/settings/ScreenState.tsx";
import { resolveScreenState } from "../src/ui/settings/screenState.ts";
import { DayBar, useDayLabel } from "../src/ui/todos/DayBar.tsx";
import { SwipeTodoRow } from "../src/ui/todos/SwipeTodoRow.tsx";
import { formatTodoDeadline } from "../src/ui/todos/todoFormat.ts";

type Todo = { id: string; title: string; completed: boolean; createdAt: number; project?: string; deadline?: string };
type Day = { date: string; todos: Todo[]; scheduled?: Todo[]; activeTodoId: string | null };

export default function TodosScreen() {
  const t = useText();
  const lang = useLang();
  const palette = useTheme();
  const snap = useConnection();
  const online = snap.state === "online";
  const focusId = snap.focusId;
  const aboutMethods = useAboutMethods(online);
  const dayLabel = useDayLabel();
  const [today, setToday] = useState<string | null>(null);
  const [offset, setOffset] = useState(0);
  const [retryTick, setRetryTick] = useState(0);
  const kind = today ? dayKind(offset) : "today";
  const date = today && offset !== 0 ? shiftDate(today, offset) : null;
  const day = useRpc<Day>("todos.list", date ? { date } : undefined, ["todos.changed"]);
  const shown = day.data && (date ? day.data.date === date : !today || day.data.date === today) ? day.data : null;
  if (!today && !date && day.data) setToday(day.data.date);
  const [draft, setDraft] = useState("");
  const [flipped, setFlipped] = useState<Record<string, boolean>>({});
  useEffect(() => {
    setToday(null);
    setOffset(0);
    setFlipped({});
    setDraft("");
  }, [focusId]);
  const source = kind === "future" ? (shown?.scheduled ?? []).map((todo) => ({ ...todo, completed: false })) : (shown?.todos ?? []);
  const all = source.map((todo) => (todo.id in flipped ? { ...todo, completed: flipped[todo.id] } : todo));
  const todos = [...all.filter((todo) => !todo.completed), ...all.filter((todo) => todo.completed)];
  const open = todos.filter((todo) => !todo.completed).length;
  const pastNoRecord = kind === "past" && !shown && day.error === "NOT_FOUND";
  const effectiveError = pastNoRecord ? null : day.error;
  const timedOut = useLoadTimeout(online && !shown && !pastNoRecord && !effectiveError, `${focusId ?? ""}:${date ?? "today"}:${retryTick}`);
  const screenKind = resolveScreenState({
    online,
    hasData: Boolean(shown) || pastNoRecord,
    isEmpty: pastNoRecord || todos.length === 0,
    error: effectiveError,
    timedOut,
    requiredMethod: "todos.list",
    aboutMethods,
  });
  const count = !shown ? null : kind === "today" ? t("todosLeft", { n: open }) : kind === "past" ? t("todosDoneOf", { done: todos.length - open, n: todos.length }) : null;
  const back = () => (router.canGoBack() ? router.back() : router.replace("/computer"));

  const retry = () => {
    setRetryTick((n) => n + 1);
    void day.reload();
  };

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
    const ok = await call("todos.add", date && kind === "future" ? { title, date } : { title });
    if (ok) hapticSuccess();
    else setDraft(title);
  };
  const toggle = async (todo: Todo) => {
    hapticSuccess();
    setFlipped((current) => ({ ...current, [todo.id]: !todo.completed }));
    await call("todos.update", { id: todo.id, completed: !todo.completed });
    setFlipped((current) => {
      const next = { ...current };
      delete next[todo.id];
      return next;
    });
  };
  const remove = (todo: Todo) => {
    hapticWarn();
    Alert.alert(t("todosRemoveTitle"), todo.title, [
      { text: t("cancel"), style: "cancel" },
      { text: t("todosRemove"), style: "destructive", onPress: () => void call("todos.remove", { id: todo.id }) },
    ]);
  };

  const metaOf = (todo: Todo) => {
    const due = todo.deadline ? t("todosDue", { date: formatTodoDeadline(todo.deadline, lang, today) }) : null;
    const parts = [todo.project, due].filter(Boolean);
    return parts.length ? parts.join(" · ") : null;
  };

  const emptyMessage = pastNoRecord ? t("todosNoRecord") : kind === "today" ? t("todosNone") : kind === "past" ? t("todosNoneThatDay") : t("todosNonePlanned");

  return (
    <Screen title={t("tabTodos")} onBack={back} right={count ? <Text maxFontSizeMultiplier={FONT_SCALE_CAPSULE} style={[styles.count, { color: palette.textMuted }]}>{count}</Text> : null}>
      <ComputerSwitcher />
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
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t("todosAdd")}
            disabled={!draft.trim() || !online}
            onPress={add}
            style={[styles.plus, { backgroundColor: palette.ink, opacity: draft.trim() && online ? 1 : 0.35 }]}
          >
            <Icon name="plus" size={18} color={palette.onInk} />
          </Pressable>
        </View>
      )}
      {screenKind === "offline" ? (
        <ScreenState kind="offline" message={t("pairedOfflineBody")} />
      ) : screenKind === "oldDesktop" ? (
        <ScreenState kind="oldDesktop" message={t("surfaceOld")} />
      ) : screenKind === "error" ? (
        <ScreenState kind="error" message={timedOut ? t("todosTimeout") : t("todosLoadFailed")} onAction={retry} />
      ) : screenKind === "loading" ? (
        <ScreenState kind="loading" message={t("todosLoading")} />
      ) : (
        <FlatList
          data={todos}
          keyExtractor={(item) => item.id}
          contentContainerStyle={todos.length ? styles.list : styles.fill}
          refreshControl={<RefreshControl refreshing={day.refreshing} onRefresh={day.reload} tintColor={palette.textMuted} />}
          ListEmptyComponent={<View style={styles.fill}><ScreenState kind="empty" message={emptyMessage} /></View>}
          renderItem={({ item }) => (
            <SwipeTodoRow
              title={item.title}
              meta={metaOf(item)}
              completed={item.completed}
              planned={kind === "future"}
              active={kind === "today" && shown?.activeTodoId === item.id}
              canToggle={online && kind === "today"}
              canDelete={online && kind !== "past"}
              palette={palette}
              onToggle={() => void toggle(item)}
              onRemove={() => remove(item)}
            />
          )}
          ListFooterComponent={
            todos.length ? (
              <Text style={[styles.hint, { color: palette.subtle }]}>
                {kind === "today" ? t("todosSwipeHint") : kind === "future" ? t("todosSwipeHintPlanned") : t("todosHintPast")}
              </Text>
            ) : undefined
          }
        />
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  count: { fontSize: 13, fontWeight: "600" },
  add: { flexDirection: "row", alignItems: "center", gap: 8, marginHorizontal: 16, marginTop: 6, marginBottom: 8, paddingLeft: 16, paddingRight: 4, borderRadius: 24, borderWidth: StyleSheet.hairlineWidth },
  input: { flex: 1, minHeight: 48, fontSize: 15 },
  plus: { width: 44, height: 44, borderRadius: 22, alignItems: "center", justifyContent: "center" },
  list: { paddingHorizontal: 16, paddingTop: 4, paddingBottom: 32, gap: 8 },
  fill: { flexGrow: 1 },
  hint: { fontSize: 12, textAlign: "center", marginTop: 10 },
});
