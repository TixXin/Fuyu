import Foundation
import Security

struct PushStore {
  private let group: String
  private let service = "fuyu.push"
  private let keysAccount = "keys"
  private let seenAccount = "seen"

  init?(bundle: Bundle = .main) {
    guard let group = bundle.object(forInfoDictionaryKey: "FuyuKeychainGroup") as? String, !group.isEmpty else { return nil }
    self.group = group
  }

  func keyring() -> PushKeyring? {
    guard let data = read(service: service, account: keysAccount) else { return nil }
    return try? JSONDecoder().decode(PushKeyring.self, from: data)
  }

  func seen(now: Double) -> [PushSeen] {
    guard let data = read(service: service, account: seenAccount) else { return [] }
    if let list = try? JSONDecoder().decode([PushSeen].self, from: data) { return list }
    guard let legacy = try? JSONDecoder().decode([String].self, from: data) else { return [] }
    return legacy.map { PushSeen(id: $0, at: now) }
  }

  func save(seen: [PushSeen]) {
    guard let data = try? JSONEncoder().encode(seen) else { return }
    let query = query(service: service, account: seenAccount)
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
}
