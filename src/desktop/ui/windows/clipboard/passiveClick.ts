export type ClipboardPopupPassiveClick = {
  clientX: number;
  clientY: number;
  clientWidth: number;
  clientHeight: number;
  shiftKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
};

type ClickableElement = {
  tagName?: string;
  closest?: (selector: string) => unknown;
  dispatchEvent: (event: Event) => boolean;
};

type PassiveDocument = {
  elementFromPoint: (x: number, y: number) => ClickableElement | null;
};

type PassiveWindow = {
  innerWidth: number;
  innerHeight: number;
  MouseEvent: typeof MouseEvent;
};

const TEXT_INPUT_SELECTOR = "input, textarea, select, [contenteditable=''], [contenteditable='true']";

export function mapPassiveClickPoint(
  click: ClipboardPopupPassiveClick,
  viewportWidth: number,
  viewportHeight: number,
): { x: number; y: number } | null {
  if (click.clientWidth <= 0 || click.clientHeight <= 0 || viewportWidth <= 0 || viewportHeight <= 0) {
    return null;
  }
  if (click.clientX < 0 || click.clientX >= click.clientWidth || click.clientY < 0 || click.clientY >= click.clientHeight) {
    return null;
  }
  return {
    x: (click.clientX / click.clientWidth) * viewportWidth,
    y: (click.clientY / click.clientHeight) * viewportHeight,
  };
}

function isTextInputElement(element: ClickableElement): boolean {
  const tag = element.tagName?.toUpperCase();
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") {
    return true;
  }
  return Boolean(element.closest?.(TEXT_INPUT_SELECTOR));
}

export function dispatchPassiveClick(doc: PassiveDocument, win: PassiveWindow, click: ClipboardPopupPassiveClick): boolean {
  const point = mapPassiveClickPoint(click, win.innerWidth, win.innerHeight);
  if (!point) return false;
  const target = doc.elementFromPoint(point.x, point.y);
  if (!target || isTextInputElement(target)) return false;
  const event = new win.MouseEvent("click", {
    bubbles: true,
    cancelable: true,
    clientX: point.x,
    clientY: point.y,
    button: 0,
    shiftKey: click.shiftKey,
    ctrlKey: click.ctrlKey,
    altKey: click.altKey,
  });
  return target.dispatchEvent(event);
}
