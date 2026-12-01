import type { CSSProperties } from "react";
import { Check, Copy } from "lucide-react";
import { useFlash } from "../../../components/settings/useFlash";
import { useTranslation } from "../../../i18n";
import { clipLine, DIFF_PREVIEW_LINES, diffText, editPreview, type EditPreview } from "./editPreview";
import { approvalPreview } from "./preview";

function fileLabel(edit: EditPreview, files: (name: string, count: number) => string) {
  const name = edit.files[0]?.split(/[\\/]/).pop() || edit.files[0] || "";
  return edit.files.length > 1 ? files(name, edit.files.length) : name;
}

function fullInput(toolInput: unknown) {
  try {
    return JSON.stringify(toolInput, null, 2) ?? "";
  } catch {
    return String(toolInput);
  }
}

function EditBody({ edit, expanded }: { edit: EditPreview; expanded: boolean }) {
  const labels = useTranslation().agent.approval;
  const shown = expanded ? edit.lines.slice(0, DIFF_PREVIEW_LINES) : [];
  const hidden = edit.lines.length - DIFF_PREVIEW_LINES;
  return (
    <>
      <span className="agent-approval__edit-head">
        <span className="agent-approval__file" title={edit.files.join("\n")}>{fileLabel(edit, labels.files)}</span>
        <span className="agent-approval__stat" aria-label={labels.diffStat(edit.added, edit.removed)}>
          <span className="agent-approval__stat--add">+{edit.added}</span>
          <span className="agent-approval__stat--del">−{edit.removed}</span>
        </span>
      </span>
      {expanded && (
        <span className="agent-approval__diff">
          {shown.map((line, index) => (
            <span key={index} className={`agent-approval__diff-line agent-approval__diff-line--${line.sign === "+" ? "add" : line.sign === "-" ? "del" : "file"}`}>
              {line.sign === "@" ? line.text : `${line.sign} ${clipLine(line.text)}`}
            </span>
          ))}
          {hidden > 0 && <span className="agent-approval__diff-more">{labels.diffMore(hidden)}</span>}
        </span>
      )}
    </>
  );
}

export function ApprovalPreview({
  toolInput,
  expanded,
  onToggle,
  lines,
}: {
  toolInput: unknown;
  expanded: boolean;
  onToggle: () => void;
  lines: number;
}) {
  const labels = useTranslation().agent.approval;
  const [copied, flashCopied] = useFlash<true>();
  const edit = editPreview(toolInput);
  const preview = approvalPreview(toolInput);
  const kind = edit ? "edit" : preview.kind;
  const text = edit ? diffText(edit) : preview.kind === "input" ? fullInput(toolInput) : preview.text;
  const copy = () => void navigator.clipboard.writeText(text).then(() => flashCopied(true), () => flashCopied(null));
  const copyLabel = copied ? labels.copied : labels.copy;

  return (
    <div className="agent-approval__preview-wrap">
      <button
        className={`agent-approval__preview agent-approval__preview--${kind}${expanded ? " agent-approval__preview--expanded" : ""}`}
        type="button"
        aria-expanded={expanded}
        title={expanded ? labels.collapse : labels.expand}
        style={{ "--notice-command-lines": lines } as CSSProperties}
        onClick={onToggle}
      >
        {edit ? <EditBody edit={edit} expanded={expanded} /> : expanded && preview.kind === "input" ? text : preview.text}
      </button>
      <button className="agent-approval__copy" type="button" aria-label={copyLabel} title={copyLabel} onClick={copy}>
        {copied ? <Check size={12} strokeWidth={2.4} aria-hidden="true" /> : <Copy size={12} strokeWidth={2.2} aria-hidden="true" />}
      </button>
    </div>
  );
}
