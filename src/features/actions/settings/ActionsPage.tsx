import { useState } from "react";
import { useLocale } from "../../../i18n";
import { ActionEditor } from "./ActionEditor";
import { ActionListView } from "./ActionListView";
import { toDraft, type DraftDoc } from "./draft.ts";
import { templateDoc } from "./templates.ts";
import { useActionList } from "./useActionList.ts";
import "./ActionsPage.css";

type View = { kind: "list" } | { kind: "edit"; doc: DraftDoc; isNew: boolean; trial: boolean };

export function ActionsPage() {
  const { locale } = useLocale();
  const lang = locale === "en" ? "en" : "zh-CN";
  const list = useActionList();
  const [view, setView] = useState<View>({ kind: "list" });

  if (view.kind === "edit") {
    const entry = list.entries?.find((item) => item.id === view.doc.id) ?? null;
    return (
      <ActionEditor
        key={`${view.doc.id}:${view.isNew ? "new" : "old"}`}
        initial={view.doc}
        isNew={view.isNew}
        entry={entry}
        focusTrial={view.trial}
        onClose={() => setView({ kind: "list" })}
        onOpen={(doc, isNew) => setView({ kind: "edit", doc, isNew, trial: false })}
      />
    );
  }

  return (
    <ActionListView
      list={list}
      onCreate={(key) => setView({ kind: "edit", doc: templateDoc(key, lang), isNew: true, trial: false })}
      onOpen={(entry, trial) => setView({ kind: "edit", doc: toDraft(entry.doc), isNew: false, trial })}
    />
  );
}
