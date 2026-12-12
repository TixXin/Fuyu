export async function assembleFrame(
  getPart: (part: number) => Promise<ArrayBuffer>,
  getSize: () => Promise<{ width: number; height: number } | null>,
): Promise<ArrayBuffer> {
  const first = await getPart(0);
  const size = await getSize();
  const expected = size ? size.width * size.height * 4 : 0;
  if (first.byteLength === 0 || first.byteLength >= expected) return first;
  const frame = new Uint8Array(expected);
  frame.set(new Uint8Array(first));
  let filled = first.byteLength;
  for (let part = 1; filled < expected; part += 1) {
    const next = await getPart(part);
    if (next.byteLength === 0 || filled + next.byteLength > expected) throw new Error("Screenshot frame was cut short.");
    frame.set(new Uint8Array(next), filled);
    filled += next.byteLength;
  }
  return frame.buffer;
}
