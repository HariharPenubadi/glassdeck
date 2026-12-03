#[cfg(target_os = "macos")]
mod discord_mac;

use arboard::Clipboard;
use axum::{
    Json, Router,
    body::Body,
    extract::{
        ConnectInfo, DefaultBodyLimit, Multipart, Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use enigo::{
    Direction::{Click, Press, Release},
    Enigo, Key, Keyboard, Settings,
};
use futures_util::{SinkExt, StreamExt};
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, OpenOptions},
    io::Write,
    net::SocketAddr,
    path::{Path as StdPath, PathBuf},
    process::Command,
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use sysinfo::{Disks, Networks, Pid, ProcessesToUpdate, System};
use tokio::sync::broadcast;
use tower_http::cors::CorsLayer;

pub const DEFAULT_PORT: u16 = 8765;
const MDNS_SERVICE_TYPE: &str = "_glassdeck._tcp.local.";

#[derive(RustEmbed)]
#[folder = "../deck-ui/dist/"]
struct DeckAssets;

#[derive(Serialize, Deserialize, Clone)]
pub struct AgentConfig {
    pub lan_lock: bool,
    pub token: String,
}

#[derive(Serialize, Clone)]
pub struct DiscoveredPeer {
    pub id: String,
    pub host: String,
    pub os: String,
    pub ip: String,
    pub port: u16,
    pub ws_url: String,
    pub http_url: String,
    pub last_seen_ms: u64,
}

#[derive(Serialize, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cpu_pct: f32,
    pub mem_mb: u64,
}

#[derive(Serialize, Clone)]
pub struct TelemetryEvent {
    #[serde(rename = "type")]
    pub event_type: &'static str,
    pub host: String,
    pub os: &'static str,
    pub active_app: String,
    pub game_mode: bool,
    pub audio_volume: Option<u8>,
    pub audio_muted: Option<bool>,
    pub running_apps: Vec<String>,
    pub cpu_pct: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub disk_used_gb: f32,
    pub disk_total_gb: f32,
    pub net_rx_kbps: f32,
    pub net_tx_kbps: f32,
    pub uptime_secs: u64,
    pub top_procs: Vec<ProcessInfo>,
}

#[allow(dead_code)]
#[derive(Serialize, Clone)]
struct AudioStateEvent {
    #[serde(rename = "type")]
    event_type: &'static str,
    volume: Option<u8>,
    muted: Option<bool>,
}

#[derive(Serialize, Clone, PartialEq)]
pub struct MediaEvent {
    #[serde(rename = "type")]
    pub event_type: &'static str,
    pub active: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub app: String,
    pub playing: bool,
    pub artwork: Option<String>,
}

#[derive(Serialize, Clone, PartialEq)]
pub struct DiscordStateEvent {
    #[serde(rename = "type")]
    pub event_type: &'static str,
    pub running: bool,
    pub in_voice: bool,
    pub muted: bool,
    pub deafened: bool,
    pub synced: bool,
}

#[derive(Serialize, Clone)]
pub struct GodotStatsEvent {
    #[serde(rename = "type")]
    pub event_type: &'static str,
    pub scene: String,
    pub fps: f32,
    pub nodes: u32,
    pub playing: bool,
}

#[derive(Serialize, Clone)]
pub struct AgentSnapshot {
    pub version: &'static str,
    pub host: String,
    pub os: &'static str,
    pub lan_ip: String,
    pub port: u16,
    pub http_url: String,
    pub ws_url: String,
    pub connected_decks: usize,
    pub godot_connected: bool,
    pub godot_stats: Option<GodotStatsEvent>,
    pub telemetry: Option<TelemetryEvent>,
    pub media: Option<MediaEvent>,
    pub discord: Option<DiscordStateEvent>,
    pub peers: Vec<DiscoveredPeer>,
    pub lan_lock: bool,
    pub token: String,
    pub accessibility_granted: bool,
    pub embedded_ui_ready: bool,
    pub data_dir: String,
}

