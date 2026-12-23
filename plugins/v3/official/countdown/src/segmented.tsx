export function Segmented<T extends string | number>({
  label,
  value,
  options,
  onChange,
  disabled,
  unavailable,
}: {
  label: string;
  value: T;
  options: readonly (readonly [T, string])[];
  onChange: (value: T) => void;
  disabled?: boolean;
  unavailable?: { options: readonly T[]; reason: string };
}) {
  return (
    <div className="fuyu-countdown-set__seg" role="radiogroup" aria-label={label}>
      {options.map(([option, caption]) => {
        const blocked = Boolean(unavailable?.options.includes(option));
        return (
          <button
            key={String(option)}
            type="button"
            role="radio"
            aria-checked={value === option}
            disabled={disabled || blocked}
            title={blocked ? unavailable?.reason : undefined}
            className={value === option ? "fuyu-countdown-set__seg-item is-on" : "fuyu-countdown-set__seg-item"}
            onClick={() => onChange(option)}
          >
            {caption}
          </button>
        );
      })}
    </div>
  );
}
