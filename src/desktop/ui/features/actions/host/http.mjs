import { stepError } from "./transform.mjs";

export const MAX_RESPONSE_BYTES = 1024 * 1024;
export const DEFAULT_HTTP_TIMEOUT_MS = 10_000;
export const MAX_REDIRECTS = 5;

async function readCapped(response, limit) {
  const declared = Number(response.headers.get("content-length"));
  if (Number.isFinite(declared) && declared > limit) throw stepError("too-large", `the response is larger than ${limit} bytes`);
  if (!response.body) return "";
  const reader = response.body.getReader();
  const chunks = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.byteLength;
    if (size > limit) {
      await reader.cancel().catch(() => undefined);
      throw stepError("too-large", `the response is larger than ${limit} bytes`);
    }
    chunks.push(value);
  }
  return new TextDecoder().decode(Buffer.concat(chunks));
}

function abortReason(signal) {
  const reason = signal.reason;
  if (reason?.isStep) return reason;
  if (reason?.name === "TimeoutError") return stepError("timeout", "the request timed out");
  return stepError("canceled", "canceled");
}

export async function httpRequest({ fetch, method, url, headers = {}, body, timeoutMs = DEFAULT_HTTP_TIMEOUT_MS, signal, limit = MAX_RESPONSE_BYTES }) {
  for (const [name, value] of Object.entries(headers)) {
    if (/[\r\n]/.test(value)) throw stepError("bad-input", `the header ${name} would span more than one line`);
  }
  const timeout = AbortSignal.timeout(timeoutMs);
  const both = signal ? AbortSignal.any([signal, timeout]) : timeout;
  const origin = new URL(url);
  let target = origin;
  let verb = method;
  let payload = body;
  try {
    for (let hop = 0; ; hop += 1) {
      const response = await fetch(target.href, { method: verb, headers, body: payload, redirect: "manual", signal: both });
      if (response.status >= 300 && response.status < 400 && response.headers.get("location")) {
        await response.body?.cancel().catch(() => undefined);
        const next = new URL(response.headers.get("location"), target);
        if (next.host !== origin.host || (origin.protocol === "https:" && next.protocol !== "https:")) {
          throw stepError("redirect", `the server redirected to another site (${next.host}), which this action does not connect to`);
        }
        if (hop >= MAX_REDIRECTS) throw stepError("redirect", `more than ${MAX_REDIRECTS} redirects`);
        if (response.status === 303 || ((response.status === 301 || response.status === 302) && verb === "POST")) {
          verb = "GET";
          payload = undefined;
        }
        target = next;
        continue;
      }
      const text = verb === "HEAD" ? "" : await readCapped(response, limit);
      if (!response.ok) throw stepError("http-status", `the server answered ${response.status}${response.statusText ? ` ${response.statusText}` : ""}`);
      return text;
    }
  } catch (error) {
    if (both.aborted) throw abortReason(both);
    if (error?.isStep) throw error;
    throw stepError("network", `the request failed: ${error?.cause?.message ?? error?.message ?? error}`);
  }
}
