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

export interface GodotStats {
  scene: string;
  fps: number;
  nodes: number;
  playing: boolean;
  updatedAt: number;
}

const DEFAULT_MAC = `ws://${window.location.hostname}:8765/ws`;

function wsToUploadUrl(wsUrl: string): string | null {
  if (!wsUrl) return null;
  return wsUrl.replace(/^ws(s?):\/\//, 'http$1://').replace(/\/ws\/?$/, '/api/upload');
}

export function useDualHost() {
  const [urls, setUrls] = useState<Record<HostKey, string>>(() => ({
    mac: localStorage.getItem('gd_mac_url') || DEFAULT_MAC,
    win: localStorage.getItem('gd_win_url') || '',
  }));

  const [status, setStatus] = useState<Record<HostKey, boolean>>({ mac: false, win: false });
  const [telemetry, setTelemetry] = useState<Record<HostKey, Telemetry | null>>({ mac: null, win: null });
  const [media, setMedia] = useState<Record<HostKey, MediaInfo | null>>({ mac: null, win: null });
  const [godotStats, setGodotStats] = useState<Record<HostKey, GodotStats | null>>({ mac: null, win: null });
  const [cpuHistory, setCpuHistory] = useState<Record<HostKey, number[]>>({
    mac: Array(24).fill(0),
    win: Array(24).fill(0),
  });
  const [clipboardText, setClipboardText] = useState<string>('');
  const [uploading, setUploading] = useState<boolean>(false);
  const [toast, setToast] = useState<string | null>(null);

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

    const connect = (key: HostKey, url: string) => {
      if (!url || !active) return;
      try {
        const ws = new WebSocket(url);
        socketsRef.current[key] = ws;

        ws.onopen = () => {
          if (active) setStatus((s) => ({ ...s, [key]: true }));
        };

        ws.onmessage = (event) => {
          if (!active) return;
          try {
            const data = JSON.parse(event.data);
            if (data.type === 'telemetry') {
              setTelemetry((t) => ({ ...t, [key]: data }));
              setCpuHistory((h) => ({
                ...h,
                [key]: [...h[key].slice(1), data.cpu_pct],
              }));
            } else if (data.type === 'media') {
              setMedia((m) => ({ ...m, [key]: data }));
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
          socketsRef.current[key] = null;
          timers[key] = window.setTimeout(() => connect(key, url), 2500);
        };

        ws.onerror = () => ws.close();
      } catch {
        setStatus((s) => ({ ...s, [key]: false }));
      }
    };

    connect('mac', urls.mac);
    connect('win', urls.win);

    return () => {
      active = false;
      (['mac', 'win'] as HostKey[]).forEach((k) => {
        if (timers[k]) clearTimeout(timers[k]);
        socketsRef.current[k]?.close();
        socketsRef.current[k] = null;
      });
    };
  }, [urls.mac, urls.win, showToast]);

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
        const res = await fetch(endpoint, { method: 'POST', body: form });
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
    [urls, showToast]
  );

  return {
    urls,
    updateUrl,
    status,
    telemetry,
    media,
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