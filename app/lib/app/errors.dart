// What the app says when a core call fails.
import 'package:flutter/services.dart' show PlatformException;

import '../core/core_service.dart';

/// A short, user-facing description of [error].
String errorText(Object error) {
  if (error is PlatformException && error.code == 'unsupportedVideo') {
    return error.message ?? '$error';
  }
  if (error is! CoreError) return '$error';
  return switch (error.kind) {
    CoreErrorKind.serverIdentity =>
      "The server's identity does not match the invite. Not connecting: "
          'someone may be pretending to be the server.',
    CoreErrorKind.network => 'Could not reach the server: ${error.message}',
    CoreErrorKind.updateRequired =>
      'This app is too old for the server. Update it to continue.',
    CoreErrorKind.inviteExpired =>
      'This invite has expired. Ask the admin for a fresh one.',
    CoreErrorKind.offline => 'Not connected to the server right now.',
    CoreErrorKind.notAdmin => "Only the admin's devices can do this.",
    CoreErrorKind.memberAppTooOld =>
      'A member must update the app before this group can have another '
          'admin.',
    CoreErrorKind.appsTooOld =>
      'Some members must update their app before this can be turned on.',
    CoreErrorKind.notProven =>
      'Nothing proves who this is. Compare safety numbers first.',
    CoreErrorKind.inviteOnAnotherDevice =>
      "Another admin's phone, or another phone of yours, holds the open "
          'invite for this user. Show it there, or replace it.',
    CoreErrorKind.invalidDeviceName =>
      'That name cannot be used. Try a shorter one.',
    CoreErrorKind.lastAdmin => 'A group needs at least one admin.',
    CoreErrorKind.notIdentityDevice =>
      'Only the phone you joined with can link devices.',
    CoreErrorKind.noGroup => 'This phone is not in the group yet.',
    CoreErrorKind.tooLong => 'The text is too long to send.',
    CoreErrorKind.invalidCardLink => 'The link must start with https://.',
    CoreErrorKind.imageUnsupported =>
      'That file is not a picture the app can send.',
    CoreErrorKind.imageTooLarge => 'That picture is too large to send.',
    CoreErrorKind.audioUnsupported =>
      'That recording cannot be sent. Try recording it again.',
    CoreErrorKind.audioTooLong =>
      'That voice message is too long to send. Keep it under two minutes.',
    CoreErrorKind.mediaExpired => 'This has expired.',
    CoreErrorKind.mediaNotOnDevice =>
      'This phone no longer has it to send again.',
    CoreErrorKind.invalidChannelName =>
      'A channel name is 1 to 32 lowercase letters, digits or dashes, '
          'and not "lobby".',
    CoreErrorKind.channelExists => 'A channel with that name exists.',
    CoreErrorKind.tooManyChannels => 'There are too many channels already.',
    CoreErrorKind.channelsUnavailable =>
      'The server does not support channels yet.',
    _ => error.message,
  };
}
