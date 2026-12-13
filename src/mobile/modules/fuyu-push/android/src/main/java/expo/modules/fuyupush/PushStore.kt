package expo.modules.fuyupush

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

internal class PushStore(context: Context) {
  private val preferences = context.applicationContext.getSharedPreferences("fuyu.push", Context.MODE_PRIVATE)

  fun save(json: String) {
    val cipher = Cipher.getInstance("AES/GCM/NoPadding")
    cipher.init(Cipher.ENCRYPT_MODE, wrappingKey())
    val sealed = cipher.doFinal(json.toByteArray(Charsets.UTF_8))
    preferences.edit()
      .putString("keys", Base64.encodeToString(sealed, Base64.NO_WRAP))
      .putString("iv", Base64.encodeToString(cipher.iv, Base64.NO_WRAP))
      .commit()
  }

  fun clear() {
    preferences.edit().remove("keys").remove("iv").commit()
  }

  fun keyFor(desktopId: String): Pair<ByteArray, String>? = runCatching {
    val stored = read() ?: return null
    val desktops = stored.getJSONArray("desktops")
    val desktop = (0 until desktops.length()).map { desktops.getJSONObject(it) }.firstOrNull { it.getString("id") == desktopId } ?: return null
    PushCipher.bytes(desktop.getString("key")) to stored.getString("deviceId")
  }.getOrNull()

  fun seen(now: Long): List<PushSeen> = runCatching {
    val list = JSONArray(preferences.getString("seen", "[]"))
    (0 until list.length()).map {
      val item = list.get(it)
      if (item is JSONObject) PushSeen(item.getString("id"), item.getLong("at")) else PushSeen(item.toString(), now)
    }
  }.getOrDefault(emptyList())

  fun saveSeen(value: List<PushSeen>) {
    val list = JSONArray()
    for (item in value) list.put(JSONObject().put("id", item.id).put("at", item.at))
    preferences.edit().putString("seen", list.toString()).commit()
  }

  private fun read(): JSONObject? {
    val sealed = preferences.getString("keys", null) ?: return null
    val iv = preferences.getString("iv", null) ?: return null
    val cipher = Cipher.getInstance("AES/GCM/NoPadding")
    cipher.init(Cipher.DECRYPT_MODE, wrappingKey(), GCMParameterSpec(128, Base64.decode(iv, Base64.NO_WRAP)))
    return JSONObject(String(cipher.doFinal(Base64.decode(sealed, Base64.NO_WRAP)), Charsets.UTF_8))
  }

  private fun wrappingKey(): SecretKey {
    val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
    val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
    generator.init(
      KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
        .build(),
    )
    return generator.generateKey()
  }

  private companion object {
    const val ALIAS = "fuyu.push.keys"
  }
}
