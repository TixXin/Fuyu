package expo.modules.fuyupush

import android.content.Context
import android.content.Intent
import androidx.core.content.ContextCompat
import expo.modules.kotlin.exception.Exceptions
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

class FuyuPushModule : Module() {
  private val context: Context
    get() = appContext.reactContext ?: throw Exceptions.ReactContextLost()

  override fun definition() = ModuleDefinition {
    Name("FuyuPush")

    OnCreate {
      appContext.reactContext?.let { Notices.ensureChannels(it) }
    }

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
  }
}
