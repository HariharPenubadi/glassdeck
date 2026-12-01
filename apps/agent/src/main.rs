use arboard::Clipboard;
use axum::{
    Router,
    extract::{
        DefaultBodyLimit, Multipart, Path, State,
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
    path::{Path as StdPath, PathBuf},
    process::Command,
    sync::{
        Arc, RwLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use sysinfo::{Disks, Networks, Pid, ProcessesToUpdate, System};
use tokio::sync::broadcast;
use tower_http::cors::CorsLayer;

#[derive(Clone)]
struct AppState {
    tx: broadcast::Sender<String>,
    last_godot_ms: Arc<AtomicU64>,
    latest_media: Arc<RwLock<Option<String>>>,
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
    active_app: String,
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

#[derive(Serialize, Clone, PartialEq)]
struct MediaEvent {
    #[serde(rename = "type")]
    event_type: &'static str,
    active: bool,
    title: String,
    artist: String,
    album: String,
    app: String,
    playing: bool,
    artwork: Option<String>,
}

#[derive(Serialize)]
struct GodotStatsEvent {
    #[serde(rename = "type")]
    event_type: &'static str,
    scene: String,
    fps: f32,
    nodes: u32,
    playing: bool,
}

#[derive(Serialize)]
struct GodotCmdEvent {
    #[serde(rename = "type")]
    event_type: &'static str,
    id: String,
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
    #[serde(rename = "godot_stats")]
    GodotStats {
        scene: String,
        fps: f32,
        nodes: u32,
        playing: bool,
    },
}

#[cfg(target_os = "macos")]
const PRIMARY_MOD: Key = Key::Meta;
#[cfg(not(target_os = "macos"))]
const PRIMARY_MOD: Key = Key::Control;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn clean_media_app(raw: &str) -> String {
    let lower = raw.to_lowercase();
    if lower.contains("spotify") {
        "Spotify".into()
    } else if lower.contains("chrome") {
        "Chrome".into()
    } else if lower.contains("safari") {
        "Safari".into()
    } else if lower.contains("arc") {
        "Arc".into()
    } else if lower.contains("brave") {
        "Brave".into()
    } else if lower.contains("firefox") {
        "Firefox".into()
    } else if lower.contains("msedge") || lower.contains("edge") {
        "Edge".into()
    } else if lower.contains("music") || lower.contains("itunes") {
        "Music".into()
    } else if lower.contains("vlc") {
        "VLC".into()
    } else if lower.contains("youtube") {
        "YouTube".into()
    } else {
        raw.rsplit(['.', '\\', '/'])
            .next()
            .unwrap_or("Media")
            .trim_end_matches(".exe")
            .to_string()
    }
}

fn idle_media() -> MediaEvent {
    MediaEvent {
        event_type: "media",
        active: false,
        title: String::new(),
        artist: String::new(),
        album: String::new(),
        app: String::new(),
        playing: false,
        artwork: None,
    }
}

#[cfg(target_os = "macos")]
fn fetch_now_playing() -> MediaEvent {
    let bins = [
        "media-control",
        "/opt/homebrew/bin/media-control",
        "/usr/local/bin/media-control",
    ];
    let mut output = None;
    for bin in bins {
        if let Ok(out) = Command::new(bin).arg("get").output() {
            if out.status.success() {
                output = Some(out.stdout);
                break;
            }
        }
    }

    let Some(bytes) = output else {
        return idle_media();
    };
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return idle_media();
    };
    if val.is_null() {
        return idle_media();
    }

    let title = val.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if title.is_empty() {
        return idle_media();
    }
    let artist = val.get("artist").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let album = val.get("album").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let playing = val.get("playing").and_then(|v| v.as_bool()).unwrap_or(false);
    let raw_app = val
        .get("bundleIdentifier")
        .and_then(|v| v.as_str())
        .unwrap_or("Media");
    let app = clean_media_app(raw_app);

    let artwork = val
        .get("artworkData")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|b64| {
            let mime = val
                .get("artworkMimeType")
                .and_then(|v| v.as_str())
                .filter(|m| !m.is_empty())
                .unwrap_or("image/jpeg");
            format!("data:{mime};base64,{b64}")
        });

    MediaEvent {
        event_type: "media",
        active: true,
        title,
        artist,
        album,
        app,
        playing,
        artwork,
    }
}

#[cfg(target_os = "windows")]
fn fetch_now_playing() -> MediaEvent {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use windows::{
        Media::Control::{
            GlobalSystemMediaTransportControlsSessionManager,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus,
        },
        Storage::Streams::{Buffer, DataReader, InputStreamOptions},
    };

    let inner = || -> Option<MediaEvent> {
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .ok()?
            .join()
            .ok()?;
        let session = manager.GetCurrentSession().ok()?;
        let props = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;

        let title = props.Title().map(|s| s.to_string()).unwrap_or_default();
        if title.trim().is_empty() {
            return None;
        }
        let artist = props.Artist().map(|s| s.to_string()).unwrap_or_default();
        let album = props.AlbumTitle().map(|s| s.to_string()).unwrap_or_default();

        let playing = session
            .GetPlaybackInfo()
            .and_then(|info| info.PlaybackStatus())
            .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
            .unwrap_or(false);

        let raw_app = session
            .SourceAppUserModelId()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let app = clean_media_app(&raw_app);

        let artwork = props.Thumbnail().ok().and_then(|thumb| {
            let stream = thumb.OpenReadAsync().ok()?.join().ok()?;
            let size = stream.Size().ok()?;
            if size == 0 || size > 3 * 1024 * 1024 {
                return None;
            }
            let mime = stream
                .ContentType()
                .map(|s| s.to_string())
                .ok()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "image/jpeg".to_string());

            let buffer = Buffer::Create(size as u32).ok()?;
            stream
                .ReadAsync(&buffer, size as u32, InputStreamOptions::None)
                .ok()?
                .join()
                .ok()?;
            let len = buffer.Length().ok()? as usize;
            if len == 0 {
                return None;
            }
            let reader = DataReader::FromBuffer(&buffer).ok()?;
            let mut bytes = vec![0u8; len];
            reader.ReadBytes(&mut bytes).ok()?;
            Some(format!("data:{mime};base64,{}", STANDARD.encode(&bytes)))
        });

        Some(MediaEvent {
            event_type: "media",
            active: true,
            title,
            artist,
            album,
            app,
            playing,
            artwork,
        })
    };

    inner().unwrap_or_else(idle_media)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn fetch_now_playing() -> MediaEvent {
    idle_media()
}

fn is_godot_rpc_action(id: &str) -> bool {
    matches!(
        id,
        "godot.play"
            | "godot.play_scene"
            | "godot.stop"
            | "godot.view_2d"
            | "godot.view_3d"
            | "godot.view_script"
            | "godot.save_all"
    )
}

fn glassdeck_dir() -> PathBuf {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    let dir = PathBuf::from(home).join("GlassDeck");
    let _ = fs::create_dir_all(&dir);
    dir
}

#[cfg(target_os = "macos")]
fn get_active_app(_sys: &System) -> String {
    Command::new("osascript")
        .args([
            "-e",
            "tell application \"System Events\" to get name of first application process whose frontmost is true",
        ])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

#[cfg(target_os = "windows")]
fn get_active_app(sys: &System) -> String {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return String::new();
    }
    let mut pid: u32 = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 {
        return String::new();
    }
    sys.process(Pid::from_u32(pid))
        .map(|p| p.name().to_string_lossy().to_string())
        .unwrap_or_default()
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn get_active_app(_sys: &System) -> String {
    String::new()
}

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
            "inbox" => {
                let inbox = glassdeck_dir().join("Inbox");
                let _ = fs::create_dir_all(&inbox);
                let _ = Command::new("open").arg(inbox).spawn();
            }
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
        if target == "inbox" {
            let inbox = glassdeck_dir().join("Inbox");
            let _ = fs::create_dir_all(&inbox);
            let _ = Command::new("explorer").arg(inbox).spawn();
            return;
        }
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
    let file_path = glassdeck_dir().join("notes.md");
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
    let _ = tokio::task::spawn_blocking(move || execute_action(&id)).await;
    StatusCode::OK
}

async fn upload_file(
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> Result<String, StatusCode> {
    let inbox = glassdeck_dir().join("Inbox");
    fs::create_dir_all(&inbox).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut saved_names = Vec::new();

    while let Ok(Some(field)) = multipart.next_field().await {
        let raw_name = field.file_name().unwrap_or("clip.bin").to_string();
        let safe_name = StdPath::new(&raw_name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("clip.bin")
            .to_string();

        let data = field.bytes().await.map_err(|_| StatusCode::BAD_REQUEST)?;
        let dest = inbox.join(&safe_name);
        fs::write(&dest, &data).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        saved_names.push(safe_name);
    }

    if saved_names.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }

    let summary = format!("Saved {} file(s) to GlassDeck/Inbox", saved_names.len());
    if let Ok(json) = serde_json::to_string(&ToastEvent {
        event_type: "toast",
        message: summary.clone(),
    }) {
        let _ = state.tx.send(json);
    }

    Ok(summary)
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
    let broadcast_tx = state.tx.clone();
    let last_godot_ms = state.last_godot_ms.clone();
    let (direct_tx, mut direct_rx) = tokio::sync::mpsc::channel::<String>(32);

    // Send cached Now Playing immediately on connect
    if let Ok(guard) = state.latest_media.read() {
        if let Some(media_json) = guard.clone() {
            let _ = direct_tx.try_send(media_json);
        }
    }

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
                        let bridge_alive =
                            now_ms().saturating_sub(last_godot_ms.load(Ordering::Relaxed)) < 4000;
                        if is_godot_rpc_action(&id) && bridge_alive {
                            if let Ok(json) = serde_json::to_string(&GodotCmdEvent {
                                event_type: "godot_cmd",
                                id,
                            }) {
                                let _ = broadcast_tx.send(json);
                            }
                        } else {
                            let _ = tokio::task::spawn_blocking(move || execute_action(&id)).await;
                        }
                    }
                    Ok(ClientCommand::Launch { target }) => {
                        let _ = tokio::task::spawn_blocking(move || launch_target(&target)).await;
                    }
                    Ok(ClientCommand::KillProcess { pid }) => {
                        let killed = tokio::task::spawn_blocking(move || kill_pid(pid))
                            .await
                            .unwrap_or(false);
                        let message = if killed {
                            format!("Terminated PID {pid}")
                        } else {
                            format!("Could not kill PID {pid}")
                        };
                        if let Ok(json) = serde_json::to_string(&ToastEvent { event_type: "toast", message }) {
                            let _ = direct_tx.send(json).await;
                        }
                    }
                    Ok(ClientCommand::GetClipboard) => {
                        let text = tokio::task::spawn_blocking(|| {
                            Clipboard::new().and_then(|mut c| c.get_text()).unwrap_or_default()
                        })
                        .await
                        .unwrap_or_default();
                        if let Ok(json) = serde_json::to_string(&ClipboardEvent { event_type: "clipboard", text }) {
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
                        if let Ok(json) = serde_json::to_string(&ToastEvent { event_type: "toast", message }) {
                            let _ = direct_tx.send(json).await;
                        }
                    }
                    Ok(ClientCommand::GodotStats { scene, fps, nodes, playing }) => {
                        last_godot_ms.store(now_ms(), Ordering::Relaxed);
                        if let Ok(json) = serde_json::to_string(&GodotStatsEvent {
                            event_type: "godot_stats",
                            scene,
                            fps,
                            nodes,
                            playing,
                        }) {
                            let _ = broadcast_tx.send(json);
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
    let (tx, _) = broadcast::channel::<String>(64);
    let latest_media: Arc<RwLock<Option<String>>> = Arc::new(RwLock::new(None));

    // Background Now Playing poller (broadcasts only on track/state change)
    let media_tx = tx.clone();
    let media_cache = latest_media.clone();
    tokio::spawn(async move {
        let mut last: Option<MediaEvent> = None;
        loop {
            let current = tokio::task::spawn_blocking(fetch_now_playing)
                .await
                .unwrap_or_else(|_| idle_media());

            if last.as_ref() != Some(&current) {
                if let Ok(json) = serde_json::to_string(&current) {
                    if let Ok(mut guard) = media_cache.write() {
                        *guard = Some(json.clone());
                    }
                    let _ = media_tx.send(json);
                }
                last = Some(current);
            }
            tokio::time::sleep(Duration::from_millis(1200)).await;
        }
    });

    // Background system telemetry loop
    let telemetry_tx = tx.clone();
    tokio::spawn(async move {
        let mut sys = System::new_all().expect("Failed to initialize sysinfo");
        let mut disks = Disks::new_with_refreshed_list().ok();
        let mut networks = Networks::new_with_refreshed_list().ok();

        let raw_host = System::host_name().unwrap_or_else(|_| "Workstation".to_string());
        let host = raw_host.strip_suffix(".local").unwrap_or(&raw_host).to_string();
        let os = std::env::consts::OS;
        let mut tick: u64 = 0;
        let mut active_app = String::new();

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
                active_app = get_active_app(&sys);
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
                active_app: active_app.clone(),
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

    let state = Arc::new(AppState {
        tx,
        last_godot_ms: Arc::new(AtomicU64::new(0)),
        latest_media,
    });
    let app = Router::new()
        .route("/ws", get(ws_handler))
        .route("/api/action/{id}", post(webhook_action))
        .route("/api/upload", post(upload_file))
        .layer(DefaultBodyLimit::max(512 * 1024 * 1024))
        .layer(CorsLayer::permissive())
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], 8765));
    let lan_ip = local_ip_address::local_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string());

    println!("================================================");
    println!(" GlassDeck Agent v0.4 LIVE ({})", std::env::consts::OS);
    println!(" WebSocket : ws://{lan_ip}:8765/ws");
    println!(" Upload    : POST http://{lan_ip}:8765/api/upload");
    println!("================================================");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Port 8765 is already in use");
    axum::serve(listener, app).await.unwrap();
}