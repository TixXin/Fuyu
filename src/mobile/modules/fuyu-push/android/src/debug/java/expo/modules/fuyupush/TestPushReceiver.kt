package expo.modules.fuyupush

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Base64

class TestPushReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    fun text(name: String) = intent.getStringExtra(name)?.let { String(Base64.decode(it, Base64.DEFAULT), Charsets.UTF_8) }
    text("keys")?.let { PushStore(context).save(it) }
    text("fuyu")?.let { Notices.receive(context, it) }
  }
}
