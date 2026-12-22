import Foundation
import Security

struct PushKeyVaultError: LocalizedError {
  let status: OSStatus
  var errorDescription: String? { "Keychain error \(status)" }
}

enum PushKeyVault {
  private static let service = "fuyu.push"
  private static let account = "keys"

  static func save(_ json: String, group: String) throws {
    let data = Data(json.utf8)
    let query = item(group)
    let status = SecItemUpdate(query as CFDictionary, [kSecValueData: data] as CFDictionary)
    if status == errSecSuccess { return }
    guard status == errSecItemNotFound else { throw PushKeyVaultError(status: status) }
    var added = query
    added[kSecValueData] = data
    added[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
    let result = SecItemAdd(added as CFDictionary, nil)
    guard result == errSecSuccess else { throw PushKeyVaultError(status: result) }
  }

  static func clear(group: String) throws {
    let status = SecItemDelete(item(group) as CFDictionary)
    guard status == errSecSuccess || status == errSecItemNotFound else { throw PushKeyVaultError(status: status) }
  }

  private static func item(_ group: String) -> [CFString: Any] {
    [
      kSecClass: kSecClassGenericPassword,
      kSecAttrService: service,
      kSecAttrAccount: Data(account.utf8),
      kSecAttrAccessGroup: group,
    ]
  }
}