#[derive(Serialize)]
struct BootstrapResponse {
    self_host: String,
    self_os: &'static str,
    self_ws: String,
    self_http: String,
    lan_lock: bool,
    peers: Vec<DiscoveredPeer>,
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

#[allow(dead_code)]
enum ActionFeedback {
    None,
    Discord(DiscordStateEvent),
    Audio(AudioStateEvent),
    Media(MediaEvent),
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

#[derive(Deserialize, Default)]
struct TokenQuery {
    token: Option<String>,
}

struct AppState {
    host: String,
    port: u16,
    tx: broadcast::Sender<String>,
    last_godot_ms: Arc<AtomicU64>,
    latest_godot: Arc<RwLock<Option<GodotStatsEvent>>>,
    latest_telemetry: Arc<RwLock<Option<TelemetryEvent>>>,
    latest_media: Arc<RwLock<Option<MediaEvent>>>,
    latest_media_json: Arc<RwLock<Option<String>>>,
    latest_discord: Arc<RwLock<Option<DiscordStateEvent>>>,
    latest_discord_json: Arc<RwLock<Option<String>>>,
    latest_audio: Arc<RwLock<(Option<u8>, Option<bool>)>>,
    audio_epoch: Arc<AtomicU64>,
    audio_in_flight: Arc<AtomicUsize>,
    connected_decks: Arc<AtomicUsize>,
    game_mode: Arc<AtomicBool>,
    peers: Arc<RwLock<HashMap<String, DiscoveredPeer>>>,
    config: Arc<RwLock<AgentConfig>>,
}

#[derive(Clone)]
pub struct AgentHandle {
    state: Arc<AppState>,
}

pub fn accessibility_granted() -> bool {
    #[cfg(target_os = "macos")]
    {
        discord_mac::is_accessibility_trusted()
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

impl AgentHandle {
    pub fn snapshot(&self) -> AgentSnapshot {
        let lan_ip = current_lan_ip();
        let port = self.state.port;
        let godot_connected =
            now_ms().saturating_sub(self.state.last_godot_ms.load(Ordering::Relaxed)) < 4000;
        let godot_stats = if godot_connected {
            self.state.latest_godot.read().ok().and_then(|g| g.clone())
        } else {
            None
        };
        let telemetry = self
            .state
            .latest_telemetry
            .read()
            .ok()
            .and_then(|t| t.clone());
        let media = self.state.latest_media.read().ok().and_then(|m| m.clone());
        let discord = self
            .state
            .latest_discord
            .read()
            .ok()
            .and_then(|d| d.clone());
        let mut peers: Vec<DiscoveredPeer> = self
            .state
            .peers
            .read()
            .map(|map| map.values().cloned().collect())
            .unwrap_or_default();
        peers.sort_by(|a, b| a.os.cmp(&b.os).then_with(|| a.host.cmp(&b.host)));

        let cfg = self
            .state
            .config
            .read()
            .map(|c| c.clone())
            .unwrap_or_else(|_| AgentConfig {
                lan_lock: false,
                token: String::new(),
            });

        AgentSnapshot {
            version: env!("CARGO_PKG_VERSION"),
            host: self.state.host.clone(),
            os: std::env::consts::OS,
            http_url: format!("http://{lan_ip}:{port}"),
            ws_url: format!("ws://{lan_ip}:{port}/ws"),
            lan_ip,
            port,
            connected_decks: self.state.connected_decks.load(Ordering::Relaxed),
            godot_connected,
            godot_stats,
            telemetry,
            media,
            discord,
            peers,
            lan_lock: cfg.lan_lock,
            token: cfg.token,
            accessibility_granted: accessibility_granted(),
            embedded_ui_ready: DeckAssets::get("index.html").is_some(),
            data_dir: glassdeck_dir().to_string_lossy().to_string(),
        }
    }

    pub fn set_lan_lock(&self, enabled: bool) -> AgentSnapshot {
        if let Ok(mut cfg) = self.state.config.write() {
            cfg.lan_lock = enabled;
            save_config(&cfg);
        }
        self.snapshot()
    }

    pub fn rotate_token(&self) -> AgentSnapshot {
        if let Ok(mut cfg) = self.state.config.write() {
            cfg.token = generate_token();
            save_config(&cfg);
        }
        self.snapshot()
    }

    pub fn data_dir(&self) -> PathBuf {
        glassdeck_dir()
    }

    pub fn open_target(&self, target: &str) {
        launch_target(target);
    }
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

fn current_lan_ip() -> String {
    local_ip_address::local_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string())
}

fn generate_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15);
    let pid = std::process::id() as u64;
    let mut x = nanos ^ (pid.wrapping_mul(0xbf58_476d_1ce4_e5b9));
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    format!("{x:012x}")[..12].to_string()
}

pub fn glassdeck_dir() -> PathBuf {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    let dir = PathBuf::from(home).join("GlassDeck");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn config_path() -> PathBuf {
    glassdeck_dir().join("config.json")
}

fn load_or_create_config() -> AgentConfig {
    let path = config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<AgentConfig>(&raw) {
            if !cfg.token.is_empty() {
                return cfg;
            }
        }
    }
    let cfg = AgentConfig {
        lan_lock: false,
        token: generate_token(),
    };
    save_config(&cfg);
    cfg
}

fn save_config(cfg: &AgentConfig) {
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(config_path(), json);
    }
}

fn sanitize_mdns_label(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-');
    if trimmed.is_empty() {
        "workstation".to_string()
    } else {
        trimmed.chars().take(28).collect()
    }
}

fn is_authorized(
    addr: SocketAddr,
    query_token: Option<&str>,
    header_token: Option<&str>,
    state: &AppState,
) -> bool {
    if addr.ip().is_loopback() {
        return true;
    }
    let Ok(cfg) = state.config.read() else {
        return true;
    };
    if !cfg.lan_lock {
        return true;
    }
    let provided = query_token.or(header_token).unwrap_or("");
    !cfg.token.is_empty() && provided == cfg.token
}

#[allow(dead_code)]
fn idle_discord() -> DiscordStateEvent {
    DiscordStateEvent {
        event_type: "discord_state",
        running: false,
        in_voice: false,
        muted: false,
        deafened: false,
        synced: false,
    }
}

#[allow(dead_code)]
fn fetch_discord_state() -> DiscordStateEvent {
    #[cfg(target_os = "macos")]
    {
        let st = discord_mac::read_state();
        DiscordStateEvent {
            event_type: "discord_state",
            running: st.running,
            in_voice: st.in_voice,
            muted: st.muted,
            deafened: st.deafened,
            synced: st.synced,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        idle_discord()
    }
}

#[allow(dead_code)]
fn publish_discord_state(state: &AppState, event: DiscordStateEvent) {
    let changed = state
        .latest_discord
        .read()
        .ok()
        .and_then(|g| g.clone())
        .as_ref()
        != Some(&event);
    if !changed {
        return;
    }
    if let Ok(mut guard) = state.latest_discord.write() {
        *guard = Some(event.clone());
    }
    if let Ok(json) = serde_json::to_string(&event) {
        if let Ok(mut guard) = state.latest_discord_json.write() {
            *guard = Some(json.clone());
        }
        let _ = state.tx.send(json);
    }
}

fn publish_media_state(state: &AppState, event: MediaEvent) {
    let changed = state
        .latest_media
        .read()
        .ok()
        .and_then(|g| g.clone())
        .as_ref()
        != Some(&event);
    if !changed {
        return;
    }
    if let Ok(mut guard) = state.latest_media.write() {
        *guard = Some(event.clone());
    }
    if let Ok(json) = serde_json::to_string(&event) {
        if let Ok(mut guard) = state.latest_media_json.write() {
            *guard = Some(json.clone());
        }
        let _ = state.tx.send(json);
    }
}

fn publish_feedback(state: &AppState, feedback: ActionFeedback) {
    match feedback {
        ActionFeedback::None => {}
        ActionFeedback::Discord(ev) => publish_discord_state(state, ev),
        ActionFeedback::Media(ev) => publish_media_state(state, ev),
        ActionFeedback::Audio(ev) => {
            if let Ok(mut guard) = state.latest_audio.write() {
                *guard = (ev.volume, ev.muted);
            }
            if let Ok(mut guard) = state.latest_telemetry.write() {
                if let Some(ref mut t) = *guard {
                    t.audio_volume = ev.volume;
                    t.audio_muted = ev.muted;
                }
            }
            if let Ok(json) = serde_json::to_string(&ev) {
                let _ = state.tx.send(json);
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn fetch_audio_state() -> (Option<u8>, Option<bool>) {
    let script = r#"
set v to get volume settings
set volStr to ""
try
    set volStr to (output volume of v as integer) as string
end try
return volStr & "," & (output muted of v as string)
"#;
    let Ok(out) = Command::new("osascript").args(["-e", script]).output() else {
        return (None, None);
    };
    if !out.status.success() {
        return (None, None);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut parts = text.trim().split(',');
    let vol = parts.next().and_then(|s| s.trim().parse::<u8>().ok());
    let muted = parts.next().map(|s| s.trim().eq_ignore_ascii_case("true"));
    (vol, muted)
}

#[cfg(not(target_os = "macos"))]
fn fetch_audio_state() -> (Option<u8>, Option<bool>) {
    (None, None)
}

#[cfg(target_os = "macos")]
fn execute_macos_audio_direct(action_id: &str) -> AudioStateEvent {
    static AUDIO_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _lock = AUDIO_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let script = match action_id {
        "media.mute" => r#"
set v to get volume settings
set volume output muted (not (output muted of v))
"#,
        "media.vol_up" => r#"
set v to get volume settings
set cur to 50
try
    set cur to output volume of v as integer
end try
set nxt to cur + 6
if nxt > 100 then set nxt to 100
set volume output volume nxt without output muted
"#,
        "media.vol_down" => r#"
set v to get volume settings
set cur to 50
try
    set cur to output volume of v as integer
end try
set nxt to cur - 6
if nxt < 0 then set nxt to 0
if nxt is 0 then
    set volume output volume 0 with output muted
else
    set volume output volume nxt without output muted
end if
"#,
        _ => "",
    };

    if !script.is_empty() {
        let _ = Command::new("osascript").args(["-e", script]).output();
    }

    let (volume, muted) = fetch_audio_state();
    AudioStateEvent {
        event_type: "audio_state",
        volume,
        muted,
    }
}

#[cfg(target_os = "macos")]
fn run_macos_media_control(subcmd: &str) -> bool {
    let bins = [
        "media-control",
        "/opt/homebrew/bin/media-control",
        "/usr/local/bin/media-control",
    ];
    for bin in bins {
        if let Ok(status) = Command::new(bin).arg(subcmd).status() {
            if status.success() {
                return true;
            }
        }
    }
    false
}

fn detect_running_apps(sys: &System) -> Vec<String> {
    let mut found: HashSet<&'static str> = HashSet::new();
    for p in sys.processes().values() {
        let name = p.name().to_string_lossy().to_lowercase();
        let exe = p
            .exe()
            .map(|path| path.to_string_lossy().to_lowercase())
            .unwrap_or_default();

        if name.contains("godot") || exe.contains("godot") {
            found.insert("godot");
        }
        if name == "resolve" || name == "resolve.exe" || exe.contains("davinci resolve") {
            found.insert("davinci");
        }
        if name == "code"
            || name == "code.exe"
            || exe.contains("visual studio code")
            || exe.contains("microsoft vs code")
        {
            found.insert("vscode");
        }
        if name == "terminal"
            || name == "windowsterminal.exe"
            || name == "wt.exe"
            || name == "iterm2"
            || exe.contains("terminal.app")
        {
            found.insert("terminal");
        }
        if name == "discord" || name == "discord.exe" || exe.contains("discord.app") {
            found.insert("discord");
        }
        if name.contains("valorant") {
            found.insert("valorant");
        }
    }
    let mut list: Vec<String> = found.into_iter().map(String::from).collect();
    list.sort();
    list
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

    let title = val
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if title.is_empty() {
        return idle_media();
    }
    let artist = val
        .get("artist")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let album = val
        .get("album")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let playing = val
        .get("playing")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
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

fn is_audio_action(id: &str) -> bool {
    matches!(id, "media.mute" | "media.vol_up" | "media.vol_down")
}

struct AudioActionGuard {
    in_flight: Arc<AtomicUsize>,
}

impl Drop for AudioActionGuard {
    fn drop(&mut self) {
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(target_os = "windows")]
fn is_heavy_game(active_app: &str) -> bool {
    let lower = active_app.to_lowercase();
    lower.contains("valorant")
}

#[cfg(not(target_os = "windows"))]
fn is_heavy_game(_active_app: &str) -> bool {
    false
}

#[cfg(target_os = "macos")]
fn get_frontmost_app_macos() -> String {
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

#[cfg(target_os = "macos")]
fn is_macos_app_running(name: &str) -> bool {
    let script = format!(
        "tell application \"System Events\" to (name of processes) contains \"{}\"",
        name.replace('"', "")
    );
    Command::new("osascript")
        .args(["-e", &script])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
fn activate_macos_app(name: &str) {
    let safe = name.replace('"', "");
    if safe.is_empty() {
        return;
    }
    let script = format!("tell application \"{safe}\" to activate");
    let _ = Command::new("osascript").args(["-e", &script]).output();
}

#[cfg(target_os = "macos")]
fn get_active_app(_sys: &mut System) -> String {
    get_frontmost_app_macos()
}

#[cfg(target_os = "windows")]
fn get_active_app(sys: &mut System) -> String {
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
    let p = Pid::from_u32(pid);
    sys.refresh_processes(ProcessesToUpdate::Some(&[p]), false);
    sys.process(p)
        .map(|proc_ref| proc_ref.name().to_string_lossy().to_string())
        .unwrap_or_default()
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn get_active_app(_sys: &mut System) -> String {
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

fn send_discord_shortcut(enigo: &mut Enigo, action_id: &str) {
    match action_id {
        "discord.mute" => send_chord(enigo, &[PRIMARY_MOD, Key::Shift], Key::Unicode('m')),
        "discord.deafen" => send_chord(enigo, &[PRIMARY_MOD, Key::Shift], Key::Unicode('d')),
        "discord.video" => send_chord(enigo, &[PRIMARY_MOD, Key::Shift], Key::Unicode('v')),
        "discord.answer" => send_chord(enigo, &[PRIMARY_MOD], Key::Return),
        "discord.decline" => {
            let _ = enigo.key(Key::Escape, Click);
        }
        "discord.jump_call" => {
            send_chord(enigo, &[Key::Control, Key::Shift, Key::Alt], Key::Unicode('v'))
        }
        "discord.quick_switch" => send_chord(enigo, &[PRIMARY_MOD], Key::Unicode('k')),
        "discord.inbox" => send_chord(enigo, &[PRIMARY_MOD], Key::Unicode('i')),
        "discord.mark_read" => send_chord(enigo, &[Key::Shift], Key::Escape),
        _ => {}
    }
}

fn execute_discord_action(action_id: &str) -> ActionFeedback {
    #[cfg(target_os = "macos")]
    {
        if let Some(st) = discord_mac::perform_action(action_id) {
            return ActionFeedback::Discord(DiscordStateEvent {
                event_type: "discord_state",
                running: st.running,
                in_voice: st.in_voice,
                muted: st.muted,
                deafened: st.deafened,
                synced: st.synced,
            });
        }
        if action_id == "discord.disconnect" {
            return ActionFeedback::Discord(fetch_discord_state());
        }
    }

    let Ok(mut enigo) = Enigo::new(&Settings::default()) else {
        eprintln!("[agent] Failed to init Enigo for Discord action");
        return ActionFeedback::None;
    };

    #[cfg(target_os = "macos")]
    {
        let keep_focus = matches!(
            action_id,
            "discord.quick_switch" | "discord.inbox" | "discord.jump_call"
        );
        let prev_app = get_frontmost_app_macos();
        let already_focused = prev_app.eq_ignore_ascii_case("Discord");

        if !already_focused {
            if !is_macos_app_running("Discord") {
                launch_target("discord");
                return ActionFeedback::None;
            }
            activate_macos_app("Discord");
            std::thread::sleep(Duration::from_millis(120));
        }

        send_discord_shortcut(&mut enigo, action_id);

        if !already_focused && !keep_focus && !prev_app.is_empty() {
            std::thread::sleep(Duration::from_millis(45));
            activate_macos_app(&prev_app);
        }
        return ActionFeedback::None;
    }

    #[cfg(not(target_os = "macos"))]
    {
        send_discord_shortcut(&mut enigo, action_id);
        ActionFeedback::None
    }
}

#[cfg(target_os = "windows")]
fn launch_valorant_windows() {
    let riot_candidates = [
        r"C:\Riot Games\Riot Client\RiotClientServices.exe",
        r"D:\Riot Games\Riot Client\RiotClientServices.exe",
        r"E:\Riot Games\Riot Client\RiotClientServices.exe",
    ];
    for path in riot_candidates {
        if StdPath::new(path).exists() {
            let _ = Command::new(path)
                .args(["--launch-product=valorant", "--launch-patchline=live"])
                .spawn();
            return;
        }
    }

    let mut lnk_candidates = Vec::new();
    if let Ok(pd) = std::env::var("ProgramData") {
        lnk_candidates.push(format!(
            r"{pd}\Microsoft\Windows\Start Menu\Programs\Riot Games\VALORANT.lnk"
        ));
    }
    if let Ok(up) = std::env::var("USERPROFILE") {
        lnk_candidates.push(format!(r"{up}\Desktop\VALORANT.lnk"));
    }
    for lnk in lnk_candidates {
        if StdPath::new(&lnk).exists() {
            let _ = Command::new("cmd").args(["/C", "start", "", &lnk]).spawn();
            return;
        }
    }
}

pub fn launch_target(target: &str) {
    #[cfg(target_os = "macos")]
    {
        match target {
            "godot" => { let _ = Command::new("open").args(["-a", "Godot"]).spawn(); }
            "davinci" => { let _ = Command::new("open").args(["-a", "DaVinci Resolve"]).spawn(); }
            "vscode" => { let _ = Command::new("open").args(["-a", "Visual Studio Code"]).spawn(); }
            "terminal" => { let _ = Command::new("open").args(["-a", "Terminal"]).spawn(); }
            "discord" => { let _ = Command::new("open").args(["-a", "Discord"]).spawn(); }
            "inbox" => {
                let inbox = glassdeck_dir().join("Inbox");
                let _ = fs::create_dir_all(&inbox);
                let _ = Command::new("open").arg(inbox).spawn();
            }
            "notes" => {
                let notes = glassdeck_dir().join("notes.md");
                if !notes.exists() {
                    let _ = fs::write(&notes, "# GlassDeck Idea Vault\n\n");
                }
                let _ = Command::new("open").arg(notes).spawn();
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
        if target == "valorant" {
            launch_valorant_windows();
            return;
        }
        if target == "discord" {
            if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
                let updater = format!(r"{local_app}\Discord\Update.exe");
                if StdPath::new(&updater).exists() {
                    let _ = Command::new(updater)
                        .args(["--processStart", "Discord.exe"])
                        .spawn();
                    return;
                }
            }
            let _ = Command::new("cmd")
                .args(["/C", "start", "", "discord:"])
                .spawn();
            return;
        }
        if target == "inbox" {
            let inbox = glassdeck_dir().join("Inbox");
            let _ = fs::create_dir_all(&inbox);
            let _ = Command::new("explorer").arg(inbox).spawn();
            return;
        }
        if target == "notes" {
            let notes = glassdeck_dir().join("notes.md");
            if !notes.exists() {
                let _ = fs::write(&notes, "# GlassDeck Idea Vault\n\n");
            }
            let _ = Command::new("cmd")
                .args(["/C", "start", "", &notes.to_string_lossy()])
                .spawn();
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

fn execute_action(action_id: &str) -> ActionFeedback {
    if action_id.starts_with("discord.") {
        return execute_discord_action(action_id);
    }

    // macOS Deskflow-proof native Media & Audio routing (zero HID/CGEventTap injection)
    #[cfg(target_os = "macos")]
    match action_id {
        "media.mute" | "media.vol_up" | "media.vol_down" => {
            return ActionFeedback::Audio(execute_macos_audio_direct(action_id));
        }
        "media.play_pause" => {
            if run_macos_media_control("toggle-play-pause") {
                std::thread::sleep(Duration::from_millis(90));
                return ActionFeedback::Media(fetch_now_playing());
            }
        }
        "media.next" => {
            if run_macos_media_control("next-track") {
                std::thread::sleep(Duration::from_millis(140));
                return ActionFeedback::Media(fetch_now_playing());
            }
        }
        "media.prev" => {
            if run_macos_media_control("previous-track") {
                std::thread::sleep(Duration::from_millis(140));
                return ActionFeedback::Media(fetch_now_playing());
            }
        }
        _ => {}
    }

    match action_id {
        "sys.lock" => {
            #[cfg(target_os = "macos")]
            {
                let _ = Command::new("osascript")
                    .args([
                        "-e",
                        "tell application \"System Events\" to keystroke \"q\" using {control down, command down}",
                    ])
                    .spawn();
            }
            #[cfg(target_os = "windows")]
            {
                let _ = Command::new("rundll32.exe")
                    .arg("user32.dll,LockWorkStation")
                    .spawn();
            }
            return ActionFeedback::None;
        }
        "sys.sleep" => {
            #[cfg(target_os = "macos")]
            {
                let _ = Command::new("pmset").arg("sleepnow").spawn();
            }
            #[cfg(target_os = "windows")]
            {
                let _ = Command::new("rundll32.exe")
                    .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                    .spawn();
            }
            return ActionFeedback::None;
        }
        "sys.screenshot" => {
            #[cfg(target_os = "macos")]
            {
                if let Ok(home) = std::env::var("HOME") {
                    let ts = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let path = format!("{home}/Desktop/GlassDeck_{ts}.png");
                    let _ = Command::new("screencapture").args(["-x", &path]).spawn();
                }
                return ActionFeedback::None;
            }
            #[cfg(target_os = "windows")]
            {
                if let Ok(mut enigo) = Enigo::new(&Settings::default()) {
                    send_chord(&mut enigo, &[Key::Meta, Key::Shift], Key::Unicode('s'));
                }
                return ActionFeedback::None;
            }
        }
        _ => {}
    }

    let Ok(mut enigo) = Enigo::new(&Settings::default()) else {
        eprintln!("[agent] Failed to init Enigo (check macOS Accessibility permissions)");
        return ActionFeedback::None;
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
        "godot.save_all" => {
            send_chord(&mut enigo, &[PRIMARY_MOD, Key::Shift, Key::Alt], Key::Unicode('s'))
        }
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

    ActionFeedback::None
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

async fn bootstrap_handler(State(state): State<Arc<AppState>>) -> Json<BootstrapResponse> {
    let lan_ip = current_lan_ip();
    let port = state.port;
    let peers: Vec<DiscoveredPeer> = state
        .peers
        .read()
        .map(|m| m.values().cloned().collect())
        .unwrap_or_default();
    let lan_lock = state.config.read().map(|c| c.lan_lock).unwrap_or(false);

    Json(BootstrapResponse {
        self_host: state.host.clone(),
        self_os: std::env::consts::OS,
        self_ws: format!("ws://{lan_ip}:{port}/ws"),
        self_http: format!("http://{lan_ip}:{port}"),
        lan_lock,
        peers,
    })
}

async fn webhook_action(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<TokenQuery>,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> StatusCode {
    let header_tok = headers
        .get("x-glassdeck-token")
        .and_then(|v| v.to_str().ok());
    if !is_authorized(addr, query.token.as_deref(), header_tok, &state) {
        return StatusCode::UNAUTHORIZED;
    }
    let _audio_guard = if is_audio_action(&id) {
        state.audio_epoch.fetch_add(1, Ordering::SeqCst);
        state.audio_in_flight.fetch_add(1, Ordering::SeqCst);
        Some(AudioActionGuard {
            in_flight: state.audio_in_flight.clone(),
        })
    } else {
        None
    };
    if let Ok(feedback) = tokio::task::spawn_blocking(move || execute_action(&id)).await {
        publish_feedback(&state, feedback);
    }
    StatusCode::OK
}

async fn upload_file(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<TokenQuery>,
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> Result<String, StatusCode> {
    let header_tok = headers
        .get("x-glassdeck-token")
        .and_then(|v| v.to_str().ok());
    if !is_authorized(addr, query.token.as_deref(), header_tok, &state) {
        return Err(StatusCode::UNAUTHORIZED);
    }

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
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Query(query): Query<TokenQuery>,
    State(state): State<Arc<AppState>>,
) -> Response {
    if !is_authorized(addr, query.token.as_deref(), None, &state) {
        return (StatusCode::UNAUTHORIZED, "Invalid LAN token").into_response();
    }
    ws.on_upgrade(move |socket| handle_socket(socket, state))
        .into_response()
}

struct DeckCountGuard {
    counter: Arc<AtomicUsize>,
    counted: Arc<AtomicBool>,
}

impl Drop for DeckCountGuard {
    fn drop(&mut self) {
        if self.counted.swap(false, Ordering::Relaxed) {
            self.counter.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

async fn handle_socket(socket: WebSocket, state: Arc<AppState>) {
    state.connected_decks.fetch_add(1, Ordering::Relaxed);
    let counted = Arc::new(AtomicBool::new(true));
    let _guard = DeckCountGuard {
        counter: state.connected_decks.clone(),
        counted: counted.clone(),
    };

    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.tx.subscribe();
    let recv_state = state.clone();
    let (direct_tx, mut direct_rx) = tokio::sync::mpsc::channel::<String>(32);

    if let Ok(guard) = state.latest_media_json.read() {
        if let Some(media_json) = guard.clone() {
            let _ = direct_tx.try_send(media_json);
        }
    }
    if let Ok(guard) = state.latest_discord_json.read() {
        if let Some(discord_json) = guard.clone() {
            let _ = direct_tx.try_send(discord_json);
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
                        let bridge_alive = now_ms()
                            .saturating_sub(recv_state.last_godot_ms.load(Ordering::Relaxed))
                            < 4000;
                        if is_godot_rpc_action(&id) && bridge_alive {
                            if let Ok(json) = serde_json::to_string(&GodotCmdEvent {
                                event_type: "godot_cmd",
                                id,
                            }) {
                                let _ = recv_state.tx.send(json);
                            }
                        } else {
                            let _audio_guard = if is_audio_action(&id) {
                                recv_state.audio_epoch.fetch_add(1, Ordering::SeqCst);
                                recv_state.audio_in_flight.fetch_add(1, Ordering::SeqCst);
                                Some(AudioActionGuard {
                                    in_flight: recv_state.audio_in_flight.clone(),
                                })
                            } else {
                                None
                            };
                            if let Ok(feedback) =
                                tokio::task::spawn_blocking(move || execute_action(&id)).await
                            {
                                publish_feedback(&recv_state, feedback);
                            }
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
                        if let Ok(json) = serde_json::to_string(&ToastEvent {
                            event_type: "toast",
                            message,
                        }) {
                            let _ = direct_tx.send(json).await;
                        }
                    }
                    Ok(ClientCommand::GetClipboard) => {
                        let text = tokio::task::spawn_blocking(|| {
                            Clipboard::new()
                                .and_then(|mut c| c.get_text())
                                .unwrap_or_default()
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
                                let _ = execute_action("sys.paste");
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
                        let packed =
                            tokio::task::spawn_blocking(move || pack_ai_prompt(&preset, open_url))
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
                    Ok(ClientCommand::GodotStats {
                        scene,
                        fps,
                        nodes,
                        playing,
                    }) => {
                        if counted.swap(false, Ordering::Relaxed) {
                            recv_state.connected_decks.fetch_sub(1, Ordering::Relaxed);
                        }
                        recv_state
                            .last_godot_ms
                            .store(now_ms(), Ordering::Relaxed);
                        let event = GodotStatsEvent {
                            event_type: "godot_stats",
                            scene,
                            fps,
                            nodes,
                            playing,
                        };
                        if let Ok(mut guard) = recv_state.latest_godot.write() {
                            *guard = Some(event.clone());
                        }
                        if let Ok(json) = serde_json::to_string(&event) {
                            let _ = recv_state.tx.send(json);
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

async fn static_handler(uri: Uri) -> Response {
    let req_path = uri.path().trim_start_matches('/');
    let mut target = if req_path.is_empty() {
        "index.html"
    } else {
        req_path
    };

    let asset = match DeckAssets::get(target) {
        Some(file) => Some(file),
        None if !target.contains('.') => {
            target = "index.html";
            DeckAssets::get("index.html")
        }
        None => None,
    };

    let Some(file) = asset else {
        return (
            StatusCode::NOT_FOUND,
            "GlassDeck UI not bundled. Run `pnpm build` in apps/deck-ui first.",
        )
            .into_response();
    };

    let mime = mime_guess::from_path(target).first_or_octet_stream();
    let cache = if target.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime.as_ref())
        .header(header::CACHE_CONTROL, cache)
        .body(Body::from(file.data.into_owned()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn spawn_mdns_mesh(host: String, port: u16, peers: Arc<RwLock<HashMap<String, DiscoveredPeer>>>) {
    tokio::spawn(async move {
        let Ok(mdns) = ServiceDaemon::new() else {
            eprintln!("[mdns] Could not initialize mDNS daemon");
            return;
        };

        let os = std::env::consts::OS;
        let safe_host = sanitize_mdns_label(&host);
        let instance_name = format!("gd-{os}-{safe_host}");
        let fqdn_host = format!("{safe_host}.local.");
        let self_fullname = format!("{instance_name}.{MDNS_SERVICE_TYPE}");
        let lan_ip = current_lan_ip();

        let props: &[(&str, &str)] = &[
            ("os", os),
            ("host", &host),
            ("ver", env!("CARGO_PKG_VERSION")),
        ];

        if let Ok(info) = ServiceInfo::new(
            MDNS_SERVICE_TYPE,
            &instance_name,
            &fqdn_host,
            &lan_ip,
            port,
            props,
        ) {
            let _ = mdns.register(info.enable_addr_auto());
        }

        let Ok(receiver) = mdns.browse(MDNS_SERVICE_TYPE) else {
            return;
        };

        let _daemon_keepalive = mdns;
        while let Ok(event) = receiver.recv_async().await {
            match event {
                ServiceEvent::ServiceResolved(resolved) => {
                    let fullname = resolved.get_fullname().to_string();
                    if fullname == self_fullname {
                        continue;
                    }
                    let Some(ip_v4) = resolved
                        .get_addresses_v4()
                        .into_iter()
                        .find(|ip| !ip.is_loopback())
                    else {
                        continue;
                    };
                    let ip_str = ip_v4.to_string();
                    if ip_str == current_lan_ip() {
                        continue;
                    }
                    let peer_os = resolved
                        .get_property_val_str("os")
                        .unwrap_or("unknown")
                        .to_string();
                    let peer_host = resolved
                        .get_property_val_str("host")
                        .unwrap_or_else(|| resolved.get_hostname().trim_end_matches(".local."))
                        .to_string();
                    let peer_port = resolved.get_port();

                    let peer = DiscoveredPeer {
                        id: fullname.clone(),
                        host: peer_host,
                        os: peer_os,
                        ws_url: format!("ws://{ip_str}:{peer_port}/ws"),
                        http_url: format!("http://{ip_str}:{peer_port}"),
                        ip: ip_str,
                        port: peer_port,
                        last_seen_ms: now_ms(),
                    };

                    if let Ok(mut map) = peers.write() {
                        map.insert(fullname, peer);
                    }
                }
                ServiceEvent::ServiceRemoved(_ty, fullname) => {
                    if let Ok(mut map) = peers.write() {
                        map.remove(&fullname);
                    }
                }
                _ => {}
            }
        }
    });
}

pub async fn start_agent(port: u16) -> Result<AgentHandle, String> {
    let (tx, _) = broadcast::channel::<String>(64);
    let raw_host = System::host_name().unwrap_or_else(|_| "Workstation".to_string());
    let host = raw_host
        .strip_suffix(".local")
        .unwrap_or(&raw_host)
        .to_string();

    let state = Arc::new(AppState {
        host: host.clone(),
        port,
        tx: tx.clone(),
        last_godot_ms: Arc::new(AtomicU64::new(0)),
        latest_godot: Arc::new(RwLock::new(None)),
        latest_telemetry: Arc::new(RwLock::new(None)),
        latest_media: Arc::new(RwLock::new(None)),
        latest_media_json: Arc::new(RwLock::new(None)),
        latest_discord: Arc::new(RwLock::new(None)),
        latest_discord_json: Arc::new(RwLock::new(None)),
        latest_audio: Arc::new(RwLock::new((None, None))),
        audio_epoch: Arc::new(AtomicU64::new(0)),
        audio_in_flight: Arc::new(AtomicUsize::new(0)),
        connected_decks: Arc::new(AtomicUsize::new(0)),
        game_mode: Arc::new(AtomicBool::new(false)),
        peers: Arc::new(RwLock::new(HashMap::new())),
        config: Arc::new(RwLock::new(load_or_create_config())),
    });

    // 1. Background mDNS auto-discovery mesh
    spawn_mdns_mesh(host.clone(), port, state.peers.clone());

    // 2. Background Discord 2-way state poller (macOS native Accessibility; zero overhead on Windows)
    #[cfg(target_os = "macos")]
    {
        let discord_state = state.clone();
        tokio::spawn(async move {
            loop {
                let current = tokio::task::spawn_blocking(fetch_discord_state)
                    .await
                    .unwrap_or_else(|_| idle_discord());
                publish_discord_state(&discord_state, current);
                tokio::time::sleep(Duration::from_millis(850)).await;
            }
        });
    }

    // 3. Background Now Playing poller (paused automatically during Windows Game Mode)
    let media_state = state.clone();
    tokio::spawn(async move {
        loop {
            if media_state.game_mode.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_secs(3)).await;
                continue;
            }
            let current = tokio::task::spawn_blocking(fetch_now_playing)
                .await
                .unwrap_or_else(|_| idle_media());
            publish_media_state(&media_state, current);
            tokio::time::sleep(Duration::from_millis(1200)).await;
        }
    });

    // 4. Background system telemetry + live running apps + epoch-guarded macOS audio state loop
    let telemetry_state = state.clone();
    tokio::spawn(async move {
        let mut sys = System::new_all().expect("Failed to initialize sysinfo");
        let mut disks = Disks::new_with_refreshed_list().ok();
        let mut networks = Networks::new_with_refreshed_list().ok();

        let os = std::env::consts::OS;
        let mut tick: u64 = 0;
        let mut cached_disk = (0.0f32, 0.0f32);
        let mut cached_procs: Vec<ProcessInfo> = Vec::new();
        let mut cached_running_apps: Vec<String> = Vec::new();

        loop {
            let active_app = get_active_app(&mut sys);
            let in_game = is_heavy_game(&active_app);
            telemetry_state.game_mode.store(in_game, Ordering::Relaxed);

            sys.refresh_cpu_usage();
            sys.refresh_memory();

            let (mut net_rx_kbps, mut net_tx_kbps) = (0.0f32, 0.0f32);
            if !in_game {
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
                        let primary = d
                            .iter()
                            .find(|dk| {
                                let mp = dk.mount_point().to_string_lossy();
                                mp == "/" || mp.starts_with("C:")
                            })
                            .or_else(|| d.iter().max_by_key(|dk| dk.total_space()));

                        if let Some(dk) = primary {
                            let total = dk.total_space() as f64 / 1_073_741_824.0;
                            let used = (dk.total_space().saturating_sub(dk.available_space()))
                                as f64
                                / 1_073_741_824.0;
                            cached_disk = (
                                (used * 10.0).round() as f32 / 10.0,
                                (total * 10.0).round() as f32 / 10.0,
                            );
                        }
                    }
                }

                if tick % 2 == 0 {
                    sys.refresh_processes(ProcessesToUpdate::All, true);
                    cached_running_apps = detect_running_apps(&sys);

                    if telemetry_state.audio_in_flight.load(Ordering::SeqCst) == 0 {
                        let epoch_before = telemetry_state.audio_epoch.load(Ordering::SeqCst);
                        let fetched = tokio::task::spawn_blocking(fetch_audio_state)
                            .await
                            .unwrap_or((None, None));
                        if telemetry_state.audio_epoch.load(Ordering::SeqCst) == epoch_before
                            && telemetry_state.audio_in_flight.load(Ordering::SeqCst) == 0
                        {
                            if let Ok(mut guard) = telemetry_state.latest_audio.write() {
                                *guard = fetched;
                            }
                        }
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
                    cached_procs = procs;
                }
            }

            let running_apps = if in_game {
                vec!["valorant".to_string()]
            } else {
                cached_running_apps.clone()
            };

            let (audio_volume, audio_muted) =
                if telemetry_state.audio_in_flight.load(Ordering::SeqCst) > 0 {
                    (None, None)
                } else {
                    telemetry_state
                        .latest_audio
                        .read()
                        .map(|g| *g)
                        .unwrap_or((None, None))
                };

            let event = TelemetryEvent {
                event_type: "telemetry",
                host: telemetry_state.host.clone(),
                os,
                active_app,
                game_mode: in_game,
                audio_volume,
                audio_muted,
                running_apps,
                cpu_pct: (sys.global_cpu_usage() * 10.0).round() / 10.0,
                ram_used_gb: ((sys.used_memory() as f64 / 1_073_741_824.0) * 10.0).round() as f32
                    / 10.0,
                ram_total_gb: ((sys.total_memory() as f64 / 1_073_741_824.0) * 10.0).round() as f32
                    / 10.0,
                disk_used_gb: cached_disk.0,
                disk_total_gb: cached_disk.1,
                net_rx_kbps,
                net_tx_kbps,
                uptime_secs: System::uptime().unwrap_or(0),
                top_procs: if in_game { Vec::new() } else { cached_procs.clone() },
            };

            if let Ok(mut guard) = telemetry_state.latest_telemetry.write() {
                *guard = Some(event.clone());
            }
            if let Ok(json) = serde_json::to_string(&event) {
                let _ = telemetry_state.tx.send(json);
            }
            tick = tick.wrapping_add(1);
            tokio::time::sleep(Duration::from_secs(if in_game { 2 } else { 1 })).await;
        }
    });

    // 5. Bind HTTP + WebSocket + Embedded Deck UI server
    let app = Router::new()
        .route("/ws", get(ws_handler))
        .route("/api/bootstrap", get(bootstrap_handler))
        .route("/api/action/{id}", post(webhook_action))
        .route("/api/upload", post(upload_file))
        .fallback(static_handler)
        .layer(DefaultBodyLimit::max(512 * 1024 * 1024))
        .layer(CorsLayer::permissive())
        .with_state(state.clone());

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("Port {port} unavailable: {e}"))?;

    tokio::spawn(async move {
        if let Err(e) = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        {
            eprintln!("[agent] Server exited: {e}");
        }
    });

    Ok(AgentHandle { state })
}

pub async fn run_cli(port: u16) {
    let handle = start_agent(port)
        .await
        .expect("Failed to start GlassDeck agent");
    let snap = handle.snapshot();
    println!("================================================");
    println!(" GlassDeck Agent v{} LIVE ({})", snap.version, snap.os);
    println!(" Deck UI   : {}", snap.http_url);
    println!(" WebSocket : {}", snap.ws_url);
    println!(" mDNS Mesh : {MDNS_SERVICE_TYPE}");
    println!("================================================");
    let _ = tokio::signal::ctrl_c().await;
}