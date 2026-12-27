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
///   follow the Arcade theme);
/// - the app icon's number: the unread count the app last saved plus `queued`
///   (local-notifications: The app icon counts messages that arrive while the
///   app is closed);
/// - silent reminders for the morning (local-notifications: Morning reminders
///   until the app is opened).
///
/// It decrypts nothing, opens no connection, touches no MLS state and reads
/// nothing else the app saved about unread chats. If it cannot finish in time,
/// the alert as it stands shows.
///
/// The one exception (game-push: The iOS extension opens a game push without
/// the core): the referee's game push says "Game update" and carries `k`, a key
/// id, and `e`, a body sealed to this device. Rust (`push-open`) opens it with
/// this device's game push key from the shared keychain group, readable while
/// the phone is locked after the first unlock; no key bytes reach Swift. It
/// shows "Your turn in Room", "New move in Room" or "Game over in Room", threads
/// it by game group and puts the group id in `userInfo` for the tap. Anything
/// that fails leaves "Game update".
class NotificationService: UNNotificationServiceExtension {
  /// The App Group both the app and this extension belong to.
  static let group = "group.com.purplechaamba.vyajena"
  /// The theme's sound: a key of `receiveSounds`, or anything else for the
  /// system's.
  static let soundKey = "notificationSound"
  /// The payload key of the queued count.
  static let queuedKey = "queued"
  /// arcade-sounds: the bundled receive sounds, in this extension's target.
  static let receiveSounds = ["arcade": "arcade_recv.caf", "bouncy": "bouncy_recv.caf"]
  /// The game push's key id and sealed body (base64url).
  static let gameKidKey = "k"
  static let gameSealedKey = "e"
  /// The longest the alert waits for iOS to accept the reminders.
  static let reminderWait: TimeInterval = 2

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
    let info = request.content.userInfo
    let defaults = UserDefaults(suiteName: Self.group)
    var isMessage = false
    if let kid = info[Self.gameKidKey] as? String,
      let sealed = info[Self.gameSealedKey] as? String
    {
      Self.openGamePush(kid: kid, sealed: sealed, into: content)
    } else {
      let queued = (info[Self.queuedKey] as? NSNumber)?.intValue ?? 0
      if queued > 1 {
        content.body = "\(queued) new messages"
      }
      content.badge = NSNumber(value: MessageReminders.badge(queued: queued, in: defaults))
      content.threadIdentifier = MessageReminders.thread
      isMessage = true
    }
    if let theme = defaults?.string(forKey: Self.soundKey),
      let sound = Self.receiveSounds[theme]
    {
      content.sound = UNNotificationSound(named: UNNotificationSoundName(sound))
    }
    guard isMessage else {
      handOver()
      return
    }
    MessageReminders.schedule(like: content, on: UNUserNotificationCenter.current()) {
      [weak self] in self?.handOver()
    }
    DispatchQueue.main.asyncAfter(deadline: .now() + Self.reminderWait) { [weak self] in
      self?.handOver()
    }
  }

  /// Gives iOS the alert, once.
  private func handOver() {
    guard let handler = contentHandler, let bestAttempt else { return }
    contentHandler = nil
    handler(bestAttempt)
  }

  /// Opens a game push in Rust and rewrites [content]; on any failure the
  /// server's "Game update" stays.
  static func openGamePush(kid: String, sealed: String, into content: UNMutableNotificationContent) {
    var opened = VyajenaGamePush()
    guard vyajena_open_game_push(kid, sealed, &opened) == VYAJENA_PUSH_OK else { return }
    let room = withUnsafeBytes(of: opened.room) { raw in
      String(decoding: raw.prefix(while: { $0 != 0 }), as: UTF8.self)
    }
    let length = min(Int(opened.group_id_len), 64)
    let group = withUnsafeBytes(of: opened.group_id) { raw in
      raw.prefix(length).map { String(format: "%02x", $0) }.joined()
    }
    switch opened.kind {
    case 1: content.body = "Your turn in \(room)"
    case 2: content.body = "New move in \(room)"
    case 3: content.body = "Game over in \(room)"
    default: return
    }
    content.threadIdentifier = "game-\(group)"
    content.userInfo["groupId"] = group
  }

  /// Out of time: the alert as it is.
  override func serviceExtensionTimeWillExpire() {
    DispatchQueue.main.async { self.handOver() }
  }
}
