import CoreFoundation
import Foundation
import WidgetKit

private var registeredActionCallback: (@convention(c) () -> Void)?
private let darwinObserverToken = UnsafeMutableRawPointer(bitPattern: 0x46555955)!

private let darwinActionCallback: CFNotificationCallback = { _, _, _, _, _ in
    autoreleasepool {
        registeredActionCallback?()
    }
}

@_cdecl("fuyu_widgetkit_reload_timelines")
public func fuyuWidgetkitReloadTimelines(_ kindPtr: UnsafePointer<UInt8>?, _ kindLen: Int) {
    autoreleasepool {
        if let kindPtr, kindLen > 0 {
            let buf = UnsafeBufferPointer(start: kindPtr, count: kindLen)
            if let kind = String(bytes: buf, encoding: .utf8), !kind.isEmpty {
                WidgetCenter.shared.reloadTimelines(ofKind: kind)
                return
            }
        }
        WidgetCenter.shared.reloadAllTimelines()
    }
}

@_cdecl("fuyu_widgetkit_app_group_container")
public func fuyuWidgetkitAppGroupContainer(
    _ groupPtr: UnsafePointer<UInt8>?,
    _ groupLen: Int,
    _ outPtr: UnsafeMutablePointer<UInt8>?,
    _ outCap: Int
) -> Int {
    autoreleasepool {
        var groupId: String?
        if let groupPtr, groupLen > 0 {
            let buf = UnsafeBufferPointer(start: groupPtr, count: groupLen)
            groupId = String(bytes: buf, encoding: .utf8)
        }
        if (groupId == nil || groupId?.isEmpty == true),
           let infoVal = Bundle.main.object(forInfoDictionaryKey: "FuyuWidgetAppGroup") as? String
        {
            groupId = infoVal
        }
        guard let rawGroup = groupId?.trimmingCharacters(in: .whitespacesAndNewlines),
              !rawGroup.isEmpty,
              !rawGroup.contains("TEAM_ID"),
              !rawGroup.hasPrefix("$"),
              let url = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: rawGroup)
        else {
            return 0
        }
        let utf8 = Array(url.path.utf8)
        guard let outPtr, outCap >= utf8.count, !utf8.isEmpty else {
            return 0
        }
        for i in 0..<utf8.count {
            outPtr[i] = utf8[i]
        }
        return utf8.count
    }
}

@_cdecl("fuyu_widgetkit_register_darwin_observer")
public func fuyuWidgetkitRegisterDarwinObserver(_ callback: @escaping @convention(c) () -> Void) {
    registeredActionCallback = callback
    let center = CFNotificationCenterGetDarwinNotifyCenter()
    CFNotificationCenterRemoveObserver(
        center,
        darwinObserverToken,
        CFNotificationName("com.tixxin.fuyu.widgets.action" as CFString),
        nil
    )
    CFNotificationCenterAddObserver(
        center,
        darwinObserverToken,
        darwinActionCallback,
        "com.tixxin.fuyu.widgets.action" as CFString,
        nil,
        .deliverImmediately
    )
}
