import AppIntents
import Foundation
import WidgetKit

struct FuyuCardEntity: AppEntity, Identifiable, Hashable {
    static var typeDisplayRepresentation: TypeDisplayRepresentation {
        TypeDisplayRepresentation(name: "浮屿卡片")
    }

    static var defaultQuery = FuyuCardEntityQuery()

    let id: String
    let title: String
    let subtitle: String?

    var displayRepresentation: DisplayRepresentation {
        if let subtitle, !subtitle.isEmpty {
            return DisplayRepresentation(title: "\(title)", subtitle: "\(subtitle)")
        }
        return DisplayRepresentation(title: "\(title)")
    }
}

struct FuyuCardEntityQuery: EntityQuery {
    private func formatEntityTitle(pluginId: String, pluginName: String, title: String) -> String {
        if pluginId.hasPrefix("@") && !pluginId.hasPrefix("@fuyu/") {
            return "\(pluginName) (\(pluginId)) · \(title)"
        }
        return "\(pluginName) · \(title)"
    }

    func entities(for identifiers: [FuyuCardEntity.ID]) async throws -> [FuyuCardEntity] {
        let indexByKey = Dictionary(uniqueKeysWithValues: SharedWidgetStore.loadIndexCards().map { ($0.key, $0) })
        return identifiers.map { id in
            if let item = indexByKey[id] {
                return FuyuCardEntity(
                    id: item.key,
                    title: formatEntityTitle(pluginId: item.pluginId, pluginName: item.pluginName, title: item.title),
                    subtitle: item.removed ? "已移除" : item.subtitle
                )
            }
            if id == SharedWidgetStore.sampleWeatherKey {
                return sampleEntity()
            }
            if let card = SharedWidgetStore.loadCard(key: id) {
                let docTitle = card.variants.small.title?.resolved() ?? card.pluginName
                return FuyuCardEntity(
                    id: card.key,
                    title: formatEntityTitle(pluginId: card.pluginId, pluginName: card.pluginName, title: docTitle),
                    subtitle: card.status == "removed" ? "已移除" : card.variants.small.subtitle?.resolved()
                )
            }
            return FuyuCardEntity(id: id, title: "浮屿卡片", subtitle: "已移除")
        }
    }

    func suggestedEntities() async throws -> [FuyuCardEntity] {
        let active = SharedWidgetStore.loadIndexCards().filter { !$0.removed }
        if active.isEmpty {
            return [sampleEntity()]
        }
        return active.map { item in
            FuyuCardEntity(
                id: item.key,
                title: formatEntityTitle(pluginId: item.pluginId, pluginName: item.pluginName, title: item.title),
                subtitle: item.subtitle
            )
        }
    }

    func defaultResult() async -> FuyuCardEntity? {
        let active = SharedWidgetStore.loadIndexCards().filter { !$0.removed }
        if let first = active.first {
            return FuyuCardEntity(
                id: first.key,
                title: formatEntityTitle(pluginId: first.pluginId, pluginName: first.pluginName, title: first.title),
                subtitle: first.subtitle
            )
        }
        return sampleEntity()
    }

    private func sampleEntity() -> FuyuCardEntity {
        let zh = (Locale.preferredLanguages.first ?? "zh-CN").lowercased().hasPrefix("zh")
        return FuyuCardEntity(
            id: SharedWidgetStore.sampleWeatherKey,
            title: zh ? "天气 · 北京 22°" : "Weather · Beijing 22°",
            subtitle: zh ? "示例天气卡片" : "Sample weather card"
        )
    }
}

struct SelectFuyuCardIntent: WidgetConfigurationIntent {
    static var title: LocalizedStringResource = "选择浮屿卡片"
    static var description = IntentDescription("选择要显示在桌面上的浮屿插件卡片。")

    @Parameter(title: "卡片")
    var card: FuyuCardEntity?
}

struct FuyuWidgetActionIntent: AppIntent {
    static var title: LocalizedStringResource = "执行浮屿小组件动作"
    static var isDiscoverable: Bool = false

    @Parameter(title: "Card Key")
    var cardKey: String

    @Parameter(title: "Action ID")
    var actionId: String

    @Parameter(title: "Has Toggle")
    var hasToggle: Bool

    @Parameter(title: "Toggle Value")
    var toggleValue: Bool

    init() {
        self.cardKey = ""
        self.actionId = ""
        self.hasToggle = false
        self.toggleValue = false
    }

    init(cardKey: String, actionId: String, toggleValue: Bool? = nil) {
        self.cardKey = cardKey
        self.actionId = actionId
        self.hasToggle = toggleValue != nil
        self.toggleValue = toggleValue ?? false
    }

    func perform() async throws -> some IntentResult {
        SharedWidgetStore.dispatchAction(
            cardKey: cardKey,
            actionId: actionId,
            toggleValue: hasToggle ? toggleValue : nil
        )
        return .result()
    }
}
