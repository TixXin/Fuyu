export declare const DESKTOP_CONTROL_NOT_GRANTED: "DESKTOP_CONTROL_NOT_GRANTED";
export declare function desktopControlAllowed(ctx: unknown, caller: { plugin?: string; window?: string } | null | undefined): Promise<boolean>;
