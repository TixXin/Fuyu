import ExpoModulesCore
import Foundation

public class FuyuDiscoveryModule: Module {
  private var browser: NetServiceBrowser?
  private var watcher: ServiceWatcher?

  public func definition() -> ModuleDefinition {
    Name("FuyuDiscovery")

    Events("onFound", "onLost")

    Function("start") { (type: String) in
      DispatchQueue.main.async { self.begin(type) }
    }

    Function("stop") {
      DispatchQueue.main.async { self.end() }
    }

    OnDestroy {
      DispatchQueue.main.async { self.end() }
    }
  }

  private func begin(_ type: String) {
    end()
    let watcher = ServiceWatcher(
      found: { [weak self] body in self?.sendEvent("onFound", body) },
      lost: { [weak self] name in self?.sendEvent("onLost", ["name": name]) }
    )
    let browser = NetServiceBrowser()
    browser.delegate = watcher
    browser.searchForServices(ofType: type.hasSuffix(".") ? type : type + ".", inDomain: "local.")
    self.browser = browser
    self.watcher = watcher
  }

  private func end() {
    browser?.stop()
    watcher?.stopAll()
    browser = nil
    watcher = nil
  }
}

final class ServiceWatcher: NSObject, NetServiceBrowserDelegate, NetServiceDelegate {
  private let found: ([String: Any]) -> Void
  private let lost: (String) -> Void
  private var services: [NetService] = []

  init(found: @escaping ([String: Any]) -> Void, lost: @escaping (String) -> Void) {
    self.found = found
    self.lost = lost
  }

  func netServiceBrowser(_ browser: NetServiceBrowser, didFind service: NetService, moreComing: Bool) {
    service.delegate = self
    services.append(service)
    service.resolve(withTimeout: 8)
    service.startMonitoring()
  }

  func netServiceBrowser(_ browser: NetServiceBrowser, didRemove service: NetService, moreComing: Bool) {
    services.removeAll { $0.name == service.name && $0.type == service.type }
    service.stop()
    lost(service.name)
  }

  func netServiceDidResolveAddress(_ sender: NetService) {
    report(sender, txt: sender.txtRecordData())
  }

  func netService(_ sender: NetService, didUpdateTXTRecord data: Data) {
    report(sender, txt: data)
  }

  func netService(_ sender: NetService, didNotResolve errorDict: [String: NSNumber]) {
    services.removeAll { $0 === sender }
  }

  func stopAll() {
    for service in services {
      service.stopMonitoring()
      service.stop()
    }
    services.removeAll()
  }

  private func report(_ service: NetService, txt data: Data?) {
    let addresses = (service.addresses ?? []).compactMap(ipv4)
    guard service.port > 0, !addresses.isEmpty else { return }
    var txt: [String: String] = [:]
    if let data = data {
      for (key, value) in NetService.dictionary(fromTXTRecord: data) {
        txt[key] = String(data: value, encoding: .utf8) ?? ""
      }
    }
    found(["name": service.name, "port": service.port, "addresses": addresses, "txt": txt])
  }
}

private func ipv4(_ data: Data) -> String? {
  data.withUnsafeBytes { raw -> String? in
    guard raw.count >= MemoryLayout<sockaddr_in>.size, raw.load(fromByteOffset: 1, as: UInt8.self) == UInt8(AF_INET) else { return nil }
    var address = in_addr(s_addr: raw.loadUnaligned(fromByteOffset: 4, as: UInt32.self))
    var buffer = [CChar](repeating: 0, count: Int(INET_ADDRSTRLEN))
    guard inet_ntop(AF_INET, &address, &buffer, socklen_t(INET_ADDRSTRLEN)) != nil else { return nil }
    return String(cString: buffer)
  }
}
