import { useEffect, useState, useCallback, useMemo } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { motion, AnimatePresence } from 'motion/react';
import QRCode from 'qrcode';
import {
  Pin,
  Power,
  Minus,
  Laptop,
  Monitor,
  Smartphone,
  QrCode,
  ExternalLink,
  FolderOpen,
  FileText,
  Gamepad2,
  Headphones,
  Crosshair,
  Shield,
  ShieldAlert,
  Copy,
  Check,
  RefreshCw,
  Wifi,
  AlertTriangle,
  SlidersHorizontal,
  ArrowUpRight,
} from 'lucide-react';
import type { HubStatus, AgentSnapshot } from './types';

type HubTab = 'overview' | 'pair' | 'system';

function buildPairingInfo(snap: AgentSnapshot) {
  const macPeer = snap.peers.find((p) => p.os === 'macos');
  const winPeer = snap.peers.find((p) => p.os === 'windows');

  const macWs = snap.os === 'macos' ? snap.ws_url : macPeer?.ws_url || '';
  const winWs = snap.os === 'windows' ? snap.ws_url : winPeer?.ws_url || '';

  const baseHttp = snap.os === 'macos' ? snap.http_url : macPeer?.http_url || snap.http_url;
  const params = new URLSearchParams();
  if (macWs) params.set('mac', macWs);
  if (winWs) params.set('win', winWs);
  if (snap.lan_lock && snap.token) {
    if (snap.os === 'macos') params.set('mac_token', snap.token);
    if (snap.os === 'windows') params.set('win_token', snap.token);
  }

  const query = params.toString();
  return {
    url: query ? `${baseHttp}/?${query}` : baseHttp,
    macWs,
    winWs,
    dualHost: Boolean(macWs && winWs),
  };
}

function ToggleSwitch({
  checked,
  disabled,
  onChange,
}: {
  checked: boolean;
  disabled?: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`relative w-10 h-5.5 rounded-full transition-colors cursor-pointer disabled:opacity-40 shrink-0 ${
        checked ? 'bg-white' : 'bg-white/[0.1] border border-white/[0.14]'
      }`}
    >
      <motion.span
        layout
        transition={{ type: 'spring', stiffness: 700, damping: 36 }}
        className={`absolute top-0.5 h-4.5 w-4.5 rounded-full ${
          checked ? 'right-0.5 bg-black' : 'left-0.5 bg-zinc-400'
        }`}
      />
    </button>
  );
}

