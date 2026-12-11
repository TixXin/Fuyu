import { FileText, FolderOpen, X } from "lucide-react";
import { pickConfigPath } from "./api";
import type { SchemaFormCopy } from "./SchemaFieldRow";
import type { SchemaJson } from "./schemaFields";

type Props = {
  id: string;
  folder: boolean;
  value: SchemaJson | undefined;
  disabled: boolean;
  title: string;
  copy: SchemaFormCopy;
  onCommit: (value: SchemaJson) => void;
};

export function SchemaPathControl({ id, folder, value, disabled, title, copy, onCommit }: Props) {
  const path = typeof value === "string" ? value : "";
  const Icon = folder ? FolderOpen : FileText;
  const choose = () => {
    void pickConfigPath(folder, title)
      .then((picked) => {
        if (picked !== null && picked !== path) onCommit(picked);
      })
      .catch(() => undefined);
  };
  return (
    <div className="plugin-schema__path">
      <span className={`plugin-schema__path-text${path ? "" : " plugin-schema__path-text--empty"}`} title={path || undefined}>
        {path || copy.noPath}
      </span>
      <button id={id} type="button" className="plugin-panel__btn" disabled={disabled} onClick={choose}>
        <Icon size={12} strokeWidth={2.2} aria-hidden="true" />
        <span>{folder ? copy.chooseFolder : copy.chooseFile}</span>
      </button>
      {path ? (
        <button type="button" className="plugin-icon-btn" aria-label={copy.clear} title={copy.clear} disabled={disabled} onClick={() => onCommit("")}>
          <X size={13} strokeWidth={2.2} aria-hidden="true" />
        </button>
      ) : null}
    </div>
  );
}
