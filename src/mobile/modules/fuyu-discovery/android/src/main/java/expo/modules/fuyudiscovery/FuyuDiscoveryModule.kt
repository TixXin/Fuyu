package expo.modules.fuyudiscovery

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import android.os.Handler
import android.os.Looper
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import java.net.Inet4Address
import java.net.InetAddress

class FuyuDiscoveryModule : Module() {
  private val main = Handler(Looper.getMainLooper())
  private var listener: NsdManager.DiscoveryListener? = null
  private val watchers = mutableMapOf<String, NsdManager.ServiceInfoCallback>()
  private val queue = ArrayDeque<NsdServiceInfo>()
  private var resolving = false

  private val nsd: NsdManager?
    get() = appContext.reactContext?.getSystemService(Context.NSD_SERVICE) as? NsdManager

  override fun definition() = ModuleDefinition {
    Name("FuyuDiscovery")

    Events("onFound", "onLost")

    Function("start") { type: String ->
      main.post { begin(type.trimEnd('.')) }
    }

    Function("stop") {
      main.post { end() }
    }

    OnDestroy {
      main.post { end() }
    }
  }

  private fun begin(type: String) {
    end()
    val manager = nsd ?: return
    val next = object : NsdManager.DiscoveryListener {
      override fun onDiscoveryStarted(serviceType: String) {}
      override fun onDiscoveryStopped(serviceType: String) {}
      override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
        main.post { if (listener === this) listener = null }
      }
      override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {}
      override fun onServiceFound(info: NsdServiceInfo) {
        main.post { if (listener === this) watch(manager, info) }
      }
      override fun onServiceLost(info: NsdServiceInfo) {
        main.post {
          if (listener !== this) return@post
          unwatch(manager, info.serviceName)
          sendEvent("onLost", mapOf("name" to info.serviceName))
        }
      }
    }
    listener = next
    try {
      manager.discoverServices(type, NsdManager.PROTOCOL_DNS_SD, next)
    } catch (error: RuntimeException) {
      listener = null
    }
  }

  private fun end() {
    val manager = nsd
    listener?.let { current -> runCatching { manager?.stopServiceDiscovery(current) } }
    listener = null
    if (manager != null) for (name in watchers.keys.toList()) unwatch(manager, name)
    queue.clear()
    resolving = false
  }

  private fun watch(manager: NsdManager, info: NsdServiceInfo) {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
      if (watchers.containsKey(info.serviceName)) return
      val callback = object : NsdManager.ServiceInfoCallback {
        override fun onServiceInfoCallbackRegistrationFailed(errorCode: Int) {
          main.post { watchers.remove(info.serviceName) }
        }
        override fun onServiceUpdated(updated: NsdServiceInfo) {
          main.post { if (watchers[info.serviceName] === this) report(updated, updated.hostAddresses) }
        }
        override fun onServiceLost() {}
        override fun onServiceInfoCallbackUnregistered() {}
      }
      watchers[info.serviceName] = callback
      try {
        manager.registerServiceInfoCallback(info, { command -> main.post(command) }, callback)
      } catch (error: RuntimeException) {
        watchers.remove(info.serviceName)
      }
    } else {
      queue.addLast(info)
      resolveNext(manager)
    }
  }

  private fun unwatch(manager: NsdManager, name: String) {
    queue.removeAll { it.serviceName == name }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
      watchers.remove(name)?.let { callback -> runCatching { manager.unregisterServiceInfoCallback(callback) } }
    }
  }

  @Suppress("DEPRECATION")
  private fun resolveNext(manager: NsdManager) {
    if (resolving) return
    val info = queue.removeFirstOrNull() ?: return
    resolving = true
    manager.resolveService(info, object : NsdManager.ResolveListener {
      override fun onResolveFailed(failed: NsdServiceInfo, errorCode: Int) {
        main.post {
          resolving = false
          resolveNext(manager)
        }
      }
      override fun onServiceResolved(resolved: NsdServiceInfo) {
        main.post {
          resolving = false
          if (listener != null) report(resolved, listOfNotNull(resolved.host))
          resolveNext(manager)
        }
      }
    })
  }

  private fun report(info: NsdServiceInfo, hosts: List<InetAddress>) {
    val addresses = hosts.filterIsInstance<Inet4Address>().mapNotNull { it.hostAddress }.distinct()
    if (info.port <= 0 || addresses.isEmpty()) return
    val txt = info.attributes.mapValues { (_, value) -> value?.toString(Charsets.UTF_8) ?: "" }
    sendEvent("onFound", mapOf("name" to info.serviceName, "port" to info.port, "addresses" to addresses, "txt" to txt))
  }
}
