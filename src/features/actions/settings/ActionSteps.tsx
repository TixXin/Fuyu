import { useRef, useState } from "react";
import { Plus } from "lucide-react";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { useTranslation } from "../../../i18n";
import { defaultStep, moveStep, STEP_CHOICES, type DraftDoc, type GroupedProblems } from "./draft.ts";
import { StepCard, type StepDrag } from "./StepCard";
import type { StepType } from "./validator.ts";

const MAX_STEPS = 20;
let nextKey = 0;
const freshKey = () => `step-${(nextKey += 1)}`;

export function ActionSteps({ doc, problems, readOnly, update }: { doc: DraftDoc; problems: GroupedProblems; readOnly: boolean; update: (change: (current: DraftDoc) => DraftDoc) => void }) {
  const t = useTranslation().settings.actions;
  const keys = useRef<string[]>([]);
  const [armed, setArmed] = useState<number | null>(null);
  const [dragging, setDragging] = useState<number | null>(null);
  const [over, setOver] = useState<number | null>(null);
  while (keys.current.length < doc.steps.length) keys.current.push(freshKey());
  if (keys.current.length > doc.steps.length) keys.current = keys.current.slice(0, doc.steps.length);

  const move = (from: number, to: number) => {
    if (from === to) return;
    keys.current = moveStep(keys.current, from, to);
    update((current) => ({ ...current, steps: moveStep(current.steps, from, to) }));
  };
  const remove = (index: number) => {
    keys.current = keys.current.filter((_, at) => at !== index);
    update((current) => ({ ...current, steps: current.steps.filter((_, at) => at !== index) }));
  };
  const add = (type: StepType) => {
    keys.current = [...keys.current, freshKey()];
    update((current) => ({ ...current, steps: [...current.steps, defaultStep(type, current)] }));
  };
  const finish = () => {
    setArmed(null);
    setDragging(null);
    setOver(null);
  };

  const dragOf = (index: number): StepDrag => ({
    dragging: dragging === index,
    over: over === index && dragging !== null && dragging !== index,
    draggable: armed === index,
    onArm: (on) => setArmed(on ? index : null),
    onDragStart: (event) => {
      if (armed !== index) {
        event.preventDefault();
        return;
      }
      event.dataTransfer.effectAllowed = "move";
      event.dataTransfer.setData("text/plain", String(index));
      setDragging(index);
    },
    onDragOver: (event) => {
      if (dragging === null) return;
      event.preventDefault();
      event.dataTransfer.dropEffect = "move";
      if (over !== index) setOver(index);
    },
    onDrop: (event) => {
      event.preventDefault();
      if (dragging !== null) move(dragging, index);
      finish();
    },
    onDragEnd: finish,
  });

  return (
    <SettingsGroup
      title={t.stepsTitle}
      plain
      action={
        readOnly || doc.steps.length >= MAX_STEPS ? undefined : (
          <label className="actions-add-step">
            <Plus size={14} strokeWidth={2.2} aria-hidden="true" />
            <span>{t.addStep}</span>
            <select
              className="actions-add-step__select"
              aria-label={t.addStep}
              value=""
              onChange={(event) => {
                if (event.target.value) add(event.target.value as StepType);
              }}
            >
              <option value="" disabled>
                {t.addStep}
              </option>
              {STEP_CHOICES.map((type) => (
                <option key={type} value={type}>
                  {t.steps[type]}
                </option>
              ))}
            </select>
          </label>
        )
      }
    >
      <ol className="actions-steps">
        {doc.steps.map((_, index) => (
          <StepCard
            key={keys.current[index]}
            doc={doc}
            index={index}
            problems={problems.steps.get(index) ?? []}
            readOnly={readOnly}
            drag={dragOf(index)}
            update={update}
            onMove={(delta) => move(index, index + delta)}
            onRemove={() => remove(index)}
          />
        ))}
      </ol>
    </SettingsGroup>
  );
}
