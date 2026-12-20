import CryptoKit
import Foundation
import Security

struct LiveOpenTarget: Codable, Hashable {
  let screen: String
  let provider: String?
  let sessionId: String?
  let approvalId: String?
}

struct LiveDecodedPayload: Codable, Hashable {
  let ts: Double
  let state: String
  let agent: String
  let category: String
  let count: Int
  let startedAt: Double
  let computer: String
  let title: String?
  let open: LiveOpenTarget?
}

enum LiveCipher {
  static let version = 1
  static let maxAgeMilliseconds = 30.0 * 60 * 1000
  static let maxLifetimeMilliseconds = 12.0 * 60 * 60 * 1000
  static let maxSkewMilliseconds = 10.0 * 60 * 1000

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

  static func open(_ envelope: LiveEnvelopeData, key: SymmetricKey, deviceId: String, now: Double = Date().timeIntervalSince1970 * 1000) -> LiveDecodedPayload? {
    guard envelope.v == version,
      let nonce = data(base64Url: envelope.n), nonce.count == 12,
      let sealed = data(base64Url: envelope.c), sealed.count > 16,
      let gcmNonce = try? AES.GCM.Nonce(data: nonce),
      let box = try? AES.GCM.SealedBox(nonce: gcmNonce, ciphertext: sealed.prefix(sealed.count - 16), tag: sealed.suffix(16)),
      let plain = try? AES.GCM.open(box, using: key, authenticating: Data("fuyu-live/1|\(envelope.d)|\(deviceId)".utf8)),
      let payload = try? JSONDecoder().decode(LiveDecodedPayload.self, from: plain),
      !payload.agent.isEmpty,
      !payload.computer.isEmpty
    else { return nil }
    if now - payload.ts > maxLifetimeMilliseconds || payload.ts - now > maxSkewMilliseconds { return nil }
    return payload
  }

  static func isStale(_ payload: LiveDecodedPayload, now: Double = Date().timeIntervalSince1970 * 1000) -> Bool {
    now - payload.ts > maxAgeMilliseconds
  }

  static func fromLocal(_ local: LiveLocalState) -> LiveDecodedPayload {
    let target = local.screen.map { LiveOpenTarget(screen: $0, provider: local.provider, sessionId: local.sessionId, approvalId: local.approvalId) }
    return LiveDecodedPayload(
      ts: local.ts,
      state: local.state,
      agent: local.agent,
      category: local.category,
      count: local.count,
      startedAt: local.startedAt,
      computer: local.computer,
      title: local.title,
      open: target
    )
  }
}

struct LiveKeyStore {
  private struct Identity: Decodable {
    struct PrivateKey: Decodable { let d: String }
    let privateJwk: PrivateKey
  }

  private struct Device: Decodable { let id: String }

  private struct Paired: Decodable {
    struct Desktop: Decodable {
      let id: String
      let publicKey: String
    }
    let desktop: Desktop
  }

  private let group: String

  init?(bundle: Bundle = .main) {
    guard let group = bundle.object(forInfoDictionaryKey: "FuyuKeychainGroup") as? String, !group.isEmpty else { return nil }
    self.group = group
  }

  func key(for desktopId: String) -> (key: SymmetricKey, deviceId: String)? {
    guard let identity = json(Identity.self, "fuyu.identity.v1"),
      let device = json(Device.self, "fuyu.device.v1"),
      let paired = json([Paired].self, "fuyu.paired.v2"),
      let desktop = paired.first(where: { $0.desktop.id == desktopId })?.desktop,
      let scalar = LiveCipher.data(base64Url: identity.privateJwk.d),
      let publicKey = LiveCipher.data(base64Url: desktop.publicKey),
      let key = try? LiveCipher.deriveKey(privateScalar: scalar, peerPublicKey: publicKey)
    else { return nil }
    return (key, device.id)
  }

