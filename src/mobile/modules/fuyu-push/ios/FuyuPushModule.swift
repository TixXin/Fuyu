import ExpoModulesCore
import UserNotifications

public class FuyuPushModule: Module {
  public func definition() -> ModuleDefinition {
    Name("FuyuPush")

    Constant("keychainSharedGroup") { Bundle.main.object(forInfoDictionaryKey: "FuyuKeychainSharedGroup") as? String ?? "" }
    Constant("keychainOwnGroup") { Bundle.main.object(forInfoDictionaryKey: "FuyuKeychainOwnGroup") as? String ?? "" }

    OnCreate {
      #if DEBUG
      if UserDefaults.standard.bool(forKey: "FuyuRequestNotifications") {
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in }
      }
      #endif
    }
  }
}
