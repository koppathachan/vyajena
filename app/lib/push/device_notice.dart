// The two notices about devices (change `quiet-devices-self-rejoin`): a device
// that asks to be back in a chat (group-membership: Approved devices return
// without a person) and, for a server admin, new quiet devices (device-pause:
// Quiet devices list). Each is one local notification, replaced by its newer
// self, and a tap opens the screen where it is answered. The words name no
// person.
import '../core/core_service.dart';

/// What a device notice is about, and so the screen its tap opens.
enum DeviceNotice {
  /// Devices that ask to be back in a chat.
  readd,

  /// Quiet devices, for a server admin.
  quiet;

  /// The one called [name], as the phone hands it back with a tap.
  static DeviceNotice? named(Object? name) =>
      values.where((n) => n.name == name).firstOrNull;
}

/// "2 devices are quiet".
String quietNoticeText(int count) =>
    count == 1 ? '1 device is quiet' : '$count devices are quiet';

/// "A device is asking to come back to Weekend", or how many ask.
String readdNoticeText(int count, ChatKindInfo? chat) {
  if (count > 1) return '$count devices are asking to come back';
  final where = switch (chat) {
    ChatKindInfo_Lobby() => 'the lobby',
    ChatKindInfo_Group(:final name?) when name.trim().isNotEmpty => name,
    ChatKindInfo_Channel() => 'the channels',
    ChatKindInfo_Dm() => 'one of your chats',
    _ => 'a group',
  };
  return 'A device is asking to come back to $where';
}
