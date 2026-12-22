import { createHash, createHmac, timingSafeEqual } from "node:crypto";

export const REQUEST_LABEL = "fuyu-antigravity-request";
export const REPLY_LABEL = "fuyu-antigravity-reply";
export const NONCE_HEADER = "x-fuyu-nonce";
export const SIGNATURE_HEADER = "x-fuyu-signature";
const NONCE = /^[0-9a-f]{32}$/;
const MAX_NONCES = 4096;

const digest = (value: string) => createHash("sha256").update(value).digest("hex");
const sign = (key: string, lines: readonly string[]) => createHmac("sha256", key).update(lines.join("\n")).digest("hex");

export const signRequest = (key: string, nonce: string, body: string) => sign(key, [REQUEST_LABEL, nonce, digest(body)]);
export const signReply = (key: string, nonce: string, body: string, reply: string) => sign(key, [REPLY_LABEL, nonce, digest(body), digest(reply)]);

export function sameText(given: unknown, expected: string): boolean {
  if (typeof given !== "string") return false;
  const left = Buffer.from(given);
  const right = Buffer.from(expected);
  return left.length === right.length && timingSafeEqual(left, right);
}

export function createRequestCheck(key: string): (nonce: unknown, signature: unknown, body: string) => nonce is string {
  const seen = new Set<string>();
  return (nonce, signature, body): nonce is string => {
    if (typeof nonce !== "string" || !NONCE.test(nonce) || seen.has(nonce) || !sameText(signature, signRequest(key, nonce, body))) return false;
    seen.add(nonce);
    if (seen.size > MAX_NONCES) seen.delete(seen.values().next().value as string);
    return true;
  };
}
