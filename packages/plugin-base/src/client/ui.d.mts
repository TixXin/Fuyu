import type { AriaAttributes, CSSProperties, ReactElement, ReactNode, Ref } from "react";
import type { LocaleId, PluginLocaleApi, WindowContext, WindowIslandApi, WindowServicesApi } from "../index.mjs";

export type { LocaleId, PluginLocaleApi, WindowContext, WindowIslandApi, WindowServicesApi };

export interface PluginLocaleSource {
  readonly current: LocaleId | (() => LocaleId);
  onChange(listener: (locale: LocaleId) => void): (() => void) | (() => Promise<void>);
}

/**
 * React hook that subscribes to Fuyu's current interface language (`"zh-CN"` or `"en"`) from a
 * `WindowContext`, `ctx.locale`, or custom locale source and re-renders whenever the user switches languages.
 */
export declare function usePluginLocale(
  source: { locale?: PluginLocaleSource | null } | PluginLocaleSource | null | undefined,
  fallback?: LocaleId | string,
): LocaleId;

/**
 * Error rejected by `ctx.host.call(...)` and `ctx.services.get(...)` calls when the host returns a structured
 * error or the connection drops (`error.code` holds the machine-readable code such as `"not-ready"` or `"peer-gone"`).
 */
export declare class HostCallError extends Error {
  constructor(code: string, message: string, data?: unknown);
  code: string;
  data?: unknown;
}

/**
 * Fuyu's plugin UI kit (`ui/v1`): controls drawn with the slot theme variables (`--fuyu-plugin-*`),
 * so they look right on the dark and the light island. The app shares one copy with every plugin
 * window; import them from `fuyu-plugin/ui`.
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

export type LayerPlacement = "bottom-start" | "bottom" | "bottom-end" | "top-start" | "top" | "top-end";

export interface FuyuPortalProps {
  children?: ReactNode;
  /** `toast` stacks the content with the other toasts at the bottom of the window. */
  layer?: "toast";
  className?: string;
}
/**
 * Draws its children outside the slot, on top of the window, so a slot's rounded corners and scroll area do not cut
 * them off. The children keep the slot's theme variables (`--fuyu-plugin-*`), its light or dark scheme and React
 * context. Window code cannot import `react-dom`; this is the way out of the slot. Popover, Menu, Dialog and Toast
 * already use it; position what you draw yourself with `position: fixed`.
 *
 * On the desktop widget canvas (`desktop.widget/v1`) the layer is drawn over the whole canvas, outside the card. Only
 * what the canvas knows about takes the mouse there: while a Popover, Menu or Dialog is open the whole canvas does, so a
 * click outside closes it; for your own content only its outermost elements do and the rest of the desktop stays
 * click-through. Mark your own menu's outermost element `data-fuyu-hit-overlay="capture"` to make the whole canvas take
 * clicks while it is shown.
 * @since 0.3.17
 */
export declare function FuyuPortal(props: FuyuPortalProps): ReactElement;

export interface PopoverProps {
  /** What opens it, usually a `Button`; a click toggles the popover and the trigger gets `aria-expanded`. */
  trigger: ReactNode;
  children?: ReactNode;
  /** Pass `open` and `onOpenChange` to control it yourself; leave both out and it opens and closes on its own. */
  open?: boolean;
  defaultOpen?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** Where it opens next to the trigger, `bottom-start` by default; it flips up or down when there is no room. */
  placement?: LayerPlacement;
  /** What a screen reader says for the popover. */
  ariaLabel?: string;
  className?: string;
}
/**
 * A floating panel next to its trigger, drawn outside the slot. Focus moves into it when it opens; Escape, a click
 * outside or tabbing out of it closes it, and Escape puts focus back on the trigger.
 * @since 0.3.17
 */
export declare function Popover(props: PopoverProps): ReactElement;

export interface MenuEntry {
  /** Passed to `onSelect`. */
  id: string;
  label: ReactNode;
  icon?: ReactNode;
  /** Shown at the end of the row, such as a shortcut. */
  hint?: ReactNode;
  /** What a screen reader says when `label` is not plain text; also used for type-to-find. */
  ariaLabel?: string;
  disabled?: boolean;
  danger?: boolean;
  /** `checkbox` or `radio` turns the row into `menuitemcheckbox` or `menuitemradio`, with a tick when `checked`. */
  kind?: "checkbox" | "radio";
  checked?: boolean;
  type?: "item";
}

