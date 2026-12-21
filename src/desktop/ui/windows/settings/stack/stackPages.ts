export function shownStackPages<Page extends string>(pages: readonly Page[], isOff: (page: Page) => boolean, ownerOf: (page: Page) => string | undefined): Page[] {
  const seen = new Set<string>();
  const shown: Page[] = [];
  for (const page of pages) {
    if (!isOff(page)) {
      shown.push(page);
      continue;
    }
    const owner = ownerOf(page) ?? page;
    if (seen.has(owner)) continue;
    seen.add(owner);
    shown.push(page);
  }
  return shown;
}
