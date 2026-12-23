export function createKeptPart() {
  let chunks = [];
  let size = 0;
  return {
    size: () => size,
    add: (chunk) => {
      chunks.push(chunk);
      size += chunk.length;
    },
    clear: () => {
      chunks = [];
      size = 0;
    },
    bytes: () => Buffer.concat(chunks, size),
  };
}

export async function requestFrom(request, have) {
  if (have > 0) {
    const res = await request({ Range: `bytes=${have}-` });
    const continues = res?.status === 206 && !res.headers.get("content-encoding") && res.headers.get("content-range")?.startsWith(`bytes ${have}-`);
    if (continues) return { res, start: have };
    if (res?.status !== 206 && res?.status !== 416) return { res, start: 0 };
    await res.body?.cancel().catch(() => undefined);
  }
  return { res: await request(null), start: 0 };
}
