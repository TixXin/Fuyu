import Foundation
#if canImport(ActivityKit) && os(iOS)
import ActivityKit
#endif

public struct LiveEnvelopeData: Codable, Hashable {
  public let v: Int
  public let d: String
  public let n: String
  public let c: String

  public init(v: Int, d: String, n: String, c: String) {
    self.v = v
    self.d = d
    self.n = n
    self.c = c
  }
}

public struct LiveLocalState: Codable, Hashable {
  public let ts: Double
  public let state: String
  public let agent: String
  public let category: String
  public let count: Int
  public let startedAt: Double
  public let computer: String
  public let title: String?
  public let screen: String?
  public let provider: String?
  public let sessionId: String?
  public let approvalId: String?

  public init(
    ts: Double,
    state: String,
    agent: String,
    category: String,
    count: Int,
    startedAt: Double,
    computer: String,
    title: String?,
    screen: String?,
    provider: String?,
    sessionId: String?,
    approvalId: String?
  ) {
    self.ts = ts
    self.state = state
    self.agent = agent
    self.category = category
    self.count = count
    self.startedAt = startedAt
    self.computer = computer
    self.title = title
    self.screen = screen
    self.provider = provider
    self.sessionId = sessionId
    self.approvalId = approvalId
  }
}

#if canImport(ActivityKit) && os(iOS)
@available(iOS 16.1, *)
public struct FuyuLiveAttributes: ActivityAttributes {
  public struct ContentState: Codable, Hashable {
    public var e: LiveEnvelopeData?
    public var local: LiveLocalState?

    public init(e: LiveEnvelopeData? = nil, local: LiveLocalState? = nil) {
      self.e = e
      self.local = local
    }
  }

  public var d: String

  public init(d: String) {
    self.d = d
  }
}
#endif
