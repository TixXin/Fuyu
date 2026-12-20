package expo.modules.fuyupush

import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress

internal object FuyuWakeLan {
  data class Target(val mac: String, val broadcast: String, val port: Int = 9)
  data class Result(val sent: Int, val failed: Int)

  fun parseMac(raw: String): ByteArray? {
    val trimmed = raw.trim().uppercase()
    val sep = if (trimmed.contains('-')) '-' else ':'
    val parts = trimmed.split(sep)
    if (parts.size != 6) return null
    val bytes = ByteArray(6)
    for (i in 0 until 6) {
      if (parts[i].length != 2) return null
      val value = parts[i].toIntOrNull(16) ?: return null
      bytes[i] = value.toByte()
    }
    if (bytes.all { it == 0.toByte() } || bytes.all { it == 0xFF.toByte() }) return null
    return bytes
  }

  fun isAllowedBroadcast(host: String): Boolean {
    val parts = host.trim().split('.')
    if (parts.size != 4) return false
    val octets = parts.map { it.toIntOrNull() ?: return false }
    if (octets.any { it < 0 || it > 255 }) return false
    if (octets == listOf(255, 255, 255, 255)) return true
    if (octets[0] == 10) return true
    if (octets[0] == 172 && octets[1] in 16..31) return true
    if (octets[0] == 192 && octets[1] == 168) return true
    return false
  }

  fun buildMagicPacket(mac: String): ByteArray? {
    val bytes = parseMac(mac) ?: return null
    val packet = ByteArray(102)
    for (i in 0 until 6) packet[i] = 0xFF.toByte()
    for (i in 0 until 16) {
      System.arraycopy(bytes, 0, packet, 6 + i * 6, 6)
    }
    return packet
  }

  fun send(targets: List<Target>): Result {
    var sent = 0
    var failed = 0
    for (target in targets.take(8)) {
      val port = if (target.port in 1..65535) target.port else 9
      val packet = if (isAllowedBroadcast(target.broadcast)) buildMagicPacket(target.mac) else null
      if (packet == null) {
        failed += 1
        continue
      }
      val ok = runCatching {
        DatagramSocket().use { socket ->
          socket.broadcast = true
          val address = InetAddress.getByName(target.broadcast)
          socket.send(DatagramPacket(packet, packet.size, address, port))
        }
      }.isSuccess
      if (ok) sent += 1 else failed += 1
    }
    return Result(sent, failed)
  }
}
