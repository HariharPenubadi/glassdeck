use arboard::Clipboard;
use axum::{
    Router,
    extract::{
        Path, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use enigo::{
    Direction::{Click, Press, Release},
    Enigo, Key, Keyboard, Settings,
};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    net::SocketAddr,
    path::PathBuf,
    process::Command,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use sysinfo::{Disks, Networks, Pid, ProcessesToUpdate, System};
use tokio::sync::broadcast;
use tower_http::cors::CorsLayer;

#[derive(Clone)]
struct AppState {
    tx: broadcast::Sender<String>,
}

#[derive(Serialize, Clone)]
struct ProcessInfo {
    pid: u32,
    name: String,
    cpu_pct: f32,
    mem_mb: u64,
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
    disk_used_gb: f32,
    disk_total_gb: f32,
    net_rx_kbps: f32,
    net_tx_kbps: f32,
    uptime_secs: u64,
    top_procs: Vec<ProcessInfo>,
}

#[derive(Serialize)]
struct ClipboardEvent {
    #[serde(rename = "type")]
    event_type: &'static str,
    text: String,
}

#[derive(Serialize)]
struct ToastEvent {
    #[serde(rename = "type")]
    event_type: &'static str,
    message: String,
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum ClientCommand {
    #[serde(rename = "action")]
    Action { id: String },
    #[serde(rename = "launch")]
    Launch { target: String },
    #[serde(rename = "kill_process")]
    KillProcess { pid: u32 },
    #[serde(rename = "get_clipboard")]
    GetClipboard,
    #[serde(rename = "set_clipboard")]
    SetClipboard { text: String, paste: Option<bool> },
    #[serde(rename = "pack_prompt")]
    PackPrompt { preset: String, open_url: Option<String> },
    #[serde(rename = "save_note")]
    SaveNote { tag: String, text: String },
}

#[cfg(target_os = "macos")]
const PRIMARY_MOD: Key = Key::Meta;
#[cfg(not(target_os = "macos"))]
const PRIMARY_MOD: Key = Key::Control;

fn send_chord(enigo: &mut Enigo, mods: &[Key], key: Key) {
    for m in mods {
        let _ = enigo.key(*m, Press);
    }
    std::thread::sleep(Duration::from_millis(18));
    let _ = enigo.key(key, Click);
    std::thread::sleep(Duration::from_millis(12));
    for m in mods.iter().rev() {
        let _ = enigo.key(*m, Release);
    }
}

fn launch_target(target: &str) {
    #[cfg(target_os = "macos")]
    {
        match target {
            "godot" => { let _ = Command::new("open").args(["-a", "Godot"]).spawn(); }
            "davinci" => { let _ = Command::new("open").args(["-a", "DaVinci Resolve"]).spawn(); }
            "vscode" => { let _ = Command::new("open").args(["-a", "Visual Studio Code"]).spawn(); }
            "terminal" => { let _ = Command::new("open").args(["-a", "Terminal"]).spawn(); }
            "claude" => { let _ = Command::new("open").arg("https://claude.ai").spawn(); }
            "gemini" => { let _ = Command::new("open").arg("https://gemini.google.com").spawn(); }
            "youtube" => { let _ = Command::new("open").arg("https://youtube.com").spawn(); }
            "instagram" => { let _ = Command::new("open").arg("https://instagram.com").spawn(); }
            url if url.starts_with("http") => { let _ = Command::new("open").arg(url).spawn(); }
            _ => {}
        }
    }

    #[cfg(target_os = "windows")]
    {
        let cmd = match target {
            "godot" => "godot",
            "davinci" => "resolve",
            "vscode" => "code",
            "terminal" => "wt",
            "claude" => "https://claude.ai",
            "gemini" => "https://gemini.google.com",
            "youtube" => "https://youtube.com",
            "instagram" => "https://instagram.com",
            other if other.starts_with("http") => other,
            _ => return,
        };
        let _ = Command::new("cmd").args(["/C", "start", "", cmd]).spawn();
    }
}

fn execute_action(action_id: &str) {
    // Native OS power / utility actions first
    match action_id {
        "sys.lock" => {
            #[cfg(target_os = "macos")]
            {
                let _ = Command::new("osascript")
                    .args(["-e", "tell application \"System Events\" to keystroke \"q\" using {control down, command down}"])
                    .spawn();
            }
            #[cfg(target_os = "windows")]
            {
                let _ = Command::new("rundll32.exe").arg("user32.dll,LockWorkStation").spawn();
            }
            return;
        }
        "sys.sleep" => {
            #[cfg(target_os = "macos")]
            { let _ = Command::new("pmset").arg("sleepnow").spawn(); }
            #[cfg(target_os = "windows")]
            { let _ = Command::new("rundll32.exe").args(["powrprof.dll,SetSuspendState", "0,1,0"]).spawn(); }
            return;
        }
        "sys.screenshot" => {
            #[cfg(target_os = "macos")]
            {
                if let Ok(home) = std::env::var("HOME") {
                    let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                    let path = format!("{home}/Desktop/GlassDeck_{ts}.png");
                    let _ = Command::new("screencapture").args(["-x", &path]).spawn();
                }
                return;
            }
            #[cfg(target_os = "windows")]
            {
                if let Ok(mut enigo) = Enigo::new(&Settings::default()) {
                    send_chord(&mut enigo, &[Key::Meta, Key::Shift], Key::Unicode('s'));
                }
                return;
            }
        }
        _ => {}
    }

    let Ok(mut enigo) = Enigo::new(&Settings::default()) else {
        eprintln!("[agent] Failed to init Enigo (check macOS Accessibility permissions)");
        return;
    };

    match action_id {
        // Core Media & Edit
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
        "sys.redo" => send_chord(&mut enigo, &[PRIMARY_MOD, Key::Shift], Key::Unicode('z')),

        // Godot 4 — Native macOS vs Windows bindings!
        "godot.play" => {
            #[cfg(target_os = "macos")]
            send_chord(&mut enigo, &[Key::Meta], Key::Unicode('b'));
            #[cfg(not(target_os = "macos"))]
            let _ = enigo.key(Key::F5, Click);
        }
        "godot.play_scene" => {
            #[cfg(target_os = "macos")]
            send_chord(&mut enigo, &[Key::Meta], Key::Unicode('r'));
            #[cfg(not(target_os = "macos"))]
            let _ = enigo.key(Key::F6, Click);
        }
        "godot.pause" => {
            #[cfg(target_os = "macos")]
            send_chord(&mut enigo, &[Key::Meta, Key::Control], Key::Unicode('y'));
            #[cfg(not(target_os = "macos"))]
            let _ = enigo.key(Key::F7, Click);
        }
        "godot.stop" => {
            #[cfg(target_os = "macos")]
            send_chord(&mut enigo, &[Key::Meta], Key::Unicode('.'));
            #[cfg(not(target_os = "macos"))]
            let _ = enigo.key(Key::F8, Click);
        }
        "godot.view_2d" => {
            #[cfg(target_os = "macos")]
            send_chord(&mut enigo, &[Key::Alt], Key::Unicode('1'));
            #[cfg(not(target_os = "macos"))]
            send_chord(&mut enigo, &[Key::Control], Key::F1);
        }
        "godot.view_3d" => {
            #[cfg(target_os = "macos")]
            send_chord(&mut enigo, &[Key::Alt], Key::Unicode('2'));
            #[cfg(not(target_os = "macos"))]
            send_chord(&mut enigo, &[Key::Control], Key::F2);
        }
        "godot.view_script" => {
            #[cfg(target_os = "macos")]
            send_chord(&mut enigo, &[Key::Alt], Key::Unicode('3'));
            #[cfg(not(target_os = "macos"))]
            send_chord(&mut enigo, &[Key::Control], Key::F3);
        }
        "godot.save_all" => send_chord(&mut enigo, &[PRIMARY_MOD, Key::Shift, Key::Alt], Key::Unicode('s')),
        "godot.quick_open" => send_chord(&mut enigo, &[PRIMARY_MOD, Key::Shift], Key::Unicode('o')),
        "godot.focus" => {
            #[cfg(target_os = "macos")]
            send_chord(&mut enigo, &[Key::Meta, Key::Control], Key::Unicode('d'));
            #[cfg(not(target_os = "macos"))]
            send_chord(&mut enigo, &[Key::Control, Key::Shift], Key::F11);
        }

        // DaVinci Resolve Free Controls
        "davinci.play_stop" => { let _ = enigo.key(Key::Space, Click); }
        "davinci.blade" => send_chord(&mut enigo, &[PRIMARY_MOD], Key::Unicode('b')),
        "davinci.ripple_del" => send_chord(&mut enigo, &[Key::Shift], Key::Backspace),
        "davinci.mark_in" => { let _ = enigo.key(Key::Unicode('i'), Click); }
        "davinci.mark_out" => { let _ = enigo.key(Key::Unicode('o'), Click); }
        "davinci.marker" => { let _ = enigo.key(Key::Unicode('m'), Click); }
        "davinci.dissolve" => send_chord(&mut enigo, &[PRIMARY_MOD], Key::Unicode('t')),
        "davinci.zoom_in" => send_chord(&mut enigo, &[PRIMARY_MOD], Key::Unicode('=')),
        "davinci.zoom_out" => send_chord(&mut enigo, &[PRIMARY_MOD], Key::Unicode('-')),
        "davinci.frame_prev" => { let _ = enigo.key(Key::LeftArrow, Click); }
        "davinci.frame_next" => { let _ = enigo.key(Key::RightArrow, Click); }
        "davinci.shuttle_rev" => { let _ = enigo.key(Key::Unicode('j'), Click); }
        "davinci.shuttle_stop" => { let _ = enigo.key(Key::Unicode('k'), Click); }
        "davinci.shuttle_fwd" => { let _ = enigo.key(Key::Unicode('l'), Click); }

        other => eprintln!("[agent] Unknown action ID: {other}"),
    }
}

fn kill_pid(pid: u32) -> bool {
    if let Ok(mut sys) = System::new_all() {
        sys.refresh_processes(ProcessesToUpdate::All, true);
        if let Some(proc_ref) = sys.process(Pid::from_u32(pid)) {
            return proc_ref.kill();
        }
    }
    false
}

fn save_vault_note(tag: &str, text: &str) -> bool {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    let dir = PathBuf::from(home).join("GlassDeck");
    let _ = fs::create_dir_all(&dir);
    let file_path = dir.join("notes.md");

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(file_path) {
        return writeln!(f, "- **[{tag}]** (`{ts}`) {text}").is_ok();
    }
    false
}

fn pack_ai_prompt(preset: &str, open_url: Option<String>) -> String {
    let raw = Clipboard::new()
        .and_then(|mut c| c.get_text())
        .unwrap_or_default();

    let header = match preset {
        "godot_debug" => "You are a senior Godot 4 / GDScript engine architect. Diagnose the root cause in the snippet/error below and provide a clean, idiomatic fix:\n\n```gdscript\n",
        "code_review" => "Review this code for bugs, edge cases, performance bottlenecks, and cleaner architecture. Be direct and concrete:\n\n```\n",
        "moto_hook" => "Write 5 punchy, high-retention 2-second Instagram Reel hooks + 1 concise caption for a motorcycle creator video based on this clip note:\n\n",
        "startup_roast" => "Act as a YC partner. Pressure-test this startup idea—identify the fastest way to get paying users, the biggest fatal flaw, and an MVP scope I can ship in 2 weeks:\n\n",
        _ => "Analyze and improve the following:\n\n",
    };

    let footer = if preset == "godot_debug" || preset == "code_review" {
        "\n```"
    } else {
        ""
    };

    let packed = format!("{header}{raw}{footer}");
    if let Ok(mut cb) = Clipboard::new() {
        let _ = cb.set_text(packed.clone());
    }
    if let Some(url) = open_url {
        launch_target(&url);
    }
    packed
}

async fn webhook_action(Path(id): Path<String>) -> StatusCode {
    println!("[webhook] Executing action: {id}");
    let _ = tokio::task::spawn_blocking(move || execute_action(&id)).await;
    StatusCode::OK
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
    let (direct_tx, mut direct_rx) = tokio::sync::mpsc::channel::<String>(32);

    let mut send_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                Ok(payload) = rx.recv() => {
                    if sender.send(Message::Text(payload.into())).await.is_err() {
                        break;
                    }
                }
                Some(direct) = direct_rx.recv() => {
                    if sender.send(Message::Text(direct.into())).await.is_err() {
                        break;
                    }
                }
            }
        }
    });

    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = receiver.next().await {
            if let Message::Text(text) = msg {
                match serde_json::from_str::<ClientCommand>(text.as_str()) {
                    Ok(ClientCommand::Action { id }) => {
                        let _ = tokio::task::spawn_blocking(move || execute_action(&id)).await;
                    }
                    Ok(ClientCommand::Launch { target }) => {
                        let _ = tokio::task::spawn_blocking(move || launch_target(&target)).await;
                    }
                    Ok(ClientCommand::KillProcess { pid }) => {
                        let killed = tokio::task::spawn_blocking(move || kill_pid(pid))
                            .await
                            .unwrap_or(false);
                        let msg = if killed {
                            format!("Terminated PID {pid}")
                        } else {
                            format!("Could not kill PID {pid}")
                        };
                        if let Ok(json) = serde_json::to_string(&ToastEvent {
                            event_type: "toast",
                            message: msg,
                        }) {
                            let _ = direct_tx.send(json).await;
                        }
                    }
                    Ok(ClientCommand::GetClipboard) => {
                        let text = tokio::task::spawn_blocking(|| {
                            Clipboard::new().and_then(|mut c| c.get_text()).unwrap_or_default()
                        })
                        .await
                        .unwrap_or_default();
                        if let Ok(json) = serde_json::to_string(&ClipboardEvent {
                            event_type: "clipboard",
                            text,
                        }) {
                            let _ = direct_tx.send(json).await;
                        }
                    }
                    Ok(ClientCommand::SetClipboard { text, paste }) => {
                        let _ = tokio::task::spawn_blocking(move || {
                            if let Ok(mut cb) = Clipboard::new() {
                                let _ = cb.set_text(text);
                            }
                            if paste.unwrap_or(false) {
                                std::thread::sleep(Duration::from_millis(60));
                                execute_action("sys.paste");
                            }
                        })
                        .await;
                        if let Ok(json) = serde_json::to_string(&ToastEvent {
                            event_type: "toast",
                            message: "Clipboard synced".into(),
                        }) {
                            let _ = direct_tx.send(json).await;
                        }
                    }
                    Ok(ClientCommand::PackPrompt { preset, open_url }) => {
                        let packed = tokio::task::spawn_blocking(move || pack_ai_prompt(&preset, open_url))
                            .await
                            .unwrap_or_default();
                        if let Ok(json) = serde_json::to_string(&ClipboardEvent {
                            event_type: "clipboard",
                            text: packed,
                        }) {
                            let _ = direct_tx.send(json).await;
                        }
                        if let Ok(json) = serde_json::to_string(&ToastEvent {
                            event_type: "toast",
                            message: "Prompt packed to clipboard".into(),
                        }) {
                            let _ = direct_tx.send(json).await;
                        }
                    }
                    Ok(ClientCommand::SaveNote { tag, text }) => {
                        let ok = tokio::task::spawn_blocking(move || save_vault_note(&tag, &text))
                            .await
                            .unwrap_or(false);
                        let message = if ok {
                            "Saved to ~/GlassDeck/notes.md".into()
                        } else {
                            "Failed to write note".into()
                        };
                        if let Ok(json) = serde_json::to_string(&ToastEvent {
                            event_type: "toast",
                            message,
                        }) {
                            let _ = direct_tx.send(json).await;
                        }
                    }
                    Err(_) => {}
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

    tokio::spawn(async move {
        let mut sys = System::new_all().expect("Failed to initialize sysinfo");
        let mut disks = Disks::new_with_refreshed_list().ok();
        let mut networks = Networks::new_with_refreshed_list().ok();

        let raw_host = System::host_name().unwrap_or_else(|_| "Workstation".to_string());
        let host = raw_host
            .strip_suffix(".local")
            .unwrap_or(&raw_host)
            .to_string();
        let os = std::env::consts::OS;
        let mut tick: u64 = 0;

        loop {
            sys.refresh_cpu_usage();
            sys.refresh_memory();

            let (mut net_rx_kbps, mut net_tx_kbps) = (0.0f32, 0.0f32);
            if let Some(ref mut nets) = networks {
                nets.refresh(true);
                let rx_b: u64 = nets.iter().map(|(_, d)| d.received()).sum();
                let tx_b: u64 = nets.iter().map(|(_, d)| d.transmitted()).sum();
                net_rx_kbps = ((rx_b as f64 / 1024.0) * 10.0).round() as f32 / 10.0;
                net_tx_kbps = ((tx_b as f64 / 1024.0) * 10.0).round() as f32 / 10.0;
            }

            if tick % 5 == 0 {
                if let Some(ref mut d) = disks {
                    d.refresh(true);
                }
            }

            let (mut disk_used_gb, mut disk_total_gb) = (0.0f32, 0.0f32);
            if let Some(ref d) = disks {
                let primary = d
                    .iter()
                    .find(|dk| {
                        let mp = dk.mount_point().to_string_lossy();
                        mp == "/" || mp.starts_with("C:")
                    })
                    .or_else(|| d.iter().max_by_key(|dk| dk.total_space()));

                if let Some(dk) = primary {
                    let total = dk.total_space() as f64 / 1_073_741_824.0;
                    let used = (dk.total_space().saturating_sub(dk.available_space())) as f64 / 1_073_741_824.0;
                    disk_total_gb = (total * 10.0).round() as f32 / 10.0;
                    disk_used_gb = (used * 10.0).round() as f32 / 10.0;
                }
            }

            if tick % 2 == 0 {
                sys.refresh_processes(ProcessesToUpdate::All, true);
            }

            let mut procs: Vec<ProcessInfo> = sys
                .processes()
                .iter()
                .map(|(pid, p)| ProcessInfo {
                    pid: pid.as_u32(),
                    name: p.name().to_string_lossy().to_string(),
                    cpu_pct: (p.cpu_usage() * 10.0).round() / 10.0,
                    mem_mb: p.memory() / 1_048_576,
                })
                .filter(|p| p.mem_mb > 15)
                .collect();
            procs.sort_by(|a, b| {
                b.cpu_pct
                    .partial_cmp(&a.cpu_pct)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.mem_mb.cmp(&a.mem_mb))
            });
            procs.truncate(6);

            let event = TelemetryEvent {
                event_type: "telemetry",
                host: host.clone(),
                os,
                cpu_pct: (sys.global_cpu_usage() * 10.0).round() / 10.0,
                ram_used_gb: ((sys.used_memory() as f64 / 1_073_741_824.0) * 10.0).round() as f32 / 10.0,
                ram_total_gb: ((sys.total_memory() as f64 / 1_073_741_824.0) * 10.0).round() as f32 / 10.0,
                disk_used_gb,
                disk_total_gb,
                net_rx_kbps,
                net_tx_kbps,
                uptime_secs: System::uptime().unwrap_or(0),
                top_procs: procs,
            };

            if let Ok(json) = serde_json::to_string(&event) {
                let _ = telemetry_tx.send(json);
            }
            tick = tick.wrapping_add(1);
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });

    let state = Arc::new(AppState { tx });
    let app = Router::new()
        .route("/ws", get(ws_handler))
        .route("/api/action/{id}", post(webhook_action))
        .layer(CorsLayer::permissive())
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], 8765));
    let lan_ip = local_ip_address::local_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string());

    println!("================================================");
    println!(" GlassDeck Agent v0.2 LIVE ({})", std::env::consts::OS);
    println!(" WebSocket : ws://{lan_ip}:8765/ws");
    println!(" Webhook   : POST http://{lan_ip}:8765/api/action/{{id}}");
    println!("================================================");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Port 8765 is already in use");
    axum::serve(listener, app).await.unwrap();
}