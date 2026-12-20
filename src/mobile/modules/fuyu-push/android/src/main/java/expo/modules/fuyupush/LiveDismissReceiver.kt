package expo.modules.fuyupush

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

class LiveDismissReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    val desktopId = intent.getStringExtra(EXTRA_DESKTOP_ID).orEmpty()
    val startedAt = intent.getLongExtra(EXTRA_STARTED_AT, 0L)
    if (desktopId.isEmpty() || startedAt <= 0L) return
    markDismissed(context, desktopId, startedAt)
  }

  companion object {
    private const val PREFS = "fuyu.live.dismissed"
    private const val ORDER_PREFS = "fuyu.live.order"
    private const val MAX_ORDER_SCOPES = 64
    const val EXTRA_DESKTOP_ID = "desktopId"
    const val EXTRA_STARTED_AT = "startedAt"

    fun markDismissed(context: Context, desktopId: String, startedAt: Long) {
      context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        .edit()
        .putLong(desktopId, startedAt)
        .apply()
    }

    fun clearDismissed(context: Context, desktopId: String) {
      context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        .edit()
        .remove(desktopId)
        .apply()
    }

    fun isDismissed(context: Context, desktopId: String, startedAt: Long): Boolean {
      if (startedAt <= 0L) return false
      val dismissedAt = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getLong(desktopId, 0L)
      return dismissedAt >= startedAt
    }

    fun acceptOrder(
      context: Context,
      desktopId: String,
      sessionId: String,
      boot: String,
      seq: Long?,
      ts: Long,
      force: Boolean,
    ): Boolean {
      val prefs = context.getSharedPreferences(ORDER_PREFS, Context.MODE_PRIVATE)
      val scope = "$desktopId|$sessionId"
      val bootKey = "boot.$scope"
      val seqKey = "seq.$scope"
      val tsKey = "ts.$scope"
      val lastBoot = prefs.getString(bootKey, "").orEmpty()
      val lastSeq = prefs.getLong(seqKey, 0L)
      val lastTs = prefs.getLong(tsKey, 0L)
      val ordered = seq != null && seq > 0L && boot.isNotEmpty()
      val lastOrdered = lastSeq > 0L && lastBoot.isNotEmpty()
      if (!force) {
        if (ordered) {
          if (lastOrdered && lastBoot == boot && seq!! <= lastSeq) return false
        } else if (lastOrdered || (lastTs > 0L && ts > 0L && ts < lastTs)) {
          return false
        }
      }
      val editor = prefs.edit()
      pruneOrder(prefs, editor, desktopId, scope)
      if (ordered) {
        val sameBoot = lastOrdered && lastBoot == boot
        editor.putString(bootKey, boot)
        editor.putLong(seqKey, if (sameBoot && !force) maxOf(lastSeq, seq!!) else seq!!)
      } else if (force) {
        editor.remove(bootKey)
        editor.remove(seqKey)
      }
      if (ts > 0L) {
        editor.putLong(tsKey, if (force) ts else maxOf(lastTs, ts))
      }
      editor.apply()
      return true
    }

    private fun pruneOrder(
      prefs: android.content.SharedPreferences,
      editor: android.content.SharedPreferences.Editor,
      desktopId: String,
      keep: String,
    ) {
      val prefix = "seq.$desktopId|"
      val scopes = prefs.all.keys.filter { it.startsWith(prefix) }.map { it.removePrefix("seq.") }
      if (scopes.size < MAX_ORDER_SCOPES) return
      for (scope in scopes) {
        if (scope == keep) continue
        editor.remove("boot.$scope")
        editor.remove("seq.$scope")
        editor.remove("ts.$scope")
      }
    }
  }
}
