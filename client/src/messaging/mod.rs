//! Content bodies, and receiving application messages (client-core task
//! group 6; message-content; client-runtime: Events in order).
//!
//! The plaintext of every application message is an encoded
//! `vyajena.v1.Content` (message-content: Inner content format): a send time
//! and one of `Text`, `Image`, `Audio`, `GroupSettings` or `Profile`. Only this core encodes or
//! decodes it. Sending lives in the engine (`engine/outbox.rs`), which owns
//! the group; [`receive_application`] is the step it runs for each incoming
//! `APPLICATION` envelope inside the store transaction that also records
//! `processed_seq`, so the message is stored before it is acked.

use std::time::SystemTime;

use openmls::prelude::tls_codec::Deserialize as _;
use openmls::prelude::{MlsGroup, MlsMessageIn, ProcessedMessageContent, Sender};
use prost::Message as _;

use crate::engine::EngineError;
use crate::events::{
    DeviceId, MediaState, Mention, MentionTarget, Message, MessageBody, Reply, ReplyOriginalKind,
    SendStatus, UserId,
};
use crate::identity::certificate::{from_timestamp, timestamp};
use crate::media::{BlobId, BlobKey};
use crate::mls::verify;
use crate::pb;
use crate::pb::content::Body;
use crate::store::{IncomingMessage, InsertOutcome, ProfileRow, Store, StoredMessage};
use protocol::message_padding::media_size_valid;

/// The largest encoded `Content` the core sends. An application message's
/// ciphertext is capped at
/// [`protocol::wire_transport::MAX_APPLICATION_CIPHERTEXT_BYTES`]
/// (wire-transport: Size limits), and its encrypted content is padded to a
/// bucket, the largest being
/// [`protocol::message_padding::APPLICATION_TOP_BUCKET`] (message-padding:
/// Padded sizes stay within the server's limits). This leaves room for the
/// length prefix, the signature, the AEAD tag and a channel id, so any
/// `Content` up to this size fits the top bucket and encrypts within the cap
/// (message-content: Text only). The engine checks the real ciphertext again
/// before sending.
pub const MAX_CONTENT_BYTES: usize =
    protocol::wire_transport::MAX_APPLICATION_CIPHERTEXT_BYTES - 1024;

/// A `Text` body, decoded: the text, its valid mentions and what it answers
/// (message-content: Text only; Mentions; Replies).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextContent {
    /// The text as the sender typed it.
    pub text: String,
    /// The valid mentions, sorted by `start`; invalid ones are dropped.
    pub mentions: Vec<Mention>,
    /// What it answers, if it is a reply with a well-formed reference.
    pub reply: Option<ReplyTo>,
}

/// A `ReplyTo`, decoded (message-content: Replies; Reply quote describes the
/// original's kind).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyTo {
    /// The user who sent the original.
    pub user: UserId,
    /// The device that sent the original.
    pub device: DeviceId,
    /// The original envelope's `msg_id`.
    pub msg_id: [u8; 16],
    /// The quote, cut to `MAX_REPLY_QUOTE_CHARS` (empty for a voice original).
    pub quote: String,
    /// What the original was, so a receiver without it renders the right preview.
    pub original_kind: ReplyOriginalKind,
    /// For a voice original, its length in milliseconds (0 otherwise).
    pub original_duration_ms: u32,
    /// For a picture original, its ThumbHash (empty otherwise), so an image
    /// reply shows a thumbnail without holding the original.
    pub original_thumbhash: Vec<u8>,
}

/// An `Image` body, decoded and checked (message-content: Image messages). It
/// keeps the blob key; the UI's [`crate::ImageBody`] does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageContent {
    /// The blob's id.
    pub blob_id: BlobId,
    /// The blob's key.
    pub blob_key: BlobKey,
    /// Pixel width.
    pub width: u32,
    /// Pixel height.
    pub height: u32,
    /// The ThumbHash blur.
    pub thumbhash: Vec<u8>,
    /// The blob's size on the server: the padded total when padded.
    pub blob_size: u64,
    /// The real media length inside a padded blob, 0 for an unpadded one
    /// (message-padding: Blobs are padded to size buckets).
    pub media_size: u64,
    /// The caption, if any.
    pub caption: Option<String>,
    /// The valid caption mentions, sorted by `start`; empty without a caption.
    pub mentions: Vec<Mention>,
    /// Set when the picture is a polaroid card (message-content: Image cards).
    pub card: Option<CardContent>,
}

/// An `Image.card`, checked: a part that breaks the limits is dropped
/// (message-content: Image cards).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardContent {
    /// The link, which [`protocol::cards::card_link_host`] accepts.
    pub link: Option<String>,
    /// The note, which is not empty.
    pub note: Option<String>,
}

/// An `Audio` body, decoded and checked (message-content: Audio messages). It
/// keeps the blob key; the UI's [`crate::AudioBody`] does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioContent {
    /// The blob's id.
    pub blob_id: BlobId,
    /// The blob's key.
    pub blob_key: BlobKey,
    /// The blob's size on the server: the padded total when padded.
    pub blob_size: u64,
    /// The real media length inside a padded blob, 0 for an unpadded one
    /// (message-padding: Blobs are padded to size buckets).
    pub media_size: u64,
    /// The clip's length in milliseconds.
    pub duration_ms: u32,
    /// The amplitude peaks, one byte each.
    pub waveform: Vec<u8>,
    /// What this voice message answers, if it is a reply (message-content:
    /// Voice replies).
    pub reply: Option<ReplyTo>,
}

/// A `Delete` body, decoded (message-deletion: Who may delete): the message it
/// deletes, named by its original sender device and `msg_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteContent {
    /// The user who sent the deleted message.
    pub target_user: UserId,
    /// The device that sent the deleted message.
    pub target_device: DeviceId,
    /// The deleted message's `msg_id`.
    pub target_msg_id: [u8; 16],
}

/// A `Video` body, decoded and checked (message-content: Video messages). It
/// keeps the blob key; the UI's [`crate::VideoBody`] does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoContent {
    /// The blob's id.
    pub blob_id: BlobId,
    /// The blob's key.
    pub blob_key: BlobKey,
    /// The blob's size on the server: the padded total when padded.
    pub blob_size: u64,
    /// The real media length inside a padded blob, 0 for an unpadded one
    /// (message-padding: Blobs are padded to size buckets).
    pub media_size: u64,
    /// The clip's length in milliseconds.
    pub duration_ms: u32,
    /// Pixel width.
    pub width: u32,
    /// Pixel height.
    pub height: u32,
    /// The first-frame ThumbHash blur.
    pub thumbhash: Vec<u8>,
    /// The caption, if any (message-content: Video caption and mentions).
    pub caption: Option<String>,
    /// The valid caption mentions, sorted by `start`; empty without a caption.
    pub mentions: Vec<Mention>,
}

/// What a `Content` says, decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decoded {
    /// A text message.
    Text(TextContent),
    /// An image message.
    Image(ImageContent),
    /// A voice message.
    Audio(AudioContent),
    /// A video message.
    Video(VideoContent),
    /// A delete of another message (message-deletion).
    Delete(DeleteContent),
    /// `GroupSettings`: the group's name, its referee and, in a hidden game
    /// group, its chat.
    GroupSettings {
        /// The name, if set.
        name: Option<String>,
        /// game-push: A group admin names the referee. `Some("")` clears it,
        /// `None` leaves it unchanged.
        referee: Option<String>,
        /// hidden-game-groups: the group id of the chat a hidden game group
        /// belongs to.
        parent: Option<Vec<u8>>,
    },
    /// hidden-game-groups: a member asks the chat's admin devices to create its
    /// hidden game group. Never shown.
    GameGroupRequest,
    /// game-push: The referee announces its push key. Never shown.
    RefereeHello {
        /// The referee's X25519 public key.
        public_key: Vec<u8>,
        /// Its key id.
        key_id: Vec<u8>,
    },
    /// game-push: Devices register sealed to the referee. Never shown.
    SealedToReferee(crate::game_push::SealedRegistration),
    /// vyrds-games: A device announces its Vyrds key. The HPKE public key.
    /// Never shown.
    VyrdsDeviceKey(Vec<u8>),
    /// vyrds-games: Moves go sealed to the referee. Never shown.
    VyrdsToReferee(crate::vyrds::seal::SealedRequest),
    /// vyrds-games: A rack reaches only its player's devices. The referee's
    /// answer. Never shown.
    VyrdsFromReferee(crate::vyrds::seal::FromReferee),
    /// `Profile`: the sender's own profile.
    Profile(ProfileRow),
    /// A La Pipopipette game action (change `la-pipopipette`): start, join,
    /// move or resign, carrying the `game_id`. The acting player is the sender.
    GameEvent(crate::games::content::DecodedGameEvent),
    /// The admin's channel directory (channels: The channel directory). Only
    /// well-formed entries are kept.
    ChannelDirectory(Vec<crate::store::DirectoryEntry>),
    /// pet-reactions: a reaction to another message; `None` when it is not well
    /// formed, which is ignored. Never shown as a message.
    Reaction(Option<ReactionContent>),
    /// A body this version does not know (the oneof decodes as unset), or
    /// bytes that do not decode at all: shown as "needs a newer app
    /// version", never an error (message-content: Inner content format).
    Unsupported,
}

/// A reaction to the message `target_msg_id` of `target_device` (pet-reactions:
/// React with a pet pose).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReactionContent {
    /// The user whose device sent the target.
    pub target_user: UserId,
    /// The device that sent the target.
    pub target_device: DeviceId,
    /// The target's `msg_id`.
    pub target_msg_id: [u8; 16],
    /// The `ReactionPose` on the wire: 0 removes the reaction, and one this
    /// version does not know is kept as it is.
    pub pose: i32,
}

/// A decoded `Content`: its send time and body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedContent {
    /// The sender's clock when it was sent.
    pub sent_at: Option<SystemTime>,
    /// The body.
    pub body: Decoded,
    /// The channel a channels-group post is in (channels: Channel posts carry
    /// the channel id); `None` elsewhere or when not 16 bytes.
    pub channel_id: Option<[u8; 16]>,
}

