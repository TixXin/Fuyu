export function asksWhenStale(config: Readonly<Record<string, unknown>>): boolean {
  return config.askWhenStale !== false;
}

export function asksClaude(config: Readonly<Record<string, unknown>>): boolean {
  return config.askAnthropic === true || asksWhenStale(config);
}
