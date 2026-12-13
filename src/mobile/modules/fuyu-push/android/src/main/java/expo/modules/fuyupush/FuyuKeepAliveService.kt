package expo.modules.fuyupush

import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.ServiceCompat
import com.facebook.react.ReactApplication
import com.facebook.react.bridge.Arguments
import com.facebook.react.bridge.ReactContext
import com.facebook.react.jstasks.HeadlessJsTaskConfig
import com.facebook.react.jstasks.HeadlessJsTaskContext

class FuyuKeepAliveService : Service() {
  private var task: Pair<ReactContext, Int>? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE else 0
    ServiceCompat.startForeground(this, Notices.LINK_ID, Notices.link(this), type)
    running = true
    keepTimersRunning()
    return START_NOT_STICKY
  }

  override fun onDestroy() {
    running = false
    task?.let { (context, id) ->
      val tasks = HeadlessJsTaskContext.getInstance(context)
      if (tasks.isTaskRunning(id)) tasks.finishTask(id)
    }
    task = null
    super.onDestroy()
  }

  private fun keepTimersRunning() {
    if (task != null) return
    val context = (application as? ReactApplication)?.reactHost?.currentReactContext ?: return
    val config = HeadlessJsTaskConfig("FuyuKeepAlive", Arguments.createMap(), 0, true)
    task = context to HeadlessJsTaskContext.getInstance(context).startTask(config)
  }

  companion object {
    @Volatile
    var running = false
      private set
  }
}
