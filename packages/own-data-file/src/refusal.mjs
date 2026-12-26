const TOLD = new Set(["file-unreadable", "file-not-saved"]);

export function refusalText(reason) {
  return TOLD.has(reason?.code) && typeof reason.message === "string" ? reason.message : null;
}
