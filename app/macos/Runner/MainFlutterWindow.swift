import Cocoa
import FlutterMacOS
import IOKit
import ServiceManagement
import UserNotifications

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
    DesktopNotifications.shared.attach(flutterViewController.engine.binaryMessenger)

    super.awakeFromNib()
  }

  // The `vyajena/platform` channel, the app's own door to the host (the same
  // channel iOS AppDelegate and Android MainActivity serve). On macOS the three
  // methods the desktop client reaches are:
  //   • `dataDir` — where the Rust core keeps its store; rust_core_service.dart
  //     calls it at startup, so without it the app cannot open its data.
  //   • `deviceModel` — what kind of Mac this is, for its name in Your devices.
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
      case "deviceModel":
        result(DeviceModel.name)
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

/// app-ui: Your devices. The kind of Mac ("MacBook Air (13-inch, M3, 2024)", or
/// the model identifier of an older one), which the core turns into the name it
/// has until its user names it. Never the computer's own name, which often holds
/// its owner's.
enum DeviceModel {
  static var name: String? { productName ?? identifier }

  /// Apple Silicon Macs say what they are in the device tree.
  private static var productName: String? {
    let entry = IORegistryEntryFromPath(kIOMainPortDefault, "IODeviceTree:/product")
    guard entry != 0 else { return nil }
    defer { IOObjectRelease(entry) }
    let value = IORegistryEntryCreateCFProperty(
      entry, "product-name" as CFString, kCFAllocatorDefault, 0)?.takeRetainedValue()
    guard let data = value as? Data else { return nil }
    let name = String(decoding: data.prefix(while: { $0 != 0 }), as: UTF8.self)
    return name.isEmpty ? nil : name
  }

