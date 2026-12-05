import Cocoa
import FlutterMacOS
import ServiceManagement

class MainFlutterWindow: NSWindow {
  private var desktopChannel: FlutterMethodChannel?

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
    setUpDesktopChannel(flutterViewController)

    super.awakeFromNib()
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
