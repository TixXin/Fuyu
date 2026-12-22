import { isTauri } from "@tauri-apps/api/core";
import { applyTodosChange, listenTodosChanged, migrateTodos, rolloverTodosDay } from "./api";
import { normalizeLocalTodoKeys } from "./normalize";
import { markTodosMigrated, readLocalTodoKeys } from "./storage";
import { receiveTodoFileChange, setTodoStoreNotice, switchToTodoFile } from "./todoStore";

let prepared: Promise<void> | null = null;

export function prepareTodoStore(): Promise<void> {
  prepared ??= run();
  return prepared;
}

async function run() {
  if (!isTauri()) return;
  const keys = readLocalTodoKeys();
  try {
    const snapshot = await migrateTodos(keys, normalizeLocalTodoKeys(keys));
    switchToTodoFile(snapshot.data, snapshot.revision, applyTodosChange, rolloverTodosDay);
    markTodosMigrated();
    const { notice: kind, backupAt, keptFile } = snapshot;
    if (kind === "restoredBackup") setTodoStoreNotice({ kind, backupAt, keptFile });
    else if (kind === "restoredOld") setTodoStoreNotice({ kind, oldDate: keys["focusd-island-current-date"], keptFile });
    else if (kind) setTodoStoreNotice({ kind, keptFile });
  } catch (error) {
    console.error("Could not move the todos to todos.json; using localStorage", error);
    setTodoStoreNotice({ kind: "migrationFailed" });
    return;
  }
  await listenTodosChanged(({ data, revision, fields, completed }) => receiveTodoFileChange(data, revision, fields, completed)).catch((error: unknown) =>
    console.error("Failed to listen for todo changes", error),
  );
}
