package expo.modules.fuyupush

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import org.json.JSONObject

internal object Notices {
  private const val APPROVAL = "fuyu.approval"
  private const val ATTENTION = "fuyu.attention"
  private const val ERROR = "fuyu.error"
  private const val ACTIVITY = "fuyu.activity"
  private const val LIVE = "fuyu.live"
  private const val LINK = "fuyu.link"
  const val LINK_ID = 41
  private const val LIVE_TAG_PREFIX = "fuyu.live."
  private const val LIVE_TIMEOUT_MS = 10L * 60 * 1000

  fun ensureChannels(context: Context) {
    fun channel(id: String, name: Int, importance: Int) =
      NotificationChannelCompat.Builder(id, importance).setName(context.getString(name)).build()
    NotificationManagerCompat.from(context).createNotificationChannelsCompat(
      listOf(
        channel(APPROVAL, R.string.fuyu_channel_approval, NotificationManagerCompat.IMPORTANCE_HIGH),
        channel(ATTENTION, R.string.fuyu_channel_attention, NotificationManagerCompat.IMPORTANCE_HIGH),
        channel(ERROR, R.string.fuyu_channel_error, NotificationManagerCompat.IMPORTANCE_HIGH),
        channel(ACTIVITY, R.string.fuyu_channel_activity, NotificationManagerCompat.IMPORTANCE_DEFAULT),
        channel(LIVE, R.string.fuyu_channel_live, NotificationManagerCompat.IMPORTANCE_DEFAULT),
        channel(LINK, R.string.fuyu_channel_link, NotificationManagerCompat.IMPORTANCE_LOW),
      ),
    )
  }

  fun canPostPromoted(context: Context): Boolean {
    if (Build.VERSION.SDK_INT < 36) return false
    val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return false
    return runCatching {
      val method = NotificationManager::class.java.getMethod("canPostPromotedNotifications")
      (method.invoke(nm) as? Boolean) == true
    }.getOrDefault(false)
  }

  fun channelForKind(kind: String): String = when (kind) {
    "approval" -> APPROVAL
    "attention" -> ATTENTION
    "error" -> ERROR
    "done" -> ACTIVITY
    "live" -> LIVE
    else -> APPROVAL
  }

