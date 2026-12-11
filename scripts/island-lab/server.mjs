import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { devLane } from "../build/stop-running-island.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const PORT = Number(process.env.ISLAND_LAB_PORT ?? 5199);
const APP_ID = "com.tixxin.fuyu";
const APPROVAL_TIMEOUT_MS = 150_000;
const LAB_FILE = "island-lab.json";
const STATIC = {
  "/": ["index.html", "text/html; charset=utf-8"],
  "/lab.mjs": ["lab.mjs", "text/javascript; charset=utf-8"],
  "/actions.mjs": ["actions.mjs", "text/javascript; charset=utf-8"],
  "/builtins.mjs": ["builtins.mjs", "text/javascript; charset=utf-8"],
  "/lab.css": ["lab.css", "text/css; charset=utf-8"],
};

function islandHome(env, home, appData, read = (file) => readFileSync(file, "utf8")) {
  const fromEnv = env.FUYU_HOME?.trim();
  if (fromEnv && path.isAbsolute(fromEnv)) return fromEnv;
  try {
    const pointed = String(JSON.parse(read(path.join(appData, APP_ID, "home.json")).replace(/^\uFEFF/, "")).home ?? "").trim();
    if (pointed && path.isAbsolute(pointed)) return pointed;
  } catch {
    return path.join(home, ".fuyu");
  }
  return path.join(home, ".fuyu");
}

export function configDirs(env = process.env, home = os.homedir()) {
  const appData = env.APPDATA ?? (process.platform === "darwin"
    ? path.join(home, "Library", "Application Support")
    : path.join(home, "AppData", "Roaming"));
  const lane = devLane(env);
  const own = lane === null ? [] : [path.join(appData, `${APP_ID}.lane-${lane}`)];
  return [...own, islandHome(env, home, appData), path.join(appData, APP_ID)];
}

function readConfig(name) {
  for (const dir of configDirs()) {
    const file = path.join(dir, name);
    if (!existsSync(file)) continue;
    try {
      return { file, ...JSON.parse(readFileSync(file, "utf8").replace(/^﻿/, "")) };
    } catch {
      return { file, broken: true };
    }
  }
  return null;
}

export function forwardTarget(route, method) {
  const parts = route.split("/").filter(Boolean);
  if (parts[0] === "island" && ["emit", "action"].includes(parts[1]) && parts.length === 2 && method === "POST") {
    return { kind: "local", path: `/v1/dev/island/${parts[1]}` };
  }
  if (parts[0] === "island" && ["notch", "media", "device-use"].includes(parts[1]) && parts.length === 2 && ["PUT", "DELETE"].includes(method)) {
    return { kind: "local", path: `/v1/dev/island/${parts[1]}` };
  }
  if (parts[0] === "island" && parts[1] === "edge" && parts.length === 2 && method === "PUT") {
    return { kind: "local", path: "/v1/dev/island/edge" };
  }
  if (parts[0] === "builtins" && parts.length === 1 && method === "GET") return { kind: "local", path: "/v1/dev/builtins" };
  if (parts[0] === "builtins" && parts.length === 2 && /^[a-z0-9][a-z0-9.-]{0,63}$/.test(parts[1]) && method === "PUT") {
    return { kind: "local", path: `/v1/dev/builtins/${parts[1]}` };
  }
  if (parts[0] === "agent-status" && parts.length === 2 && /^[a-z0-9-]{1,32}$/.test(parts[1]) && ["PUT", "DELETE"].includes(method)) {
    return { kind: "local", path: `/v1/agent-status/${parts[1]}` };
  }
  const approvalPaths = { claude: "/claude/permission-request", codex: "/codex/permission-request", question: "/claude/ask-user-question" };
  if (parts[0] === "approval" && parts.length === 2 && approvalPaths[parts[1]] && method === "POST") {
    return { kind: "approval", path: approvalPaths[parts[1]] };
  }
  return null;
}

