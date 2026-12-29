// Times in the chat, with the stock Material localizations (no intl
// package).
import 'package:flutter/material.dart';

import '../core/core_service.dart';

/// "Nov 12, 2026 4:05 PM" for [ms] since the Unix epoch, in local time.
String timeText(BuildContext context, int ms) {
  final when = DateTime.fromMillisecondsSinceEpoch(ms);
  final l = MaterialLocalizations.of(context);
  return '${l.formatMediumDate(when)} '
      '${l.formatTimeOfDay(TimeOfDay.fromDateTime(when))}';
}

/// How far back [when] is from [today], by calendar day: the one rule the chat
/// list's time and the conversation's day separators share (app-shell: Chats
/// list; Conversation day separators).
enum DayAge {
  today,
  yesterday,

  /// Within the past week: named by its weekday.
  thisWeek,

  /// Older: shown as a date.
  older,
}

/// The [DayAge] of [when] as of [today] (a clock set back counts as today).
DayAge dayAge(DateTime when, DateTime today) {
  DateTime day(DateTime t) => DateTime(t.year, t.month, t.day);
  final days = day(today).difference(day(when)).inDays;
  if (days <= 0) return DayAge.today;
  if (days == 1) return DayAge.yesterday;
  if (days < 7) return DayAge.thisWeek;
  return DayAge.older;
}

/// Whether [a] and [b] fall on the same calendar day (local time).
bool sameDay(DateTime a, DateTime b) =>
    a.year == b.year && a.month == b.month && a.day == b.day;

/// A chat list's time: the clock time today, "Yesterday", the weekday within
/// a week, else the short date.
String listTimeText(BuildContext context, int ms, {DateTime? now}) {
  final when = DateTime.fromMillisecondsSinceEpoch(ms);
  final l = MaterialLocalizations.of(context);
  return switch (dayAge(when, now ?? DateTime.now())) {
    DayAge.today => l.formatTimeOfDay(TimeOfDay.fromDateTime(when)),
    DayAge.yesterday => 'Yesterday',
    DayAge.thisWeek => _weekdays[when.weekday - 1].substring(0, 3),
    DayAge.older => l.formatShortDate(when),
  };
}

/// A day separator's label in the conversation: "Today", "Yesterday", the
/// weekday's name within the past week, else the full date.
String dayLabel(BuildContext context, int ms, {DateTime? now}) {
  final when = DateTime.fromMillisecondsSinceEpoch(ms);
  return switch (dayAge(when, now ?? DateTime.now())) {
    DayAge.today => 'Today',
    DayAge.yesterday => 'Yesterday',
    DayAge.thisWeek => _weekdays[when.weekday - 1],
    DayAge.older => MaterialLocalizations.of(context).formatShortDate(when),
  };
}

const _weekdays = [
  'Monday',
  'Tuesday',
  'Wednesday',
  'Thursday',
  'Friday',
  'Saturday',
  'Sunday',
];

/// The time a message sits at in the timeline. A game card takes the server's
/// accept time (the clock that also orders it, the same on every device), not
/// the sender's own clock; any other message takes its sender's time first.
int? messageTimeMs(ChatMessage message) {
  final sent = message.sentAtMs?.toInt();
  final accepted = message.acceptedAtMs?.toInt();
  return message.body is ChatBody_Game ? accepted ?? sent : sent ?? accepted;
}

/// "4:05 PM" (or "16:05", per the device's 12/24-hour setting) for [ms],
/// in local time.
String clockText(BuildContext context, int ms) {
  final when = DateTime.fromMillisecondsSinceEpoch(ms);
  return MaterialLocalizations.of(context).formatTimeOfDay(
    TimeOfDay.fromDateTime(when),
    alwaysUse24HourFormat: MediaQuery.alwaysUse24HourFormatOf(context),
  );
}

const _months = [
  'January',
  'February',
  'March',
  'April',
  'May',
  'June',
  'July',
  'August',
  'September',
  'October',
  'November',
  'December',
];

/// "2 December", with the year once it is another one than now, in local time.
String dayText(int ms, {DateTime? now}) {
  final when = DateTime.fromMillisecondsSinceEpoch(ms);
  final day = '${when.day} ${_months[when.month - 1]}';
  return when.year == (now ?? DateTime.now()).year ? day : '$day ${when.year}';
}

/// When a device was last seen: "today", "yesterday" or the day; null when it
/// never was.
String? seenDayText(int? ms, {DateTime? now}) {
  if (ms == null) return null;
  final today = now ?? DateTime.now();
  return switch (dayAge(DateTime.fromMillisecondsSinceEpoch(ms), today)) {
    DayAge.today => 'today',
    DayAge.yesterday => 'yesterday',
    _ => dayText(ms, now: today),
  };
}
