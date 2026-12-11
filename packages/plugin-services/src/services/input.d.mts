import type { ServiceDefinition } from "../define.mjs";
import type { ComputerControlErrorCode } from "./computerControl.mjs";

export type InputKey =
  | "a" | "b" | "c" | "d" | "e" | "f" | "g" | "h" | "i" | "j" | "k" | "l" | "m"
  | "n" | "o" | "p" | "q" | "r" | "s" | "t" | "u" | "v" | "w" | "x" | "y" | "z"
  | "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"
  | "enter" | "tab" | "space" | "escape" | "backspace" | "delete"
  | "up" | "down" | "left" | "right" | "home" | "end" | "pageUp" | "pageDown"
  | "f1" | "f2" | "f3" | "f4" | "f5" | "f6" | "f7" | "f8" | "f9" | "f10" | "f11" | "f12";

export type InputModifier = "ctrl" | "shift" | "alt" | "meta";

export type InputPermissionStatus = {
  declared: boolean;
  granted: boolean;
};

/** `ok: false` comes with the same codes as computer-control/v1's act(). */
export type InputResult = {
  ok: boolean;
  errorCode?: ComputerControlErrorCode;
};

export type InputMethods = {
  permissions(): InputPermissionStatus;
  /** Types text into whatever app is in front, at most 2000 characters; newline presses Enter. */
  typeText(params: { text: string }): InputResult;
  /** Presses one key, holding the modifiers; `meta` is Command on macOS and the Windows key on Windows. */
  keyTap(params: { key: InputKey; modifiers?: InputModifier[] }): InputResult;
};

export declare const INPUT_KEYS: readonly InputKey[];
export declare const INPUT_MODIFIERS: readonly InputModifier[];
export declare const INPUT_MAX_TEXT: number;

/**
 * Simulated keyboard input into the app in front. Needs `input:simulate` in `fuyu.permissions` and the user's switch in
 * the plugin details; it is off by default. Shares desktop control's stop button, rate limit and refusals (lock screen,
 * password managers, system credential prompts, Fuyu itself), and every call goes into the plugin's access record.
 * @since 0.3.17-beta.6
 */
export const inputV1: ServiceDefinition<InputMethods, {}, {}>;