export function threadCount(pid, platform = process.platform) {
  if (!Number.isInteger(pid) || pid <= 0) return null;
  try {
    if (platform === "darwin") return execFileSync("ps", ["-M", "-p", String(pid)], { encoding: "utf8", timeout: 3000 }).trim().split("\n").length - 1;
    if (platform === "win32") {
      const text = execFileSync("powershell.exe", ["-NoProfile", "-Command", `(Get-Process -Id ${pid}).Threads.Count`], { encoding: "utf8", timeout: 5000 });
      return Number.parseInt(text.trim(), 10) || null;
    }
    return readdirSync(`/proc/${pid}/task`).length;
  } catch {
    return null;
  }
}

function withThreads(answer) {
  try {
    const body = JSON.parse(answer.text);
    if (body?.ok && body.data) body.data.threads = threadCount(body.data.pid);
    return { ...answer, text: JSON.stringify(body) };
  } catch {
    return answer;
  }
}

function send(port, token, method, target, body, timeout) {
  return new Promise((resolve) => {
    const request = http.request({
      host: "127.0.0.1", port, method, path: target, timeout,
      headers: { Host: `127.0.0.1:${port}`, Authorization: `Bearer ${token}`, "Content-Type": "application/json", "Content-Length": Buffer.byteLength(body) },
    }, (response) => {
      let text = "";
      response.setEncoding("utf8");
      response.on("data", (chunk) => { text += chunk; });
      response.on("end", () => resolve({ status: response.statusCode ?? 502, text }));
    });
    request.on("timeout", () => request.destroy(new Error("timed out")));
    request.on("error", (error) => resolve({ status: 502, text: JSON.stringify({ ok: false, error: `岛没有响应：${error.message}` }) }));
    request.end(body);
  });
}

async function status() {
  const lab = readConfig(LAB_FILE);
  const approval = readConfig("agent-approval.json");
  const result = { lab: { found: Boolean(lab?.port), file: lab?.file ?? null, reachable: false }, approval: { found: Boolean(approval?.port) } };
  if (lab?.port && lab?.token) {
    const health = await send(lab.port, lab.token, "GET", "/v1/health", "", 1500);
    result.lab.reachable = health.status === 200;
  }
  return result;
}

function sameOrigin(request) {
  const origin = request.headers.origin;
  const host = request.headers.host ?? "";
  const allowed = [`127.0.0.1:${PORT}`, `localhost:${PORT}`];
  return allowed.includes(host) && (origin === undefined || allowed.some((value) => origin === `http://${value}`));
}

function reply(response, status, body, type = "application/json; charset=utf-8") {
  response.writeHead(status, { "Content-Type": type, "Cache-Control": "no-store" });
  response.end(body);
}

async function handle(request, response) {
  const url = new URL(request.url ?? "/", `http://127.0.0.1:${PORT}`);
  if (!sameOrigin(request)) return reply(response, 403, JSON.stringify({ ok: false, error: "只接受本页面的请求。" }));
  const file = STATIC[url.pathname];
  if (file && request.method === "GET") return reply(response, 200, readFileSync(path.join(HERE, file[0])), file[1]);
  if (url.pathname === "/api/status") return reply(response, 200, JSON.stringify(await status()));
  const target = url.pathname.startsWith("/api/") ? forwardTarget(url.pathname.slice(5), request.method ?? "GET") : null;
  if (!target) return reply(response, 404, JSON.stringify({ ok: false, error: "没有这个接口。" }));
  let body = "";
  for await (const chunk of request) body += chunk;
  const config = readConfig(target.kind === "local" ? LAB_FILE : "agent-approval.json");
  if (!config?.port || !config?.token) {
    return reply(response, 503, JSON.stringify({ ok: false, error: target.kind === "local" ? "找不到 island-lab.json：先跑 pnpm tauri dev。" : "找不到审批端口的配置：岛还没启动过？" }));
  }
  const sent = await send(config.port, config.token, request.method ?? "POST", target.path, body, target.kind === "approval" ? APPROVAL_TIMEOUT_MS : 8000);
  const answer = target.path === "/v1/dev/builtins" ? withThreads(sent) : sent;
  reply(response, answer.status, answer.text || "{}");
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  http.createServer((request, response) => {
    handle(request, response).catch((error) => reply(response, 500, JSON.stringify({ ok: false, error: String(error) })));
  }).listen(PORT, "127.0.0.1", () => {
    console.log(`岛屿实验台：http://127.0.0.1:${PORT}/`);
  });
}
