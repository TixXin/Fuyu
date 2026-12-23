export function isImeKey(event: { key: string; keyCode?: number; isComposing?: boolean; nativeEvent?: { isComposing?: boolean } }): boolean {
  return event.isComposing === true || event.nativeEvent?.isComposing === true || event.keyCode === 229 || event.key === "Process";
}

export function keepImeKeysFromApp(target: Pick<Window, "addEventListener"> = window) {
  target.addEventListener(
    "keydown",
    (event) => {
      if ((event.key === "Enter" || event.key === "Escape") && isImeKey(event)) event.stopImmediatePropagation();
    },
    true,
  );
}
