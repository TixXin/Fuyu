package expo.modules.fuyupush

import android.util.Base64
import org.json.JSONObject
import javax.crypto.Cipher
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

internal data class PushEnvelope(val version: Int, val desktopId: String, val nonce: String, val cipher: String) {
  companion object {
    fun parse(raw: String): PushEnvelope? = runCatching {
      val json = JSONObject(raw)
      PushEnvelope(json.getInt("v"), json.getString("d"), json.getString("n"), json.getString("c"))
    }.getOrNull()
  }
}

internal data class PushSeen(val id: String, val at: Long)

internal enum class PushVerdict { FRESH, STALE, REPLAY }

internal object PushCipher {
  private const val VERSION = 1
  private const val MAX_AGE_MS = 24L * 60 * 60 * 1000
  private const val LIVE_MAX_AGE_MS = 30L * 60 * 1000
  private const val MAX_SKEW_MS = 10L * 60 * 1000
  private const val SEEN_LIMIT = 512

  fun bytes(base64Url: String): ByteArray = Base64.decode(base64Url, Base64.URL_SAFE or Base64.NO_WRAP or Base64.NO_PADDING)

  private fun openWithAad(envelope: PushEnvelope, key: ByteArray, aad: String): JSONObject? = runCatching {
    require(envelope.version == VERSION)
    val nonce = bytes(envelope.nonce)
    require(nonce.size == 12)
    val cipher = Cipher.getInstance("AES/GCM/NoPadding")
    cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, nonce))
    cipher.updateAAD(aad.toByteArray(Charsets.UTF_8))
    JSONObject(String(cipher.doFinal(bytes(envelope.cipher)), Charsets.UTF_8))
  }.getOrNull()

  fun openRaw(envelope: PushEnvelope, key: ByteArray, deviceId: String): JSONObject? =
    openWithAad(envelope, key, "fuyu-push/1|${envelope.desktopId}|$deviceId")

  fun open(envelope: PushEnvelope, key: ByteArray, deviceId: String): JSONObject? = runCatching {
    val payload = openRaw(envelope, key, deviceId) ?: return null
    require(listOf("id", "kind", "title", "body").all { payload.optString(it).isNotEmpty() } && payload.has("ts"))
    payload
  }.getOrNull()

  fun openLive(envelope: PushEnvelope, key: ByteArray, deviceId: String): JSONObject? {
    val payload = openWithAad(envelope, key, "fuyu-live/1|${envelope.desktopId}|$deviceId") ?: return null
    return if (isValidLive(payload)) payload else null
  }

  fun isValidLive(payload: JSONObject): Boolean =
    payload.optString("kind") == "live" &&
      payload.has("ts") &&
      payload.optString("state").isNotEmpty() &&
      payload.optString("agent").isNotEmpty() &&
      payload.optString("computer").isNotEmpty()

  fun isFreshLive(payload: JSONObject, now: Long): Boolean {
    val ts = payload.optLong("ts", 0L)
    if (ts <= 0L) return false
    return now - ts <= LIVE_MAX_AGE_MS && ts - now <= MAX_SKEW_MS
  }

  fun judge(payload: JSONObject, now: Long, seen: List<PushSeen>): PushVerdict {
    val ts = payload.getLong("ts")
    if (now - ts > MAX_AGE_MS || ts - now > MAX_SKEW_MS) return PushVerdict.STALE
    val id = payload.getString("id")
    return if (seen.any { it.id == id && now - it.at <= MAX_AGE_MS }) PushVerdict.REPLAY else PushVerdict.FRESH
  }

  fun remember(seen: List<PushSeen>, id: String, now: Long): List<PushSeen> =
    (seen.filter { it.id != id && now - it.at <= MAX_AGE_MS } + PushSeen(id, now)).takeLast(SEEN_LIMIT)
}
