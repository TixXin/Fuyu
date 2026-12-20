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

    fun acceptOrder(context: Context, desktopId: String, seq: Long?, ts: Long, force: Boolean): Boolean {
      val prefs = context.getSharedPreferences(ORDER_PREFS, Context.MODE_PRIVATE)
      val seqKey = "seq.$desktopId"
      val tsKey = "ts.$desktopId"
      val lastSeq = prefs.getLong(seqKey, 0L)
      val lastTs = prefs.getLong(tsKey, 0L)
      if (!force) {
        if (seq != null && seq > 0L && lastSeq > 0L) {
          if (seq <= lastSeq) return false
        } else if (lastTs > 0L && ts > 0L && ts < lastTs) {
          return false
        }
      }
      val editor = prefs.edit()
      if (seq != null && seq > 0L) {
        editor.putLong(seqKey, if (force) seq else maxOf(lastSeq, seq))
      } else if (force) {
        editor.remove(seqKey)
      }
      if (ts > 0L) {
        editor.putLong(tsKey, if (force) ts else maxOf(lastTs, ts))
      }
      editor.apply()
      return true
    }
  }
}