export default function App() {
  const [hub, setHub] = useState<HubStatus | null>(null);
  const [tab, setTab] = useState<HubTab>('overview');
  const [qrUrl, setQrUrl] = useState<string>('');
  const [copied, setCopied] = useState(false);
  const [busy, setBusy] = useState(false);

  const poll = useCallback(async () => {
    try {
      const next = await invoke<HubStatus>('get_hub_status');
      setHub(next);
    } catch {
      // ignore during startup
    }
  }, []);

  useEffect(() => {
    poll();
    const id = window.setInterval(poll, 1200);
    return () => clearInterval(id);
  }, [poll]);

  const snap = hub?.snapshot ?? null;

  const pairing = useMemo(() => (snap ? buildPairingInfo(snap) : null), [snap]);

  useEffect(() => {
    if (!pairing?.url) return;
    let active = true;
    QRCode.toDataURL(pairing.url, {
      width: 224,
      margin: 1,
      errorCorrectionLevel: 'M',
      color: { dark: '#050506', light: '#ffffff' },
    })
      .then((dataUrl) => {
        if (active) setQrUrl(dataUrl);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [pairing?.url]);

  const copyPairUrl = async () => {
    if (!pairing?.url) return;
    try {
      await invoke('copy_to_clipboard', { text: pairing.url });
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      try {
        await navigator.clipboard.writeText(pairing.url);
        setCopied(true);
        window.setTimeout(() => setCopied(false), 1800);
      } catch {
        // clipboard unavailable
      }
    }
  };

  const togglePin = async () => {
    const next = !(hub?.pinned ?? false);
    const updated = await invoke<boolean>('set_pinned', { pinned: next });
    setHub((prev) => (prev ? { ...prev, pinned: updated } : prev));
  };

  const toggleAutostart = async (next: boolean) => {
    setBusy(true);
    try {
      const updated = await invoke<boolean>('set_autostart', { enabled: next });
      setHub((prev) => (prev ? { ...prev, autostart: updated } : prev));
    } finally {
      setBusy(false);
    }
  };

  const toggleLanLock = async (next: boolean) => {
    setBusy(true);
    try {
      const updatedSnap = await invoke<AgentSnapshot>('set_lan_lock', { enabled: next });
      setHub((prev) => (prev ? { ...prev, snapshot: updatedSnap } : prev));
    } finally {
      setBusy(false);
    }
  };

  const handleRotateToken = async () => {
    setBusy(true);
    try {
      const updatedSnap = await invoke<AgentSnapshot>('rotate_token');
      setHub((prev) => (prev ? { ...prev, snapshot: updatedSnap } : prev));
    } finally {
      setBusy(false);
    }
  };

  const openTarget = (target: string) => {
    invoke('open_target', { target }).catch(() => {});
  };

  const tele = snap?.telemetry ?? null;
  const ramPct =
    tele && tele.ram_total_gb > 0
      ? Math.min(100, (tele.ram_used_gb / tele.ram_total_gb) * 100)
      : 0;
  const isMac = snap?.os === 'macos';

  return (
    <div className="hub-chassis relative h-full w-full rounded-[22px] overflow-hidden flex flex-col">
      <div className="studio-grain pointer-events-none fixed inset-0 z-0" />

      {/* TOP DRAG HEADER BAR */}
      <header
        data-tauri-drag-region
        className="relative z-10 flex items-center justify-between px-4 pt-3.5 pb-2.5 shrink-0 cursor-grab active:cursor-grabbing"
      >
        <div data-tauri-drag-region className="flex items-center gap-2">
          <span
            className={`h-2 w-2 rounded-full ${
              hub?.ok
                ? 'bg-white shadow-[0_0_10px_rgba(255,255,255,0.95)]'
                : 'bg-zinc-600'
            }`}
          />
          <span
            data-tauri-drag-region
            className="text-[13px] font-semibold tracking-[-0.02em] text-white"
          >
            GLASSDECK
          </span>
          <span className="px-1.5 py-0.5 rounded-md bg-white/[0.07] border border-white/[0.09] font-mono text-[9.5px] text-zinc-400">
            v{snap?.version || '0.5.0'}
          </span>
        </div>

        <div className="flex items-center gap-1">
          <button
            onClick={togglePin}
            title={hub?.pinned ? 'Unpin popover (auto-hide on click away)' : 'Pin popover open'}
            className={`p-1.5 rounded-lg border transition-colors cursor-pointer ${
              hub?.pinned
                ? 'bg-white text-black border-white'
                : 'bg-white/[0.04] border-white/[0.08] text-zinc-400 hover:text-white'
            }`}
          >
            <Pin className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={() => invoke('hide_window')}
            title="Hide to Menu Bar / Tray"
            className="p-1.5 rounded-lg bg-white/[0.04] border border-white/[0.08] text-zinc-400 hover:text-white cursor-pointer"
          >
            <Minus className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={() => invoke('quit_app')}
            title="Quit GlassDeck"
            className="p-1.5 rounded-lg bg-white/[0.04] border border-white/[0.08] text-zinc-400 hover:bg-white hover:text-black transition-colors cursor-pointer"
          >
            <Power className="w-3.5 h-3.5" />
          </button>
        </div>
      </header>

      {/* PRECISION 3-TAB SEGMENTED RAIL */}
      <div className="relative z-10 px-4 pb-3 shrink-0">
        <div className="surface-rail rounded-xl p-1 grid grid-cols-3 gap-1">
          {(
            [
              { id: 'overview', label: 'Overview', icon: <SlidersHorizontal className="w-3.5 h-3.5" /> },
              { id: 'pair', label: 'Pair QR', icon: <QrCode className="w-3.5 h-3.5" /> },
              { id: 'system', label: 'System', icon: <Shield className="w-3.5 h-3.5" /> },
            ] as { id: HubTab; label: string; icon: React.ReactNode }[]
          ).map((item) => {
            const active = tab === item.id;
            return (
              <button
                key={item.id}
                onClick={() => setTab(item.id)}
                className={`relative flex items-center justify-center gap-1.5 py-1.5 rounded-lg text-[11px] font-semibold tracking-tight transition-colors cursor-pointer ${
                  active ? 'text-black' : 'text-zinc-400 hover:text-zinc-200'
                }`}
              >
                {active && (
                  <motion.span
                    layoutId="hub-tab-pill"
                    transition={{ type: 'spring', stiffness: 520, damping: 36 }}
                    className="absolute inset-0 rounded-lg bg-white shadow-sm"
                  />
                )}
                <span className="relative z-10 flex items-center gap-1.5">
                  {item.icon}
                  {item.label}
                </span>
              </button>
            );
          })}
        </div>
      </div>

      {/* PORT CONFLICT BANNER (if CLI agent was left running) */}
      {hub && !hub.ok && (
        <div className="relative z-10 mx-4 mb-3 rounded-2xl bg-white/[0.07] border border-white/25 p-3 flex items-start gap-2.5">
          <AlertTriangle className="w-4 h-4 text-white shrink-0 mt-0.5" />
          <div className="text-[11px] leading-relaxed text-zinc-200">
            <div className="font-semibold text-white">Agent Port 8765 Occupied</div>
            <div className="font-mono text-[10px] text-zinc-400 mt-0.5">
              {hub.error || 'Close any terminal running glassdeck-agent and relaunch.'}
            </div>
          </div>
        </div>
      )}

      {/* MAIN CONTENT BODY */}
      <main className="relative z-10 flex-1 min-h-0 overflow-y-auto no-scrollbar px-4 pb-4">
        <AnimatePresence mode="wait">
          {/* 1. OVERVIEW TAB */}
          {tab === 'overview' && (
            <motion.div
              key="overview"
              initial={{ opacity: 0, y: 6 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -6 }}
              transition={{ duration: 0.14 }}
              className="flex flex-col gap-2.5 h-full"
            >
              {/* WORKSTATION HERO TELEMETRY */}
              <div className="surface-well rounded-2xl p-3.5 flex flex-col gap-2.5">
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2 min-w-0">
                    <div className="w-8 h-8 rounded-xl bg-white/[0.06] border border-white/[0.1] flex items-center justify-center shrink-0">
                      {isMac ? (
                        <Laptop className="w-4 h-4 text-white" />
                      ) : (
                        <Monitor className="w-4 h-4 text-white" />
                      )}
                    </div>
                    <div className="min-w-0">
                      <div className="text-[13px] font-semibold text-white truncate">
                        {snap?.host || 'Workstation'}
                      </div>
                      <div className="font-mono text-[10px] text-zinc-500 tabular truncate">
                        {snap ? `${snap.lan_ip}:${snap.port}` : 'Starting...'}
                      </div>
                    </div>
                  </div>

                  <div className="flex items-center gap-1.5 px-2 py-1 rounded-lg bg-white/[0.06] border border-white/[0.09] shrink-0">
                    <Smartphone className="w-3 h-3 text-zinc-300" />
                    <span className="font-mono text-[10px] font-semibold tabular text-white">
                      {snap?.connected_decks ?? 0}{' '}
                      {(snap?.connected_decks ?? 0) === 1 ? 'DECK' : 'DECKS'}
                    </span>
                  </div>
                </div>

                <div className="grid grid-cols-3 gap-2 pt-0.5 font-mono tabular">
                  <div className="rounded-xl bg-black/45 border border-white/[0.06] px-2.5 py-1.5">
                    <div className="text-[9px] uppercase text-zinc-500">CPU</div>
                    <div className="text-xs font-semibold text-white mt-0.5">
                      {tele ? `${tele.cpu_pct.toFixed(0)}%` : '--'}
                    </div>
                  </div>
                  <div className="rounded-xl bg-black/45 border border-white/[0.06] px-2.5 py-1.5">
                    <div className="text-[9px] uppercase text-zinc-500">RAM</div>
                    <div className="text-xs font-semibold text-zinc-200 mt-0.5">
                      {tele ? `${tele.ram_used_gb}G` : '--'}
                    </div>
                  </div>
                  <div className="rounded-xl bg-black/45 border border-white/[0.06] px-2.5 py-1.5">
                    <div className="text-[9px] uppercase text-zinc-500">DISK</div>
                    <div className="text-xs font-semibold text-zinc-300 mt-0.5">
                      {tele ? `${tele.disk_used_gb.toFixed(0)}G` : '--'}
                    </div>
                  </div>
                </div>

                <div className="h-[3px] rounded-full bg-white/[0.08] overflow-hidden">
                  <div
                    className="h-full bg-white transition-all duration-500"
                    style={{ width: `${ramPct}%` }}
                  />
                </div>
              </div>

              {/* LIVE BRIDGES ROW */}
              <div className="grid grid-cols-2 gap-2">
                <div className="surface-well rounded-2xl p-3 flex flex-col justify-between gap-1.5">
                  <div className="flex items-center justify-between">
                    <Gamepad2 className="w-3.5 h-3.5 text-zinc-300" />
                    <span
                      className={`h-1.5 w-1.5 rounded-full ${
                        snap?.godot_connected
                          ? 'bg-white shadow-[0_0_8px_#fff]'
                          : 'bg-zinc-700'
                      }`}
                    />
                  </div>
                  <div>
                    <div className="text-[11.5px] font-semibold text-white truncate">
                      {snap?.godot_stats ? snap.godot_stats.scene : 'Godot 4 Bridge'}
                    </div>
                    <div className="font-mono text-[9.5px] text-zinc-500 uppercase tabular mt-0.5">
                      {snap?.godot_stats
                        ? `${Math.round(snap.godot_stats.fps)} FPS · ${
                            snap.godot_stats.playing ? 'RUN' : 'EDIT'
                          }`
                        : 'Standby'}
                    </div>
                  </div>
                </div>

                {isMac ? (
                  <div className="surface-well rounded-2xl p-3 flex flex-col justify-between gap-1.5">
                    <div className="flex items-center justify-between">
                      <Headphones className="w-3.5 h-3.5 text-zinc-300" />
                      <span
                        className={`h-1.5 w-1.5 rounded-full ${
                          snap?.discord?.in_voice
                            ? 'bg-white shadow-[0_0_8px_#fff]'
                            : snap?.discord?.synced
                              ? 'bg-zinc-300'
                              : 'bg-zinc-700'
                        }`}
                      />
                    </div>
                    <div>
                      <div className="text-[11.5px] font-semibold text-white truncate">
                        Discord Sync
                      </div>
                      <div className="font-mono text-[9.5px] text-zinc-500 uppercase mt-0.5 truncate">
                        {!snap?.discord?.running
                          ? 'Offline'
                          : snap.discord.deafened
                            ? 'Deafened'
                            : snap.discord.muted
                              ? 'Mic Muted'
                              : snap.discord.in_voice
                                ? 'Voice Live'
                                : 'Synced'}
                      </div>
                    </div>
                  </div>
                ) : (
                  <div className="surface-well rounded-2xl p-3 flex flex-col justify-between gap-1.5">
                    <div className="flex items-center justify-between">
                      <Crosshair className="w-3.5 h-3.5 text-zinc-300" />
                      <span
                        className={`h-1.5 w-1.5 rounded-full ${
                          tele?.game_mode ? 'bg-white shadow-[0_0_8px_#fff]' : 'bg-zinc-700'
                        }`}
                      />
                    </div>
                    <div>
                      <div className="text-[11.5px] font-semibold text-white truncate">
                        FPS Guard
                      </div>
                      <div className="font-mono text-[9.5px] text-zinc-500 uppercase mt-0.5">
                        {tele?.game_mode ? 'Valorant · Active' : 'Auto Ready'}
                      </div>
                    </div>
                  </div>
                )}
              </div>

              {/* mDNS AUTO-DISCOVERED MESH PEERS */}
              <div className="surface-well rounded-2xl p-3 flex flex-col gap-2">
                <div className="flex items-center justify-between">
                  <span className="font-mono text-[9.5px] uppercase tracking-[0.14em] text-zinc-400">
                    LAN Mesh Peers
                  </span>
                  <span className="flex items-center gap-1 font-mono text-[9.5px] text-zinc-500">
                    <Wifi className="w-3 h-3" /> mDNS
                  </span>
                </div>

                {snap?.peers.length ? (
                  <div className="flex flex-col gap-1.5">
                    {snap.peers.map((peer) => (
                      <div
                        key={peer.id}
                        className="flex items-center justify-between gap-2 px-2.5 py-2 rounded-xl bg-white/[0.04] border border-white/[0.08]"
                      >
                        <div className="flex items-center gap-2 min-w-0">
                          {peer.os === 'macos' ? (
                            <Laptop className="w-3.5 h-3.5 text-zinc-300 shrink-0" />
                          ) : (
                            <Monitor className="w-3.5 h-3.5 text-zinc-300 shrink-0" />
                          )}
                          <div className="min-w-0">
                            <div className="text-[11.5px] font-semibold text-white truncate">
                              {peer.host}
                            </div>
                            <div className="font-mono text-[9.5px] text-zinc-500 tabular">
                              {peer.ip}:{peer.port}
                            </div>
                          </div>
                        </div>
                        <span className="h-1.5 w-1.5 rounded-full bg-white shadow-[0_0_8px_#fff] shrink-0" />
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="px-2.5 py-2 rounded-xl bg-black/35 border border-white/[0.05] font-mono text-[10px] text-zinc-500">
                    Scanning local Wi-Fi for second GlassDeck workstation...
                  </div>
                )}
              </div>

              {/* MACOS ACCESSIBILITY ALERT (only if missing) */}
              {isMac && snap && !snap.accessibility_granted && (
                <button
                  onClick={() => invoke('open_accessibility_settings')}
                  className="surface-key-white rounded-2xl px-3.5 py-2.5 flex items-center justify-between gap-2 cursor-pointer text-left"
                >
                  <div className="flex items-center gap-2.5 min-w-0">
                    <ShieldAlert className="w-4 h-4 text-black shrink-0" />
                    <div className="min-w-0">
                      <div className="text-[11.5px] font-semibold text-black">
                        Grant macOS Accessibility
                      </div>
                      <div className="font-mono text-[9.5px] text-black/60 truncate">
                        Required for Discord Sync & Shortcuts
                      </div>
                    </div>
                  </div>
                  <ArrowUpRight className="w-4 h-4 text-black shrink-0" />
                </button>
              )}

              {/* BOTTOM ACTION DOCK */}
              <div className="mt-auto grid grid-cols-4 gap-2 pt-1">
                <button
                  onClick={() => setTab('pair')}
                  className="col-span-2 surface-key-white rounded-2xl px-3 py-2.5 flex items-center justify-center gap-2 text-[11.5px] font-semibold cursor-pointer"
                >
                  <QrCode className="w-3.5 h-3.5" />
                  <span>Pair Mobile</span>
                </button>
                <button
                  onClick={() => snap && openTarget(snap.http_url)}
                  title="Open Deck UI in Browser"
                  className="surface-key rounded-2xl py-2.5 flex flex-col items-center justify-center gap-0.5 text-zinc-200 cursor-pointer"
                >
                  <ExternalLink className="w-3.5 h-3.5" />
                  <span className="font-mono text-[8.5px] uppercase text-zinc-400">Deck</span>
                </button>
                <button
                  onClick={() => openTarget('inbox')}
                  title="Open ~/GlassDeck/Inbox"
                  className="surface-key rounded-2xl py-2.5 flex flex-col items-center justify-center gap-0.5 text-zinc-200 cursor-pointer"
                >
                  <FolderOpen className="w-3.5 h-3.5" />
                  <span className="font-mono text-[8.5px] uppercase text-zinc-400">Inbox</span>
                </button>
              </div>
            </motion.div>
          )}

          {/* 2. PAIR QR MONOLITH TAB */}
          {tab === 'pair' && (
            <motion.div
              key="pair"
              initial={{ opacity: 0, y: 6 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -6 }}
              transition={{ duration: 0.14 }}
              className="flex flex-col items-center gap-3 h-full"
            >
              <div className="w-full surface-well rounded-3xl p-4 flex flex-col items-center gap-3">
                <div className="w-full flex items-center justify-between">
                  <span className="font-mono text-[9.5px] uppercase tracking-[0.14em] text-zinc-400">
                    Scan With iPhone / Android
                  </span>
                  <span
                    className={`px-2 py-0.5 rounded-md font-mono text-[9px] font-semibold uppercase ${
                      pairing?.dualHost
                        ? 'bg-white text-black'
                        : 'bg-white/[0.08] text-zinc-300'
                    }`}
                  >
                    {pairing?.dualHost ? 'Dual-Host Mesh' : 'Single Host'}
                  </span>
                </div>

                {/* MACHINED MATTE-WHITE QR PLATE */}
                <div className="rounded-2xl bg-white p-3 shadow-[0_12px_36px_rgba(0,0,0,0.65)]">
                  {qrUrl ? (
                    <img
                      src={qrUrl}
                      alt="GlassDeck Pairing QR"
                      className="w-[184px] h-[184px] block rounded-lg [image-rendering:pixelated]"
                    />
                  ) : (
                    <div className="w-[184px] h-[184px] flex items-center justify-center font-mono text-[10px] text-zinc-500">
                      Generating...
                    </div>
                  )}
                </div>

                <div className="w-full flex flex-col gap-1.5 pt-0.5 font-mono text-[10px] tabular">
                  <div className="flex items-center justify-between px-2.5 py-1.5 rounded-xl bg-black/50 border border-white/[0.07]">
                    <span className="text-zinc-500">MAC</span>
                    <span className="text-zinc-200 truncate max-w-[240px]">
                      {pairing?.macWs || 'Not detected yet'}
                    </span>
                  </div>
                  <div className="flex items-center justify-between px-2.5 py-1.5 rounded-xl bg-black/50 border border-white/[0.07]">
                    <span className="text-zinc-500">WIN</span>
                    <span className="text-zinc-200 truncate max-w-[240px]">
                      {pairing?.winWs || 'Start GlassDeck on Windows to auto-link'}
                    </span>
                  </div>
                </div>
              </div>

              <button
                onClick={copyPairUrl}
                className="w-full surface-key-white rounded-2xl py-2.5 px-4 flex items-center justify-center gap-2 text-xs font-semibold cursor-pointer"
              >
                {copied ? <Check className="w-3.5 h-3.5" /> : <Copy className="w-3.5 h-3.5" />}
                <span>{copied ? 'Pairing URL Copied' : 'Copy Auto-Pair URL'}</span>
              </button>

              <p className="text-center font-mono text-[9.5px] leading-relaxed text-zinc-500 px-2">
                iPhone 11: Open scanned link in Safari → Share → Add to Home Screen for a
                full-screen, notch-safe hardware console.
              </p>
            </motion.div>
          )}

          {/* 3. SYSTEM & PRODUCTION CONTROLS TAB */}
          {tab === 'system' && (
            <motion.div
              key="system"
              initial={{ opacity: 0, y: 6 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -6 }}
              transition={{ duration: 0.14 }}
              className="flex flex-col gap-2.5 h-full"
            >
              {/* SILENT AUTO-START */}
              <div className="surface-well rounded-2xl p-3.5 flex items-center justify-between gap-3">
                <div className="min-w-0">
                  <div className="text-[12.5px] font-semibold text-white">Launch at Login</div>
                  <div className="font-mono text-[10px] text-zinc-500 mt-0.5">
                    Starts silently in menu bar / tray on boot
                  </div>
                </div>
                <ToggleSwitch
                  checked={Boolean(hub?.autostart)}
                  disabled={busy}
                  onChange={toggleAutostart}
                />
              </div>

              {/* LAN SECURITY TOKEN LOCK */}
              <div className="surface-well rounded-2xl p-3.5 flex flex-col gap-2.5">
                <div className="flex items-center justify-between gap-3">
                  <div className="min-w-0">
                    <div className="text-[12.5px] font-semibold text-white">LAN Token Lock</div>
                    <div className="font-mono text-[10px] text-zinc-500 mt-0.5">
                      Require secret key on public/college Wi-Fi
                    </div>
                  </div>
                  <ToggleSwitch
                    checked={Boolean(snap?.lan_lock)}
                    disabled={busy || !snap}
                    onChange={toggleLanLock}
                  />
                </div>

                {snap && (
                  <div className="flex items-center justify-between gap-2 px-2.5 py-2 rounded-xl bg-black/50 border border-white/[0.07]">
                    <span className="font-mono text-[10.5px] tracking-wider text-zinc-300">
                      {snap.lan_lock ? snap.token : '•••••••••••• (off)'}
                    </span>
                    <button
                      onClick={handleRotateToken}
                      disabled={busy}
                      className="flex items-center gap-1 px-2 py-1 rounded-lg bg-white/[0.08] hover:bg-white/[0.15] font-mono text-[9.5px] text-zinc-200 cursor-pointer"
                    >
                      <RefreshCw className="w-3 h-3" /> Rotate
                    </button>
                  </div>
                )}
              </div>

              {/* MACOS ACCESSIBILITY STATUS */}
              {isMac && (
                <div className="surface-well rounded-2xl p-3.5 flex items-center justify-between gap-3">
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="text-[12.5px] font-semibold text-white">
                        macOS Accessibility
                      </span>
                      <span
                        className={`px-1.5 py-0.5 rounded font-mono text-[9px] font-semibold uppercase ${
                          snap?.accessibility_granted
                            ? 'bg-white text-black'
                            : 'bg-white/10 text-zinc-400'
                        }`}
                      >
                        {snap?.accessibility_granted ? 'Granted' : 'Required'}
                      </span>
                    </div>
                    <div className="font-mono text-[10px] text-zinc-500 mt-0.5">
                      Needed for shortcuts & 2-way Discord sync
                    </div>
                  </div>
                  <button
                    onClick={() => invoke('open_accessibility_settings')}
                    className="px-2.5 py-1.5 rounded-xl bg-white/[0.08] border border-white/[0.12] hover:bg-white hover:text-black font-mono text-[10px] font-semibold text-white transition-colors cursor-pointer shrink-0"
                  >
                    Settings
                  </button>
                </div>
              )}

              {/* LOCAL STORAGE & HEALTH */}
              <div className="grid grid-cols-2 gap-2">
                <button
                  onClick={() => openTarget('inbox')}
                  className="surface-key rounded-2xl p-3 flex items-center gap-2.5 text-left cursor-pointer"
                >
                  <FolderOpen className="w-4 h-4 text-zinc-300 shrink-0" />
                  <div className="min-w-0">
                    <div className="text-[11.5px] font-semibold text-white">Clip Inbox</div>
                    <div className="font-mono text-[9px] text-zinc-500 truncate">
                      ~/GlassDeck/Inbox
                    </div>
                  </div>
                </button>
                <button
                  onClick={() => openTarget('notes')}
                  className="surface-key rounded-2xl p-3 flex items-center gap-2.5 text-left cursor-pointer"
                >
                  <FileText className="w-4 h-4 text-zinc-300 shrink-0" />
                  <div className="min-w-0">
                    <div className="text-[11.5px] font-semibold text-white">Idea Vault</div>
                    <div className="font-mono text-[9px] text-zinc-500 truncate">
                      ~/GlassDeck/notes.md
                    </div>
                  </div>
                </button>
              </div>

              <div className="mt-auto surface-well rounded-2xl px-3.5 py-2.5 flex items-center justify-between font-mono text-[9.5px] text-zinc-500">
                <span>PORT {snap?.port ?? 8765}</span>
                <span>UI {snap?.embedded_ui_ready ? 'EMBEDDED' : 'MISSING'}</span>
                <span>{snap?.os?.toUpperCase() || 'HOST'}</span>
              </div>
            </motion.div>
          )}
        </AnimatePresence>
      </main>
    </div>
  );
}