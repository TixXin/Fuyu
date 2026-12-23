package expo.modules.fuyupush

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import android.view.WindowManager
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import expo.modules.kotlin.exception.Exceptions
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import org.json.JSONObject

class FuyuPushModule : Module() {
  private var screenSecure = false

  private val context: Context
    get() = appContext.reactContext ?: throw Exceptions.ReactContextLost()

  override fun definition() = ModuleDefinition {
    Name("FuyuPush")

    Events("onLiveToken")

    OnCreate {
      appContext.reactContext?.let { Notices.ensureChannels(it) }
    }

    OnActivityEntersForeground {
      liveActivity()?.let { applyScreenSecure(it) }
    }

    OnDestroy {
      screenSecure = false
      liveActivity()?.let { applyScreenSecure(it) }
    }

    AsyncFunction("setScreenSecure") { on: Boolean ->
      screenSecure = on
      applyScreenSecure(liveActivity() ?: throw Exceptions.MissingActivity())
    }.runOnQueue(Queues.MAIN)

    Function("setPushKeys") { json: String ->
      PushStore(context).save(json)
    }

    Function("clearPushKeys") {
      PushStore(context).clear()
    }

    Function("openPush") { raw: String ->
      val envelope = PushEnvelope.parse(raw)
      val found = envelope?.let { PushStore(context).keyFor(it.desktopId) }
      if (envelope == null || found == null) null else PushCipher.open(envelope, found.first, found.second)?.toString()
    }

    Function("displayName") { uri: String ->
      runCatching {
        context.contentResolver.query(Uri.parse(uri), arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
          if (cursor.moveToFirst() && !cursor.isNull(0)) cursor.getString(0) else null
        }
      }.getOrNull()
    }

    Function("startKeepAlive") {
      ContextCompat.startForegroundService(context, Intent(context, FuyuKeepAliveService::class.java))
      Unit
    }

    Function("stopKeepAlive") {
      context.stopService(Intent(context, FuyuKeepAliveService::class.java))
      Unit
    }

    Function("keepAliveRunning") {
      FuyuKeepAliveService.running
    }

    Function("liveSupported") {
      val enabled = NotificationManagerCompat.from(context).areNotificationsEnabled()
      val promoted = Notices.canPostPromoted(context)
      mapOf(
        "supported" to true,
        "enabled" to enabled,
        "frequentPushes" to true,
        "promoted" to promoted,
      )
    }

    AsyncFunction("startLiveActivity") { raw: Map<String, Any?> ->
      val desktopId = raw["desktopId"] as? String ?: return@AsyncFunction mapOf("ok" to false, "code" to "BAD_PARAMS")
      val ok = Notices.showLive(context, desktopId, mapToLiveJson(raw), force = true)
      if (ok) mapOf("ok" to true, "activityId" to "android-$desktopId") else mapOf("ok" to false, "code" to "DISABLED")
    }

    AsyncFunction("updateLiveActivity") { raw: Map<String, Any?> ->
      val desktopId = raw["desktopId"] as? String ?: return@AsyncFunction false
      Notices.showLive(context, desktopId, mapToLiveJson(raw), force = false)
    }

    AsyncFunction("endLiveActivity") { raw: Map<String, Any?> ->
      val desktopId = raw["desktopId"] as? String ?: return@AsyncFunction false
      val state = raw["state"] as? String
      val dismissAfterSeconds = (raw["dismissAfterSeconds"] as? Number)?.toLong() ?: 0L
      if (dismissAfterSeconds > 0L && (state == "done" || state == "error")) {
        Notices.showLive(context, desktopId, mapToLiveJson(raw), force = true, dismissAfterMs = dismissAfterSeconds * 1000L)
      } else {
        Notices.cancelLive(context, desktopId)
        true
      }
    }

    AsyncFunction("sendWakePacket") { rawTargets: List<Map<String, Any?>> ->
      val targets = rawTargets.mapNotNull { item ->
        val mac = item["mac"] as? String ?: return@mapNotNull null
        val broadcast = item["broadcast"] as? String ?: return@mapNotNull null
        val port = (item["port"] as? Number)?.toInt() ?: 9
        FuyuWakeLan.Target(mac, broadcast, port)
      }
      val result = FuyuWakeLan.send(targets)
      mapOf("sent" to result.sent, "failed" to result.failed)
    }

    AsyncFunction("excludeFromBackup") { _: String ->
      true
    }
  }

  private fun liveActivity(): Activity? = appContext.currentActivity?.takeUnless { it.isDestroyed }

  private fun applyScreenSecure(activity: Activity) {
    val on = screenSecure
    activity.runOnUiThread {
      if (on) activity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
      else activity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
    }
  }

  private fun mapToLiveJson(raw: Map<String, Any?>): JSONObject {
    val obj = JSONObject()
    obj.put("kind", "live")
    obj.put("ts", (raw["ts"] as? Number)?.toLong() ?: System.currentTimeMillis())
    (raw["seq"] as? Number)?.toLong()?.takeIf { it > 0L }?.let { obj.put("seq", it) }
    (raw["boot"] as? String)?.takeIf { it.isNotEmpty() }?.let { obj.put("boot", it) }
    obj.put("state", raw["state"] as? String ?: "working")
    obj.put("agent", raw["agent"] as? String ?: "")
    obj.put("category", raw["category"] as? String ?: "working")
    obj.put("count", (raw["count"] as? Number)?.toInt() ?: 0)
    obj.put("startedAt", (raw["startedAt"] as? Number)?.toLong() ?: System.currentTimeMillis())
    obj.put("computer", raw["computer"] as? String ?: "")
    (raw["title"] as? String)?.takeIf { it.isNotEmpty() }?.let { obj.put("title", it) }
    val screen = raw["screen"] as? String
    if (!screen.isNullOrEmpty()) {
      val open = JSONObject()
      open.put("screen", screen)
      (raw["provider"] as? String)?.let { open.put("provider", it) }
      (raw["sessionId"] as? String)?.let { open.put("sessionId", it) }
      (raw["approvalId"] as? String)?.let { open.put("approvalId", it) }
      obj.put("open", open)
    }
    return obj
  }
}
