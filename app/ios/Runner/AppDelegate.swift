import AVFoundation
import Flutter
import UIKit
import UserNotifications

/// video-messages: Video normalization in a native plugin (design D3; spike S1).
/// The Rust core cannot transcode H.264 on a phone, so a gallery clip (or a
/// recording) is normalized here with AVFoundation to the 480p/~1 Mbps H.264/MP4
/// target, trimmed to the 30-second cap, and its first frame returned as RGBA for
/// the core's ThumbHash. The normalized file goes to the app's temp; Dart reads
/// its bytes, hands them to the core to encrypt, and deletes it. Nothing here
/// touches keys or ciphertext.
enum VideoNormalize {
  static let channelName = "chat.vyajena/video"

  static func handle(_ call: FlutterMethodCall, _ result: @escaping FlutterResult) {
    switch call.method {
    case "normalize":
      guard let args = call.arguments as? [String: Any],
        let path = args["path"] as? String
      else {
        result(FlutterError(code: "normalize", message: "no path", details: nil))
        return
      }
      let maxDurationMs = (args["maxDurationMs"] as? NSNumber)?.int64Value ?? 30_000
      normalize(path: path, maxDurationMs: maxDurationMs, result: result)
    case "frames":
      VideoFrames.handle(call, result)
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  private static func normalize(
    path: String, maxDurationMs: Int64, result: @escaping FlutterResult
  ) {
    let asset = AVURLAsset(url: URL(fileURLWithPath: path))
    // Trim to the 30-second cap from the start (the slider UI chooses the window
    // before this; absent one, the first 30 s).
    let cap = CMTime(value: maxDurationMs, timescale: 1000)
    let duration = asset.duration
    let end = CMTimeMinimum(duration, cap)
    let range = CMTimeRange(start: .zero, end: end)

    // 640x480 H.264 ≈ the 480p target; the exporter writes an MP4 (H.264 + AAC).
    guard
      let export = AVAssetExportSession(
        asset: asset, presetName: AVAssetExportPreset640x480)
    else {
      result(FlutterError(code: "normalize", message: "no exporter", details: nil))
      return
    }
    // Bake the capture rotation into the output pixels so every renderer shows the
    // clip upright without having to apply a display matrix. `video_player` does
    // not reliably apply it (iOS emits no rotationCorrection and the matrix does
    // not land on the Simulator), so a portrait clip left with a 90° tag plays
    // sideways. Rendering through a videoComposition that applies the source
    // `preferredTransform` produces upright pixels with an identity output
    // transform; the preset still downscales to the 480p target and encodes AAC.
    if let videoTrack = asset.tracks(withMediaType: .video).first,
      !videoTrack.preferredTransform.isIdentity
    {
      let transform = videoTrack.preferredTransform
      let displayRect = CGRect(origin: .zero, size: videoTrack.naturalSize)
        .applying(transform)
      let instruction = AVMutableVideoCompositionInstruction()
      instruction.timeRange = CMTimeRange(start: .zero, duration: asset.duration)
      let layer = AVMutableVideoCompositionLayerInstruction(assetTrack: videoTrack)
      layer.setTransform(transform, at: .zero)
      instruction.layerInstructions = [layer]
      let composition = AVMutableVideoComposition()
      composition.instructions = [instruction]
      // The upright (display) size; the preset downscales this to the 480p box.
      composition.renderSize = CGSize(
        width: abs(displayRect.width), height: abs(displayRect.height))
      composition.frameDuration = CMTime(value: 1, timescale: 30)
      export.videoComposition = composition
    }

    let outURL = URL(fileURLWithPath: NSTemporaryDirectory())
      .appendingPathComponent("vyajena-video-\(UUID().uuidString).mp4")
    export.outputURL = outURL
    export.outputFileType = .mp4
    export.timeRange = range
    export.shouldOptimizeForNetworkUse = true
    export.exportAsynchronously {
      if export.status != .completed {
        try? FileManager.default.removeItem(at: outURL)
        let message = export.error?.localizedDescription ?? "export failed"
        DispatchQueue.main.async {
          result(FlutterError(code: "normalize", message: message, details: nil))
        }
        return
      }
      let out = AVURLAsset(url: outURL)
      let track = out.tracks(withMediaType: .video).first
      let size = track?.naturalSize.applying(track!.preferredTransform) ?? .zero
      let width = Int(abs(size.width))
      let height = Int(abs(size.height))
      let durationMs = Int(CMTimeGetSeconds(out.duration) * 1000)
      let frame = firstFrame(out)
      DispatchQueue.main.async {
        result([
          "path": outURL.path,
          "durationMs": durationMs,
          "width": width,
          "height": height,
          "frameRgba": frame.map { FlutterStandardTypedData(bytes: $0.rgba) } as Any,
          "frameWidth": frame?.width ?? 0,
          "frameHeight": frame?.height ?? 0,
        ])
      }
    }
  }

  /// The clip's first frame as RGBA, scaled so its long edge is at most 160 px
  /// (the core scales it down to ~100 for the ThumbHash anyway), to keep the
  /// bytes that cross the channel small.
  private static func firstFrame(_ asset: AVAsset)
    -> (rgba: Data, width: Int, height: Int)?
  {
    let generator = AVAssetImageGenerator(asset: asset)
    generator.appliesPreferredTrackTransform = true
    generator.maximumSize = CGSize(width: 160, height: 160)
    guard let cg = try? generator.copyCGImage(at: .zero, actualTime: nil) else {
      return nil
    }
    let width = cg.width
    let height = cg.height
    var rgba = Data(count: width * height * 4)
    let colorSpace = CGColorSpaceCreateDeviceRGB()
    let ok = rgba.withUnsafeMutableBytes { raw -> Bool in
      guard
        let context = CGContext(
          data: raw.baseAddress, width: width, height: height, bitsPerComponent: 8,
          bytesPerRow: width * 4, space: colorSpace,
          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
      else { return false }
      context.draw(cg, in: CGRect(x: 0, y: 0, width: width, height: height))
      return true
    }
    return ok ? (rgba, width, height) : nil
  }
}

/// Background time for finishing a send (app-ui: Finish sends in the
/// background; change finish-sends-in-background D3). `begin` asks iOS for a
/// short window after the app is paused (about 30 seconds); `end` gives it back;
/// when iOS ends it first, Dart is told with `expired` and stops the core.
enum BackgroundTask {
  static let channelName = "vyajena/background"
  static var channel: FlutterMethodChannel?
  private static var task: UIBackgroundTaskIdentifier = .invalid

  static func handle(_ call: FlutterMethodCall, _ result: @escaping FlutterResult) {
    switch call.method {
    case "begin":
      if task == .invalid {
        task = UIApplication.shared.beginBackgroundTask(withName: "finish-sends") {
          channel?.invokeMethod("expired", arguments: nil)
          end()
        }
      }
      result(nil)
    case "end":
      end()
      result(nil)
    case "protectedDataAvailable":
      // The core's database is NSFileProtectionComplete: unreadable while the
      // device is locked (change ios-stop-core-when-locked).
      result(UIApplication.shared.isProtectedDataAvailable)
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  static func end() {
    if task != .invalid {
      UIApplication.shared.endBackgroundTask(task)
      task = .invalid
    }
  }

  /// Tell Dart when the device locks (change ios-stop-core-when-locked). iOS then
  /// makes the NSFileProtectionComplete database unreadable, so the core must
  /// stop before its background tick touches it (SIGBUS otherwise). This warning
  /// fires a few seconds before the file pages are evicted, enough to stop.
  static func observeProtectedData() {
    guard !observing else { return }
    observing = true
    NotificationCenter.default.addObserver(
      forName: UIApplication.protectedDataWillBecomeUnavailableNotification,
      object: nil, queue: .main
    ) { _ in
      channel?.invokeMethod("locked", arguments: nil)
      end()
    }
  }

  private static var observing = false
}

@main
@objc class AppDelegate: FlutterAppDelegate, FlutterImplicitEngineDelegate {
  override func application(
    _ application: UIApplication,
    didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?
  ) -> Bool {
    let started = super.application(application, didFinishLaunchingWithOptions: launchOptions)
    // Taps on a notification come here (app-ui: A notification opens its
    // conversation); with no delegate iOS shows nothing while the app is in front.
    UNUserNotificationCenter.current().delegate = self
    return started
  }

  // The app is in front and connected: a server alert would only repeat the
  // screen. The app's own local notification is posted only once it has left
  // the screen, but iOS may still count it as in front while it leaves, so that
  // one is shown (change `notify-after-background`).
  override func userNotificationCenter(
    _ center: UNUserNotificationCenter,
    willPresent notification: UNNotification,
    withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
  ) {
    if notification.request.identifier == Push.localIdentifier
      || notification.request.identifier == Push.petNowIdentifier
    {
      completionHandler([.banner, .list, .sound, .badge])
    } else if notification.request.identifier.hasPrefix(Push.devicePrefix) {
      // Listed for later, never over the screen in use.
      completionHandler([.list])
    } else {
      completionHandler([])
    }
  }

  // A tap on a notification: open the conversation it is for.
  override func userNotificationCenter(
    _ center: UNUserNotificationCenter,
    didReceive response: UNNotificationResponse,
    withCompletionHandler completionHandler: @escaping () -> Void
  ) {
    Push.tapped(response.notification.request.content.userInfo)
    completionHandler()
  }

  // APNs hands over the device token (app-ui: Push notifications).
  override func application(
    _ application: UIApplication,
    didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data
  ) {
    Push.registered(deviceToken)
    super.application(application, didRegisterForRemoteNotificationsWithDeviceToken: deviceToken)
  }

  override func application(
    _ application: UIApplication,
    didFailToRegisterForRemoteNotificationsWithError error: Error
  ) {
    Push.failed()
    super.application(application, didFailToRegisterForRemoteNotificationsWithError: error)
  }

  func didInitializeImplicitFlutterEngine(_ engineBridge: FlutterImplicitEngineBridge) {
    GeneratedPluginRegistrant.register(with: engineBridge.pluginRegistry)
    let channel = FlutterMethodChannel(
      name: CoreDataDir.channel,
      binaryMessenger: engineBridge.applicationRegistrar.messenger())
    channel.setMethodCallHandler { call, result in
      switch call.method {
      case "dataDir":
        do {
          result(try CoreDataDir.prepare().path)
        } catch {
          result(FlutterError(code: "dataDir", message: error.localizedDescription, details: nil))
        }
      case "deviceModel":
        result(DeviceModel.identifier)
      case "relaxDbShm":
        do {
          try CoreDataDir.relaxShmProtection()
          result(nil)
        } catch {
          result(FlutterError(code: "relaxDbShm", message: error.localizedDescription, details: nil))
        }
      case "share":
        guard let args = call.arguments as? [String: Any], let text = args["text"] as? String
        else {
          result(FlutterError(code: "share", message: "no text", details: nil))
          return
        }
        ShareSheet.present(text)
        result(nil)
      case "takeInitialShare":
        // Drain any item the share extension left in the App Group. Called by
        // Dart at startup and on resume; the extension foregrounds the app, so
        // the next active cycle picks the item up (change `message-actions-share`).
        result(SharedInbox.drain())
      default:
        result(FlutterMethodNotImplemented)
      }
    }
    let push = FlutterMethodChannel(
      name: Push.channelName,
      binaryMessenger: engineBridge.applicationRegistrar.messenger())
    Push.channel = push
    push.setMethodCallHandler(Push.handle)
    let background = FlutterMethodChannel(
      name: BackgroundTask.channelName,
      binaryMessenger: engineBridge.applicationRegistrar.messenger())
    BackgroundTask.channel = background
    background.setMethodCallHandler(BackgroundTask.handle)
    BackgroundTask.observeProtectedData()
    let sticker = FlutterMethodChannel(
      name: Sticker.channelName,
      binaryMessenger: engineBridge.applicationRegistrar.messenger())
    sticker.setMethodCallHandler(Sticker.handle)
    let video = FlutterMethodChannel(
      name: VideoNormalize.channelName,
      binaryMessenger: engineBridge.applicationRegistrar.messenger())
    video.setMethodCallHandler(VideoNormalize.handle)
    let gallery = FlutterMethodChannel(
      name: Gallery.channelName,
      binaryMessenger: engineBridge.applicationRegistrar.messenger())
    gallery.setMethodCallHandler(Gallery.handle)
  }
}

/// APNs for the app (app-ui: Push notifications; push design D8, D9): no
/// Firebase. The server sends a visible alert with the fixed text "New message",
/// `mutable-content` and the device's queued count; iOS shows it after the
/// Notification Service Extension has worded it ("3 new messages") and given it
/// the theme's sound. A tap opens the conversation it is for.
/// While the app is in front no alert is shown: it is connected.
enum Push {
  /// The App Group the app and its notification extension share, and the key of
  /// the line older versions saved for the extension (now only removed).
  static let group = "group.com.purplechaamba.vyajena"
  static let snapshotKey = "wakeSnapshot"
  /// The theme's notification sound: a key of `receiveSounds`, or anything
  /// else for the system's (see NotificationService).
  static let soundKey = "notificationSound"
  /// arcade-sounds: the bundled receive sounds (CAF, < 30 s), in the app bundle
  /// and the App Group's Library/Sounds so the extension can play them too. Added
  /// to the Runner and NotificationService targets' bundle resources in Xcode.
  static let receiveSounds = ["arcade": "arcade_recv.caf", "bouncy": "bouncy_recv.caf"]
  /// The id of the app's own local notification; a newer one replaces it.
  static let localIdentifier = "vyajena.local"
  /// The tap that launched the app, until Dart asks; after that taps go straight
  /// to Dart.
  private static var pendingTap: [String: Any]?
  private static var dartListening = false

  static let channelName = "vyajena/push"
  static var channel: FlutterMethodChannel?
  /// The APNs token as hex, once iOS gave one this launch.
  private static var token: String?
  private static var waiting: [FlutterResult] = []

  static func handle(_ call: FlutterMethodCall, _ result: @escaping FlutterResult) {
    switch call.method {
    case "ensurePermission":
      ensurePermission(result)
    case "token":
      requestToken(result)
    case "deleteToken":
      UIApplication.shared.unregisterForRemoteNotifications()
      token = nil
      result(nil)
    case "clearNotifications":
      UNUserNotificationCenter.current().removeAllDeliveredNotifications()
      result(nil)
    case "clearConversation":
      clearConversation(call.arguments as? Int)
      result(nil)
    case "saveSnapshot":
      saveSnapshot(call.arguments as? [String: Any])
      result(nil)
    case "saveNotificationSound":
      saveNotificationSound(call.arguments as? String ?? "none")
      result(nil)
    case "takeLaunchTap":
      dartListening = true
      let tap = pendingTap
      pendingTap = nil
      result(tap)
    // A message the app received in the background, while still connected, so
    // the server sent no alert (change `notify-after-background`).
    case "showNotifications":
      showLocal(call.arguments as? [String: Any])
      result(nil)
    // The opt-in pet nudge (change `activity-pet-health`): a local notification,
    // now or at the day the pet turns hungry from inactivity. No server push.
    case "showDeviceNotice":
      showDeviceNotice(call.arguments as? [String: Any])
      result(nil)
    case "clearDeviceNotice":
      if let notice = call.arguments as? String {
        UNUserNotificationCenter.current().removeDeliveredNotifications(
          withIdentifiers: [devicePrefix + notice])
      }
      result(nil)
    case "saveLastConnected":
      LastConnected.save(
        ms: (call.arguments as? NSNumber)?.doubleValue, in: UserDefaults(suiteName: group))
      result(nil)
    case "showPetNudge":
      petNudge(call.arguments as? String, at: nil)
      result(nil)
    case "schedulePetNudge":
      let arguments = call.arguments as? [String: Any]
      let atMs = (arguments?["atMs"] as? NSNumber)?.doubleValue
      petNudge(arguments?["text"] as? String, at: atMs)
      result(nil)
    case "cancelPetNudge":
      UNUserNotificationCenter.current().removePendingNotificationRequests(
        withIdentifiers: [petScheduledIdentifier])
      result(nil)
    // iOS shows the server's alert for a wake itself; the extension rewrites it.
    case "wakeDone":
      result(nil)
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  /// Whether iOS must be asked: never answered, or allowed before the app used
  /// the badge (iOS then adds it). A badge the user switched off is `disabled`.
  static func mustAsk(_ status: UNAuthorizationStatus, badge: UNNotificationSetting) -> Bool {
    status == .notDetermined || (status == .authorized && badge == .notSupported)
  }

  /// iOS itself asks only once per install; later calls report the setting.
  private static func ensurePermission(_ result: @escaping FlutterResult) {
    let center = UNUserNotificationCenter.current()
    center.getNotificationSettings { settings in
      if mustAsk(settings.authorizationStatus, badge: settings.badgeSetting) {
        center.requestAuthorization(options: [.alert, .sound, .badge]) { granted, _ in
          DispatchQueue.main.async { result(granted) }
        }
        return
      }
      switch settings.authorizationStatus {
      case .authorized, .provisional, .ephemeral:
        DispatchQueue.main.async { result(true) }
      default:
        DispatchQueue.main.async { result(false) }
      }
    }
  }

  private static func requestToken(_ result: @escaping FlutterResult) {
    if let token {
      result(token)
      return
    }
    waiting.append(result)
    UIApplication.shared.registerForRemoteNotifications()
    // No answer (no network, simulator without APNs): try again next connect.
    DispatchQueue.main.asyncAfter(deadline: .now() + 15) { answer(nil) }
  }

  static func registered(_ deviceToken: Data) {
    let hex = deviceToken.map { String(format: "%02x", $0) }.joined()
    let rotated = token != nil && token != hex
    token = hex
    answer(hex)
    if rotated { channel?.invokeMethod("tokenChanged", arguments: hex) }
  }

  static func failed() { answer(nil) }

  /// app-ui: A notification opens its conversation. The extension put the
  /// conversation's id in `userInfo` when exactly one was involved.
  /// A game push carries its game group's id instead (game-push: A game push
  /// opens its game group).
  static func tapped(_ userInfo: [AnyHashable: Any]) {
    let chat = (userInfo["chatId"] as? NSNumber)?.intValue
    let group = userInfo["groupId"] as? String
    let notice = userInfo["notice"] as? String
    if dartListening {
      if let notice {
        channel?.invokeMethod("notificationTapped", arguments: ["notice": notice])
      } else if let group {
        channel?.invokeMethod("notificationTapped", arguments: ["groupId": group])
      } else {
        channel?.invokeMethod("notificationTapped", arguments: chat)
      }
    } else {
      pendingTap = [
        "chatId": chat as Any? ?? NSNull(),
        "groupId": group as Any? ?? NSNull(),
        "notice": notice as Any? ?? NSNull(),
      ]
    }
  }

  /// Removes the delivered alerts of one conversation (the extension groups them
  /// by thread).
  private static func clearConversation(_ chat: Int?) {
    guard let chat else { return }
    let center = UNUserNotificationCenter.current()
    center.getDeliveredNotifications { delivered in
      let ids = delivered
        .filter { $0.request.content.threadIdentifier == "chat-\(chat)" }
        .map { $0.request.identifier }
      center.removeDeliveredNotifications(withIdentifiers: ids)
    }
  }

  /// What the id of a device notice starts with (change
  /// `quiet-devices-self-rejoin`).
  static let devicePrefix = "devices-"

  /// Posts one device notice, replacing the one for the same subject. A tap opens
  /// the screen that answers it.
  private static func showDeviceNotice(_ arguments: [String: Any]?) {
    guard let notice = arguments?["notice"] as? String,
      let text = arguments?["text"] as? String, !text.isEmpty
    else { return }
    let content = UNMutableNotificationContent()
    content.body = text
    content.sound = .default
    content.userInfo["notice"] = notice
    UNUserNotificationCenter.current().add(
      UNNotificationRequest(
        identifier: devicePrefix + notice, content: content, trigger: nil))
  }

  static let petNowIdentifier = "pet-nudge"
  static let petScheduledIdentifier = "pet-nudge-scheduled"

  /// Posts one pet nudge now, or schedules the one for `atMs` (epoch
  /// milliseconds), replacing the last scheduled one.
  private static func petNudge(_ text: String?, at atMs: Double?) {
    guard let text = text, !text.isEmpty else { return }
    let content = UNMutableNotificationContent()
    content.body = text
    content.sound = .default
    var trigger: UNNotificationTrigger?
    var identifier = petNowIdentifier
    if let atMs = atMs {
      let seconds = atMs / 1000 - Date().timeIntervalSince1970
      guard seconds > 1 else { return }
      trigger = UNTimeIntervalNotificationTrigger(timeInterval: seconds, repeats: false)
      identifier = petScheduledIdentifier
    }
    UNUserNotificationCenter.current().add(
      UNNotificationRequest(identifier: identifier, content: content, trigger: trigger))
  }

  /// Posts one local notification with the combined line (a type and a count; no
  /// sender, no text), replacing the last one, and sets the badge. A tap opens
  /// the one conversation it names, like an enriched server alert.
  private static func showLocal(_ arguments: [String: Any]?) {
    let combined = arguments?["combined"] as? String ?? ""
    guard !combined.isEmpty else { return }
    let content = UNMutableNotificationContent()
    content.body = combined
    // arcade-sounds: the theme's receive sound, else the system default.
    content.sound =
      receiveSounds[arguments?["sound"] as? String ?? ""]
      .map { UNNotificationSound(named: UNNotificationSoundName($0)) } ?? .default
    if let badge = arguments?["badge"] as? Int { content.badge = NSNumber(value: badge) }
    if let chat = arguments?["singleChatId"] as? Int {
      content.userInfo["chatId"] = chat
      content.threadIdentifier = "chat-\(chat)"
    }
    let request = UNNotificationRequest(identifier: localIdentifier, content: content, trigger: nil)
    UNUserNotificationCenter.current().add(request)
  }

  /// Sets the app-icon badge and saves its number for the extension.
  /// The extension words a closed-app alert from the
  /// push's own queued count now, so the line the app used to save for it
  /// (`wakeSnapshot`) is only removed.
  private static func saveSnapshot(_ arguments: [String: Any]?) {
    let badge = arguments?["badge"] as? Int ?? 0
    let defaults = UserDefaults(suiteName: group)
    defaults?.removeObject(forKey: snapshotKey)
    UnreadBadge.saveUnread(badge, in: defaults)
    DispatchQueue.main.async {
      if #available(iOS 16.0, *) {
        UNUserNotificationCenter.current().setBadgeCount(badge)
      } else {
        UIApplication.shared.applicationIconBadgeNumber = badge
      }
    }
  }

  /// arcade-sounds: Sounds follow the theme. The sound the extension
  /// gives a closed-app alert, saved on start and on every theme change; it
  /// does not depend on `wakeSnapshot`, which is gone when nothing is unread.
  private static func saveNotificationSound(_ theme: String) {
    UserDefaults(suiteName: group)?.set(theme, forKey: soundKey)
    if let sound = receiveSounds[theme] { shareReceiveSound(sound) }
  }

  /// Copies a receive sound into the App Group's Library/Sounds, one of the
  /// places iOS looks for a notification sound, once.
  private static func shareReceiveSound(_ sound: String) {
    let files = FileManager.default
    guard
      let source = Bundle.main.url(forResource: sound, withExtension: nil),
      let container = files.containerURL(forSecurityApplicationGroupIdentifier: group)
    else { return }
    let sounds = container.appendingPathComponent("Library/Sounds", isDirectory: true)
    let target = sounds.appendingPathComponent(sound)
    if files.fileExists(atPath: target.path) { return }
    try? files.createDirectory(at: sounds, withIntermediateDirectories: true)
    try? files.copyItem(at: source, to: target)
  }

  private static func answer(_ value: String?) {
    let results = waiting
    waiting = []
    for result in results { result(value) }
  }
}

/// What the share extension left in the App Group (app-ui: Vyajena is a share
/// target). Dart takes it at startup and on each resume, opens the chat picker
/// and sends it through the core.
enum SharedInbox {
  /// Takes the waiting item, returning the Dart payload map (`{type: "text",
  /// text: ...}` or `{type: "image", bytes: <Data>}`), or nil if there is none or
  /// it waited too long. While the phone is locked it cannot be read and stays.
  static func drain() -> [String: Any]? {
    guard let folder = SharedFolder.url,
      let data = try? Data(contentsOf: SharedFolder.manifest(in: folder))
    else { return nil }
    defer { SharedFolder.remove() }
    guard let item = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
      let at = item["at"] as? TimeInterval,
      abs(Date().timeIntervalSince1970 - at) <= SharedFolder.maxAge
    else { return nil }
    switch item["type"] as? String {
    case "text":
      return (item["text"] as? String).map { ["type": "text", "text": $0] }
    case "image":
      return (try? Data(contentsOf: SharedFolder.picture(in: folder))).map {
        ["type": "image", "bytes": FlutterStandardTypedData(bytes: $0)]
      }
    default:
      return nil
    }
  }
}

/// The system share sheet for an invite, link request or link approval the
/// user chose to share (flutter-app design D5). Never message text.
enum ShareSheet {
  static func present(_ text: String) {
    let root = UIApplication.shared.connectedScenes
      .compactMap { ($0 as? UIWindowScene)?.keyWindow }
      .first?.rootViewController
    guard let root else { return }
    var top = root
    while let presented = top.presentedViewController { top = presented }
    let sheet = UIActivityViewController(activityItems: [text], applicationActivities: nil)
    // iPad shows the sheet as a popover, which needs an anchor.
    sheet.popoverPresentationController?.sourceView = top.view
    sheet.popoverPresentationController?.sourceRect = CGRect(
      x: top.view.bounds.midX, y: top.view.bounds.midY, width: 0, height: 0)
    top.present(sheet, animated: true)
  }
}

/// app-ui: Your devices. What Apple calls this device ("iPad13,4"), which the core
/// turns into the name it has until its user names it. Never the device's own
/// name, which often holds its owner's.
enum DeviceModel {
  static var identifier: String {
    if let simulated = ProcessInfo.processInfo.environment["SIMULATOR_MODEL_IDENTIFIER"] {
      return simulated
    }
    var system = utsname()
    uname(&system)
    return withUnsafeBytes(of: system.machine) { raw in
      String(decoding: raw.prefix(while: { $0 != 0 }), as: UTF8.self)
    }
  }
}

/// The folder the Rust core keeps its database in (app-ui: Data on the
/// phone): Application Support/core, private to the app, excluded from
/// iCloud backup, and NSFileProtectionComplete for the folder and every
/// file in it (files the core creates later inherit the folder's class).
/// Keys are not here: the core keeps them in the iOS Keychain.
enum CoreDataDir {
  static let channel = "vyajena/platform"

  static func prepare() throws -> URL {
    let files = FileManager.default
    var dir = try files.url(
      for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true
    ).appendingPathComponent("core", isDirectory: true)
    try files.createDirectory(
      at: dir, withIntermediateDirectories: true,
      attributes: [.protectionKey: FileProtectionType.complete])
    var values = URLResourceValues()
    values.isExcludedFromBackup = true
    try dir.setResourceValues(values)
    try files.setAttributes([.protectionKey: FileProtectionType.complete], ofItemAtPath: dir.path)
    for name in try files.contentsOfDirectory(atPath: dir.path) {
      try files.setAttributes(
        [.protectionKey: FileProtectionType.complete],
        ofItemAtPath: dir.appendingPathComponent(name).path)
    }
    return dir
  }

  /// Relax ONLY the WAL `-shm` wal-index file(s) in the core folder to
  /// `NSFileProtectionCompleteUntilFirstUserAuthentication`, so the core's
  /// background SQLite tick does not fault (SIGBUS) when it pages in that
  /// memory-mapped file while the device is locked (change `lock-safe-db-reads`).
  /// The `-shm` is a transient index that holds no message content and SQLite
  /// rebuilds it, so this does NOT weaken at-rest protection: the database and
  /// its `-wal` stay `NSFileProtectionComplete`. Dart calls this after every
  /// `Core.open`, which is the only place the Rust core (re)enters WAL mode and
  /// so the only place the `-shm` is (re)created, giving the guarantee that the
  /// class is applied on every creation (app-ui: Data on the phone).
  static func relaxShmProtection() throws {
    let files = FileManager.default
    let dir = try files.url(
      for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true
    ).appendingPathComponent("core", isDirectory: true)
    for name in (try? files.contentsOfDirectory(atPath: dir.path)) ?? []
    where name.hasSuffix("-shm") {
      try files.setAttributes(
        [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication],
        ofItemAtPath: dir.appendingPathComponent(name).path)
    }
  }
}