export type MenuItem = MenuEntry | { type: "separator" } | { type: "label"; label: ReactNode };

export interface MenuProps {
  trigger: ReactNode;
  items: MenuItem[];
  onSelect?: (id: string, item: MenuEntry) => void;
  placement?: LayerPlacement;
  /** What a screen reader says for the menu. */
  ariaLabel?: string;
  className?: string;
}
/**
 * A `role="menu"` list drawn outside the slot. Click, ArrowDown or ArrowUp on the trigger opens it; the arrow keys,
 * Home, End and the first letter move between rows (skipping disabled ones), Enter or Space picks, Escape or Tab
 * closes it and focus goes back to the trigger.
 * @since 0.3.17
 */
export declare function Menu(props: MenuProps): ReactElement;

export interface DialogProps {
  open: boolean;
  /** Called on Escape and on a click on the backdrop when `dismissible`; set `open` to false in it. */
  onClose?: () => void;
  title?: ReactNode;
  description?: ReactNode;
  children?: ReactNode;
  /** Buttons at the bottom, such as `Cancel` and a `primary` confirm. */
  actions?: ReactNode;
  /** What a screen reader says for a dialog without a `title`. */
  ariaLabel?: string;
  /** `true` by default; `false` keeps it open until one of your buttons closes it. */
  dismissible?: boolean;
  size?: "sm" | "md";
  className?: string;
}
/**
 * A modal dialog over the whole window. Focus moves to the element with `autoFocus` (or the first control) and stays
 * inside while it is open; when it closes focus goes back to where it was.
 * @since 0.3.17
 */
export declare function Dialog(props: DialogProps): ReactElement | null;

export interface ToastProps {
  /** `true` by default. */
  open?: boolean;
  message: ReactNode;
  description?: ReactNode;
  /** `info` by default; `warning` and `danger` are announced at once (`role="alert"`). */
  tone?: "info" | "success" | "warning" | "danger";
  /** Milliseconds before `onClose` is called, 4000 by default; `0` keeps it until closed. It waits while hovered or focused. */
  duration?: number;
  /** One button in the toast; pressing it also closes the toast. */
  action?: { label: ReactNode; onClick?: () => void };
  /** With `onClose` the toast has a close button. */
  onClose?: () => void;
  className?: string;
}
/**
 * A short message stacked at the bottom of the window, outside the slot. `useToast()` is the easy way to show one.
 * @since 0.3.17
 */
export declare function Toast(props: ToastProps): ReactElement | null;

export interface ToastOptions extends Omit<ToastProps, "open" | "message"> {}
export interface ToastApi {
  /** Shows a toast and returns its id. */
  show: (message: ReactNode, options?: ToastOptions) => number;
  dismiss: (id: number) => void;
  /** Render this anywhere in your component; the toasts themselves appear at the bottom of the window. */
  toasts: ReactNode;
}
/** @since 0.3.17 */
export declare function useToast(): ToastApi;

export interface TabItem {
  value: string;
  label?: ReactNode;
  icon?: ReactNode;
  /** What a screen reader says for a tab that only shows an icon. */
  ariaLabel?: string;
  disabled?: boolean;
  /** Shown in a `role="tabpanel"` under the tabs while this tab is chosen. Leave it out to draw the content yourself. */
  panel?: ReactNode;
}

export interface TabsProps {
  value: string;
  tabs: TabItem[];
  onChange?: (value: string) => void;
  /** What a screen reader says for the tab list. */
  ariaLabel?: string;
  size?: "sm" | "md";
  className?: string;
  panelClassName?: string;
}
/**
 * A `role="tablist"`: the arrow keys, Home and End choose another tab, and only the chosen tab is in the Tab order.
 * Too many tabs scroll sideways instead of wrapping.
 * @since 0.3.17
 */
export declare function Tabs(props: TabsProps): ReactElement;

