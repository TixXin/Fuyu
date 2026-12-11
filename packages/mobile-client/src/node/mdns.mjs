export const MDNS_GROUP = "224.0.0.251";
export const MDNS_PORT = 5353;
export const SERVICE_TYPE = "_fuyu-remote._tcp.local";
export const ENUMERATION = "_services._dns-sd._udp.local";

export const TYPE = Object.freeze({ A: 1, PTR: 12, TXT: 16, SRV: 33, ANY: 255 });
const CLASS_IN = 1;
const CACHE_FLUSH = 0x8000;
const MAX_POINTER_JUMPS = 32;

function u16(value) {
  return Buffer.from([(value >> 8) & 0xff, value & 0xff]);
}

function u32(value) {
  const out = Buffer.alloc(4);
  out.writeUInt32BE(value >>> 0);
  return out;
}

export function encodeName(name) {
  const parts = [];
  for (const label of name.split(".").filter(Boolean)) {
    const bytes = Buffer.from(label, "utf8");
    if (bytes.length > 63) throw new Error(`dns label too long: ${label}`);
    parts.push(Buffer.from([bytes.length]), bytes);
  }
  parts.push(Buffer.from([0]));
  return Buffer.concat(parts);
}

function txtData(entries) {
  const parts = [];
  for (const entry of entries) {
    const bytes = Buffer.from(entry, "utf8").subarray(0, 255);
    parts.push(Buffer.from([bytes.length]), bytes);
  }
  return parts.length ? Buffer.concat(parts) : Buffer.from([0]);
}

function rdata(record) {
  switch (record.type) {
    case TYPE.PTR:
      return encodeName(record.data);
    case TYPE.SRV:
      return Buffer.concat([u16(0), u16(0), u16(record.data.port), encodeName(record.data.target)]);
    case TYPE.TXT:
      return txtData(record.data);
    case TYPE.A:
      return Buffer.from(record.data.split(".").map(Number));
    default:
      throw new Error(`unsupported record type ${record.type}`);
  }
}

function encodeRecord(record) {
  const data = rdata(record);
  const klass = CLASS_IN | (record.flush ? CACHE_FLUSH : 0);
  return Buffer.concat([encodeName(record.name), u16(record.type), u16(klass), u32(record.ttl), u16(data.length), data]);
}

export function encodeResponse({ id = 0, questions = [], answers = [], additionals = [] }) {
  const header = Buffer.concat([u16(id), u16(0x8400), u16(questions.length), u16(answers.length), u16(0), u16(additionals.length)]);
  const qs = questions.map((question) => Buffer.concat([encodeName(question.name), u16(question.type), u16(CLASS_IN)]));
  return Buffer.concat([header, ...qs, ...answers.map(encodeRecord), ...additionals.map(encodeRecord)]);
}

function readName(buf, start) {
  const labels = [];
  let offset = start;
  let end = -1;
  for (let jumps = 0; ; ) {
    if (offset >= buf.length) throw new Error("dns name runs past the packet");
    const length = buf[offset];
    if (length === 0) {
      if (end < 0) end = offset + 1;
      break;
    }
    if ((length & 0xc0) === 0xc0) {
      if (offset + 1 >= buf.length || ++jumps > MAX_POINTER_JUMPS) throw new Error("bad dns name pointer");
      if (end < 0) end = offset + 2;
      offset = ((length & 0x3f) << 8) | buf[offset + 1];
      continue;
    }
    if (offset + 1 + length > buf.length) throw new Error("dns label runs past the packet");
    labels.push(buf.toString("utf8", offset + 1, offset + 1 + length));
    offset += 1 + length;
  }
  return { name: labels.join("."), end };
}

function readTxt(buf, start, end) {
  const out = [];
  for (let offset = start; offset < end; ) {
    const length = buf[offset];
    if (length) out.push(buf.toString("utf8", offset + 1, Math.min(end, offset + 1 + length)));
    offset += 1 + length;
  }
  return out;
}

