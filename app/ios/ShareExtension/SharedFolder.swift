// Where a shared item waits for the app (app-ui: Vyajena is a share target).
// Built into both the share extension, which writes it, and the app, which
// takes it (`SharedInbox`). It lies in the App Group's caches, so no backup has
// it, and is unreadable while the phone is locked.
import Foundation

enum SharedFolder {
  static let appGroup = "group.com.purplechaamba.vyajena"
  /// How long an item waits, in seconds.
  static let maxAge: TimeInterval = 60 * 60

  static var url: URL? {
    FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: appGroup)?
      .appendingPathComponent("Library/Caches/shared", isDirectory: true)
  }

  /// Written last, so an item is there only once it is whole.
  static func manifest(in folder: URL) -> URL { folder.appendingPathComponent("item.json") }

  static func picture(in folder: URL) -> URL { folder.appendingPathComponent("item.img") }

  /// The folder, empty: a new item replaces one still waiting.
  static func emptied() throws -> URL {
    guard let folder = url else { throw CocoaError(.fileNoSuchFile) }
    let files = FileManager.default
    if files.fileExists(atPath: folder.path) { try files.removeItem(at: folder) }
    try files.createDirectory(
      at: folder, withIntermediateDirectories: true,
      attributes: [.protectionKey: FileProtectionType.complete])
    return folder
  }

  static func remove() {
    if let folder = url { try? FileManager.default.removeItem(at: folder) }
  }
}
