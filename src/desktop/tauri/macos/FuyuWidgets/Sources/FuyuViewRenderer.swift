import AppIntents
import AppKit
import SwiftUI
import WidgetKit

struct FuyuCardEntryView: View {
    let entry: FuyuCardTimelineEntry
    @Environment(\.widgetFamily) private var family

    private var activeDocument: FuyuViewDocument {
        if let overrideDoc = entry.overrideDocument {
            return overrideDoc
        }
        switch family {
        case .systemSmall:
            return entry.card.variants.small
        case .systemMedium:
            return entry.card.variants.medium
        default:
            return entry.card.variants.large
        }
    }

    var body: some View {
        if entry.card.status == "removed" {
            removedPlaceholder
        } else {
            VStack(alignment: .leading, spacing: 8) {
                headerRow
                FuyuBlockView(block: activeDocument.block, cardKey: entry.card.key)
                Spacer(minLength: 0)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
    }

    private var removedPlaceholder: some View {
        let zh = (Locale.preferredLanguages.first ?? "zh-CN").lowercased().hasPrefix("zh")
        return VStack(alignment: .leading, spacing: 6) {
            Label(entry.card.pluginName, systemImage: "puzzlepiece.extension")
                .font(.caption.weight(.semibold))
                .foregroundStyle(.secondary)
            Spacer(minLength: 0)
            Text(zh ? "已移除" : "Plugin removed")
                .font(.headline)
            Text(zh ? "该浮屿插件已卸载，右键可移除此小组件。" : "This Fuyu plugin was uninstalled.")
                .font(.caption2)
                .foregroundStyle(.secondary)
                .lineLimit(2)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private var headerRow: some View {
        let titleText = entry.frameTitle ?? activeDocument.title?.resolved() ?? entry.card.pluginName
        return HStack(spacing: 6) {
            Text(titleText)
                .font(.caption.weight(.semibold))
                .foregroundStyle(.secondary)
                .lineLimit(1)
            Spacer(minLength: 4)
            if let actions = activeDocument.actions?.prefix(2) {
                ForEach(Array(actions)) { action in
                    FuyuActionTriggerView(action: action, cardKey: entry.card.key, compact: true)
                }
            }
        }
    }
}

struct FuyuBlockView: View {
    let block: FuyuViewBlock
    let cardKey: String

    var body: some View {
        switch block {
        case .metric(let value, let label, let caption, let icon, let tone, let trend, let progress, let actions):
            VStack(alignment: .leading, spacing: 4) {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    if let icon {
                        FuyuIconView(icon: icon, tone: tone)
                            .font(.title3)
                    }
                    Text(value.resolved())
                        .font(.system(size: 26, weight: .bold, design: .rounded))
                        .foregroundStyle(FuyuTonePalette.color(for: tone))
                        .lineLimit(1)
                        .minimumScaleFactor(0.65)
                }
                HStack(spacing: 4) {
                    Text(label.resolved())
                        .font(.subheadline.weight(.medium))
                        .lineLimit(1)
                    if let trend {
                        Text(trendSymbol(trend.direction) + (trend.label.map { " " + $0.resolved() } ?? ""))
                            .font(.caption2.weight(.semibold))
                            .foregroundStyle(FuyuTonePalette.color(for: trend.tone))
                    }
                }
                if let caption {
                    Text(caption.resolved())
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                }
                if let progress {
                    ProgressView(value: progress.fraction)
                        .progressViewStyle(.linear)
                }
                if let actions, !actions.isEmpty {
                    HStack(spacing: 6) {
                        ForEach(actions.prefix(2)) { action in
                            FuyuActionTriggerView(action: action, cardKey: cardKey, compact: false)
                        }
                    }
                    .padding(.top, 2)
                }
            }

        case .list(let items, let sections, _):
            let rows = resolvedListItems(items: items, sections: sections)
            VStack(alignment: .leading, spacing: 5) {
                ForEach(rows) { item in
                    HStack(spacing: 6) {
                        if let icon = item.icon {
                            FuyuIconView(icon: icon, tone: nil)
                                .font(.caption)
                        }
                        VStack(alignment: .leading, spacing: 1) {
                            Text(item.title.resolved())
                                .font(.caption.weight(.medium))
                                .lineLimit(1)
                            if let subtitle = item.subtitle {
                                Text(subtitle.resolved())
                                    .font(.caption2)
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                            }
                        }
                        Spacer(minLength: 4)
                        if let firstAction = item.actions?.first {
                            FuyuActionTriggerView(action: firstAction, cardKey: cardKey, compact: true)
                        }
                    }
                }
            }

        case .controls(let items, _):
            HStack(spacing: 6) {
                ForEach(items) { ctrl in
                    if ctrl.kind == "toggle" {
                        let current = ctrl.value ?? false
                        Toggle(
                            isOn: current,
                            intent: FuyuWidgetActionIntent(cardKey: cardKey, actionId: ctrl.action.id, toggleValue: !current)
                        ) {
                            Text(ctrl.label.resolved())
                                .font(.caption.weight(.medium))
                                .lineLimit(1)
                        }
                        .toggleStyle(.button)
                        .disabled(ctrl.disabled == true)
                    } else if ctrl.kind == "button" {
                        Button(intent: FuyuWidgetActionIntent(cardKey: cardKey, actionId: ctrl.action.id)) {
                            HStack(spacing: 4) {
                                if let icon = ctrl.icon {
                                    FuyuIconView(icon: icon, tone: ctrl.tone)
                                }
                                Text(ctrl.label.resolved())
                                    .lineLimit(1)
                            }
                            .font(.caption.weight(.medium))
                        }
                        .buttonStyle(.bordered)
                        .disabled(ctrl.disabled == true)
                    }
                }
            }

        case .stack(let direction, _, let children):
            if direction == "horizontal" {
                HStack(alignment: .top, spacing: 8) {
                    ForEach(Array(children.enumerated()), id: \.offset) { _, child in
                        FuyuBlockView(block: child, cardKey: cardKey)
                    }
                }
            } else {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(Array(children.enumerated()), id: \.offset) { _, child in
                        FuyuBlockView(block: child, cardKey: cardKey)
                    }
                }
            }

        case .unknown:
            EmptyView()
        }
    }

    private func resolvedListItems(items: [FuyuListItem]?, sections: [FuyuListSection]?) -> [FuyuListItem] {
        if let sections, !sections.isEmpty {
            return sections.flatMap { $0.items }
        }
        return items ?? []
    }

    private func trendSymbol(_ direction: String) -> String {
        switch direction {
        case "up": return "↑"
        case "down": return "↓"
        default: return "→"
        }
    }
}

struct FuyuActionTriggerView: View {
    let action: FuyuViewAction
    let cardKey: String
    let compact: Bool

    var body: some View {
        if action.dispatch.kind == "openUrl",
           let raw = action.dispatch.url,
           let url = URL(string: raw),
           let scheme = url.scheme?.lowercased(),
           scheme == "https" || scheme == "http"
        {
            Link(destination: url) {
                labelContent
            }
            .font(.caption2.weight(.semibold))
        } else {
            Button(intent: FuyuWidgetActionIntent(cardKey: cardKey, actionId: action.id)) {
                labelContent
            }
            .buttonStyle(.plain)
            .font(.caption2.weight(.semibold))
            .foregroundStyle(.tint)
        }
    }

    @ViewBuilder
    private var labelContent: some View {
        HStack(spacing: 3) {
            if let icon = action.icon {
                FuyuIconView(icon: icon, tone: action.tone)
            }
            if !compact || action.icon == nil {
                Text(action.title.resolved())
                    .lineLimit(1)
            }
        }
        .padding(.horizontal, 6)
        .padding(.vertical, 2)
        .background(.quaternary, in: Capsule())
    }
}

struct FuyuIconView: View {
    let icon: FuyuViewIcon
    let tone: String?

    var body: some View {
        if let emoji = icon.emoji, !emoji.isEmpty {
            Text(emoji)
        } else if let localPath = icon.localPath, let nsImage = SharedWidgetStore.loadPrescaledImage(relativePath: localPath) {
            Image(nsImage: nsImage)
                .resizable()
                .scaledToFit()
                .frame(width: 20, height: 20)
        } else if let name = icon.name {
            Image(systemName: sfSymbolName(for: name))
                .foregroundStyle(FuyuTonePalette.color(for: tone))
        }
    }

    private func sfSymbolName(for name: String) -> String {
        switch name {
        case "sun": return "sun.max.fill"
        case "cloud-sun": return "cloud.sun.fill"
        case "cloud": return "cloud.fill"
        case "cloud-fog": return "cloud.fog.fill"
        case "cloud-rain": return "cloud.rain.fill"
        case "snowflake": return "snowflake"
        case "cloud-lightning": return "cloud.bolt.rain.fill"
        case "refresh-cw", "rotate-cw": return "arrow.clockwise"
        case "check", "check-circle": return "checkmark.circle.fill"
        case "bell": return "bell.fill"
        default: return "sparkles"
        }
    }
}

enum FuyuTonePalette {
    static func color(for tone: String?) -> Color {
        switch tone {
        case "accent", "info": return .accentColor
        case "success": return .green
        case "warning": return .orange
        case "danger": return .red
        default: return .primary
        }
    }
}
