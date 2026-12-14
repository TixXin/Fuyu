import { appendFileSync, chmodSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
import { RevokedGrants } from './pushGrant.mjs';

const ID = /^[A-Za-z0-9_-]{8,64}$/;

function parse(text, now) {
  const entries = new Map();
  for (const line of text.split('\n')) {
    if (!line) {
      continue;
    }
    try {
      const { i, e } = JSON.parse(line);
      if (typeof i === 'string' && ID.test(i) && Number.isSafeInteger(e) && e > now) {
        entries.set(i, e);
      }
    } catch {
      continue;
    }
  }
  return entries;
}

export class PersistentRevokedGrants extends RevokedGrants {
  constructor(file, { maxEntries, now = () => Date.now(), onError = () => {} } = {}) {
    super(maxEntries);
    this.file = file;
    this.nowFn = now;
    this.onError = onError;
    this.healthy = true;
    this.load();
  }

  load() {
    let text = '';
    try {
      mkdirSync(dirname(this.file), { recursive: true });
      text = readFileSync(this.file, 'utf8');
    } catch (error) {
      if (error?.code !== 'ENOENT') {
        this.fail();
      }
    }
    for (const [id, exp] of parse(text, this.nowFn())) {
      if (this.revoked.size < this.maxEntries) {
        this.revoked.set(id, exp);
      }
    }
    this.compact();
  }

  fail() {
    this.healthy = false;
    this.onError();
  }

  compact() {
    const body = [...this.revoked].map(([i, e]) => JSON.stringify({ i, e })).join('\n');
    try {
      writeFileSync(`${this.file}.tmp`, body ? `${body}\n` : '', { mode: 0o600 });
      renameSync(`${this.file}.tmp`, this.file);
      chmodSync(this.file, 0o600);
      this.healthy = true;
    } catch {
      this.fail();
    }
  }

  add(claims, now = Date.now()) {
    const had = this.revoked.has(claims.id);
    super.add(claims, now);
    if (had || !this.revoked.has(claims.id)) {
      return;
    }
    try {
      appendFileSync(this.file, `${JSON.stringify({ i: claims.id, e: claims.exp })}\n`, { mode: 0o600 });
    } catch {
      this.fail();
    }
  }

  sweep(now = Date.now()) {
    const before = this.revoked.size;
    super.sweep(now);
    if (this.revoked.size !== before) {
      this.compact();
    }
  }

  clear() {
    this.revoked.clear();
  }
}
