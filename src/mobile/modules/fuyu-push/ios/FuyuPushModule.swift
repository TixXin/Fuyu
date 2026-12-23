#if canImport(ActivityKit) && os(iOS)
import ActivityKit
#endif
import ExpoModulesCore
import Foundation
import UIKit
import UserNotifications

public class FuyuPushModule: Module {
  private var tokenTasks: [String: Task<Void, Never>] = [:]
  private var backgroundTask: UIBackgroundTaskIdentifier = .invalid

  public func definition() -> ModuleDefinition {
    Name("FuyuPush")

    Events("onLiveToken")

    Constant("keychainSharedGroup") { self.sharedGroup }
    Constant("keychainOwnGroup") { Bundle.main.object(forInfoDictionaryKey: "FuyuKeychainOwnGroup") as? String ?? "" }

    Function("setPushKeys") { (json: String) in
      try PushKeyVault.save(json, group: self.sharedGroup)
    }

    Function("clearPushKeys") {
      try PushKeyVault.clear(group: self.sharedGroup)
    }

    OnCreate {
      #if DEBUG
      if UserDefaults.standard.bool(forKey: "FuyuRequestNotifications") {
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in }
      }
      #endif
    }

    OnDestroy {
      for task in self.tokenTasks.values { task.cancel() }
      self.tokenTasks.removeAll()
      DispatchQueue.main.async { self.endBackgroundTask() }
    }

    Function("holdBackgroundTime") {
      DispatchQueue.main.async {
        self.endBackgroundTask()
        self.backgroundTask = UIApplication.shared.beginBackgroundTask(withName: "FuyuLivePreview") { [weak self] in
          self?.endBackgroundTask()
        }
      }
    }

    Function("releaseBackgroundTime") {
      DispatchQueue.main.async { self.endBackgroundTask() }
    }

