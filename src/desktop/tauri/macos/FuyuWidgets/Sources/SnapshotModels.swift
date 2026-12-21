import Foundation

struct WidgetIndexFile: Codable {
    let version: Int
    let updatedAtMs: Int64
    let cards: [WidgetIndexCard]
}

struct WidgetIndexCard: Codable, Hashable {
    let key: String
    let pluginId: String
    let pluginName: String
    let cardId: String
    let title: String
    let subtitle: String?
    let removed: Bool
    let updatedAtMs: Int64
}

struct WidgetCardFile: Codable {
    let version: Int
    let key: String
    let pluginId: String
    let pluginName: String
    let cardId: String
    let status: String
    let locale: String
    let updatedAtMs: Int64
    let variants: MacosWidgetVariants
}

struct MacosWidgetVariants: Codable {
    let small: FuyuViewDocument
    let medium: FuyuViewDocument
    let large: FuyuViewDocument
}

enum FuyuViewText: Codable, Hashable {
    case plain(String)
    case localized([String: String])

    init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        if let str = try? container.decode(String.self) {
            self = .plain(str)
        } else if let map = try? container.decode([String: String].self) {
            self = .localized(map)
        } else {
            self = .plain("")
        }
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        switch self {
        case .plain(let str):
            try container.encode(str)
        case .localized(let map):
            try container.encode(map)
        }
    }

    func resolved(preferredLocale: String = Locale.preferredLanguages.first ?? "zh-CN") -> String {
        switch self {
        case .plain(let str):
            return str
        case .localized(let map):
            if let exact = map[preferredLocale], !exact.isEmpty { return exact }
            if preferredLocale.lowercased().hasPrefix("zh"), let zh = map["zh-CN"], !zh.isEmpty { return zh }
            if let en = map["en"], !en.isEmpty { return en }
            if let zh = map["zh-CN"], !zh.isEmpty { return zh }
            return map.values.first(where: { !$0.isEmpty }) ?? ""
        }
    }
}

struct FuyuViewIcon: Codable, Hashable {
    let name: String?
    let emoji: String?
    let localPath: String?
    let url: String?

    init(name: String? = nil, emoji: String? = nil, localPath: String? = nil, url: String? = nil) {
        self.name = name
        self.emoji = emoji
        self.localPath = localPath
        self.url = url
    }

    init(from decoder: Decoder) throws {
        let single = try? decoder.singleValueContainer()
        if let str = try? single?.decode(String.self) {
            if str.hasPrefix("emoji:") {
                self.init(emoji: String(str.dropFirst(6)))
            } else {
                self.init(name: str)
            }
            return
        }
        let keyed = try decoder.container(keyedBy: CodingKeys.self)
        self.init(
            name: try keyed.decodeIfPresent(String.self, forKey: .name),
            emoji: try keyed.decodeIfPresent(String.self, forKey: .emoji),
            localPath: try keyed.decodeIfPresent(String.self, forKey: .localPath),
            url: try keyed.decodeIfPresent(String.self, forKey: .url)
        )
    }
}

struct FuyuActionDispatch: Codable, Hashable {
    let kind: String
    let command: String?
    let url: String?
}

struct FuyuViewAction: Codable, Hashable, Identifiable {
    let id: String
    let title: FuyuViewText
    let icon: FuyuViewIcon?
    let tone: String?
    let primary: Bool?
    let dispatch: FuyuActionDispatch
}

struct FuyuTrend: Codable, Hashable {
    let direction: String
    let label: FuyuViewText?
    let tone: String?
}

struct FuyuProgressValue: Codable, Hashable {
    let fraction: Double

    init(fraction: Double) {
        self.fraction = min(max(fraction, 0.0), 1.0)
    }

    init(from decoder: Decoder) throws {
        if let single = try? decoder.singleValueContainer(), let num = try? single.decode(Double.self) {
            self.init(fraction: num)
            return
        }
        struct Obj: Decodable {
            let value: Double
            let max: Double?
        }
        let obj = try Obj(from: decoder)
        let denom = (obj.max ?? 1.0) > 0 ? (obj.max ?? 1.0) : 1.0
        self.init(fraction: obj.value / denom)
    }
}

struct FuyuListItem: Codable, Hashable, Identifiable {
    let id: String
    let title: FuyuViewText
    let subtitle: FuyuViewText?
    let icon: FuyuViewIcon?
    let actions: [FuyuViewAction]?
}

struct FuyuListSection: Codable, Hashable {
    let id: String?
    let title: FuyuViewText?
    let items: [FuyuListItem]
}

struct FuyuControlItem: Codable, Hashable, Identifiable {
    let kind: String
    let id: String
    let label: FuyuViewText
    let icon: FuyuViewIcon?
    let tone: String?
    let value: Bool?
    let disabled: Bool?
    let action: FuyuViewAction
}

