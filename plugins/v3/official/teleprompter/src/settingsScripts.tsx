import { useState } from "react";
import { ArrowDownIcon, ArrowUpIcon, PencilIcon, PlusIcon, TrashIcon } from "./icons.tsx";
import {
  MAX_BODY_CHARS,
  MAX_SCRIPTS,
  MAX_TITLE_CHARS,
  METHODS,
  countScriptUnits,
  estimateDurationSec,
  fitsWithoutScrolling,
  formatDuration,
  type PrompterScript,
  type PrompterSettings,
} from "./model.ts";
import { text } from "./text.ts";

interface ScriptFormProps {
  initialTitle?: string;
  initialBody?: string;
  editing?: boolean;
  onSave: (title: string, body: string) => Promise<boolean>;
  onCancel: () => void;
  onError: (message: string) => void;
}

function ScriptForm({
  initialTitle = "",
  initialBody = "",
  editing = false,
  onSave,
  onCancel,
  onError,
}: ScriptFormProps) {
  const [title, setTitle] = useState(initialTitle);
  const [body, setBody] = useState(initialBody);
  const [busy, setBusy] = useState(false);

  const submit = async () => {
    if (!title.trim() && !body.trim()) {
      onError(text.needContent);
      return;
    }
    setBusy(true);
    if (!(await onSave(title, body))) setBusy(false);
  };

  return (
    <div className={editing ? "fuyu-prompter-set__form is-edit" : "fuyu-prompter-set__form"}>
      <input
        type="text"
        className="fuyu-prompter-set__input"
        maxLength={MAX_TITLE_CHARS}
        value={title}
        placeholder={text.scriptTitlePlaceholder}
        onChange={(event) => setTitle(event.target.value)}
      />
      <textarea
        className="fuyu-prompter-set__textarea"
        rows={5}
        maxLength={MAX_BODY_CHARS}
        value={body}
        placeholder={text.scriptBodyPlaceholder}
        onChange={(event) => setBody(event.target.value)}
      />
      <div className="fuyu-prompter-set__line fuyu-prompter-set__actions">
        <button type="button" className="fuyu-prompter-set__button" onClick={onCancel}>
          {text.cancel}
        </button>
        <button type="button" className="fuyu-prompter-set__button is-primary" disabled={busy} onClick={() => void submit()}>
          {text.save}
        </button>
      </div>
    </div>
  );
}

interface ScriptListProps {
  scripts: readonly PrompterScript[];
  activeId: string | null;
  settings: PrompterSettings;
  invoke: (method: string, params?: unknown) => Promise<boolean>;
  onError: (message: string | null) => void;
}

export function ScriptList({ scripts, activeId, settings, invoke, onError }: ScriptListProps) {
  const [adding, setAdding] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const full = scripts.length >= MAX_SCRIPTS;

  return (
    <div className="fuyu-prompter-set__scripts">
      {scripts.length > 0 && (
        <ul className="fuyu-prompter-set__items">
          {scripts.map((item, idx) => {
            const isActive = item.id === activeId;
            const isEditing = editingId === item.id;
            const words = countScriptUnits(item.body);
            const seconds = estimateDurationSec(item.body, settings);
            const length = fitsWithoutScrolling(item.body, seconds) ? text.noScroll : text.estDuration(formatDuration(seconds));
            return (
              <li
                key={item.id}
                className={isActive ? "fuyu-prompter-set__item is-active" : "fuyu-prompter-set__item"}
              >
                <div className="fuyu-prompter-set__item-row">
                  <button
                    type="button"
                    className="fuyu-prompter-set__item-pick"
                    onClick={() => invoke(METHODS.select, { id: item.id })}
                  >
                    <span className="fuyu-prompter-set__name">
                      {item.title}
                      {isActive && <span className="fuyu-prompter-set__tag">{text.activeBadge}</span>}
                    </span>
                    <span className="fuyu-prompter-set__sub">
                      {text.wordsCount(words)} · {length}
                    </span>
                  </button>
                  <button
                    type="button"
                    className="fuyu-prompter-set__icon"
                    disabled={idx === 0}
                    title={text.moveUp}
                    aria-label={text.moveUp}
                    onClick={() => invoke(METHODS.move, { id: item.id, to: idx - 1 })}
                  >
                    <ArrowUpIcon />
                  </button>
                  <button
                    type="button"
                    className="fuyu-prompter-set__icon"
                    disabled={idx === scripts.length - 1}
                    title={text.moveDown}
                    aria-label={text.moveDown}
                    onClick={() => invoke(METHODS.move, { id: item.id, to: idx + 1 })}
                  >
                    <ArrowDownIcon />
                  </button>
                  <button
                    type="button"
                    className={isEditing ? "fuyu-prompter-set__icon is-on" : "fuyu-prompter-set__icon"}
                    title={text.edit}
                    aria-label={text.edit}
                    onClick={() => {
                      setAdding(false);
                      setEditingId(isEditing ? null : item.id);
                    }}
                  >
                    <PencilIcon />
                  </button>
                  <button
                    type="button"
                    className="fuyu-prompter-set__icon"
                    title={text.remove}
                    aria-label={text.remove}
                    onClick={() => {
                      if (isEditing) setEditingId(null);
                      invoke(METHODS.remove, { id: item.id });
                    }}
                  >
                    <TrashIcon />
                  </button>
                </div>
                {isEditing && (
                  <ScriptForm
                    editing
                    initialTitle={item.title}
                    initialBody={item.body}
                    onError={(msg) => onError(msg)}
                    onCancel={() => {
                      onError(null);
                      setEditingId(null);
                    }}
                    onSave={async (title, body) => {
                      const saved = await invoke(METHODS.update, { id: item.id, title, body });
                      if (saved) setEditingId((current) => (current === item.id ? null : current));
                      return saved;
                    }}
                  />
                )}
              </li>
            );
          })}
        </ul>
      )}
      {adding ? (
        <ScriptForm
          onError={(msg) => onError(msg)}
          onCancel={() => {
            onError(null);
            setAdding(false);
          }}
          onSave={async (title, body) => {
            const saved = await invoke(METHODS.add, { title, body });
            if (saved) setAdding(false);
            return saved;
          }}
        />
      ) : (
        <div className="fuyu-prompter-set__line">
          <button
            type="button"
            className="fuyu-prompter-set__button is-primary fuyu-prompter-set__add-btn"
            disabled={full}
            onClick={() => {
              setEditingId(null);
              setAdding(true);
            }}
          >
            <PlusIcon size={12} />
            <span>{text.addScript}</span>
          </button>
          {scripts.length === 0 && (
            <button
              type="button"
              className="fuyu-prompter-set__button"
              onClick={() => invoke(METHODS.restoreSample)}
            >
              {text.restoreSample}
            </button>
          )}
          {full && <span className="fuyu-prompter-set__hint">{text.maxScripts(MAX_SCRIPTS)}</span>}
        </div>
      )}
    </div>
  );
}
