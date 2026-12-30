// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'types.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// dart format off
T _$identity<T>(T value) => value;
/// @nodoc
mixin _$ChatBody {





@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ChatBody);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'ChatBody()';
}


}

/// @nodoc
class $ChatBodyCopyWith<$Res>  {
$ChatBodyCopyWith(ChatBody _, $Res Function(ChatBody) __);
}


/// Adds pattern-matching-related methods to [ChatBody].
extension ChatBodyPatterns on ChatBody {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( ChatBody_Text value)?  text,TResult Function( ChatBody_Image value)?  image,TResult Function( ChatBody_Audio value)?  audio,TResult Function( ChatBody_Video value)?  video,TResult Function( ChatBody_Deleted value)?  deleted,TResult Function( ChatBody_Game value)?  game,TResult Function( ChatBody_Unsupported value)?  unsupported,required TResult orElse(),}){
final _that = this;
switch (_that) {
case ChatBody_Text() when text != null:
return text(_that);case ChatBody_Image() when image != null:
return image(_that);case ChatBody_Audio() when audio != null:
return audio(_that);case ChatBody_Video() when video != null:
return video(_that);case ChatBody_Deleted() when deleted != null:
return deleted(_that);case ChatBody_Game() when game != null:
return game(_that);case ChatBody_Unsupported() when unsupported != null:
return unsupported(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( ChatBody_Text value)  text,required TResult Function( ChatBody_Image value)  image,required TResult Function( ChatBody_Audio value)  audio,required TResult Function( ChatBody_Video value)  video,required TResult Function( ChatBody_Deleted value)  deleted,required TResult Function( ChatBody_Game value)  game,required TResult Function( ChatBody_Unsupported value)  unsupported,}){
final _that = this;
switch (_that) {
case ChatBody_Text():
return text(_that);case ChatBody_Image():
return image(_that);case ChatBody_Audio():
return audio(_that);case ChatBody_Video():
return video(_that);case ChatBody_Deleted():
return deleted(_that);case ChatBody_Game():
return game(_that);case ChatBody_Unsupported():
return unsupported(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( ChatBody_Text value)?  text,TResult? Function( ChatBody_Image value)?  image,TResult? Function( ChatBody_Audio value)?  audio,TResult? Function( ChatBody_Video value)?  video,TResult? Function( ChatBody_Deleted value)?  deleted,TResult? Function( ChatBody_Game value)?  game,TResult? Function( ChatBody_Unsupported value)?  unsupported,}){
final _that = this;
switch (_that) {
case ChatBody_Text() when text != null:
return text(_that);case ChatBody_Image() when image != null:
return image(_that);case ChatBody_Audio() when audio != null:
return audio(_that);case ChatBody_Video() when video != null:
return video(_that);case ChatBody_Deleted() when deleted != null:
return deleted(_that);case ChatBody_Game() when game != null:
return game(_that);case ChatBody_Unsupported() when unsupported != null:
return unsupported(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( String text)?  text,TResult Function( ImageView image)?  image,TResult Function( AudioView audio)?  audio,TResult Function( VideoView video)?  video,TResult Function( bool byAdmin)?  deleted,TResult Function( Uint8List gameId,  bool result,  GameName game)?  game,TResult Function()?  unsupported,required TResult orElse(),}) {final _that = this;
switch (_that) {
case ChatBody_Text() when text != null:
return text(_that.text);case ChatBody_Image() when image != null:
return image(_that.image);case ChatBody_Audio() when audio != null:
return audio(_that.audio);case ChatBody_Video() when video != null:
return video(_that.video);case ChatBody_Deleted() when deleted != null:
return deleted(_that.byAdmin);case ChatBody_Game() when game != null:
return game(_that.gameId,_that.result,_that.game);case ChatBody_Unsupported() when unsupported != null:
return unsupported();case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( String text)  text,required TResult Function( ImageView image)  image,required TResult Function( AudioView audio)  audio,required TResult Function( VideoView video)  video,required TResult Function( bool byAdmin)  deleted,required TResult Function( Uint8List gameId,  bool result,  GameName game)  game,required TResult Function()  unsupported,}) {final _that = this;
switch (_that) {
case ChatBody_Text():
return text(_that.text);case ChatBody_Image():
return image(_that.image);case ChatBody_Audio():
return audio(_that.audio);case ChatBody_Video():
return video(_that.video);case ChatBody_Deleted():
return deleted(_that.byAdmin);case ChatBody_Game():
return game(_that.gameId,_that.result,_that.game);case ChatBody_Unsupported():
return unsupported();}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( String text)?  text,TResult? Function( ImageView image)?  image,TResult? Function( AudioView audio)?  audio,TResult? Function( VideoView video)?  video,TResult? Function( bool byAdmin)?  deleted,TResult? Function( Uint8List gameId,  bool result,  GameName game)?  game,TResult? Function()?  unsupported,}) {final _that = this;
switch (_that) {
case ChatBody_Text() when text != null:
return text(_that.text);case ChatBody_Image() when image != null:
return image(_that.image);case ChatBody_Audio() when audio != null:
return audio(_that.audio);case ChatBody_Video() when video != null:
return video(_that.video);case ChatBody_Deleted() when deleted != null:
return deleted(_that.byAdmin);case ChatBody_Game() when game != null:
return game(_that.gameId,_that.result,_that.game);case ChatBody_Unsupported() when unsupported != null:
return unsupported();case _:
  return null;

}
}

}

/// @nodoc


class ChatBody_Text extends ChatBody {
  const ChatBody_Text({required this.text}): super._();
  

/// The text, only to be shown.
 final  String text;

/// Create a copy of ChatBody
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ChatBody_TextCopyWith<ChatBody_Text> get copyWith => _$ChatBody_TextCopyWithImpl<ChatBody_Text>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ChatBody_Text&&(identical(other.text, text) || other.text == text));
}


@override
int get hashCode => Object.hash(runtimeType,text);

@override
String toString() {
  return 'ChatBody.text(text: $text)';
}


}

/// @nodoc
abstract mixin class $ChatBody_TextCopyWith<$Res> implements $ChatBodyCopyWith<$Res> {
  factory $ChatBody_TextCopyWith(ChatBody_Text value, $Res Function(ChatBody_Text) _then) = _$ChatBody_TextCopyWithImpl;
@useResult
$Res call({
 String text
});




}
/// @nodoc
class _$ChatBody_TextCopyWithImpl<$Res>
    implements $ChatBody_TextCopyWith<$Res> {
  _$ChatBody_TextCopyWithImpl(this._self, this._then);

  final ChatBody_Text _self;
  final $Res Function(ChatBody_Text) _then;

/// Create a copy of ChatBody
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? text = null,}) {
  return _then(ChatBody_Text(
text: null == text ? _self.text : text // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class ChatBody_Image extends ChatBody {
  const ChatBody_Image({required this.image}): super._();
  

/// The image. Boxed: it is large next to a text, and a message is
/// carried in every event.
 final  ImageView image;

/// Create a copy of ChatBody
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ChatBody_ImageCopyWith<ChatBody_Image> get copyWith => _$ChatBody_ImageCopyWithImpl<ChatBody_Image>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ChatBody_Image&&(identical(other.image, image) || other.image == image));
}


@override
int get hashCode => Object.hash(runtimeType,image);

@override
String toString() {
  return 'ChatBody.image(image: $image)';
}


}

/// @nodoc
abstract mixin class $ChatBody_ImageCopyWith<$Res> implements $ChatBodyCopyWith<$Res> {
  factory $ChatBody_ImageCopyWith(ChatBody_Image value, $Res Function(ChatBody_Image) _then) = _$ChatBody_ImageCopyWithImpl;
@useResult
$Res call({
 ImageView image
});




}
/// @nodoc
class _$ChatBody_ImageCopyWithImpl<$Res>
    implements $ChatBody_ImageCopyWith<$Res> {
  _$ChatBody_ImageCopyWithImpl(this._self, this._then);

  final ChatBody_Image _self;
  final $Res Function(ChatBody_Image) _then;

/// Create a copy of ChatBody
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? image = null,}) {
  return _then(ChatBody_Image(
image: null == image ? _self.image : image // ignore: cast_nullable_to_non_nullable
as ImageView,
  ));
}


}

/// @nodoc


class ChatBody_Audio extends ChatBody {
  const ChatBody_Audio({required this.audio}): super._();
  

/// The clip. Boxed like an image: a message is carried in every event.
 final  AudioView audio;

/// Create a copy of ChatBody
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ChatBody_AudioCopyWith<ChatBody_Audio> get copyWith => _$ChatBody_AudioCopyWithImpl<ChatBody_Audio>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ChatBody_Audio&&(identical(other.audio, audio) || other.audio == audio));
}


@override
int get hashCode => Object.hash(runtimeType,audio);

@override
String toString() {
  return 'ChatBody.audio(audio: $audio)';
}


}

/// @nodoc
abstract mixin class $ChatBody_AudioCopyWith<$Res> implements $ChatBodyCopyWith<$Res> {
  factory $ChatBody_AudioCopyWith(ChatBody_Audio value, $Res Function(ChatBody_Audio) _then) = _$ChatBody_AudioCopyWithImpl;
@useResult
$Res call({
 AudioView audio
});




}
/// @nodoc
class _$ChatBody_AudioCopyWithImpl<$Res>
    implements $ChatBody_AudioCopyWith<$Res> {
  _$ChatBody_AudioCopyWithImpl(this._self, this._then);

  final ChatBody_Audio _self;
  final $Res Function(ChatBody_Audio) _then;

/// Create a copy of ChatBody
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? audio = null,}) {
  return _then(ChatBody_Audio(
audio: null == audio ? _self.audio : audio // ignore: cast_nullable_to_non_nullable
as AudioView,
  ));
}


}

/// @nodoc


class ChatBody_Video extends ChatBody {
  const ChatBody_Video({required this.video}): super._();
  

/// The clip. Boxed like an image: a message is carried in every event.
 final  VideoView video;

/// Create a copy of ChatBody
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ChatBody_VideoCopyWith<ChatBody_Video> get copyWith => _$ChatBody_VideoCopyWithImpl<ChatBody_Video>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ChatBody_Video&&(identical(other.video, video) || other.video == video));
}


@override
int get hashCode => Object.hash(runtimeType,video);

@override
String toString() {
  return 'ChatBody.video(video: $video)';
}


}

/// @nodoc
abstract mixin class $ChatBody_VideoCopyWith<$Res> implements $ChatBodyCopyWith<$Res> {
  factory $ChatBody_VideoCopyWith(ChatBody_Video value, $Res Function(ChatBody_Video) _then) = _$ChatBody_VideoCopyWithImpl;
@useResult
$Res call({
 VideoView video
});




}
/// @nodoc
class _$ChatBody_VideoCopyWithImpl<$Res>
    implements $ChatBody_VideoCopyWith<$Res> {
  _$ChatBody_VideoCopyWithImpl(this._self, this._then);

  final ChatBody_Video _self;
  final $Res Function(ChatBody_Video) _then;

/// Create a copy of ChatBody
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? video = null,}) {
  return _then(ChatBody_Video(
video: null == video ? _self.video : video // ignore: cast_nullable_to_non_nullable
as VideoView,
  ));
}


}

/// @nodoc


class ChatBody_Deleted extends ChatBody {
  const ChatBody_Deleted({required this.byAdmin}): super._();
  

/// An admin deleted another user's message in the lobby or a named
/// group: the tombstone reads "by the admin".
 final  bool byAdmin;

/// Create a copy of ChatBody
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ChatBody_DeletedCopyWith<ChatBody_Deleted> get copyWith => _$ChatBody_DeletedCopyWithImpl<ChatBody_Deleted>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ChatBody_Deleted&&(identical(other.byAdmin, byAdmin) || other.byAdmin == byAdmin));
}


@override
int get hashCode => Object.hash(runtimeType,byAdmin);

@override
String toString() {
  return 'ChatBody.deleted(byAdmin: $byAdmin)';
}


}

/// @nodoc
abstract mixin class $ChatBody_DeletedCopyWith<$Res> implements $ChatBodyCopyWith<$Res> {
  factory $ChatBody_DeletedCopyWith(ChatBody_Deleted value, $Res Function(ChatBody_Deleted) _then) = _$ChatBody_DeletedCopyWithImpl;
@useResult
$Res call({
 bool byAdmin
});




}
/// @nodoc
class _$ChatBody_DeletedCopyWithImpl<$Res>
    implements $ChatBody_DeletedCopyWith<$Res> {
  _$ChatBody_DeletedCopyWithImpl(this._self, this._then);

  final ChatBody_Deleted _self;
  final $Res Function(ChatBody_Deleted) _then;

/// Create a copy of ChatBody
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? byAdmin = null,}) {
  return _then(ChatBody_Deleted(
byAdmin: null == byAdmin ? _self.byAdmin : byAdmin // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc


class ChatBody_Game extends ChatBody {
  const ChatBody_Game({required this.gameId, required this.result, required this.game}): super._();
  

/// The 16-byte game id.
 final  Uint8List gameId;
/// This is the game's result card, shown where the game ended; `false`
/// for the `GameStart` anchor (la-pipopipette: A finished game re-posts
/// its result card).
 final  bool result;
/// Which game it is (vyrds-games: A Vyrds game shows like any game
/// and opens its own board).
 final  GameName game;

/// Create a copy of ChatBody
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ChatBody_GameCopyWith<ChatBody_Game> get copyWith => _$ChatBody_GameCopyWithImpl<ChatBody_Game>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ChatBody_Game&&const DeepCollectionEquality().equals(other.gameId, gameId)&&(identical(other.result, result) || other.result == result)&&(identical(other.game, game) || other.game == game));
}


@override
int get hashCode => Object.hash(runtimeType,const DeepCollectionEquality().hash(gameId),result,game);

@override
String toString() {
  return 'ChatBody.game(gameId: $gameId, result: $result, game: $game)';
}


}

/// @nodoc
abstract mixin class $ChatBody_GameCopyWith<$Res> implements $ChatBodyCopyWith<$Res> {
  factory $ChatBody_GameCopyWith(ChatBody_Game value, $Res Function(ChatBody_Game) _then) = _$ChatBody_GameCopyWithImpl;
@useResult
$Res call({
 Uint8List gameId, bool result, GameName game
});




}
/// @nodoc
class _$ChatBody_GameCopyWithImpl<$Res>
    implements $ChatBody_GameCopyWith<$Res> {
  _$ChatBody_GameCopyWithImpl(this._self, this._then);

  final ChatBody_Game _self;
  final $Res Function(ChatBody_Game) _then;

/// Create a copy of ChatBody
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? gameId = null,Object? result = null,Object? game = null,}) {
  return _then(ChatBody_Game(
gameId: null == gameId ? _self.gameId : gameId // ignore: cast_nullable_to_non_nullable
as Uint8List,result: null == result ? _self.result : result // ignore: cast_nullable_to_non_nullable
as bool,game: null == game ? _self.game : game // ignore: cast_nullable_to_non_nullable
as GameName,
  ));
}


}

/// @nodoc


class ChatBody_Unsupported extends ChatBody {
  const ChatBody_Unsupported(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ChatBody_Unsupported);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'ChatBody.unsupported()';
}


}




/// @nodoc
mixin _$ChatKindInfo {





@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ChatKindInfo);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'ChatKindInfo()';
}


}

/// @nodoc
class $ChatKindInfoCopyWith<$Res>  {
$ChatKindInfoCopyWith(ChatKindInfo _, $Res Function(ChatKindInfo) __);
}


