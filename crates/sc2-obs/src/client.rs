//! One connection to OBS: connect and identify, then one request at a time, each waiting for its
//! answer. Blocking, with timeouts, so it belongs on its own thread.

use crate::ObsError;
use crate::ObsResult;
use crate::auth::authentication_string;
use crate::protocol::{
    CLOSE_AUTHENTICATION_FAILED, Envelope, Hello, Identify, OP_HELLO, OP_IDENTIFIED, OP_IDENTIFY,
    OP_REQUEST, OP_REQUEST_RESPONSE, OpOnly, OutputPath, RPC_VERSION, Request, RequestResponse,
    SceneList,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::fmt;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;
use tungstenite::protocol::CloseFrame;
use tungstenite::{Message, WebSocket};

/// OBS on this or another PC answers within milliseconds; a long wait means it's gone.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, PartialEq, Eq)]
pub struct ObsEndpoint {
    pub host: String,
    pub port: u16,
    /// Empty when OBS asks for none.
    pub password: String,
}

/// Leaves the password out, should an endpoint ever be logged.
impl fmt::Debug for ObsEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ObsEndpoint")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("has_password", &!self.password.is_empty())
            .finish()
    }
}

impl ObsEndpoint {
    fn url(&self) -> String {
        // An IPv6 address needs brackets in a URL.
        if self.host.contains(':') {
            format!("ws://[{}]:{}", self.host, self.port)
        } else {
            format!("ws://{}:{}", self.host, self.port)
        }
    }
}

pub struct ObsClient {
    socket: WebSocket<TcpStream>,
    next_request_id: u64,
}

impl ObsClient {
    /// Connects and logs in. Fails with `PasswordNeeded` / `WrongPassword` when OBS turns it away.
    pub fn connect(endpoint: &ObsEndpoint) -> ObsResult<Self> {
        let stream = open_stream(endpoint)?;
        let (socket, _) = tungstenite::client(endpoint.url(), stream)
            .map_err(|error| ObsError::Unreachable(error.to_string()))?;
        let mut client = Self {
            socket,
            next_request_id: 0,
        };
        client.identify(&endpoint.password)?;
        Ok(client)
    }

    /// The scene names, in the order OBS lists them.
    pub fn scene_names(&mut self) -> ObsResult<Vec<String>> {
        let list: SceneList = self.request_data("GetSceneList", None)?;
        Ok(list
            .scenes
            .into_iter()
            .map(|scene| scene.scene_name)
            .collect())
    }

    pub fn set_program_scene(&mut self, scene_name: &str) -> ObsResult<()> {
        let data = json!({ "sceneName": scene_name });
        self.request("SetCurrentProgramScene", Some(data)).map(drop)
    }

    pub fn start_recording(&mut self) -> ObsResult<()> {
        self.request("StartRecord", None).map(drop)
    }

    /// Returns the saved file's path.
    pub fn stop_recording(&mut self) -> ObsResult<String> {
        let saved: OutputPath = self.request_data("StopRecord", None)?;
        Ok(saved.output_path)
    }

    fn identify(&mut self, password: &str) -> ObsResult<()> {
        let hello: Envelope<Hello> = self.receive(OP_HELLO)?;
        let authentication = match hello.d.authentication {
            None => None,
            Some(_) if password.is_empty() => return Err(ObsError::PasswordNeeded),
            Some(challenge) => Some(authentication_string(
                password,
                &challenge.salt,
                &challenge.challenge,
            )),
        };
        let identify = Identify {
            rpc_version: RPC_VERSION,
            authentication,
            event_subscriptions: 0,
        };
        self.send(OP_IDENTIFY, &identify)?;
        let _: Envelope<Value> = self.receive(OP_IDENTIFIED)?;
        Ok(())
    }

    fn request_data<T: DeserializeOwned>(
        &mut self,
        request_type: &str,
        data: Option<Value>,
    ) -> ObsResult<T> {
        let answer = self.request(request_type, data)?;
        serde_json::from_value(answer.unwrap_or(Value::Null)).map_err(|error| {
            ObsError::ConnectionLost(format!("unexpected answer to {request_type}: {error}"))
        })
    }

    fn request(&mut self, request_type: &str, data: Option<Value>) -> ObsResult<Option<Value>> {
        self.next_request_id += 1;
        let request_id = self.next_request_id.to_string();
        let request = Request {
            request_type,
            request_id: request_id.clone(),
            request_data: data,
        };
        self.send(OP_REQUEST, &request)?;
        loop {
            let answer: Envelope<RequestResponse> = self.receive(OP_REQUEST_RESPONSE)?;
            if answer.d.request_id != request_id {
                continue;
            }
            let status = answer.d.request_status;
            if !status.result {
                return Err(ObsError::Refused {
                    request: request_type.to_owned(),
                    code: status.code,
                    comment: status.comment,
                });
            }
            return Ok(answer.d.response_data);
        }
    }

    fn send(&mut self, op: u8, data: &impl Serialize) -> ObsResult<()> {
        let text = serde_json::to_string(&Envelope { op, d: data })
            .map_err(|error| ObsError::ConnectionLost(error.to_string()))?;
        self.socket
            .send(Message::text(text))
            .map_err(|error| ObsError::ConnectionLost(error.to_string()))
    }

    /// The next message with this op code; others (e.g. events) are skipped.
    fn receive<T: DeserializeOwned>(&mut self, op: u8) -> ObsResult<Envelope<T>> {
        loop {
            let message = self
                .socket
                .read()
                .map_err(|error| ObsError::ConnectionLost(error.to_string()))?;
            let text = match message {
                Message::Text(text) => text,
                Message::Close(frame) => return Err(closed(frame.as_ref())),
                _ => continue,
            };
            let unexpected = |error: serde_json::Error| {
                ObsError::ConnectionLost(format!("unexpected message: {error}"))
            };
            let header: OpOnly = serde_json::from_str(&text).map_err(unexpected)?;
            if header.op == op {
                return serde_json::from_str(&text).map_err(unexpected);
            }
        }
    }
}

impl Drop for ObsClient {
    fn drop(&mut self) {
        // Best effort: OBS drops a vanished client on its own as well.
        let _ = self.socket.close(None);
        let _ = self.socket.flush();
    }
}

fn open_stream(endpoint: &ObsEndpoint) -> ObsResult<TcpStream> {
    let unreachable = |error: std::io::Error| ObsError::Unreachable(error.to_string());
    let address = (endpoint.host.as_str(), endpoint.port)
        .to_socket_addrs()
        .map_err(unreachable)?
        .next()
        .ok_or_else(|| ObsError::Unreachable(format!("no address for {}", endpoint.host)))?;
    let stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).map_err(unreachable)?;
    stream
        .set_read_timeout(Some(ANSWER_TIMEOUT))
        .and_then(|()| stream.set_write_timeout(Some(ANSWER_TIMEOUT)))
        .and_then(|()| stream.set_nodelay(true))
        .map_err(unreachable)?;
    Ok(stream)
}

fn closed(frame: Option<&CloseFrame>) -> ObsError {
    match frame {
        Some(frame) if u16::from(frame.code) == CLOSE_AUTHENTICATION_FAILED => {
            ObsError::WrongPassword
        }
        Some(frame) if !frame.reason.is_empty() => {
            ObsError::ConnectionLost(format!("OBS closed it: {}", frame.reason))
        }
        _ => ObsError::ConnectionLost("OBS closed it".to_owned()),
    }
}