  @SuppressLint("MissingPermission")
  fun receive(context: Context, raw: String) {
    ensureChannels(context)
    val envelope = PushEnvelope.parse(raw)
    val store = PushStore(context)
    val found = envelope?.let { store.keyFor(it.desktopId) }
    val now = System.currentTimeMillis()
    val seen = store.seen(now)

    val livePayload = if (envelope != null && found != null) PushCipher.openLive(envelope, found.first, found.second) else null
    if (livePayload != null && envelope != null) {
      if (!PushCipher.isFreshLive(livePayload, now)) return
      val id = livePayload.optString("id")
      if (id.isNotEmpty()) {
        val verdict = PushCipher.judge(livePayload, now, seen)
        if (verdict == PushVerdict.REPLAY || verdict == PushVerdict.STALE) return
        store.saveSeen(PushCipher.remember(seen, id, now))
      }
      showLive(context, envelope.desktopId, livePayload, force = false)
      return
    }

    val payload = if (envelope != null && found != null) PushCipher.open(envelope, found.first, found.second) else null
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
    val channel = channelForKind(payload.getString("kind"))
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

  @SuppressLint("MissingPermission")
  fun showLive(
    context: Context,
    desktopId: String,
    payload: JSONObject,
    force: Boolean,
    dismissAfterMs: Long = 0L,
  ): Boolean {
    ensureChannels(context)
    val manager = NotificationManagerCompat.from(context)
    val seq = if (payload.has("seq")) payload.optLong("seq", 0L).takeIf { it > 0L } else null
    val ts = payload.optLong("ts", System.currentTimeMillis())
    val orderSession = payload.optJSONObject("open")?.optString("sessionId").orEmpty()
    if (!LiveDismissReceiver.acceptOrder(context, desktopId, orderSession, payload.optString("boot"), seq, ts, force)) {
      return false
    }
    val state = payload.optString("state", "working")
    val ended = state == "done" || state == "error"
    if (ended && dismissAfterMs <= 0L) {
      cancelLive(context, desktopId)
      return true
    }
    if (!manager.areNotificationsEnabled()) return false
    val startedAt = payload.optLong("startedAt", System.currentTimeMillis())
    if (force) {
      LiveDismissReceiver.clearDismissed(context, desktopId)
    } else if (LiveDismissReceiver.isDismissed(context, desktopId, startedAt)) {
      return false
    }
    val agent = payload.optString("agent", context.getString(R.string.fuyu_push_title))
    val category = payload.optString("category", "working")
    val computer = payload.optString("computer", context.getString(R.string.fuyu_push_title))
    val count = payload.optInt("count", 0)
    val titleExtra = payload.optString("title")

    val statusLine = formatLiveStatus(context, state, agent, category)
    val lines = buildList {
      add(statusLine)
      if (titleExtra.isNotEmpty()) add(titleExtra)
      if (count > 0) add(context.getString(R.string.fuyu_live_more, count))
    }
    val body = lines.joinToString(" · ")
    val waiting = state == "waiting" || state == "question" || state == "yourTurn"

    val notice = builder(context, LIVE, computer, body)
      .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
      .setOngoing(!ended)
      .setAutoCancel(ended)
      .setOnlyAlertOnce(true)
      .setSilent(true)
      .setTimeoutAfter(if (ended) dismissAfterMs else LIVE_TIMEOUT_MS)
      .setContentIntent(open(context, desktopId, payload.optJSONObject("open")))
      .setDeleteIntent(dismissIntent(context, desktopId, startedAt))

    if (!ended) {
      notice.setProgress(0, 0, true)
      notice.setWhen(startedAt)
      notice.setUsesChronometer(true)
      applyPromotedLive(notice, waiting, context)
    } else {
      notice.setProgress(0, 0, false)
      notice.setUsesChronometer(false)
    }

    manager.notify("$LIVE_TAG_PREFIX$desktopId", 0, notice.build())
    return true
  }

  fun cancelLive(context: Context, desktopId: String) {
    NotificationManagerCompat.from(context).cancel("$LIVE_TAG_PREFIX$desktopId", 0)
    LiveDismissReceiver.clearDismissed(context, desktopId)
  }

  private fun applyPromotedLive(builder: NotificationCompat.Builder, waiting: Boolean, context: Context) {
    if (Build.VERSION.SDK_INT < 36) return
    val chip = context.getString(if (waiting) R.string.fuyu_live_chip_waiting else R.string.fuyu_live_chip_working)
    runCatching {
      val method = NotificationCompat.Builder::class.java.getMethod("setRequestPromotedOngoing", Boolean::class.javaPrimitiveType)
      method.invoke(builder, true)
    }
    runCatching {
      val method = NotificationCompat.Builder::class.java.getMethod("setShortCriticalText", CharSequence::class.java)
      method.invoke(builder, chip)
    }
  }

  private fun formatLiveStatus(context: Context, state: String, agent: String, category: String): String = when (state) {
    "waiting" -> context.getString(R.string.fuyu_live_waiting, agent)
    "question" -> context.getString(R.string.fuyu_live_question, agent)
    "yourTurn" -> context.getString(R.string.fuyu_live_your_turn, agent)
    "done" -> context.getString(R.string.fuyu_live_done, agent)
    "error" -> context.getString(R.string.fuyu_live_error, agent)
    else -> {
      val verb = context.getString(
        when (category) {
          "reading" -> R.string.fuyu_live_cat_reading
          "editing" -> R.string.fuyu_live_cat_editing
          "running" -> R.string.fuyu_live_cat_running
          "searching" -> R.string.fuyu_live_cat_searching
          "thinking" -> R.string.fuyu_live_cat_thinking
          else -> R.string.fuyu_live_cat_working
        },
      )
      context.getString(R.string.fuyu_live_working, agent, verb)
    }
  }

  private fun dismissIntent(context: Context, desktopId: String, startedAt: Long): PendingIntent {
    val intent = Intent(context, LiveDismissReceiver::class.java).apply {
      putExtra(LiveDismissReceiver.EXTRA_DESKTOP_ID, desktopId)
      putExtra(LiveDismissReceiver.EXTRA_STARTED_AT, startedAt)
    }
    return PendingIntent.getBroadcast(
      context,
      desktopId.hashCode(),
      intent,
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )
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
