import { useState, type DragEvent } from "react";
import { useLocale, useTranslation } from "../../../i18n";
import { isMacOS } from "../../../lib/platform";
import { ActionEditor } from "./ActionEditor";
import { ActionImportDialog } from "./ActionImportDialog";
import { ActionListView } from "./ActionListView";
import { toDraft, type DraftDoc } from "./draft.ts";
import { templateDoc } from "./templates.ts";
import { useActionImport } from "./useActionImport.ts";
import { useActionList } from "./useActionList.ts";
import "./ActionsPage.css";

type View = { kind: "list" } | { kind: "edit"; doc: DraftDoc; isNew: boolean; trial: boolean };

const hasFiles = (event: DragEvent) => [...event.dataTransfer.types].includes("Files");

export function ActionsPage() {
  const { locale } = useLocale();
  const lang = locale === "en" ? "en" : "zh-CN";
  const t = useTranslation().settings.actions;
  const list = useActionList();
  const imports = useActionImport(list.entries);
  const [view, setView] = useState<View>({ kind: "list" });
  const [dragging, setDragging] = useState(false);

  const drop = {
    onDragOver: (event: DragEvent) => {
      if (!hasFiles(event)) return;
      event.preventDefault();
      event.dataTransfer.dropEffect = "copy";
      setDragging(true);
    },
    onDragLeave: (event: DragEvent) => {
      if (!(event.relatedTarget instanceof Node && event.currentTarget.contains(event.relatedTarget))) setDragging(false);
    },
    onDrop: (event: DragEvent) => {
      if (!hasFiles(event)) return;
      event.preventDefault();
      setDragging(false);
      imports.offerFiles([...event.dataTransfer.files]);
    },
  };

  const page =
    view.kind === "edit" ? (
      <ActionEditor
        key={`${view.doc.id}:${view.isNew ? "new" : "old"}`}
        initial={view.doc}
        isNew={view.isNew}
        entry={list.entries?.find((item) => item.id === view.doc.id) ?? null}
        focusTrial={view.trial}
        onClose={() => setView({ kind: "list" })}
        onOpen={(doc, isNew) => setView({ kind: "edit", doc, isNew, trial: false })}
      />
    ) : (
      <ActionListView
        list={list}
        onCreate={(key) => setView({ kind: "edit", doc: templateDoc(key, lang, undefined, isMacOS ? "macos" : "windows"), isNew: true, trial: false })}
        onOpen={(entry, trial) => setView({ kind: "edit", doc: toDraft(entry.doc), isNew: false, trial })}
        onImportFiles={imports.offerFiles}
        imported={imports.imported}
        importFailure={imports.offer ? null : imports.failure}
      />
    );

  return (
    <div className="actions-dropzone" data-dragging={dragging ? "true" : "false"} data-drop-label={t.share.dropHere} {...drop}>
      {page}
      {imports.offer ? <ActionImportDialog offer={imports.offer} busy={imports.busy} failure={imports.failure} onAccept={imports.accept} onDismiss={imports.dismiss} /> : null}
    </div>
  );
}
