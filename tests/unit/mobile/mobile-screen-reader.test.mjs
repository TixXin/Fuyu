import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import ts from "typescript";
import { en } from "../../../src/mobile/src/i18n/en.ts";
import { zh } from "../../../src/mobile/src/i18n/zh.ts";
import {
  ANNOUNCE_COOLDOWN_MS,
  createAnnouncementDeduper,
  createApprovalTracker,
  createConnectionTracker,
  createSendFailureTracker,
} from "../../../src/mobile/src/ui/a11yAnnouncements.ts";

function listTsxFiles(dir) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const full = path.join(dir, name);
    const stat = statSync(full);
    if (stat.isDirectory()) out.push(...listTsxFiles(full));
    else if (name.endsWith(".tsx")) out.push(full);
  }
  return out;
}

test("connection tracker stays quiet on cold start and demo switch, and announces real disconnects and reconnects", () => {
  const tracker = createConnectionTracker();
  assert.deepEqual(tracker.update({ loaded: false, demo: false, active: true, computers: [] }), []);
  assert.deepEqual(
    tracker.update({ loaded: true, demo: false, active: true, computers: [{ id: "c1", name: "Mac", state: "connecting" }] }),
    [],
  );
  assert.deepEqual(
    tracker.update({ loaded: true, demo: false, active: true, computers: [{ id: "c1", name: "Mac", state: "online" }] }),
    [],
  );
  assert.deepEqual(
    tracker.update({ loaded: true, demo: false, active: true, computers: [{ id: "c1", name: "Mac", state: "offline" }] }),
    [{ kind: "disconnected", name: "Mac" }],
  );
  assert.deepEqual(
    tracker.update({ loaded: true, demo: false, active: true, computers: [{ id: "c1", name: "Mac", state: "connecting" }] }),
    [],
  );
  assert.deepEqual(
    tracker.update({ loaded: true, demo: false, active: true, computers: [{ id: "c1", name: "Mac", state: "online" }] }),
    [{ kind: "connected", name: "Mac" }],
  );
  assert.deepEqual(
    tracker.update({ loaded: true, demo: false, active: false, computers: [{ id: "c1", name: "Mac", state: "offline" }] }),
    [],
  );
  assert.deepEqual(
    tracker.update({ loaded: true, demo: true, active: true, computers: [{ id: "demo", name: "Demo", state: "online" }] }),
    [],
  );
});

test("approval tracker stays quiet on initial load and announces newly arriving approvals", () => {
  const tracker = createApprovalTracker();
  assert.equal(tracker.update(true, false, []), null);
  assert.equal(tracker.update(true, true, [{ key: "c1:1", toolName: "Bash" }]), null);
  assert.equal(tracker.update(true, true, [{ key: "c1:1", toolName: "Bash" }]), null);
  assert.deepEqual(
    tracker.update(true, true, [
      { key: "c1:1", toolName: "Bash" },
      { key: "c1:2", toolName: "Edit" },
    ]),
    { kind: "approvals", count: 1, toolName: "Edit" },
  );
  assert.deepEqual(
    tracker.update(true, true, [
      { key: "c1:1", toolName: "Bash" },
      { key: "c1:2", toolName: "Edit" },
      { key: "c1:3", toolName: "Write" },
      { key: "c1:4", toolName: "Bash" },
    ]),
    { kind: "approvals", count: 2 },
  );
  assert.equal(tracker.update(true, true, [{ key: "c1:4", toolName: "Bash" }]), null);
});

test("send failure tracker ignores restored failures and announces each new failed message once", () => {
  const tracker = createSendFailureTracker();
  assert.equal(tracker.update([{ id: "old", state: "failed", problem: "OFFLINE" }]), null);
  assert.equal(tracker.update([{ id: "old", state: "failed", problem: "OFFLINE" }, { id: "m1", state: "sending" }]), null);
  assert.deepEqual(
    tracker.update([{ id: "old", state: "failed", problem: "OFFLINE" }, { id: "m1", state: "failed", problem: "TIMEOUT" }]),
    { kind: "sendFailed", reason: "TIMEOUT", entryId: "m1" },
  );
  assert.equal(
    tracker.update([{ id: "old", state: "failed", problem: "OFFLINE" }, { id: "m1", state: "failed", problem: "TIMEOUT" }]),
    null,
  );
});

test("announcement deduper suppresses repeated identical notices within cooldown", () => {
  let now = 1000;
  const allow = createAnnouncementDeduper(ANNOUNCE_COOLDOWN_MS, () => now);
  assert.equal(allow("已断开"), true);
  assert.equal(allow("已断开"), false);
  assert.equal(allow("已连上"), true);
  assert.equal(allow("已连上"), false);
  now += ANNOUNCE_COOLDOWN_MS;
  assert.equal(allow("已连上"), true);
  assert.equal(allow("   "), false);
});

