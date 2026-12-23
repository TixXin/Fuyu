import { actionError } from "./store.mjs";

const isMark = (value) => typeof value === "object" && value !== null && !Array.isArray(value) && typeof value.version === "string" && typeof value.reason === "object" && value.reason !== null && !Array.isArray(value.reason);

export function createSwitches({ known, marks, recordOf, exclusive, update, apply }) {
  const put = async (record, kind, value) => {
    const { id } = record.doc;
    await update((next) => {
      next[kind] = { ...(next[kind] ?? {}) };
      if (value === null) delete next[kind][id];
      else next[kind][id] = value;
    });
    if (value === null) delete marks[kind][id];
    else marks[kind][id] = value;
    return apply({ ...recordOf(record), missing: record.missing });
  };

  return {
    setEnabled: (params) =>
      exclusive(async () => {
        const record = await known(params, "setEnabled");
        if (typeof params.enabled !== "boolean") throw actionError("bad-params", "actions/v1.setEnabled needs { id, enabled }");
        if (params.enabled && record.revoked) throw actionError("revoked", `the market has revoked ${record.doc.id} ${record.revoked.version}`, { reason: record.revoked.reason });
        return put(record, "disabled", params.enabled ? null : true);
      }),
    setRevoked: (params) =>
      exclusive(async () => {
        const record = await known(params, "setRevoked");
        const mark = params.revoked;
        if (mark !== null && !isMark(mark)) throw actionError("bad-params", "actions/v1.setRevoked needs { id, revoked: { version, reason } | null }");
        return put(record, "revoked", mark === null ? null : { version: mark.version, reason: mark.reason });
      }),
  };
}
