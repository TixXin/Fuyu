export function asksWhenStale(config: Readonly<Record<string, unknown>>): boolean {
  return config.askWhenStale !== false;
}