/// Decodes an encoded `Content`.
pub fn decode(content: &[u8]) -> DecodedContent {
    let Ok(content) = pb::Content::decode(content) else {
        return DecodedContent {
            sent_at: None,
            body: Decoded::Unsupported,
            channel_id: None,
        };
    };
    // pet-reactions: a content with a reaction is a reaction only, whatever its
    // body (message-content: Inner content format).
    if let Some(reaction) = content.reaction {
        return DecodedContent {
            sent_at: content.sent_at.as_ref().map(from_timestamp),
            body: Decoded::Reaction(decode_reaction(reaction)),
            channel_id: <[u8; 16]>::try_from(content.channel_id.as_slice()).ok(),
        };
    }
    let body = match content.body {
        Some(Body::Text(text)) => Decoded::Text(decode_text(text)),
        Some(Body::GroupSettings(settings)) => Decoded::GroupSettings {
            name: settings.name,
            referee: settings.referee_user_id,
            parent: settings.parent_group_id,
        },
        Some(Body::GameGroupRequest(_)) => Decoded::GameGroupRequest,
        Some(Body::RefereeHello(hello)) => Decoded::RefereeHello {
            public_key: hello.public_key,
            key_id: hello.key_id,
        },
        Some(Body::SealedToReferee(sealed)) => {
            Decoded::SealedToReferee(crate::game_push::SealedRegistration {
                key_id: sealed.key_id,
                enc: sealed.enc,
                ciphertext: sealed.ciphertext,
            })
        }
        Some(Body::VyrdsDeviceKey(key)) => Decoded::VyrdsDeviceKey(key.hpke_public_key),
        Some(Body::VyrdsToReferee(sealed)) => {
            Decoded::VyrdsToReferee(crate::vyrds::seal::SealedRequest {
                key_id: sealed.key_id,
                game_id: sealed.game_id,
                enc: sealed.enc,
                ciphertext: sealed.ciphertext,
            })
        }
        Some(Body::VyrdsFromReferee(answer)) => {
            Decoded::VyrdsFromReferee(crate::vyrds::seal::FromReferee {
                game_id: answer.game_id,
                move_number: answer.move_number,
                public_view: answer.public_view,
                sealed: answer
                    .sealed
                    .into_iter()
                    .map(|part| crate::vyrds::seal::SealedPart {
                        device_id: part.device_id,
                        enc: part.enc,
                        ciphertext: part.ciphertext,
                    })
                    .collect(),
                ruleset: answer.ruleset,
            })
        }
        Some(Body::Profile(profile)) => Decoded::Profile(decode_profile_body(profile)),
        // An image reference that is not well formed is shown as a message this
        // version cannot read, never dropped.
        Some(Body::Image(image)) => {
            decode_image(image).map_or(Decoded::Unsupported, Decoded::Image)
        }
        // Likewise a voice message that is not well formed.
        Some(Body::Audio(audio)) => {
            decode_audio(audio).map_or(Decoded::Unsupported, Decoded::Audio)
        }
        // Likewise a video message that is not well formed.
        Some(Body::Video(video)) => {
            decode_video(video).map_or(Decoded::Unsupported, Decoded::Video)
        }
        // A delete whose target reference is not well formed is shown as a
        // message this version cannot read, never dropped.
        Some(Body::Delete(delete)) => {
            decode_delete(delete).map_or(Decoded::Unsupported, Decoded::Delete)
        }
        // la-pipopipette: a game action. A malformed one (bad id, no action, a
        // move with no valid edge) shows the unknown-body placeholder.
        Some(Body::GameEvent(event)) => crate::games::content::decode_game_event(event)
            .map_or(Decoded::Unsupported, Decoded::GameEvent),
        Some(Body::ChannelDirectory(directory)) => {
            Decoded::ChannelDirectory(decode_directory(directory))
        }
        None => Decoded::Unsupported,
    };
    DecodedContent {
        sent_at: content.sent_at.as_ref().map(from_timestamp),
        body,
        channel_id: <[u8; 16]>::try_from(content.channel_id.as_slice()).ok(),
    }
}

/// The well-formed entries of a `ChannelDirectory`, at most
/// `protocol::channels::MAX_CHANNELS` (channels: The channel directory).
fn decode_directory(directory: pb::ChannelDirectory) -> Vec<crate::store::DirectoryEntry> {
    directory
        .channels
        .into_iter()
        .filter_map(|info| {
            let channel_id = <[u8; 16]>::try_from(info.channel_id.as_slice()).ok()?;
            protocol::channels::valid_channel_name(&info.name).then_some(
                crate::store::DirectoryEntry {
                    channel_id,
                    name: info.name,
                    archived: info.archived,
                },
            )
        })
        .take(protocol::channels::MAX_CHANNELS)
        .collect()
}

/// A `ChannelDirectory` body listing `entries` (channels: The channel
/// directory).
pub fn encode_channel_directory(
    entries: &[crate::store::DirectoryEntry],
    sent_at: SystemTime,
) -> Result<Vec<u8>, ContentError> {
    encode(
        Body::ChannelDirectory(pb::ChannelDirectory {
            channels: entries
                .iter()
                .map(|entry| pb::ChannelInfo {
                    channel_id: entry.channel_id.to_vec(),
                    name: entry.name.clone(),
                    archived: entry.archived,
                })
                .collect(),
        }),
        sent_at,
    )
}

/// `content` with its `channel_id` set to `channel_id` (channels: Channel posts
/// carry the channel id); unchanged if it does not decode.
pub fn with_channel_id(content: &[u8], channel_id: &[u8; 16]) -> Vec<u8> {
    match pb::Content::decode(content) {
        Ok(mut decoded) => {
            decoded.channel_id = channel_id.to_vec();
            decoded.encode_to_vec()
        }
        Err(_) => content.to_vec(),
    }
}

/// The mentions of an encoded `Text` or `Image`, before the range checks.
fn mentions_from_pb(mentions: &[pb::Mention]) -> Vec<Mention> {
    mentions
        .iter()
        .filter_map(|mention| {
            let target = match mention.target.as_ref()? {
                pb::mention::Target::User(user) => MentionTarget::User(UserId::from_pb(user)),
                pb::mention::Target::Everyone(_) => MentionTarget::Everyone,
                pb::mention::Target::ChannelId(id) => {
                    MentionTarget::Channel(<[u8; 16]>::try_from(id.as_slice()).ok()?)
                }
            };
            Some(Mention {
                target,
                start: usize::try_from(mention.start).ok()?,
                len: usize::try_from(mention.length).ok()?,
            })
        })
        .collect()
}

/// `mentions` as they go on the wire; fails if a range cannot be encoded.
fn mentions_to_pb(mentions: &[Mention]) -> Result<Vec<pb::Mention>, ContentError> {
    mentions
        .iter()
        .map(|mention| {
            Ok(pb::Mention {
                target: Some(match &mention.target {
                    MentionTarget::User(user) => pb::mention::Target::User(user.to_pb()),
                    MentionTarget::Everyone => {
                        pb::mention::Target::Everyone(pb::mention::Everyone {})
                    }
                    MentionTarget::Channel(id) => pb::mention::Target::ChannelId(id.to_vec()),
                }),
                start: u32::try_from(mention.start).map_err(|_| ContentError::TooLong)?,
                length: u32::try_from(mention.len).map_err(|_| ContentError::TooLong)?,
            })
        })
        .collect()
}

/// An `Image` body, if it is well formed: a 16-byte id, a 32-byte key, a
/// picture size within the limits, a ThumbHash and blob size within theirs
/// (message-content: Image messages). The caption's invalid mentions are
/// dropped (Image caption and mentions); the caption stays.
fn decode_image(image: pb::Image) -> Option<ImageContent> {
    use protocol::blob_store::{MAX_BLOB_BYTES, MAX_IMAGE_EDGE, MAX_THUMBHASH_BYTES};
    let edge = 1..=MAX_IMAGE_EDGE;
    let blob_size = image.blob_size;
    if !edge.contains(&image.width)
        || !edge.contains(&image.height)
        || image.thumbhash.len() > MAX_THUMBHASH_BYTES
        || blob_size == 0
        || blob_size > MAX_BLOB_BYTES as u64
        || !media_size_valid(image.media_size, blob_size)
    {
        return None;
    }
    let mentions = match &image.caption {
        Some(caption) => valid_mentions(caption, mentions_from_pb(&image.caption_mentions)),
        None => Vec::new(),
    };
    Some(ImageContent {
        blob_id: BlobId::try_from(image.blob_id.as_slice()).ok()?,
        blob_key: BlobKey::try_from(image.blob_key.as_slice()).ok()?,
        width: image.width,
        height: image.height,
        thumbhash: image.thumbhash,
        blob_size,
        media_size: image.media_size,
        caption: image.caption,
        mentions,
        card: image.card.map(decode_card),
    })
}

fn decode_card(card: pb::Card) -> CardContent {
    use protocol::cards::{card_link_host, valid_card_note};
    CardContent {
        link: card.link.filter(|link| card_link_host(link).is_some()),
        note: card
            .note
            .filter(|note| !note.trim().is_empty() && valid_card_note(note)),
    }
}

/// An `Audio` body, if it is well formed: a 16-byte id, a 32-byte key, a blob size
/// within the cap, a duration from 1 ms to the longest clip and a waveform within
/// its limit (message-content: Audio messages).
fn decode_audio(audio: pb::Audio) -> Option<AudioContent> {
    use protocol::audio::{MAX_AUDIO_DURATION_MS, MAX_AUDIO_WAVEFORM_BYTES};
    use protocol::blob_store::MAX_BLOB_BYTES;
    if !(1..=MAX_AUDIO_DURATION_MS).contains(&audio.duration_ms)
        || audio.waveform.len() > MAX_AUDIO_WAVEFORM_BYTES
        || audio.blob_size == 0
        || audio.blob_size > MAX_BLOB_BYTES as u64
        || !media_size_valid(audio.media_size, audio.blob_size)
    {
        return None;
    }
    Some(AudioContent {
        blob_id: BlobId::try_from(audio.blob_id.as_slice()).ok()?,
        blob_key: BlobKey::try_from(audio.blob_key.as_slice()).ok()?,
        blob_size: audio.blob_size,
        media_size: audio.media_size,
        duration_ms: audio.duration_ms,
        waveform: audio.waveform,
        reply: audio.reply_to.and_then(reply_from_pb),
    })
}

/// A `Delete` body, if its target reference is well formed (message-deletion:
/// Who may delete).
fn decode_delete(delete: pb::Delete) -> Option<DeleteContent> {
    let sender = delete.target_sender?;
    Some(DeleteContent {
        target_user: UserId::from_pb(sender.user_id.as_ref()?),
        target_device: DeviceId::try_from(sender.device_id.as_slice()).ok()?,
        target_msg_id: <[u8; 16]>::try_from(delete.target_msg_id.as_slice()).ok()?,
    })
}

/// A reaction, if its target reference is well formed.
fn decode_reaction(reaction: pb::Reaction) -> Option<ReactionContent> {
    let sender = reaction.target_sender?;
    Some(ReactionContent {
        target_user: UserId::from_pb(sender.user_id.as_ref()?),
        target_device: DeviceId::try_from(sender.device_id.as_slice()).ok()?,
        target_msg_id: <[u8; 16]>::try_from(reaction.target_msg_id.as_slice()).ok()?,
        pose: reaction.pose,
    })
}