/// Adds pattern-matching-related methods to [ChatKindInfo].
extension ChatKindInfoPatterns on ChatKindInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( ChatKindInfo_Lobby value)?  lobby,TResult Function( ChatKindInfo_Group value)?  group,TResult Function( ChatKindInfo_Channel value)?  channel,TResult Function( ChatKindInfo_Dm value)?  dm,required TResult orElse(),}){
final _that = this;
switch (_that) {
case ChatKindInfo_Lobby() when lobby != null:
return lobby(_that);case ChatKindInfo_Group() when group != null:
return group(_that);case ChatKindInfo_Channel() when channel != null:
return channel(_that);case ChatKindInfo_Dm() when dm != null:
return dm(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( ChatKindInfo_Lobby value)  lobby,required TResult Function( ChatKindInfo_Group value)  group,required TResult Function( ChatKindInfo_Channel value)  channel,required TResult Function( ChatKindInfo_Dm value)  dm,}){
final _that = this;
switch (_that) {
case ChatKindInfo_Lobby():
return lobby(_that);case ChatKindInfo_Group():
return group(_that);case ChatKindInfo_Channel():
return channel(_that);case ChatKindInfo_Dm():
return dm(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( ChatKindInfo_Lobby value)?  lobby,TResult? Function( ChatKindInfo_Group value)?  group,TResult? Function( ChatKindInfo_Channel value)?  channel,TResult? Function( ChatKindInfo_Dm value)?  dm,}){
final _that = this;
switch (_that) {
case ChatKindInfo_Lobby() when lobby != null:
return lobby(_that);case ChatKindInfo_Group() when group != null:
return group(_that);case ChatKindInfo_Channel() when channel != null:
return channel(_that);case ChatKindInfo_Dm() when dm != null:
return dm(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function()?  lobby,TResult Function( String? name,  bool closed)?  group,TResult Function( String? name,  bool archived)?  channel,TResult Function( UserRef peer,  bool waiting,  bool closed)?  dm,required TResult orElse(),}) {final _that = this;
switch (_that) {
case ChatKindInfo_Lobby() when lobby != null:
return lobby();case ChatKindInfo_Group() when group != null:
return group(_that.name,_that.closed);case ChatKindInfo_Channel() when channel != null:
return channel(_that.name,_that.archived);case ChatKindInfo_Dm() when dm != null:
return dm(_that.peer,_that.waiting,_that.closed);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function()  lobby,required TResult Function( String? name,  bool closed)  group,required TResult Function( String? name,  bool archived)  channel,required TResult Function( UserRef peer,  bool waiting,  bool closed)  dm,}) {final _that = this;
switch (_that) {
case ChatKindInfo_Lobby():
return lobby();case ChatKindInfo_Group():
return group(_that.name,_that.closed);case ChatKindInfo_Channel():
return channel(_that.name,_that.archived);case ChatKindInfo_Dm():
return dm(_that.peer,_that.waiting,_that.closed);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function()?  lobby,TResult? Function( String? name,  bool closed)?  group,TResult? Function( String? name,  bool archived)?  channel,TResult? Function( UserRef peer,  bool waiting,  bool closed)?  dm,}) {final _that = this;
switch (_that) {
case ChatKindInfo_Lobby() when lobby != null:
return lobby();case ChatKindInfo_Group() when group != null:
return group(_that.name,_that.closed);case ChatKindInfo_Channel() when channel != null:
return channel(_that.name,_that.archived);case ChatKindInfo_Dm() when dm != null:
return dm(_that.peer,_that.waiting,_that.closed);case _:
  return null;

}
}

}

/// @nodoc


class ChatKindInfo_Lobby extends ChatKindInfo {
  const ChatKindInfo_Lobby(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ChatKindInfo_Lobby);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'ChatKindInfo.lobby()';
}


}




/// @nodoc


class ChatKindInfo_Group extends ChatKindInfo {
  const ChatKindInfo_Group({this.name, required this.closed}): super._();
  

/// The name the admin set; unset until then (the app shows
/// "Unnamed group").
 final  String? name;
/// The admin closed it: history only.
 final  bool closed;

/// Create a copy of ChatKindInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ChatKindInfo_GroupCopyWith<ChatKindInfo_Group> get copyWith => _$ChatKindInfo_GroupCopyWithImpl<ChatKindInfo_Group>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ChatKindInfo_Group&&(identical(other.name, name) || other.name == name)&&(identical(other.closed, closed) || other.closed == closed));
}


@override
int get hashCode => Object.hash(runtimeType,name,closed);

@override
String toString() {
  return 'ChatKindInfo.group(name: $name, closed: $closed)';
}


}

