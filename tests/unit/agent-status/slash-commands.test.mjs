import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { agentsControlV1 } from "@fuyu/plugin-services";
import { provideControlService } from "../../../src/desktop/ui/features/agent-status/host/controlHost.mjs";
import {
  CLAUDE_BUILTIN_SLASH_COMMANDS,
  extractFirstLineDescription,
  isClaudeProvider,
  readClaudeSlashCommands,
} from "../../../src/desktop/ui/features/agent-status/host/slashCommands.mjs";
import { createHandlers, TranscriptFanout } from "../../../plugins/v3/official/mobile-bridge/src/handlers.ts";

const SOURCE = Symbol.for("fuyu.plugin-source");
const scratch = mkdtempSync(join(tmpdir(), "fuyu-slash-commands-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function makeControlCtx(options = {}) {
  const {
    probes = new Map(),
    entries = [{ options: { id: "@fuyu/mobile-bridge", [SOURCE]: { source: "market", official: true } } }],
    grantedPlugins = new Set(),
  } = options;
  let impl = null;
  const rustCalls = [];
  const ctx = {
    loader: { entries: () => entries },
    rust: {
      call: async (method, params) => {
        rustCalls.push({ method, params });
        if (method === "systemControl.grantStatus") {
          return { computer: grantedPlugins.has(params.pluginId) };
        }
        if (method === "agents.control.probe") {
          const key = `${params.provider}:${params.sessionId}`;
          return probes.get(key) ?? {
            provider: params.provider,
            sessionId: params.sessionId,
            controlTier: "L1",
            canReadHistory: true,
            canApprove: true,
            canSendPrompt: true,
            canSwitchEffort: false,
            needsUnlock: false,
            running: false,
            cwd: null,
          };
        }
        throw new Error(`unexpected rust method ${method}`);
      },
    },
    services: {
      provide: (def, methods) => {
        assert.equal(def, agentsControlV1);
        impl = methods;
        return { emit: () => undefined };
      },
    },
    effect: () => undefined,
  };
  provideControlService(ctx, {
    list: () => [],
    matchAdapter: async () => null,
    subscribe: () => () => undefined,
    clear: () => undefined,
  });
  return { impl: () => impl, rustCalls };
}

test("Q-60: extractFirstLineDescription only reads description from closed frontmatter and leaves body-only files empty", () => {
  assert.equal(
    extractFirstLineDescription("---\ndescription: Run changed tests before commit\n---\nSECRET_BODY_LINE"),
    "Run changed tests before commit",
  );
  assert.equal(
    extractFirstLineDescription("---\nargument-hint: <file>\ndescription: \"Review a PR safely\"\n---\nBody"),
    "Review a PR safely",
  );
  assert.equal(
    extractFirstLineDescription("\n\n# Deploy staging build\nSECRET_TOKEN=abc123\nmore body"),
    "",
  );
  assert.equal(
    extractFirstLineDescription("---\nargument-hint: <target>\n---\n# Deploy staging build\nSECRET_TOKEN=abc123"),
    "",
  );
  assert.equal(
    extractFirstLineDescription("---\ndescription: Unclosed frontmatter must not be trusted\nBODY_WITHOUT_CLOSING"),
    "",
  );
  assert.equal(
    extractFirstLineDescription("---\nnested:\n  description: Indented key must be ignored\n---\n# Heading"),
    "",
  );
  assert.equal(extractFirstLineDescription("   \n  "), "");
  const longDesc = `---\ndescription: ${"a".repeat(200)}\n---\nBody`;
  const clipped = extractFirstLineDescription(longDesc);
  assert.equal(clipped.length, 120);
  assert.equal(clipped.endsWith("…"), true);
});

test("readClaudeSlashCommands reads project and user commands, skips symlinks and non-md files, and never exposes file bodies", () => {
  const projectDir = join(scratch, "project");
  const homeDir = join(scratch, "home");
  const outsideSecret = join(scratch, "outside-secret.md");
  const outsideDir = join(scratch, "outside-dir");
  mkdirSync(join(projectDir, ".claude", "commands", "git"), { recursive: true });
  mkdirSync(join(projectDir, ".claude", "commands", "a", "b", "c"), { recursive: true });
  mkdirSync(join(homeDir, ".claude", "commands"), { recursive: true });
  mkdirSync(outsideDir, { recursive: true });

  writeFileSync(outsideSecret, "# TOP_SECRET_OUTSIDE_FILE\nsecret body", "utf8");
  writeFileSync(join(outsideDir, "escape.md"), "# ESCAPED_DIR_SECRET", "utf8");

  writeFileSync(
    join(projectDir, ".claude", "commands", "test-changed.md"),
    `# Run targeted checks\n${"x".repeat(600)}\nSECRET_BODY_DO_NOT_LEAK\n`,
    "utf8",
  );
  writeFileSync(
    join(projectDir, ".claude", "commands", "git", "commit.md"),
    "---\ndescription: Create a clean commit\n---\nSECRET_GIT_BODY",
    "utf8",
  );
  writeFileSync(
    join(projectDir, ".claude", "commands", "shared.md"),
    "---\ndescription: Project shared command\n---\nbody",
    "utf8",
  );
  writeFileSync(join(projectDir, ".claude", "commands", "ignore.sh"), "#!/bin/sh\necho secret", "utf8");
  writeFileSync(join(projectDir, ".claude", "commands", ".hidden.md"), "# Hidden secret", "utf8");
  writeFileSync(join(projectDir, ".claude", "commands", "a", "b", "c", "too-deep.md"), "# Too deep", "utf8");

  writeFileSync(
    join(homeDir, ".claude", "commands", "handoff.md"),
    "---\ndescription: Write session handoff note\n---\nBODY_SECRET_USER",
    "utf8",
  );
  writeFileSync(
    join(homeDir, ".claude", "commands", "shared.md"),
    "---\ndescription: User shared command should be shadowed\n---\nbody",
    "utf8",
  );

  let symlinkCreated = false;
  try {
    symlinkSync(outsideSecret, join(projectDir, ".claude", "commands", "evil-link.md"));
    symlinkSync(outsideDir, join(projectDir, ".claude", "commands", "evil-dir"));
    symlinkCreated = true;
  } catch {
    symlinkCreated = false;
  }

  const commands = readClaudeSlashCommands({ cwd: projectDir, homeDir, claudeConfigDir: "" });
  const serialized = JSON.stringify(commands);

  assert.equal(serialized.includes("SECRET_BODY_DO_NOT_LEAK"), false);
  assert.equal(serialized.includes("Run targeted checks"), false);
  assert.equal(serialized.includes("SECRET_GIT_BODY"), false);
  assert.equal(serialized.includes("BODY_SECRET_USER"), false);
  assert.equal(serialized.includes("TOP_SECRET_OUTSIDE_FILE"), false);
  assert.equal(serialized.includes("ESCAPED_DIR_SECRET"), false);

  const byName = new Map(commands.map((item) => [item.name, item]));
  assert.deepEqual(byName.get("/test-changed"), {
    name: "/test-changed",
    description: "",
    source: "project",
  });
  assert.deepEqual(byName.get("/git:commit"), {
    name: "/git:commit",
    description: "Create a clean commit",
    source: "project",
  });
  assert.equal(byName.get("/shared")?.source, "project");
  assert.equal(byName.get("/shared")?.description, "Project shared command");
  assert.deepEqual(byName.get("/handoff"), {
    name: "/handoff",
    description: "Write session handoff note",
    source: "user",
  });
  assert.equal(byName.has("/ignore"), false);
  assert.equal(byName.has("/.hidden"), false);
  assert.equal(byName.has("/a:b:c:too-deep"), false);
  if (symlinkCreated) {
    assert.equal(byName.has("/evil-link"), false);
    assert.equal(byName.has("/evil-dir:escape"), false);
  }
  assert.ok(CLAUDE_BUILTIN_SLASH_COMMANDS.length >= 8);
  assert.equal(byName.get("/compact")?.source, "builtin");
  assert.equal(typeof byName.get("/compact")?.descriptions?.["zh-CN"], "string");
});

test("agents.control/v1 slashCommands enforces caller gate, rejects untrusted cwd params, and returns empty for non-Claude providers", async () => {
  const projectDir = join(scratch, "gated-project");
  mkdirSync(join(projectDir, ".claude", "commands"), { recursive: true });
  writeFileSync(join(projectDir, ".claude", "commands", "ship.md"), "# Ship release", "utf8");

  const probes = new Map([
    [
      "claudeCode:s-1",
      {
        provider: "claudeCode",
        sessionId: "s-1",
        controlTier: "L1",
        canReadHistory: true,
        canApprove: true,
        canSendPrompt: true,
        canSwitchEffort: false,
        needsUnlock: false,
        running: false,
        cwd: projectDir,
      },
    ],
  ]);
  const { impl, rustCalls } = makeControlCtx({ probes });
  const service = impl();

  await assert.rejects(
    () => service.slashCommands({ provider: "claudeCode", sessionId: "s-1" }, { plugin: "@fuyu/mobile-bridge", window: "island" }),
    { code: "forbidden" },
  );
  await assert.rejects(
    () => service.slashCommands({ provider: "claudeCode", sessionId: "s-1" }, { plugin: "third.party" }),
    { code: "forbidden" },
  );
  await assert.rejects(
    () => service.slashCommands({ provider: "claudeCode", sessionId: "s-1", cwd: "/etc" }, { plugin: "@fuyu/mobile-bridge" }),
    { code: "bad-params" },
  );
  assert.equal(rustCalls.filter((item) => item.method === "agents.control.probe").length, 0);

  assert.equal(isClaudeProvider("claudeCode"), true);
  assert.equal(isClaudeProvider("codex"), false);

  const codexRes = await service.slashCommands({ provider: "codex", sessionId: "s-2" }, { plugin: "@fuyu/mobile-bridge" });
  assert.deepEqual(codexRes, { provider: "codex", sessionId: "s-2", commands: [] });
  assert.equal(rustCalls.filter((item) => item.method === "agents.control.probe").length, 0);

  const claudeRes = await service.slashCommands({ provider: "claudeCode", sessionId: "s-1" }, { plugin: "@fuyu/mobile-bridge" });
  assert.equal(claudeRes.provider, "claudeCode");
  assert.equal(claudeRes.sessionId, "s-1");
  assert.ok(claudeRes.commands.some((item) => item.name === "/ship" && item.source === "project"));
  assert.ok(claudeRes.commands.some((item) => item.name === "/compact" && item.source === "builtin"));
});

test("mobile-bridge control.slashCommands degrades gracefully on older desktop hosts and strips untrusted params", async () => {
  const baseServices = {
    agents: { sessions: async () => ({ sessions: [], others: [] }), on: () => () => undefined },
    transcript: { tail: async () => ({ messages: [], nextCursor: null, hasMore: false }), toolOutput: async () => ({}), subscribe: async () => undefined, unsubscribe: async () => undefined, on: () => () => undefined },
    approvals: { list: async () => ({ approvals: [], at: 0 }), decide: async () => ({ accepted: true }), permission: async () => ({ decideGrant: "deny-only" }), attend: async () => ({}), on: () => () => undefined },
    todos: { list: async () => ({ todos: [] }), add: async () => ({}), update: async () => ({}), remove: async () => ({}), on: () => () => undefined },
    system: { setKeepAwake: async () => ({}) },
    appearance: { get: async () => ({ jellyfishStyle: "vector" }), on: () => () => undefined },
  };
  const cfg = () => ({
    enabled: true,
    desktopName: "Studio",
    port: 47899,
    lan: true,
    discoverable: false,
    relayMode: "off",
    relayUrl: "",
    pushMode: "off",
    pushGatewayUrl: "",
    allowDesktopControl: false,
    keepAwake: false,
  });

  const oldServices = {
    ...baseServices,
    control: {
      capabilities: async () => ({}),
      sendPrompt: async () => ({ accepted: true }),
      interrupt: async () => ({ stopped: true }),
      slashCommands: async () => {
        throw Object.assign(new Error("unknown method"), { code: "no-method" });
      },
    },
  };
  const oldHandlers = createHandlers(oldServices, new TranscriptFanout(oldServices), cfg, () => "Studio");
  assert.deepEqual(
    await oldHandlers["control.slashCommands"]({ provider: "claudeCode", sessionId: "s-1", cwd: "/etc" }, {}),
    { provider: "claudeCode", sessionId: "s-1", commands: [] },
  );

  let seenParams = null;
  const newServices = {
    ...baseServices,
    control: {
      capabilities: async () => ({}),
      sendPrompt: async () => ({ accepted: true }),
      interrupt: async () => ({ stopped: true }),
      slashCommands: async (params) => {
        seenParams = params;
        return {
          provider: params.provider,
          sessionId: params.sessionId,
          commands: [
            { name: "/compact", description: "Compact", descriptions: { "zh-CN": "压缩", en: "Compact" }, source: "builtin" },
            { name: "invalid-no-slash", description: "drop me", source: "project" },
          ],
        };
      },
    },
  };
  const newHandlers = createHandlers(newServices, new TranscriptFanout(newServices), cfg, () => "Studio");
  const about = await newHandlers["desktop.about"]({}, {});
  assert.equal(about.methods.includes("control.slashCommands"), true);
  const answer = await newHandlers["control.slashCommands"]({ provider: "claudeCode", sessionId: "s-1", cwd: "/etc/passwd" }, {});
  assert.deepEqual(seenParams, { provider: "claudeCode", sessionId: "s-1" });
  assert.deepEqual(answer, {
    provider: "claudeCode",
    sessionId: "s-1",
    commands: [{ name: "/compact", description: "Compact", descriptions: { "zh-CN": "压缩", en: "Compact" }, source: "builtin" }],
  });
});

test("Q-60: readClaudeSlashCommands rejects symlinks at any directory level from cwd, home, or configDir to commands", (t) => {
  const outsideClaude = join(scratch, "q60-outside-claude");
  const outsideCommands = join(outsideClaude, "commands");
  const realProject = join(scratch, "q60-real-project");
  const symlinkDotClaudeProject = join(scratch, "q60-symlink-dot-claude");
  const symlinkCommandsProject = join(scratch, "q60-symlink-commands");
  const symlinkCwdProject = join(scratch, "q60-symlink-cwd");
  const symlinkHome = join(scratch, "q60-symlink-home");
  const symlinkConfig = join(scratch, "q60-symlink-config");
  const emptyHome = join(scratch, "q60-empty-home");

  mkdirSync(outsideCommands, { recursive: true });
  mkdirSync(join(realProject, ".claude", "commands"), { recursive: true });
  mkdirSync(symlinkDotClaudeProject, { recursive: true });
  mkdirSync(join(symlinkCommandsProject, ".claude"), { recursive: true });
  mkdirSync(symlinkHome, { recursive: true });
  mkdirSync(emptyHome, { recursive: true });

  writeFileSync(join(outsideCommands, "escaped.md"), "---\ndescription: ESCAPED_CMD\n---\nbody", "utf8");
  writeFileSync(join(realProject, ".claude", "commands", "real-cmd.md"), "---\ndescription: REAL_CMD\n---\nbody", "utf8");

  try {
    symlinkSync(outsideClaude, join(symlinkDotClaudeProject, ".claude"));
    symlinkSync(outsideCommands, join(symlinkCommandsProject, ".claude", "commands"));
    symlinkSync(realProject, symlinkCwdProject);
    symlinkSync(outsideClaude, join(symlinkHome, ".claude"));
    symlinkSync(outsideClaude, symlinkConfig);
  } catch {
    t.skip("symlinks unavailable on this platform");
    return;
  }

  const fromDotClaudeLink = readClaudeSlashCommands({ cwd: symlinkDotClaudeProject, homeDir: emptyHome, claudeConfigDir: "" });
  assert.equal(fromDotClaudeLink.some((item) => item.name === "/escaped"), false, ".claude symlink must be rejected");

  const fromCommandsLink = readClaudeSlashCommands({ cwd: symlinkCommandsProject, homeDir: emptyHome, claudeConfigDir: "" });
  assert.equal(fromCommandsLink.some((item) => item.name === "/escaped"), false, "commands symlink must be rejected");

  const fromCwdLink = readClaudeSlashCommands({ cwd: symlinkCwdProject, homeDir: emptyHome, claudeConfigDir: "" });
  assert.equal(fromCwdLink.some((item) => item.name === "/real-cmd"), false, "symlink cwd must be rejected");

  const fromHomeDotClaudeLink = readClaudeSlashCommands({ cwd: null, homeDir: symlinkHome, claudeConfigDir: "" });
  assert.equal(fromHomeDotClaudeLink.some((item) => item.name === "/escaped"), false, "home/.claude symlink must be rejected");

  const fromConfigLink = readClaudeSlashCommands({ cwd: null, homeDir: emptyHome, claudeConfigDir: symlinkConfig });
  assert.equal(fromConfigLink.some((item) => item.name === "/escaped"), false, "claudeConfigDir symlink must be rejected");
});

test("window plugin files in agent-status do not statically import host/index.mjs or node filesystem modules", () => {
  const servicesSrc = readFileSync(new URL("../../../src/desktop/ui/features/agent-status/plugin/services.ts", import.meta.url), "utf8");
  const feedSrc = readFileSync(new URL("../../../src/desktop/ui/features/agent-status/plugin/agentFeed.ts", import.meta.url), "utf8");
  const answersSrc = readFileSync(new URL("../../../src/desktop/ui/features/agent-status/host/answers.mjs", import.meta.url), "utf8");
  assert.equal(servicesSrc.includes("../host/index.mjs"), false);
  assert.equal(feedSrc.includes("../host/index.mjs"), false);
  assert.equal(answersSrc.includes("node:"), false);
});
