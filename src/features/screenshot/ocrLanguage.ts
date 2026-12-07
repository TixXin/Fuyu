const LATIN = /[A-Za-z\u00C0-\u024F]/g;
const CJK = /[\u1100-\u11FF\u3040-\u30FF\u3400-\u4DBF\u4E00-\u9FFF\uAC00-\uD7AF\uF900-\uFAFF]/g;
const MIN_LETTERS = 12;

export function looksEnglish(text: string) {
  const latin = text.match(LATIN)?.length ?? 0;
  const cjk = text.match(CJK)?.length ?? 0;
  return latin >= MIN_LETTERS && latin > cjk;
}