/// A reaction beside an empty `ChannelDirectory` body, which an app that
/// predates reactions ignores (pet-reactions: Older apps show nothing).
pub fn encode_reaction(reaction: &ReactionContent, sent_at: SystemTime) -> Vec<u8> {
    pb::Content {
        sent_at: Some(timestamp(sent_at)),
        body: Some(Body::ChannelDirectory(pb::ChannelDirectory {
            channels: Vec::new(),
        })),
        reaction: Some(pb::Reaction {
            target_sender: Some(pb::DeviceRef {
                user_id: Some(reaction.target_user.to_pb()),
                device_id: reaction.target_device.to_vec(),
            }),
            target_msg_id: reaction.target_msg_id.to_vec(),
            pose: reaction.pose,
        }),
        ..Default::default()
    }
    .encode_to_vec()
}

/// Whether an encoded `Content` is a reaction.
pub(crate) fn is_reaction(content: &[u8]) -> bool {
    matches!(decode(content).body, Decoded::Reaction(_))
}

/// A `Delete` body naming the message `(target_device of target_user,
/// target_msg_id)` to delete (message-deletion: Who may delete).
pub fn encode_delete(delete: &DeleteContent, sent_at: SystemTime) -> Result<Vec<u8>, ContentError> {
    encode(
        Body::Delete(pb::Delete {
            target_sender: Some(pb::DeviceRef {
                user_id: Some(delete.target_user.to_pb()),
                device_id: delete.target_device.to_vec(),
            }),
            target_msg_id: delete.target_msg_id.to_vec(),
        }),
        sent_at,
    )
}

/// A `GameEvent` body (change `la-pipopipette`): one game action wrapped in a
/// `Content`. A board is a few hundred bytes, well under the content cap, but
/// the cap is still checked so an absurd board never slips past.
pub fn encode_game(
    event: &crate::games::content::DecodedGameEvent,
    sent_at: SystemTime,
) -> Result<Vec<u8>, ContentError> {
    encode(
        Body::GameEvent(crate::games::content::encode_game_event(event)),
        sent_at,
    )
}

/// A `Video` body, if it is well formed: a 16-byte id, a 32-byte key, a blob size
/// within the ceiling, a duration from 1 ms to the 30-second cap, a non-zero
/// pixel size and a ThumbHash within its limit (message-content: Video messages).
/// The ceiling here is [`protocol::video::MAX_VIDEO_BYTES`]; the live per-server
/// cap is advertised and enforced at send time.
fn decode_video(video: pb::Video) -> Option<VideoContent> {
    use protocol::blob_store::MAX_THUMBHASH_BYTES;
    use protocol::video::{MAX_VIDEO_BYTES, MAX_VIDEO_DURATION_MS};
    if !(1..=MAX_VIDEO_DURATION_MS).contains(&video.duration_ms)
        || video.width == 0
        || video.height == 0
        || video.thumbhash.len() > MAX_THUMBHASH_BYTES
        || video.blob_size == 0
        || video.blob_size > MAX_VIDEO_BYTES as u64
        || !media_size_valid(video.media_size, video.blob_size)
    {
        return None;
    }
    // The caption's invalid mentions are dropped (Video caption and mentions);
    // the caption stays, mirroring `decode_image`.
    let mentions = match &video.caption {
        Some(caption) => valid_mentions(caption, mentions_from_pb(&video.caption_mentions)),
        None => Vec::new(),
    };
    Some(VideoContent {
        blob_id: BlobId::try_from(video.blob_id.as_slice()).ok()?,
        blob_key: BlobKey::try_from(video.blob_key.as_slice()).ok()?,
        blob_size: video.blob_size,
        media_size: video.media_size,
        duration_ms: video.duration_ms,
        width: video.width,
        height: video.height,
        thumbhash: video.thumbhash,
        caption: video.caption,
        mentions,
    })
}

/// A decoded `ReplyTo` from the wire, or `None` if its reference is malformed
/// (message-content: Replies; Reply quote describes the original's kind).
fn reply_from_pb(reply: pb::ReplyTo) -> Option<ReplyTo> {
    let sender = reply.sender?;
    Some(ReplyTo {
        user: UserId::from_pb(sender.user_id.as_ref()?),
        device: DeviceId::try_from(sender.device_id.as_slice()).ok()?,
        msg_id: <[u8; 16]>::try_from(reply.msg_id.as_slice()).ok()?,
        quote: protocol::message_content::reply_quote(&reply.quote),
        original_kind: kind_from_pb(reply.original_kind),
        original_duration_ms: reply.original_duration_ms,
        original_thumbhash: reply.original_thumbhash,
    })
}

/// The wire form of a `ReplyTo` (message-content: Replies; Reply quote describes
/// the original's kind). `quote` is cut to the limit here.
fn reply_to_pb(reply: &ReplyTo) -> pb::ReplyTo {
    pb::ReplyTo {
        sender: Some(pb::DeviceRef {
            user_id: Some(reply.user.to_pb()),
            device_id: reply.device.to_vec(),
        }),
        msg_id: reply.msg_id.to_vec(),
        quote: protocol::message_content::reply_quote(&reply.quote),
        original_kind: pb_original_kind(reply.original_kind) as i32,
        original_duration_ms: reply.original_duration_ms,
        original_thumbhash: reply.original_thumbhash.clone(),
    }
}

/// The wire enum for an original's kind.
fn pb_original_kind(kind: ReplyOriginalKind) -> pb::OriginalKind {
    match kind {
        ReplyOriginalKind::Text => pb::OriginalKind::Text,
        ReplyOriginalKind::Image => pb::OriginalKind::Image,
        ReplyOriginalKind::Audio => pb::OriginalKind::Audio,
        ReplyOriginalKind::Video => pb::OriginalKind::Video,
    }
}

/// The original's kind from the wire; `UNSPECIFIED` and any unknown value read
/// as text, so an older sender's text reply renders as before.
fn kind_from_pb(value: i32) -> ReplyOriginalKind {
    match pb::OriginalKind::try_from(value) {
        Ok(pb::OriginalKind::Image) => ReplyOriginalKind::Image,
        Ok(pb::OriginalKind::Audio) => ReplyOriginalKind::Audio,
        Ok(pb::OriginalKind::Video) => ReplyOriginalKind::Video,
        _ => ReplyOriginalKind::Text,
    }
}

fn decode_text(text: pb::Text) -> TextContent {
    let mentions = mentions_from_pb(&text.mentions);
    let reply = text.reply_to.and_then(reply_from_pb);
    let mentions = valid_mentions(&text.text, mentions);
    TextContent {
        text: text.text,
        mentions,
        reply,
    }
}

/// Whether `mention`'s range is not empty, lies inside `text` and on
/// character boundaries (message-content: Mentions).
fn in_text(text: &str, mention: &Mention) -> bool {
    let Some(end) = mention.start.checked_add(mention.len) else {
        return false;
    };
    mention.len > 0 && text.get(mention.start..end).is_some()
}

/// The mentions a receiver keeps (message-content: Mentions): sorted by
/// `start`, each inside the text and on character boundaries, none
/// overlapping one kept before it. The rest are dropped; the text stays.
pub fn valid_mentions(text: &str, mut mentions: Vec<Mention>) -> Vec<Mention> {
    mentions.sort_by_key(|m| (m.start, m.len));
    let mut kept: Vec<Mention> = Vec::with_capacity(mentions.len());
    for mention in mentions {
        let after_previous = kept
            .last()
            .is_none_or(|previous| previous.start + previous.len <= mention.start);
        if in_text(text, &mention) && after_previous {
            kept.push(mention);
        } else {
            tracing::debug!("dropped a mention with a bad range");
        }
    }
    kept
}

/// Why a body cannot be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ContentError {
    /// It would encrypt to more than the ciphertext cap
    /// (message-content: Text only).
    #[error("the message is too long")]
    TooLong,
    /// A mention's range is empty, outside the text, not on character
    /// boundaries, or overlaps another (message-content: Mentions).
    #[error("a mention does not fit the text")]
    InvalidMention,
}

fn encode(body: Body, sent_at: SystemTime) -> Result<Vec<u8>, ContentError> {
    let encoded = pb::Content {
        sent_at: Some(timestamp(sent_at)),
        body: Some(body),
        ..Default::default()
    }
    .encode_to_vec();
    if encoded.len() > MAX_CONTENT_BYTES {
        return Err(ContentError::TooLong);
    }
    Ok(encoded)
}

/// A `Text` body (message-content: Text only): UTF-8 text and nothing else.
pub fn encode_text(text: &str, sent_at: SystemTime) -> Result<Vec<u8>, ContentError> {
    encode_message(text, &[], None, sent_at)
}

/// A `Text` body with mentions and what it answers (message-content: Text
/// only; Mentions; Replies). Fails with [`ContentError::InvalidMention`] if
/// any mention is not one a receiver keeps. `reply.quote` is cut to the
/// limit here.
pub fn encode_message(
    text: &str,
    mentions: &[Mention],
    reply: Option<&ReplyTo>,
    sent_at: SystemTime,
) -> Result<Vec<u8>, ContentError> {
    if valid_mentions(text, mentions.to_vec()).len() != mentions.len() {
        return Err(ContentError::InvalidMention);
    }
    let mentions = mentions_to_pb(mentions)?;
    let reply_to = reply.map(reply_to_pb);
    encode(
        Body::Text(pb::Text {
            text: text.to_owned(),
            mentions,
            reply_to,
        }),
        sent_at,
    )
}

/// The lobby message that announces the new channel `name` (channels: A new
/// channel is announced in lobby).
pub fn encode_channel_announcement(
    channel_id: [u8; 16],
    name: &str,
    sent_at: SystemTime,
) -> Result<Vec<u8>, ContentError> {
    const LEAD: &str = "New channel ";
    let mention = Mention {
        target: MentionTarget::Channel(channel_id),
        start: LEAD.len(),
        len: 1 + name.len(),
    };
    encode_message(&format!("{LEAD}#{name}"), &[mention], None, sent_at)
}

/// An `Image` body (message-content: Image messages; Image caption and
/// mentions). Fails with [`ContentError::InvalidMention`] if a caption mention
/// is not one a receiver keeps, and with [`ContentError::TooLong`] if it would
/// encrypt to more than the ciphertext cap.
pub fn encode_image(image: &ImageContent, sent_at: SystemTime) -> Result<Vec<u8>, ContentError> {
    let caption = image.caption.as_deref().unwrap_or_default();
    if valid_mentions(caption, image.mentions.clone()).len() != image.mentions.len() {
        return Err(ContentError::InvalidMention);
    }
    encode(
        Body::Image(pb::Image {
            blob_id: image.blob_id.to_vec(),
            blob_key: image.blob_key.to_vec(),
            width: image.width,
            height: image.height,
            thumbhash: image.thumbhash.clone(),
            blob_size: image.blob_size,
            media_size: image.media_size,
            caption: image.caption.clone(),
            caption_mentions: mentions_to_pb(&image.mentions)?,
            card: image.card.as_ref().map(|card| pb::Card {
                link: card.link.clone(),
                note: card.note.clone(),
            }),
        }),
        sent_at,
    )
}

