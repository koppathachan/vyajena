//! Core types to bridge types and back. Mapping only: no decisions.
//!
//! An internal API: the app reaches the core only through [`crate::api`]. It
//! is public so `bridge/tests/` can check each conversion over values, with no
//! server (test-pyramid design D5, D7). `flutter_rust_bridge_codegen` reads
//! only `crate::api`, so nothing here reaches Dart.

use std::time::{SystemTime, UNIX_EPOCH};

use client::net::NetError;
use client::{
    AccountClass, ClientError, ConnectionState, DeviceId, Event, Member, Mention, Message,
    MessageBody, NudgeOutcome, OwnDevice, Presence, QuietUser, ReaddOutcome, ReaddQuestion, Report,
    ReportKind, ReturnSetting, SendStatus, UserId,
};

use crate::api::error::{CoreError, CoreErrorKind};
use crate::api::types::{
    AccountClassView, AdminEventNotification, AdminEventType, AudioView, CardDefaultsView,
    CardLinkView, CardView, ChallengeResult, ChannelInfo, ChatBody, ChatKindInfo, ChatMessage,
    ChatSummary, ConnectionStatus, ConversationNotification, CoreEvent, GalleryImageView,
    GameBoxView, GameEdgeView, GameExitView, GameLastMoveView, GameName, GameNotification,
    GameOrientation, GameOutcomeView, GameOverOutcomeView, GameScoreView, GameView, ImageView,
    InviteInfo, MediaStatus, MemberDevice, MentionSpan, MentionTarget,
    NotificationConversationKind, NotificationSummaryView, NudgeResult, OwnDeviceView, PaperInvite,
    PresenceStatus, QuietDeviceView, QuietUserView, ReactionPose, ReactionView, ReaddAnswer,
    ReaddQuestionView, ReplyKind, ReplyQuote, ReportKindInfo, ReportView, ReturnSettingView,
    SendState, UserRef, VerifiedStatus, VideoView, VyrdsSeatPhase, VyrdsSeatsInfo, VyrdsTableInfo,
    WaitingPersonView, WaitingReasonView,
};

/// A core user id as the app's user reference.
pub fn user(user: &UserId) -> UserRef {
    UserRef {
        username: user.username.clone(),
        server_id: user.server_id.clone(),
    }
}

/// The app's user reference as a core user id.
pub fn user_id(user: &UserRef) -> UserId {
    UserId::new(user.username.clone(), user.server_id.clone())
}

/// app-ui: Your devices. An own device as the app's.
pub fn own_device(device: &OwnDevice) -> OwnDeviceView {
    OwnDeviceView {
        device: hex(&device.device),
        name: device.name.clone(),
        this_device: device.this_device,
        created_at_ms: device.created_at.map(millis),
        last_seen_at_ms: device.last_seen_at.map(millis),
        paused: device.paused,
        holds_identity_key: device.holds_identity_key,
    }
}

/// A device waiting for this user's agreement, as the app's.
pub fn readd_question(question: &ReaddQuestion) -> ReaddQuestionView {
    ReaddQuestionView {
        chat_id: question.chat.0,
        user: user(&question.user),
        device: hex(&question.device),
        agreed: question.agreed,
        asked_at_ms: millis(question.asked_at),
    }
}

/// self-rejoin: Return setting. A group's setting as the app's.
pub fn return_setting(setting: &ReturnSetting) -> ReturnSettingView {
    ReturnSettingView {
        auto_return: setting.auto_return,
        is_admin: setting.is_admin,
        needs_update: setting.needs_update.iter().map(user).collect(),
    }
}

/// device-pause: Quiet devices list. A user's quiet devices as the app's.
pub fn quiet_user(quiet: &QuietUser) -> QuietUserView {
    QuietUserView {
        user: user(&quiet.user),
        device_count: quiet.device_count,
        quiet_count: quiet.quiet_count,
        devices: quiet
            .devices
            .iter()
            .map(|device| QuietDeviceView {
                device: hex(&device.device),
                last_seen_at_ms: device.last_seen_at.map(millis),
                holds_groups_back: device.holds_groups_back,
            })
            .collect(),
    }
}

/// device-pause: Nudge a quiet device. The outcome as the app's.
pub fn nudge_result(outcome: NudgeOutcome) -> NudgeResult {
    match outcome {
        NudgeOutcome::Sent => NudgeResult::Sent,
        NudgeOutcome::NoPushToken => NudgeResult::NoPushToken,
        NudgeOutcome::LimitReached => NudgeResult::LimitReached,
    }
}

/// service-accounts: a pinned account class as the app's.
pub fn account_class(class: AccountClass) -> AccountClassView {
    match class {
        AccountClass::User => AccountClassView::User,
        AccountClass::Referee => AccountClassView::Referee,
        AccountClass::Unknown(_) => AccountClassView::Unknown,
    }
}

