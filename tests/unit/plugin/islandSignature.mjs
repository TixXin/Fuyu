import { createHash, createHmac } from "node:crypto";

const digest = (data) => createHash("sha256").update(data).digest("hex");
const sign = (token, text) => createHmac("sha256", token).update(text).digest("hex");

export function signedRequest(token, req, raw) {
  const nonce = req.headers["x-fuyu-nonce"] ?? "";
  const time = req.headers["x-fuyu-time"] ?? "";
  const wanted = sign(token, `fuyu-approval-request\n${nonce}\n${time}\n${req.url}\n${digest(raw)}`);
  return !req.headers.authorization && /^[0-9a-f]{32}$/.test(nonce) && req.headers["x-fuyu-signature"] === wanted;
}

export function replyHeaders(token, req, raw, text) {
  const nonce = req.headers["x-fuyu-nonce"] ?? "";
  return {
    "Content-Type": "application/json",
    "X-Fuyu-Signature": sign(token, `fuyu-approval-response\n${nonce}\n${digest(raw)}\n${digest(text)}`),
  };
}
