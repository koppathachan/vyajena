import UserNotifications
import XCTest

@testable import Runner

private final class FakeCenter: AlertCenter {
  var added: [UNNotificationRequest] = []
  var pending: Set<String> = []
  var answers = true

  func add(
    _ request: UNNotificationRequest, withCompletionHandler completionHandler: ((Error?) -> Void)?
  ) {
    added.append(request)
    pending.insert(request.identifier)
    if answers { completionHandler?(nil) }
  }

  func removePendingNotificationRequests(withIdentifiers identifiers: [String]) {
    pending.subtract(identifiers)
  }
}

class RunnerTests: XCTestCase {
  private func alert() -> UNMutableNotificationContent {
    let content = UNMutableNotificationContent()
    content.body = "5 new messages"
    content.sound = .default
    content.badge = 5
    content.userInfo = ["chatId": 7, "queued": 5]
    return content
  }

  private func defaults() -> UserDefaults {
    let name = "RunnerTests-\(UUID().uuidString)"
    addTeardownBlock { UserDefaults().removePersistentDomain(forName: name) }
    return UserDefaults(suiteName: name)!
  }

  // spec: local-notifications/a-missed-alert-comes-once-more-in-the-morning
  func testResendsTheSameAlertOnceInItsPlace() throws {
    let center = FakeCenter()
    let done = expectation(description: "done")
    MissedAlert.resend(alert(), as: MissedAlert.pushIdentifier, on: center) { done.fulfill() }
    wait(for: [done], timeout: 1)

    XCTAssertEqual(center.added.count, 1)
    let request = try XCTUnwrap(center.added.first)
    XCTAssertEqual(request.identifier, "wake")
    XCTAssertEqual(request.content.body, "5 new messages")
    XCTAssertEqual(request.content.sound, .default)
    XCTAssertEqual(request.content.badge, 5)
    XCTAssertEqual(request.content.userInfo as? [String: Int], ["chatId": 7])
    let trigger = try XCTUnwrap(request.trigger as? UNCalendarNotificationTrigger)
    XCTAssertFalse(trigger.repeats)
    let next = try XCTUnwrap(trigger.nextTriggerDate())
    XCTAssertGreaterThan(next, Date())
    XCTAssertLessThanOrEqual(next.timeIntervalSinceNow, 25 * 3600)
    XCTAssertEqual(Calendar.current.component(.hour, from: next), 10)
    XCTAssertEqual(Calendar.current.component(.minute, from: next), 0)
  }

  // spec: local-notifications/a-missed-alert-comes-once-more-in-the-morning
  func testANewAlertReplacesTheWaitingResend() {
    let center = FakeCenter()
    MissedAlert.resend(alert(), as: MissedAlert.pushIdentifier, on: center)
    MissedAlert.resend(alert(), as: MissedAlert.localIdentifier, on: center)
    XCTAssertEqual(center.pending, [MissedAlert.localIdentifier])
  }

  // spec: local-notifications/a-missed-alert-comes-once-more-in-the-morning
  func testNotDoneUntilIosAnswers() {
    let center = FakeCenter()
    center.answers = false
    let done = expectation(description: "done")
    done.isInverted = true
    MissedAlert.resend(alert(), as: MissedAlert.pushIdentifier, on: center) { done.fulfill() }
    wait(for: [done], timeout: 0.2)
  }

  // spec: local-notifications/a-missed-alert-comes-once-more-in-the-morning
  func testCancelLeavesNoResend() {
    let center = FakeCenter()
    MissedAlert.resend(alert(), as: MissedAlert.pushIdentifier, on: center)
    MissedAlert.cancel(on: center)
    XCTAssertEqual(center.pending, [])
  }

  // spec: local-notifications/the-app-icon-counts-messages-that-arrive-while-the-app-is-closed
  func testIconCountsSavedUnreadPlusQueued() {
    let defaults = defaults()
    XCTAssertEqual(MissedAlert.badge(queued: 5, in: defaults), 5)
    MissedAlert.saveUnread(2, in: defaults)
    XCTAssertEqual(MissedAlert.badge(queued: 3, in: defaults), 5)
    MissedAlert.saveUnread(0, in: defaults)
    XCTAssertEqual(MissedAlert.badge(queued: 1, in: defaults), 1)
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
