import CryptoKit
import Foundation

struct PushEnvelope {
  let version: Int
  let desktopId: String
  let nonce: String
  let cipher: String

  init?(_ value: Any?) {
    guard let map = value as? [AnyHashable: Any],
      let version = map["v"] as? Int,
      let desktopId = map["d"] as? String,
      let nonce = map["n"] as? String,
      let cipher = map["c"] as? String
    else { return nil }
    self.version = version
    self.desktopId = desktopId
    self.nonce = nonce
    self.cipher = cipher
  }
}

struct PushOpenTarget: Codable {
  let screen: String
  let provider: String?
  let sessionId: String?
  let approvalId: String?
}

struct PushPayload: Codable {
  let id: String
  let ts: Double
  let kind: String
  let title: String
  let body: String
  let open: PushOpenTarget?
  let badge: Int?
}

struct PushSeen: Codable, Equatable {
  let id: String
  let at: Double
}

enum PushVerdict {
  case fresh
  case stale
  case replay
}

enum PushCipher {
  static let version = 1
  static let maxAgeMilliseconds = 24.0 * 60 * 60 * 1000
  static let maxSkewMilliseconds = 10.0 * 60 * 1000
  static let seenLimit = 512

  static func data(base64Url text: String) -> Data? {
    var value = text.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
    while value.count % 4 != 0 { value.append("=") }
    return Data(base64Encoded: value)
  }

  static func deriveKey(privateScalar: Data, peerPublicKey: Data) throws -> SymmetricKey {
    let own = try P256.KeyAgreement.PrivateKey(rawRepresentation: privateScalar)
    let peer = try P256.KeyAgreement.PublicKey(x963Representation: peerPublicKey)
    return try own.sharedSecretFromKeyAgreement(with: peer).hkdfDerivedSymmetricKey(
      using: SHA256.self,
      salt: Data(),
      sharedInfo: Data("fuyu-mobile/v1 push".utf8),
      outputByteCount: 32
    )
  }

  static func open(_ envelope: PushEnvelope, key: SymmetricKey, deviceId: String) -> PushPayload? {
    guard envelope.version == version,
      let nonce = data(base64Url: envelope.nonce), nonce.count == 12,
      let sealed = data(base64Url: envelope.cipher), sealed.count > 16,
      let gcmNonce = try? AES.GCM.Nonce(data: nonce),
      let box = try? AES.GCM.SealedBox(nonce: gcmNonce, ciphertext: sealed.prefix(sealed.count - 16), tag: sealed.suffix(16)),
      let plain = try? AES.GCM.open(box, using: key, authenticating: Data("fuyu-push/1|\(envelope.desktopId)|\(deviceId)".utf8)),
      let payload = try? JSONDecoder().decode(PushPayload.self, from: plain),
      !payload.id.isEmpty, !payload.title.isEmpty, !payload.body.isEmpty
    else { return nil }
    return payload
  }

  static func judge(_ payload: PushPayload, now: Double, seen: [PushSeen]) -> PushVerdict {
    if now - payload.ts > maxAgeMilliseconds || payload.ts - now > maxSkewMilliseconds { return .stale }
    return seen.contains { $0.id == payload.id && now - $0.at <= maxAgeMilliseconds } ? .replay : .fresh
  }

  static func remember(_ seen: [PushSeen], _ id: String, now: Double) -> [PushSeen] {
    let kept = seen.filter { $0.id != id && now - $0.at <= maxAgeMilliseconds }
    return Array((kept + [PushSeen(id: id, at: now)]).suffix(seenLimit))
  }
}
