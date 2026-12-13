import CryptoKit
import Foundation
import Security

struct PushStore {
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
  private let seenService = "fuyu.push"
  private let seenAccount = "seen"

  init?(bundle: Bundle = .main) {
    guard let group = bundle.object(forInfoDictionaryKey: "FuyuKeychainGroup") as? String, !group.isEmpty else { return nil }
    self.group = group
  }

  func key(for desktopId: String) -> (key: SymmetricKey, deviceId: String)? {
    guard let identity = json(Identity.self, "fuyu.identity.v1"),
      let device = json(Device.self, "fuyu.device.v1"),
      let paired = json([Paired].self, "fuyu.paired.v2"),
      let desktop = paired.first(where: { $0.desktop.id == desktopId })?.desktop,
      let scalar = PushCipher.data(base64Url: identity.privateJwk.d),
      let publicKey = PushCipher.data(base64Url: desktop.publicKey),
      let key = try? PushCipher.deriveKey(privateScalar: scalar, peerPublicKey: publicKey)
    else { return nil }
    return (key, device.id)
  }

  func seen(now: Double) -> [PushSeen] {
    guard let data = read(service: seenService, account: seenAccount) else { return [] }
    if let list = try? JSONDecoder().decode([PushSeen].self, from: data) { return list }
    guard let legacy = try? JSONDecoder().decode([String].self, from: data) else { return [] }
    return legacy.map { PushSeen(id: $0, at: now) }
  }

  func save(seen: [PushSeen]) {
    guard let data = try? JSONEncoder().encode(seen) else { return }
    let query = query(service: seenService, account: seenAccount)
    let status = SecItemUpdate(query as CFDictionary, [kSecValueData: data] as CFDictionary)
    guard status == errSecItemNotFound else { return }
    var item = query
    item[kSecValueData] = data
    item[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
    SecItemAdd(item as CFDictionary, nil)
  }

  private func query(service: String, account: String) -> [CFString: Any] {
    [
      kSecClass: kSecClassGenericPassword,
      kSecAttrService: service,
      kSecAttrAccount: Data(account.utf8),
      kSecAttrAccessGroup: group,
    ]
  }

  private func read(service: String, account: String) -> Data? {
    var query = query(service: service, account: account)
    query[kSecMatchLimit] = kSecMatchLimitOne
    query[kSecReturnData] = true
    var item: CFTypeRef?
    guard SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess else { return nil }
    return item as? Data
  }

  private func json<T: Decodable>(_ type: T.Type, _ key: String) -> T? {
    guard let data = read(service: "app:no-auth", account: key) else { return nil }
    return try? JSONDecoder().decode(type, from: data)
  }
}
