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

  // spec: local-notifications/the-app-icon-counts-messages-that-arrive-while-the-app-is-closed
  func testAsksAgainOnlyForAMissingBadge() {
    XCTAssertTrue(Push.mustAsk(.notDetermined, badge: .notSupported))
    XCTAssertTrue(Push.mustAsk(.authorized, badge: .notSupported))
    XCTAssertFalse(Push.mustAsk(.authorized, badge: .enabled))
    XCTAssertFalse(Push.mustAsk(.authorized, badge: .disabled))
    XCTAssertFalse(Push.mustAsk(.denied, badge: .notSupported))
  }
}
