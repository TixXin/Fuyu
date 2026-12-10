import type { DesktopGateway, LinkKind } from "../index.mjs";

export declare function isTailscaleAddress(address: string): boolean;
export declare function linkKind(remote: string | undefined): LinkKind;
export declare function localEndpoints(port: number, interfaces?: Record<string, { address: string; family: string | number; internal: boolean }[] | undefined>): { lan: string[]; tailscale: string[] };
export declare function startDirectServer(options: { gateway: DesktopGateway; desktopId: string; host?: string; port?: number; maxFrameBytes?: number }): {
  ready: Promise<number>;
  connections(): number;
  close(): Promise<void>;
};
export declare function acceptKey(key: string): string;
export declare function encodeFrame(opcode: number, payload?: Uint8Array): Uint8Array;
export declare class ServerSocket {
  sendText(text: string): boolean;
  close(code?: number, reason?: string): void;
}
export declare function upgrade(req: unknown, socket: unknown, options?: { maxFrameBytes?: number }): ServerSocket | null;
