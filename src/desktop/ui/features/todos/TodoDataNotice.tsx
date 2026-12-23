import { useSyncExternalStore } from "react";
import { X } from "lucide-react";
import { useTranslation } from "../../i18n";
import { todoNoticeText } from "./todoNoticeText";
import { currentTodoStoreNotice, subscribeTodoStoreNotice, takeTodoStoreNotice } from "./todoStore";
import "./TodoDataNotice.css";

export function TodoDataNotice() {
  const t = useTranslation();
  const notice = useSyncExternalStore(subscribeTodoStoreNotice, currentTodoStoreNotice);
  if (!notice) return null;

  return (
    <div className="todo-data-notice" role="status">
      <span>{todoNoticeText(notice, t)}</span>
      <button type="button" aria-label={t.notebook.dismissNotice} onClick={() => takeTodoStoreNotice()}>
        <X size={12} strokeWidth={2.4} />
      </button>
    </div>
  );
}