/// An `Audio` body (message-content: Audio messages). Fails with
/// [`ContentError::TooLong`] if it would encrypt to more than the ciphertext cap.
pub fn encode_audio(audio: &AudioContent, sent_at: SystemTime) -> Result<Vec<u8>, ContentError> {
    encode(
        Body::Audio(pb::Audio {
            blob_id: audio.blob_id.to_vec(),
            blob_key: audio.blob_key.to_vec(),
            blob_size: audio.blob_size,
            duration_ms: audio.duration_ms,
            waveform: audio.waveform.clone(),
            reply_to: audio.reply.as_ref().map(reply_to_pb),
            media_size: audio.media_size,
        }),
        sent_at,
    )
}

/// A `Video` body (message-content: Video messages; Video caption and mentions).
/// Fails with [`ContentError::InvalidMention`] if a caption mention is not one a
/// receiver keeps, and with [`ContentError::TooLong`] if it would encrypt to more
/// than the ciphertext cap.
pub fn encode_video(video: &VideoContent, sent_at: SystemTime) -> Result<Vec<u8>, ContentError> {
    let caption = video.caption.as_deref().unwrap_or_default();
    if valid_mentions(caption, video.mentions.clone()).len() != video.mentions.len() {
        return Err(ContentError::InvalidMention);
    }
    encode(
        Body::Video(pb::Video {
            blob_id: video.blob_id.to_vec(),
            blob_key: video.blob_key.to_vec(),
            blob_size: video.blob_size,
            duration_ms: video.duration_ms,
            width: video.width,
            height: video.height,
            thumbhash: video.thumbhash.clone(),
            caption: video.caption.clone(),
            caption_mentions: mentions_to_pb(&video.mentions)?,
            media_size: video.media_size,
        }),
        sent_at,
    )
}

/// The pet identity a `Profile` carries, if it carries a whole one
/// (message-content: Pet identity travels in the profile); unknown species
/// or missing fields mean none, so an older or partial `Profile` merges to
/// nothing.
fn decode_pet(profile: &pb::Profile) -> Option<crate::pet::PetIdentity> {
    let species = crate::pet::PetSpecies::from_wire(profile.pet_species?)?;
    let name = profile.pet_name.clone()?;
    let born_at_ms = crate::clock::unix_millis(from_timestamp(profile.pet_born_at.as_ref()?));
    let died = profile.pet_died_at.as_ref().map(|at| {
        (
            crate::clock::unix_millis(from_timestamp(at)),
            profile
                .pet_death_cause
                .and_then(crate::pet::DeathCause::from_wire)
                .unwrap_or(crate::pet::DeathCause::Hunger),
        )
    });
    Some(crate::pet::PetIdentity {
        species,
        name,
        born_at_ms,
        died,
    })
}

/// A `Profile` as a stored row (message-content: User-owned profiles).
pub(crate) fn decode_profile_body(profile: pb::Profile) -> ProfileRow {
    ProfileRow {
        pet: decode_pet(&profile),
        pet_coarse: profile
            .pet_coarse_state
            .and_then(crate::pet::PetBand::from_wire),
        pet_share: profile.pet_share,
        games_off: profile.games_off,
        games_off_at: None,
        vyrds_on: profile.vyrds_on,
        vyrds_on_at: None,
        pipopipette_off: profile.pipopipette_off,
        pipopipette_off_at: None,
        display_name: profile.display_name,
        about: profile.about,
    }
}

/// A stored profile row as a `Profile` body.
pub(crate) fn encode_profile_body(profile: &ProfileRow) -> pb::Profile {
    let ts = |ms: i64| timestamp(crate::clock::from_unix_millis(ms));
    let pet = profile.pet.as_ref();
    pb::Profile {
        display_name: profile.display_name.clone(),
        about: profile.about.clone(),
        pet_species: pet.map(|p| p.species.to_wire()),
        pet_name: pet.map(|p| p.name.clone()),
        pet_born_at: pet.map(|p| ts(p.born_at_ms)),
        pet_died_at: pet.and_then(|p| p.died).map(|(at, _)| ts(at)),
        pet_death_cause: pet.and_then(|p| p.died).map(|(_, c)| c.to_wire()),
        pet_coarse_state: profile
            .pet_coarse
            .filter(|_| profile.pet_share == Some(true))
            .map(crate::pet::PetBand::to_wire),
        pet_share: profile.pet_share,
        games_off: profile.games_off,
        vyrds_on: profile.vyrds_on,
        pipopipette_off: profile.pipopipette_off,
    }
}

/// A `Profile` body for this device's own user (message-content: User-owned
/// profiles).
pub fn encode_profile(profile: &ProfileRow, sent_at: SystemTime) -> Result<Vec<u8>, ContentError> {
    encode(Body::Profile(encode_profile_body(profile)), sent_at)
}

/// A `GroupSettings` body (message-content: Group settings travel
/// encrypted); only admin devices send one.
pub fn encode_group_settings(
    name: Option<&str>,
    sent_at: SystemTime,
) -> Result<Vec<u8>, ContentError> {
    encode(
        Body::GroupSettings(pb::GroupSettings {
            name: name.map(str::to_owned),
            referee_user_id: None,
            parent_group_id: None,
        }),
        sent_at,
    )
}

/// game-push: A group admin names the referee. A `GroupSettings` body that sets
/// (or, with an empty id, clears) a game group's referee.
pub fn encode_group_referee(referee: &str, sent_at: SystemTime) -> Result<Vec<u8>, ContentError> {
    encode(
        Body::GroupSettings(pb::GroupSettings {
            name: None,
            referee_user_id: Some(referee.to_owned()),
            parent_group_id: None,
        }),
        sent_at,
    )
}

/// hidden-game-groups: Hidden game groups never appear in any list. The
/// `GroupSettings` a hidden game group's creator or syncing device sends into
/// it: its chat's group id and, once it is a member, the referee.
pub fn encode_hidden_settings(
    parent_group_id: &[u8],
    referee: Option<&str>,
    sent_at: SystemTime,
) -> Result<Vec<u8>, ContentError> {
    encode(
        Body::GroupSettings(pb::GroupSettings {
            name: None,
            referee_user_id: referee.map(str::to_owned),
            parent_group_id: Some(parent_group_id.to_vec()),
        }),
        sent_at,
    )
}

/// hidden-game-groups: Games in a chat are played in its hidden game group. A
/// `GameGroupRequest` body, sent silently into the chat.
pub fn encode_game_group_request(sent_at: SystemTime) -> Result<Vec<u8>, ContentError> {
    encode(Body::GameGroupRequest(pb::GameGroupRequest {}), sent_at)
}

/// game-push: The referee announces its push key. A `RefereeHello` body.
pub fn encode_referee_hello(
    public_key: &[u8],
    key_id: &[u8],
    sent_at: SystemTime,
) -> Result<Vec<u8>, ContentError> {
    encode(
        Body::RefereeHello(pb::RefereeHello {
            public_key: public_key.to_vec(),
            key_id: key_id.to_vec(),
        }),
        sent_at,
    )
}

/// game-push: Devices register sealed to the referee. A `SealedToReferee` body.
pub fn encode_sealed_to_referee(
    sealed: &crate::game_push::SealedRegistration,
    sent_at: SystemTime,
) -> Result<Vec<u8>, ContentError> {
    encode(
        Body::SealedToReferee(pb::SealedToReferee {
            key_id: sealed.key_id.clone(),
            enc: sealed.enc.clone(),
            ciphertext: sealed.ciphertext.clone(),
        }),
        sent_at,
    )
}

/// vyrds-games: A device announces its Vyrds key. A `VyrdsDeviceKey` body.
pub fn encode_vyrds_device_key(
    hpke_public_key: &[u8],
    sent_at: SystemTime,
) -> Result<Vec<u8>, ContentError> {
    encode(
        Body::VyrdsDeviceKey(pb::VyrdsDeviceKey {
            hpke_public_key: hpke_public_key.to_vec(),
        }),
        sent_at,
    )
}

/// vyrds-games: Moves go sealed to the referee. A `VyrdsToReferee` body.
pub fn encode_vyrds_to_referee(
    sealed: &crate::vyrds::seal::SealedRequest,
    sent_at: SystemTime,
) -> Result<Vec<u8>, ContentError> {
    encode(
        Body::VyrdsToReferee(pb::VyrdsToReferee {
            key_id: sealed.key_id.clone(),
            enc: sealed.enc.clone(),
            ciphertext: sealed.ciphertext.clone(),
            game_id: sealed.game_id.clone(),
        }),
        sent_at,
    )
}

/// vyrds-games: A rack reaches only its player's devices. A `VyrdsFromReferee`
/// body; only the referee sends one.
pub fn encode_vyrds_from_referee(
    answer: &crate::vyrds::seal::FromReferee,
    sent_at: SystemTime,
) -> Result<Vec<u8>, ContentError> {
    encode(
        Body::VyrdsFromReferee(pb::VyrdsFromReferee {
            game_id: answer.game_id.clone(),
            move_number: answer.move_number,
            public_view: answer.public_view.clone(),
            sealed: answer
                .sealed
                .iter()
                .map(|part| pb::VyrdsSealedPart {
                    device_id: part.device_id.clone(),
                    enc: part.enc.clone(),
                    ciphertext: part.ciphertext.clone(),
                })
                .collect(),
            ruleset: answer.ruleset.clone(),
        }),
        sent_at,
    )
}

/// message-deletion: Deletion retracts undelivered copies. The server-visible
/// `Envelope.deletes` for an own `APPLICATION` whose `content` is a
/// `Content.Delete`, so the server can authorise it and retract the target's
/// undelivered copies; `None` for every other body.
pub(crate) fn delete_target(content: &[u8]) -> Option<pb::DeleteTarget> {
    match decode(content).body {
        Decoded::Delete(del) => Some(pb::DeleteTarget {
            target_sender: Some(pb::DeviceRef {
                user_id: Some(del.target_user.to_pb()),
                device_id: del.target_device.to_vec(),
            }),
            target_msg_id: del.target_msg_id.to_vec(),
        }),
        _ => None,
    }
}

/// Whether `content` is a game's `GameResign`: it ends or leaves a game.
pub fn is_game_resign(content: &[u8]) -> bool {
    matches!(
        decode(content).body,
        Decoded::GameEvent(event)
            if matches!(event.action, crate::games::content::GameAction::Resign)
    )
}