/// @nodoc
abstract mixin class $ChatKindInfo_GroupCopyWith<$Res> implements $ChatKindInfoCopyWith<$Res> {
  factory $ChatKindInfo_GroupCopyWith(ChatKindInfo_Group value, $Res Function(ChatKindInfo_Group) _then) = _$ChatKindInfo_GroupCopyWithImpl;
@useResult
$Res call({
 String? name, bool closed
});




}
/// @nodoc
class _$ChatKindInfo_GroupCopyWithImpl<$Res>
    implements $ChatKindInfo_GroupCopyWith<$Res> {
  _$ChatKindInfo_GroupCopyWithImpl(this._self, this._then);

  final ChatKindInfo_Group _self;
  final $Res Function(ChatKindInfo_Group) _then;

/// Create a copy of ChatKindInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? name = freezed,Object? closed = null,}) {
  return _then(ChatKindInfo_Group(
name: freezed == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String?,closed: null == closed ? _self.closed : closed // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc


class ChatKindInfo_Channel extends ChatKindInfo {
  const ChatKindInfo_Channel({this.name, required this.archived}): super._();
  

/// Its name without `#`; unset until the admin's directory names it.
 final  String? name;
/// The admin archived it: history only.
 final  bool archived;

/// Create a copy of ChatKindInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ChatKindInfo_ChannelCopyWith<ChatKindInfo_Channel> get copyWith => _$ChatKindInfo_ChannelCopyWithImpl<ChatKindInfo_Channel>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ChatKindInfo_Channel&&(identical(other.name, name) || other.name == name)&&(identical(other.archived, archived) || other.archived == archived));
}


@override
int get hashCode => Object.hash(runtimeType,name,archived);

@override
String toString() {
  return 'ChatKindInfo.channel(name: $name, archived: $archived)';
}


}

/// @nodoc
abstract mixin class $ChatKindInfo_ChannelCopyWith<$Res> implements $ChatKindInfoCopyWith<$Res> {
  factory $ChatKindInfo_ChannelCopyWith(ChatKindInfo_Channel value, $Res Function(ChatKindInfo_Channel) _then) = _$ChatKindInfo_ChannelCopyWithImpl;
@useResult
$Res call({
 String? name, bool archived
});




}
/// @nodoc
class _$ChatKindInfo_ChannelCopyWithImpl<$Res>
    implements $ChatKindInfo_ChannelCopyWith<$Res> {
  _$ChatKindInfo_ChannelCopyWithImpl(this._self, this._then);

  final ChatKindInfo_Channel _self;
  final $Res Function(ChatKindInfo_Channel) _then;

/// Create a copy of ChatKindInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? name = freezed,Object? archived = null,}) {
  return _then(ChatKindInfo_Channel(
name: freezed == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String?,archived: null == archived ? _self.archived : archived // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc


class ChatKindInfo_Dm extends ChatKindInfo {
  const ChatKindInfo_Dm({required this.peer, required this.waiting, required this.closed}): super._();
  

/// The other user.
 final  UserRef peer;
/// None of the peer's devices is in it yet: own messages wait.
 final  bool waiting;
/// The peer was removed: history only.
 final  bool closed;

/// Create a copy of ChatKindInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ChatKindInfo_DmCopyWith<ChatKindInfo_Dm> get copyWith => _$ChatKindInfo_DmCopyWithImpl<ChatKindInfo_Dm>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ChatKindInfo_Dm&&(identical(other.peer, peer) || other.peer == peer)&&(identical(other.waiting, waiting) || other.waiting == waiting)&&(identical(other.closed, closed) || other.closed == closed));
}


@override
int get hashCode => Object.hash(runtimeType,peer,waiting,closed);

@override
String toString() {
  return 'ChatKindInfo.dm(peer: $peer, waiting: $waiting, closed: $closed)';
}


}

/// @nodoc
abstract mixin class $ChatKindInfo_DmCopyWith<$Res> implements $ChatKindInfoCopyWith<$Res> {
  factory $ChatKindInfo_DmCopyWith(ChatKindInfo_Dm value, $Res Function(ChatKindInfo_Dm) _then) = _$ChatKindInfo_DmCopyWithImpl;
@useResult
$Res call({
 UserRef peer, bool waiting, bool closed
});




}
/// @nodoc
class _$ChatKindInfo_DmCopyWithImpl<$Res>
    implements $ChatKindInfo_DmCopyWith<$Res> {
  _$ChatKindInfo_DmCopyWithImpl(this._self, this._then);

  final ChatKindInfo_Dm _self;
  final $Res Function(ChatKindInfo_Dm) _then;

/// Create a copy of ChatKindInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? peer = null,Object? waiting = null,Object? closed = null,}) {
  return _then(ChatKindInfo_Dm(
peer: null == peer ? _self.peer : peer // ignore: cast_nullable_to_non_nullable
as UserRef,waiting: null == waiting ? _self.waiting : waiting // ignore: cast_nullable_to_non_nullable
as bool,closed: null == closed ? _self.closed : closed // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}

/// @nodoc
mixin _$CoreEvent {





@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'CoreEvent()';
}


}

/// @nodoc
class $CoreEventCopyWith<$Res>  {
$CoreEventCopyWith(CoreEvent _, $Res Function(CoreEvent) __);
}


/// Adds pattern-matching-related methods to [CoreEvent].
extension CoreEventPatterns on CoreEvent {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( CoreEvent_Message value)?  message,TResult Function( CoreEvent_SendStatus value)?  sendStatus,TResult Function( CoreEvent_ProfileChanged value)?  profileChanged,TResult Function( CoreEvent_Unreadable value)?  unreadable,TResult Function( CoreEvent_Gap value)?  gap,TResult Function( CoreEvent_ReactionsChanged value)?  reactionsChanged,TResult Function( CoreEvent_ChatsChanged value)?  chatsChanged,TResult Function( CoreEvent_ChatRead value)?  chatRead,TResult Function( CoreEvent_GameChanged value)?  gameChanged,TResult Function( CoreEvent_MutePrefsChanged value)?  mutePrefsChanged,TResult Function( CoreEvent_RemovedForInactivity value)?  removedForInactivity,TResult Function( CoreEvent_Rejoined value)?  rejoined,TResult Function( CoreEvent_ReaddPrompt value)?  readdPrompt,TResult Function( CoreEvent_ReaddQuestionsChanged value)?  readdQuestionsChanged,TResult Function( CoreEvent_PeopleJoined value)?  peopleJoined,TResult Function( CoreEvent_DeviceNamesChanged value)?  deviceNamesChanged,TResult Function( CoreEvent_QuietDevicesChanged value)?  quietDevicesChanged,TResult Function( CoreEvent_WaitingPeopleChanged value)?  waitingPeopleChanged,TResult Function( CoreEvent_InviteMisused value)?  inviteMisused,TResult Function( CoreEvent_LobbyHeld value)?  lobbyHeld,TResult Function( CoreEvent_FalseLobby value)?  falseLobby,TResult Function( CoreEvent_RemovePrompt value)?  removePrompt,TResult Function( CoreEvent_OutOfSync value)?  outOfSync,TResult Function( CoreEvent_IdentityKeyChanged value)?  identityKeyChanged,TResult Function( CoreEvent_ServerIdentityError value)?  serverIdentityError,TResult Function( CoreEvent_UpdateRequired value)?  updateRequired,TResult Function( CoreEvent_Removed value)?  removed,TResult Function( CoreEvent_JoinedGroup value)?  joinedGroup,TResult Function( CoreEvent_MembersChanged value)?  membersChanged,TResult Function( CoreEvent_CommitRefused value)?  commitRefused,TResult Function( CoreEvent_ReaddRequested value)?  readdRequested,TResult Function( CoreEvent_Connection value)?  connection,TResult Function( CoreEvent_PresenceChanged value)?  presenceChanged,TResult Function( CoreEvent_GamesOffRemoved value)?  gamesOffRemoved,TResult Function( CoreEvent_Other value)?  other,required TResult orElse(),}){
final _that = this;
switch (_that) {
case CoreEvent_Message() when message != null:
return message(_that);case CoreEvent_SendStatus() when sendStatus != null:
return sendStatus(_that);case CoreEvent_ProfileChanged() when profileChanged != null:
return profileChanged(_that);case CoreEvent_Unreadable() when unreadable != null:
return unreadable(_that);case CoreEvent_Gap() when gap != null:
return gap(_that);case CoreEvent_ReactionsChanged() when reactionsChanged != null:
return reactionsChanged(_that);case CoreEvent_ChatsChanged() when chatsChanged != null:
return chatsChanged(_that);case CoreEvent_ChatRead() when chatRead != null:
return chatRead(_that);case CoreEvent_GameChanged() when gameChanged != null:
return gameChanged(_that);case CoreEvent_MutePrefsChanged() when mutePrefsChanged != null:
return mutePrefsChanged(_that);case CoreEvent_RemovedForInactivity() when removedForInactivity != null:
return removedForInactivity(_that);case CoreEvent_Rejoined() when rejoined != null:
return rejoined(_that);case CoreEvent_ReaddPrompt() when readdPrompt != null:
return readdPrompt(_that);case CoreEvent_ReaddQuestionsChanged() when readdQuestionsChanged != null:
return readdQuestionsChanged(_that);case CoreEvent_PeopleJoined() when peopleJoined != null:
return peopleJoined(_that);case CoreEvent_DeviceNamesChanged() when deviceNamesChanged != null:
return deviceNamesChanged(_that);case CoreEvent_QuietDevicesChanged() when quietDevicesChanged != null:
return quietDevicesChanged(_that);case CoreEvent_WaitingPeopleChanged() when waitingPeopleChanged != null:
return waitingPeopleChanged(_that);case CoreEvent_InviteMisused() when inviteMisused != null:
return inviteMisused(_that);case CoreEvent_LobbyHeld() when lobbyHeld != null:
return lobbyHeld(_that);case CoreEvent_FalseLobby() when falseLobby != null:
return falseLobby(_that);case CoreEvent_RemovePrompt() when removePrompt != null:
return removePrompt(_that);case CoreEvent_OutOfSync() when outOfSync != null:
return outOfSync(_that);case CoreEvent_IdentityKeyChanged() when identityKeyChanged != null:
return identityKeyChanged(_that);case CoreEvent_ServerIdentityError() when serverIdentityError != null:
return serverIdentityError(_that);case CoreEvent_UpdateRequired() when updateRequired != null:
return updateRequired(_that);case CoreEvent_Removed() when removed != null:
return removed(_that);case CoreEvent_JoinedGroup() when joinedGroup != null:
return joinedGroup(_that);case CoreEvent_MembersChanged() when membersChanged != null:
return membersChanged(_that);case CoreEvent_CommitRefused() when commitRefused != null:
return commitRefused(_that);case CoreEvent_ReaddRequested() when readdRequested != null:
return readdRequested(_that);case CoreEvent_Connection() when connection != null:
return connection(_that);case CoreEvent_PresenceChanged() when presenceChanged != null:
return presenceChanged(_that);case CoreEvent_GamesOffRemoved() when gamesOffRemoved != null:
return gamesOffRemoved(_that);case CoreEvent_Other() when other != null:
return other(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( CoreEvent_Message value)  message,required TResult Function( CoreEvent_SendStatus value)  sendStatus,required TResult Function( CoreEvent_ProfileChanged value)  profileChanged,required TResult Function( CoreEvent_Unreadable value)  unreadable,required TResult Function( CoreEvent_Gap value)  gap,required TResult Function( CoreEvent_ReactionsChanged value)  reactionsChanged,required TResult Function( CoreEvent_ChatsChanged value)  chatsChanged,required TResult Function( CoreEvent_ChatRead value)  chatRead,required TResult Function( CoreEvent_GameChanged value)  gameChanged,required TResult Function( CoreEvent_MutePrefsChanged value)  mutePrefsChanged,required TResult Function( CoreEvent_RemovedForInactivity value)  removedForInactivity,required TResult Function( CoreEvent_Rejoined value)  rejoined,required TResult Function( CoreEvent_ReaddPrompt value)  readdPrompt,required TResult Function( CoreEvent_ReaddQuestionsChanged value)  readdQuestionsChanged,required TResult Function( CoreEvent_PeopleJoined value)  peopleJoined,required TResult Function( CoreEvent_DeviceNamesChanged value)  deviceNamesChanged,required TResult Function( CoreEvent_QuietDevicesChanged value)  quietDevicesChanged,required TResult Function( CoreEvent_WaitingPeopleChanged value)  waitingPeopleChanged,required TResult Function( CoreEvent_InviteMisused value)  inviteMisused,required TResult Function( CoreEvent_LobbyHeld value)  lobbyHeld,required TResult Function( CoreEvent_FalseLobby value)  falseLobby,required TResult Function( CoreEvent_RemovePrompt value)  removePrompt,required TResult Function( CoreEvent_OutOfSync value)  outOfSync,required TResult Function( CoreEvent_IdentityKeyChanged value)  identityKeyChanged,required TResult Function( CoreEvent_ServerIdentityError value)  serverIdentityError,required TResult Function( CoreEvent_UpdateRequired value)  updateRequired,required TResult Function( CoreEvent_Removed value)  removed,required TResult Function( CoreEvent_JoinedGroup value)  joinedGroup,required TResult Function( CoreEvent_MembersChanged value)  membersChanged,required TResult Function( CoreEvent_CommitRefused value)  commitRefused,required TResult Function( CoreEvent_ReaddRequested value)  readdRequested,required TResult Function( CoreEvent_Connection value)  connection,required TResult Function( CoreEvent_PresenceChanged value)  presenceChanged,required TResult Function( CoreEvent_GamesOffRemoved value)  gamesOffRemoved,required TResult Function( CoreEvent_Other value)  other,}){
final _that = this;
switch (_that) {
case CoreEvent_Message():
return message(_that);case CoreEvent_SendStatus():
return sendStatus(_that);case CoreEvent_ProfileChanged():
return profileChanged(_that);case CoreEvent_Unreadable():
return unreadable(_that);case CoreEvent_Gap():
return gap(_that);case CoreEvent_ReactionsChanged():
return reactionsChanged(_that);case CoreEvent_ChatsChanged():
return chatsChanged(_that);case CoreEvent_ChatRead():
return chatRead(_that);case CoreEvent_GameChanged():
return gameChanged(_that);case CoreEvent_MutePrefsChanged():
return mutePrefsChanged(_that);case CoreEvent_RemovedForInactivity():
return removedForInactivity(_that);case CoreEvent_Rejoined():
return rejoined(_that);case CoreEvent_ReaddPrompt():
return readdPrompt(_that);case CoreEvent_ReaddQuestionsChanged():
return readdQuestionsChanged(_that);case CoreEvent_PeopleJoined():
return peopleJoined(_that);case CoreEvent_DeviceNamesChanged():
return deviceNamesChanged(_that);case CoreEvent_QuietDevicesChanged():
return quietDevicesChanged(_that);case CoreEvent_WaitingPeopleChanged():
return waitingPeopleChanged(_that);case CoreEvent_InviteMisused():
return inviteMisused(_that);case CoreEvent_LobbyHeld():
return lobbyHeld(_that);case CoreEvent_FalseLobby():
return falseLobby(_that);case CoreEvent_RemovePrompt():
return removePrompt(_that);case CoreEvent_OutOfSync():
return outOfSync(_that);case CoreEvent_IdentityKeyChanged():
return identityKeyChanged(_that);case CoreEvent_ServerIdentityError():
return serverIdentityError(_that);case CoreEvent_UpdateRequired():
return updateRequired(_that);case CoreEvent_Removed():
return removed(_that);case CoreEvent_JoinedGroup():
return joinedGroup(_that);case CoreEvent_MembersChanged():
return membersChanged(_that);case CoreEvent_CommitRefused():
return commitRefused(_that);case CoreEvent_ReaddRequested():
return readdRequested(_that);case CoreEvent_Connection():
return connection(_that);case CoreEvent_PresenceChanged():
return presenceChanged(_that);case CoreEvent_GamesOffRemoved():
return gamesOffRemoved(_that);case CoreEvent_Other():
return other(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( CoreEvent_Message value)?  message,TResult? Function( CoreEvent_SendStatus value)?  sendStatus,TResult? Function( CoreEvent_ProfileChanged value)?  profileChanged,TResult? Function( CoreEvent_Unreadable value)?  unreadable,TResult? Function( CoreEvent_Gap value)?  gap,TResult? Function( CoreEvent_ReactionsChanged value)?  reactionsChanged,TResult? Function( CoreEvent_ChatsChanged value)?  chatsChanged,TResult? Function( CoreEvent_ChatRead value)?  chatRead,TResult? Function( CoreEvent_GameChanged value)?  gameChanged,TResult? Function( CoreEvent_MutePrefsChanged value)?  mutePrefsChanged,TResult? Function( CoreEvent_RemovedForInactivity value)?  removedForInactivity,TResult? Function( CoreEvent_Rejoined value)?  rejoined,TResult? Function( CoreEvent_ReaddPrompt value)?  readdPrompt,TResult? Function( CoreEvent_ReaddQuestionsChanged value)?  readdQuestionsChanged,TResult? Function( CoreEvent_PeopleJoined value)?  peopleJoined,TResult? Function( CoreEvent_DeviceNamesChanged value)?  deviceNamesChanged,TResult? Function( CoreEvent_QuietDevicesChanged value)?  quietDevicesChanged,TResult? Function( CoreEvent_WaitingPeopleChanged value)?  waitingPeopleChanged,TResult? Function( CoreEvent_InviteMisused value)?  inviteMisused,TResult? Function( CoreEvent_LobbyHeld value)?  lobbyHeld,TResult? Function( CoreEvent_FalseLobby value)?  falseLobby,TResult? Function( CoreEvent_RemovePrompt value)?  removePrompt,TResult? Function( CoreEvent_OutOfSync value)?  outOfSync,TResult? Function( CoreEvent_IdentityKeyChanged value)?  identityKeyChanged,TResult? Function( CoreEvent_ServerIdentityError value)?  serverIdentityError,TResult? Function( CoreEvent_UpdateRequired value)?  updateRequired,TResult? Function( CoreEvent_Removed value)?  removed,TResult? Function( CoreEvent_JoinedGroup value)?  joinedGroup,TResult? Function( CoreEvent_MembersChanged value)?  membersChanged,TResult? Function( CoreEvent_CommitRefused value)?  commitRefused,TResult? Function( CoreEvent_ReaddRequested value)?  readdRequested,TResult? Function( CoreEvent_Connection value)?  connection,TResult? Function( CoreEvent_PresenceChanged value)?  presenceChanged,TResult? Function( CoreEvent_GamesOffRemoved value)?  gamesOffRemoved,TResult? Function( CoreEvent_Other value)?  other,}){
final _that = this;
switch (_that) {
case CoreEvent_Message() when message != null:
return message(_that);case CoreEvent_SendStatus() when sendStatus != null:
return sendStatus(_that);case CoreEvent_ProfileChanged() when profileChanged != null:
return profileChanged(_that);case CoreEvent_Unreadable() when unreadable != null:
return unreadable(_that);case CoreEvent_Gap() when gap != null:
return gap(_that);case CoreEvent_ReactionsChanged() when reactionsChanged != null:
return reactionsChanged(_that);case CoreEvent_ChatsChanged() when chatsChanged != null:
return chatsChanged(_that);case CoreEvent_ChatRead() when chatRead != null:
return chatRead(_that);case CoreEvent_GameChanged() when gameChanged != null:
return gameChanged(_that);case CoreEvent_MutePrefsChanged() when mutePrefsChanged != null:
return mutePrefsChanged(_that);case CoreEvent_RemovedForInactivity() when removedForInactivity != null:
return removedForInactivity(_that);case CoreEvent_Rejoined() when rejoined != null:
return rejoined(_that);case CoreEvent_ReaddPrompt() when readdPrompt != null:
return readdPrompt(_that);case CoreEvent_ReaddQuestionsChanged() when readdQuestionsChanged != null:
return readdQuestionsChanged(_that);case CoreEvent_PeopleJoined() when peopleJoined != null:
return peopleJoined(_that);case CoreEvent_DeviceNamesChanged() when deviceNamesChanged != null:
return deviceNamesChanged(_that);case CoreEvent_QuietDevicesChanged() when quietDevicesChanged != null:
return quietDevicesChanged(_that);case CoreEvent_WaitingPeopleChanged() when waitingPeopleChanged != null:
return waitingPeopleChanged(_that);case CoreEvent_InviteMisused() when inviteMisused != null:
return inviteMisused(_that);case CoreEvent_LobbyHeld() when lobbyHeld != null:
return lobbyHeld(_that);case CoreEvent_FalseLobby() when falseLobby != null:
return falseLobby(_that);case CoreEvent_RemovePrompt() when removePrompt != null:
return removePrompt(_that);case CoreEvent_OutOfSync() when outOfSync != null:
return outOfSync(_that);case CoreEvent_IdentityKeyChanged() when identityKeyChanged != null:
return identityKeyChanged(_that);case CoreEvent_ServerIdentityError() when serverIdentityError != null:
return serverIdentityError(_that);case CoreEvent_UpdateRequired() when updateRequired != null:
return updateRequired(_that);case CoreEvent_Removed() when removed != null:
return removed(_that);case CoreEvent_JoinedGroup() when joinedGroup != null:
return joinedGroup(_that);case CoreEvent_MembersChanged() when membersChanged != null:
return membersChanged(_that);case CoreEvent_CommitRefused() when commitRefused != null:
return commitRefused(_that);case CoreEvent_ReaddRequested() when readdRequested != null:
return readdRequested(_that);case CoreEvent_Connection() when connection != null:
return connection(_that);case CoreEvent_PresenceChanged() when presenceChanged != null:
return presenceChanged(_that);case CoreEvent_GamesOffRemoved() when gamesOffRemoved != null:
return gamesOffRemoved(_that);case CoreEvent_Other() when other != null:
return other(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( ChatMessage message)?  message,TResult Function( PlatformInt64 id,  SendState status)?  sendStatus,TResult Function( UserRef user,  String? displayName,  String? about)?  profileChanged,TResult Function( UserRef? sender,  PlatformInt64? acceptedAtMs,  PlatformInt64 chatId)?  unreadable,TResult Function( PlatformInt64 newestExpiredAtMs,  PlatformInt64 chatId)?  gap,TResult Function( PlatformInt64 chatId)?  reactionsChanged,TResult Function()?  chatsChanged,TResult Function( PlatformInt64 chatId)?  chatRead,TResult Function( PlatformInt64 chatId,  Uint8List gameId)?  gameChanged,TResult Function()?  mutePrefsChanged,TResult Function( PlatformInt64 missedSinceMs)?  removedForInactivity,TResult Function()?  rejoined,TResult Function( PlatformInt64 chatId,  UserRef user,  String device)?  readdPrompt,TResult Function()?  readdQuestionsChanged,TResult Function( PlatformInt64 chatId,  List<UserRef> users)?  peopleJoined,TResult Function()?  deviceNamesChanged,TResult Function()?  quietDevicesChanged,TResult Function()?  waitingPeopleChanged,TResult Function( UserRef user)?  inviteMisused,TResult Function( UserRef user)?  lobbyHeld,TResult Function()?  falseLobby,TResult Function( PlatformInt64 chatId,  UserRef user,  String device)?  removePrompt,TResult Function( PlatformInt64 chatId)?  outOfSync,TResult Function( UserRef user)?  identityKeyChanged,TResult Function()?  serverIdentityError,TResult Function( String minAppVersion)?  updateRequired,TResult Function()?  removed,TResult Function()?  joinedGroup,TResult Function( List<MemberDevice> added,  List<MemberDevice> removed,  UserRef? by,  List<MemberDevice> automatic)?  membersChanged,TResult Function( String reason)?  commitRefused,TResult Function( ReaddAnswer outcome)?  readdRequested,TResult Function( ConnectionStatus status)?  connection,TResult Function( UserRef? user)?  presenceChanged,TResult Function( PlatformInt64 chatId,  UserRef user)?  gamesOffRemoved,TResult Function()?  other,required TResult orElse(),}) {final _that = this;
switch (_that) {
case CoreEvent_Message() when message != null:
return message(_that.message);case CoreEvent_SendStatus() when sendStatus != null:
return sendStatus(_that.id,_that.status);case CoreEvent_ProfileChanged() when profileChanged != null:
return profileChanged(_that.user,_that.displayName,_that.about);case CoreEvent_Unreadable() when unreadable != null:
return unreadable(_that.sender,_that.acceptedAtMs,_that.chatId);case CoreEvent_Gap() when gap != null:
return gap(_that.newestExpiredAtMs,_that.chatId);case CoreEvent_ReactionsChanged() when reactionsChanged != null:
return reactionsChanged(_that.chatId);case CoreEvent_ChatsChanged() when chatsChanged != null:
return chatsChanged();case CoreEvent_ChatRead() when chatRead != null:
return chatRead(_that.chatId);case CoreEvent_GameChanged() when gameChanged != null:
return gameChanged(_that.chatId,_that.gameId);case CoreEvent_MutePrefsChanged() when mutePrefsChanged != null:
return mutePrefsChanged();case CoreEvent_RemovedForInactivity() when removedForInactivity != null:
return removedForInactivity(_that.missedSinceMs);case CoreEvent_Rejoined() when rejoined != null:
return rejoined();case CoreEvent_ReaddPrompt() when readdPrompt != null:
return readdPrompt(_that.chatId,_that.user,_that.device);case CoreEvent_ReaddQuestionsChanged() when readdQuestionsChanged != null:
return readdQuestionsChanged();case CoreEvent_PeopleJoined() when peopleJoined != null:
return peopleJoined(_that.chatId,_that.users);case CoreEvent_DeviceNamesChanged() when deviceNamesChanged != null:
return deviceNamesChanged();case CoreEvent_QuietDevicesChanged() when quietDevicesChanged != null:
return quietDevicesChanged();case CoreEvent_WaitingPeopleChanged() when waitingPeopleChanged != null:
return waitingPeopleChanged();case CoreEvent_InviteMisused() when inviteMisused != null:
return inviteMisused(_that.user);case CoreEvent_LobbyHeld() when lobbyHeld != null:
return lobbyHeld(_that.user);case CoreEvent_FalseLobby() when falseLobby != null:
return falseLobby();case CoreEvent_RemovePrompt() when removePrompt != null:
return removePrompt(_that.chatId,_that.user,_that.device);case CoreEvent_OutOfSync() when outOfSync != null:
return outOfSync(_that.chatId);case CoreEvent_IdentityKeyChanged() when identityKeyChanged != null:
return identityKeyChanged(_that.user);case CoreEvent_ServerIdentityError() when serverIdentityError != null:
return serverIdentityError();case CoreEvent_UpdateRequired() when updateRequired != null:
return updateRequired(_that.minAppVersion);case CoreEvent_Removed() when removed != null:
return removed();case CoreEvent_JoinedGroup() when joinedGroup != null:
return joinedGroup();case CoreEvent_MembersChanged() when membersChanged != null:
return membersChanged(_that.added,_that.removed,_that.by,_that.automatic);case CoreEvent_CommitRefused() when commitRefused != null:
return commitRefused(_that.reason);case CoreEvent_ReaddRequested() when readdRequested != null:
return readdRequested(_that.outcome);case CoreEvent_Connection() when connection != null:
return connection(_that.status);case CoreEvent_PresenceChanged() when presenceChanged != null:
return presenceChanged(_that.user);case CoreEvent_GamesOffRemoved() when gamesOffRemoved != null:
return gamesOffRemoved(_that.chatId,_that.user);case CoreEvent_Other() when other != null:
return other();case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( ChatMessage message)  message,required TResult Function( PlatformInt64 id,  SendState status)  sendStatus,required TResult Function( UserRef user,  String? displayName,  String? about)  profileChanged,required TResult Function( UserRef? sender,  PlatformInt64? acceptedAtMs,  PlatformInt64 chatId)  unreadable,required TResult Function( PlatformInt64 newestExpiredAtMs,  PlatformInt64 chatId)  gap,required TResult Function( PlatformInt64 chatId)  reactionsChanged,required TResult Function()  chatsChanged,required TResult Function( PlatformInt64 chatId)  chatRead,required TResult Function( PlatformInt64 chatId,  Uint8List gameId)  gameChanged,required TResult Function()  mutePrefsChanged,required TResult Function( PlatformInt64 missedSinceMs)  removedForInactivity,required TResult Function()  rejoined,required TResult Function( PlatformInt64 chatId,  UserRef user,  String device)  readdPrompt,required TResult Function()  readdQuestionsChanged,required TResult Function( PlatformInt64 chatId,  List<UserRef> users)  peopleJoined,required TResult Function()  deviceNamesChanged,required TResult Function()  quietDevicesChanged,required TResult Function()  waitingPeopleChanged,required TResult Function( UserRef user)  inviteMisused,required TResult Function( UserRef user)  lobbyHeld,required TResult Function()  falseLobby,required TResult Function( PlatformInt64 chatId,  UserRef user,  String device)  removePrompt,required TResult Function( PlatformInt64 chatId)  outOfSync,required TResult Function( UserRef user)  identityKeyChanged,required TResult Function()  serverIdentityError,required TResult Function( String minAppVersion)  updateRequired,required TResult Function()  removed,required TResult Function()  joinedGroup,required TResult Function( List<MemberDevice> added,  List<MemberDevice> removed,  UserRef? by,  List<MemberDevice> automatic)  membersChanged,required TResult Function( String reason)  commitRefused,required TResult Function( ReaddAnswer outcome)  readdRequested,required TResult Function( ConnectionStatus status)  connection,required TResult Function( UserRef? user)  presenceChanged,required TResult Function( PlatformInt64 chatId,  UserRef user)  gamesOffRemoved,required TResult Function()  other,}) {final _that = this;
switch (_that) {
case CoreEvent_Message():
return message(_that.message);case CoreEvent_SendStatus():
return sendStatus(_that.id,_that.status);case CoreEvent_ProfileChanged():
return profileChanged(_that.user,_that.displayName,_that.about);case CoreEvent_Unreadable():
return unreadable(_that.sender,_that.acceptedAtMs,_that.chatId);case CoreEvent_Gap():
return gap(_that.newestExpiredAtMs,_that.chatId);case CoreEvent_ReactionsChanged():
return reactionsChanged(_that.chatId);case CoreEvent_ChatsChanged():
return chatsChanged();case CoreEvent_ChatRead():
return chatRead(_that.chatId);case CoreEvent_GameChanged():
return gameChanged(_that.chatId,_that.gameId);case CoreEvent_MutePrefsChanged():
return mutePrefsChanged();case CoreEvent_RemovedForInactivity():
return removedForInactivity(_that.missedSinceMs);case CoreEvent_Rejoined():
return rejoined();case CoreEvent_ReaddPrompt():
return readdPrompt(_that.chatId,_that.user,_that.device);case CoreEvent_ReaddQuestionsChanged():
return readdQuestionsChanged();case CoreEvent_PeopleJoined():
return peopleJoined(_that.chatId,_that.users);case CoreEvent_DeviceNamesChanged():
return deviceNamesChanged();case CoreEvent_QuietDevicesChanged():
return quietDevicesChanged();case CoreEvent_WaitingPeopleChanged():
return waitingPeopleChanged();case CoreEvent_InviteMisused():
return inviteMisused(_that.user);case CoreEvent_LobbyHeld():
return lobbyHeld(_that.user);case CoreEvent_FalseLobby():
return falseLobby();case CoreEvent_RemovePrompt():
return removePrompt(_that.chatId,_that.user,_that.device);case CoreEvent_OutOfSync():
return outOfSync(_that.chatId);case CoreEvent_IdentityKeyChanged():
return identityKeyChanged(_that.user);case CoreEvent_ServerIdentityError():
return serverIdentityError();case CoreEvent_UpdateRequired():
return updateRequired(_that.minAppVersion);case CoreEvent_Removed():
return removed();case CoreEvent_JoinedGroup():
return joinedGroup();case CoreEvent_MembersChanged():
return membersChanged(_that.added,_that.removed,_that.by,_that.automatic);case CoreEvent_CommitRefused():
return commitRefused(_that.reason);case CoreEvent_ReaddRequested():
return readdRequested(_that.outcome);case CoreEvent_Connection():
return connection(_that.status);case CoreEvent_PresenceChanged():
return presenceChanged(_that.user);case CoreEvent_GamesOffRemoved():
return gamesOffRemoved(_that.chatId,_that.user);case CoreEvent_Other():
return other();}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( ChatMessage message)?  message,TResult? Function( PlatformInt64 id,  SendState status)?  sendStatus,TResult? Function( UserRef user,  String? displayName,  String? about)?  profileChanged,TResult? Function( UserRef? sender,  PlatformInt64? acceptedAtMs,  PlatformInt64 chatId)?  unreadable,TResult? Function( PlatformInt64 newestExpiredAtMs,  PlatformInt64 chatId)?  gap,TResult? Function( PlatformInt64 chatId)?  reactionsChanged,TResult? Function()?  chatsChanged,TResult? Function( PlatformInt64 chatId)?  chatRead,TResult? Function( PlatformInt64 chatId,  Uint8List gameId)?  gameChanged,TResult? Function()?  mutePrefsChanged,TResult? Function( PlatformInt64 missedSinceMs)?  removedForInactivity,TResult? Function()?  rejoined,TResult? Function( PlatformInt64 chatId,  UserRef user,  String device)?  readdPrompt,TResult? Function()?  readdQuestionsChanged,TResult? Function( PlatformInt64 chatId,  List<UserRef> users)?  peopleJoined,TResult? Function()?  deviceNamesChanged,TResult? Function()?  quietDevicesChanged,TResult? Function()?  waitingPeopleChanged,TResult? Function( UserRef user)?  inviteMisused,TResult? Function( UserRef user)?  lobbyHeld,TResult? Function()?  falseLobby,TResult? Function( PlatformInt64 chatId,  UserRef user,  String device)?  removePrompt,TResult? Function( PlatformInt64 chatId)?  outOfSync,TResult? Function( UserRef user)?  identityKeyChanged,TResult? Function()?  serverIdentityError,TResult? Function( String minAppVersion)?  updateRequired,TResult? Function()?  removed,TResult? Function()?  joinedGroup,TResult? Function( List<MemberDevice> added,  List<MemberDevice> removed,  UserRef? by,  List<MemberDevice> automatic)?  membersChanged,TResult? Function( String reason)?  commitRefused,TResult? Function( ReaddAnswer outcome)?  readdRequested,TResult? Function( ConnectionStatus status)?  connection,TResult? Function( UserRef? user)?  presenceChanged,TResult? Function( PlatformInt64 chatId,  UserRef user)?  gamesOffRemoved,TResult? Function()?  other,}) {final _that = this;
switch (_that) {
case CoreEvent_Message() when message != null:
return message(_that.message);case CoreEvent_SendStatus() when sendStatus != null:
return sendStatus(_that.id,_that.status);case CoreEvent_ProfileChanged() when profileChanged != null:
return profileChanged(_that.user,_that.displayName,_that.about);case CoreEvent_Unreadable() when unreadable != null:
return unreadable(_that.sender,_that.acceptedAtMs,_that.chatId);case CoreEvent_Gap() when gap != null:
return gap(_that.newestExpiredAtMs,_that.chatId);case CoreEvent_ReactionsChanged() when reactionsChanged != null:
return reactionsChanged(_that.chatId);case CoreEvent_ChatsChanged() when chatsChanged != null:
return chatsChanged();case CoreEvent_ChatRead() when chatRead != null:
return chatRead(_that.chatId);case CoreEvent_GameChanged() when gameChanged != null:
return gameChanged(_that.chatId,_that.gameId);case CoreEvent_MutePrefsChanged() when mutePrefsChanged != null:
return mutePrefsChanged();case CoreEvent_RemovedForInactivity() when removedForInactivity != null:
return removedForInactivity(_that.missedSinceMs);case CoreEvent_Rejoined() when rejoined != null:
return rejoined();case CoreEvent_ReaddPrompt() when readdPrompt != null:
return readdPrompt(_that.chatId,_that.user,_that.device);case CoreEvent_ReaddQuestionsChanged() when readdQuestionsChanged != null:
return readdQuestionsChanged();case CoreEvent_PeopleJoined() when peopleJoined != null:
return peopleJoined(_that.chatId,_that.users);case CoreEvent_DeviceNamesChanged() when deviceNamesChanged != null:
return deviceNamesChanged();case CoreEvent_QuietDevicesChanged() when quietDevicesChanged != null:
return quietDevicesChanged();case CoreEvent_WaitingPeopleChanged() when waitingPeopleChanged != null:
return waitingPeopleChanged();case CoreEvent_InviteMisused() when inviteMisused != null:
return inviteMisused(_that.user);case CoreEvent_LobbyHeld() when lobbyHeld != null:
return lobbyHeld(_that.user);case CoreEvent_FalseLobby() when falseLobby != null:
return falseLobby();case CoreEvent_RemovePrompt() when removePrompt != null:
return removePrompt(_that.chatId,_that.user,_that.device);case CoreEvent_OutOfSync() when outOfSync != null:
return outOfSync(_that.chatId);case CoreEvent_IdentityKeyChanged() when identityKeyChanged != null:
return identityKeyChanged(_that.user);case CoreEvent_ServerIdentityError() when serverIdentityError != null:
return serverIdentityError();case CoreEvent_UpdateRequired() when updateRequired != null:
return updateRequired(_that.minAppVersion);case CoreEvent_Removed() when removed != null:
return removed();case CoreEvent_JoinedGroup() when joinedGroup != null:
return joinedGroup();case CoreEvent_MembersChanged() when membersChanged != null:
return membersChanged(_that.added,_that.removed,_that.by,_that.automatic);case CoreEvent_CommitRefused() when commitRefused != null:
return commitRefused(_that.reason);case CoreEvent_ReaddRequested() when readdRequested != null:
return readdRequested(_that.outcome);case CoreEvent_Connection() when connection != null:
return connection(_that.status);case CoreEvent_PresenceChanged() when presenceChanged != null:
return presenceChanged(_that.user);case CoreEvent_GamesOffRemoved() when gamesOffRemoved != null:
return gamesOffRemoved(_that.chatId,_that.user);case CoreEvent_Other() when other != null:
return other();case _:
  return null;

}
}

}

/// @nodoc


class CoreEvent_Message extends CoreEvent {
  const CoreEvent_Message({required this.message}): super._();
  

/// The message.
 final  ChatMessage message;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_MessageCopyWith<CoreEvent_Message> get copyWith => _$CoreEvent_MessageCopyWithImpl<CoreEvent_Message>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_Message&&(identical(other.message, message) || other.message == message));
}


@override
int get hashCode => Object.hash(runtimeType,message);

@override
String toString() {
  return 'CoreEvent.message(message: $message)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_MessageCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_MessageCopyWith(CoreEvent_Message value, $Res Function(CoreEvent_Message) _then) = _$CoreEvent_MessageCopyWithImpl;
@useResult
$Res call({
 ChatMessage message
});




}
/// @nodoc
class _$CoreEvent_MessageCopyWithImpl<$Res>
    implements $CoreEvent_MessageCopyWith<$Res> {
  _$CoreEvent_MessageCopyWithImpl(this._self, this._then);

  final CoreEvent_Message _self;
  final $Res Function(CoreEvent_Message) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? message = null,}) {
  return _then(CoreEvent_Message(
message: null == message ? _self.message : message // ignore: cast_nullable_to_non_nullable
as ChatMessage,
  ));
}


}

/// @nodoc


class CoreEvent_SendStatus extends CoreEvent {
  const CoreEvent_SendStatus({required this.id, required this.status}): super._();
  

/// The message's local id.
 final  PlatformInt64 id;
/// Its new status.
 final  SendState status;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_SendStatusCopyWith<CoreEvent_SendStatus> get copyWith => _$CoreEvent_SendStatusCopyWithImpl<CoreEvent_SendStatus>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_SendStatus&&(identical(other.id, id) || other.id == id)&&(identical(other.status, status) || other.status == status));
}


@override
int get hashCode => Object.hash(runtimeType,id,status);

@override
String toString() {
  return 'CoreEvent.sendStatus(id: $id, status: $status)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_SendStatusCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_SendStatusCopyWith(CoreEvent_SendStatus value, $Res Function(CoreEvent_SendStatus) _then) = _$CoreEvent_SendStatusCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 id, SendState status
});


$SendStateCopyWith<$Res> get status;

}
/// @nodoc
class _$CoreEvent_SendStatusCopyWithImpl<$Res>
    implements $CoreEvent_SendStatusCopyWith<$Res> {
  _$CoreEvent_SendStatusCopyWithImpl(this._self, this._then);

  final CoreEvent_SendStatus _self;
  final $Res Function(CoreEvent_SendStatus) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? id = null,Object? status = null,}) {
  return _then(CoreEvent_SendStatus(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as PlatformInt64,status: null == status ? _self.status : status // ignore: cast_nullable_to_non_nullable
as SendState,
  ));
}

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@override
@pragma('vm:prefer-inline')
$SendStateCopyWith<$Res> get status {
  
  return $SendStateCopyWith<$Res>(_self.status, (value) {
    return _then(_self.copyWith(status: value));
  });
}
}

