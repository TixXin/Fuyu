import UserNotifications

final class NotificationService: UNNotificationServiceExtension {
  private var handler: ((UNNotificationContent) -> Void)?
  private var fallback: UNNotificationContent?

  override func didReceive(_ request: UNNotificationRequest, withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void) {
    handler = contentHandler
    fallback = request.content
    deliver(decrypted(request.content) ?? request.content)
  }

  override func serviceExtensionTimeWillExpire() {
    if let fallback { deliver(fallback) }
  }

  private func deliver(_ content: UNNotificationContent) {
    handler?(content)
    handler = nil
  }

  private func decrypted(_ original: UNNotificationContent) -> UNNotificationContent? {
    guard let envelope = PushEnvelope(original.userInfo["fuyu"]),
      let store = PushStore(),
      let ring = store.keyring(),
      let key = ring.key(for: envelope.desktopId),
      let payload = PushCipher.open(envelope, key: key, deviceId: ring.deviceId),
      let content = original.mutableCopy() as? UNMutableNotificationContent
    else { return nil }
    let now = Date().timeIntervalSince1970 * 1000
    let seen = store.seen(now: now)
    guard PushCipher.judge(payload, now: now, seen: seen) == .fresh else { return nil }
    store.save(seen: PushCipher.remember(seen, payload.id, now: now))
    let text = PushCipher.visibleText(payload, hideBody: ring.hideBody == true, generic: (original.title, original.body))
    content.title = text.title
    content.body = text.body
    content.threadIdentifier = payload.open?.sessionId ?? envelope.desktopId
    if let badge = payload.badge { content.badge = NSNumber(value: badge) }
    var target: [String: String] = ["desktopId": envelope.desktopId]
    target["screen"] = payload.open?.screen
    target["provider"] = payload.open?.provider
    target["sessionId"] = payload.open?.sessionId
    target["approvalId"] = payload.open?.approvalId
    content.userInfo["body"] = target
    return content
  }
}
