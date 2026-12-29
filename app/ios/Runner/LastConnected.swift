import Foundation

/// device-pause: Nudge a quiet device (change `quiet-devices-self-rejoin`). A wake
/// carries no words of its own, so after a week without a connection the phone
/// itself adds a fixed reminder to it. The App Group holds only the time of the
/// last connection for this. Shared by the app and its Notification Service
/// Extension.
enum LastConnected {
  static let key = "lastConnectedAt"
  static let text = "Open the app to keep this device connected"
  static let quietAfter: TimeInterval = 7 * 24 * 60 * 60

  /// Saves the time, in milliseconds since 1970; nil forgets it.
  static func save(ms: Double?, in defaults: UserDefaults?) {
    if let ms {
      defaults?.set(ms / 1000, forKey: key)
    } else {
      defaults?.removeObject(forKey: key)
    }
  }

  /// The reminder, if the last connection is a week or more ago; nil also when
  /// none was saved.
  static func reminder(in defaults: UserDefaults?, now: Date = Date()) -> String? {
    guard let last = defaults?.object(forKey: key) as? Double,
      now.timeIntervalSince1970 - last >= quietAfter
    else { return nil }
    return text
  }
}