/// @nodoc


class CoreEvent_ProfileChanged extends CoreEvent {
  const CoreEvent_ProfileChanged({required this.user, this.displayName, this.about}): super._();
  

/// The user.
 final  UserRef user;
/// The display name, if set.
 final  String? displayName;
/// The "about" text, if set.
 final  String? about;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_ProfileChangedCopyWith<CoreEvent_ProfileChanged> get copyWith => _$CoreEvent_ProfileChangedCopyWithImpl<CoreEvent_ProfileChanged>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_ProfileChanged&&(identical(other.user, user) || other.user == user)&&(identical(other.displayName, displayName) || other.displayName == displayName)&&(identical(other.about, about) || other.about == about));
}


@override
int get hashCode => Object.hash(runtimeType,user,displayName,about);

@override
String toString() {
  return 'CoreEvent.profileChanged(user: $user, displayName: $displayName, about: $about)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_ProfileChangedCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_ProfileChangedCopyWith(CoreEvent_ProfileChanged value, $Res Function(CoreEvent_ProfileChanged) _then) = _$CoreEvent_ProfileChangedCopyWithImpl;
@useResult
$Res call({
 UserRef user, String? displayName, String? about
});




}
/// @nodoc
class _$CoreEvent_ProfileChangedCopyWithImpl<$Res>
    implements $CoreEvent_ProfileChangedCopyWith<$Res> {
  _$CoreEvent_ProfileChangedCopyWithImpl(this._self, this._then);

  final CoreEvent_ProfileChanged _self;
  final $Res Function(CoreEvent_ProfileChanged) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? user = null,Object? displayName = freezed,Object? about = freezed,}) {
  return _then(CoreEvent_ProfileChanged(
user: null == user ? _self.user : user // ignore: cast_nullable_to_non_nullable
as UserRef,displayName: freezed == displayName ? _self.displayName : displayName // ignore: cast_nullable_to_non_nullable
as String?,about: freezed == about ? _self.about : about // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc


class CoreEvent_Unreadable extends CoreEvent {
  const CoreEvent_Unreadable({this.sender, this.acceptedAtMs, required this.chatId}): super._();
  

/// Who the server says sent it.
 final  UserRef? sender;
/// When the server accepted it.
 final  PlatformInt64? acceptedAtMs;
/// The chat it was for.
 final  PlatformInt64 chatId;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_UnreadableCopyWith<CoreEvent_Unreadable> get copyWith => _$CoreEvent_UnreadableCopyWithImpl<CoreEvent_Unreadable>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_Unreadable&&(identical(other.sender, sender) || other.sender == sender)&&(identical(other.acceptedAtMs, acceptedAtMs) || other.acceptedAtMs == acceptedAtMs)&&(identical(other.chatId, chatId) || other.chatId == chatId));
}


@override
int get hashCode => Object.hash(runtimeType,sender,acceptedAtMs,chatId);

@override
String toString() {
  return 'CoreEvent.unreadable(sender: $sender, acceptedAtMs: $acceptedAtMs, chatId: $chatId)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_UnreadableCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_UnreadableCopyWith(CoreEvent_Unreadable value, $Res Function(CoreEvent_Unreadable) _then) = _$CoreEvent_UnreadableCopyWithImpl;
@useResult
$Res call({
 UserRef? sender, PlatformInt64? acceptedAtMs, PlatformInt64 chatId
});




}
/// @nodoc
class _$CoreEvent_UnreadableCopyWithImpl<$Res>
    implements $CoreEvent_UnreadableCopyWith<$Res> {
  _$CoreEvent_UnreadableCopyWithImpl(this._self, this._then);

  final CoreEvent_Unreadable _self;
  final $Res Function(CoreEvent_Unreadable) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? sender = freezed,Object? acceptedAtMs = freezed,Object? chatId = null,}) {
  return _then(CoreEvent_Unreadable(
sender: freezed == sender ? _self.sender : sender // ignore: cast_nullable_to_non_nullable
as UserRef?,acceptedAtMs: freezed == acceptedAtMs ? _self.acceptedAtMs : acceptedAtMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64?,chatId: null == chatId ? _self.chatId : chatId // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc


class CoreEvent_Gap extends CoreEvent {
  const CoreEvent_Gap({required this.newestExpiredAtMs, required this.chatId}): super._();
  

/// `accepted_at` of the newest expired message.
 final  PlatformInt64 newestExpiredAtMs;
/// The chat they were for.
 final  PlatformInt64 chatId;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_GapCopyWith<CoreEvent_Gap> get copyWith => _$CoreEvent_GapCopyWithImpl<CoreEvent_Gap>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_Gap&&(identical(other.newestExpiredAtMs, newestExpiredAtMs) || other.newestExpiredAtMs == newestExpiredAtMs)&&(identical(other.chatId, chatId) || other.chatId == chatId));
}


@override
int get hashCode => Object.hash(runtimeType,newestExpiredAtMs,chatId);

@override
String toString() {
  return 'CoreEvent.gap(newestExpiredAtMs: $newestExpiredAtMs, chatId: $chatId)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_GapCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_GapCopyWith(CoreEvent_Gap value, $Res Function(CoreEvent_Gap) _then) = _$CoreEvent_GapCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 newestExpiredAtMs, PlatformInt64 chatId
});




}
/// @nodoc
class _$CoreEvent_GapCopyWithImpl<$Res>
    implements $CoreEvent_GapCopyWith<$Res> {
  _$CoreEvent_GapCopyWithImpl(this._self, this._then);

  final CoreEvent_Gap _self;
  final $Res Function(CoreEvent_Gap) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? newestExpiredAtMs = null,Object? chatId = null,}) {
  return _then(CoreEvent_Gap(
newestExpiredAtMs: null == newestExpiredAtMs ? _self.newestExpiredAtMs : newestExpiredAtMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64,chatId: null == chatId ? _self.chatId : chatId // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc


class CoreEvent_ReactionsChanged extends CoreEvent {
  const CoreEvent_ReactionsChanged({required this.chatId}): super._();
  

/// The chat.
 final  PlatformInt64 chatId;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_ReactionsChangedCopyWith<CoreEvent_ReactionsChanged> get copyWith => _$CoreEvent_ReactionsChangedCopyWithImpl<CoreEvent_ReactionsChanged>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_ReactionsChanged&&(identical(other.chatId, chatId) || other.chatId == chatId));
}


@override
int get hashCode => Object.hash(runtimeType,chatId);

@override
String toString() {
  return 'CoreEvent.reactionsChanged(chatId: $chatId)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_ReactionsChangedCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_ReactionsChangedCopyWith(CoreEvent_ReactionsChanged value, $Res Function(CoreEvent_ReactionsChanged) _then) = _$CoreEvent_ReactionsChangedCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 chatId
});




}
/// @nodoc
class _$CoreEvent_ReactionsChangedCopyWithImpl<$Res>
    implements $CoreEvent_ReactionsChangedCopyWith<$Res> {
  _$CoreEvent_ReactionsChangedCopyWithImpl(this._self, this._then);

  final CoreEvent_ReactionsChanged _self;
  final $Res Function(CoreEvent_ReactionsChanged) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? chatId = null,}) {
  return _then(CoreEvent_ReactionsChanged(
chatId: null == chatId ? _self.chatId : chatId // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc


class CoreEvent_ChatsChanged extends CoreEvent {
  const CoreEvent_ChatsChanged(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_ChatsChanged);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'CoreEvent.chatsChanged()';
}


}




/// @nodoc


class CoreEvent_ChatRead extends CoreEvent {
  const CoreEvent_ChatRead({required this.chatId}): super._();
  

/// The conversation that was read (0 is the lobby).
 final  PlatformInt64 chatId;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_ChatReadCopyWith<CoreEvent_ChatRead> get copyWith => _$CoreEvent_ChatReadCopyWithImpl<CoreEvent_ChatRead>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_ChatRead&&(identical(other.chatId, chatId) || other.chatId == chatId));
}


@override
int get hashCode => Object.hash(runtimeType,chatId);

@override
String toString() {
  return 'CoreEvent.chatRead(chatId: $chatId)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_ChatReadCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_ChatReadCopyWith(CoreEvent_ChatRead value, $Res Function(CoreEvent_ChatRead) _then) = _$CoreEvent_ChatReadCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 chatId
});




}
/// @nodoc
class _$CoreEvent_ChatReadCopyWithImpl<$Res>
    implements $CoreEvent_ChatReadCopyWith<$Res> {
  _$CoreEvent_ChatReadCopyWithImpl(this._self, this._then);

  final CoreEvent_ChatRead _self;
  final $Res Function(CoreEvent_ChatRead) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? chatId = null,}) {
  return _then(CoreEvent_ChatRead(
chatId: null == chatId ? _self.chatId : chatId // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc


class CoreEvent_GameChanged extends CoreEvent {
  const CoreEvent_GameChanged({required this.chatId, required this.gameId}): super._();
  

/// The chat the game is in (0 is the lobby).
 final  PlatformInt64 chatId;
/// The 16-byte game id.
 final  Uint8List gameId;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_GameChangedCopyWith<CoreEvent_GameChanged> get copyWith => _$CoreEvent_GameChangedCopyWithImpl<CoreEvent_GameChanged>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_GameChanged&&(identical(other.chatId, chatId) || other.chatId == chatId)&&const DeepCollectionEquality().equals(other.gameId, gameId));
}


@override
int get hashCode => Object.hash(runtimeType,chatId,const DeepCollectionEquality().hash(gameId));

@override
String toString() {
  return 'CoreEvent.gameChanged(chatId: $chatId, gameId: $gameId)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_GameChangedCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_GameChangedCopyWith(CoreEvent_GameChanged value, $Res Function(CoreEvent_GameChanged) _then) = _$CoreEvent_GameChangedCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 chatId, Uint8List gameId
});




}
/// @nodoc
class _$CoreEvent_GameChangedCopyWithImpl<$Res>
    implements $CoreEvent_GameChangedCopyWith<$Res> {
  _$CoreEvent_GameChangedCopyWithImpl(this._self, this._then);

  final CoreEvent_GameChanged _self;
  final $Res Function(CoreEvent_GameChanged) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? chatId = null,Object? gameId = null,}) {
  return _then(CoreEvent_GameChanged(
chatId: null == chatId ? _self.chatId : chatId // ignore: cast_nullable_to_non_nullable
as PlatformInt64,gameId: null == gameId ? _self.gameId : gameId // ignore: cast_nullable_to_non_nullable
as Uint8List,
  ));
}


}