  private static var identifier: String? {
    var size = 0
    guard sysctlbyname("hw.model", nil, &size, nil, 0) == 0, size > 0 else { return nil }
    var bytes = [CChar](repeating: 0, count: size)
    guard sysctlbyname("hw.model", &bytes, &size, nil, 0) == 0 else { return nil }
    return String(cString: bytes)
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

// local-notifications on macOS (desktop-macos-shell: Desktop notifications): the
// `vyajena/push` channel the phones serve, for the desktop. The Mac gets no
// server push; the app, still connected, posts its own local notification (a
// type and a count, no sender, no text) once its window is not in front
// (change `notify-after-background`). A click opens that conversation.
final class DesktopNotifications: NSObject, UNUserNotificationCenterDelegate {
  static let shared = DesktopNotifications()
  static let localIdentifier = "vyajena.local"
  static let petNowIdentifier = "pet-nudge"
  static let petScheduledIdentifier = "pet-nudge-scheduled"
  /// What the id of a device notice starts with (change
  /// `quiet-devices-self-rejoin`).
  static let devicePrefix = "devices-"

  private var channel: FlutterMethodChannel?
  /// A click that came before Dart asked for it (`takeLaunchTap`).
  private var pendingTap: [String: Any]?
  private var dartListening = false

  func attach(_ messenger: FlutterBinaryMessenger) {
    let channel = FlutterMethodChannel(name: "vyajena/push", binaryMessenger: messenger)
    channel.setMethodCallHandler { [weak self] call, result in
      self?.handle(call, result)
    }
    self.channel = channel
    UNUserNotificationCenter.current().delegate = self
  }

  private func handle(_ call: FlutterMethodCall, _ result: @escaping FlutterResult) {
    let center = UNUserNotificationCenter.current()
    switch call.method {
    case "ensurePermission":
      ensurePermission(result)
    // No push token on the Mac: it is woken by its open connection only.
    case "token", "deleteToken", "saveNotificationSound", "saveLastConnected", "wakeDone",
      "wakeLimit":
      result(nil)
    case "clearNotifications":
      center.removeAllDeliveredNotifications()
      result(nil)
    case "clearConversation":
      clearConversation(call.arguments as? Int)
      result(nil)
    case "saveSnapshot":
      let badge = (call.arguments as? [String: Any])?["badge"] as? Int ?? 0
      DispatchQueue.main.async {
        NSApp.dockTile.badgeLabel = badge > 0 ? String(badge) : nil
      }
      result(nil)
    case "takeLaunchTap":
      dartListening = true
      let tap = pendingTap
      pendingTap = nil
      result(tap)
    case "showNotifications":
      showLocal(call.arguments as? [String: Any])
      result(nil)
    case "showDeviceNotice":
      showDeviceNotice(call.arguments as? [String: Any])
      result(nil)
    case "clearDeviceNotice":
      if let notice = call.arguments as? String {
        center.removeDeliveredNotifications(withIdentifiers: [Self.devicePrefix + notice])
      }
      result(nil)
    case "showPetNudge":
      petNudge(call.arguments as? String, at: nil)
      result(nil)
    case "schedulePetNudge":
      let arguments = call.arguments as? [String: Any]
      petNudge(
        arguments?["text"] as? String,
        at: (arguments?["atMs"] as? NSNumber)?.doubleValue)
      result(nil)
    case "cancelPetNudge":
      center.removePendingNotificationRequests(withIdentifiers: [Self.petScheduledIdentifier])
      result(nil)
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  /// macOS asks once; later calls report the setting.
  private func ensurePermission(_ result: @escaping FlutterResult) {
    let center = UNUserNotificationCenter.current()
    center.getNotificationSettings { settings in
      switch settings.authorizationStatus {
      case .notDetermined:
        center.requestAuthorization(options: [.alert, .sound, .badge]) { granted, _ in
          DispatchQueue.main.async { result(granted) }
        }
      case .authorized, .provisional:
        DispatchQueue.main.async { result(true) }
      default:
        DispatchQueue.main.async { result(false) }
      }
    }
  }

  /// One local notification with the combined line, replacing the last one.
  private func showLocal(_ arguments: [String: Any]?) {
    let combined = arguments?["combined"] as? String ?? ""
    guard !combined.isEmpty else { return }
    let content = UNMutableNotificationContent()
    content.body = combined
    content.sound = .default
    if let badge = arguments?["badge"] as? Int { content.badge = NSNumber(value: badge) }
    if let chat = arguments?["singleChatId"] as? Int {
      content.userInfo["chatId"] = chat
      content.threadIdentifier = "chat-\(chat)"
    }
    UNUserNotificationCenter.current().add(
      UNNotificationRequest(identifier: Self.localIdentifier, content: content, trigger: nil))
  }

  /// One device notice, replacing the one for the same subject. A click opens the
  /// screen that answers it.
  private func showDeviceNotice(_ arguments: [String: Any]?) {
    guard let notice = arguments?["notice"] as? String,
      let text = arguments?["text"] as? String, !text.isEmpty
    else { return }
    let content = UNMutableNotificationContent()
    content.body = text
    content.sound = .default
    content.userInfo["notice"] = notice
    UNUserNotificationCenter.current().add(
      UNNotificationRequest(
        identifier: Self.devicePrefix + notice, content: content, trigger: nil))
  }

  private func clearConversation(_ chat: Int?) {
    guard let chat else { return }
    let center = UNUserNotificationCenter.current()
    center.getDeliveredNotifications { delivered in
      let ids = delivered
        .filter { $0.request.content.threadIdentifier == "chat-\(chat)" }
        .map { $0.request.identifier }
      center.removeDeliveredNotifications(withIdentifiers: ids)
    }
  }

  private func petNudge(_ text: String?, at atMs: Double?) {
    guard let text, !text.isEmpty else { return }
    let content = UNMutableNotificationContent()
    content.body = text
    content.sound = .default
    var trigger: UNNotificationTrigger?
    var identifier = Self.petNowIdentifier
    if let atMs {
      let seconds = atMs / 1000 - Date().timeIntervalSince1970
      guard seconds > 1 else { return }
      trigger = UNTimeIntervalNotificationTrigger(timeInterval: seconds, repeats: false)
      identifier = Self.petScheduledIdentifier
    }
    UNUserNotificationCenter.current().add(
      UNNotificationRequest(identifier: identifier, content: content, trigger: trigger))
  }

  // The app posts only once its window is not in front, but macOS may still
  // count it as active, so its own notifications are always shown. A device
  // notice may come while the window is in use, and is only listed then.
  func userNotificationCenter(
    _ center: UNUserNotificationCenter,
    willPresent notification: UNNotification,
    withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
  ) {
    let quiet = notification.request.identifier.hasPrefix(Self.devicePrefix) && NSApp.isActive
    completionHandler(quiet ? [.list] : [.banner, .list, .sound, .badge])
  }

  // A click brings the window forward and opens the conversation.
  func userNotificationCenter(
    _ center: UNUserNotificationCenter,
    didReceive response: UNNotificationResponse,
    withCompletionHandler completionHandler: @escaping () -> Void
  ) {
    let info = response.notification.request.content.userInfo
    let chat = (info["chatId"] as? NSNumber)?.intValue
    let notice = info["notice"] as? String
    DispatchQueue.main.async {
      NSApp.activate(ignoringOtherApps: true)
      for window in NSApp.windows where window is MainFlutterWindow {
        window.makeKeyAndOrderFront(nil)
        break
      }
      if self.dartListening {
        self.channel?.invokeMethod(
          "notificationTapped", arguments: notice.map { ["notice": $0] as Any } ?? chat)
      } else {
        self.pendingTap = [
          "chatId": chat as Any? ?? NSNull(), "groupId": NSNull(),
          "notice": notice as Any? ?? NSNull(),
        ]
      }
    }
    completionHandler()
  }
}
