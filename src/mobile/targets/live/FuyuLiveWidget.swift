import ActivityKit
import SwiftUI
import WidgetKit

struct ResolvedLive {
  let payload: LiveDecodedPayload?
  let stale: Bool
}

@available(iOS 16.2, *)
private func resolvePayload(desktopId: String, state: FuyuLiveAttributes.ContentState) -> ResolvedLive {
  if let envelope = state.e,
    let store = LiveKeyStore(),
    let found = store.key(for: envelope.d),
    let decoded = LiveCipher.open(envelope, key: found.key, deviceId: found.deviceId)
  {
    return ResolvedLive(payload: decoded, stale: LiveCipher.isStale(decoded))
  }
  if let local = state.local {
    return ResolvedLive(payload: LiveCipher.fromLocal(local), stale: false)
  }
  return ResolvedLive(payload: nil, stale: false)
}

private func isWaiting(_ state: String) -> Bool {
  state == "waiting" || state == "question" || state == "yourTurn"
}

private func isEnded(_ state: String) -> Bool {
  state == "done" || state == "error"
}

private func symbolName(_ state: String) -> String {
  switch state {
  case "done": return "checkmark.circle.fill"
  case "error": return "xmark.circle.fill"
  case "waiting", "question", "yourTurn": return "exclamationmark.circle.fill"
  default: return "sparkles"
  }
}

private func tintColor(_ state: String) -> Color {
  switch state {
  case "waiting", "question", "yourTurn": return .orange
  case "done": return .green
  case "error": return .red
  default: return .cyan
  }
}

@available(iOS 16.2, *)
struct FuyuLiveLockView: View {
  let desktopId: String
  let payload: LiveDecodedPayload?
  let stale: Bool

  var body: some View {
    let zh = LiveText.isChinese()
    let currentState = payload?.state ?? "working"
    let startDate = Date(timeIntervalSince1970: (payload?.startedAt ?? Date().timeIntervalSince1970 * 1000) / 1000)
    VStack(alignment: .leading, spacing: 6) {
      HStack(spacing: 6) {
        Image(systemName: symbolName(currentState))
          .foregroundStyle(tintColor(currentState))
        Text(payload.map { "\(LiveText.appName(zh: zh)) · \($0.computer)" } ?? LiveText.appName(zh: zh))
          .font(.caption.weight(.semibold))
          .foregroundStyle(.secondary)
          .lineLimit(1)
        Spacer(minLength: 8)
        if !isEnded(currentState) && payload != nil {
          Text(timerInterval: startDate...Date.distantFuture, countsDown: false)
            .font(.caption.monospacedDigit().weight(.semibold))
            .foregroundStyle(isWaiting(currentState) ? .orange : .primary)
            .frame(maxWidth: 64, alignment: .trailing)
        }
      }
      HStack(alignment: .firstTextBaseline, spacing: 8) {
        Text(payload.map { LiveText.statusLine($0, zh: zh) } ?? LiveText.fallbackBody(zh: zh))
          .font(.subheadline.weight(.semibold))
          .lineLimit(2)
        Spacer(minLength: 4)
        if isWaiting(currentState) {
          Text(LiveText.actionHint(zh: zh))
            .font(.caption.weight(.semibold))
            .padding(.horizontal, 10)
            .padding(.vertical, 4)
            .background(Color.orange.opacity(0.2))
            .foregroundStyle(.orange)
            .clipShape(Capsule())
        }
      }
      if let title = payload?.title, !title.isEmpty {
        Text(title)
          .font(.caption)
          .foregroundStyle(.secondary)
          .lineLimit(1)
      }
      if let count = payload?.count, let more = LiveText.moreRunning(count, zh: zh) {
        Text(more)
          .font(.caption2)
          .foregroundStyle(.secondary)
          .lineLimit(1)
      }
      if stale {
        Text(LiveText.staleHint(zh: zh))
          .font(.caption2.weight(.semibold))
          .foregroundStyle(.secondary)
          .lineLimit(1)
      }
    }
    .opacity(stale ? 0.6 : 1)
    .padding(.horizontal, 16)
    .padding(.vertical, 12)
    .widgetURL(LiveText.deepLink(desktopId: desktopId, open: payload?.open))
  }
}