/// @nodoc


class CoreEvent_MutePrefsChanged extends CoreEvent {
  const CoreEvent_MutePrefsChanged(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_MutePrefsChanged);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'CoreEvent.mutePrefsChanged()';
}


}




/// @nodoc


class CoreEvent_RemovedForInactivity extends CoreEvent {
  const CoreEvent_RemovedForInactivity({required this.missedSinceMs}): super._();
  

/// Start of the missed period.
 final  PlatformInt64 missedSinceMs;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_RemovedForInactivityCopyWith<CoreEvent_RemovedForInactivity> get copyWith => _$CoreEvent_RemovedForInactivityCopyWithImpl<CoreEvent_RemovedForInactivity>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_RemovedForInactivity&&(identical(other.missedSinceMs, missedSinceMs) || other.missedSinceMs == missedSinceMs));
}


@override
int get hashCode => Object.hash(runtimeType,missedSinceMs);

@override
String toString() {
  return 'CoreEvent.removedForInactivity(missedSinceMs: $missedSinceMs)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_RemovedForInactivityCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_RemovedForInactivityCopyWith(CoreEvent_RemovedForInactivity value, $Res Function(CoreEvent_RemovedForInactivity) _then) = _$CoreEvent_RemovedForInactivityCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 missedSinceMs
});




}
/// @nodoc
class _$CoreEvent_RemovedForInactivityCopyWithImpl<$Res>
    implements $CoreEvent_RemovedForInactivityCopyWith<$Res> {
  _$CoreEvent_RemovedForInactivityCopyWithImpl(this._self, this._then);

  final CoreEvent_RemovedForInactivity _self;
  final $Res Function(CoreEvent_RemovedForInactivity) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? missedSinceMs = null,}) {
  return _then(CoreEvent_RemovedForInactivity(
missedSinceMs: null == missedSinceMs ? _self.missedSinceMs : missedSinceMs // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc


class CoreEvent_Rejoined extends CoreEvent {
  const CoreEvent_Rejoined(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_Rejoined);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'CoreEvent.rejoined()';
}


}




/// @nodoc


class CoreEvent_ReaddPrompt extends CoreEvent {
  const CoreEvent_ReaddPrompt({required this.chatId, required this.user, required this.device}): super._();
  

/// The chat the device would be re-added to (0 is the lobby).
 final  PlatformInt64 chatId;
/// The user whose device it is.
 final  UserRef user;
/// The device to re-add, hex.
 final  String device;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_ReaddPromptCopyWith<CoreEvent_ReaddPrompt> get copyWith => _$CoreEvent_ReaddPromptCopyWithImpl<CoreEvent_ReaddPrompt>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_ReaddPrompt&&(identical(other.chatId, chatId) || other.chatId == chatId)&&(identical(other.user, user) || other.user == user)&&(identical(other.device, device) || other.device == device));
}


@override
int get hashCode => Object.hash(runtimeType,chatId,user,device);

@override
String toString() {
  return 'CoreEvent.readdPrompt(chatId: $chatId, user: $user, device: $device)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_ReaddPromptCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_ReaddPromptCopyWith(CoreEvent_ReaddPrompt value, $Res Function(CoreEvent_ReaddPrompt) _then) = _$CoreEvent_ReaddPromptCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 chatId, UserRef user, String device
});




}
/// @nodoc
class _$CoreEvent_ReaddPromptCopyWithImpl<$Res>
    implements $CoreEvent_ReaddPromptCopyWith<$Res> {
  _$CoreEvent_ReaddPromptCopyWithImpl(this._self, this._then);

  final CoreEvent_ReaddPrompt _self;
  final $Res Function(CoreEvent_ReaddPrompt) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? chatId = null,Object? user = null,Object? device = null,}) {
  return _then(CoreEvent_ReaddPrompt(
chatId: null == chatId ? _self.chatId : chatId // ignore: cast_nullable_to_non_nullable
as PlatformInt64,user: null == user ? _self.user : user // ignore: cast_nullable_to_non_nullable
as UserRef,device: null == device ? _self.device : device // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class CoreEvent_ReaddQuestionsChanged extends CoreEvent {
  const CoreEvent_ReaddQuestionsChanged(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_ReaddQuestionsChanged);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'CoreEvent.readdQuestionsChanged()';
}


}




/// @nodoc


class CoreEvent_PeopleJoined extends CoreEvent {
  const CoreEvent_PeopleJoined({required this.chatId, required final  List<UserRef> users}): _users = users,super._();
  

/// The chat they joined.
 final  PlatformInt64 chatId;
/// Who joined.
 final  List<UserRef> _users;
/// Who joined.
 List<UserRef> get users {
  if (_users is EqualUnmodifiableListView) return _users;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_users);
}


/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_PeopleJoinedCopyWith<CoreEvent_PeopleJoined> get copyWith => _$CoreEvent_PeopleJoinedCopyWithImpl<CoreEvent_PeopleJoined>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_PeopleJoined&&(identical(other.chatId, chatId) || other.chatId == chatId)&&const DeepCollectionEquality().equals(other._users, _users));
}


@override
int get hashCode => Object.hash(runtimeType,chatId,const DeepCollectionEquality().hash(_users));

