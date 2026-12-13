package expo.modules.fuyupush

import com.google.firebase.messaging.RemoteMessage
import expo.modules.notifications.service.ExpoFirebaseMessagingService

class FuyuMessagingService : ExpoFirebaseMessagingService() {
  override fun onMessageReceived(remoteMessage: RemoteMessage) {
    val sealed = remoteMessage.data["fuyu"] ?: return super.onMessageReceived(remoteMessage)
    Notices.receive(this, sealed)
  }
}
