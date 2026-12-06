import Cocoa
import FlutterMacOS

// desktop-macos-shell (Menu-bar presence and launch-at-login): the macOS app
// keeps running — and so keeps its one engine connection open — when the main
// window is closed. A menu-bar item reopens the window and offers Quit. The
// window itself is not released on close (see MainFlutterWindow), so the Flutter
// engine and the Rust core's connection survive with no window on screen.
@main
class AppDelegate: FlutterAppDelegate {
  private var statusItem: NSStatusItem?

  override func applicationDidFinishLaunching(_ notification: Notification) {
    setUpStatusItem()
    super.applicationDidFinishLaunching(notification)
  }

  // Keep the app (and the live connection) running when the last window closes.
  override func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
    return false
  }

  // Clicking the Dock icon with no visible window reopens the main window.
  override func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
    if !flag { showMainWindow() }
    return true
  }

  override func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool {
    return true
  }

  private func setUpStatusItem() {
    let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    if let button = item.button {
      button.image = NSImage(
        systemSymbolName: "bubble.left.and.bubble.right",
        accessibilityDescription: "Vyajena")
      if button.image == nil { button.title = "Vyajena" }
    }
    let menu = NSMenu()
    menu.addItem(
      NSMenuItem(
        title: "Open Vyajena", action: #selector(showMainWindow), keyEquivalent: ""))
    menu.addItem(NSMenuItem.separator())
    menu.addItem(
      NSMenuItem(
        title: "Quit Vyajena", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q"))
    item.menu = menu
    statusItem = item
  }

  @objc private func showMainWindow() {
    NSApp.activate(ignoringOtherApps: true)
    for window in NSApp.windows where window is MainFlutterWindow {
      window.makeKeyAndOrderFront(nil)
      return
    }
  }
}
