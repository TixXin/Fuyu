import type { ReactElement, ReactNode } from "react";

/**
 * Fuyu's plugin UI kit (experimental `ui/v1`): controls drawn with the slot theme variables
 * (`--fuyu-plugin-*`), so they look right on the dark and the light island. The app shares one copy
 * with every plugin window; import them from `fuyu-plugin/ui` and add `"ui/v1"` to
 * `fuyu.experimental` in package.json.
 */

export interface ButtonProps {
  /** `secondary` by default; `primary` for the main action, `danger` for removing things. */
  variant?: "primary" | "secondary" | "ghost" | "danger";
  size?: "sm" | "md";
  icon?: ReactNode;
  disabled?: boolean;
  type?: "button" | "submit" | "reset";
  title?: string;
  /** What a screen reader says for the button; give it to a button that only shows an icon. */
  ariaLabel?: string;
  /** Makes it a toggle button: `aria-pressed` follows it. Leave it out for an ordinary button. */
  pressed?: boolean;
  onClick?: () => void;
  className?: string;
  children?: ReactNode;
}
export declare function Button(props: ButtonProps): ReactElement;

export interface ListRowProps {
  title: ReactNode;
  subtitle?: ReactNode;
  icon?: ReactNode;
  /** Shown at the end of the row, such as a count, a switch or a button. */
  trailing?: ReactNode;
  selected?: boolean;
  disabled?: boolean;
  /** With `onClick` the row is a button you can reach with Tab and press with Enter or Space. */
  onClick?: () => void;
  className?: string;
}
export declare function ListRow(props: ListRowProps): ReactElement;

export interface SwitchProps {
  checked: boolean;
  onChange?: (checked: boolean) => void;
  /** Wraps onto more lines in a narrow page instead of being cut off. */
  label?: ReactNode;
  disabled?: boolean;
  className?: string;
}
/** A `role="switch"` button: Enter and Space flip it, screen readers read `aria-checked`. */
export declare function Switch(props: SwitchProps): ReactElement;

export interface TextInputProps {
  value: string;
  /** `composing` is true while an IME (pinyin, kana...) is still composing, so a search can wait for the final text. */
  onChange?: (value: string, state: { composing: boolean }) => void;
  /** Called with the current value when Enter is pressed outside an IME composition. */
  onSubmit?: (value: string) => void;
  onCompositionStart?: () => void;
  /** Called with the final value when an IME composition ends. */
  onCompositionEnd?: (value: string) => void;
  label?: ReactNode;
  /** What a screen reader says for the field when it has no visible `label`. */
  ariaLabel?: string;
  placeholder?: string;
  type?: "text" | "search" | "password" | "url" | "email";
  disabled?: boolean;
  autoFocus?: boolean;
  className?: string;
}
export declare function TextInput(props: TextInputProps): ReactElement;

export interface SelectOption {
  value: string;
  /** Plain text, since the system draws the list; the value is shown when it is left out. */
  label?: string;
  disabled?: boolean;
}

export interface SelectProps {
  value: string;
  options: SelectOption[];
  onChange?: (value: string) => void;
  label?: ReactNode;
  /** What a screen reader says for the list when it has no visible `label`. */
  ariaLabel?: string;
  size?: "sm" | "md";
  disabled?: boolean;
  className?: string;
}
/**
 * A native `<select>`: the system draws the open list, so a small slot does not cut it off, it follows the
 * slot's light or dark scheme, and the keyboard and screen readers work as they do everywhere else.
 */
export declare function Select(props: SelectProps): ReactElement;

export interface SegmentedOption {
  value: string;
  label?: ReactNode;
  icon?: ReactNode;
  /** What a screen reader says for an option that only shows an icon. */
  ariaLabel?: string;
  disabled?: boolean;
}

export interface SegmentedControlProps {
  value: string;
  options: SegmentedOption[];
  onChange?: (value: string) => void;
  /** What a screen reader says for the whole group. */
  ariaLabel?: string;
  size?: "sm" | "md";
  disabled?: boolean;
  className?: string;
}
/**
 * A `role="radiogroup"` for two to five short choices. The arrow keys, Home and End move the choice and only
 * the chosen option is in the Tab order. Each option is as wide as its label and extra width is shared out
 * evenly, so short labels are never cut; only when the group is squeezed below its labels do they end in an ellipsis.
 */
export declare function SegmentedControl(props: SegmentedControlProps): ReactElement;

export interface EmptyStateProps {
  icon?: ReactNode;
  title: ReactNode;
  description?: ReactNode;
  action?: ReactNode;
  className?: string;
}
export declare function EmptyState(props: EmptyStateProps): ReactElement;

export interface SpinnerProps {
  /** Read by screen readers and shown next to the ring. */
  label?: string;
  size?: "sm" | "md";
  className?: string;
}
/** Turns while something loads; with reduced motion it stands still. */
export declare function Spinner(props: SpinnerProps): ReactElement;

export declare const UI_COMPONENTS: readonly ["Button", "ListRow", "Switch", "TextInput", "Select", "SegmentedControl", "EmptyState", "Spinner"];