/// la-pipopipette: the core game view to the bridge view (change
/// `la-pipopipette`).
pub fn game_view(view: client::games::GameView) -> GameView {
    GameView {
        game_id: view.game_id.to_vec(),
        box_rows: view.box_rows,
        box_cols: view.box_cols,
        players: view.players.iter().map(user).collect(),
        drawn: view.drawn.iter().map(game_edge).collect(),
        boxes: view
            .boxes
            .iter()
            .map(|(row, col, owner)| GameBoxView {
                row: *row,
                col: *col,
                owner: user(owner),
            })
            .collect(),
        resigned: view.resigned.iter().map(user).collect(),
        scores: view
            .scores
            .iter()
            .map(|score| GameScoreView {
                user: user(&score.user),
                boxes: score.boxes,
            })
            .collect(),
        player_on_turn: view.player_on_turn.as_ref().map(user),
        you_are_player: view.you_are_player,
        your_turn: view.your_turn,
        move_sending: view.move_sending,
        waiting: view.waiting,
        you_can_join: view.you_can_join,
        you_can_begin: view.you_can_begin,
        starter: view.starter.as_ref().map(user),
        joined: view.joined,
        open_seats: view.open_seats,
        move_timeout_ms: view.move_timeout_ms,
        turn_deadline_ms: view.turn_deadline_ms,
        active: view.active,
        finished: view.finished,
        outcome: view.outcome.map(game_outcome),
        legal_moves: view.legal_moves.iter().map(game_edge).collect(),
        last_move: view.last_move.map(|last| GameLastMoveView {
            edge: game_edge(&last.edge),
            mover: user(&last.mover),
            yours: last.yours,
        }),
        exit: game_exit(view.exit),
        cleared: view.cleared,
        you_left: view.you_left,
    }
}

/// game-exit: the way out of a game as Dart holds it.
fn game_exit(exit: client::engine::step::game_exit::GameExit) -> GameExitView {
    use client::engine::step::game_exit::GameExit;
    match exit {
        GameExit::None => GameExitView::None,
        GameExit::Cancel => GameExitView::Cancel,
        GameExit::Decline => GameExitView::Decline,
        GameExit::Leave => GameExitView::Leave,
        GameExit::Resign => GameExitView::Resign,
        GameExit::Hide => GameExitView::HideGame,
    }
}

fn game_edge(edge: &client::games::Edge) -> GameEdgeView {
    GameEdgeView {
        orientation: match edge.orientation {
            client::games::Orientation::Horizontal => GameOrientation::Horizontal,
            client::games::Orientation::Vertical => GameOrientation::Vertical,
        },
        row: edge.row,
        col: edge.col,
    }
}

fn game_outcome(outcome: client::games::GameOutcome) -> GameOutcomeView {
    match outcome {
        client::games::GameOutcome::Winner(user_id) => GameOutcomeView::Winner {
            user: user(&user_id),
        },
        client::games::GameOutcome::Tie(users) => GameOutcomeView::Tie {
            users: users.iter().map(user).collect(),
        },
        client::games::GameOutcome::NoContest | client::games::GameOutcome::Void => {
            GameOutcomeView::NoContest
        }
    }
}

/// The 16-byte game id from the bytes the app passes, or an error.
pub(crate) fn game_id(bytes: &[u8]) -> Result<[u8; 16], CoreError> {
    <[u8; 16]>::try_from(bytes)
        .map_err(|_| error(ClientError::InvalidGame("game id must be 16 bytes")))
}

