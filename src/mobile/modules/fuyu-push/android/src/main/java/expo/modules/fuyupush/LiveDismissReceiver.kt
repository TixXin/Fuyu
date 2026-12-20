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
  }
}
