//! Against the fake OBS, so the handshake, login and requests run over a real socket.

use super::*;
use crate::fake::{FAKE_RECORDING, FAKE_SCENES, FakeObs};
use std::net::TcpListener;

#[test]
fn lists_and_switches_scenes_without_a_password() {
    let obs = FakeObs::start(None);
    let mut client = ObsClient::connect(&obs.endpoint("")).expect("connects");
    assert_eq!(client.scene_names().unwrap(), FAKE_SCENES);
    client.set_program_scene("Game").unwrap();
    drop(client);
    let requests = obs.requests();
    assert_eq!(requests[1]["requestType"], "SetCurrentProgramScene");
    assert_eq!(requests[1]["requestData"]["sceneName"], "Game");
    assert_ne!(requests[0]["requestId"], requests[1]["requestId"]);
}

#[test]
fn logs_in_with_the_right_password() {
    let obs = FakeObs::start(Some("hunter2"));
    obs.set_recording(true);
    let mut client = ObsClient::connect(&obs.endpoint("hunter2")).expect("connects");
    assert_eq!(client.stop_recording().unwrap(), FAKE_RECORDING);
}

#[test]
fn a_wrong_or_missing_password_is_told_apart() {
    let obs = FakeObs::start(Some("hunter2"));
    assert_eq!(
        ObsClient::connect(&obs.endpoint("wrong")).err(),
        Some(ObsError::WrongPassword)
    );
    let obs = FakeObs::start(Some("hunter2"));
    assert_eq!(
        ObsClient::connect(&obs.endpoint("")).err(),
        Some(ObsError::PasswordNeeded)
    );
}

#[test]
fn a_refused_request_keeps_the_connection() {
    let obs = FakeObs::start(None);
    let mut client = ObsClient::connect(&obs.endpoint("")).expect("connects");
    let error = client.set_program_scene("Missing").unwrap_err();
    assert!(!error.is_fatal());
    assert!(error.to_string().contains("nope"), "{error}");
    obs.set_recording(true);
    let running = client.start_recording().unwrap_err();
    assert!(running.is_refusal(STATUS_OUTPUT_RUNNING));
    assert_eq!(client.scene_names().unwrap(), FAKE_SCENES);
}

#[test]
fn nothing_listening_is_unreachable() {
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").expect("binds");
        listener.local_addr().expect("address").port()
    };
    let endpoint = ObsEndpoint {
        host: "127.0.0.1".to_owned(),
        port,
        password: String::new(),
    };
    let error = ObsClient::connect(&endpoint).err().expect("fails");
    assert!(matches!(error, ObsError::Unreachable(_)), "{error:?}");
    assert!(error.is_fatal());
}
