const LOOPBACK = "127.0.0.1";
const PAGE_HOST = /^page-\d+\.localhost$/;

export const PAGE_HOST_RULE = `--host-resolver-rules=MAP *.localhost ${LOOPBACK}`;

let serial = 0;

export function freshOrigin(url) {
  const next = new URL(url);
  if (next.hostname !== LOOPBACK) return url;
  serial += 1;
  next.hostname = `page-${serial}.localhost`;
  return next.href;
}

export function loopbackUrl(url) {
  const next = new URL(url);
  if (!PAGE_HOST.test(next.hostname)) return url;
  next.hostname = LOOPBACK;
  return next.href;
}
