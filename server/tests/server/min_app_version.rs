//! wire-transport: Minimum app version is enforced. With `[app] min_version`
//! set, the server refuses every request of an app below it, except what an
//! old app needs to learn it must update, and never the referee.

use tonic::Code;

use crate::support::clients::{TestDevice, TestUser, new_key};
use crate::support::harness::{Conn, TestServer, authed};
use crate::support::messaging::Stream;
use crate::support::{
    Check, bootstrap_admin, pb, referee_account_config, register, register_service,
};
use protocol::wire_transport::PROTOCOL_VERSION;
use protocol::wire_transport::app_version::MIN_APP_VERSION_METADATA_KEY;

const MIN: &str = "1.15.0";

fn min_config() -> String {
    format!("[app]\nmin_version = \"{MIN}\"\n")
}

/// Whether `result` is the update-required refusal naming [`MIN`].
fn is_update_required<T>(result: Result<T, tonic::Status>) -> bool {
    match result {
        Ok(_) => false,
        Err(status) => {
            status.code() == Code::FailedPrecondition
                && status
                    .metadata()
                    .get(MIN_APP_VERSION_METADATA_KEY)
                    .and_then(|value| value.to_str().ok())
                    == Some(MIN)
        }
    }
}

async fn get_self(conn: &Conn, device: &TestDevice) -> Result<(), tonic::Status> {
    conn.devices()
        .get_self(authed(device.token(), pb::GetSelfRequest {}))
        .await
        .map(|_| ())
}

async fn open_stream(conn: &Conn, device: &TestDevice) -> Result<(), tonic::Status> {
    let hello = pb::ClientFrame {
        frame: Some(pb::client_frame::Frame::Hello(pb::Hello {
            protocol_version: PROTOCOL_VERSION,
        })),
    };
    Stream::open_with(conn, device.token(), Some(hello))
        .await
        .map(|_| ())
}

// spec: wire-transport/minimum-app-version-is-enforced
// spec: wire-transport/protocol-version-negotiation
#[tokio::test]
async fn an_old_app_is_refused_everywhere_but_server_info() {
    let server = TestServer::start_with_config(&min_config()).await;
    let app = server.connect_as_app("1.15.0+25").await;
    let (_, mut admin) = bootstrap_admin(&server, &app).await;
    get_self(&app, &admin)
        .await
        .check("a current app is served");
    open_stream(&app, &admin).await.check("its stream opens");

    for old in [
        server.connect().await,
        server.connect_as_app("1.14.9").await,
    ] {
        let info = old
            .devices()
            .get_server_info(pb::GetServerInfoRequest {})
            .await
            .check("GetServerInfo stays readable")
            .into_inner()
            .server_info
            .check("server_info");
        assert_eq!(info.min_app_version, MIN);
        old.devices()
            .get_challenge(pb::GetChallengeRequest {})
            .await
            .check("GetChallenge stays open");
        assert!(is_update_required(
            admin.try_authenticate_with(&old, &old.exporter).await
        ));
        assert!(is_update_required(get_self(&old, &admin).await));
        assert!(is_update_required(open_stream(&old, &admin).await));
        let bob = TestUser::new("bob");
        assert!(is_update_required(
            register(&old, "any-code", &bob, &bob.new_device()).await
        ));
    }
    admin.authenticate(&app).await;
}

// spec: wire-transport/minimum-app-version-is-enforced
#[tokio::test]
async fn a_stream_resume_after_the_minimum_rises_is_refused() {
    let mut server = TestServer::start().await;
    let old = server.connect().await;
    let (_, admin) = bootstrap_admin(&server, &old).await;
    open_stream(&old, &admin).await.check("no minimum: served");

    server
        .restart_with_config(&min_config())
        .await
        .check("restart with a minimum");
    let old = server.connect().await;
    assert!(is_update_required(open_stream(&old, &admin).await));
    let app = server.connect_as_app(MIN).await;
    open_stream(&app, &admin)
        .await
        .check("the same token from a current app");
}

// spec: wire-transport/minimum-app-version-is-enforced
#[tokio::test]
async fn the_referee_is_not_an_app() {
    let identity = new_key();
    let server = TestServer::start_with_config(&format!(
        "{}\n{}",
        referee_account_config("referee", &identity),
        min_config()
    ))
    .await;
    let conn = server.connect().await;
    let mut referee = TestDevice::new("referee", &identity);
    register_service(&conn, &identity, &referee)
        .await
        .check("RegisterService");
    referee.authenticate(&conn).await;
    referee.upload_game_key_packages(&conn, 2).await;
    open_stream(&conn, &referee)
        .await
        .check("the referee's stream");
}
