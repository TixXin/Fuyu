export declare const DESKTOP_CONTROL_NOT_GRANTED: "DESKTOP_CONTROL_NOT_GRANTED";
export declare function mobileGatewayOnly(ctx: unknown, caller: { plugin?: string; window?: string } | null | undefined): boolean;
export declare function desktopControlAllowed(ctx: unknown, caller: { plugin?: string; window?: string } | null | undefined): Promise<boolean>;
export declare const GATEWAY_SOURCES: ReadonlySet<string>;
export declare function declaredPermissions(entry: unknown): readonly string[];
