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

const DEFAULT_MAC = `ws://${window.location.hostname}:8765/ws`;

export function useDualHost() {
  const [urls, setUrls] = useState<Record<HostKey, string>>(() => ({
    mac: localStorage.getItem('gd_mac_url') || DEFAULT_MAC,
    win: localStorage.getItem('gd_win_url') || '',
  }));

  const [status, setStatus] = useState<Record<HostKey, boolean>>({ mac: false, win: false });
  const [telemetry, setTelemetry] = useState<Record<HostKey, Telemetry | null>>({ mac: null, win: null });
  const [cpuHistory, setCpuHistory] = useState<Record<HostKey, number[]>>({
    mac: Array(24).fill(0),
    win: Array(24).fill(0),
  });
  const [clipboardText, setClipboardText] = useState<string>('');
  const [toast, setToast] = useState<string | null>(null);

  const socketsRef = useRef<Record<HostKey, WebSocket | null>>({ mac: null, win: null });
  const toastTimer = useRef<number | undefined>(undefined);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    if (toastTimer.current) clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 2400);
  }, []);

  const updateUrl = useCallback((key: HostKey, url: string) => {
    const clean = url.trim();
    localStorage.setItem(key === 'mac' ? 'gd_mac_url' : 'gd_win_url', clean);
    setUrls((prev) => ({ ...prev, [key]: clean }));
  }, []);

  // Screen Wake Lock (keeps iPhone/Android awake on desk stand when supported)
  useEffect(() => {
    let lock: WakeLockSentinel | null = null;
    const acquire = async () => {
      try {
        if ('wakeLock' in navigator && document.visibilityState === 'visible') {
          lock = await navigator.wakeLock.request('screen');
        }
      } catch {
        // Requires HTTPS or user gesture on some browsers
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

  return {
    urls,
    updateUrl,
    status,
    telemetry,
    cpuHistory,
    clipboardText,
    setClipboardText,
    toast,
    showToast,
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