/// push-silent-app-envelopes: Only a user-visible message alerts an offline
/// device. Whether this `APPLICATION` content carries no user-visible message, so
/// the sender SHALL mark its envelope `silent` and the server SHALL NOT fire a
/// visible wake push for it. True for a profile update, a group-settings change
/// and a message-deletion tombstone — each is applied silently by the receiver
/// (`Decoded::Profile`/`GroupSettings` render no message; `Decoded::Delete`
/// shows a tombstone). False for a text, image, audio or video message.
///
/// A game event is silent too (join/move render no message tile) EXCEPT the
/// terminal move that ends the game: a game-over is user-visible (local-
/// notifications: Game over raises a first-person notification), so the sender
/// leaves that one non-silent and the server wakes the other players for it. A
/// resign carries no snapshot and so cannot be recognised as terminal here; a
/// resign-ending game relies on a connected device's `GameChanged` instead.
pub fn is_silent_content(content: &[u8]) -> bool {
    match decode(content).body {
        Decoded::Profile(_)
        | Decoded::GroupSettings { .. }
        | Decoded::Delete(_)
        | Decoded::ChannelDirectory(_)
        | Decoded::RefereeHello { .. }
        | Decoded::SealedToReferee(_)
        | Decoded::VyrdsDeviceKey(_)
        | Decoded::VyrdsToReferee(_)
        | Decoded::VyrdsFromReferee(_)
        | Decoded::Reaction(_)
        | Decoded::GameGroupRequest => true,
        Decoded::GameEvent(event) => {
            event.kind == crate::games::GameKind::Vyrds || !game_event_finishes(&event)
        }
        _ => false,
    }
}

/// Whether a decoded game event is the terminal move that ends the game, read
/// from the move's own board snapshot (the only game event that carries one).
fn game_event_finishes(event: &crate::games::content::DecodedGameEvent) -> bool {
    matches!(
        &event.action,
        crate::games::content::GameAction::Move { snapshot: Some(board), .. } if board.finished
    )
}

/// Whether the stored game event `ev` (at `at`: its chat and `server_seq`) is
/// the one that finished its game, so it shows as the game's result card
/// (la-pipopipette: A finished game re-posts its result card). Only a move,
/// resign or timeout can finish a game, so only those are folded to check; an
/// own terminal move the server has not accepted yet counts from its snapshot.
fn game_event_is_result(
    store: &Store,
    ev: &crate::games::content::DecodedGameEvent,
    at: Option<(i64, Option<u64>)>,
) -> bool {
    use crate::games::content::GameAction;
    let may_finish = match &ev.action {
        GameAction::Move { snapshot, .. } => snapshot.as_ref().is_some_and(|b| b.finished),
        GameAction::Resign | GameAction::Timeout => true,
        _ => false,
    };
    match at {
        _ if !may_finish => false,
        Some((chat, Some(seq))) => store
            .game_finished_at(chat, &ev.game_id, seq)
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "cannot fold a game to place its result");
                false
            }),
        Some((_, None)) => game_event_finishes(ev),
        None => false,
    }
}

/// `<username>@<server_id>` as a [`UserId`]. Thin shim over [`UserId::parse`],
/// kept only for the `engine` call sites (`outbox`, `jobs`) still to adopt the
/// canonical parser; new code should call [`UserId::parse`] directly.
pub(crate) fn parse_user(text: &str) -> Option<UserId> {
    UserId::parse(text)
}

/// The UI `Reply` for a decoded `ReplyTo`, with the original looked up in
/// `store` (client-runtime: Reply lookup) and the original's kind/duration
/// carried for the preview (message-content: Reply quote describes the
/// original's kind).
fn event_reply(store: &Store, reply: ReplyTo) -> Reply {
    // message-deletion: Deleting media and replies. When this device holds the
    // delete of the quoted original, the quote shows "deleted message" (the UI
    // reads `original_deleted`) in place of the stored snapshot.
    let original_deleted = store
        .is_deleted_ref(&reply.device, &reply.msg_id)
        .unwrap_or(false);
    Reply {
        original: store
            .chat_message_by_ref(&reply.device, &reply.msg_id)
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "cannot look up a reply's original");
                None
            }),
        to: reply.user,
        quote: reply.quote,
        kind: reply.original_kind,
        duration_ms: reply.original_duration_ms,
        thumbhash: reply.original_thumbhash,
        original_deleted,
    }
}

/// The body, mentions and reply of a chat message, with the reply's
/// original looked up in `store` (client-runtime: Reply lookup); `None` for
/// profile and group-settings bodies.
/// `at` is the stored row's chat and `server_seq`, which a game event needs to
/// tell whether it is the one that finished its game.
fn chat_parts(
    store: &Store,
    body: Decoded,
    msg_id: &[u8; 16],
    at: Option<(i64, Option<u64>)>,
) -> Option<(MessageBody, Vec<Mention>, Option<Reply>)> {
    match body {
        Decoded::Text(content) => {
            let reply = content.reply.map(|reply| event_reply(store, reply));
            Some((MessageBody::Text(content.text), content.mentions, reply))
        }
        Decoded::Image(image) => {
            let body = image_body(store, &image, msg_id);
            Some((MessageBody::Image(Box::new(body)), image.mentions, None))
        }
        Decoded::Audio(audio) => {
            let body = audio_body(store, &audio);
            // A voice message may itself answer another message (message-content:
            // Voice replies).
            let reply = audio.reply.map(|reply| event_reply(store, reply));
            Some((MessageBody::Audio(Box::new(body)), Vec::new(), reply))
        }
        Decoded::Video(video) => {
            let mentions = video.mentions.clone();
            let body = video_body(store, &video);
            Some((MessageBody::Video(Box::new(body)), mentions, None))
        }
        // A `Delete` body shown in the history directly (its target was never
        // held, or it has not been applied yet) is a bare tombstone with no
        // reveal; an applied delete is rendered from the target row's `deleted`
        // flag instead (see `to_message`).
        Decoded::Delete(_) => Some((MessageBody::Deleted { by_admin: false }, Vec::new(), None)),
        // la-pipopipette: a game surfaces as a card anchored at its `GameStart`
        // message; join/move/resign events update that card from the game store
        // rather than adding tiles, so they render no message of their own,
        // except the event that finished the game, which re-posts the card as
        // the result where the game ended.
        // vyrds-games: A Vyrds game shows like any game and opens its own
        // board. A Vyrds game is anchored at its `GameStart` too; its other
        // seat events are no message, and its result stands at the referee's
        // answer that ended it. A game that ended before this device kept
        // that place shows its result at its start.
        Decoded::GameEvent(ev) if ev.kind == crate::games::GameKind::Vyrds => {
            let chat = at?.0;
            if !matches!(ev.action, crate::games::content::GameAction::Start { .. })
                || !store
                    .vyrds_seats(chat, &ev.game_id)
                    .is_ok_and(|s| s.is_some())
            {
                return None;
            }
            Some((
                MessageBody::Game {
                    game_id: ev.game_id,
                    result: vyrds_result_at_start(store, chat, &ev.game_id),
                    kind: ev.kind,
                },
                Vec::new(),
                None,
            ))
        }
        Decoded::GameEvent(ev) => {
            let result = match ev.action {
                crate::games::content::GameAction::Start { .. } => false,
                _ if game_event_is_result(store, &ev, at) => true,
                _ => return None,
            };
            Some((
                MessageBody::Game {
                    game_id: ev.game_id,
                    result,
                    kind: ev.kind,
                },
                Vec::new(),
                None,
            ))
        }
        Decoded::VyrdsFromReferee(answer) => {
            let (chat, seq) = at?;
            let game_id = <[u8; 16]>::try_from(answer.game_id.as_slice()).ok()?;
            let placed = store.vyrds_result_seq(chat, &game_id).ok()?;
            (seq.is_some() && placed == seq).then(|| {
                (
                    MessageBody::Game {
                        game_id,
                        result: true,
                        kind: crate::games::GameKind::Vyrds,
                    },
                    Vec::new(),
                    None,
                )
            })
        }
        Decoded::Unsupported => Some((MessageBody::Unsupported, Vec::new(), None)),
        Decoded::Profile(_)
        | Decoded::GroupSettings { .. }
        | Decoded::ChannelDirectory(_)
        | Decoded::RefereeHello { .. }
        | Decoded::SealedToReferee(_)
        | Decoded::VyrdsDeviceKey(_)
        | Decoded::VyrdsToReferee(_)
        | Decoded::Reaction(_)
        | Decoded::GameGroupRequest => None,
    }
}

/// Whether `user`'s stored profile says they play Vyrds.
fn plays_vyrds(store: &Store, user: &UserId) -> bool {
    store
        .profile(&user.to_string())
        .ok()
        .flatten()
        .is_some_and(|profile| {
            crate::GameSettings::from_profile(
                profile.games_off,
                profile.pipopipette_off,
                profile.vyrds_on,
            )
            .plays(crate::GameSwitch::Vyrds)
        })
}

/// Whether the start entry of the Vyrds game `(chat, game_id)` shows its
/// result: the game has ended and this device kept no other place for it.
fn vyrds_result_at_start(store: &Store, chat: i64, game_id: &[u8; 16]) -> bool {
    let ended = store
        .vyrds_table(chat, game_id)
        .ok()
        .flatten()
        .is_some_and(|table| crate::vyrds::view::has_ended(table.newest_view()));
    ended && matches!(store.vyrds_result_seq(chat, game_id), Ok(None))
}

/// A card as the UI sees it; its tilt comes from the message's `msg_id`
/// (polaroid-cards: Every card has its own tilt).
fn card_body(card: &CardContent, msg_id: &[u8; 16]) -> crate::events::CardBody {
    crate::events::CardBody {
        link: card
            .link
            .as_deref()
            .and_then(crate::events::CardLink::from_url),
        note: card.note.clone(),
        tilt_millidegrees: protocol::cards::card_tilt_millidegrees(msg_id),
    }
}

/// An image message as the UI sees it: where its picture is on this device.
fn image_body(store: &Store, image: &ImageContent, msg_id: &[u8; 16]) -> crate::events::ImageBody {
    let state = if store.media_entry(&image.blob_id).ok().flatten().is_some() {
        MediaState::Available
    } else if store.is_media_expired(&image.blob_id).unwrap_or(false) {
        MediaState::Expired
    } else {
        MediaState::NotDownloaded
    };
    crate::events::ImageBody {
        blob_id: image.blob_id,
        width: image.width,
        height: image.height,
        thumbhash: image.thumbhash.clone(),
        size: image.blob_size,
        caption: image.caption.clone(),
        state,
        card: image.card.as_ref().map(|card| card_body(card, msg_id)),
    }
}

/// A voice message as the UI sees it: where its clip is on this device.
pub(crate) fn audio_body(store: &Store, audio: &AudioContent) -> crate::events::AudioBody {
    let state = if store.media_entry(&audio.blob_id).ok().flatten().is_some() {
        MediaState::Available
    } else if store.is_media_expired(&audio.blob_id).unwrap_or(false) {
        MediaState::Expired
    } else {
        MediaState::NotDownloaded
    };
    crate::events::AudioBody {
        blob_id: audio.blob_id,
        duration_ms: audio.duration_ms,
        waveform: audio.waveform.clone(),
        size: audio.blob_size,
        state,
    }
}

/// A video message as the UI sees it: where its clip is on this device.
pub(crate) fn video_body(store: &Store, video: &VideoContent) -> crate::events::VideoBody {
    let state = if store.media_entry(&video.blob_id).ok().flatten().is_some() {
        MediaState::Available
    } else if store.is_media_expired(&video.blob_id).unwrap_or(false) {
        MediaState::Expired
    } else {
        MediaState::NotDownloaded
    };
    crate::events::VideoBody {
        blob_id: video.blob_id,
        width: video.width,
        height: video.height,
        duration_ms: video.duration_ms,
        thumbhash: video.thumbhash.clone(),
        size: video.blob_size,
        caption: video.caption.clone(),
        state,
    }
}

