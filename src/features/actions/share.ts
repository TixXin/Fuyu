export const SHARE_LINK_LIMIT = 8 * 1024;
export const SHARE_LINK_PREFIX = "fuyu://action/import?d=";
const NAME_LIMIT = 60;
const SUFFIX = ".fuyu-action.json";

export function actionFileText(doc: unknown) {
  return `${JSON.stringify(doc, null, 2)}\n`;
}

export function exportFileName(title: string, id: string) {
  const cleaned = title
    .replace(/[\\/:*?"<>|\u0000-\u001f\u007f]/g, " ")
    .replace(/\.{2,}/g, ".")
    .replace(/\s+/g, " ")
    .trim();
  const trim = (text: string) => text.replace(/^[.\s]+|[.\s]+$/g, "");
  const base = trim([...trim(cleaned)].slice(0, NAME_LIMIT).join("")) || trim(id.split("/").pop() ?? "") || "action";
  return `${base}${SUFFIX}`;
}

const toBase64Url = (bytes: Uint8Array) => {
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
};

async function pipe(bytes: BlobPart, transform: ReadableWritablePair<Uint8Array, Uint8Array>) {
  return new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(transform)).arrayBuffer());
}

export async function shareLinkOf(doc: unknown): Promise<string | null> {
  const packed = await pipe(JSON.stringify(doc), new CompressionStream("gzip"));
  const link = `${SHARE_LINK_PREFIX}${toBase64Url(packed)}`;
  return link.length <= SHARE_LINK_LIMIT ? link : null;
}
