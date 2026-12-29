//! The parts of obs-websocket v5's JSON protocol this app uses
//! (obs-websocket `docs/generated/protocol.md`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const RPC_VERSION: u32 = 1;

/// Message op codes.
pub const OP_HELLO: u8 = 0;
pub const OP_IDENTIFY: u8 = 1;
pub const OP_IDENTIFIED: u8 = 2;
pub const OP_REQUEST: u8 = 6;
pub const OP_REQUEST_RESPONSE: u8 = 7;

/// Close code OBS sends when the password is missing or wrong.
pub const CLOSE_AUTHENTICATION_FAILED: u16 = 4009;

/// Request status codes the app reacts to.
pub const STATUS_OUTPUT_RUNNING: u16 = 500;
pub const STATUS_OUTPUT_NOT_RUNNING: u16 = 501;

/// Every message: an op code and its data.
#[derive(Debug, Serialize, Deserialize)]
pub struct Envelope<T> {
    pub op: u8,
    pub d: T,
}

#[derive(Debug, Deserialize)]
pub struct Hello {
    /// Present only when OBS asks for a password.
    pub authentication: Option<Challenge>,
}

#[derive(Debug, Deserialize)]
pub struct Challenge {
    pub challenge: String,
    pub salt: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Identify {
    pub rpc_version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authentication: Option<String>,
    /// 0: no events; the app only sends requests.
    pub event_subscriptions: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Request<'a> {
    pub request_type: &'a str,
    pub request_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_data: Option<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestResponse {
    pub request_id: String,
    pub request_status: RequestStatus,
    pub response_data: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct RequestStatus {
    pub result: bool,
    pub code: u16,
    pub comment: Option<String>,
}

/// Only the op code, to tell messages apart before reading their data.
#[derive(Debug, Deserialize)]
pub struct OpOnly {
    pub op: u8,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneList {
    pub scenes: Vec<SceneEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneEntry {
    pub scene_name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputPath {
    pub output_path: String,
}
