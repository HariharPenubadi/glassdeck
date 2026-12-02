export interface DiscoveredPeer {
    id: string;
    host: string;
    os: string;
    ip: string;
    port: number;
    ws_url: string;
    http_url: string;
    last_seen_ms: number;
  }
  
  export interface TelemetryEvent {
    host: string;
    os: string;
    active_app: string;
    game_mode: boolean;
    cpu_pct: number;
    ram_used_gb: number;
    ram_total_gb: number;
    disk_used_gb: number;
    disk_total_gb: number;
    net_rx_kbps: number;
    net_tx_kbps: number;
    uptime_secs: number;
  }
  
  export interface GodotStatsEvent {
    scene: string;
    fps: number;
    nodes: number;
    playing: boolean;
  }
  
  export interface DiscordStateEvent {
    running: boolean;
    in_voice: boolean;
    muted: boolean;
    deafened: boolean;
    synced: boolean;
  }
  
  export interface AgentSnapshot {
    version: string;
    host: string;
    os: string;
    lan_ip: string;
    port: number;
    http_url: string;
    ws_url: string;
    connected_decks: number;
    godot_connected: boolean;
    godot_stats: GodotStatsEvent | null;
    telemetry: TelemetryEvent | null;
    discord: DiscordStateEvent | null;
    peers: DiscoveredPeer[];
    lan_lock: boolean;
    token: string;
    accessibility_granted: boolean;
    embedded_ui_ready: boolean;
    data_dir: string;
  }
  
  export interface HubStatus {
    ok: boolean;
    error: string | null;
    snapshot: AgentSnapshot | null;
    autostart: boolean;
    pinned: boolean;
  }