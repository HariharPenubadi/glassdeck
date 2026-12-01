use axum::{
    Router,
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    response::IntoResponse,
    routing::get,
};
use enigo::{
    Direction::{Click, Press, Release},
    Enigo, Key, Keyboard, Settings,
};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::{net::SocketAddr, sync::Arc, time::Duration};
use sysinfo::System;
use tokio::sync::broadcast;
use tower_http::cors::CorsLayer;

#[derive(Clone)]
struct AppState {
    tx: broadcast::Sender<String>,
}

#[derive(Serialize)]
struct TelemetryEvent {
    #[serde(rename = "type")]
    event_type: &'static str,
    host: String,
    os: &'static str,
    cpu_pct: f32,
    ram_used_gb: f32,
    ram_total_gb: f32,
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum ClientCommand {
    #[serde(rename = "action")]
    Action { id: String },
}

#[cfg(target_os = "macos")]
const PRIMARY_MOD: Key = Key::Meta;
#[cfg(not(target_os = "macos"))]
const PRIMARY_MOD: Key = Key::Control;

fn send_chord(enigo: &mut Enigo, mods: &[Key], key: Key) {
    for m in mods {
        let _ = enigo.key(*m, Press);
    }
    let _ = enigo.key(key, Click);
    for m in mods.iter().rev() {
        let _ = enigo.key(*m, Release);
    }
}

fn execute_action(action_id: &str) {
    let Ok(mut enigo) = Enigo::new(&Settings::default()) else {
        eprintln!("[agent] Failed to initialize Enigo (check Accessibility permissions on macOS)");
        return;
    };

    match action_id {
        // Media & System
        "media.play_pause" => { let _ = enigo.key(Key::MediaPlayPause, Click); }
        "media.next" => { let _ = enigo.key(Key::MediaNextTrack, Click); }
        "media.prev" => { let _ = enigo.key(Key::MediaPrevTrack, Click); }
        "media.vol_up" => { let _ = enigo.key(Key::VolumeUp, Click); }
        "media.vol_down" => { let _ = enigo.key(Key::VolumeDown, Click); }
        "media.mute" => { let _ = enigo.key(Key::VolumeMute, Click); }
        "sys.save" => send_chord(&mut enigo, &[PRIMARY_MOD], Key::Unicode('s')),
        "sys.copy" => send_chord(&mut enigo, &[PRIMARY_MOD], Key::Unicode('c')),
        "sys.paste" => send_chord(&mut enigo, &[PRIMARY_MOD], Key::Unicode('v')),
        "sys.undo" => send_chord(&mut enigo, &[PRIMARY_MOD], Key::Unicode('z')),

        // Godot 4 Controls
        "godot.play" => { let _ = enigo.key(Key::F5, Click); }
        "godot.play_scene" => { let _ = enigo.key(Key::F6, Click); }
        "godot.stop" => { let _ = enigo.key(Key::F8, Click); }
        "godot.reload" => send_chord(&mut enigo, &[PRIMARY_MOD, Key::Shift], Key::Unicode('r')),

        // DaVinci Resolve Free Controls
        "davinci.play_stop" => { let _ = enigo.key(Key::Space, Click); }
        "davinci.blade" => send_chord(&mut enigo, &[PRIMARY_MOD], Key::Unicode('b')),
        "davinci.mark_in" => { let _ = enigo.key(Key::Unicode('i'), Click); }
        "davinci.mark_out" => { let _ = enigo.key(Key::Unicode('o'), Click); }
        "davinci.dissolve" => send_chord(&mut enigo, &[PRIMARY_MOD], Key::Unicode('t')),
        "davinci.frame_prev" => { let _ = enigo.key(Key::LeftArrow, Click); }
        "davinci.frame_next" => { let _ = enigo.key(Key::RightArrow, Click); }
        "davinci.shuttle_rev" => { let _ = enigo.key(Key::Unicode('j'), Click); }
        "davinci.shuttle_stop" => { let _ = enigo.key(Key::Unicode('k'), Click); }
        "davinci.shuttle_fwd" => { let _ = enigo.key(Key::Unicode('l'), Click); }

        other => eprintln!("[agent] Unknown action ID: {other}"),
    }
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: Arc<AppState>) {
    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.tx.subscribe();

    let mut send_task = tokio::spawn(async move {
        while let Ok(payload) = rx.recv().await {
            if sender.send(Message::Text(payload.into())).await.is_err() {
                break;
            }
        }
    });

    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = receiver.next().await {
            if let Message::Text(text) = msg {
                if let Ok(ClientCommand::Action { id }) = serde_json::from_str(text.as_str()) {
                    println!("[agent] Executing action: {id}");
                    let _ = tokio::task::spawn_blocking(move || execute_action(&id)).await;
                }
            }
        }
    });

    tokio::select! {
        _ = &mut send_task => recv_task.abort(),
        _ = &mut recv_task => send_task.abort(),
    }
}

#[tokio::main]
async fn main() {
    let (tx, _) = broadcast::channel::<String>(32);
    let telemetry_tx = tx.clone();

    // Background telemetry broadcaster (1 Hz)
    tokio::spawn(async move {
        let mut sys = System::new_all().expect("Failed to initialize sysinfo");
        let host = System::host_name().unwrap_or_else(|_| "Workstation".to_string());
        let os = std::env::consts::OS;

        loop {
            sys.refresh_cpu_usage();
            sys.refresh_memory();

            let event = TelemetryEvent {
                event_type: "telemetry",
                host: host.clone(),
                os,
                cpu_pct: (sys.global_cpu_usage() * 10.0).round() / 10.0,
                ram_used_gb: ((sys.used_memory() as f64 / 1_073_741_824.0) * 10.0).round() as f32 / 10.0,
                ram_total_gb: ((sys.total_memory() as f64 / 1_073_741_824.0) * 10.0).round() as f32 / 10.0,
            };

            if let Ok(json) = serde_json::to_string(&event) {
                let _ = telemetry_tx.send(json);
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });

    let state = Arc::new(AppState { tx });
    let app = Router::new()
        .route("/ws", get(ws_handler))
        .layer(CorsLayer::permissive())
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], 8765));
    let lan_ip = local_ip_address::local_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string());

    println!("================================================");
    println!(" GlassDeck Agent LIVE ({})", std::env::consts::OS);
    println!(" Connect from iPhone: ws://{lan_ip}:8765/ws");
    println!("================================================");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Port 8765 is already in use");
    axum::serve(listener, app).await.unwrap();
}