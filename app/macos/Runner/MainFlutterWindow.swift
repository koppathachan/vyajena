import Cocoa
import FlutterMacOS
import ServiceManagement

class MainFlutterWindow: NSWindow {
  private var desktopChannel: FlutterMethodChannel?
  private var platformChannel: FlutterMethodChannel?

  override func awakeFromNib() {
    let flutterViewController = FlutterViewController()
    let windowFrame = self.frame
    self.contentViewController = flutterViewController
    self.setFrame(windowFrame, display: true)

    // desktop-macos-shell: closing the window must not tear down the Flutter
    // engine (and with it the Rust core's live connection) — keep the window
    // (and its view controller) alive so closing merely hides it. AppDelegate
    // keeps the app running after the last window closes.
    self.isReleasedWhenClosed = false

    RegisterGeneratedPlugins(registry: flutterViewController)
    setUpPlatformChannel(flutterViewController)
    setUpDesktopChannel(flutterViewController)

    super.awakeFromNib()
  }

  // The `vyajena/platform` channel, the app's own door to the host (the same
  // channel iOS AppDelegate and Android MainActivity serve). On macOS the two
  // methods the desktop client reaches are:
  //   • `dataDir` — where the Rust core keeps its store; rust_core_service.dart
  //     calls it at startup, so without it the app cannot open its data.
  //   • `share` — the system share sheet behind the Share button on an invite /
  //     link-request box (text the user chose to share; never message text).
  // `takeInitialShare` / `sharedContent` are the share-IN surface; the desktop
  // has no share extension, so they stay unimplemented and the Dart wrapper
  // treats their absence as "no share" (platform.dart).
  private func setUpPlatformChannel(_ controller: FlutterViewController) {
    let channel = FlutterMethodChannel(
      name: "vyajena/platform",
      binaryMessenger: controller.engine.binaryMessenger)
    channel.setMethodCallHandler { [weak self] call, result in
      switch call.method {
      case "dataDir":
        do {
          result(try CoreDataDir.prepare().path)
        } catch {
          result(
            FlutterError(code: "dataDir", message: error.localizedDescription, details: nil))
        }
      case "share":
        guard let text = (call.arguments as? [String: Any])?["text"] as? String else {
          result(FlutterError(code: "share", message: "no text", details: nil))
          return
        }
        let picker = NSSharingServicePicker(items: [text])
        if let view = self?.contentViewController?.view {
          picker.show(relativeTo: .zero, of: view, preferredEdge: .minY)
        }
        result(nil)
      default:
        result(FlutterMethodNotImplemented)
      }
    }
    platformChannel = channel
  }

  // desktop-macos-shell (launch-at-login): the toggle shown in the app's
  // settings is served over `vyajena/desktop`. macOS owns the login-item state
  // through SMAppService (macOS 13+); on older systems the channel reports it
  // unsupported so the UI can disable the toggle.
  private func setUpDesktopChannel(_ controller: FlutterViewController) {
    let channel = FlutterMethodChannel(
      name: "vyajena/desktop",
      binaryMessenger: controller.engine.binaryMessenger)
    channel.setMethodCallHandler { call, result in
      switch call.method {
      case "launchAtLoginSupported":
        if #available(macOS 13.0, *) { result(true) } else { result(false) }
      case "launchAtLogin":
        if #available(macOS 13.0, *) {
          result(SMAppService.mainApp.status == .enabled)
        } else {
          result(false)
        }
      case "setLaunchAtLogin":
        guard #available(macOS 13.0, *) else {
          result(false)
          return
        }
        let enabled = (call.arguments as? [String: Any])?["enabled"] as? Bool ?? false
        do {
          if enabled {
            try SMAppService.mainApp.register()
          } else {
            try SMAppService.mainApp.unregister()
          }
          result(true)
        } catch {
          result(
            FlutterError(
              code: "launch-at-login",
              message: error.localizedDescription, details: nil))
        }
      default:
        result(FlutterMethodNotImplemented)
      }
    }
    desktopChannel = channel
  }
}

/// Resolves the Rust core's data folder on macOS. The app is NOT sandboxed
/// (Developer ID direct distribution — see Release.entitlements), so
/// Application Support is the user's shared `~/Library/Application Support`;
/// we scope the store under the bundle identifier instead of relying on the
/// per-app container iOS gives for free. Keys are not here — the core keeps
/// them in the login Keychain (OsKeychain). The folder is excluded from Time
/// Machine backups, matching iOS's no-iCloud-backup stance. There is no
/// macOS equivalent of NSFileProtection, so file-protection classes are not set.
enum CoreDataDir {
  static func prepare() throws -> URL {
    let files = FileManager.default
    let base = try files.url(
      for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
    let bundleId = Bundle.main.bundleIdentifier ?? "com.purplechaamba.vyajena"
    var dir =
      base
      .appendingPathComponent(bundleId, isDirectory: true)
      .appendingPathComponent("core", isDirectory: true)
    try files.createDirectory(at: dir, withIntermediateDirectories: true)
    var values = URLResourceValues()
    values.isExcludedFromBackup = true
    try dir.setResourceValues(values)
    return dir
  }
}
