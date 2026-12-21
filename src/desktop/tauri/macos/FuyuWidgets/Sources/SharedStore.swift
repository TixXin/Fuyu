import AppKit
import CoreFoundation
import Foundation

enum SharedWidgetStore {
    static let sampleWeatherKey = "sample__weather--now"
    static let darwinNotificationName = "com.tixxin.fuyu.widgets.action"
    static let widgetSecretFileName = ".widget-secret"
    private static let safeTokenSet = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789._-")
    private static let hexSet = CharacterSet(charactersIn: "0123456789abcdefABCDEF")

    static func isSafeToken(_ token: String) -> Bool {
        guard !token.isEmpty, token.count <= 128, !token.hasPrefix("."), !token.contains("..") else {
            return false
        }
        return token.unicodeScalars.allSatisfy { safeTokenSet.contains($0) }
    }

    static func loadWidgetSecret() -> String? {
        let url = sharedDirectoryURL().appendingPathComponent(widgetSecretFileName)
        guard let raw = try? String(contentsOf: url, encoding: .utf8) else { return nil }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard (32...128).contains(trimmed.count),
              trimmed.unicodeScalars.allSatisfy({ hexSet.contains($0) })
        else {
            return nil
        }
        return trimmed
    }

    static func sharedDirectoryURL() -> URL {
        let env = ProcessInfo.processInfo.environment
        if let custom = env["FUYU_WIDGET_SHARED_DIR"], !custom.isEmpty {
            return URL(fileURLWithPath: custom, isDirectory: true)
        }
        if let group = Bundle.main.object(forInfoDictionaryKey: "FuyuWidgetAppGroup") as? String {
            let trimmed = group.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty,
               !trimmed.contains("TEAM_ID"),
               !trimmed.hasPrefix("$"),
               let container = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: trimmed)
            {
                return container.appendingPathComponent("fuyu-widgets", isDirectory: true)
            }
        }
        return FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/com.tixxin.fuyu.widgets-dev", isDirectory: true)
    }

    static func loadIndexCards() -> [WidgetIndexCard] {
        let url = sharedDirectoryURL().appendingPathComponent("index.json")
        guard let data = try? Data(contentsOf: url),
              let decoded = try? JSONDecoder().decode(WidgetIndexFile.self, from: data)
        else {
            return []
        }
        return decoded.cards
    }

    static func loadCard(key: String) -> WidgetCardFile? {
        if key == sampleWeatherKey {
            return makeSampleWeatherCard()
        }
        guard isSafeToken(key) else { return nil }
        let fileURL = sharedDirectoryURL()
            .appendingPathComponent("cards", isDirectory: true)
            .appendingPathComponent("\(key).json")
        guard let data = try? Data(contentsOf: fileURL) else { return nil }
        return try? JSONDecoder().decode(WidgetCardFile.self, from: data)
    }

    static func loadFirstAvailableCard() -> WidgetCardFile {
        for entry in loadIndexCards() where !entry.removed {
            if let card = loadCard(key: entry.key) {
                return card
            }
        }
        return makeSampleWeatherCard()
    }

    static func loadPrescaledImage(relativePath: String) -> NSImage? {
        guard relativePath.hasPrefix("images/"), !relativePath.contains("..") else {
            return nil
        }
        let name = String(relativePath.dropFirst("images/".count))
        guard isSafeToken(name) else { return nil }
        let url = sharedDirectoryURL().appendingPathComponent("images", isDirectory: true).appendingPathComponent(name)
        return NSImage(contentsOf: url)
    }

    static func isMainAppRunning() -> Bool {
        let prod = NSRunningApplication.runningApplications(withBundleIdentifier: "com.tixxin.fuyu")
        let dev = NSRunningApplication.runningApplications(withBundleIdentifier: "com.tixxin.fuyu.dev")
        return !prod.isEmpty || !dev.isEmpty
    }

    private struct OutgoingClickRequest: Encodable {
        let id: String
        let cardKey: String
        let actionId: String
        let toggleValue: Bool?
        let createdAtMs: Int64
    }

    static func dispatchAction(cardKey: String, actionId: String, toggleValue: Bool?) {
        guard isSafeToken(cardKey), isSafeToken(actionId) else { return }
        let nowMs = Int64(Date().timeIntervalSince1970 * 1000.0)
        let suffix = String(UUID().uuidString.replacingOccurrences(of: "-", with: "").prefix(10))
        let reqId = "req-\(nowMs)-\(suffix)"
        let running = isMainAppRunning()

        let requestsDir = sharedDirectoryURL().appendingPathComponent("requests", isDirectory: true)
        try? FileManager.default.createDirectory(at: requestsDir, withIntermediateDirectories: true)
        let payload = OutgoingClickRequest(
            id: reqId,
            cardKey: cardKey,
            actionId: actionId,
            toggleValue: toggleValue,
            createdAtMs: nowMs
        )
        if let encoded = try? JSONEncoder().encode(payload) {
            let finalURL = requestsDir.appendingPathComponent("\(reqId).json")
            try? encoded.write(to: finalURL, options: .atomic)
        }

        CFNotificationCenterPostNotification(
            CFNotificationCenterGetDarwinNotifyCenter(),
            CFNotificationName(darwinNotificationName as CFString),
            nil,
            nil,
            true
        )

        if !running, let secret = loadWidgetSecret() {
            var comps = URLComponents()
            comps.scheme = "fuyu"
            comps.host = "widget"
            comps.path = "/action"
            var items = [
                URLQueryItem(name: "card", value: cardKey),
                URLQueryItem(name: "action", value: actionId),
                URLQueryItem(name: "req", value: reqId),
                URLQueryItem(name: "token", value: secret),
            ]
            if let toggleValue {
                items.append(URLQueryItem(name: "toggle", value: toggleValue ? "true" : "false"))
            }
            comps.queryItems = items
            if let url = comps.url {
                NSWorkspace.shared.open(url)
            }
        }
    }

    static func makeSampleWeatherCard() -> WidgetCardFile {
        let zh = (Locale.preferredLanguages.first ?? "zh-CN").lowercased().hasPrefix("zh")
        let refreshAction = FuyuViewAction(
            id: "refresh",
            title: .localized(["zh-CN": "刷新", "en": "Refresh"]),
            icon: FuyuViewIcon(name: "refresh-cw"),
            tone: "accent",
            primary: true,
            dispatch: FuyuActionDispatch(kind: "command", command: "refresh", url: nil)
        )
        let doc = FuyuViewDocument(
            protocolVersion: "fuyu-view/v1",
            id: "now",
            title: .localized(["zh-CN": "天气", "en": "Weather"]),
            subtitle: .localized(["zh-CN": "晴朗", "en": "Clear"]),
            staleAfterMs: 1_800_000,
            block: .metric(
                value: .plain("22°"),
                label: .localized(["zh-CN": "北京", "en": "Beijing"]),
                caption: .localized(["zh-CN": "晴 · 体感 21°", "en": "Clear · Feels 21°"]),
                icon: FuyuViewIcon(name: "sun"),
                tone: "accent",
                trend: nil,
                progress: nil,
                actions: nil
            ),
            timeline: nil,
            actions: [refreshAction]
        )
        return WidgetCardFile(
            version: 1,
            key: sampleWeatherKey,
            pluginId: "@fuyu/weather",
            pluginName: zh ? "天气" : "Weather",
            cardId: "now",
            status: "active",
            locale: zh ? "zh-CN" : "en",
            updatedAtMs: Int64(Date().timeIntervalSince1970 * 1000.0),
            variants: MacosWidgetVariants(small: doc, medium: doc, large: doc)
        )
    }
}