indirect enum FuyuViewBlock: Codable, Hashable {
    case metric(
        value: FuyuViewText,
        label: FuyuViewText,
        caption: FuyuViewText?,
        icon: FuyuViewIcon?,
        tone: String?,
        trend: FuyuTrend?,
        progress: FuyuProgressValue?,
        actions: [FuyuViewAction]?
    )
    case list(items: [FuyuListItem]?, sections: [FuyuListSection]?, actions: [FuyuViewAction]?)
    case controls(items: [FuyuControlItem], actions: [FuyuViewAction]?)
    case stack(direction: String, gap: String?, children: [FuyuViewBlock])
    case unknown

    private enum CodingKeys: String, CodingKey {
        case type, value, label, caption, icon, tone, trend, progress, actions, items, sections, direction, gap, children
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let type = (try? c.decode(String.self, forKey: .type)) ?? ""
        switch type {
        case "metric":
            self = .metric(
                value: (try? c.decode(FuyuViewText.self, forKey: .value)) ?? .plain("—"),
                label: (try? c.decode(FuyuViewText.self, forKey: .label)) ?? .plain(""),
                caption: try? c.decodeIfPresent(FuyuViewText.self, forKey: .caption),
                icon: try? c.decodeIfPresent(FuyuViewIcon.self, forKey: .icon),
                tone: try? c.decodeIfPresent(String.self, forKey: .tone),
                trend: try? c.decodeIfPresent(FuyuTrend.self, forKey: .trend),
                progress: try? c.decodeIfPresent(FuyuProgressValue.self, forKey: .progress),
                actions: try? c.decodeIfPresent([FuyuViewAction].self, forKey: .actions)
            )
        case "list":
            self = .list(
                items: try? c.decodeIfPresent([FuyuListItem].self, forKey: .items),
                sections: try? c.decodeIfPresent([FuyuListSection].self, forKey: .sections),
                actions: try? c.decodeIfPresent([FuyuViewAction].self, forKey: .actions)
            )
        case "controls":
            self = .controls(
                items: (try? c.decode([FuyuControlItem].self, forKey: .items)) ?? [],
                actions: try? c.decodeIfPresent([FuyuViewAction].self, forKey: .actions)
            )
        case "stack":
            self = .stack(
                direction: (try? c.decode(String.self, forKey: .direction)) ?? "vertical",
                gap: try? c.decodeIfPresent(String.self, forKey: .gap),
                children: (try? c.decode([FuyuViewBlock].self, forKey: .children)) ?? []
            )
        default:
            self = .unknown
        }
    }

    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .metric(let value, let label, let caption, let icon, let tone, let trend, let progress, let actions):
            try c.encode("metric", forKey: .type)
            try c.encode(value, forKey: .value)
            try c.encode(label, forKey: .label)
            try c.encodeIfPresent(caption, forKey: .caption)
            try c.encodeIfPresent(icon, forKey: .icon)
            try c.encodeIfPresent(tone, forKey: .tone)
            try c.encodeIfPresent(trend, forKey: .trend)
            try c.encodeIfPresent(progress, forKey: .progress)
            try c.encodeIfPresent(actions, forKey: .actions)
        case .list(let items, let sections, let actions):
            try c.encode("list", forKey: .type)
            try c.encodeIfPresent(items, forKey: .items)
            try c.encodeIfPresent(sections, forKey: .sections)
            try c.encodeIfPresent(actions, forKey: .actions)
        case .controls(let items, let actions):
            try c.encode("controls", forKey: .type)
            try c.encode(items, forKey: .items)
            try c.encodeIfPresent(actions, forKey: .actions)
        case .stack(let direction, nil, let children):
            try c.encode("stack", forKey: .type)
            try c.encode(direction, forKey: .direction)
            try c.encode(children, forKey: .children)
        case .stack(let direction, let gap?, let children):
            try c.encode("stack", forKey: .type)
            try c.encode(direction, forKey: .direction)
            try c.encode(gap, forKey: .gap)
            try c.encode(children, forKey: .children)
        case .unknown:
            try c.encode("unknown", forKey: .type)
        }
    }
}

struct FuyuTimelineTimestamp: Codable, Hashable {
    let date: Date

    init(date: Date) {
        self.date = date
    }

    init(from decoder: Decoder) throws {
        let single = try decoder.singleValueContainer()
        if let ms = try? single.decode(Double.self) {
            self.date = Date(timeIntervalSince1970: ms / 1000.0)
            return
        }
        if let str = try? single.decode(String.self) {
            let iso = ISO8601DateFormatter()
            iso.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
            if let d = iso.date(from: str) {
                self.date = d
                return
            }
            let plainIso = ISO8601DateFormatter()
            if let d = plainIso.date(from: str) {
                self.date = d
                return
            }
        }
        self.date = Date()
    }

    func encode(to encoder: Encoder) throws {
        var single = encoder.singleValueContainer()
        try single.encode(Int64(date.timeIntervalSince1970 * 1000.0))
    }
}

struct FuyuTimelineEntry: Codable, Hashable {
    let at: FuyuTimelineTimestamp
    let title: FuyuViewText?
    let subtitle: FuyuViewText?
    let block: FuyuViewBlock
}

struct FuyuViewDocument: Codable, Hashable {
    let protocolVersion: String
    let id: String?
    let title: FuyuViewText?
    let subtitle: FuyuViewText?
    let staleAfterMs: Int64?
    let block: FuyuViewBlock
    let timeline: [FuyuTimelineEntry]?
    let actions: [FuyuViewAction]?

    private enum CodingKeys: String, CodingKey {
        case protocolVersion = "protocol"
        case id, title, subtitle, staleAfterMs, block, timeline, actions
    }
}
