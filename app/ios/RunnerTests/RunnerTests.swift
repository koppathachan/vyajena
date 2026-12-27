import UserNotifications
import XCTest

@testable import Runner

private final class FakeCenter: ReminderCenter {
  var added: [UNNotificationRequest] = []
  var removed: [String] = []
  var answers = true

  func add(
    _ request: UNNotificationRequest, withCompletionHandler completionHandler: ((Error?) -> Void)?
  ) {
    added.append(request)
    if answers { completionHandler?(nil) }
  }

  func removePendingNotificationRequests(withIdentifiers identifiers: [String]) {
    removed += identifiers
  }
}

class RunnerTests: XCTestCase {
  private func alert() -> UNMutableNotificationContent {
    let content = UNMutableNotificationContent()
    content.body = "5 new messages"
    content.sound = .default
    content.badge = 5
    content.threadIdentifier = MessageReminders.thread
    content.userInfo = ["chatId": 7, "queued": 5]
    return content
  }

  private func defaults() -> UserDefaults {
    let name = "RunnerTests-\(UUID().uuidString)"
    addTeardownBlock { UserDefaults().removePersistentDomain(forName: name) }
    return UserDefaults(suiteName: name)!
  }

  // spec: local-notifications/morning-reminders-until-the-app-is-opened
  func testRemindsEveryTenMinutesFromSevenToTen() {
    let times = MessageReminders.steps.map { ($0.hour ?? -1) * 60 + ($0.minute ?? -1) }
    XCTAssertEqual(times, Array(stride(from: 420, through: 600, by: 10)))
    XCTAssertEqual(Set(MessageReminders.identifiers).count, 19)
  }

  // spec: local-notifications/morning-reminders-until-the-app-is-opened
  func testReminderIsASilentCopyThatComesOnce() throws {
    let center = FakeCenter()
    let done = expectation(description: "done")
    MessageReminders.schedule(like: alert(), on: center) { done.fulfill() }
    wait(for: [done], timeout: 1)

    XCTAssertEqual(center.added.map(\.identifier), MessageReminders.identifiers)
    for request in center.added {
      XCTAssertEqual(request.content.body, "5 new messages")
      XCTAssertNil(request.content.sound)
      XCTAssertEqual(request.content.badge, 5)
      XCTAssertEqual(request.content.threadIdentifier, MessageReminders.thread)
      XCTAssertEqual(request.content.userInfo as? [String: Int], ["chatId": 7])
      let trigger = try XCTUnwrap(request.trigger as? UNCalendarNotificationTrigger)
      XCTAssertFalse(trigger.repeats)
      let next = try XCTUnwrap(trigger.nextTriggerDate())
      XCTAssertGreaterThan(next, Date())
      XCTAssertLessThanOrEqual(next.timeIntervalSinceNow, 25 * 3600)
    }
  }

  // spec: local-notifications/morning-reminders-until-the-app-is-opened
  func testNotDoneUntilIosAnswers() {
    let center = FakeCenter()
    center.answers = false
    let done = expectation(description: "done")
    done.isInverted = true
    MessageReminders.schedule(like: alert(), on: center) { done.fulfill() }
    wait(for: [done], timeout: 0.2)
  }

  // spec: local-notifications/morning-reminders-until-the-app-is-opened
  func testCancelRemovesEveryReminderAndNothingElse() {
    let center = FakeCenter()
    MessageReminders.cancel(on: center)
    XCTAssertEqual(center.removed, MessageReminders.identifiers)
  }

  // spec: local-notifications/the-app-icon-counts-messages-that-arrive-while-the-app-is-closed
  func testIconCountsSavedUnreadPlusQueued() {
    let defaults = defaults()
    XCTAssertEqual(MessageReminders.badge(queued: 5, in: defaults), 5)
    MessageReminders.saveUnread(2, in: defaults)
    XCTAssertEqual(MessageReminders.badge(queued: 3, in: defaults), 5)
    MessageReminders.saveUnread(0, in: defaults)
    XCTAssertEqual(MessageReminders.badge(queued: 1, in: defaults), 1)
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