/// A parsed report to the bridge view (moderation: The admin sees reports).
pub(crate) fn report_view(report: &Report) -> ReportView {
    let kind = match &report.kind {
        ReportKind::Group { group_id, msg_id } => ReportKindInfo::Group {
            group_id: hex(group_id),
            msg_id: hex(msg_id),
        },
        ReportKind::Dm { quote } => ReportKindInfo::Dm {
            quote: quote.clone(),
        },
        ReportKind::User => ReportKindInfo::User,
    };
    ReportView {
        reported: user(&report.reported),
        reason: report.reason.clone(),
        kind,
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The 16-byte id that `text` holds as hex, as [`hex`] writes it.
fn id_from_hex(text: &str) -> Option<[u8; 16]> {
    let text = text.as_bytes();
    let mut id = [0u8; 16];
    if text.len() != id.len() * 2 {
        return None;
    }
    for (byte, pair) in id.iter_mut().zip(text.as_chunks::<2>().0.iter()) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(id)
}

pub(crate) fn device_id(text: &str) -> Result<DeviceId, CoreError> {
    id_from_hex(text)
        .ok_or_else(|| CoreError::new(CoreErrorKind::InvalidPayload, "not a device id"))
}

/// Milliseconds since the Unix epoch; times before it count as 0.
pub(crate) fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn status(status: SendStatus) -> SendState {
    match status {
        SendStatus::Sending => SendState::Sending,
        SendStatus::Accepted => SendState::Accepted,
        SendStatus::Failed { reason } => SendState::Failed { reason },
        SendStatus::OutOfSync => SendState::OutOfSync,
        // A future status this bridge version does not know: treat as still
        // sending rather than a false terminal state.
        _ => SendState::Sending,
    }
}

fn mention_target(target: &client::MentionTarget) -> MentionTarget {
    match target {
        client::MentionTarget::User(u) => MentionTarget::User { user: user(u) },
        client::MentionTarget::Everyone => MentionTarget::Everyone,
        client::MentionTarget::Channel(id) => MentionTarget::Channel {
            channel_id: hex(id),
        },
    }
}

/// The core's mentions of `text` (UTF-8 bytes) as UTF-16 spans for Dart.
fn spans(text: &str, mentions: &[Mention]) -> Vec<MentionSpan> {
    mentions
        .iter()
        .filter_map(|m| {
            let (start, length) = crate::spans::to_utf16(text, m.start, m.len)?;
            Some(MentionSpan {
                target: mention_target(&m.target),
                start,
                length,
            })
        })
        .collect()
}

/// Dart's UTF-16 spans of `text` as the core's mentions; a span that does not
/// fall on character boundaries fails with `InvalidMention`.
pub fn mentions(text: &str, spans: &[MentionSpan]) -> Result<Vec<Mention>, CoreError> {
    spans
        .iter()
        .map(|span| {
            let (start, len) =
                crate::spans::to_utf8(text, span.start, span.length).ok_or_else(|| {
                    CoreError::new(
                        CoreErrorKind::InvalidMention,
                        "a mention does not fit the text",
                    )
                })?;
            Ok(Mention {
                target: match &span.target {
                    MentionTarget::User { user } => client::MentionTarget::User(user_id(user)),
                    MentionTarget::Everyone => client::MentionTarget::Everyone,
                    MentionTarget::Channel { channel_id } => {
                        client::MentionTarget::Channel(id_from_hex(channel_id).ok_or_else(
                            || CoreError::new(CoreErrorKind::InvalidMention, "not a channel id"),
                        )?)
                    }
                },
                start,
                len,
            })
        })
        .collect()
}

/// A core message as the app's message: mention ranges become UTF-16 spans
/// of the text or caption; the blob id and key stay in the core.
pub fn message(message: Message) -> ChatMessage {
    let mentions = match &message.body {
        MessageBody::Text(text) => spans(text, &message.mentions),
        // A caption's mentions are ranges of the caption.
        MessageBody::Image(image) => image
            .caption
            .as_deref()
            .map_or_else(Vec::new, |caption| spans(caption, &message.mentions)),
        _ => Vec::new(),
    };
    ChatMessage {
        id: message.id.0,
        chat_id: message.chat.0,
        sender: user(&message.sender),
        sender_device: hex(&message.sender_device),
        outgoing: message.outgoing,
        own_user: message.own_user,
        mentions,
        mentions_me: message.mentions_me,
        reply: message.reply.map(|reply| ReplyQuote {
            to: user(&reply.to),
            quote: reply.quote,
            kind: match reply.kind {
                client::ReplyOriginalKind::Image => ReplyKind::Image,
                client::ReplyOriginalKind::Audio => ReplyKind::Audio,
                client::ReplyOriginalKind::Video => ReplyKind::Video,
                client::ReplyOriginalKind::Text => ReplyKind::Text,
            },
            duration_ms: reply.duration_ms,
            thumbhash: reply.thumbhash,
            original_id: reply.original.map(|id| id.0),
            original_deleted: reply.original_deleted,
        }),
        body: match message.body {
            MessageBody::Text(text) => ChatBody::Text { text },
            MessageBody::Image(image) => {
                let image = *image;
                ChatBody::Image {
                    image: Box::new(ImageView {
                        width: image.width,
                        height: image.height,
                        thumbhash: image.thumbhash,
                        size: image.size,
                        caption: image.caption,
                        state: match image.state {
                            client::MediaState::Available => MediaStatus::Available,
                            client::MediaState::Expired => MediaStatus::Expired,
                            _ => MediaStatus::NotDownloaded,
                        },
                        card: image.card.map(card),
                    }),
                }
            }
            MessageBody::Audio(audio) => {
                let audio = *audio;
                ChatBody::Audio {
                    audio: Box::new(AudioView {
                        duration_ms: audio.duration_ms,
                        waveform: audio.waveform,
                        size: audio.size,
                        state: match audio.state {
                            client::MediaState::Available => MediaStatus::Available,
                            client::MediaState::Expired => MediaStatus::Expired,
                            _ => MediaStatus::NotDownloaded,
                        },
                    }),
                }
            }
            MessageBody::Video(video) => {
                let video = *video;
                ChatBody::Video {
                    video: Box::new(VideoView {
                        width: video.width,
                        height: video.height,
                        duration_ms: video.duration_ms,
                        thumbhash: video.thumbhash,
                        size: video.size,
                        caption: video.caption,
                        state: match video.state {
                            client::MediaState::Available => MediaStatus::Available,
                            client::MediaState::Expired => MediaStatus::Expired,
                            _ => MediaStatus::NotDownloaded,
                        },
                    }),
                }
            }
            MessageBody::Deleted { by_admin } => ChatBody::Deleted { by_admin },
            MessageBody::Game {
                game_id,
                result,
                kind,
            } => ChatBody::Game {
                game_id: game_id.to_vec(),
                result,
                game: match kind {
                    client::games::GameKind::Vyrds => GameName::Vyrds,
                    _ => GameName::Pipopipette,
                },
            },
            _ => ChatBody::Unsupported,
        },
        sent_at_ms: message.sent_at.map(millis),
        accepted_at_ms: message.accepted_at.map(millis),
        status: message.status.map(status),
        reactions: message.reactions.iter().map(reaction).collect(),
    }
}

fn reaction(reaction: &client::Reaction) -> ReactionView {
    ReactionView {
        user: user(&reaction.user),
        own: reaction.own,
        pose: reaction_pose_to_bridge(reaction.pose),
        species: reaction.species.map(pet_species_to_bridge),
    }
}

fn reaction_pose_to_bridge(pose: client::pet::ReactionPose) -> ReactionPose {
    use client::pet::ReactionPose as C;
    match pose {
        C::ThumbsUp => ReactionPose::ThumbsUp,
        C::Heart => ReactionPose::Heart,
        C::Laughing => ReactionPose::Laughing,
        C::Surprised => ReactionPose::Surprised,
        C::Sad => ReactionPose::Sad,
        C::PrayingHands => ReactionPose::PrayingHands,
        C::Angry => ReactionPose::Angry,
    }
}

/// The seats of a Vyrds game as Dart holds them.
pub fn vyrds_seats(seats: client::vyrds::seats::VyrdsSeatsView) -> VyrdsSeatsInfo {
    use client::vyrds::seats::SeatPhase;
    let users = |users: Vec<UserId>| users.iter().map(user).collect();
    VyrdsSeatsInfo {
        game_id: seats.game_id.to_vec(),
        phase: match seats.phase {
            SeatPhase::Waiting => VyrdsSeatPhase::Waiting,
            SeatPhase::Active => VyrdsSeatPhase::Active,
            SeatPhase::Cancelled => VyrdsSeatPhase::Cancelled,
        },
        starter: seats.starter.as_ref().map(user),
        joined: users(seats.joined),
        waiting_for: users(seats.waiting_for),
        declined: users(seats.declined),
        order: users(seats.order),
        you_can_join: seats.you_can_join,
        you_can_begin: seats.you_can_begin,
        you_are_player: seats.you_are_player,
        exit: game_exit(seats.exit),
        cleared: seats.cleared,
        you_left: seats.you_left,
    }
}

/// vyrds-games: Vyrds payloads are bytes to vyajena. A Vyrds game's state as
/// Dart holds it: every `vyrds.v1` payload byte for byte.
pub fn vyrds_table(table: client::vyrds::table::VyrdsTableView) -> VyrdsTableInfo {
    VyrdsTableInfo {
        move_number: table.move_number,
        view: table.view,
        own: table.own,
        ruleset: table.ruleset,
        refusal: table.refusal,
        move_waiting: table.move_waiting,
    }
}

/// The core's switch for the game `game`.
pub fn game_switch(game: GameName) -> client::GameSwitch {
    match game {
        GameName::Pipopipette => client::GameSwitch::Pipopipette,
        GameName::Vyrds => client::GameSwitch::Vyrds,
    }
}

pub(crate) fn reaction_pose(pose: ReactionPose) -> client::pet::ReactionPose {
    use client::pet::ReactionPose as C;
    match pose {
        ReactionPose::ThumbsUp => C::ThumbsUp,
        ReactionPose::Heart => C::Heart,
        ReactionPose::Laughing => C::Laughing,
        ReactionPose::Surprised => C::Surprised,
        ReactionPose::Sad => C::Sad,
        ReactionPose::PrayingHands => C::PrayingHands,
        ReactionPose::Angry => C::Angry,
    }
}

fn card(card: client::CardBody) -> CardView {
    CardView {
        link: card.link.map(card_link),
        note: card.note,
        tilt_millidegrees: card.tilt_millidegrees,
    }
}

fn card_link(link: client::CardLink) -> CardLinkView {
    CardLinkView {
        url: link.url,
        host: link.host,
        plays: link.plays,
    }
}

/// What the page at `link` offered, with the link as a posted card shows it.
pub fn card_defaults(link: &str, found: client::CardDefaults) -> CardDefaultsView {
    CardDefaultsView {
        caption: found.caption,
        picture: found.picture,
        link: client::CardLink::from_url(link).map(card_link),
    }
}

/// A picture for the phone's gallery.
pub fn gallery_image(image: client::media::GalleryImage) -> GalleryImageView {
    match image {
        client::media::GalleryImage::Jpeg(bytes) => GalleryImageView { bytes, png: false },
        client::media::GalleryImage::Png(bytes) => GalleryImageView { bytes, png: true },
    }
}

pub(crate) fn channel(channel: client::Channel) -> ChannelInfo {
    ChannelInfo {
        chat_id: channel.id.0,
        channel_id: hex(&channel.channel_id),
        name: channel.name,
        joined: channel.joined,
        archived: channel.archived,
        unread: channel.unread,
        last_message_at_ms: channel.last_message_at.map(millis),
    }
}

pub(crate) fn chat(chat: client::Chat) -> ChatSummary {
    let counts_in_total = chat.counts_in_total();
    ChatSummary {
        chat_id: chat.id.0,
        kind: match chat.kind {
            client::ChatKind::Lobby => ChatKindInfo::Lobby,
            client::ChatKind::Group { name, closed } => ChatKindInfo::Group { name, closed },
            client::ChatKind::Channel { name, archived } => {
                ChatKindInfo::Channel { name, archived }
            }
            client::ChatKind::Dm {
                peer,
                waiting,
                closed,
            } => ChatKindInfo::Dm {
                peer: user(&peer),
                waiting,
                closed,
            },
        },
        unread: chat.unread,
        unseen_mentions: chat.unseen_mentions,
        last_message_at_ms: chat.last_message_at.map(millis),
        counts_in_total,
        muted: chat.muted,
        history_floor: chat.history_floor,
    }
}

fn conversation_kind(kind: client::ConversationKind) -> NotificationConversationKind {
    match kind {
        client::ConversationKind::Dm => NotificationConversationKind::Dm,
        client::ConversationKind::NamedGroup => NotificationConversationKind::NamedGroup,
        client::ConversationKind::Lobby => NotificationConversationKind::Lobby,
    }
}

pub(crate) fn notification_summary(
    summary: client::NotificationSummary,
) -> NotificationSummaryView {
    NotificationSummaryView {
        conversations: summary
            .conversations
            .into_iter()
            .map(|c| ConversationNotification {
                chat_id: c.chat.0,
                kind: conversation_kind(c.kind),
                name: c.name,
                unread: c.unread,
            })
            .collect(),
        admin_events: summary
            .admin_events
            .into_iter()
            .map(|e| AdminEventNotification {
                id: e.id,
                event: match e.kind {
                    client::AdminEventKind::Removed => AdminEventType::Removed,
                    client::AdminEventKind::Closed => AdminEventType::Closed,
                    client::AdminEventKind::Added => AdminEventType::Added,
                },
                kind: conversation_kind(e.conversation),
                chat_id: e.chat.map(|c| c.0),
                name: e.name,
            })
            .collect(),
        games: summary.games.into_iter().map(game_notification).collect(),
        total_unread: summary.total_unread,
    }
}

fn game_over_outcome(outcome: client::GameOverOutcome) -> GameOverOutcomeView {
    match outcome {
        client::GameOverOutcome::Won => GameOverOutcomeView::Won,
        client::GameOverOutcome::Lost => GameOverOutcomeView::Lost,
        client::GameOverOutcome::Tied => GameOverOutcomeView::Tied,
    }
}

fn game_notification(game: client::GameNotification) -> GameNotification {
    GameNotification {
        chat_id: game.chat.0,
        kind: conversation_kind(game.kind),
        name: game.name,
        game_id: game.game_id.to_vec(),
        outcome: game_over_outcome(game.outcome),
        your_score: game.your_score,
        top_other_score: game.top_other_score,
    }
}

pub(crate) fn member(member: &Member) -> MemberDevice {
    MemberDevice {
        user: user(&member.user),
        device: hex(&member.device),
    }
}

pub(crate) fn invite(invite: client::InviteInfo) -> InviteInfo {
    InviteInfo {
        text: (!invite.payload.is_empty()).then(|| crate::api::text::invite_text(&invite.payload)),
        code: invite.code,
        user: user(&invite.user),
        expires_at_ms: millis(invite.expires_at),
    }
}

pub(crate) fn verified_status(state: client::VerifiedState) -> VerifiedStatus {
    match state {
        client::VerifiedState::Unverified => VerifiedStatus::Unverified,
        client::VerifiedState::Invite => VerifiedStatus::Invite,
        client::VerifiedState::Challenge => VerifiedStatus::Challenge,
        client::VerifiedState::Revoked => VerifiedStatus::Revoked,
        client::VerifiedState::Admin => VerifiedStatus::Admin,
    }
}

pub(crate) fn challenge_result(outcome: client::ChallengeOutcome) -> ChallengeResult {
    match outcome {
        client::ChallengeOutcome::Verified => ChallengeResult::Verified,
        client::ChallengeOutcome::ProofNotUploaded => ChallengeResult::ProofNotUploaded,
        client::ChallengeOutcome::WrongAnswer => ChallengeResult::WrongAnswer,
        client::ChallengeOutcome::NoChallenge => ChallengeResult::NoChallenge,
    }
}

pub(crate) fn waiting_person(person: client::WaitingPerson) -> WaitingPersonView {
    WaitingPersonView {
        user: user(&person.user),
        reason: match person.reason {
            client::WaitingReason::NoProof => WaitingReasonView::NoProof,
            client::WaitingReason::FalseProof => WaitingReasonView::FalseProof,
            client::WaitingReason::Expired => WaitingReasonView::Expired,
            client::WaitingReason::Revoked => WaitingReasonView::Revoked,
            client::WaitingReason::UsedByAnother => WaitingReasonView::UsedByAnother,
        },
        since_ms: millis(person.since),
    }
}

pub(crate) fn paper_invite(paper: client::PaperInvite) -> PaperInvite {
    PaperInvite {
        relay_address: paper.relay_address,
        user: user(&paper.user_id),
        code: paper.code,
        fingerprint: paper.fingerprint,
    }
}

/// A core event as the app's event; one the app does not know is `Other`.
pub fn event(event: Event) -> CoreEvent {
    match event {
        Event::Message(m) => CoreEvent::Message {
            message: message(m),
        },
        Event::SendStatus { id, status: s } => CoreEvent::SendStatus {
            id: id.0,
            status: status(s),
        },
        Event::ProfileChanged {
            user: u,
            display_name,
            about,
        } => CoreEvent::ProfileChanged {
            user: user(&u),
            display_name,
            about,
        },
        Event::Unreadable {
            sender,
            accepted_at,
            chat,
        } => CoreEvent::Unreadable {
            sender: sender.as_ref().map(user),
            accepted_at_ms: accepted_at.map(millis),
            chat_id: chat.0,
        },
        Event::Gap {
            newest_expired_at,
            chat,
        } => CoreEvent::Gap {
            newest_expired_at_ms: millis(newest_expired_at),
            chat_id: chat.0,
        },
        Event::ReactionsChanged { chat } => CoreEvent::ReactionsChanged { chat_id: chat.0 },
        Event::ChatsChanged => CoreEvent::ChatsChanged,
        Event::ChatRead { chat } => CoreEvent::ChatRead { chat_id: chat.0 },
        Event::GameChanged { chat, game_id } => CoreEvent::GameChanged {
            chat_id: chat.0,
            game_id: game_id.to_vec(),
        },
        Event::MutePrefsChanged => CoreEvent::MutePrefsChanged,
        Event::RemovedForInactivity { missed_since } => CoreEvent::RemovedForInactivity {
            missed_since_ms: millis(missed_since),
        },
        Event::Rejoined => CoreEvent::Rejoined,
        Event::ReaddPrompt {
            chat,
            user: u,
            device,
        } => CoreEvent::ReaddPrompt {
            chat_id: chat.0,
            user: user(&u),
            device: hex(&device),
        },
        Event::ReaddQuestionsChanged => CoreEvent::ReaddQuestionsChanged,
        Event::PeopleJoined { chat, users } => CoreEvent::PeopleJoined {
            chat_id: chat.0,
            users: users.iter().map(user).collect(),
        },
        Event::DeviceNamesChanged => CoreEvent::DeviceNamesChanged,
        Event::QuietDevicesChanged => CoreEvent::QuietDevicesChanged,
        Event::WaitingPeopleChanged => CoreEvent::WaitingPeopleChanged,
        Event::InviteMisused { user: who } => CoreEvent::InviteMisused { user: user(&who) },
        Event::LobbyHeld { user: who } => CoreEvent::LobbyHeld { user: user(&who) },
        Event::FalseLobby => CoreEvent::FalseLobby,
        Event::RemovePrompt {
            chat,
            user: u,
            device,
        } => CoreEvent::RemovePrompt {
            chat_id: chat.0,
            user: user(&u),
            device: hex(&device),
        },
        Event::OutOfSync { chat } => CoreEvent::OutOfSync { chat_id: chat.0 },
        Event::IdentityKeyChanged { user: u } => CoreEvent::IdentityKeyChanged { user: user(&u) },
        Event::ServerIdentityError => CoreEvent::ServerIdentityError,
        Event::UpdateRequired { min_app_version } => CoreEvent::UpdateRequired { min_app_version },
        Event::Removed => CoreEvent::Removed,
        Event::JoinedGroup => CoreEvent::JoinedGroup,
        Event::MembersChanged {
            added,
            removed,
            by,
            automatic,
        } => CoreEvent::MembersChanged {
            added: added.iter().map(member).collect(),
            removed: removed.iter().map(member).collect(),
            by: by.as_ref().map(user),
            automatic: automatic.iter().map(member).collect(),
        },
        Event::CommitRefused { reason } => CoreEvent::CommitRefused { reason },
        Event::ReaddRequested { outcome } => CoreEvent::ReaddRequested {
            outcome: match outcome {
                ReaddOutcome::Asked => ReaddAnswer::Asked,
                ReaddOutcome::NotAMember => ReaddAnswer::NotAMember,
                ReaddOutcome::WelcomeQueued => ReaddAnswer::WelcomeQueued,
                ReaddOutcome::AlreadyWaiting => ReaddAnswer::AlreadyWaiting,
                ReaddOutcome::LimitReached => ReaddAnswer::LimitReached,
            },
        },
        Event::Connection(state) => CoreEvent::Connection {
            status: match state {
                ConnectionState::Connecting => ConnectionStatus::Connecting,
                ConnectionState::Connected => ConnectionStatus::Connected,
                _ => ConnectionStatus::Disconnected,
            },
        },
        Event::PresenceChanged { user: u } => CoreEvent::PresenceChanged {
            user: u.as_ref().map(user),
        },
        Event::GamesOffRemoved { chat, user: u } => CoreEvent::GamesOffRemoved {
            chat_id: chat.0,
            user: user(&u),
        },
        _ => CoreEvent::Other,
    }
}

/// A known flag as the app's tri-state (manual-presence).
pub(crate) fn presence(p: Presence) -> PresenceStatus {
    match p {
        Presence::Online => PresenceStatus::Online,
        Presence::Offline => PresenceStatus::Offline,
    }
}

/// An optional flag as the app's tri-state: `None` becomes `Unknown` (no dot).
pub(crate) fn presence_opt(p: Option<Presence>) -> PresenceStatus {
    p.map_or(PresenceStatus::Unknown, presence)
}

/// A core error as the app's error kind and message.
pub fn error(error: ClientError) -> CoreError {
    use CoreErrorKind as K;
    let kind = match &error {
        ClientError::KeyStore(_) => K::KeyStore,
        ClientError::Store(_) => K::Storage,
        ClientError::Net(NetError::ServerIdentity) => K::ServerIdentity,
        // wire-transport: Minimum app version is enforced (app-ui: Update nudge).
        ClientError::Net(net) if net.update_required().is_some() => K::UpdateRequired,
        // An expired invite gets a distinct kind so the app can explain it
        // (app-ui: Invite expiry is surfaced).
        ClientError::InviteExpired => K::InviteExpired,
        ClientError::Net(NetError::Rpc(_)) => K::Refused,
        ClientError::Net(_) => K::Network,
        ClientError::Payload(_) => K::InvalidPayload,
        ClientError::NotRegistered => K::NotRegistered,
        ClientError::AlreadyRegistered => K::AlreadyRegistered,
        ClientError::Offline => K::Offline,
        ClientError::NotAdmin => K::NotAdmin,
        ClientError::NotIdentityDevice => K::NotIdentityDevice,
        ClientError::NoLinkRequest => K::NoLinkRequest,
        ClientError::ServerMismatch(_) => K::ServerMismatch,
        ClientError::NoGroup => K::NoGroup,
        ClientError::AlreadyInGroup => K::AlreadyInGroup,
        ClientError::Stalled(_) => K::Stalled,
        ClientError::IdentityKeyChanged(_) => K::IdentityKeyChanged,
        ClientError::Certificate(_) => K::Certificate,
        ClientError::UnknownUser(_) => K::UnknownUser,
        ClientError::NoKeyPackages(_) => K::NoKeyPackages,
        ClientError::TooLarge => K::TooLarge,
        ClientError::TooLong => K::TooLong,
        ClientError::InvalidMention => K::InvalidMention,
        ClientError::NoSuchMessage => K::NoSuchMessage,
        ClientError::InvalidPetName => K::InvalidPetName,
        ClientError::PetAlive => K::PetAlive,
        ClientError::Rejected(_) => K::Rejected,
        ClientError::MemberAppTooOld => K::MemberAppTooOld,
        ClientError::AppsTooOld(_) => K::AppsTooOld,
        ClientError::NotProven(_) => K::NotProven,
        ClientError::InviteOnAnotherDevice => K::InviteOnAnotherDevice,
        ClientError::NoBadge | ClientError::NoComparison => K::NotYet,
        ClientError::LastAdmin => K::LastAdmin,
        ClientError::NotYet => K::NotYet,
        ClientError::NoSuchChat => K::NoSuchChat,
        ClientError::ChatClosed => K::ChatClosed,
        ClientError::DmsUnavailable => K::DmsUnavailable,
        ClientError::GroupsUnavailable => K::GroupsUnavailable,
        ClientError::ChannelsUnavailable => K::ChannelsUnavailable,
        ClientError::InvalidCardLink => K::InvalidCardLink,
        ClientError::InvalidChannelName => K::InvalidChannelName,
        ClientError::ChannelExists => K::ChannelExists,
        ClientError::TooManyChannels => K::TooManyChannels,
        ClientError::MediaExpired => K::MediaExpired,
        ClientError::MediaNotOnDevice => K::MediaNotOnDevice,
        ClientError::StickerLibraryFull => K::StickerLibraryFull,
        // A missing saved sticker is "no such thing by id", like a missing
        // message; the app only ever acts on ids it just listed.
        ClientError::NoSuchSticker => K::NoSuchMessage,
        ClientError::VideoTooLong => K::VideoTooLong,
        ClientError::VideoTooLarge => K::VideoTooLarge,
        ClientError::NotAVideo => K::NotAVideo,
        ClientError::Media(client::media::MediaError::Image(image)) => match image {
            client::media::ImageError::TooLarge => K::ImageTooLarge,
            _ => K::ImageUnsupported,
        },
        ClientError::Media(client::media::MediaError::Audio(audio)) => match audio {
            client::media::AudioError::TooLong | client::media::AudioError::TooLarge => {
                K::AudioTooLong
            }
            _ => K::AudioUnsupported,
        },
        // account-deletion: The admin cannot self-delete through the RPC. The
        // app greys the action out for the admin, so this is only a backstop.
        ClientError::AdminCannotDelete => K::Refused,
        ClientError::GamesOff => K::GamesOff,
        ClientError::UserGamesOff(_) => K::UserGamesOff,
        ClientError::GameGroupAdmin(_) => K::GameGroupAdmin,
        ClientError::ServiceAccount(_) => K::ServiceAccount,
        ClientError::BadDeviceName => K::InvalidDeviceName,
        ClientError::NotOwnDevice => K::NotOwnDevice,
        _ => K::Internal,
    };
    CoreError::new(kind, error.to_string())
}

/// One saved sticker to the app (sticker-library: Saved sticker library).
pub(crate) fn saved_sticker(s: client::store::SavedSticker) -> crate::api::types::SavedStickerView {
    let added_at_ms = s
        .created_at
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    crate::api::types::SavedStickerView {
        id: s.id,
        width: s.width,
        height: s.height,
        thumbhash: s.thumbhash,
        added_at_ms,
    }
}

pub(crate) fn pet_species(species: crate::api::types::PetSpecies) -> client::pet::PetSpecies {
    use crate::api::types::PetSpecies as B;
    use client::pet::PetSpecies as C;
    match species {
        B::Raccoon => C::Raccoon,
        B::Axolotl => C::Axolotl,
        B::Canary => C::Canary,
    }
}

fn pet_species_to_bridge(species: client::pet::PetSpecies) -> crate::api::types::PetSpecies {
    use crate::api::types::PetSpecies as B;
    use client::pet::PetSpecies as C;
    match species {
        C::Raccoon => B::Raccoon,
        C::Axolotl => B::Axolotl,
        C::Canary => B::Canary,
    }
}

fn pet_animation_to_bridge(
    animation: client::pet::PetAnimation,
) -> crate::api::types::PetAnimation {
    use crate::api::types::PetAnimation as B;
    use client::pet::PetAnimation as C;
    match animation {
        C::Idle => B::Idle,
        C::Happy => B::Happy,
        C::Hungry => B::Hungry,
        C::Weak => B::Weak,
        C::Critical => B::Critical,
        C::Overfed => B::Overfed,
        C::Sleeping => B::Sleeping,
    }
}

/// Another member's pet for the app.
pub(crate) fn member_pet(pet: client::MemberPet) -> crate::api::types::MemberPetView {
    use crate::api::types::PetBand as B;
    use client::pet::PetBand as C;
    crate::api::types::MemberPetView {
        species: pet_species_to_bridge(pet.species),
        name: pet.name,
        band: pet.band.map(|band| match band {
            C::Healthy => B::Healthy,
            C::Hungry => B::Hungry,
            C::Weak => B::Weak,
            C::Overfed => B::Overfed,
            C::Dead => B::Dead,
        }),
    }
}

/// The core's derived pet state for the app.
pub(crate) fn pet_view(state: client::pet::PetState) -> crate::api::types::PetView {
    use crate::api::types::{PetDeathCause, PetStatus, PetView};
    use client::pet::{DeathCause, PetState};
    match state {
        PetState::None => PetView {
            status: PetStatus::None,
            species: None,
            name: None,
            animation: None,
            fullness: 0.0,
            death_cause: None,
        },
        PetState::Alive {
            species,
            name,
            animation,
            fullness,
        } => PetView {
            status: PetStatus::Alive,
            species: Some(pet_species_to_bridge(species)),
            name: Some(name),
            animation: Some(pet_animation_to_bridge(animation)),
            fullness,
            death_cause: None,
        },
        PetState::Dead {
            species,
            name,
            cause,
        } => PetView {
            status: PetStatus::Dead,
            species: Some(pet_species_to_bridge(species)),
            name: Some(name),
            animation: None,
            fullness: 0.0,
            death_cause: Some(match cause {
                DeathCause::Hunger => PetDeathCause::Hunger,
                DeathCause::Overfeeding => PetDeathCause::Overfeeding,
            }),
        },
    }
}

pub(crate) fn pet_animation(
    animation: crate::api::types::PetAnimation,
) -> client::pet::PetAnimation {
    use crate::api::types::PetAnimation as B;
    use client::pet::PetAnimation as C;
    match animation {
        B::Idle => C::Idle,
        B::Happy => C::Happy,
        B::Hungry => C::Hungry,
        B::Weak => C::Weak,
        B::Critical => C::Critical,
        B::Overfed => C::Overfed,
        B::Sleeping => C::Sleeping,
    }
}

pub(crate) fn pet_sprite(sprite: client::pet::PetSprite) -> crate::api::types::PetSprite {
    crate::api::types::PetSprite {
        size: sprite.size,
        palette: sprite.palette,
        frames: sprite.frames,
        frame_ms: sprite.frame_ms,
    }
}

/// The core's game push setting as the bridge's.
pub(crate) fn game_push_setting(
    setting: client::GamePushSetting,
) -> crate::api::types::GamePushSetting {
    match setting {
        client::GamePushSetting::MyTurn => crate::api::types::GamePushSetting::MyTurn,
        client::GamePushSetting::EveryMove => crate::api::types::GamePushSetting::EveryMove,
    }
}

/// The bridge's game push setting as the core's.
pub(crate) fn to_game_push_setting(
    setting: crate::api::types::GamePushSetting,
) -> client::GamePushSetting {
    match setting {
        crate::api::types::GamePushSetting::MyTurn => client::GamePushSetting::MyTurn,
        crate::api::types::GamePushSetting::EveryMove => client::GamePushSetting::EveryMove,
    }
}

/// An opened game push as the bridge's view.
pub(crate) fn game_push_view(
    view: &client::game_push::GamePushView,
) -> crate::api::types::GamePushView {
    use client::game_push::GamePushKind as Kind;
    crate::api::types::GamePushView {
        kind: match view.kind {
            Kind::YourTurn => crate::api::types::GamePushKind::YourTurn,
            Kind::Move => crate::api::types::GamePushKind::Move,
            Kind::GameOver => crate::api::types::GamePushKind::GameOver,
        },
        group_id: view.group_id.clone(),
        room_name: view.room_name.clone(),
        game_id: view.game_id.clone(),
        text: view.text(),
    }
}

/// A chat's game setup state for the app.
pub fn game_setup(setup: client::GameSetup) -> crate::api::types::GameSetupView {
    use crate::api::types::GameSetupView as V;
    match setup {
        client::GameSetup::None => V::None,
        client::GameSetup::SettingUp => V::SettingUp,
        client::GameSetup::Failed => V::Failed,
    }
}
