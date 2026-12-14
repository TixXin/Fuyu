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
let scalar = PushCipher.data(base64Url: (phone["privateJwk"] as! [String: Any])["d"] as! String)!
let key = try PushCipher.deriveKey(privateScalar: scalar, peerPublicKey: PushCipher.data(base64Url: desktop["publicKey"] as! String)!)
check(key.withUnsafeBytes { Data($0) } == PushCipher.data(base64Url: vector["key"] as! String)!, "derives the same key as JavaScript")

let envelope = PushEnvelope(vector["envelope"])!
let deviceId = phone["id"] as! String
let payload = PushCipher.open(envelope, key: key, deviceId: deviceId)
let expected = vector["payload"] as! [String: Any]
check(payload?.title == expected["title"] as? String && payload?.body == expected["body"] as? String, "opens the vector envelope")
check(payload?.open?.approvalId == (expected["open"] as! [String: Any])["approvalId"] as? String, "reads the tap target")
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
`;

const folder = mkdtempSync(join(tmpdir(), "fuyu-push-swift-"));
try {
  writeFileSync(join(folder, "main.swift"), main);
  copyFileSync(join(root, "src/mobile/targets/notify/PushCipher.swift"), join(folder, "PushCipher.swift"));
  execFileSync("xcrun", ["swiftc", "-o", join(folder, "check"), join(folder, "PushCipher.swift"), join(folder, "main.swift")], { stdio: "inherit" });
  execFileSync(join(folder, "check"), [join(root, "packages/mobile-client/test/push-vector.json")], { stdio: "inherit" });
} finally {
  rmSync(folder, { recursive: true, force: true });
}
