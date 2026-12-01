import { useId, useMemo, type DragEvent } from "react";
import { ArrowDown, ArrowUp, GripVertical, Trash2 } from "lucide-react";
import type { ActionProblem } from "./validator.ts";
import { SettingsInput } from "../../../components/settings/SettingsInput";
import { useTranslation } from "../../../i18n";
import { ActionField } from "./ActionField";
import { setStepField, variablesAt, variableToken, withStepId, type DraftDoc } from "./draft.ts";
import { StepFields } from "./StepFields";
import { stringField, type StepKit } from "./stepKit.ts";
import { followSiteTitle } from "./templates.ts";
import { STEP_RISKS } from "./validator.ts";

export type StepDrag = {
  dragging: boolean;
  over: boolean;
  onArm: (armed: boolean) => void;
  draggable: boolean;
  onDragStart: (event: DragEvent<HTMLElement>) => void;
  onDragOver: (event: DragEvent<HTMLElement>) => void;
  onDrop: (event: DragEvent<HTMLElement>) => void;
  onDragEnd: () => void;
};

export function StepCard({
  doc,
  index,
  problems,
  readOnly,
  drag,
  update,
  onMove,
  onRemove,
}: {
  doc: DraftDoc;
  index: number;
  problems: readonly ActionProblem[];
  readOnly: boolean;
  drag: StepDrag;
  update: (change: (current: DraftDoc) => DraftDoc) => void;
  onMove: (delta: number) => void;
  onRemove: () => void;
}) {
  const t = useTranslation().settings.actions;
  const base = useId();
  const step = doc.steps[index];
  const variables = useMemo(() => variablesAt(doc, index), [doc, index]);
  const risk = STEP_RISKS[step.type] ?? "none";

  const kit: StepKit = {
    step,
    index,
    readOnly,
    variables,
    idFor: (field) => `${base}-${field}`,
    invalid: (field) => problems.some((problem) => problem.path === field || problem.path.startsWith(`${field}.`) || problem.path.startsWith(`${field}[`)),
    text: (field) => stringField(step, field),
    set: (field, value) => update((current) => followSiteTitle(setStepField(current, index, field, value), index, field)),
    tokenOf: (choice, encode) => {
      if (choice.kind !== "step" || choice.name) return variableToken(choice, null, encode);
      const named = withStepId(doc, choice.index);
      update((current) => withStepId(current, choice.index).doc);
      return variableToken(choice, named.name, encode);
    },
  };

  const className = ["actions-step", drag.dragging ? "actions-step--dragging" : "", drag.over ? "actions-step--over" : "", problems.length > 0 ? "actions-step--invalid" : ""].filter(Boolean).join(" ");

  return (
    <li
      className={className}
      data-step={index + 1}
      data-step-type={step.type}
      draggable={drag.draggable}
      onDragStart={drag.onDragStart}
      onDragOver={drag.onDragOver}
      onDrop={drag.onDrop}
      onDragEnd={drag.onDragEnd}
    >
      <div className="actions-step__head">
        {readOnly ? null : (
          <span className="actions-step__grip" title={t.drag} aria-hidden="true" onPointerDown={() => drag.onArm(true)} onPointerUp={() => drag.onArm(false)}>
            <GripVertical size={15} strokeWidth={2} />
          </span>
        )}
        <span className="actions-step__number">{t.stepNumber(index + 1)}</span>
        <span className="actions-step__type">{t.steps[step.type]}</span>
        {risk === "medium" || risk === "high" ? <span className={`actions-tag actions-tag--${risk}`}>{t.risk[risk]}</span> : null}
        {readOnly ? null : (
          <span className="actions-step__tools">
            <button className="actions-icon-btn" type="button" aria-label={t.moveUp} title={t.moveUp} disabled={index === 0} onClick={() => onMove(-1)}>
              <ArrowUp size={14} strokeWidth={2.1} aria-hidden="true" />
            </button>
            <button className="actions-icon-btn" type="button" aria-label={t.moveDown} title={t.moveDown} disabled={index === doc.steps.length - 1} onClick={() => onMove(1)}>
              <ArrowDown size={14} strokeWidth={2.1} aria-hidden="true" />
            </button>
            <button className="actions-icon-btn actions-icon-btn--danger" type="button" aria-label={t.removeStep} title={t.removeStep} disabled={doc.steps.length <= 1} onClick={onRemove}>
              <Trash2 size={14} strokeWidth={2.1} aria-hidden="true" />
            </button>
          </span>
        )}
      </div>
      <div className="actions-step__body">
        <StepFields kit={kit} />
        <ActionField label={t.stepName} htmlFor={kit.idFor("id")} hint={t.stepNameHint} invalid={kit.invalid("id")}>
          <SettingsInput id={kit.idFor("id")} value={kit.text("id")} readOnly={readOnly} onChange={(event) => kit.set("id", event.target.value)} />
        </ActionField>
      </div>
      {problems.length > 0 ? (
        <ul className="actions-step__problems" role="alert">
          {problems.map((problem, at) => (
            <li key={at}>
              {problem.path ? <code>{problem.path}</code> : null} {problem.message}
            </li>
          ))}
        </ul>
      ) : null}
    </li>
  );
}
