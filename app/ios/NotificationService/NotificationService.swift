import UserNotifications

/// local-notifications: The device builds the notification locally;
/// message-delivery: Wake push payload is content-free and metadata-minimal.
///
/// The server's APNs push is a visible alert saying only "New message", with
/// `mutable-content` and `queued`: how many messages wait for this device
/// (change `notification-fixes`, owner 2026-12-16). iOS runs this extension (in
/// its own process, even when the app is force-quit) before it shows the alert,
/// and it sets:
///
/// - the words: "N new messages" from `queued` ("New message" for one);
/// - the sound: the one the app saved for its theme (arcade-sounds: Sounds
///   follow the Arcade theme).
///
/// It decrypts nothing, opens no connection, touches no MLS state and reads
/// nothing the app saved about unread chats (that is stale by the time a push
/// arrives). If it cannot finish in time, the alert as it stands shows.
class NotificationService: UNNotificationServiceExtension {
  /// The App Group both the app and this extension belong to.
  static let group = "group.com.purplechaamba.vyajena"
  /// The theme's sound, `"arcade"` or `"default"`.
  static let soundKey = "notificationSound"
  /// The payload key of the queued count.
  static let queuedKey = "queued"
  /// arcade-sounds: the bundled receive sound, added to this extension's target.
  static let receiveSound = "arcade_recv.caf"

  var contentHandler: ((UNNotificationContent) -> Void)?
  var bestAttempt: UNMutableNotificationContent?

  override func didReceive(
    _ request: UNNotificationRequest,
    withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void
  ) {
    self.contentHandler = contentHandler
    bestAttempt = (request.content.mutableCopy() as? UNMutableNotificationContent)
    guard let content = bestAttempt else {
      contentHandler(request.content)
      return
    }
    let queued = (request.content.userInfo[Self.queuedKey] as? NSNumber)?.intValue ?? 0
    if queued > 1 {
      content.body = "\(queued) new messages"
    }
    if UserDefaults(suiteName: Self.group)?.string(forKey: Self.soundKey) == "arcade" {
      content.sound = UNNotificationSound(named: UNNotificationSoundName(Self.receiveSound))
    }
    contentHandler(content)
  }

  /// Out of time: the alert as it is.
  override func serviceExtensionTimeWillExpire() {
    if let contentHandler, let bestAttempt { contentHandler(bestAttempt) }
  }
}
