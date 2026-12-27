import UserNotifications

/// What the resend needs from iOS's notification center.
protocol AlertCenter {
  func add(
    _ request: UNNotificationRequest, withCompletionHandler completionHandler: ((Error?) -> Void)?)
  func removePendingNotificationRequests(withIdentifiers identifiers: [String])
}

extension UNUserNotificationCenter: AlertCenter {}

/// local-notifications: A missed alert comes once more in the morning; The app
/// icon counts messages that arrive while the app is closed (change
/// `morning-message-reminders`). Shared by the app and its Notification Service
/// Extension.
enum MissedAlert {
  /// The App Group key of the unread count the app last put on its icon.
  static let unreadKey = "unreadCount"

  /// When a missed alert comes again, local time.
  static let time = DateComponents(hour: 10, minute: 0)

  /// The id iOS gives a wake push (its APNs collapse id).
  static let pushIdentifier = "wake"
  /// The id of the app's own message notification.
  static let localIdentifier = "vyajena.local"

  /// The number for the app icon: what was unread when the app last ran, plus
  /// what waits on the server.
  static func badge(queued: Int, in defaults: UserDefaults?) -> Int {
    max(0, defaults?.integer(forKey: unreadKey) ?? 0) + max(0, queued)
  }

  static func saveUnread(_ count: Int, in defaults: UserDefaults?) {
    defaults?.set(max(0, count), forKey: unreadKey)
  }

  /// Schedules `alert` once more at the next `time`, instead of any resend
  /// scheduled before. It has the shown alert's `identifier`, so iOS puts it in
  /// that alert's place. `done` runs once iOS has answered.
  static func resend(
    _ alert: UNNotificationContent, as identifier: String, on center: AlertCenter,
    done: @escaping () -> Void = {}
  ) {
    let content = UNMutableNotificationContent()
    content.body = alert.body
    content.sound = alert.sound
    content.badge = alert.badge
    content.threadIdentifier = alert.threadIdentifier
    content.userInfo = alert.userInfo.filter { $0.key as? String == "chatId" }
    cancel(on: center)
    center.add(
      UNNotificationRequest(
        identifier: identifier, content: content,
        trigger: UNCalendarNotificationTrigger(dateMatching: time, repeats: false))
    ) { _ in DispatchQueue.main.async(execute: done) }
  }

  static func cancel(on center: AlertCenter) {
    center.removePendingNotificationRequests(withIdentifiers: [pushIdentifier, localIdentifier])
  }
}
