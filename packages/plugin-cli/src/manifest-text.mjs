export function parseManifestText(text) {
  return JSON.parse(text.replace(/^\uFEFF/, ""));
}
