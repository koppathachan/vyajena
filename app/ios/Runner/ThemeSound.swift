import UserNotifications

/// arcade-sounds: Sounds follow the theme. The receive sound of the chosen
/// theme, kept in the App Group's Library/Sounds, where iOS finds it for a
/// notification of the app and of its extension. It comes from the theme's own
/// folder (theme-packs), so the app copies it there. Compiled into both targets.
enum ThemeSound {
  private static let group = "group.com.purplechaamba.vyajena"

  /// The App Group key of the theme whose sound plays; none for the system's.
  private static let key = "notificationSound"

  private static var folder: URL? {
    FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)?
      .appendingPathComponent("Library/Sounds", isDirectory: true)
  }

  /// The sound of [theme], or nil for the system's.
  static func of(_ theme: String?) -> UNNotificationSound? {
    guard let theme, let folder else { return nil }
    // Older versions kept theirs as `arcade_recv.caf` and `bouncy_recv.caf`.
    return ["\(theme).wav", "\(theme)_recv.caf"]
      .first { FileManager.default.fileExists(atPath: folder.appendingPathComponent($0).path) }
      .map { UNNotificationSound(named: UNNotificationSoundName($0)) }
  }

  /// The sound of the theme last saved, or nil for the system's.
  static var saved: UNNotificationSound? {
    of(UserDefaults(suiteName: group)?.string(forKey: key))
  }

  /// Keeps [theme] and a copy of its sound [file], in place of the one before.
  static func save(_ theme: String?, file: URL?) {
    let defaults = UserDefaults(suiteName: group)
    guard let theme, let file, let folder else {
      defaults?.removeObject(forKey: key)
      return
    }
    let files = FileManager.default
    let target = folder.appendingPathComponent("\(theme).wav")
    if !files.contentsEqual(atPath: file.path, andPath: target.path) {
      try? files.createDirectory(at: folder, withIntermediateDirectories: true)
      try? files.removeItem(at: target)
      try? files.copyItem(at: file, to: target)
    }
    defaults?.set(theme, forKey: key)
    let kept = (try? files.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
    for old in kept where old.lastPathComponent != target.lastPathComponent {
      try? files.removeItem(at: old)
    }
  }
}
