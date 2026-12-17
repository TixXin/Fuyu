export type MessageAccessInput = { plain: string; mine: boolean; bare: boolean; hasMeta: boolean; screenReader: boolean };

export function messageAccess(input: MessageAccessInput): { bubbleFocusable: false; copyButton: boolean; foot: boolean } {
  const hasText = input.plain.length > 0;
  const copyButton = hasText && !input.bare && (!input.mine || input.screenReader);
  return { bubbleFocusable: false, copyButton, foot: copyButton || (!input.mine && !input.bare && input.hasMeta) };
}