test("L-28: ShotView exposes each bounding box as its own Pressable button without merging them", () => {
  const file = path.resolve("src/mobile/src/ui/desktop/ShotView.tsx");
  const sf = ts.createSourceFile(file, readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  let backdropHidden = false;
  let itemButton = false;

  const visit = (node) => {
    if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
      if (node.tagName.getText() === "Pressable") {
        const attrs = new Map();
        for (const prop of node.attributes.properties) {
          if (ts.isJsxAttribute(prop)) attrs.set(prop.name.text, prop.initializer?.getText() ?? "true");
        }
        if (attrs.get("accessible") === "{false}") backdropHidden = true;
        if (attrs.get("accessibilityRole") === '"button"' && attrs.has("accessibilityLabel")) itemButton = true;
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(sf);

  assert.equal(backdropHidden, true);
  assert.equal(itemButton, true);
});

test("every mobile route exposes a header role and every modal manages accessibility focus", () => {
  const root = path.resolve("src/mobile");
  const routes = listTsxFiles(path.join(root, "app")).filter((file) => !file.endsWith("_layout.tsx") && !file.endsWith("+not-found.tsx"));
  const missingHeader = [];

  for (const file of routes) {
    const sf = ts.createSourceFile(file, readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
    let hasHeader = false;
    const tags = [];
    const visit = (node) => {
      if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
        const tag = node.tagName.getText();
        tags.push(tag);
        if (tag === "Screen" || tag === "PairedHome" || tag === "EmptyHome" || tag === "SessionHeader") hasHeader = true;
        for (const prop of node.attributes.properties) {
          if (
            ts.isJsxAttribute(prop) &&
            prop.name.text === "accessibilityRole" &&
            prop.initializer &&
            ts.isStringLiteral(prop.initializer) &&
            prop.initializer.text === "header"
          ) {
            hasHeader = true;
          }
        }
      }
      ts.forEachChild(node, visit);
    };
    visit(sf);
    if (tags.length === 1 && tags[0] === "Redirect") continue;
    if (!hasHeader) missingHeader.push(path.relative(root, file).replace(/\\/g, "/"));
  }
  assert.deepEqual(missingHeader, []);

  const uiFiles = listTsxFiles(path.join(root, "src/ui"));
  const missingModalFocus = [];
  for (const file of uiFiles) {
    const text = readFileSync(file, "utf8");
    const sf = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
    let hasModal = false;
    let hasViewIsModal = false;
    let callsModalFocus = false;
    const visit = (node) => {
      if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
        if (node.tagName.getText() === "Modal") hasModal = true;
        for (const prop of node.attributes.properties) {
          if (ts.isJsxAttribute(prop) && prop.name.text === "accessibilityViewIsModal") {
            const init = prop.initializer?.getText();
            if (!init || init === "{true}") hasViewIsModal = true;
          }
        }
      }
      if (ts.isCallExpression(node) && ts.isIdentifier(node.expression) && node.expression.text === "useModalFocus") {
        callsModalFocus = true;
      }
      ts.forEachChild(node, visit);
    };
    visit(sf);
    if (hasModal && (!hasViewIsModal || !callsModalFocus)) {
      missingModalFocus.push(path.relative(root, file).replace(/\\/g, "/"));
    }
  }
  assert.deepEqual(missingModalFocus, []);

  for (const key of [
    "a11yShotBox",
    "a11yShotBoxDisabled",
    "a11yGrantLevel",
    "a11yGrantTapOff",
    "a11yGrantSwitch",
    "a11yDenyTool",
    "a11yAllowTool",
    "a11yOpenTool",
    "a11yIncrease",
    "a11yDecrease",
    "a11yApprovalArrivedOne",
    "a11yApprovalArrivedMany",
    "a11yConnected",
    "a11yDisconnected",
    "a11ySendFailed",
    "a11ySendFailedPlain",
  ]) {
    assert.ok(zh[key], `zh missing ${key}`);
    assert.ok(en[key], `en missing ${key}`);
  }
});

test("no button wraps other controls, because iOS VoiceOver then only reads the outer button", () => {
  const controls = new Set(["Pressable", "TextInput", "Switch", "TouchableOpacity"]);
  const root = path.resolve("src/mobile");
  const nested = [];
  for (const file of [...listTsxFiles(path.join(root, "src/ui")), ...listTsxFiles(path.join(root, "app"))]) {
    const sf = ts.createSourceFile(file, readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
    const visit = (node, insideButton) => {
      let inside = insideButton;
      const opening = ts.isJsxElement(node) ? node.openingElement : ts.isJsxSelfClosingElement(node) ? node : null;
      if (opening && controls.has(opening.tagName.getText())) {
        if (insideButton) nested.push(`${path.relative(root, file).replace(/\\/g, "/")}:${sf.getLineAndCharacterOfPosition(node.getStart()).line + 1}`);
        const notAccessible = opening.attributes.properties.some(
          (prop) => ts.isJsxAttribute(prop) && prop.name.text === "accessible" && prop.initializer?.getText() === "{false}",
        );
        inside = insideButton || !notAccessible;
      }
      ts.forEachChild(node, (child) => visit(child, inside));
    };
    visit(sf, false);
  }
  assert.deepEqual(nested, []);
});
