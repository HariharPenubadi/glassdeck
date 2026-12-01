import { useEffect, useRef, useState, useCallback } from 'react';

export type HostKey = 'mac' | 'win';
export type TargetMode = 'mac' | 'win' | 'both';

export interface Telemetry {
  host: string;
  os: string;
  cpu_pct: number;
  ram_used_gb: number;
  ram_total_gb: number;
}

export interface HostState {
  url: string;
  connected: boolean;
  telemetry: Telemetry | null;
}

const DEFAULT_MAC = `ws://${window.location.hostname}:8765/ws`;

export function useDualHost() {
  const [urls, setUrls] = useState<Record<HostKey, string>>(() => ({
    mac: localStorage.getItem('gd_mac_url') || DEFAULT_MAC,
    win: localStorage.getItem('gd_win_url') || '',
  }));

  const [status, setStatus] = useState<Record<HostKey, boolean>>({
    mac: false,
    win: false,
  });

  const [telemetry, setTelemetry] = useState<Record<HostKey, Telemetry | null>>({
    mac: null,
    win: null,
  });

  const socketsRef = useRef<Record<HostKey, WebSocket | null>>({
    mac: null,
    win: null,
  });

  const updateUrl = useCallback((key: HostKey, url: string) => {
    const clean = url.trim();
    localStorage.setItem(key === 'mac' ? 'gd_mac_url' : 'gd_win_url', clean);
    setUrls((prev) => ({ ...prev, [key]: clean }));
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
          try {
            const data = JSON.parse(event.data);
            if (data.type === 'telemetry' && active) {
              setTelemetry((t) => ({ ...t, [key]: data }));
            }
          } catch {
            // ignore malformed frames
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
  }, [urls.mac, urls.win]);

  const trigger = useCallback((target: TargetMode, actionId: string) => {
    const payload = JSON.stringify({ type: 'action', id: actionId });
    const keys: HostKey[] = target === 'both' ? ['mac', 'win'] : [target];
    keys.forEach((k) => {
      const ws = socketsRef.current[k];
      if (ws && ws.readyState === WebSocket.OPEN) {
        ws.send(payload);
      }
    });
  }, []);

  return { urls, updateUrl, status, telemetry, trigger };
}