@override
String toString() {
  return 'CoreEvent.peopleJoined(chatId: $chatId, users: $users)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_PeopleJoinedCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_PeopleJoinedCopyWith(CoreEvent_PeopleJoined value, $Res Function(CoreEvent_PeopleJoined) _then) = _$CoreEvent_PeopleJoinedCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 chatId, List<UserRef> users
});




}
/// @nodoc
class _$CoreEvent_PeopleJoinedCopyWithImpl<$Res>
    implements $CoreEvent_PeopleJoinedCopyWith<$Res> {
  _$CoreEvent_PeopleJoinedCopyWithImpl(this._self, this._then);

  final CoreEvent_PeopleJoined _self;
  final $Res Function(CoreEvent_PeopleJoined) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? chatId = null,Object? users = null,}) {
  return _then(CoreEvent_PeopleJoined(
chatId: null == chatId ? _self.chatId : chatId // ignore: cast_nullable_to_non_nullable
as PlatformInt64,users: null == users ? _self._users : users // ignore: cast_nullable_to_non_nullable
as List<UserRef>,
  ));
}


}

/// @nodoc


class CoreEvent_DeviceNamesChanged extends CoreEvent {
  const CoreEvent_DeviceNamesChanged(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_DeviceNamesChanged);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'CoreEvent.deviceNamesChanged()';
}


}




/// @nodoc


class CoreEvent_QuietDevicesChanged extends CoreEvent {
  const CoreEvent_QuietDevicesChanged(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_QuietDevicesChanged);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'CoreEvent.quietDevicesChanged()';
}


}




/// @nodoc


class CoreEvent_WaitingPeopleChanged extends CoreEvent {
  const CoreEvent_WaitingPeopleChanged(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_WaitingPeopleChanged);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'CoreEvent.waitingPeopleChanged()';
}


}




/// @nodoc


class CoreEvent_InviteMisused extends CoreEvent {
  const CoreEvent_InviteMisused({required this.user}): super._();
  

/// Who came in.
 final  UserRef user;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_InviteMisusedCopyWith<CoreEvent_InviteMisused> get copyWith => _$CoreEvent_InviteMisusedCopyWithImpl<CoreEvent_InviteMisused>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_InviteMisused&&(identical(other.user, user) || other.user == user));
}


@override
int get hashCode => Object.hash(runtimeType,user);

@override
String toString() {
  return 'CoreEvent.inviteMisused(user: $user)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_InviteMisusedCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_InviteMisusedCopyWith(CoreEvent_InviteMisused value, $Res Function(CoreEvent_InviteMisused) _then) = _$CoreEvent_InviteMisusedCopyWithImpl;
@useResult
$Res call({
 UserRef user
});




}
/// @nodoc
class _$CoreEvent_InviteMisusedCopyWithImpl<$Res>
    implements $CoreEvent_InviteMisusedCopyWith<$Res> {
  _$CoreEvent_InviteMisusedCopyWithImpl(this._self, this._then);

  final CoreEvent_InviteMisused _self;
  final $Res Function(CoreEvent_InviteMisused) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? user = null,}) {
  return _then(CoreEvent_InviteMisused(
user: null == user ? _self.user : user // ignore: cast_nullable_to_non_nullable
as UserRef,
  ));
}


}

/// @nodoc


class CoreEvent_LobbyHeld extends CoreEvent {
  const CoreEvent_LobbyHeld({required this.user}): super._();
  

/// The admin.
 final  UserRef user;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_LobbyHeldCopyWith<CoreEvent_LobbyHeld> get copyWith => _$CoreEvent_LobbyHeldCopyWithImpl<CoreEvent_LobbyHeld>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_LobbyHeld&&(identical(other.user, user) || other.user == user));
}


@override
int get hashCode => Object.hash(runtimeType,user);

@override
String toString() {
  return 'CoreEvent.lobbyHeld(user: $user)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_LobbyHeldCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_LobbyHeldCopyWith(CoreEvent_LobbyHeld value, $Res Function(CoreEvent_LobbyHeld) _then) = _$CoreEvent_LobbyHeldCopyWithImpl;
@useResult
$Res call({
 UserRef user
});




}
/// @nodoc
class _$CoreEvent_LobbyHeldCopyWithImpl<$Res>
    implements $CoreEvent_LobbyHeldCopyWith<$Res> {
  _$CoreEvent_LobbyHeldCopyWithImpl(this._self, this._then);

  final CoreEvent_LobbyHeld _self;
  final $Res Function(CoreEvent_LobbyHeld) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? user = null,}) {
  return _then(CoreEvent_LobbyHeld(
user: null == user ? _self.user : user // ignore: cast_nullable_to_non_nullable
as UserRef,
  ));
}


}

/// @nodoc


class CoreEvent_FalseLobby extends CoreEvent {
  const CoreEvent_FalseLobby(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_FalseLobby);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'CoreEvent.falseLobby()';
}


}




/// @nodoc


class CoreEvent_RemovePrompt extends CoreEvent {
  const CoreEvent_RemovePrompt({required this.chatId, required this.user, required this.device}): super._();
  

/// The chat the extra device is in (0 is the lobby).
 final  PlatformInt64 chatId;
/// The user whose device it is.
 final  UserRef user;
/// The extra device, hex.
 final  String device;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_RemovePromptCopyWith<CoreEvent_RemovePrompt> get copyWith => _$CoreEvent_RemovePromptCopyWithImpl<CoreEvent_RemovePrompt>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_RemovePrompt&&(identical(other.chatId, chatId) || other.chatId == chatId)&&(identical(other.user, user) || other.user == user)&&(identical(other.device, device) || other.device == device));
}


@override
int get hashCode => Object.hash(runtimeType,chatId,user,device);

@override
String toString() {
  return 'CoreEvent.removePrompt(chatId: $chatId, user: $user, device: $device)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_RemovePromptCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_RemovePromptCopyWith(CoreEvent_RemovePrompt value, $Res Function(CoreEvent_RemovePrompt) _then) = _$CoreEvent_RemovePromptCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 chatId, UserRef user, String device
});




}
/// @nodoc
class _$CoreEvent_RemovePromptCopyWithImpl<$Res>
    implements $CoreEvent_RemovePromptCopyWith<$Res> {
  _$CoreEvent_RemovePromptCopyWithImpl(this._self, this._then);

  final CoreEvent_RemovePrompt _self;
  final $Res Function(CoreEvent_RemovePrompt) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? chatId = null,Object? user = null,Object? device = null,}) {
  return _then(CoreEvent_RemovePrompt(
chatId: null == chatId ? _self.chatId : chatId // ignore: cast_nullable_to_non_nullable
as PlatformInt64,user: null == user ? _self.user : user // ignore: cast_nullable_to_non_nullable
as UserRef,device: null == device ? _self.device : device // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class CoreEvent_OutOfSync extends CoreEvent {
  const CoreEvent_OutOfSync({required this.chatId}): super._();
  

/// The chat that is out of sync (0 is the lobby).
 final  PlatformInt64 chatId;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_OutOfSyncCopyWith<CoreEvent_OutOfSync> get copyWith => _$CoreEvent_OutOfSyncCopyWithImpl<CoreEvent_OutOfSync>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_OutOfSync&&(identical(other.chatId, chatId) || other.chatId == chatId));
}


@override
int get hashCode => Object.hash(runtimeType,chatId);

@override
String toString() {
  return 'CoreEvent.outOfSync(chatId: $chatId)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_OutOfSyncCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_OutOfSyncCopyWith(CoreEvent_OutOfSync value, $Res Function(CoreEvent_OutOfSync) _then) = _$CoreEvent_OutOfSyncCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 chatId
});




}
/// @nodoc
class _$CoreEvent_OutOfSyncCopyWithImpl<$Res>
    implements $CoreEvent_OutOfSyncCopyWith<$Res> {
  _$CoreEvent_OutOfSyncCopyWithImpl(this._self, this._then);

  final CoreEvent_OutOfSync _self;
  final $Res Function(CoreEvent_OutOfSync) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? chatId = null,}) {
  return _then(CoreEvent_OutOfSync(
chatId: null == chatId ? _self.chatId : chatId // ignore: cast_nullable_to_non_nullable
as PlatformInt64,
  ));
}


}

/// @nodoc


class CoreEvent_IdentityKeyChanged extends CoreEvent {
  const CoreEvent_IdentityKeyChanged({required this.user}): super._();
  

/// The user.
 final  UserRef user;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_IdentityKeyChangedCopyWith<CoreEvent_IdentityKeyChanged> get copyWith => _$CoreEvent_IdentityKeyChangedCopyWithImpl<CoreEvent_IdentityKeyChanged>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_IdentityKeyChanged&&(identical(other.user, user) || other.user == user));
}


@override
int get hashCode => Object.hash(runtimeType,user);

@override
String toString() {
  return 'CoreEvent.identityKeyChanged(user: $user)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_IdentityKeyChangedCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_IdentityKeyChangedCopyWith(CoreEvent_IdentityKeyChanged value, $Res Function(CoreEvent_IdentityKeyChanged) _then) = _$CoreEvent_IdentityKeyChangedCopyWithImpl;
@useResult
$Res call({
 UserRef user
});




}
/// @nodoc
class _$CoreEvent_IdentityKeyChangedCopyWithImpl<$Res>
    implements $CoreEvent_IdentityKeyChangedCopyWith<$Res> {
  _$CoreEvent_IdentityKeyChangedCopyWithImpl(this._self, this._then);

  final CoreEvent_IdentityKeyChanged _self;
  final $Res Function(CoreEvent_IdentityKeyChanged) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? user = null,}) {
  return _then(CoreEvent_IdentityKeyChanged(
user: null == user ? _self.user : user // ignore: cast_nullable_to_non_nullable
as UserRef,
  ));
}


}

/// @nodoc


class CoreEvent_ServerIdentityError extends CoreEvent {
  const CoreEvent_ServerIdentityError(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_ServerIdentityError);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'CoreEvent.serverIdentityError()';
}


}




/// @nodoc


class CoreEvent_UpdateRequired extends CoreEvent {
  const CoreEvent_UpdateRequired({required this.minAppVersion}): super._();
  

/// The server's minimum app version.
 final  String minAppVersion;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_UpdateRequiredCopyWith<CoreEvent_UpdateRequired> get copyWith => _$CoreEvent_UpdateRequiredCopyWithImpl<CoreEvent_UpdateRequired>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_UpdateRequired&&(identical(other.minAppVersion, minAppVersion) || other.minAppVersion == minAppVersion));
}


@override
int get hashCode => Object.hash(runtimeType,minAppVersion);

@override
String toString() {
  return 'CoreEvent.updateRequired(minAppVersion: $minAppVersion)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_UpdateRequiredCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_UpdateRequiredCopyWith(CoreEvent_UpdateRequired value, $Res Function(CoreEvent_UpdateRequired) _then) = _$CoreEvent_UpdateRequiredCopyWithImpl;
@useResult
$Res call({
 String minAppVersion
});




}
/// @nodoc
class _$CoreEvent_UpdateRequiredCopyWithImpl<$Res>
    implements $CoreEvent_UpdateRequiredCopyWith<$Res> {
  _$CoreEvent_UpdateRequiredCopyWithImpl(this._self, this._then);

  final CoreEvent_UpdateRequired _self;
  final $Res Function(CoreEvent_UpdateRequired) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? minAppVersion = null,}) {
  return _then(CoreEvent_UpdateRequired(
minAppVersion: null == minAppVersion ? _self.minAppVersion : minAppVersion // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class CoreEvent_Removed extends CoreEvent {
  const CoreEvent_Removed(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_Removed);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'CoreEvent.removed()';
}


}




/// @nodoc


class CoreEvent_JoinedGroup extends CoreEvent {
  const CoreEvent_JoinedGroup(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_JoinedGroup);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'CoreEvent.joinedGroup()';
}


}




/// @nodoc


class CoreEvent_MembersChanged extends CoreEvent {
  const CoreEvent_MembersChanged({required final  List<MemberDevice> added, required final  List<MemberDevice> removed, this.by, required final  List<MemberDevice> automatic}): _added = added,_removed = removed,_automatic = automatic,super._();
  

/// Devices added.
 final  List<MemberDevice> _added;
/// Devices added.
 List<MemberDevice> get added {
  if (_added is EqualUnmodifiableListView) return _added;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_added);
}

/// Devices removed.
 final  List<MemberDevice> _removed;
/// Devices removed.
 List<MemberDevice> get removed {
  if (_removed is EqualUnmodifiableListView) return _removed;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_removed);
}

/// The committer's user; unset when this device joined.
 final  UserRef? by;
/// Those of `added` and `removed` that changed automatically
/// (inactivity Removes and re-adds): no notice for them.
 final  List<MemberDevice> _automatic;
/// Those of `added` and `removed` that changed automatically
/// (inactivity Removes and re-adds): no notice for them.
 List<MemberDevice> get automatic {
  if (_automatic is EqualUnmodifiableListView) return _automatic;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_automatic);
}


/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_MembersChangedCopyWith<CoreEvent_MembersChanged> get copyWith => _$CoreEvent_MembersChangedCopyWithImpl<CoreEvent_MembersChanged>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_MembersChanged&&const DeepCollectionEquality().equals(other._added, _added)&&const DeepCollectionEquality().equals(other._removed, _removed)&&(identical(other.by, by) || other.by == by)&&const DeepCollectionEquality().equals(other._automatic, _automatic));
}


@override
int get hashCode => Object.hash(runtimeType,const DeepCollectionEquality().hash(_added),const DeepCollectionEquality().hash(_removed),by,const DeepCollectionEquality().hash(_automatic));

@override
String toString() {
  return 'CoreEvent.membersChanged(added: $added, removed: $removed, by: $by, automatic: $automatic)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_MembersChangedCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_MembersChangedCopyWith(CoreEvent_MembersChanged value, $Res Function(CoreEvent_MembersChanged) _then) = _$CoreEvent_MembersChangedCopyWithImpl;
@useResult
$Res call({
 List<MemberDevice> added, List<MemberDevice> removed, UserRef? by, List<MemberDevice> automatic
});




}
/// @nodoc
class _$CoreEvent_MembersChangedCopyWithImpl<$Res>
    implements $CoreEvent_MembersChangedCopyWith<$Res> {
  _$CoreEvent_MembersChangedCopyWithImpl(this._self, this._then);

  final CoreEvent_MembersChanged _self;
  final $Res Function(CoreEvent_MembersChanged) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? added = null,Object? removed = null,Object? by = freezed,Object? automatic = null,}) {
  return _then(CoreEvent_MembersChanged(
added: null == added ? _self._added : added // ignore: cast_nullable_to_non_nullable
as List<MemberDevice>,removed: null == removed ? _self._removed : removed // ignore: cast_nullable_to_non_nullable
as List<MemberDevice>,by: freezed == by ? _self.by : by // ignore: cast_nullable_to_non_nullable
as UserRef?,automatic: null == automatic ? _self._automatic : automatic // ignore: cast_nullable_to_non_nullable
as List<MemberDevice>,
  ));
}


}

/// @nodoc


class CoreEvent_CommitRefused extends CoreEvent {
  const CoreEvent_CommitRefused({required this.reason}): super._();
  

/// Why, for display.
 final  String reason;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_CommitRefusedCopyWith<CoreEvent_CommitRefused> get copyWith => _$CoreEvent_CommitRefusedCopyWithImpl<CoreEvent_CommitRefused>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_CommitRefused&&(identical(other.reason, reason) || other.reason == reason));
}


@override
int get hashCode => Object.hash(runtimeType,reason);