@available(iOS 16.2, *)
struct FuyuLiveActivityWidget: Widget {
  var body: some WidgetConfiguration {
    ActivityConfiguration(for: FuyuLiveAttributes.self) { context in
      let resolved = resolvePayload(desktopId: context.attributes.d, state: context.state)
      FuyuLiveLockView(desktopId: context.attributes.d, payload: resolved.payload, stale: resolved.stale)
    } dynamicIsland: { context in
      let resolved = resolvePayload(desktopId: context.attributes.d, state: context.state)
      let payload = resolved.payload
      let stale = resolved.stale
      let zh = LiveText.isChinese()
      let currentState = payload?.state ?? "working"
      let startDate = Date(timeIntervalSince1970: (payload?.startedAt ?? Date().timeIntervalSince1970 * 1000) / 1000)
      let url = LiveText.deepLink(desktopId: context.attributes.d, open: payload?.open)
      return DynamicIsland {
        DynamicIslandExpandedRegion(.leading) {
          HStack(spacing: 6) {
            Image(systemName: symbolName(currentState))
              .foregroundStyle(tintColor(currentState))
            Text(payload?.agent ?? LiveText.appName(zh: zh))
              .font(.caption.weight(.semibold))
              .lineLimit(1)
          }
        }
        DynamicIslandExpandedRegion(.trailing) {
          if !isEnded(currentState) && payload != nil {
            Text(timerInterval: startDate...Date.distantFuture, countsDown: false)
              .font(.caption.monospacedDigit().weight(.semibold))
              .frame(maxWidth: 64, alignment: .trailing)
          } else {
            Text(LiveText.compactBadge(currentState, zh: zh))
              .font(.caption.weight(.semibold))
              .foregroundStyle(tintColor(currentState))
          }
        }
        DynamicIslandExpandedRegion(.bottom) {
          VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 8) {
              Text(payload.map { "\($0.computer) · \(LiveText.statusLine($0, zh: zh))" } ?? LiveText.fallbackBody(zh: zh))
                .font(.caption)
                .lineLimit(2)
              Spacer(minLength: 4)
              if isWaiting(currentState) {
                Text(LiveText.actionHint(zh: zh))
                  .font(.caption2.weight(.semibold))
                  .padding(.horizontal, 8)
                  .padding(.vertical, 3)
                  .background(Color.orange.opacity(0.22))
                  .foregroundStyle(.orange)
                  .clipShape(Capsule())
              }
            }
            if let title = payload?.title, !title.isEmpty {
              Text(title)
                .font(.caption2)
                .foregroundStyle(.secondary)
                .lineLimit(1)
            }
            if let count = payload?.count, let more = LiveText.moreRunning(count, zh: zh) {
              Text(more)
                .font(.caption2)
                .foregroundStyle(.secondary)
                .lineLimit(1)
            }
            if stale {
              Text(LiveText.staleHint(zh: zh))
                .font(.caption2.weight(.semibold))
                .foregroundStyle(.secondary)
                .lineLimit(1)
            }
          }
          .opacity(stale ? 0.6 : 1)
        }
      } compactLeading: {
        Image(systemName: symbolName(currentState))
          .foregroundStyle(tintColor(currentState))
      } compactTrailing: {
        if isWaiting(currentState) {
          HStack(spacing: 3) {
            Circle().fill(Color.orange).frame(width: 6, height: 6)
            Text(LiveText.compactBadge(currentState, zh: zh))
              .font(.caption2.weight(.semibold))
          }
        } else if isEnded(currentState) {
          Text(LiveText.compactBadge(currentState, zh: zh))
            .font(.caption2.weight(.semibold))
            .foregroundStyle(tintColor(currentState))
        } else if payload != nil {
          Text(timerInterval: startDate...Date.distantFuture, countsDown: false)
            .font(.caption2.monospacedDigit())
            .frame(maxWidth: 44, alignment: .trailing)
        } else {
          Image(systemName: "circle.dotted")
        }
      } minimal: {
        Image(systemName: symbolName(currentState))
          .foregroundStyle(tintColor(currentState))
      }
      .widgetURL(url)
    }
  }
}

@main
struct FuyuLiveWidgetBundle: WidgetBundle {
  var body: some Widget {
    if #available(iOS 16.2, *) {
      FuyuLiveActivityWidget()
    }
  }
}