/// The blob id of an image or voice message, for a media delete to purge on
/// the server and erase from the local media cache.
pub(crate) fn blob_of(content: &[u8]) -> Option<Vec<u8>> {
    match decode(content).body {
        Decoded::Image(image) => Some(image.blob_id.to_vec()),
        Decoded::Audio(audio) => Some(audio.blob_id.to_vec()),
        Decoded::Video(video) => Some(video.blob_id.to_vec()),
        _ => None,
    }
}

/// Whether a message from `sender` with `mentions` mentions `own_user`
/// (message-content: Mentions): never for the user's own messages.
pub(crate) fn mentions_user(sender: &UserId, mentions: &[Mention], own_user: &UserId) -> bool {
    sender != own_user && mentions.iter().any(|m| m.names(own_user))
}

/// Whether the encoded `content` from `sender` mentions `own_user`.
fn content_mentions(content: &DecodedContent, sender: &UserId, own_user: &UserId) -> bool {
    match &content.body {
        Decoded::Text(text) => mentions_user(sender, &text.mentions, own_user),
        Decoded::Image(image) => mentions_user(sender, &image.mentions, own_user),
        _ => false,
    }
}

/// A stored chat message as the UI sees it; `None` for profile and
/// group-settings rows, which are not shown in the history. `own_user` is
/// this device's user.
pub(crate) fn to_message(
    store: &Store,
    stored: &StoredMessage,
    own_user: &UserId,
) -> Option<Message> {
    let decoded = decode(&stored.content);
    let sender = UserId::parse(&stored.sender_user)?;
    let own = stored.outgoing || sender == *own_user;
    let (body, mentions, reply) = if stored.deleted {
        // message-deletion: Tombstone, not erasure. A delete drops the
        // plaintext everywhere, DMs included, so a tombstone shows only "This
        // message was deleted" (and "by the admin") with nothing to reveal.
        (
            MessageBody::Deleted {
                by_admin: stored.deleted_by_admin,
            },
            Vec::new(),
            None,
        )
    } else {
        chat_parts(
            store,
            decoded.body,
            &stored.msg_id,
            Some((stored.chat, stored.server_seq)),
        )?
    };
    // vyrds-games: A Vyrds game shows like any game and opens its own board.
    // While this user has Vyrds off, a Vyrds game has no entry.
    if matches!(
        body,
        MessageBody::Game {
            kind: crate::games::GameKind::Vyrds,
            ..
        }
    ) && !plays_vyrds(store, own_user)
    {
        return None;
    }
    Some(Message {
        id: stored.id,
        chat: crate::events::ChatId(stored.chat),
        own_user: own,
        mentions_me: !own && mentions_user(&sender, &mentions, own_user),
        sender,
        sender_device: stored.sender_device,
        outgoing: stored.outgoing,
        body,
        mentions,
        reply: reply.map(Box::new),
        sent_at: decoded.sent_at,
        accepted_at: stored.accepted_at,
        status: stored.status.clone(),
        reactions: Vec::new(),
    })
}

/// What receiving one `APPLICATION` envelope did, for the event the engine
/// emits after the transaction commits (client-runtime: Events in order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Received {
    /// A chat message was stored.
    Message(Message),
    /// A user's stored profile changed (an equal one is [`Received::Nothing`]).
    Profile {
        /// The sending user.
        user: UserId,
        /// What they set.
        profile: ProfileRow,
    },
    /// pet-reactions: a reaction was stored.
    Reaction {
        /// The chat it is in.
        chat: crate::events::ChatId,
    },
    /// The admin renamed a named group; the chat list shows the new name.
    ChatRenamed,
    /// channels: an admin's directory changed the channels this device knows.
    ChannelsChanged {
        /// The chats of the channels it newly archived, whose unfinished games
        /// are void now.
        archived: Vec<i64>,
    },
    /// A La Pipopipette game's board moved (a join, move or resign was applied):
    /// the chat view re-reads the board for `game_id` (change `la-pipopipette`).
    /// A `GameStart` instead surfaces as a [`Received::Message`] card anchor.
    GameUpdated {
        /// The chat the game is in.
        chat: crate::events::ChatId,
        /// The game whose board changed.
        game_id: [u8; crate::games::content::GAME_ID_LEN],
        /// The game's result card, when this event finished the game
        /// (la-pipopipette: A finished game re-posts its result card).
        result: Option<Box<Message>>,
    },
    /// vyrds-games: The referee is the judge of a Vyrds game. The referee of
    /// the game group `group_id` answered; the engine opens this device's part
    /// and keeps the answer.
    VyrdsAnswer {
        /// The game group it arrived in.
        group_id: Vec<u8>,
        /// The answer.
        answer: Box<crate::vyrds::seal::FromReferee>,
        /// The stored row of the answer and the `server_seq` it was accepted
        /// at: where the game's result stands if this answer ends it.
        message: crate::events::MessageId,
        /// See `message`.
        seq: u64,
    },
    /// game-push: a game group's referee, its accepted push key or (on the
    /// referee's core) the inbox of sealed registrations changed; the engine
    /// re-checks this device's registrations.
    GamePushChanged,
    /// hidden-game-groups: a member asked for the hidden game group of the chat
    /// `group_id`; an admin device of it may create it.
    GameGroupRequest {
        /// The chat's group id.
        group_id: Vec<u8>,
    },
    /// hidden-game-groups: a hidden game group was linked to its chat; its
    /// queued games may go out and its sync may run.
    GameGroupLinked {
        /// What moving the games received before the link did.
        games: Vec<Received>,
    },
    /// Stored but nothing for the UI: a redelivery, `GroupSettings` from a
    /// non-admin device (which clients ignore), or a profile or group name
    /// equal to the stored one (a re-send after an add, qa-fixes D2).
    Nothing,
    /// It could not be read (it does not decrypt, or its MLS sender is not
    /// the device the server says sent it). Not dropped silently: the UI shows
    /// that a message could not be read.
    Unreadable {
        /// Who the server says sent it.
        sender: Option<UserId>,
        /// When the server accepted it.
        accepted_at: Option<SystemTime>,
        /// The chat it was for.
        chat: crate::events::ChatId,
    },
}

/// What [`receive_application`] reads about hidden game groups and service
/// accounts (change `service-class-referee`), gathered by the engine before the
/// group is borrowed.
#[derive(Debug, Clone, Default)]
pub(crate) struct HiddenContext {
    /// This device's server id.
    pub own_server: String,
    /// The chat this group is linked to as its hidden game group, by chat id.
    pub linked_chat: Option<i64>,
    /// Whether that chat is the channels group, whose games each belong to the
    /// channel their encrypted id names (channels: Games in a channel).
    pub linked_to_channels: bool,
    /// The chats this device holds that can have a hidden game group, by
    /// group id, filled only when the envelope's group is a game group.
    pub parents: std::collections::BTreeMap<Vec<u8>, crate::engine::ParentFacts>,
}

/// What [`receive_application`] reads besides the envelope.
pub(crate) struct Receiving<'a> {
    /// The group's admin set from the group context (`None` in a DM).
    pub admins: Option<&'a [String]>,
    /// This device's user.
    pub own_user: &'a UserId,
    /// Now, on the local clock.
    pub now: SystemTime,
    /// The hidden game group facts.
    pub hidden: &'a HiddenContext,
}

