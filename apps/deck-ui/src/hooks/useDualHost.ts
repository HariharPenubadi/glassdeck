import { useEffect, useRef, useState, useCallback } from 'react';

export type HostKey = 'mac' | 'win';
export type TargetMode = 'mac' | 'win' | 'both';

export interface ProcessInfo {
  pid: number;
  name: string;
  cpu_pct: number;
  mem_mb: number;
}

export interface Telemetry {
  host: string;
  os: string;
  active_app: string;
  game_mode?: boolean;
  audio_volume?: number | null;
  audio_muted?: boolean | null;
  running_apps?: string[];
  cpu_pct: number;
  ram_used_gb: number;
  ram_total_gb: number;
  disk_used_gb: number;
  disk_total_gb: number;
  net_rx_kbps: number;
  net_tx_kbps: number;
  uptime_secs: number;
  top_procs: ProcessInfo[];
}

export interface MediaInfo {
  active: boolean;
  title: string;
  artist: string;
  album: string;
  app: string;
  playing: boolean;
  artwork: string | null;
}

export interface DiscordState {
  running: boolean;
  in_voice: boolean;
  muted: boolean;
  deafened: boolean;
  synced: boolean;
}

export interface GodotStats {
  scene: string;
  fps: number;
  nodes: number;
  playing: boolean;
  updatedAt: number;
}

interface BootstrapPayload {
  self_os: string;
  self_ws: string;
  peers: Array<{
    os: string;
    ws_url: string;
  }>;
}

const DEFAULT_ORIGIN_WS = `ws://${window.location.hostname}:8765/ws`;

function readInitialPairState(): {
  urls: Record<HostKey, string>;
  tokens: Record<HostKey, string>;
  pairedFromUrl: boolean;
} {
  const params = new URLSearchParams(window.location.search);
  const qMac = params.get('mac')?.trim() || '';
  const qWin = params.get('win')?.trim() || '';
  const qMacToken = params.get('mac_token')?.trim();
  const qWinToken = params.get('win_token')?.trim();

  let pairedFromUrl = false;
  if (qMac) {
    localStorage.setItem('gd_mac_url', qMac);
    pairedFromUrl = true;
  }
  if (qWin) {
    localStorage.setItem('gd_win_url', qWin);
    pairedFromUrl = true;
  }
  if (qMacToken !== undefined) {
    localStorage.setItem('gd_mac_token', qMacToken);
    pairedFromUrl = true;
  }
  if (qWinToken !== undefined) {
    localStorage.setItem('gd_win_token', qWinToken);
    pairedFromUrl = true;
  }

  if (pairedFromUrl) {
    window.history.replaceState({}, '', window.location.pathname);
  }

  return {
    urls: {
      mac: localStorage.getItem('gd_mac_url') || DEFAULT_ORIGIN_WS,
      win: localStorage.getItem('gd_win_url') || '',
    },
    tokens: {
      mac: localStorage.getItem('gd_mac_token') || '',
      win: localStorage.getItem('gd_win_token') || '',
    },
    pairedFromUrl,
  };
}

function appendToken(rawUrl: string, token: string): string {
  if (!rawUrl || !token) return rawUrl;
  try {
    const parsed = new URL(rawUrl);
    if (!parsed.searchParams.has('token')) {
      parsed.searchParams.set('token', token);
    }
    return parsed.toString();
  } catch {
    return rawUrl;
  }
}