  private func read(service: String, account: String) -> Data? {
    let query: [CFString: Any] = [
      kSecClass: kSecClassGenericPassword,
      kSecAttrService: service,
      kSecAttrAccount: Data(account.utf8),
      kSecAttrAccessGroup: group,
      kSecMatchLimit: kSecMatchLimitOne,
      kSecReturnData: true,
    ]
    var item: CFTypeRef?
    guard SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess else { return nil }
    return item as? Data
  }

  private func json<T: Decodable>(_ type: T.Type, _ key: String) -> T? {
    guard let data = read(service: "app:no-auth", account: key) else { return nil }
    return try? JSONDecoder().decode(type, from: data)
  }
}

enum LiveText {
  static func isChinese() -> Bool {
    (Locale.preferredLanguages.first ?? "en").lowercased().hasPrefix("zh")
  }

  static func appName(zh: Bool = isChinese()) -> String {
    zh ? "浮屿" : "Fuyu"
  }

  static func staleHint(zh: Bool = isChinese()) -> String {
    zh ? "可能已过期" : "May be out of date"
  }

  static func fallbackBody(zh: Bool = isChinese()) -> String {
    zh ? "有会话在运行" : "A session is running"
  }

  static func categoryLabel(_ category: String, zh: Bool = isChinese()) -> String {
    if zh {
      switch category {
      case "reading": return "读文件"
      case "editing": return "改文件"
      case "running": return "跑命令"
      case "searching": return "搜索"
      case "thinking": return "思考"
      default: return "处理中"
      }
    }
    switch category {
    case "reading": return "reading"
    case "editing": return "editing"
    case "running": return "running"
    case "searching": return "searching"
    case "thinking": return "thinking"
    default: return "working"
    }
  }

  static func statusLine(_ payload: LiveDecodedPayload, zh: Bool = isChinese()) -> String {
    switch payload.state {
    case "waiting":
      return zh ? "\(payload.agent) 等你批准" : "\(payload.agent) needs your approval"
    case "question":
      return zh ? "\(payload.agent) 有问题问你" : "\(payload.agent) has a question"
    case "yourTurn":
      return zh ? "\(payload.agent) 等你回复" : "\(payload.agent) is waiting for your reply"
    case "done":
      return zh ? "\(payload.agent) 这一轮做完了" : "\(payload.agent) finished this turn"
    case "error":
      return zh ? "\(payload.agent) 出错了" : "\(payload.agent) ran into an error"
    default:
      let verb = categoryLabel(payload.category, zh: zh)
      return zh ? "\(payload.agent) 正在\(verb)" : "\(payload.agent) is \(verb)"
    }
  }

  static func moreRunning(_ count: Int, zh: Bool = isChinese()) -> String? {
    guard count > 0 else { return nil }
    return zh ? "另有 \(count) 条在跑" : "\(count) more running"
  }

  static func compactBadge(_ state: String, zh: Bool = isChinese()) -> String {
    switch state {
    case "waiting", "question", "yourTurn":
      return zh ? "等你" : "Waiting"
    case "done":
      return zh ? "完成" : "Done"
    case "error":
      return zh ? "出错" : "Error"
    default:
      return ""
    }
  }

  static func actionHint(zh: Bool = isChinese()) -> String {
    zh ? "去处理" : "Open"
  }

  static func deepLink(desktopId: String, open: LiveOpenTarget?) -> URL? {
    var components = URLComponents()
    components.scheme = "fuyu"
    components.host = "push"
    var items = [URLQueryItem(name: "desktopId", value: desktopId)]
    if let screen = open?.screen, !screen.isEmpty { items.append(URLQueryItem(name: "screen", value: screen)) }
    if let provider = open?.provider, !provider.isEmpty { items.append(URLQueryItem(name: "provider", value: provider)) }
    if let sessionId = open?.sessionId, !sessionId.isEmpty { items.append(URLQueryItem(name: "sessionId", value: sessionId)) }
    if let approvalId = open?.approvalId, !approvalId.isEmpty { items.append(URLQueryItem(name: "approvalId", value: approvalId)) }
    components.queryItems = items
    return components.url
  }
}
