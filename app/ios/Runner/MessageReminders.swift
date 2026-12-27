import UserNotifications

/// What the reminders need from iOS's notification center.
protocol ReminderCenter {
  func add(
    _ request: UNNotificationRequest, withCompletionHandler completionHandler: ((Error?) -> Void)?)
  func removePendingNotificationRequests(withIdentifiers identifiers: [String])
}

extension UNUserNotificationCenter: ReminderCenter {}

/// local-notifications: Morning reminders until the app is opened; The app icon
/// counts messages that arrive while the app is closed (change
/// `morning-message-reminders`). Shared by the app and its Notification Service
/// Extension.
enum MessageReminders {
  /// The App Group key of the unread count the app last put on its icon.
  static let unreadKey = "unreadCount"
  /// Groups the alert and its reminders into one stack.
  static let thread = "messages"

  /// Every 10 minutes from 07:00 to 10:00, local time.
  static let steps: [DateComponents] = stride(from: 7 * 60, through: 10 * 60, by: 10).map {
    DateComponents(hour: $0 / 60, minute: $0 % 60)
  }

  static let identifiers = steps.map {
    String(format: "message-reminder-%02d%02d", $0.hour ?? 0, $0.minute ?? 0)
  }

  /// The number for the app icon: what was unread when the app last ran, plus
  /// what waits on the server.
  static func badge(queued: Int, in defaults: UserDefaults?) -> Int {
    max(0, defaults?.integer(forKey: unreadKey) ?? 0) + max(0, queued)
  }

  static func saveUnread(_ count: Int, in defaults: UserDefaults?) {
    defaults?.set(max(0, count), forKey: unreadKey)
  }

  /// Schedules a silent copy of `alert` at the next occurrence of every step,
  /// replacing the reminders scheduled before. `done` runs once iOS has answered
  /// for all of them.
  static func schedule(
    like alert: UNNotificationContent, on center: ReminderCenter, done: @escaping () -> Void = {}
  ) {
    let content = UNMutableNotificationContent()
    content.body = alert.body
    content.badge = alert.badge
    content.userInfo = alert.userInfo.filter { $0.key as? String == "chatId" }
    content.threadIdentifier = alert.threadIdentifier
    let answers = DispatchGroup()
    for (step, identifier) in zip(steps, identifiers) {
      answers.enter()
      center.add(
        UNNotificationRequest(
          identifier: identifier, content: content,
          trigger: UNCalendarNotificationTrigger(dateMatching: step, repeats: false))
      ) { _ in answers.leave() }
    }
    answers.notify(queue: .main, execute: done)
  }

  static func cancel(on center: ReminderCenter) {
    center.removePendingNotificationRequests(withIdentifiers: identifiers)
  }
}
