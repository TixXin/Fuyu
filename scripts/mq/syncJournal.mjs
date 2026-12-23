import { readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { alive } from "../heavy/queue.mjs";
import { git } from "./settings.mjs";

const JOURNAL = "fuyu-sync-journal.json";
const STALE_MS = 60 * 60_000;

const journalFile = (cwd) => path.resolve(cwd, git(["rev-parse", "--git-path", JOURNAL], cwd));

export function readJournal(cwd) {
  let raw;
  try {
    raw = readFileSync(journalFile(cwd), "utf8");
  } catch (error) {
    if (error.code === "ENOENT") return null;
    throw error;
  }
  try {
    return JSON.parse(raw);
  } catch {
    return { torn: true };
  }
}

export function journalBusy({ pid, since, parked }) {
  return !parked && pid !== process.pid && alive(pid) && Date.now() - since < STALE_MS;
}

function save(file, entry, flag) {
  writeFileSync(file, JSON.stringify({ parked: false, ...entry, pid: process.pid, since: Date.now() }), { flag, flush: true });
}

export function openJournal(cwd, entry) {
  try {
    save(journalFile(cwd), entry, "wx");
    return true;
  } catch (error) {
    if (error.code === "EEXIST") return false;
    throw error;
  }
}

export function claimJournal(cwd, entry) {
  replaceJournal(cwd, { ...entry, parked: false });
}

export function parkJournal(cwd, more = {}) {
  try {
    const journal = readJournal(cwd);
    if (journal?.pid !== process.pid) return false;
    replaceJournal(cwd, { ...journal, ...more, parked: true });
  } catch {
    return true;
  }
  return true;
}

function replaceJournal(cwd, entry) {
  const file = journalFile(cwd);
  save(`${file}.${process.pid}`, entry, "w");
  renameSync(`${file}.${process.pid}`, file);
}

export function markTakenBack(cwd, journal) {
  if (JSON.stringify(readJournal(cwd)) !== JSON.stringify(journal)) return;
  const file = journalFile(cwd);
  writeFileSync(`${file}.${process.pid}`, JSON.stringify({ ...journal, takenBack: true }), { flush: true });
  renameSync(`${file}.${process.pid}`, file);
}

export function takeJournal(cwd, { pid, since }) {
  const file = journalFile(cwd);
  const taken = `${file}.${process.pid}`;
  try {
    renameSync(file, taken);
  } catch {
    return false;
  }
  const found = JSON.parse(readFileSync(taken, "utf8"));
  if (found.pid !== pid || found.since !== since) {
    renameSync(taken, file);
    return false;
  }
  rmSync(taken, { force: true });
  return true;
}

export function closeJournal(cwd) {
  rmSync(journalFile(cwd), { force: true });
}
