//! A fake OBS for tests (here and, with the `fake` feature, in the app): a websocket server on a
//! free local port that speaks just enough of obs-websocket v5. It lists two scenes, switches to
//! them, and records like OBS: starting while recording or stopping while not is refused.

use crate::{ObsEndpoint, authentication_string};
use serde_json::{Value, json};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use tungstenite::protocol::CloseFrame;
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::{Message, WebSocket};

pub const FAKE_SCENES: [&str; 2] = ["Menus", "Game"];
/// Where every stopped recording "went".
pub const FAKE_RECORDING: &str = "/videos/game.mkv";
const SALT: &str = "salt";
const CHALLENGE: &str = "challenge";

#[derive(Debug, Default)]
struct FakeState {
    /// Every request's data, in order, over all connections.
    requests: Vec<Value>,
    is_recording: bool,
}

pub struct FakeObs {
    port: u16,
    state: Arc<Mutex<FakeState>>,
}

impl FakeObs {
    /// `password`: what it asks for, if anything. Serves one connection after another.
    pub fn start(password: Option<&'static str>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("binds");
        let port = listener.local_addr().expect("address").port();
        let state = Arc::new(Mutex::new(FakeState::default()));
        let shared = Arc::clone(&state);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                if let Ok(mut socket) = tungstenite::accept(stream) {
                    serve(&mut socket, password, &shared);
                }
            }
        });
        Self { port, state }
    }

    pub fn endpoint(&self, password: &str) -> ObsEndpoint {
        ObsEndpoint {
            host: "127.0.0.1".to_owned(),
            port: self.port,
            password: password.to_owned(),
        }
    }

    pub fn requests(&self) -> Vec<Value> {
        self.state.lock().expect("fake OBS state").requests.clone()
    }

    /// The request types received, in order.
    pub fn request_types(&self) -> Vec<String> {
        self.requests()
            .iter()
            .map(|request| {
                request["requestType"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect()
    }

    pub fn is_recording(&self) -> bool {
        self.state.lock().expect("fake OBS state").is_recording
    }

    /// As if the streamer started or stopped recording by hand.
    pub fn set_recording(&self, is_recording: bool) {
        self.state.lock().expect("fake OBS state").is_recording = is_recording;
    }
}

fn serve(socket: &mut WebSocket<TcpStream>, password: Option<&str>, state: &Mutex<FakeState>) {
    let hello = match password {
        Some(_) => json!({"op": 0, "d": {"rpcVersion": 1,
            "authentication": {"challenge": CHALLENGE, "salt": SALT}}}),
        None => json!({"op": 0, "d": {"rpcVersion": 1}}),
    };
    send(socket, &hello);
    let Some(identify) = read(socket) else {
        return;
    };
    let expected = password.map(|password| authentication_string(password, SALT, CHALLENGE));
    if identify["d"]["authentication"].as_str().map(str::to_owned) != expected {
        let frame = CloseFrame {
            code: CloseCode::from(4009),
            reason: "Authentication failed.".into(),
        };
        let _ = socket.close(Some(frame));
        let _ = socket.flush();
        return;
    }
    send(socket, &json!({"op": 2, "d": {"negotiatedRpcVersion": 1}}));
    while let Some(request) = read(socket) {
        let reply = {
            let mut state = state.lock().expect("fake OBS state");
            state.requests.push(request["d"].clone());
            answer(&request["d"], &mut state)
        };
        // An event first, which the client must skip.
        send(socket, &json!({"op": 5, "d": {"eventType": "Noise"}}));
        send(socket, &reply);
    }
}

fn answer(request: &Value, state: &mut FakeState) -> Value {
    let id = request["requestId"].clone();
    let kind = request["requestType"].as_str().unwrap_or_default();
    let scene = request["requestData"]["sceneName"].as_str();
    let (ok, code, data) = match kind {
        "GetSceneList" => (
            true,
            100,
            json!({"scenes": FAKE_SCENES.map(|name| json!({"sceneName": name}))}),
        ),
        "SetCurrentProgramScene" if scene.is_some_and(|name| FAKE_SCENES.contains(&name)) => {
            (true, 100, Value::Null)
        }
        "StartRecord" if state.is_recording => (false, 500, Value::Null),
        "StartRecord" => {
            state.is_recording = true;
            (true, 100, Value::Null)
        }
        "StopRecord" if !state.is_recording => (false, 501, Value::Null),
        "StopRecord" => {
            state.is_recording = false;
            (true, 100, json!({"outputPath": FAKE_RECORDING}))
        }
        _ => (false, 600, Value::Null),
    };
    json!({"op": 7, "d": {"requestType": kind, "requestId": id,
        "requestStatus": {"result": ok, "code": code, "comment": (!ok).then_some("nope")},
        "responseData": data}})
}

fn send(socket: &mut WebSocket<TcpStream>, value: &Value) {
    socket
        .send(Message::text(value.to_string()))
        .expect("fake OBS sends");
}

fn read(socket: &mut WebSocket<TcpStream>) -> Option<Value> {
    loop {
        match socket.read().ok()? {
            Message::Text(text) => return serde_json::from_str(&text).ok(),
            Message::Close(_) => return None,
            _ => {}
        }
    }
}
