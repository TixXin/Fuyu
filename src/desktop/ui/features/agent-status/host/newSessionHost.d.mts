export declare function createNewSessionControlMethods(
  ctx: unknown,
  callRust: (method: string, params: unknown) => Promise<unknown>,
): Record<string, (params: unknown, caller: { plugin?: string; window?: string } | undefined) => Promise<unknown>>;