@override
String toString() {
  return 'CoreEvent.commitRefused(reason: $reason)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_CommitRefusedCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_CommitRefusedCopyWith(CoreEvent_CommitRefused value, $Res Function(CoreEvent_CommitRefused) _then) = _$CoreEvent_CommitRefusedCopyWithImpl;
@useResult
$Res call({
 String reason
});




}
/// @nodoc
class _$CoreEvent_CommitRefusedCopyWithImpl<$Res>
    implements $CoreEvent_CommitRefusedCopyWith<$Res> {
  _$CoreEvent_CommitRefusedCopyWithImpl(this._self, this._then);

  final CoreEvent_CommitRefused _self;
  final $Res Function(CoreEvent_CommitRefused) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? reason = null,}) {
  return _then(CoreEvent_CommitRefused(
reason: null == reason ? _self.reason : reason // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class CoreEvent_ReaddRequested extends CoreEvent {
  const CoreEvent_ReaddRequested({required this.outcome}): super._();
  

/// What the server answered.
 final  ReaddAnswer outcome;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_ReaddRequestedCopyWith<CoreEvent_ReaddRequested> get copyWith => _$CoreEvent_ReaddRequestedCopyWithImpl<CoreEvent_ReaddRequested>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_ReaddRequested&&(identical(other.outcome, outcome) || other.outcome == outcome));
}


@override
int get hashCode => Object.hash(runtimeType,outcome);

@override
String toString() {
  return 'CoreEvent.readdRequested(outcome: $outcome)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_ReaddRequestedCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_ReaddRequestedCopyWith(CoreEvent_ReaddRequested value, $Res Function(CoreEvent_ReaddRequested) _then) = _$CoreEvent_ReaddRequestedCopyWithImpl;
@useResult
$Res call({
 ReaddAnswer outcome
});




}
/// @nodoc
class _$CoreEvent_ReaddRequestedCopyWithImpl<$Res>
    implements $CoreEvent_ReaddRequestedCopyWith<$Res> {
  _$CoreEvent_ReaddRequestedCopyWithImpl(this._self, this._then);

  final CoreEvent_ReaddRequested _self;
  final $Res Function(CoreEvent_ReaddRequested) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? outcome = null,}) {
  return _then(CoreEvent_ReaddRequested(
outcome: null == outcome ? _self.outcome : outcome // ignore: cast_nullable_to_non_nullable
as ReaddAnswer,
  ));
}


}

/// @nodoc


class CoreEvent_Connection extends CoreEvent {
  const CoreEvent_Connection({required this.status}): super._();
  

/// The new state.
 final  ConnectionStatus status;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_ConnectionCopyWith<CoreEvent_Connection> get copyWith => _$CoreEvent_ConnectionCopyWithImpl<CoreEvent_Connection>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_Connection&&(identical(other.status, status) || other.status == status));
}


@override
int get hashCode => Object.hash(runtimeType,status);

@override
String toString() {
  return 'CoreEvent.connection(status: $status)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_ConnectionCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_ConnectionCopyWith(CoreEvent_Connection value, $Res Function(CoreEvent_Connection) _then) = _$CoreEvent_ConnectionCopyWithImpl;
@useResult
$Res call({
 ConnectionStatus status
});




}
/// @nodoc
class _$CoreEvent_ConnectionCopyWithImpl<$Res>
    implements $CoreEvent_ConnectionCopyWith<$Res> {
  _$CoreEvent_ConnectionCopyWithImpl(this._self, this._then);

  final CoreEvent_Connection _self;
  final $Res Function(CoreEvent_Connection) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? status = null,}) {
  return _then(CoreEvent_Connection(
status: null == status ? _self.status : status // ignore: cast_nullable_to_non_nullable
as ConnectionStatus,
  ));
}


}

/// @nodoc


class CoreEvent_PresenceChanged extends CoreEvent {
  const CoreEvent_PresenceChanged({this.user}): super._();
  

/// The peer whose flag changed, or unset for this user's own flag.
 final  UserRef? user;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_PresenceChangedCopyWith<CoreEvent_PresenceChanged> get copyWith => _$CoreEvent_PresenceChangedCopyWithImpl<CoreEvent_PresenceChanged>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_PresenceChanged&&(identical(other.user, user) || other.user == user));
}


@override
int get hashCode => Object.hash(runtimeType,user);

@override
String toString() {
  return 'CoreEvent.presenceChanged(user: $user)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_PresenceChangedCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_PresenceChangedCopyWith(CoreEvent_PresenceChanged value, $Res Function(CoreEvent_PresenceChanged) _then) = _$CoreEvent_PresenceChangedCopyWithImpl;
@useResult
$Res call({
 UserRef? user
});




}
/// @nodoc
class _$CoreEvent_PresenceChangedCopyWithImpl<$Res>
    implements $CoreEvent_PresenceChangedCopyWith<$Res> {
  _$CoreEvent_PresenceChangedCopyWithImpl(this._self, this._then);

  final CoreEvent_PresenceChanged _self;
  final $Res Function(CoreEvent_PresenceChanged) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? user = freezed,}) {
  return _then(CoreEvent_PresenceChanged(
user: freezed == user ? _self.user : user // ignore: cast_nullable_to_non_nullable
as UserRef?,
  ));
}


}

/// @nodoc


class CoreEvent_GamesOffRemoved extends CoreEvent {
  const CoreEvent_GamesOffRemoved({required this.chatId, required this.user}): super._();
  

/// The game group.
 final  PlatformInt64 chatId;
/// The member who turned games off.
 final  UserRef user;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$CoreEvent_GamesOffRemovedCopyWith<CoreEvent_GamesOffRemoved> get copyWith => _$CoreEvent_GamesOffRemovedCopyWithImpl<CoreEvent_GamesOffRemoved>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_GamesOffRemoved&&(identical(other.chatId, chatId) || other.chatId == chatId)&&(identical(other.user, user) || other.user == user));
}


@override
int get hashCode => Object.hash(runtimeType,chatId,user);

@override
String toString() {
  return 'CoreEvent.gamesOffRemoved(chatId: $chatId, user: $user)';
}


}

/// @nodoc
abstract mixin class $CoreEvent_GamesOffRemovedCopyWith<$Res> implements $CoreEventCopyWith<$Res> {
  factory $CoreEvent_GamesOffRemovedCopyWith(CoreEvent_GamesOffRemoved value, $Res Function(CoreEvent_GamesOffRemoved) _then) = _$CoreEvent_GamesOffRemovedCopyWithImpl;
@useResult
$Res call({
 PlatformInt64 chatId, UserRef user
});




}
/// @nodoc
class _$CoreEvent_GamesOffRemovedCopyWithImpl<$Res>
    implements $CoreEvent_GamesOffRemovedCopyWith<$Res> {
  _$CoreEvent_GamesOffRemovedCopyWithImpl(this._self, this._then);

  final CoreEvent_GamesOffRemoved _self;
  final $Res Function(CoreEvent_GamesOffRemoved) _then;

/// Create a copy of CoreEvent
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? chatId = null,Object? user = null,}) {
  return _then(CoreEvent_GamesOffRemoved(
chatId: null == chatId ? _self.chatId : chatId // ignore: cast_nullable_to_non_nullable
as PlatformInt64,user: null == user ? _self.user : user // ignore: cast_nullable_to_non_nullable
as UserRef,
  ));
}


}

/// @nodoc


class CoreEvent_Other extends CoreEvent {
  const CoreEvent_Other(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is CoreEvent_Other);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'CoreEvent.other()';
}


}




/// @nodoc
mixin _$GameOutcomeView {





@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is GameOutcomeView);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'GameOutcomeView()';
}


}

/// @nodoc
class $GameOutcomeViewCopyWith<$Res>  {
$GameOutcomeViewCopyWith(GameOutcomeView _, $Res Function(GameOutcomeView) __);
}


/// Adds pattern-matching-related methods to [GameOutcomeView].
extension GameOutcomeViewPatterns on GameOutcomeView {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( GameOutcomeView_Winner value)?  winner,TResult Function( GameOutcomeView_Tie value)?  tie,TResult Function( GameOutcomeView_NoContest value)?  noContest,required TResult orElse(),}){
final _that = this;
switch (_that) {
case GameOutcomeView_Winner() when winner != null:
return winner(_that);case GameOutcomeView_Tie() when tie != null:
return tie(_that);case GameOutcomeView_NoContest() when noContest != null:
return noContest(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( GameOutcomeView_Winner value)  winner,required TResult Function( GameOutcomeView_Tie value)  tie,required TResult Function( GameOutcomeView_NoContest value)  noContest,}){
final _that = this;
switch (_that) {
case GameOutcomeView_Winner():
return winner(_that);case GameOutcomeView_Tie():
return tie(_that);case GameOutcomeView_NoContest():
return noContest(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( GameOutcomeView_Winner value)?  winner,TResult? Function( GameOutcomeView_Tie value)?  tie,TResult? Function( GameOutcomeView_NoContest value)?  noContest,}){
final _that = this;
switch (_that) {
case GameOutcomeView_Winner() when winner != null:
return winner(_that);case GameOutcomeView_Tie() when tie != null:
return tie(_that);case GameOutcomeView_NoContest() when noContest != null:
return noContest(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( UserRef user)?  winner,TResult Function( List<UserRef> users)?  tie,TResult Function()?  noContest,required TResult orElse(),}) {final _that = this;
switch (_that) {
case GameOutcomeView_Winner() when winner != null:
return winner(_that.user);case GameOutcomeView_Tie() when tie != null:
return tie(_that.users);case GameOutcomeView_NoContest() when noContest != null:
return noContest();case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( UserRef user)  winner,required TResult Function( List<UserRef> users)  tie,required TResult Function()  noContest,}) {final _that = this;
switch (_that) {
case GameOutcomeView_Winner():
return winner(_that.user);case GameOutcomeView_Tie():
return tie(_that.users);case GameOutcomeView_NoContest():
return noContest();}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( UserRef user)?  winner,TResult? Function( List<UserRef> users)?  tie,TResult? Function()?  noContest,}) {final _that = this;
switch (_that) {
case GameOutcomeView_Winner() when winner != null:
return winner(_that.user);case GameOutcomeView_Tie() when tie != null:
return tie(_that.users);case GameOutcomeView_NoContest() when noContest != null:
return noContest();case _:
  return null;

}
}

}

/// @nodoc


class GameOutcomeView_Winner extends GameOutcomeView {
  const GameOutcomeView_Winner({required this.user}): super._();
  

/// The winner.
 final  UserRef user;

/// Create a copy of GameOutcomeView
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GameOutcomeView_WinnerCopyWith<GameOutcomeView_Winner> get copyWith => _$GameOutcomeView_WinnerCopyWithImpl<GameOutcomeView_Winner>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is GameOutcomeView_Winner&&(identical(other.user, user) || other.user == user));
}


@override
int get hashCode => Object.hash(runtimeType,user);

@override
String toString() {
  return 'GameOutcomeView.winner(user: $user)';
}


}

/// @nodoc
abstract mixin class $GameOutcomeView_WinnerCopyWith<$Res> implements $GameOutcomeViewCopyWith<$Res> {
  factory $GameOutcomeView_WinnerCopyWith(GameOutcomeView_Winner value, $Res Function(GameOutcomeView_Winner) _then) = _$GameOutcomeView_WinnerCopyWithImpl;
@useResult
$Res call({
 UserRef user
});




}
/// @nodoc
class _$GameOutcomeView_WinnerCopyWithImpl<$Res>
    implements $GameOutcomeView_WinnerCopyWith<$Res> {
  _$GameOutcomeView_WinnerCopyWithImpl(this._self, this._then);

  final GameOutcomeView_Winner _self;
  final $Res Function(GameOutcomeView_Winner) _then;

/// Create a copy of GameOutcomeView
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? user = null,}) {
  return _then(GameOutcomeView_Winner(
user: null == user ? _self.user : user // ignore: cast_nullable_to_non_nullable
as UserRef,
  ));
}


}

/// @nodoc


class GameOutcomeView_Tie extends GameOutcomeView {
  const GameOutcomeView_Tie({required final  List<UserRef> users}): _users = users,super._();
  

/// The tied players.
 final  List<UserRef> _users;
/// The tied players.
 List<UserRef> get users {
  if (_users is EqualUnmodifiableListView) return _users;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_users);
}


/// Create a copy of GameOutcomeView
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$GameOutcomeView_TieCopyWith<GameOutcomeView_Tie> get copyWith => _$GameOutcomeView_TieCopyWithImpl<GameOutcomeView_Tie>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is GameOutcomeView_Tie&&const DeepCollectionEquality().equals(other._users, _users));
}


@override
int get hashCode => Object.hash(runtimeType,const DeepCollectionEquality().hash(_users));

@override
String toString() {
  return 'GameOutcomeView.tie(users: $users)';
}


}

/// @nodoc
abstract mixin class $GameOutcomeView_TieCopyWith<$Res> implements $GameOutcomeViewCopyWith<$Res> {
  factory $GameOutcomeView_TieCopyWith(GameOutcomeView_Tie value, $Res Function(GameOutcomeView_Tie) _then) = _$GameOutcomeView_TieCopyWithImpl;
@useResult
$Res call({
 List<UserRef> users
});




}
/// @nodoc
class _$GameOutcomeView_TieCopyWithImpl<$Res>
    implements $GameOutcomeView_TieCopyWith<$Res> {
  _$GameOutcomeView_TieCopyWithImpl(this._self, this._then);

  final GameOutcomeView_Tie _self;
  final $Res Function(GameOutcomeView_Tie) _then;

/// Create a copy of GameOutcomeView
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? users = null,}) {
  return _then(GameOutcomeView_Tie(
users: null == users ? _self._users : users // ignore: cast_nullable_to_non_nullable
as List<UserRef>,
  ));
}


}

/// @nodoc


class GameOutcomeView_NoContest extends GameOutcomeView {
  const GameOutcomeView_NoContest(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is GameOutcomeView_NoContest);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'GameOutcomeView.noContest()';
}


}




/// @nodoc
mixin _$MentionTarget {





@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is MentionTarget);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'MentionTarget()';
}


}

/// @nodoc
class $MentionTargetCopyWith<$Res>  {
$MentionTargetCopyWith(MentionTarget _, $Res Function(MentionTarget) __);
}