/// Decrypts an `APPLICATION` envelope, checks that its MLS sender is the
/// device the server names, stores it and applies a profile or group settings,
/// inside the caller's store transaction (client-runtime: Local message
/// store).
pub(crate) fn receive_application(
    store: &Store,
    group: &mut MlsGroup,
    envelope: &pb::Envelope,
    context: &Receiving<'_>,
    wipe_media: &mut Option<Vec<u8>>,
) -> Result<Received, EngineError> {
    let &Receiving {
        admins,
        own_user,
        now,
        hidden,
    } = context;
    use crate::engine::step::hidden as rule;
    // change `dms`: the chat the envelope's group is (0 for the main group).
    let chat = store.chat_of(&envelope.group_id)?;
    let seq = envelope.server_seq;
    let server_sender = envelope.sender.as_ref().and_then(|sender| {
        let user = UserId::from_pb(sender.user_id.as_ref()?);
        let device = DeviceId::try_from(sender.device_id.as_slice()).ok()?;
        Some((user, device))
    });
    let accepted_at = envelope.accepted_at.as_ref().map(from_timestamp);
    let unreadable = |why: &str| -> Result<Received, EngineError> {
        tracing::warn!(server_seq = seq, why, "cannot read an application message");
        Ok(Received::Unreadable {
            sender: server_sender.as_ref().map(|(user, _)| user.clone()),
            accepted_at,
            chat: crate::events::ChatId(chat),
        })
    };
    let Some((sender_user, sender_device)) = server_sender.clone() else {
        return unreadable("no sender");
    };
    let Ok(msg_id) = <[u8; 16]>::try_from(envelope.msg_id.as_slice()) else {
        return unreadable("a malformed msg_id");
    };
    let Some(message) = MlsMessageIn::tls_deserialize_exact(envelope.ciphertext.as_slice())
        .ok()
        .and_then(|m| m.try_into_protocol_message().ok())
    else {
        return unreadable("it does not parse");
    };
    store.mls().clear_fault();
    let processed = match group.process_message(store.mls(), message) {
        Ok(processed) => processed,
        Err(error) => {
            if let Some(fault) = store.mls().fault() {
                return Err(fault.into());
            }
            tracing::debug!(server_seq = seq, %error, "decryption failed");
            return unreadable("it does not decrypt");
        }
    };
    // The MLS sender's certificate must name the device the server says sent it.
    let Sender::Member(leaf) = *processed.sender() else {
        return unreadable("not from a member");
    };
    let from_leaf = verify::member_claim(group, leaf).ok();
    if from_leaf.as_ref().is_none_or(|claim| {
        claim.claimed.user != sender_user || claim.claimed.device_id != sender_device
    }) {
        return unreadable("its MLS sender is not the device the server names");
    }
    let ProcessedMessageContent::ApplicationMessage(content) = processed.into_content() else {
        return unreadable("an APPLICATION envelope without an application message");
    };
    let content = content.into_bytes();
    let decoded = decode(&content);
    // service-accounts: Clients accept only referee messages from a service
    // account. Anything else from it is dropped unseen.
    let sender_class = store.pinned_class(&sender_user.to_string())?;
    if !rule::accepts_from(
        sender_class,
        matches!(
            decoded.body,
            Decoded::RefereeHello { .. } | Decoded::VyrdsFromReferee(_)
        ),
    ) {
        tracing::info!(server_seq = seq, "dropped a message from a service account");
        return Ok(Received::Nothing);
    }
    let in_game_group = crate::mls::group::is_game(group.extensions());
    // hidden-game-groups: Games in a chat are played in its hidden game group.
    // A game group carries games, the referee's messages and its settings; the
    // rest is dropped unseen.
    if in_game_group {
        let kind = match &decoded.body {
            Decoded::GameEvent(_) => rule::HiddenContent::Game,
            Decoded::RefereeHello { .. } | Decoded::SealedToReferee(_) => {
                rule::HiddenContent::Referee
            }
            Decoded::VyrdsDeviceKey(_)
            | Decoded::VyrdsToReferee(_)
            | Decoded::VyrdsFromReferee(_) => rule::HiddenContent::Vyrds,
            Decoded::GroupSettings { .. } => rule::HiddenContent::Settings,
            _ => rule::HiddenContent::Other,
        };
        if !rule::keeps(kind) {
            tracing::info!(server_seq = seq, "dropped content in a game group");
            return Ok(Received::Nothing);
        }
    } else if matches!(decoded.body, Decoded::GameEvent(_))
        && !rule::keeps_game_in(crate::mls::group::kind_of(group.extensions()))
    {
        tracing::info!(
            server_seq = seq,
            "dropped a game event sent in a chat itself"
        );
        return Ok(Received::Nothing);
    }
    if matches!(decoded.body, Decoded::GameGroupRequest) {
        return Ok(if in_game_group {
            Received::Nothing
        } else {
            Received::GameGroupRequest {
                group_id: envelope.group_id.clone(),
            }
        });
    }
    // A game event of a linked hidden game group shows and folds in its chat.
    let chat = match (&decoded.body, hidden.linked_chat) {
        (Decoded::GameEvent(ev), Some(parent_chat)) if in_game_group => {
            let game_chat = if hidden.linked_to_channels {
                match channel_game_chat(store, &decoded, ev, &sender_user, seq, now)? {
                    Some(chat) => chat,
                    None => return Ok(Received::Nothing),
                }
            } else {
                parent_chat
            };
            store.mark_hidden_game(game_chat, &ev.game_id)?;
            game_chat
        }
        _ => chat,
    };
    // channels: Channel posts carry the channel id. A post in the channels
    // group is filed under the channel its encrypted id names (never the clear
    // tag); one for a channel not yet in the directory waits there unnamed.
    let chat = match decoded.channel_id {
        Some(channel_id) if store.is_channels_group(&envelope.group_id)? => {
            store.ensure_channel(&channel_id, now)?.chat
        }
        _ => chat,
    };
    let sender_text = sender_user.to_string();
    let outcome = store.insert_incoming_in(
        chat,
        &IncomingMessage {
            server_seq: seq,
            msg_id,
            sender_user: &sender_text,
            sender_device,
            content: &content,
            accepted_at: accepted_at.unwrap_or(now),
            received_at: now,
            mentions_me: content_mentions(&decoded, &sender_user, own_user),
        },
    )?;
    let id = match outcome {
        InsertOutcome::Inserted(id) => id,
        InsertOutcome::Duplicate(_) => return Ok(Received::Nothing),
    };
    let sent_at = decoded.sent_at;
    // activity-pet: one pet health per user. A message from another device of
    // the user feeds this device's bucket and resets its danger clock.
    if sender_user == *own_user && !is_silent_content(&content) {
        let now_ms = crate::clock::unix_millis(now);
        let bucket = store.pet_bucket(now_ms)?;
        let sent_ms = accepted_at.map_or(now_ms, crate::clock::unix_millis);
        store.set_pet_bucket(&bucket.fed_late(sent_ms, now_ms))?;
        store.touch_pet_activity(sent_ms.min(now_ms))?;
    }
    Ok(match decoded.body {
        body @ (Decoded::Text(_)
        | Decoded::Image(_)
        | Decoded::Audio(_)
        | Decoded::Video(_)
        | Decoded::Unsupported) => {
            let Some((body, mentions, reply)) = chat_parts(store, body, &msg_id, None) else {
                return Ok(Received::Nothing);
            };
            Received::Message(Message {
                id,
                chat: crate::events::ChatId(chat),
                own_user: sender_user == *own_user,
                mentions_me: mentions_user(&sender_user, &mentions, own_user),
                sender: sender_user,
                sender_device,
                outgoing: false,
                body,
                mentions,
                reply: reply.map(Box::new),
                sent_at,
                accepted_at,
                status: None::<SendStatus>,
                reactions: Vec::new(),
            })
        }
        Decoded::Delete(del) => {
            // message-deletion: Who may delete. Honour the delete only from an
            // authorised MLS sender — an admin device in the lobby or a named
            // group (the group context names an admin), or the target's original
            // sender in a DM. An unauthorised one is kept for dedup but hidden
            // and never applied.
            let authorised = match admins {
                Some(admins) => admins.contains(&sender_text),
                None => sender_user == del.target_user && sender_device == del.target_device,
            };
            if !authorised {
                tracing::info!(server_seq = seq, "ignored an unauthorised delete");
                store.hide_message(id)?;
                return Ok(Received::Nothing);
            }
            // "by the admin" only when an admin deleted another user's message.
            let by_admin = admins.is_some()
                && (sender_user != del.target_user || sender_device != del.target_device);
            // client-runtime: Deleted media is wiped from the cache. Capture the
            // target's blob before its content is replaced, so the engine can
            // erase its decrypted copy from the media cache after the
            // transaction commits. A delete is final everywhere, DMs included.
            if let Some(target_id) =
                store.chat_message_by_ref(&del.target_device, &del.target_msg_id)?
                && let Some(target) = store.message(target_id)?
            {
                *wipe_media = blob_of(&target.content);
            }
            // The target's plaintext is dropped, replaced by the Delete body, so
            // there is nothing to reveal — in a DM as in the lobby and named
            // groups (message-deletion: Tombstone, not erasure).
            let tombstone_id = match store.mark_deleted_by_ref(
                &del.target_device,
                &del.target_msg_id,
                by_admin,
                content.as_slice(),
            )? {
                // The target row carries the tombstone in place; hide this
                // delete row.
                Some(target_id) => {
                    store.hide_message(id)?;
                    target_id
                }
                // The target was never received: this delete row is the
                // tombstone (message-deletion: Nothing to reveal).
                None => {
                    store.mark_delete_tombstone(id, by_admin)?;
                    id
                }
            };
            match store.message(tombstone_id)? {
                Some(stored) => match to_message(store, &stored, own_user) {
                    Some(message) => Received::Message(message),
                    None => Received::Nothing,
                },
                None => Received::Nothing,
            }
        }
        Decoded::GameEvent(ev) => {
            // la-pipopipette: a game is its encrypted event log. Record this
            // event for the (chat, game_id) fold; the board is derived, never
            // stored. A GameStart shows as a card anchor in the chat; join, move
            // and resign update that card via the game store and a reload.
            store.record_game_event(
                chat,
                seq,
                &sender_text,
                crate::clock::unix_millis(accepted_at.unwrap_or(now)),
                &ev,
            )?;
            game_received(store, id, chat, &ev, own_user)?
        }
        Decoded::Profile(mut profile) => {
            // message-content: User-owned profiles. Applied to the sending
            // user only; its game settings are as new as its `sent_at`.
            let sent_ms = crate::clock::unix_millis(sent_at.unwrap_or(now));
            profile.games_off_at = Some(sent_ms);
            profile.vyrds_on_at = Some(sent_ms);
            profile.pipopipette_off_at = Some(sent_ms);
            let stored = store.profile(&sender_text)?.unwrap_or_default();
            store.set_profile(&sender_text, &profile, now)?;
            if store.profile(&sender_text)?.unwrap_or_default() == stored {
                Received::Nothing
            } else {
                Received::Profile {
                    user: sender_user,
                    profile,
                }
            }
        }
        Decoded::ChannelDirectory(entries) => {
            // channels: The channel directory. Only an admin device's
            // directory, and only in the channels group, is applied.
            if !admins.is_some_and(|admins| admins.contains(&sender_text))
                || !store.is_channels_group(&envelope.group_id)?
            {
                tracing::info!(server_seq = seq, "ignored a channel directory");
                Received::Nothing
            } else {
                let changed = store.merge_channel_directory(&entries, now)?;
                let archived = store.mark_channels_archived(&entries, seq)?;
                if changed || !archived.is_empty() {
                    Received::ChannelsChanged { archived }
                } else {
                    Received::Nothing
                }
            }
        }
        Decoded::GameGroupRequest | Decoded::Reaction(None) => Received::Nothing,
        Decoded::Reaction(Some(_)) => Received::Reaction {
            chat: crate::events::ChatId(chat),
        },
        Decoded::GroupSettings {
            name,
            referee,
            parent,
        } => {
            // message-content: Group settings travel encrypted. Only admin
            // devices change them.
            if !admins.is_some_and(|admins| admins.contains(&sender_text)) {
                tracing::info!(
                    server_seq = seq,
                    "ignored group settings from a non-admin device"
                );
                Received::Nothing
            } else if chat == crate::store::MAIN_CHAT {
                // multi-group: The system lobby. Its name is fixed ("lobby");
                // a `GroupSettings` name for it is ignored.
                Received::Nothing
            } else {
                // hidden-game-groups: the link to the chat, checked first.
                let linked = match parent.as_deref() {
                    Some(parent) if in_game_group => {
                        let link = Link {
                            group,
                            group_id: &envelope.group_id,
                            hidden,
                        };
                        link_parent(store, &link, parent, &sender_text)?
                            .then(|| move_games(store, &link, parent, own_user, now))
                            .transpose()?
                    }
                    _ => None,
                };
                // game-push: A group admin names the referee, in a game group;
                // service-accounts: Only a service referee can be named referee.
                let own_text = own_user.to_string();
                let referee_changed = match referee.as_deref() {
                    Some("") if in_game_group => store.set_group_referee(&envelope.group_id, "")?,
                    Some(referee) if in_game_group => {
                        if rule::referee_applies(
                            store.pinned_class(referee)?,
                            referee,
                            &own_text,
                            &hidden.own_server,
                        ) {
                            store.set_group_referee(&envelope.group_id, referee)?
                        } else {
                            tracing::info!(server_seq = seq, "ignored a referee that is not one");
                            false
                        }
                    }
                    _ => false,
                };
                // A named group's name, from its admin.
                let renamed = match name.as_deref() {
                    Some(name) => store.set_named_name(&envelope.group_id, name)?,
                    None => false,
                };
                match linked {
                    Some(games) => Received::GameGroupLinked { games },
                    None if renamed => Received::ChatRenamed,
                    None if referee_changed => Received::GamePushChanged,
                    None => Received::Nothing,
                }
            }
        }
        Decoded::RefereeHello { public_key, key_id } => {
            // game-push: The referee announces its push key. Never shown;
            // accepted only from the group's referee while the gate holds.
            store.hide_message(id)?;
            let own_text = own_user.to_string();
            let referee = match store
                .game_push_group(&envelope.group_id)?
                .map(|row| row.referee)
            {
                Some(referee)
                    if rule::referee_applies(
                        store.pinned_class(&referee)?,
                        &referee,
                        &own_text,
                        &hidden.own_server,
                    ) =>
                {
                    Some(referee)
                }
                _ => None,
            };
            let context = crate::game_push::HelloContext {
                is_game_group: crate::mls::group::is_game(group.extensions()),
                referee: referee.as_deref(),
                sender: &sender_text,
            };
            match crate::game_push::accept_hello(&context, &public_key, &key_id) {
                Ok(key) => {
                    if store.set_group_referee_key(
                        &envelope.group_id,
                        &key.public_key,
                        &key.key_id,
                    )? {
                        Received::GamePushChanged
                    } else {
                        Received::Nothing
                    }
                }
                Err(why) => {
                    tracing::info!(server_seq = seq, %why, "dropped a referee hello");
                    Received::Nothing
                }
            }
        }
        Decoded::SealedToReferee(sealed) => {
            // game-push: Devices register sealed to the referee. Never shown;
            // only the group's referee keeps it, for its daemon to open.
            store.hide_message(id)?;
            let referee = store
                .game_push_group(&envelope.group_id)?
                .map(|row| row.referee);
            if referee.as_deref() == Some(own_user.to_string().as_str())
                && crate::mls::group::is_game(group.extensions())
            {
                store.push_referee_inbox(&crate::store::RefereeInboxItem {
                    id: 0,
                    group_id: envelope.group_id.clone(),
                    sender_user: sender_text,
                    sender_device: sender_device.to_vec(),
                    key_id: sealed.key_id,
                    enc: sealed.enc,
                    ciphertext: sealed.ciphertext,
                })?;
                Received::GamePushChanged
            } else {
                Received::Nothing
            }
        }
        body @ (Decoded::VyrdsDeviceKey(_)
        | Decoded::VyrdsToReferee(_)
        | Decoded::VyrdsFromReferee(_)) => {
            // message-content: Vyrds bodies. Never shown and never counted as
            // unread, in a hidden game group or anywhere else.
            store.hide_message(id)?;
            let referee = store
                .game_push_group(&envelope.group_id)?
                .map(|row| row.referee);
            let in_game_group = crate::mls::group::is_game(group.extensions());
            let to_own_referee =
                in_game_group && referee.as_deref() == Some(own_user.to_string().as_str());
            let inbox = |body| crate::store::VyrdsInboxItem {
                id: 0,
                group_id: envelope.group_id.clone(),
                sender_user: sender_text.clone(),
                sender_device: sender_device.to_vec(),
                body,
            };
            match body {
                // game-referee: only the group's referee keeps what is sent
                // to it, for its daemon.
                Decoded::VyrdsDeviceKey(key) if to_own_referee => {
                    store.push_vyrds_inbox(&inbox(crate::store::VyrdsInboxBody::DeviceKey(key)))?;
                    Received::GamePushChanged
                }
                Decoded::VyrdsToReferee(sealed) if to_own_referee => {
                    store
                        .push_vyrds_inbox(&inbox(crate::store::VyrdsInboxBody::Request(sealed)))?;
                    Received::GamePushChanged
                }
                // vyrds-games: The referee is the judge of a Vyrds game. An
                // answer is believed only from the group's referee.
                Decoded::VyrdsFromReferee(answer) => {
                    if crate::engine::step::vyrds::answer_believed(
                        in_game_group,
                        referee.as_deref(),
                        &sender_text,
                    ) {
                        Received::VyrdsAnswer {
                            group_id: envelope.group_id.clone(),
                            answer: Box::new(answer),
                            message: id,
                            seq,
                        }
                    } else {
                        tracing::info!(
                            server_seq = seq,
                            "dropped a Vyrds answer not from the referee"
                        );
                        Received::Nothing
                    }
                }
                _ => Received::Nothing,
            }
        }
    })
}

