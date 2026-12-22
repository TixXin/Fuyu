#!/usr/bin/env node
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "../..");
const main = `
import CryptoKit
import Foundation

func check(_ passed: Bool, _ name: String) {
  if !passed {
    print("FAIL \\(name)")
    exit(1)
  }
  print("ok \\(name)")
}

let vector = try JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1]))) as! [String: Any]
let desktop = vector["desktop"] as! [String: Any]
let phone = vector["phone"] as! [String: Any]
let deviceId = phone["id"] as! String
let desktopId = desktop["id"] as! String
let ringJson = try JSONSerialization.data(withJSONObject: ["deviceId": deviceId, "desktops": [["id": desktopId, "key": vector["key"] as! String], ["id": "desk-short", "key": "AAAA"]], "hideBody": true])
let ring = try JSONDecoder().decode(PushKeyring.self, from: ringJson)
let key = ring.key(for: desktopId)!
check(key.withUnsafeBytes { Data($0) } == PushCipher.data(base64Url: vector["key"] as! String)! && ring.deviceId == deviceId, "reads the key the app stored")
check(ring.key(for: "desk-unknown") == nil && ring.key(for: "desk-short") == nil, "has no key for an unknown computer or a broken entry")

let envelope = PushEnvelope(vector["envelope"])!
let payload = PushCipher.open(envelope, key: key, deviceId: deviceId)
let expected = vector["payload"] as! [String: Any]
check(payload?.title == expected["title"] as? String && payload?.body == expected["body"] as? String, "opens the vector envelope")
check(payload?.open?.approvalId == (expected["open"] as! [String: Any])["approvalId"] as? String, "reads the tap target")
let generic = (title: "Fuyu", body: "New alert")
let hidden = PushCipher.visibleText(payload!, hideBody: ring.hideBody == true, generic: generic)
let shown = PushCipher.visibleText(payload!, hideBody: false, generic: generic)
check(hidden.title == generic.title && hidden.body == generic.body, "keeps the generic text when content is hidden")
check(shown.title == payload!.title && shown.body == payload!.body, "shows the content otherwise")
check(PushCipher.open(envelope, key: key, deviceId: "m-someone-else-01") == nil, "refuses another phone")

let ts = payload!.ts
check(PushCipher.judge(payload!, now: ts, seen: []) == .fresh, "accepts a fresh push")
check(PushCipher.judge(payload!, now: ts + PushCipher.maxAgeMilliseconds + 1, seen: []) == .stale, "rejects an old push")
check(PushCipher.judge(payload!, now: ts - PushCipher.maxSkewMilliseconds - 1, seen: []) == .stale, "rejects a push from the future")
check(PushCipher.judge(payload!, now: ts, seen: [PushSeen(id: payload!.id, at: ts)]) == .replay, "rejects a replay")
check(PushCipher.judge(payload!, now: ts, seen: [PushSeen(id: payload!.id, at: ts - PushCipher.maxAgeMilliseconds - 1)]) == .fresh, "forgets an id after the window")
let crowded = (0..<600).map { PushSeen(id: "n\\($0)", at: ts + Double($0)) }
let kept = PushCipher.remember(crowded, "n0", now: ts + 700)
check(kept.count == PushCipher.seenLimit && kept.last?.id == "n0", "keeps a bounded list")
check(PushCipher.remember(crowded, "x", now: ts + PushCipher.maxAgeMilliseconds + 5000).map { $0.id } == ["x"], "drops entries older than the window")

let liveRing = try JSONDecoder().decode(LiveKeyring.self, from: ringJson)
let liveKey = liveRing.key(for: desktopId)!
check(liveKey.withUnsafeBytes { Data($0) } == PushCipher.data(base64Url: vector["key"] as! String)! && liveRing.key(for: "desk-unknown") == nil, "the Live Activity reads the same key")
let liveJson = try JSONSerialization.data(withJSONObject: [
  "ts": ts,
  "state": "working",
  "agent": "Claude Code",
  "category": "running",
  "count": 2,
  "startedAt": ts - 30000,
  "computer": "Mac Studio",
])
let liveNonce = Data(repeating: 7, count: 12)
let liveSealed = try AES.GCM.seal(liveJson, using: liveKey, nonce: AES.GCM.Nonce(data: liveNonce), authenticating: Data("fuyu-live/1|\\(envelope.desktopId)|\\(deviceId)".utf8))
let liveCombined = liveSealed.ciphertext + liveSealed.tag
func b64u(_ data: Data) -> String {
  data.base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
}
let liveEnv = LiveEnvelopeData(v: 1, d: envelope.desktopId, n: b64u(liveNonce), c: b64u(liveCombined))
let liveOpened = LiveCipher.open(liveEnv, key: liveKey, deviceId: deviceId, now: ts)
check(liveOpened?.agent == "Claude Code" && liveOpened?.category == "running" && liveOpened?.count == 2, "live cipher opens encrypted state")
check(LiveCipher.open(liveEnv, key: liveKey, deviceId: "m-other-device", now: ts) == nil, "live cipher refuses wrong device")
check(LiveCipher.maxAgeMilliseconds == 30.0 * 60 * 1000, "live cipher uses a 30-minute freshness window")
let staleNow = ts + LiveCipher.maxAgeMilliseconds + 1
let staleOpened = LiveCipher.open(liveEnv, key: liveKey, deviceId: deviceId, now: staleNow)
check(staleOpened != nil && staleOpened?.state == "working" && LiveCipher.isStale(staleOpened!, now: staleNow), "live cipher keeps state but marks it stale after 30 minutes")
check(!LiveCipher.isStale(liveOpened!, now: ts + LiveCipher.maxAgeMilliseconds), "live cipher is fresh inside 30 minutes")
check(LiveCipher.open(liveEnv, key: liveKey, deviceId: deviceId, now: ts + LiveCipher.maxLifetimeMilliseconds + 1) == nil, "live cipher drops state past the activity lifetime")
check(LiveText.staleHint(zh: true) == "可能已过期" && LiveText.staleHint(zh: false) == "May be out of date", "stale hint is bilingual")
let wrongDomainSealed = try AES.GCM.seal(liveJson, using: liveKey, nonce: AES.GCM.Nonce(data: liveNonce), authenticating: Data("fuyu-push/1|\\(envelope.desktopId)|\\(deviceId)".utf8))
let wrongDomainEnv = LiveEnvelopeData(v: 1, d: envelope.desktopId, n: b64u(liveNonce), c: b64u(wrongDomainSealed.ciphertext + wrongDomainSealed.tag))
check(LiveCipher.open(wrongDomainEnv, key: liveKey, deviceId: deviceId, now: ts) == nil, "live cipher rejects regular push AAD")
let liveAsPush = PushEnvelope(["v": 1, "d": envelope.desktopId, "n": b64u(liveNonce), "c": b64u(liveCombined)])!
check(PushCipher.open(liveAsPush, key: key, deviceId: deviceId) == nil, "push cipher rejects live AAD")
check(LiveText.statusLine(liveOpened!, zh: true) == "Claude Code 正在跑命令", "formats zh live status")
check(LiveText.statusLine(liveOpened!, zh: false) == "Claude Code is running", "formats en live status")

let magic = FuyuWakeLan.buildMagicPacket("AA:BB:CC:DD:EE:FF")
check(magic?.count == 102 && magic?.prefix(6) == ArraySlice([0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]) && magic?.suffix(6) == ArraySlice([0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]), "builds 102-byte magic packet")
check(FuyuWakeLan.buildMagicPacket("00:00:00:00:00:00") == nil && FuyuWakeLan.buildMagicPacket("FF:FF:FF:FF:FF:FF") == nil, "rejects zero and broadcast mac")
check(FuyuWakeLan.isAllowedBroadcast("192.168.1.255") && FuyuWakeLan.isAllowedBroadcast("255.255.255.255") && !FuyuWakeLan.isAllowedBroadcast("8.8.8.8"), "restricts wake broadcast to LAN")
`;

const folder = mkdtempSync(join(tmpdir(), "fuyu-push-swift-"));
try {
  writeFileSync(join(folder, "main.swift"), main);
  copyFileSync(join(root, "src/mobile/targets/notify/PushCipher.swift"), join(folder, "PushCipher.swift"));
  copyFileSync(join(root, "src/mobile/targets/live/FuyuLiveAttributes.swift"), join(folder, "FuyuLiveAttributes.swift"));
  copyFileSync(join(root, "src/mobile/targets/live/LiveCipher.swift"), join(folder, "LiveCipher.swift"));
  copyFileSync(join(root, "src/mobile/modules/fuyu-push/ios/FuyuWakeLan.swift"), join(folder, "FuyuWakeLan.swift"));
  execFileSync("xcrun", ["swiftc", "-o", join(folder, "check"), join(folder, "PushCipher.swift"), join(folder, "FuyuLiveAttributes.swift"), join(folder, "LiveCipher.swift"), join(folder, "FuyuWakeLan.swift"), join(folder, "main.swift")], { stdio: "inherit" });
  execFileSync(join(folder, "check"), [join(root, "packages/mobile-client/test/push-vector.json")], { stdio: "inherit" });
} finally {
  rmSync(folder, { recursive: true, force: true });
}