export interface TextareaProps {
  value: string;
  /** `composing` is true while an IME is still composing. */
  onChange?: (value: string, state: { composing: boolean }) => void;
  /** Called with the current value on Ctrl+Enter or Cmd+Enter outside an IME composition. */
  onSubmit?: (value: string) => void;
  label?: ReactNode;
  ariaLabel?: string;
  placeholder?: string;
  rows?: number;
  /** Also shows a `12/200` count under the box. */
  maxLength?: number;
  disabled?: boolean;
  autoFocus?: boolean;
  className?: string;
}
/** @since 0.3.17 */
export declare function Textarea(props: TextareaProps): ReactElement;

export interface SliderProps {
  value: number;
  onChange?: (value: number) => void;
  min?: number;
  max?: number;
  step?: number;
  label?: ReactNode;
  ariaLabel?: string;
  /** Turns the number into words for screen readers and for `showValue`, such as `(v) => v + "%"`. */
  valueText?: (value: number) => string;
  /** Shows the value at the end of the bar. */
  showValue?: boolean;
  disabled?: boolean;
  className?: string;
}
/** A native range input: the arrow keys, Page Up, Page Down, Home and End work and screen readers read the value. @since 0.3.17 */
export declare function Slider(props: SliderProps): ReactElement;

export interface CheckboxProps {
  checked: boolean;
  /** Shows a dash for "some of them"; screen readers say "mixed". */
  indeterminate?: boolean;
  onChange?: (checked: boolean) => void;
  label?: ReactNode;
  description?: ReactNode;
  /** What a screen reader says when there is no `label`. */
  ariaLabel?: string;
  disabled?: boolean;
  className?: string;
}
/** A native checkbox drawn in the island's style; the whole label is clickable. @since 0.3.17 */
export declare function Checkbox(props: CheckboxProps): ReactElement;

export type SurfaceVariant = "card" | "glass" | "frosted" | "outline";

/**
 * The CSS variables that change a `Surface`. `border` is a colour, `radius` and `padding` are lengths with a unit
 * (`"18px"`); `background` and `shadow` take any CSS value.
 */
export type SurfaceVariable =
  | "--fuyu-surface-background"
  | "--fuyu-surface-border"
  | "--fuyu-surface-radius"
  | "--fuyu-surface-shadow"
  | "--fuyu-surface-padding";

/** `id`, `ref` and every `data-*` and `aria-*` attribute reach the element; other DOM attributes and events do not. */
export interface SurfaceProps extends AriaAttributes {
  [attribute: `data-${string}`]: string | number | boolean | undefined;
  id?: string;
  ref?: Ref<HTMLDivElement>;
  /**
   * `card` (default) is a solid card, `glass` clear glass with a lit top edge, `frosted` a denser glass with a
   * stronger blur, `outline` a border with nothing behind the text.
   */
  variant?: SurfaceVariant;
  /** Names the container for screen readers and makes it a `role="group"`. */
  ariaLabel?: string;
  className?: string;
  style?: CSSProperties & Partial<Record<SurfaceVariable, string>>;
  children?: ReactNode;
}

/**
 * A container with a ready-made look that follows the island's dark and light theme. Set the `--fuyu-surface-*`
 * variables on it, or on anything around it in the same slot, to change the background, border, radius, shadow or padding.
 * `glass` and `frosted` turn solid when the system asks for less transparency or more contrast. @since 0.4.1-beta.2
 */
export declare function Surface(props: SurfaceProps): ReactElement;

/**
 * For the app or a preview page that renders the kit, not for plugins: hands the kit React DOM's `createPortal`
 * so `FuyuPortal` can draw outside the slot. Without it the layers are drawn in place.
 */
export declare function installPortal(createPortal: (children: ReactNode, container: Element) => ReactNode): void;

export declare const UI_COMPONENTS: readonly [
  "Button",
  "ListRow",
  "Switch",
  "TextInput",
  "Select",
  "SegmentedControl",
  "EmptyState",
  "Spinner",
  "Popover",
  "Menu",
  "Dialog",
  "Toast",
  "Tabs",
  "Textarea",
  "Slider",
  "Checkbox",
  "FuyuPortal",
  "Surface",
];

export declare const UI_HOOKS: readonly ["useToast", "usePluginLocale"];

export declare const UI_ERRORS: readonly ["HostCallError"];
