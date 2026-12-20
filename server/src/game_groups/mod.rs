//! GameGroups service: a chat's hidden game group (hidden-game-groups, change
//! `service-class-referee`, owner decision O9). The server stores each game
//! group with the link to its parent chat, at most one open per parent, and
//! decides its commits by the parent's rule (`membership::decision`).

use protocol::hidden_game_groups::{CreateError, check_create};
use rusqlite::Transaction;
use tonic::{Request, Response, Status};

use crate::auth::{Caller, caller};
use crate::membership::group::{self, GroupKind, GroupState};
use crate::membership::{CreateGroupError, external_sender, readd};
use crate::pb;
use crate::pb::game_groups_server::{GameGroups, GameGroupsServer};
use crate::runtime::State;
use crate::store::StoreError;

/// The gRPC service.
pub fn service(state: &State) -> GameGroupsServer<GameGroupsService> {
    GameGroupsServer::new(GameGroupsService {
        state: state.clone(),
    })
}

/// Implements `vyajena.v1.GameGroups`.
pub struct GameGroupsService {
    state: State,
}

/// What `CreateGameGroup` found.
enum Created {
    New,
    Existing(Vec<u8>),
}

/// The kind `protocol` rules know `kind` as.
fn protocol_kind(kind: &GroupKind) -> protocol::group_membership::GroupKind {
    use protocol::group_membership::GroupKind as Kind;
    match kind {
        GroupKind::System => Kind::System,
        GroupKind::Named { .. } => Kind::Named,
        GroupKind::Dm { .. } => Kind::Dm,
        GroupKind::Channels => Kind::Channels,
        GroupKind::Game { .. } => Kind::Game,
    }
}

fn create(
    tx: &Transaction<'_>,
    caller: &Caller,
    server: &openmls::prelude::ExternalSender,
    request: &pb::CreateGameGroupRequest,
    now: std::time::SystemTime,
) -> Result<Result<Created, Status>, StoreError> {
    let parent_group_id = &request.parent_group_id;
    let Some(parent) = group::row(tx, parent_group_id)? else {
        return Ok(Err(Status::not_found("unknown parent chat")));
    };
    let member = readd::is_member(tx, &caller.device_id, parent_group_id)?;
    let admin = !caller.is_service && group::is_admin_of(tx, parent_group_id, &caller.user_id)?;
    match check_create(
        protocol_kind(&parent.kind),
        parent.kind.is_closed(),
        member,
        admin,
    ) {
        Ok(()) => {}
        Err(error @ CreateError::NotAllowed) => {
            return Ok(Err(Status::permission_denied(error.to_string())));
        }
        Err(error @ CreateError::BadParent) => {
            return Ok(Err(Status::failed_precondition(error.to_string())));
        }
    }
    if let Some(existing) = group::game_group_of(tx, parent_group_id)? {
        return Ok(Ok(Created::Existing(existing)));
    }
    match GroupState::create_game(tx, caller, parent_group_id, server, request, now) {
        Ok(_) => Ok(Ok(Created::New)),
        Err(CreateGroupError::Store(error)) => Err(error),
        Err(error) => Ok(Err(Status::from(error))),
    }
}

#[tonic::async_trait]
impl GameGroups for GameGroupsService {
    async fn create_game_group(
        &self,
        request: Request<pb::CreateGameGroupRequest>,
    ) -> Result<Response<pb::CreateGameGroupResponse>, Status> {
        let caller = caller(&request)?.clone();
        let request = request.into_inner();
        let server_id = self.state.config.server_id.clone();
        let server = external_sender(&server_id, &self.state.keys);
        let now = self.state.clock.now();
        let group_id = request.group_id.clone();
        let created = self
            .state
            .store
            .call(move |conn| {
                let tx = conn.transaction()?;
                let created = create(&tx, &caller, &server, &request, now)?;
                if matches!(created, Ok(Created::New)) {
                    tx.commit()?;
                }
                Ok(created)
            })
            .await??;
        match created {
            Created::New => {
                tracing::info!("created a hidden game group");
                Ok(Response::new(pb::CreateGameGroupResponse {
                    created: true,
                    group_id,
                }))
            }
            Created::Existing(group_id) => Ok(Response::new(pb::CreateGameGroupResponse {
                created: false,
                group_id,
            })),
        }
    }
}