/// channels: Games in a channel; Channel games have open seats only. The chat of
/// the channel the game event `event` of `decoded`, accepted at `seq`, belongs
/// to. `None` drops it unseen: its encrypted channel id is missing or malformed,
/// it starts a game that names somebody else, or its channel was archived
/// before it.
fn channel_game_chat(
    store: &Store,
    decoded: &DecodedContent,
    event: &crate::games::content::DecodedGameEvent,
    sender: &UserId,
    seq: u64,
    now: SystemTime,
) -> Result<Option<i64>, EngineError> {
    use crate::engine::step::hidden as rule;
    let channel = decoded
        .channel_id
        .map(|channel_id| store.ensure_channel(&channel_id, now))
        .transpose()?;
    let archived_seq = match &channel {
        Some(channel) => store.channel_archive_seq(channel.chat)?,
        None => None,
    };
    let start_allowed = match &event.action {
        crate::games::content::GameAction::Start { players, .. } => {
            rule::channel_start_allowed(players, sender)
        }
        _ => true,
    };
    let keep = rule::keeps_channel_event(rule::ChannelEventFacts {
        names_channel: channel.is_some(),
        start_allowed,
        archived_seq,
        server_seq: seq,
    });
    if !keep {
        tracing::info!(server_seq = seq, "dropped a game event of the channels");
        return Ok(None);
    }
    Ok(channel.map(|channel| channel.chat))
}

/// hidden-game-groups: Hidden game groups never appear in any list. Checks a
/// `GroupSettings.parent_group_id` from `sender` in the game group `group_id`
/// and links it to that chat when it holds (sent by a device with commit
/// authority in a chat this device holds, a chat with no other game group,
/// and nobody in the game group from outside the chat but the referee).
/// Returns whether the link is new.
fn link_parent(
    store: &Store,
    link: &Link<'_>,
    parent: &[u8],
    sender: &str,
) -> Result<bool, EngineError> {
    use crate::engine::step::hidden as rule;
    let &Link {
        group,
        group_id,
        hidden,
    } = link;
    if store.game_group_parent(group_id)?.as_deref() == Some(parent) {
        return Ok(false);
    }
    let facts = hidden.parents.get(parent);
    let members_in_parent = facts.is_some_and(|facts| {
        verify::members(group).iter().all(|(_, claim)| {
            let user = claim.user().to_string();
            facts.members.contains(&user) || store.pinned_class(&user).is_ok_and(|c| c.is_service())
        })
    });
    let valid = rule::link_valid(rule::LinkFacts {
        rule: facts.map(|facts| facts.rule),
        sender_authorised: facts.is_some_and(|facts| facts.authorised(sender)),
        parent_taken: store
            .game_group_of_parent(parent)?
            .is_some_and(|linked| linked != group_id),
        members_in_parent,
    });
    if !valid {
        tracing::debug!("a game group link does not check out");
        return Ok(false);
    }
    Ok(store.link_game_group(group_id, parent)?)
}

/// A game group and what linking it to its chat reads.
pub(crate) struct Link<'a> {
    /// The game group.
    pub group: &'a MlsGroup,
    /// Its id.
    pub group_id: &'a [u8],
    /// The hidden game group facts.
    pub hidden: &'a HiddenContext,
}

/// hidden-game-groups: A late link loses no game. Checks the links stored in an
/// unlinked game group again, newest first, inside the caller's store
/// transaction. `admins` is the game group's admin set. Returns what moving its
/// games did, if one links it now.
pub(crate) fn retry_link(
    store: &Store,
    link: &Link<'_>,
    admins: &[String],
    own_user: &UserId,
    now: SystemTime,
) -> Result<Option<Vec<Received>>, EngineError> {
    for settings in store.settings_in(store.chat_of(link.group_id)?)? {
        let Decoded::GroupSettings {
            parent: Some(parent),
            ..
        } = decode(&settings.content).body
        else {
            continue;
        };
        if admins.contains(&settings.sender_user)
            && link_parent(store, link, &parent, &settings.sender_user)?
        {
            return move_games(store, link, &parent, own_user, now).map(Some);
        }
    }
    Ok(None)
}

/// hidden-game-groups: A late link loses no game. Moves the game events and
/// removals filed under a game group before it was linked to `parent` into the
/// chat they belong to, in the server's order and under the rules of a live
/// event. Returns what each did, as [`receive_application`] would have.
fn move_games(
    store: &Store,
    link: &Link<'_>,
    parent: &[u8],
    own_user: &UserId,
    now: SystemTime,
) -> Result<Vec<Received>, EngineError> {
    let own_chat = store.chat_of(link.group_id)?;
    let Some(facts) = link.hidden.parents.get(parent) else {
        return Ok(Vec::new());
    };
    let to_channels = store.is_channels_group(parent)?;
    store.move_game_removals(own_chat, facts.chat)?;
    let mut moved = Vec::new();
    for stored in store.history_page_in(own_chat, 0, usize::MAX)? {
        let decoded = decode(&stored.content);
        let (Decoded::GameEvent(event), Some(seq), Some(sender)) = (
            &decoded.body,
            stored.server_seq,
            UserId::parse(&stored.sender_user),
        ) else {
            continue;
        };
        let chat = if to_channels {
            channel_game_chat(store, &decoded, event, &sender, seq, now)?
        } else {
            Some(facts.chat)
        };
        let Some(chat) = chat else {
            store.hide_message(stored.id)?;
            continue;
        };
        store.move_message(stored.id, chat)?;
        store.mark_hidden_game(chat, &event.game_id)?;
        store.record_game_event(
            chat,
            seq,
            &stored.sender_user,
            crate::clock::unix_millis(stored.accepted_at.unwrap_or(now)),
            event,
        )?;
        moved.push(game_received(store, stored.id, chat, event, own_user)?);
    }
    store.clear_game_events(own_chat)?;
    if !moved.is_empty() {
        tracing::info!(count = moved.len(), "moved games received before the link");
    }
    Ok(moved)
}

/// What the game event `event`, stored as message `id` of `chat` and recorded,
/// did. A start is the game's card in the chat; any other event updates it.
fn game_received(
    store: &Store,
    id: crate::events::MessageId,
    chat: i64,
    event: &crate::games::content::DecodedGameEvent,
    own_user: &UserId,
) -> Result<Received, EngineError> {
    let vyrds = event.kind == crate::games::GameKind::Vyrds;
    let start = matches!(
        event.action,
        crate::games::content::GameAction::Start { .. }
    );
    let changed = |result: Option<Message>| Received::GameUpdated {
        chat: crate::events::ChatId(chat),
        game_id: event.game_id,
        result: result.map(Box::new),
    };
    if vyrds && !start {
        return Ok(changed(None));
    }
    let message = store
        .message(id)?
        .and_then(|stored| to_message(store, &stored, own_user));
    // The start of a Vyrds game is its entry in the history and a change of
    // the game at once: the app lists Vyrds games by the latter. With Vyrds
    // off it has no entry, and the engine still answers it.
    Ok(if start && !vyrds {
        message.map_or(Received::Nothing, Received::Message)
    } else {
        changed(message)
    })
}
