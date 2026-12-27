import Foundation

/// local-notifications: The app icon counts messages that arrive while the app
/// is closed (change `closed-app-badge`). Shared by the app and its Notification
/// Service Extension.
enum UnreadBadge {
  /// The App Group key of the unread count the app last put on its icon.
  static let unreadKey = "unreadCount"

  /// The number for the app icon: what was unread when the app last ran, plus
  /// what waits on the server.
  static func badge(queued: Int, in defaults: UserDefaults?) -> Int {
    max(0, defaults?.integer(forKey: unreadKey) ?? 0) + max(0, queued)
  }

  static func saveUnread(_ count: Int, in defaults: UserDefaults?) {
    defaults?.set(max(0, count), forKey: unreadKey)
  }
}
