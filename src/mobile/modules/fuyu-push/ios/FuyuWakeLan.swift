import Darwin
import Foundation

enum FuyuWakeLan {
  struct Target {
    let mac: String
    let broadcast: String
    let port: UInt16
  }

  static func parseMac(_ raw: String) -> [UInt8]? {
    let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
    let separator: Character = trimmed.contains("-") ? "-" : ":"
    let parts = trimmed.split(separator: separator, omittingEmptySubsequences: false)
    guard parts.count == 6 else { return nil }
    var bytes: [UInt8] = []
    bytes.reserveCapacity(6)
    for part in parts {
      guard part.count == 2, let byte = UInt8(part, radix: 16) else { return nil }
      bytes.append(byte)
    }
    if bytes.allSatisfy({ $0 == 0x00 }) || bytes.allSatisfy({ $0 == 0xFF }) { return nil }
    return bytes
  }

  static func isAllowedBroadcast(_ host: String) -> Bool {
    let parts = host.split(separator: ".", omittingEmptySubsequences: false)
    guard parts.count == 4 else { return false }
    var octets: [Int] = []
    for part in parts {
      guard let value = Int(part), value >= 0 && value <= 255 else { return false }
      octets.append(value)
    }
    if octets == [255, 255, 255, 255] { return true }
    if octets[0] == 10 { return true }
    if octets[0] == 172 && octets[1] >= 16 && octets[1] <= 31 { return true }
    if octets[0] == 192 && octets[1] == 168 { return true }
    return false
  }

  static func buildMagicPacket(_ mac: String) -> [UInt8]? {
    guard let bytes = parseMac(mac) else { return nil }
    var packet = [UInt8](repeating: 0xFF, count: 6)
    packet.reserveCapacity(102)
    for _ in 0..<16 {
      packet.append(contentsOf: bytes)
    }
    return packet
  }

  static func send(_ targets: [Target]) -> (sent: Int, failed: Int) {
    var sent = 0
    var failed = 0
    for target in targets {
      guard isAllowedBroadcast(target.broadcast),
        let packet = buildMagicPacket(target.mac)
      else {
        failed += 1
        continue
      }
      if sendDatagram(packet, host: target.broadcast, port: target.port) {
        sent += 1
      } else {
        failed += 1
      }
    }
    return (sent, failed)
  }

  private static func sendDatagram(_ packet: [UInt8], host: String, port: UInt16) -> Bool {
    let fd = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP)
    guard fd >= 0 else { return false }
    defer { close(fd) }

    var enable: Int32 = 1
    guard setsockopt(fd, SOL_SOCKET, SO_BROADCAST, &enable, socklen_t(MemoryLayout<Int32>.size)) == 0 else {
      return false
    }

    var addr = sockaddr_in()
    addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
    addr.sin_family = sa_family_t(AF_INET)
    addr.sin_port = port.bigEndian
    guard inet_pton(AF_INET, host, &addr.sin_addr) == 1 else {
      return false
    }

    let written = packet.withUnsafeBytes { rawBuffer -> ssize_t in
      withUnsafePointer(to: &addr) { ptr in
        ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sockPtr in
          sendto(fd, rawBuffer.baseAddress, rawBuffer.count, 0, sockPtr, socklen_t(MemoryLayout<sockaddr_in>.size))
        }
      }
    }
    return written == packet.count
  }
}
