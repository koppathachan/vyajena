import UIKit
import UserNotifications
import XCTest

@testable import Runner

class RunnerTests: XCTestCase {
  private func defaults() -> UserDefaults {
    let name = "RunnerTests-\(UUID().uuidString)"
    addTeardownBlock { UserDefaults().removePersistentDomain(forName: name) }
    return UserDefaults(suiteName: name)!
  }

  // spec: local-notifications/the-app-icon-counts-messages-that-arrive-while-the-app-is-closed
  func testIconCountsSavedUnreadPlusQueued() {
    let defaults = defaults()
    XCTAssertEqual(UnreadBadge.badge(queued: 5, in: defaults), 5)
    UnreadBadge.saveUnread(2, in: defaults)
    XCTAssertEqual(UnreadBadge.badge(queued: 3, in: defaults), 5)
    UnreadBadge.saveUnread(0, in: defaults)
    XCTAssertEqual(UnreadBadge.badge(queued: 1, in: defaults), 1)
  }

  // spec: device-pause/nudge-a-quiet-device
  func testReminderOnlyAfterAWeekWithoutAConnection() {
    let defaults = defaults()
    let now = Date(timeIntervalSince1970: 1_800_000_000)
    XCTAssertNil(LastConnected.reminder(in: defaults, now: now))
    let week = 7.0 * 24 * 60 * 60
    LastConnected.save(ms: (now.timeIntervalSince1970 - week + 1) * 1000, in: defaults)
    XCTAssertNil(LastConnected.reminder(in: defaults, now: now))
    LastConnected.save(ms: (now.timeIntervalSince1970 - week) * 1000, in: defaults)
    XCTAssertEqual(
      LastConnected.reminder(in: defaults, now: now),
      "Open the app to keep this device connected")
    LastConnected.save(ms: nil, in: defaults)
    XCTAssertNil(LastConnected.reminder(in: defaults, now: now))
  }

  // spec: app-ui/your-devices
  func testModelIsAnIdentifierNotTheDeviceName() {
    XCTAssertTrue(DeviceModel.identifier.contains(","))
    XCTAssertNotEqual(DeviceModel.identifier, UIDevice.current.name)
  }

  // spec: local-notifications/the-app-icon-counts-messages-that-arrive-while-the-app-is-closed
  func testAsksAgainOnlyForAMissingBadge() {
    XCTAssertTrue(Push.mustAsk(.notDetermined, badge: .notSupported))
    XCTAssertTrue(Push.mustAsk(.authorized, badge: .notSupported))
    XCTAssertFalse(Push.mustAsk(.authorized, badge: .enabled))
    XCTAssertFalse(Push.mustAsk(.authorized, badge: .disabled))
    XCTAssertFalse(Push.mustAsk(.denied, badge: .notSupported))
  }
}
