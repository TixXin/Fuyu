package expo.modules.fuyupush

import java.io.IOException
import okhttp3.Interceptor
import okhttp3.Response

internal object LocalCleartextPolicy {
  fun isAllowedHost(rawHost: String): Boolean {
    val host = rawHost.trim().lowercase().removePrefix("[").removeSuffix("]").removeSuffix(".")
    if (host.isEmpty()) return false
    if (host == "localhost" || host.endsWith(".local")) return true
    parseIpv4(host)?.let { return isLocalIpv4(it) }
    if (host.contains(':')) return isLocalIpv6(host)
    return false
  }

  private fun parseIpv4(host: String): IntArray? {
    val parts = host.split('.')
    if (parts.size != 4) return null
    val out = IntArray(4)
    for (i in 0 until 4) {
      val part = parts[i]
      if (part.isEmpty() || part.length > 3) return null
      if (part.length > 1 && part[0] == '0') return null
      if (!part.all { it in '0'..'9' }) return null
      val value = part.toIntOrNull() ?: return null
      if (value !in 0..255) return null
      out[i] = value
    }
    return out
  }

  private fun isLocalIpv4(ip: IntArray): Boolean {
    val a = ip[0]
    val b = ip[1]
    if (a == 127) return true
    if (a == 10) return true
    if (a == 192 && b == 168) return true
    if (a == 172 && b in 16..31) return true
    if (a == 169 && b == 254) return true
    if (a == 100 && b in 64..127) return true
    return false
  }

  private fun isLocalIpv6(raw: String): Boolean {
    val host = raw.substringBefore('%')
    if (host == "::1" || host == "0:0:0:0:0:0:0:1") return true
    if (host.startsWith("::ffff:")) {
      val mapped = host.removePrefix("::ffff:")
      parseIpv4(mapped)?.let { return isLocalIpv4(it) }
      val hex = mapped.split(':')
      if (hex.size == 2) {
        val hi = hex[0].toIntOrNull(16) ?: return false
        val lo = hex[1].toIntOrNull(16) ?: return false
        if (hi in 0..0xffff && lo in 0..0xffff) {
          return isLocalIpv4(intArrayOf((hi shr 8) and 0xff, hi and 0xff, (lo shr 8) and 0xff, lo and 0xff))
        }
      }
      return false
    }
    val first = host.substringBefore(':')
    if (first.isEmpty() || first.length > 4) return false
    val head = first.toIntOrNull(16) ?: return false
    if ((head and 0xfe00) == 0xfc00) return true
    if ((head and 0xffc0) == 0xfe80) return true
    return false
  }
}

internal class LocalCleartextInterceptor : Interceptor {
  override fun intercept(chain: Interceptor.Chain): Response {
    val request = chain.request()
    if (request.url.scheme.equals("http", ignoreCase = true) && !LocalCleartextPolicy.isAllowedHost(request.url.host)) {
      throw IOException("Cleartext traffic is only permitted for local network hosts")
    }
    return chain.proceed(request)
  }
}
