import AppIntents
import SwiftUI
import WidgetKit

struct FuyuCardTimelineEntry: TimelineEntry {
    let date: Date
    let card: WidgetCardFile
    let overrideDocument: FuyuViewDocument?
    let frameTitle: String?
}

struct FuyuCardTimelineProvider: AppIntentTimelineProvider {
    func placeholder(in context: Context) -> FuyuCardTimelineEntry {
        FuyuCardTimelineEntry(
            date: Date(),
            card: SharedWidgetStore.makeSampleWeatherCard(),
            overrideDocument: nil,
            frameTitle: nil
        )
    }

    func snapshot(for configuration: SelectFuyuCardIntent, in context: Context) async -> FuyuCardTimelineEntry {
        let card = resolveCard(for: configuration)
        return FuyuCardTimelineEntry(date: Date(), card: card, overrideDocument: nil, frameTitle: nil)
    }

    func timeline(for configuration: SelectFuyuCardIntent, in context: Context) async -> Timeline<FuyuCardTimelineEntry> {
        let now = Date()
        let card = resolveCard(for: configuration)
        var entries: [FuyuCardTimelineEntry] = [
            FuyuCardTimelineEntry(date: now, card: card, overrideDocument: nil, frameTitle: nil)
        ]

        let baseDoc = document(for: context.family, in: card)
        if card.status != "removed", let frames = baseDoc.timeline, !frames.isEmpty {
            let futureFrames = frames
                .filter { $0.at.date > now }
                .sorted { $0.at.date < $1.at.date }
            for frame in futureFrames {
                let frameDoc = FuyuViewDocument(
                    protocolVersion: baseDoc.protocolVersion,
                    id: baseDoc.id,
                    title: frame.title ?? baseDoc.title,
                    subtitle: frame.subtitle ?? baseDoc.subtitle,
                    staleAfterMs: baseDoc.staleAfterMs,
                    block: frame.block,
                    timeline: nil,
                    actions: baseDoc.actions
                )
                entries.append(
                    FuyuCardTimelineEntry(
                        date: frame.at.date,
                        card: card,
                        overrideDocument: frameDoc,
                        frameTitle: frame.title?.resolved()
                    )
                )
            }
        }

        let staleSeconds = TimeInterval(max(baseDoc.staleAfterMs ?? 1_800_000, 300_000)) / 1000.0
        let lastDate = entries.last?.date ?? now
        let nextReload = max(now.addingTimeInterval(staleSeconds), lastDate.addingTimeInterval(900))
        return Timeline(entries: entries, policy: .after(nextReload))
    }

    private func resolveCard(for configuration: SelectFuyuCardIntent) -> WidgetCardFile {
        if let selectedId = configuration.card?.id {
            if let found = SharedWidgetStore.loadCard(key: selectedId) {
                return found
            }
            let zh = (Locale.preferredLanguages.first ?? "zh-CN").lowercased().hasPrefix("zh")
            let removedDoc = SharedWidgetStore.makeSampleWeatherCard().variants.small
            return WidgetCardFile(
                version: 1,
                key: selectedId,
                pluginId: selectedId,
                pluginName: configuration.card?.title ?? (zh ? "浮屿卡片" : "Fuyu Card"),
                cardId: "default",
                status: "removed",
                locale: zh ? "zh-CN" : "en",
                updatedAtMs: Int64(Date().timeIntervalSince1970 * 1000.0),
                variants: MacosWidgetVariants(small: removedDoc, medium: removedDoc, large: removedDoc)
            )
        }
        return SharedWidgetStore.loadFirstAvailableCard()
    }

    private func document(for family: WidgetFamily, in card: WidgetCardFile) -> FuyuViewDocument {
        switch family {
        case .systemSmall:
            return card.variants.small
        case .systemMedium:
            return card.variants.medium
        default:
            return card.variants.large
        }
    }
}

struct FuyuCardWidget: Widget {
    let kind: String = "FuyuCardWidget"

    var body: some WidgetConfiguration {
        AppIntentConfiguration(kind: kind, intent: SelectFuyuCardIntent.self, provider: FuyuCardTimelineProvider()) { entry in
            FuyuCardEntryView(entry: entry)
                .containerBackground(.fill.tertiary, for: .widget)
        }
        .configurationDisplayName("浮屿卡片")
        .description("显示浮屿插件发布的实时卡片（如天气、待办与状态），支持点击刷新。")
        .supportedFamilies([.systemSmall, .systemMedium, .systemLarge])
    }
}

@main
struct FuyuWidgetsExtensionBundle: WidgetBundle {
    var body: some Widget {
        FuyuCardWidget()
    }
}