/// Adds pattern-matching-related methods to [MentionTarget].
extension MentionTargetPatterns on MentionTarget {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( MentionTarget_User value)?  user,TResult Function( MentionTarget_Everyone value)?  everyone,TResult Function( MentionTarget_Channel value)?  channel,required TResult orElse(),}){
final _that = this;
switch (_that) {
case MentionTarget_User() when user != null:
return user(_that);case MentionTarget_Everyone() when everyone != null:
return everyone(_that);case MentionTarget_Channel() when channel != null:
return channel(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( MentionTarget_User value)  user,required TResult Function( MentionTarget_Everyone value)  everyone,required TResult Function( MentionTarget_Channel value)  channel,}){
final _that = this;
switch (_that) {
case MentionTarget_User():
return user(_that);case MentionTarget_Everyone():
return everyone(_that);case MentionTarget_Channel():
return channel(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( MentionTarget_User value)?  user,TResult? Function( MentionTarget_Everyone value)?  everyone,TResult? Function( MentionTarget_Channel value)?  channel,}){
final _that = this;
switch (_that) {
case MentionTarget_User() when user != null:
return user(_that);case MentionTarget_Everyone() when everyone != null:
return everyone(_that);case MentionTarget_Channel() when channel != null:
return channel(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( UserRef user)?  user,TResult Function()?  everyone,TResult Function( String channelId)?  channel,required TResult orElse(),}) {final _that = this;
switch (_that) {
case MentionTarget_User() when user != null:
return user(_that.user);case MentionTarget_Everyone() when everyone != null:
return everyone();case MentionTarget_Channel() when channel != null:
return channel(_that.channelId);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( UserRef user)  user,required TResult Function()  everyone,required TResult Function( String channelId)  channel,}) {final _that = this;
switch (_that) {
case MentionTarget_User():
return user(_that.user);case MentionTarget_Everyone():
return everyone();case MentionTarget_Channel():
return channel(_that.channelId);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( UserRef user)?  user,TResult? Function()?  everyone,TResult? Function( String channelId)?  channel,}) {final _that = this;
switch (_that) {
case MentionTarget_User() when user != null:
return user(_that.user);case MentionTarget_Everyone() when everyone != null:
return everyone();case MentionTarget_Channel() when channel != null:
return channel(_that.channelId);case _:
  return null;

}
}

}

/// @nodoc


class MentionTarget_User extends MentionTarget {
  const MentionTarget_User({required this.user}): super._();
  

/// The user.
 final  UserRef user;

/// Create a copy of MentionTarget
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$MentionTarget_UserCopyWith<MentionTarget_User> get copyWith => _$MentionTarget_UserCopyWithImpl<MentionTarget_User>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is MentionTarget_User&&(identical(other.user, user) || other.user == user));
}


@override
int get hashCode => Object.hash(runtimeType,user);

@override
String toString() {
  return 'MentionTarget.user(user: $user)';
}


}

/// @nodoc
abstract mixin class $MentionTarget_UserCopyWith<$Res> implements $MentionTargetCopyWith<$Res> {
  factory $MentionTarget_UserCopyWith(MentionTarget_User value, $Res Function(MentionTarget_User) _then) = _$MentionTarget_UserCopyWithImpl;
@useResult
$Res call({
 UserRef user
});




}
/// @nodoc
class _$MentionTarget_UserCopyWithImpl<$Res>
    implements $MentionTarget_UserCopyWith<$Res> {
  _$MentionTarget_UserCopyWithImpl(this._self, this._then);

  final MentionTarget_User _self;
  final $Res Function(MentionTarget_User) _then;

/// Create a copy of MentionTarget
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? user = null,}) {
  return _then(MentionTarget_User(
user: null == user ? _self.user : user // ignore: cast_nullable_to_non_nullable
as UserRef,
  ));
}


}

/// @nodoc


class MentionTarget_Everyone extends MentionTarget {
  const MentionTarget_Everyone(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is MentionTarget_Everyone);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'MentionTarget.everyone()';
}


}




/// @nodoc


class MentionTarget_Channel extends MentionTarget {
  const MentionTarget_Channel({required this.channelId}): super._();
  

/// Its id (hex), as `ChannelInfo.channel_id`.
 final  String channelId;

/// Create a copy of MentionTarget
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$MentionTarget_ChannelCopyWith<MentionTarget_Channel> get copyWith => _$MentionTarget_ChannelCopyWithImpl<MentionTarget_Channel>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is MentionTarget_Channel&&(identical(other.channelId, channelId) || other.channelId == channelId));
}


@override
int get hashCode => Object.hash(runtimeType,channelId);

@override
String toString() {
  return 'MentionTarget.channel(channelId: $channelId)';
}


}

/// @nodoc
abstract mixin class $MentionTarget_ChannelCopyWith<$Res> implements $MentionTargetCopyWith<$Res> {
  factory $MentionTarget_ChannelCopyWith(MentionTarget_Channel value, $Res Function(MentionTarget_Channel) _then) = _$MentionTarget_ChannelCopyWithImpl;
@useResult
$Res call({
 String channelId
});




}
/// @nodoc
class _$MentionTarget_ChannelCopyWithImpl<$Res>
    implements $MentionTarget_ChannelCopyWith<$Res> {
  _$MentionTarget_ChannelCopyWithImpl(this._self, this._then);

  final MentionTarget_Channel _self;
  final $Res Function(MentionTarget_Channel) _then;

/// Create a copy of MentionTarget
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? channelId = null,}) {
  return _then(MentionTarget_Channel(
channelId: null == channelId ? _self.channelId : channelId // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc
mixin _$ReportKindInfo {





@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ReportKindInfo);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'ReportKindInfo()';
}


}

/// @nodoc
class $ReportKindInfoCopyWith<$Res>  {
$ReportKindInfoCopyWith(ReportKindInfo _, $Res Function(ReportKindInfo) __);
}


/// Adds pattern-matching-related methods to [ReportKindInfo].
extension ReportKindInfoPatterns on ReportKindInfo {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( ReportKindInfo_Group value)?  group,TResult Function( ReportKindInfo_Dm value)?  dm,TResult Function( ReportKindInfo_User value)?  user,required TResult orElse(),}){
final _that = this;
switch (_that) {
case ReportKindInfo_Group() when group != null:
return group(_that);case ReportKindInfo_Dm() when dm != null:
return dm(_that);case ReportKindInfo_User() when user != null:
return user(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( ReportKindInfo_Group value)  group,required TResult Function( ReportKindInfo_Dm value)  dm,required TResult Function( ReportKindInfo_User value)  user,}){
final _that = this;
switch (_that) {
case ReportKindInfo_Group():
return group(_that);case ReportKindInfo_Dm():
return dm(_that);case ReportKindInfo_User():
return user(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( ReportKindInfo_Group value)?  group,TResult? Function( ReportKindInfo_Dm value)?  dm,TResult? Function( ReportKindInfo_User value)?  user,}){
final _that = this;
switch (_that) {
case ReportKindInfo_Group() when group != null:
return group(_that);case ReportKindInfo_Dm() when dm != null:
return dm(_that);case ReportKindInfo_User() when user != null:
return user(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( String groupId,  String msgId)?  group,TResult Function( String quote)?  dm,TResult Function()?  user,required TResult orElse(),}) {final _that = this;
switch (_that) {
case ReportKindInfo_Group() when group != null:
return group(_that.groupId,_that.msgId);case ReportKindInfo_Dm() when dm != null:
return dm(_that.quote);case ReportKindInfo_User() when user != null:
return user();case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( String groupId,  String msgId)  group,required TResult Function( String quote)  dm,required TResult Function()  user,}) {final _that = this;
switch (_that) {
case ReportKindInfo_Group():
return group(_that.groupId,_that.msgId);case ReportKindInfo_Dm():
return dm(_that.quote);case ReportKindInfo_User():
return user();}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( String groupId,  String msgId)?  group,TResult? Function( String quote)?  dm,TResult? Function()?  user,}) {final _that = this;
switch (_that) {
case ReportKindInfo_Group() when group != null:
return group(_that.groupId,_that.msgId);case ReportKindInfo_Dm() when dm != null:
return dm(_that.quote);case ReportKindInfo_User() when user != null:
return user();case _:
  return null;

}
}

}

/// @nodoc


class ReportKindInfo_Group extends ReportKindInfo {
  const ReportKindInfo_Group({required this.groupId, required this.msgId}): super._();
  

/// The MLS group id, hex.
 final  String groupId;
/// The offending message's wire id, hex.
 final  String msgId;

/// Create a copy of ReportKindInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ReportKindInfo_GroupCopyWith<ReportKindInfo_Group> get copyWith => _$ReportKindInfo_GroupCopyWithImpl<ReportKindInfo_Group>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ReportKindInfo_Group&&(identical(other.groupId, groupId) || other.groupId == groupId)&&(identical(other.msgId, msgId) || other.msgId == msgId));
}


@override
int get hashCode => Object.hash(runtimeType,groupId,msgId);

@override
String toString() {
  return 'ReportKindInfo.group(groupId: $groupId, msgId: $msgId)';
}


}

/// @nodoc
abstract mixin class $ReportKindInfo_GroupCopyWith<$Res> implements $ReportKindInfoCopyWith<$Res> {
  factory $ReportKindInfo_GroupCopyWith(ReportKindInfo_Group value, $Res Function(ReportKindInfo_Group) _then) = _$ReportKindInfo_GroupCopyWithImpl;
@useResult
$Res call({
 String groupId, String msgId
});




}
/// @nodoc
class _$ReportKindInfo_GroupCopyWithImpl<$Res>
    implements $ReportKindInfo_GroupCopyWith<$Res> {
  _$ReportKindInfo_GroupCopyWithImpl(this._self, this._then);

  final ReportKindInfo_Group _self;
  final $Res Function(ReportKindInfo_Group) _then;

/// Create a copy of ReportKindInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? groupId = null,Object? msgId = null,}) {
  return _then(ReportKindInfo_Group(
groupId: null == groupId ? _self.groupId : groupId // ignore: cast_nullable_to_non_nullable
as String,msgId: null == msgId ? _self.msgId : msgId // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class ReportKindInfo_Dm extends ReportKindInfo {
  const ReportKindInfo_Dm({required this.quote}): super._();
  

/// The quote of the offending message.
 final  String quote;

/// Create a copy of ReportKindInfo
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$ReportKindInfo_DmCopyWith<ReportKindInfo_Dm> get copyWith => _$ReportKindInfo_DmCopyWithImpl<ReportKindInfo_Dm>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ReportKindInfo_Dm&&(identical(other.quote, quote) || other.quote == quote));
}


@override
int get hashCode => Object.hash(runtimeType,quote);

@override
String toString() {
  return 'ReportKindInfo.dm(quote: $quote)';
}


}

/// @nodoc
abstract mixin class $ReportKindInfo_DmCopyWith<$Res> implements $ReportKindInfoCopyWith<$Res> {
  factory $ReportKindInfo_DmCopyWith(ReportKindInfo_Dm value, $Res Function(ReportKindInfo_Dm) _then) = _$ReportKindInfo_DmCopyWithImpl;
@useResult
$Res call({
 String quote
});




}
/// @nodoc
class _$ReportKindInfo_DmCopyWithImpl<$Res>
    implements $ReportKindInfo_DmCopyWith<$Res> {
  _$ReportKindInfo_DmCopyWithImpl(this._self, this._then);

  final ReportKindInfo_Dm _self;
  final $Res Function(ReportKindInfo_Dm) _then;

/// Create a copy of ReportKindInfo
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? quote = null,}) {
  return _then(ReportKindInfo_Dm(
quote: null == quote ? _self.quote : quote // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class ReportKindInfo_User extends ReportKindInfo {
  const ReportKindInfo_User(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is ReportKindInfo_User);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'ReportKindInfo.user()';
}


}




/// @nodoc
mixin _$SendState {





@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is SendState);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'SendState()';
}


}

/// @nodoc
class $SendStateCopyWith<$Res>  {
$SendStateCopyWith(SendState _, $Res Function(SendState) __);
}


/// Adds pattern-matching-related methods to [SendState].
extension SendStatePatterns on SendState {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( SendState_Sending value)?  sending,TResult Function( SendState_Accepted value)?  accepted,TResult Function( SendState_Failed value)?  failed,TResult Function( SendState_OutOfSync value)?  outOfSync,required TResult orElse(),}){
final _that = this;
switch (_that) {
case SendState_Sending() when sending != null:
return sending(_that);case SendState_Accepted() when accepted != null:
return accepted(_that);case SendState_Failed() when failed != null:
return failed(_that);case SendState_OutOfSync() when outOfSync != null:
return outOfSync(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( SendState_Sending value)  sending,required TResult Function( SendState_Accepted value)  accepted,required TResult Function( SendState_Failed value)  failed,required TResult Function( SendState_OutOfSync value)  outOfSync,}){
final _that = this;
switch (_that) {
case SendState_Sending():
return sending(_that);case SendState_Accepted():
return accepted(_that);case SendState_Failed():
return failed(_that);case SendState_OutOfSync():
return outOfSync(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( SendState_Sending value)?  sending,TResult? Function( SendState_Accepted value)?  accepted,TResult? Function( SendState_Failed value)?  failed,TResult? Function( SendState_OutOfSync value)?  outOfSync,}){
final _that = this;
switch (_that) {
case SendState_Sending() when sending != null:
return sending(_that);case SendState_Accepted() when accepted != null:
return accepted(_that);case SendState_Failed() when failed != null:
return failed(_that);case SendState_OutOfSync() when outOfSync != null:
return outOfSync(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function()?  sending,TResult Function()?  accepted,TResult Function( String reason)?  failed,TResult Function()?  outOfSync,required TResult orElse(),}) {final _that = this;
switch (_that) {
case SendState_Sending() when sending != null:
return sending();case SendState_Accepted() when accepted != null:
return accepted();case SendState_Failed() when failed != null:
return failed(_that.reason);case SendState_OutOfSync() when outOfSync != null:
return outOfSync();case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function()  sending,required TResult Function()  accepted,required TResult Function( String reason)  failed,required TResult Function()  outOfSync,}) {final _that = this;
switch (_that) {
case SendState_Sending():
return sending();case SendState_Accepted():
return accepted();case SendState_Failed():
return failed(_that.reason);case SendState_OutOfSync():
return outOfSync();}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function()?  sending,TResult? Function()?  accepted,TResult? Function( String reason)?  failed,TResult? Function()?  outOfSync,}) {final _that = this;
switch (_that) {
case SendState_Sending() when sending != null:
return sending();case SendState_Accepted() when accepted != null:
return accepted();case SendState_Failed() when failed != null:
return failed(_that.reason);case SendState_OutOfSync() when outOfSync != null:
return outOfSync();case _:
  return null;

}
}

}

/// @nodoc


class SendState_Sending extends SendState {
  const SendState_Sending(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is SendState_Sending);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'SendState.sending()';
}


}




/// @nodoc


class SendState_Accepted extends SendState {
  const SendState_Accepted(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is SendState_Accepted);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'SendState.accepted()';
}


}




/// @nodoc


class SendState_Failed extends SendState {
  const SendState_Failed({required this.reason}): super._();
  

/// Why, for display.
 final  String reason;

/// Create a copy of SendState
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$SendState_FailedCopyWith<SendState_Failed> get copyWith => _$SendState_FailedCopyWithImpl<SendState_Failed>(this, _$identity);



@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is SendState_Failed&&(identical(other.reason, reason) || other.reason == reason));
}


@override
int get hashCode => Object.hash(runtimeType,reason);

@override
String toString() {
  return 'SendState.failed(reason: $reason)';
}


}

/// @nodoc
abstract mixin class $SendState_FailedCopyWith<$Res> implements $SendStateCopyWith<$Res> {
  factory $SendState_FailedCopyWith(SendState_Failed value, $Res Function(SendState_Failed) _then) = _$SendState_FailedCopyWithImpl;
@useResult
$Res call({
 String reason
});




}
/// @nodoc
class _$SendState_FailedCopyWithImpl<$Res>
    implements $SendState_FailedCopyWith<$Res> {
  _$SendState_FailedCopyWithImpl(this._self, this._then);

  final SendState_Failed _self;
  final $Res Function(SendState_Failed) _then;

/// Create a copy of SendState
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? reason = null,}) {
  return _then(SendState_Failed(
reason: null == reason ? _self.reason : reason // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc


class SendState_OutOfSync extends SendState {
  const SendState_OutOfSync(): super._();
  






@override
bool operator ==(Object other) {
  return identical(this, other) || (other.runtimeType == runtimeType&&other is SendState_OutOfSync);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
  return 'SendState.outOfSync()';
}


}




// dart format on