    Function("liveSupported") { () -> [String: Bool] in
      #if canImport(ActivityKit) && os(iOS)
      if #available(iOS 16.2, *) {
        let info = ActivityAuthorizationInfo()
        return [
          "supported": true,
          "enabled": info.areActivitiesEnabled,
          "frequentPushes": info.frequentPushesEnabled,
        ]
      }
      #endif
      return ["supported": false, "enabled": false, "frequentPushes": false]
    }

    AsyncFunction("startLiveActivity") { (raw: [String: Any]) -> [String: Any] in
      #if canImport(ActivityKit) && os(iOS)
      if #available(iOS 16.2, *) {
        guard let desktopId = raw["desktopId"] as? String, !desktopId.isEmpty,
          let local = self.parseLocalState(raw)
        else {
          return ["ok": false, "code": "BAD_PARAMS"]
        }
        let usePushToken = (raw["usePushToken"] as? Bool) ?? true
        let info = ActivityAuthorizationInfo()
        guard info.areActivitiesEnabled else {
          return ["ok": false, "code": "DISABLED"]
        }
        for existing in Activity<FuyuLiveAttributes>.activities where existing.attributes.d == desktopId {
          self.tokenTasks[existing.id]?.cancel()
          self.tokenTasks.removeValue(forKey: existing.id)
          await existing.end(nil, dismissalPolicy: .immediate)
        }
        do {
          let attributes = FuyuLiveAttributes(d: desktopId)
          let content = ActivityContent(state: FuyuLiveAttributes.ContentState(local: local), staleDate: Date().addingTimeInterval(1800))
          let activity = try Activity<FuyuLiveAttributes>.request(
            attributes: attributes,
            content: content,
            pushType: usePushToken ? .token : nil
          )
          let activityId = activity.id
          if usePushToken {
            self.observeTokens(activity: activity, desktopId: desktopId, frequentPushes: info.frequentPushesEnabled)
          }
          return ["ok": true, "activityId": activityId, "frequentPushes": info.frequentPushesEnabled]
        } catch {
          return ["ok": false, "code": "START_FAILED", "message": error.localizedDescription]
        }
      }
      #endif
      return ["ok": false, "code": "UNSUPPORTED"]
    }

    AsyncFunction("updateLiveActivity") { (raw: [String: Any]) -> Bool in
      #if canImport(ActivityKit) && os(iOS)
      if #available(iOS 16.2, *) {
        guard let desktopId = raw["desktopId"] as? String, !desktopId.isEmpty,
          let local = self.parseLocalState(raw)
        else { return false }
        let matching = Activity<FuyuLiveAttributes>.activities.filter { $0.attributes.d == desktopId }
        guard !matching.isEmpty else { return false }
        let content = ActivityContent(state: FuyuLiveAttributes.ContentState(local: local), staleDate: Date().addingTimeInterval(1800))
        for activity in matching {
          await activity.update(content)
        }
        return true
      }
      #endif
      return false
    }

    AsyncFunction("endLiveActivity") { (raw: [String: Any]) -> Bool in
      #if canImport(ActivityKit) && os(iOS)
      if #available(iOS 16.2, *) {
        guard let desktopId = raw["desktopId"] as? String, !desktopId.isEmpty else { return false }
        let local = self.parseLocalState(raw)
        let dismissAfterSeconds = raw["dismissAfterSeconds"] as? Double ?? 0
        let policy: ActivityUIDismissalPolicy = dismissAfterSeconds > 0
          ? .after(Date().addingTimeInterval(dismissAfterSeconds))
          : .immediate
        let content = local.map { ActivityContent(state: FuyuLiveAttributes.ContentState(local: $0), staleDate: nil) }
        let matching = Activity<FuyuLiveAttributes>.activities.filter { $0.attributes.d == desktopId }
        for activity in matching {
          self.tokenTasks[activity.id]?.cancel()
          self.tokenTasks.removeValue(forKey: activity.id)
          await activity.end(content, dismissalPolicy: policy)
        }
        return true
      }
      #endif
      return false
    }

    AsyncFunction("sendWakePacket") { (rawTargets: [[String: Any]]) -> [String: Int] in
      let targets: [FuyuWakeLan.Target] = rawTargets.prefix(8).compactMap { item in
        guard let mac = item["mac"] as? String, let broadcast = item["broadcast"] as? String else { return nil }
        let port = (item["port"] as? Int).flatMap(UInt16.init(exactly:)).flatMap { $0 > 0 ? $0 : nil } ?? 9
        return FuyuWakeLan.Target(mac: mac, broadcast: broadcast, port: port)
      }
      let result = await withCheckedContinuation { continuation in
        DispatchQueue.global(qos: .userInitiated).async {
          continuation.resume(returning: FuyuWakeLan.send(targets))
        }
      }
      return ["sent": result.sent, "failed": result.failed]
    }

    AsyncFunction("excludeFromBackup") { (uri: String) -> Bool in
      guard let url = self.validatedDocumentsUrl(uri) else { return false }
      do {
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        var target = url
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try target.setResourceValues(values)
        return true
      } catch {
        return false
      }
    }
  }

  private func endBackgroundTask() {
    guard backgroundTask != .invalid else { return }
    UIApplication.shared.endBackgroundTask(backgroundTask)
    backgroundTask = .invalid
  }

  private var sharedGroup: String {
    Bundle.main.object(forInfoDictionaryKey: "FuyuKeychainSharedGroup") as? String ?? ""
  }

  private func validatedDocumentsUrl(_ raw: String) -> URL? {
    guard let url = URL(string: raw), url.isFileURL else { return nil }
    guard let docs = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first else { return nil }
    let resolvedDocs = docs.standardizedFileURL.resolvingSymlinksInPath().path
    let resolvedTarget = url.standardizedFileURL.resolvingSymlinksInPath().path
    let prefix = resolvedDocs.hasSuffix("/") ? resolvedDocs : "\(resolvedDocs)/"
    guard resolvedTarget.hasPrefix(prefix) else { return nil }
    return url
  }

  private func parseLocalState(_ raw: [String: Any]) -> LiveLocalState? {
    guard let state = raw["state"] as? String,
      let agent = raw["agent"] as? String,
      let computer = raw["computer"] as? String
    else { return nil }
    return LiveLocalState(
      ts: (raw["ts"] as? Double) ?? (Date().timeIntervalSince1970 * 1000),
      state: state,
      agent: agent,
      category: (raw["category"] as? String) ?? "working",
      count: (raw["count"] as? Int) ?? 0,
      startedAt: (raw["startedAt"] as? Double) ?? (Date().timeIntervalSince1970 * 1000),
      computer: computer,
      title: raw["title"] as? String,
      screen: raw["screen"] as? String,
      provider: raw["provider"] as? String,
      sessionId: raw["sessionId"] as? String,
      approvalId: raw["approvalId"] as? String
    )
  }

  #if canImport(ActivityKit) && os(iOS)
  @available(iOS 16.2, *)
  private func observeTokens(activity: Activity<FuyuLiveAttributes>, desktopId: String, frequentPushes: Bool) {
    let activityId = activity.id
    tokenTasks[activityId]?.cancel()
    tokenTasks[activityId] = Task { [weak self] in
      for await tokenData in activity.pushTokenUpdates {
        if Task.isCancelled { break }
        let hex = tokenData.map { String(format: "%02x", $0) }.joined()
        self?.sendEvent("onLiveToken", [
          "desktopId": desktopId,
          "activityId": activityId,
          "token": hex,
          "frequentPushes": frequentPushes,
        ])
      }
    }
  }
  #endif
}
