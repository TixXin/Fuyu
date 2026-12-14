package expo.modules.fuyupush

import android.annotation.SuppressLint
import android.app.Notification
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import org.json.JSONObject

internal object Notices {
  private const val APPROVAL = "fuyu.approval"
  private const val ACTIVITY = "fuyu.activity"
  private const val LINK = "fuyu.link"
  const val LINK_ID = 41

  fun ensureChannels(context: Context) {
    fun channel(id: String, name: Int, importance: Int) =
      NotificationChannelCompat.Builder(id, importance).setName(context.getString(name)).build()
    NotificationManagerCompat.from(context).createNotificationChannelsCompat(
      listOf(
        channel(APPROVAL, R.string.fuyu_channel_approval, NotificationManagerCompat.IMPORTANCE_HIGH),
        channel(ACTIVITY, R.string.fuyu_channel_activity, NotificationManagerCompat.IMPORTANCE_DEFAULT),
        channel(LINK, R.string.fuyu_channel_link, NotificationManagerCompat.IMPORTANCE_LOW),
      ),
    )
  }

  @SuppressLint("MissingPermission")
  fun receive(context: Context, raw: String) {
    ensureChannels(context)
    val envelope = PushEnvelope.parse(raw)
    val store = PushStore(context)
    val found = envelope?.let { store.keyFor(it.desktopId) }
    val payload = if (envelope != null && found != null) PushCipher.open(envelope, found.first, found.second) else null
    val now = System.currentTimeMillis()
    val seen = store.seen(now)
    val verdict = payload?.let { PushCipher.judge(it, now, seen) }
    if (verdict == PushVerdict.REPLAY) return
    val manager = NotificationManagerCompat.from(context)
    if (payload != null && payload.getString("kind") == "closed") {
      val closes = payload.optString("closes")
      if (closes.isNotEmpty()) manager.cancel(closes, 0)
      store.saveSeen(PushCipher.remember(seen, payload.getString("id"), now))
      return
    }
    if (!manager.areNotificationsEnabled()) return
    if (payload == null || envelope == null || verdict != PushVerdict.FRESH) {
      val fallback = builder(context, APPROVAL, context.getString(R.string.fuyu_push_title), context.getString(R.string.fuyu_push_body))
      manager.notify("fuyu.sealed", 0, fallback.setContentIntent(open(context, null, null)).build())
      return
    }
    store.saveSeen(PushCipher.remember(seen, payload.getString("id"), now))
    val channel = if (payload.getString("kind") == "done") ACTIVITY else APPROVAL
    val publicNotice = builder(
      context,
      channel,
      context.getString(R.string.fuyu_push_title),
      context.getString(R.string.fuyu_push_locked_body),
    ).build()
    val notice = builder(context, channel, payload.getString("title"), payload.getString("body"))
      .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
      .setPublicVersion(publicNotice)
      .setContentIntent(open(context, envelope.desktopId, payload.optJSONObject("open")))
    if (payload.has("badge")) notice.setNumber(payload.getInt("badge"))
    manager.notify(payload.getString("id"), 0, notice.build())
  }

  fun link(context: Context): Notification {
    ensureChannels(context)
    return builder(context, LINK, context.getString(R.string.fuyu_link_title), context.getString(R.string.fuyu_link_body))
      .setAutoCancel(false)
      .setOngoing(true)
      .setContentIntent(open(context, null, null))
      .build()
  }

  private fun builder(context: Context, channel: String, title: String, body: String): NotificationCompat.Builder {
    val icon = context.resources.getIdentifier("notification_icon", "drawable", context.packageName)
    return NotificationCompat.Builder(context, channel)
      .setSmallIcon(if (icon != 0) icon else context.applicationInfo.icon)
      .setContentTitle(title)
      .setContentText(body)
      .setStyle(NotificationCompat.BigTextStyle().bigText(body))
      .setAutoCancel(true)
  }

  private fun open(context: Context, desktopId: String?, target: JSONObject?): PendingIntent {
    val intent = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: Intent()
    if (desktopId != null) {
      val link = Uri.Builder().scheme("fuyu").authority("").path("push").appendQueryParameter("desktopId", desktopId)
      for (name in listOf("screen", "provider", "sessionId", "approvalId")) {
        val value = target?.optString(name).orEmpty()
        if (value.isNotEmpty()) link.appendQueryParameter(name, value)
      }
      intent.action = Intent.ACTION_VIEW
      intent.data = link.build()
    }
    intent.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
    val request = intent.data?.hashCode() ?: 0
    return PendingIntent.getActivity(context, request, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
  }
}
