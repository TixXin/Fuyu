export declare const TRANSCRIPT_PERMISSION: "agents:transcript";
export declare function transcriptAccess(ctx: unknown, caller: { plugin?: string; window?: string } | null | undefined): Promise<"allowed" | "undeclared" | "denied">;
export declare function isRestrictedCaller(ctx: unknown, caller: { plugin?: string; window?: string } | null | undefined): boolean;
export declare function erasesRecordedSessions(ctx: unknown, caller: unknown): boolean;