function readRecord(buf, offset) {
  const { name, end } = readName(buf, offset);
  if (end + 10 > buf.length) throw new Error("dns record runs past the packet");
  const type = buf.readUInt16BE(end);
  const ttl = buf.readUInt32BE(end + 4);
  const length = buf.readUInt16BE(end + 8);
  const start = end + 10;
  if (start + length > buf.length) throw new Error("dns record data runs past the packet");
  let data = null;
  if (type === TYPE.PTR) data = readName(buf, start).name;
  else if (type === TYPE.SRV) data = { port: buf.readUInt16BE(start + 4), target: readName(buf, start + 6).name };
  else if (type === TYPE.TXT) data = readTxt(buf, start, start + length);
  else if (type === TYPE.A && length === 4) data = [...buf.subarray(start, start + 4)].join(".");
  return { record: { name, type, ttl, data }, end: start + length };
}

export function parseMessage(buf) {
  if (!Buffer.isBuffer(buf) || buf.length < 12) throw new Error("dns packet too short");
  const counts = [4, 6, 8, 10].map((at) => buf.readUInt16BE(at));
  const message = { id: buf.readUInt16BE(0), response: (buf[2] & 0x80) !== 0, questions: [], records: [] };
  let offset = 12;
  for (let i = 0; i < counts[0]; i++) {
    const { name, end } = readName(buf, offset);
    if (end + 4 > buf.length) throw new Error("dns question runs past the packet");
    message.questions.push({ name, type: buf.readUInt16BE(end), unicast: (buf.readUInt16BE(end + 2) & CACHE_FLUSH) !== 0 });
    offset = end + 4;
  }
  const total = counts[1] + counts[2] + counts[3];
  for (let i = 0; i < total; i++) {
    const { record, end } = readRecord(buf, offset);
    message.records.push(record);
    offset = end;
  }
  return message;
}

export function encodeQuery(questions, id = 0) {
  const header = Buffer.concat([u16(id), u16(0), u16(questions.length), u16(0), u16(0), u16(0)]);
  return Buffer.concat([header, ...questions.map((question) => Buffer.concat([encodeName(question.name), u16(question.type), u16(CLASS_IN)]))]);
}

export function serviceRecords({ instance, host, port, txt, addresses, ttl = 120 }) {
  const name = `${instance}.${SERVICE_TYPE}`;
  return {
    enumeration: { name: ENUMERATION, type: TYPE.PTR, ttl: ttl * 37, data: SERVICE_TYPE },
    ptr: { name: SERVICE_TYPE, type: TYPE.PTR, ttl: ttl * 37, data: name },
    srv: { name, type: TYPE.SRV, ttl, flush: true, data: { port, target: host } },
    txt: { name, type: TYPE.TXT, ttl: ttl * 37, flush: true, data: txt },
    a: addresses.map((address) => ({ name: host, type: TYPE.A, ttl, flush: true, data: address })),
  };
}

const same = (a, b) => a.toLowerCase() === b.toLowerCase();

export function answersFor(questions, records) {
  const answers = [];
  const additionals = [];
  const add = (list, record) => {
    if (!answers.includes(record) && !additionals.includes(record)) list.push(record);
  };
  const wants = (question, type) => question.type === type || question.type === TYPE.ANY;
  for (const question of questions) {
    if (same(question.name, ENUMERATION) && wants(question, TYPE.PTR)) add(answers, records.enumeration);
    if (same(question.name, SERVICE_TYPE) && wants(question, TYPE.PTR)) add(answers, records.ptr);
    if (same(question.name, records.srv.name)) {
      if (wants(question, TYPE.SRV)) add(answers, records.srv);
      if (wants(question, TYPE.TXT)) add(answers, records.txt);
    }
    if (same(question.name, records.srv.data.target) && wants(question, TYPE.A)) for (const a of records.a) add(answers, a);
  }
  if (!answers.length) return null;
  if (answers.includes(records.ptr)) [records.srv, records.txt].forEach((record) => add(additionals, record));
  if (answers.includes(records.ptr) || answers.includes(records.srv)) for (const a of records.a) add(additionals, a);
  return { answers, additionals };
}

export function withTtl(records, ttl) {
  return records.map((record) => ({ ...record, ttl }));
}
