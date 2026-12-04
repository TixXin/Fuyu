export const CALL_KIND = "call";

export function isCall(record) {
  return record?.kind === CALL_KIND;
}

export function keepRecord(record, { calls = false } = {}) {
  return calls || !isCall(record);
}

export function callBody(record) {
  const from = record.from ? `(${record.from}) ` : "";
  const params = record.params ? ` ${record.params}` : "";
  const result = record.ok ? `${record.ms} ms` : `failed after ${record.ms} ms: ${record.code ?? "failed"}: ${record.error ?? ""}`;
  const skipped = record.skipped ? ` (${record.skipped} earlier calls not logged)` : "";
  return `${from}${record.service}.${record.method}${params} -> ${result}${skipped}`;
}