function wsToUploadUrl(wsUrl: string): string | null {
  if (!wsUrl) return null;
  return wsUrl.replace(/^ws(s?):\/\//, 'http$1://').replace(/\/ws(\?.*)?$/, '/api/upload');
}

export function useDualHost() {
  const initialRef = useRef(readInitialPairState());

  const [urls, setUrls] = useState<Record<HostKey, string>>(initialRef.current.urls);
  const [tokens, setTokens] = useState<Record<HostKey, string>>(initialRef.current.tokens);
  const [status, setStatus] = useState<Record<HostKey, boolean>>({ mac: false, win: false });
  const [telemetry, setTelemetry] = useState<Record<HostKey, Telemetry | null>>({ mac: null, win: null });
  const [media, setMedia] = useState<Record<HostKey, MediaInfo | null>>({ mac: null, win: null });
  const [discord, setDiscord] = useState<Record<HostKey, DiscordState | null>>({ mac: null, win: null });
  const [godotStats, setGodotStats] = useState<Record<HostKey, GodotStats | null>>({ mac: null, win: null });
  const [cpuHistory, setCpuHistory] = useState<Record<HostKey, number[]>>({
    mac: Array(24).fill(0),
    win: Array(24).fill(0),
  });
  const [clipboardText, setClipboardText] = useState<string>('');
  const [uploading, setUploading] = useState<boolean>(false);
  const [toast, setToast] = useState<string | null>(
    initialRef.current.pairedFromUrl ? 'GlassDeck mesh paired' : null
  );

  const socketsRef = useRef<Record<HostKey, WebSocket | null>>({ mac: null, win: null });
  const toastTimer = useRef<number | undefined>(undefined);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    if (toastTimer.current) clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 2600);
  }, []);

  const updateUrl = useCallback((key: HostKey, url: string) => {
    const clean = url.trim();
    localStorage.setItem(key === 'mac' ? 'gd_mac_url' : 'gd_win_url', clean);
    setUrls((prev) => ({ ...prev, [key]: clean }));
  }, []);

  const updateToken = useCallback((key: HostKey, token: string) => {
    const clean = token.trim();
    localStorage.setItem(key === 'mac' ? 'gd_mac_token' : 'gd_win_token', clean);
    setTokens((prev) => ({ ...prev, [key]: clean }));
  }, []);

  useEffect(() => {
    let cancelled = false;
    const bootstrap = async () => {
      try {
        const res = await fetch('/api/bootstrap', { cache: 'no-store' });
        if (!res.ok || cancelled) return;
        const data: BootstrapPayload = await res.json();

        let discoveredMac = '';
        let discoveredWin = '';

        if (data.self_os === 'macos') discoveredMac = data.self_ws;
        if (data.self_os === 'windows') discoveredWin = data.self_ws;

        for (const peer of data.peers || []) {
          if (peer.os === 'macos' && !discoveredMac) discoveredMac = peer.ws_url;
          if (peer.os === 'windows' && !discoveredWin) discoveredWin = peer.ws_url;
        }

        setUrls((prev) => {
          const next = { ...prev };
          let changed = false;
          if (discoveredMac && discoveredMac !== prev.mac) {
            next.mac = discoveredMac;
            localStorage.setItem('gd_mac_url', discoveredMac);
            changed = true;
          }
          if (discoveredWin && discoveredWin !== prev.win) {
            next.win = discoveredWin;
            localStorage.setItem('gd_win_url', discoveredWin);
            changed = true;
          }
          return changed ? next : prev;
        });
      } catch {
        // Offline or Vite dev server
      }
    };
    bootstrap();
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    let lock: WakeLockSentinel | null = null;
    const acquire = async () => {
      try {
        if ('wakeLock' in navigator && document.visibilityState === 'visible') {
          lock = await navigator.wakeLock.request('screen');
        }
      } catch {
        // Requires HTTPS or gesture on some browsers
      }
    };
    acquire();
    document.addEventListener('visibilitychange', acquire);
    return () => {
      document.removeEventListener('visibilitychange', acquire);
      lock?.release().catch(() => {});
    };
  }, []);

  useEffect(() => {
    const id = window.setInterval(() => {
      const cutoff = Date.now() - 4000;
      setGodotStats((prev) => {
        const next = { ...prev };
        let changed = false;
        (['mac', 'win'] as HostKey[]).forEach((k) => {
          if (next[k] && next[k]!.updatedAt < cutoff) {
            next[k] = null;
            changed = true;
          }
        });
        return changed ? next : prev;
      });
    }, 2000);
    return () => clearInterval(id);
  }, []);

  useEffect(() => {
    const timers: Record<HostKey, number | undefined> = { mac: undefined, win: undefined };
    let active = true;

    const connect = (key: HostKey, rawUrl: string, token: string) => {
      if (!rawUrl || !active) return;
      const finalUrl = appendToken(rawUrl, token);
      try {
        const ws = new WebSocket(finalUrl);
        socketsRef.current[key] = ws;

        ws.onopen = () => {
          if (active) setStatus((s) => ({ ...s, [key]: true }));
        };

        ws.onmessage = (event) => {
          if (!active) return;
          try {
            const data = JSON.parse(event.data);
            if (data.type === 'telemetry') {
              const safeCpu = Number.isFinite(data.cpu_pct) ? data.cpu_pct : 0;
              setTelemetry((t) => {
                const prev = t[key];
                const safeTelemetry: Telemetry = {
                  ...data,
                  audio_volume:
                    typeof data.audio_volume === 'number'
                      ? data.audio_volume
                      : (prev?.audio_volume ?? null),
                  audio_muted:
                    typeof data.audio_muted === 'boolean'
                      ? data.audio_muted
                      : (prev?.audio_muted ?? null),
                  running_apps: Array.isArray(data.running_apps) ? data.running_apps : [],
                  cpu_pct: safeCpu,
                  ram_used_gb: Number.isFinite(data.ram_used_gb) ? data.ram_used_gb : 0,
                  ram_total_gb: Number.isFinite(data.ram_total_gb) ? data.ram_total_gb : 0,
                  disk_used_gb: Number.isFinite(data.disk_used_gb) ? data.disk_used_gb : 0,
                  disk_total_gb: Number.isFinite(data.disk_total_gb) ? data.disk_total_gb : 0,
                  net_rx_kbps: Number.isFinite(data.net_rx_kbps) ? data.net_rx_kbps : 0,
                  net_tx_kbps: Number.isFinite(data.net_tx_kbps) ? data.net_tx_kbps : 0,
                  uptime_secs: Number.isFinite(data.uptime_secs) ? data.uptime_secs : 0,
                  top_procs: Array.isArray(data.top_procs) ? data.top_procs : [],
                };
                return { ...t, [key]: safeTelemetry };
              });
              setCpuHistory((h) => ({
                ...h,
                [key]: [...h[key].slice(1), safeCpu],
              }));
            } else if (data.type === 'audio_state') {
              setTelemetry((t) => {
                const prev = t[key];
                if (!prev) return t;
                return {
                  ...t,
                  [key]: {
                    ...prev,
                    audio_volume: typeof data.volume === 'number' ? data.volume : prev.audio_volume,
                    audio_muted: typeof data.muted === 'boolean' ? data.muted : prev.audio_muted,
                  },
                };
              });
            } else if (data.type === 'media') {
              setMedia((m) => ({ ...m, [key]: data }));
            } else if (data.type === 'discord_state') {
              setDiscord((d) => ({
                ...d,
                [key]: {
                  running: Boolean(data.running),
                  in_voice: Boolean(data.in_voice),
                  muted: Boolean(data.muted),
                  deafened: Boolean(data.deafened),
                  synced: Boolean(data.synced),
                },
              }));
            } else if (data.type === 'godot_stats') {
              setGodotStats((g) => ({
                ...g,
                [key]: {
                  scene: data.scene,
                  fps: data.fps,
                  nodes: data.nodes,
                  playing: data.playing,
                  updatedAt: Date.now(),
                },
              }));
            } else if (data.type === 'clipboard') {
              setClipboardText(data.text || '');
            } else if (data.type === 'toast') {
              showToast(data.message);
            }
          } catch {
            // ignore
          }
        };

        ws.onclose = () => {
          if (!active) return;
          setStatus((s) => ({ ...s, [key]: false }));
          setMedia((m) => ({ ...m, [key]: null }));
          setDiscord((d) => ({ ...d, [key]: null }));
          socketsRef.current[key] = null;
          timers[key] = window.setTimeout(() => connect(key, rawUrl, token), 2500);
        };

        ws.onerror = () => ws.close();
      } catch {
        setStatus((s) => ({ ...s, [key]: false }));
      }
    };

    connect('mac', urls.mac, tokens.mac);
    connect('win', urls.win, tokens.win);

    return () => {
      active = false;
      (['mac', 'win'] as HostKey[]).forEach((k) => {
        if (timers[k]) clearTimeout(timers[k]);
        socketsRef.current[k]?.close();
        socketsRef.current[k] = null;
      });
    };
  }, [urls.mac, urls.win, tokens.mac, tokens.win, showToast]);

  const sendPayload = useCallback((target: TargetMode, payload: object) => {
    const raw = JSON.stringify(payload);
    const keys: HostKey[] = target === 'both' ? ['mac', 'win'] : [target];
    keys.forEach((k) => {
      const ws = socketsRef.current[k];
      if (ws && ws.readyState === WebSocket.OPEN) {
        ws.send(raw);
      }
    });
  }, []);

  const uploadFiles = useCallback(
    async (host: HostKey, files: FileList | null) => {
      if (!files || files.length === 0) return;
      const endpoint = wsToUploadUrl(urls[host]);
      if (!endpoint) {
        showToast(`No ${host.toUpperCase()} agent URL set`);
        return;
      }
      setUploading(true);
      try {
        const form = new FormData();
        Array.from(files).forEach((f) => form.append('file', f, f.name));
        const headers: Record<string, string> = {};
        if (tokens[host]) {
          headers['x-glassdeck-token'] = tokens[host];
        }
        const res = await fetch(endpoint, { method: 'POST', body: form, headers });
        if (res.ok) {
          showToast(`Dropped ${files.length} clip(s) -> ${host.toUpperCase()} Inbox`);
        } else {
          showToast('Upload failed');
        }
      } catch {
        showToast(`Could not reach ${host.toUpperCase()} agent`);
      } finally {
        setUploading(false);
      }
    },
    [urls, tokens, showToast]
  );

  return {
    urls,
    updateUrl,
    tokens,
    updateToken,
    status,
    telemetry,
    media,
    discord,
    godotStats,
    cpuHistory,
    clipboardText,
    setClipboardText,
    uploading,
    toast,
    showToast,
    uploadFiles,
    trigger: (target: TargetMode, id: string) => sendPayload(target, { type: 'action', id }),
    launch: (target: TargetMode, app: string) => sendPayload(target, { type: 'launch', target: app }),
    killProcess: (host: HostKey, pid: number) => sendPayload(host, { type: 'kill_process', pid }),
    pullClipboard: (host: HostKey) => sendPayload(host, { type: 'get_clipboard' }),
    pushClipboard: (target: TargetMode, text: string, paste = false) =>
      sendPayload(target, { type: 'set_clipboard', text, paste }),
    packPrompt: (target: TargetMode, preset: string, open_url?: string) =>
      sendPayload(target, { type: 'pack_prompt', preset, open_url }),
    saveNote: (target: TargetMode, tag: string, text: string) =>
      sendPayload(target, { type: 'save_note', tag, text }),
  };
}