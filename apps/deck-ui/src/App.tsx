import { useState, useEffect, useCallback, useRef } from 'react';
import { motion, AnimatePresence } from 'motion/react';
import {
  Play, Pause, Volume2, Volume1, VolumeX,
  Scissors, Undo2, Save, Square, Gamepad2, Film, Cpu,
  Settings, Rewind, FastForward, Brackets, Laptop, Monitor, X,
  Lock, Moon, Camera, Terminal, Code2, Globe, Sparkles,
  Trash2, ZoomIn, ZoomOut, Flag, Layers, Box, FileCode2,
  Maximize2, Search, ClipboardCopy, Send, ArrowDownToLine,
  Activity, StickyNote, SlidersHorizontal, HardDrive, Wifi,
  Upload, FolderOpen, Zap, Headphones, Mic, MicOff, HeadphoneOff,
  PhoneIncoming, PhoneOff, Video, Bell, CheckCheck, Radio, Crosshair
} from 'lucide-react';
import { useDualHost, type HostKey, type TargetMode } from './hooks/useDualHost';
import {
  KeyTile,
  HoldKeyTile,
  TouchJogWheel,
  Sparkline,
  PomodoroWidget,
  AlwaysOnDisplay,
  playTick,
} from './components/HardwareTiles';
import { MediaPlayerCard } from './components/MediaPlayerCard';

type DeckPage = 'core' | 'godot' | 'davinci' | 'discord' | 'system' | 'bridge' | 'desk';

function formatUptime(secs?: number | null) {
  if (typeof secs !== 'number' || !Number.isFinite(secs) || secs < 0) return '--';
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  return `${h}h ${m}m`;
}

export default function App() {
  const {
    urls,
    updateUrl,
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
    uploadFiles,
    trigger,
    launch,
    killProcess,
    pullClipboard,
    pushClipboard,
    packPrompt,
    saveNote,
  } = useDualHost();

  const [target, setTarget] = useState<TargetMode>('mac');
  const [page, setPage] = useState<DeckPage>('core');
  const [autoSwitch, setAutoSwitch] = useState<boolean>(true);
  const [showConfig, setShowConfig] = useState(false);
  const [aodMode, setAodMode] = useState(false);
  const [macInput, setMacInput] = useState(urls.mac);
  const [winInput, setWinInput] = useState(urls.win);
  const [noteTag, setNoteTag] = useState('Startup');
  const [noteBody, setNoteBody] = useState('');
  const [clock, setClock] = useState('');

  const lastAppRef = useRef<string>('');
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    setMacInput(urls.mac);
    setWinInput(urls.win);
  }, [urls.mac, urls.win]);

  useEffect(() => {
    const update = () => {
      setClock(new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false }));
    };
    update();
    const id = setInterval(update, 15000);
    return () => clearInterval(id);
  }, []);

  const activeHostKey: HostKey = target === 'win' ? 'win' : 'mac';
  const activeTele = telemetry[activeHostKey];
  const activeGodot = godotStats[activeHostKey];
  const activeDiscord = discord[activeHostKey];

  const activeMedia =
    target === 'both'
      ? media.mac?.active
        ? media.mac
        : media.win?.active
          ? media.win
          : media.mac || media.win
      : media[activeHostKey];

  useEffect(() => {
    if (!autoSwitch) return;
    const appName = (activeTele?.active_app || '').toLowerCase();
    if (!appName || appName === lastAppRef.current) return;
    lastAppRef.current = appName;

    if (appName.includes('godot')) {
      setPage('godot');
    } else if (appName.includes('resolve') || appName.includes('davinci')) {
      setPage('davinci');
    } else if (appName.includes('discord')) {
      setPage('discord');
    }
  }, [activeTele?.active_app, autoSwitch]);

  const fire = useCallback((id: string) => trigger(target, id), [target, trigger]);
  const openApp = useCallback((app: string) => launch(target, app), [target, launch]);
  const isMacTarget = target === 'mac';

  // Live host app running & focus checks (drives authentic hardware LEDs)
  const runningSet = new Set(activeTele?.running_apps || []);
  const focusedLower = (activeTele?.active_app || '').toLowerCase();

  const appState = (key: string, focusTerms: string[]) => {
    const isFocused = focusTerms.some((t) => focusedLower.includes(t));
    const isRunning = isFocused || runningSet.has(key);
    return {
      led: isRunning ? ('bright' as const) : ('none' as const),
      hotkey: isFocused ? 'Active' : isRunning ? 'Running' : 'Launch',
    };
  };

  const godotApp = appState('godot', ['godot']);
  const davinciApp = appState('davinci', ['resolve', 'davinci']);
  const valorantApp = appState('valorant', ['valorant']);
  const vscodeApp = appState('vscode', ['code', 'electron']);
  const terminalApp = appState('terminal', ['terminal', 'iterm', 'windowsterminal']);

  // Live system audio state (real 2-way synced on macOS; clean neutral on Windows)
  const isSystemMuted = activeTele?.audio_muted === true;
  const volLabel =
    typeof activeTele?.audio_volume === 'number'
      ? isSystemMuted
        ? 'Muted'
        : `${activeTele.audio_volume}%`
      : 'Audio';

  const isMuted = Boolean(activeDiscord?.muted);
  const isDeafened = Boolean(activeDiscord?.deafened);
  const inVoice = Boolean(activeDiscord?.in_voice);
  const discordRunning = Boolean(activeDiscord?.running || runningSet.has('discord'));
  const discordSynced = Boolean(activeDiscord?.synced);

  const navItems: { id: DeckPage; label: string; icon: React.ReactNode }[] = [
    { id: 'core', label: 'Core', icon: <SlidersHorizontal className="w-3.5 h-3.5"/> },
    { id: 'godot', label: 'Godot', icon: <Gamepad2 className="w-3.5 h-3.5"/> },
    { id: 'davinci', label: 'Resolve', icon: <Film className="w-3.5 h-3.5"/> },
    { id: 'discord', label: 'Discord', icon: <Headphones className="w-3.5 h-3.5"/> },
    { id: 'system', label: 'System', icon: <Activity className="w-3.5 h-3.5"/> },
    { id: 'bridge', label: 'Bridge', icon: <Sparkles className="w-3.5 h-3.5"/> },
    { id: 'desk', label: 'Desk', icon: <StickyNote className="w-3.5 h-3.5"/> },
  ];

  return (
    <div className="studio-canvas relative h-full w-full flex flex-col landscape:flex-row overflow-hidden safe-shell gap-2.5">
      <div className="studio-grain pointer-events-none fixed inset-0 z-0" />

      <input
        ref={fileInputRef}
        type="file"
        multiple
        accept="video/*,image/*,*/*"
        className="hidden"
        onChange={(e) => {
          uploadFiles(activeHostKey, e.target.files);
          e.target.value = '';
        }}
      />

      {/* LANDSCAPE LEFT GLASS RAIL */}
      <aside className="hidden landscape:flex relative z-20 flex-col justify-between surface-rail rounded-2xl p-1.5 w-[56px] shrink-0">
        <div className="flex flex-col gap-0.5 overflow-y-auto no-scrollbar">
          {navItems.map((tab) => {
            const active = page === tab.id;
            return (
              <button
                key={tab.id}
                onClick={() => {
                  playTick(1120);
                  setPage(tab.id);
                }}
                title={tab.label}
                className={`relative flex flex-col items-center justify-center gap-0.5 py-1.5 rounded-xl transition-colors cursor-pointer ${
                  active ? 'bg-white text-black' : 'text-zinc-500 hover:text-zinc-200'
                }`}
              >
                {tab.icon}
                <span className="text-[8px] font-semibold tracking-wide leading-none">
                  {tab.label}
                </span>
              </button>
            );
          })}
        </div>

        <div className="flex flex-col gap-0.5 pt-1 border-t border-white/[0.08] shrink-0">
          <button
            onClick={() => setAodMode(true)}
            className="flex items-center justify-center py-1.5 rounded-xl text-zinc-500 hover:text-white cursor-pointer"
            title="Always-On Display"
          >
            <Moon className="w-3.5 h-3.5"/>
          </button>
          <button
            onClick={() => setShowConfig(true)}
            className="flex items-center justify-center py-1.5 rounded-xl text-zinc-500 hover:text-white cursor-pointer"
            title="Settings"
          >
            <Settings className="w-3.5 h-3.5"/>
          </button>
        </div>
      </aside>

      {/* MAIN CONSOLE COLUMN */}
      <div className="relative z-10 flex-1 min-w-0 min-h-0 flex flex-col gap-2">
        {/* TOP INSTRUMENT HEADER BAR */}
        <header className="flex items-center justify-between gap-2 shrink-0">
          <div className="flex items-center gap-1.5">
            <div className="surface-rail rounded-xl p-1 flex items-center gap-0.5">
              {(['mac', 'win', 'both'] as TargetMode[]).map((mode) => (
                <button
                  key={mode}
                  onClick={() => {
                    playTick(1050);
                    setTarget(mode);
                  }}
                  className={`px-3 py-1 rounded-lg text-[11px] font-semibold tracking-tight transition-all cursor-pointer ${
                    target === mode
                      ? 'bg-white text-black shadow-sm'
                      : 'text-zinc-400 hover:text-zinc-200'
                  }`}
                >
                  {mode === 'mac' ? 'Mac' : mode === 'win' ? 'Win' : 'Both'}
                </button>
              ))}
            </div>

            <button
              onClick={() => {
                playTick(1180);
                setAutoSwitch((a) => !a);
              }}
              className={`surface-rail rounded-xl px-2.5 py-1.5 flex items-center gap-1 font-mono text-[10px] font-semibold tracking-wider cursor-pointer transition-colors ${
                autoSwitch ? 'text-white border-white/30' : 'text-zinc-500'
              }`}
              title="Auto-switch deck when Godot, Resolve, or Discord is focused"
            >
              <Zap className="w-3 h-3"/>
              <span>AUTO</span>
            </button>
          </div>

          <div className="hidden landscape:flex items-center gap-2 min-w-0">
            <div className="surface-well rounded-xl px-2.5 py-1 flex items-center gap-2 font-mono text-[11px] tabular">
              <span
                className={`h-1.5 w-1.5 rounded-full ${
                  status.mac ? 'bg-white shadow-[0_0_8px_rgba(255,255,255,0.9)]' : 'bg-zinc-700'
                }`}
              />
              <span className="text-zinc-400">MAC</span>
              <span className="text-white">{telemetry.mac ? `${telemetry.mac.cpu_pct.toFixed(0)}%` : '--'}</span>
              <span className="text-zinc-600">/</span>
              <span className="text-zinc-300">{telemetry.mac ? `${telemetry.mac.ram_used_gb}G` : '--'}</span>
            </div>
            <div className="surface-well rounded-xl px-2.5 py-1 flex items-center gap-2 font-mono text-[11px] tabular">
              <span
                className={`h-1.5 w-1.5 rounded-full ${
                  status.win ? 'bg-white shadow-[0_0_8px_rgba(255,255,255,0.9)]' : 'bg-zinc-700'
                }`}
              />
              <span className="text-zinc-400">WIN</span>
              <span className="text-white">{telemetry.win ? `${telemetry.win.cpu_pct.toFixed(0)}%` : '--'}</span>
              <span className="text-zinc-600">/</span>
              <span className="text-zinc-300">{telemetry.win ? `${telemetry.win.ram_used_gb}G` : '--'}</span>
              {telemetry.win?.game_mode && (
                <span className="px-1.5 py-0.5 rounded bg-white text-black text-[9px] font-bold tracking-wider">
                  GAME
                </span>
              )}
            </div>
          </div>

          <div className="flex items-center gap-1.5">
            <span className="font-mono text-xs font-medium tabular text-zinc-400 px-1.5">{clock}</span>
            <button
              onClick={() => setAodMode(true)}
              className="landscape:hidden surface-rail p-2 rounded-xl text-zinc-400 hover:text-white cursor-pointer"
              aria-label="AOD"
            >
              <Moon className="w-3.5 h-3.5"/>
            </button>
            <button
              onClick={() => setShowConfig(true)}
              className="landscape:hidden surface-rail p-2 rounded-xl text-zinc-400 hover:text-white cursor-pointer"
              aria-label="Settings"
            >
              <Settings className="w-3.5 h-3.5"/>
            </button>
          </div>
        </header>

        {/* PORTRAIT COMPACT DUAL-HOST TELEMETRY STRIP */}
        <section className="landscape:hidden grid grid-cols-2 gap-2 shrink-0">
          {([
            { key: 'mac' as HostKey, fallback: 'MacBook', icon: <Laptop className="w-3 h-3 text-zinc-400"/> },
            { key: 'win' as HostKey, fallback: 'Windows', icon: <Monitor className="w-3 h-3 text-zinc-400"/> },
          ]).map(({ key, fallback, icon }) => {
            const d = telemetry[key];
            const ramPct = d && d.ram_total_gb > 0 ? Math.min(100, (d.ram_used_gb / d.ram_total_gb) * 100) : 0;
            return (
              <div key={key} className="surface-well rounded-2xl px-3 py-2 flex flex-col gap-1.5 min-w-0">
                <div className="flex items-center justify-between gap-2 min-w-0">
                  <div className="flex items-center gap-1.5 min-w-0">
                    {icon}
                    <span className="text-[11px] font-medium text-zinc-200 truncate">
                      {d ? (key === 'mac' ? 'MacBook Air' : d.host) : fallback}
                    </span>
                    {d?.game_mode && (
                      <span className="px-1 py-0.5 rounded bg-white text-black font-mono text-[8px] font-bold">
                        GAME
                      </span>
                    )}
                  </div>
                  <span
                    className={`shrink-0 h-1.5 w-1.5 rounded-full ${
                      status[key]
                        ? 'bg-white shadow-[0_0_8px_rgba(255,255,255,0.9)]'
                        : 'bg-zinc-700'
                    }`}
                  />
                </div>
                <div className="flex items-center justify-between font-mono text-[10px] tabular">
                  <span className="text-zinc-500">
                    CPU <strong className="text-white">{d ? `${d.cpu_pct.toFixed(0)}%` : '--'}</strong>
                  </span>
                  <span className="text-zinc-500">
                    RAM <strong className="text-zinc-200">{d ? `${d.ram_used_gb}/${d.ram_total_gb}G` : '--'}</strong>
                  </span>
                </div>
                <div className="h-[3px] rounded-full bg-white/[0.08] overflow-hidden">
                  <div className="h-full bg-white transition-all duration-500" style={{ width: `${ramPct}%` }} />
                </div>
              </div>
            );
          })}
        </section>

        {/* ACTIVE DECK CANVAS */}
        <main className="flex-1 min-h-0 overflow-y-auto no-scrollbar">
          <AnimatePresence mode="wait">
            {/* 1. CORE DECK: 1/4 STUDIO MEDIA PLAYER + 3x3 ACTION KEYS */}
            {page === 'core' && (
              <motion.div
                key="core"
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -6 }}
                transition={{ duration: 0.14 }}
                className="flex flex-col landscape:flex-row gap-2 h-full"
              >
                <MediaPlayerCard
                  media={activeMedia}
                  hostLabel={activeHostKey === 'mac' ? 'MacBook' : 'Windows'}
                  onPrev={() => fire('media.prev')}
                  onPlayPause={() => fire('media.play_pause')}
                  onNext={() => fire('media.next')}
                />

                <div className="flex-1 min-w-0 min-h-0 grid grid-cols-3 gap-2 auto-rows-fr">
                  <KeyTile
                    label="Vol Down"
                    hotkey={volLabel}
                    icon={<Volume1 className="w-4 h-4"/>}
                    onPress={() => fire('media.vol_down')}
                  />
                  <KeyTile
                    label={isSystemMuted ? 'Muted' : 'Mute'}
                    hotkey={isSystemMuted ? 'Audio Off' : volLabel}
                    inverted={isSystemMuted}
                    led={isSystemMuted ? 'bright' : 'none'}
                    icon={<VolumeX className="w-4 h-4"/>}
                    onPress={() => fire('media.mute')}
                  />
                  <KeyTile
                    label="Vol Up"
                    hotkey={volLabel}
                    icon={<Volume2 className="w-4 h-4"/>}
                    onPress={() => fire('media.vol_up')}
                  />

                  <KeyTile
                    label="Godot 4"
                    hotkey={godotApp.hotkey}
                    led={godotApp.led}
                    icon={<Gamepad2 className="w-4 h-4"/>}
                    onPress={() => openApp('godot')}
                  />
                  {target === 'win' ? (
                    <KeyTile
                      label="VALORANT"
                      hotkey={valorantApp.led === 'bright' ? 'In Game · FPS Mode' : 'Launch · FPS Mode'}
                      inverted
                      led={valorantApp.led}
                      icon={<Crosshair className="w-4 h-4"/>}
                      onPress={() => openApp('valorant')}
                    />
                  ) : (
                    <KeyTile
                      label="DaVinci"
                      hotkey={davinciApp.hotkey}
                      led={davinciApp.led}
                      icon={<Film className="w-4 h-4"/>}
                      onPress={() => openApp('davinci')}
                    />
                  )}
                  <KeyTile
                    label="VS Code"
                    hotkey={vscodeApp.hotkey}
                    led={vscodeApp.led}
                    icon={<Code2 className="w-4 h-4"/>}
                    onPress={() => openApp('vscode')}
                  />

                  <KeyTile
                    label="Terminal"
                    hotkey={terminalApp.hotkey}
                    led={terminalApp.led}
                    icon={<Terminal className="w-4 h-4"/>}
                    onPress={() => openApp('terminal')}
                  />
                  <KeyTile
                    label="Screenshot"
                    hotkey="Capture"
                    icon={<Camera className="w-4 h-4"/>}
                    onPress={() => fire('sys.screenshot')}
                  />
                  <HoldKeyTile
                    label="Lock Screen"
                    icon={<Lock className="w-4 h-4"/>}
                    onConfirm={() => fire('sys.lock')}
                  />
                </div>
              </motion.div>
            )}

            {/* 2. GODOT 4 DECK + LIVE ENGINE HUD */}
            {page === 'godot' && (
              <motion.div
                key="godot"
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -6 }}
                transition={{ duration: 0.14 }}
                className="flex flex-col gap-2 h-full"
              >
                <div className="surface-well rounded-2xl px-3.5 py-2 flex items-center justify-between gap-3 shrink-0 font-mono text-[11px] tabular">
                  <div className="flex items-center gap-2 min-w-0">
                    <span
                      className={`h-2 w-2 rounded-full shrink-0 ${
                        activeGodot
                          ? activeGodot.playing
                            ? 'bg-white animate-pulse shadow-[0_0_10px_#fff]'
                            : 'bg-white'
                          : 'bg-zinc-700'
                      }`}
                    />
                    <span className="text-white font-semibold truncate">
                      {activeGodot ? activeGodot.scene : 'Godot Bridge Offline'}
                    </span>
                  </div>
                  <div className="flex items-center gap-3 text-zinc-400 shrink-0">
                    {activeGodot ? (
                      <>
                        <span>
                          <strong className="text-white">{Math.round(activeGodot.fps)}</strong> FPS
                        </span>
                        <span>
                          <strong className="text-white">{activeGodot.nodes}</strong> NODES
                        </span>
                        <span className="px-1.5 py-0.5 rounded bg-white/10 text-[9.5px] text-white uppercase">
                          {activeGodot.playing ? 'RUNNING' : 'EDITOR'}
                        </span>
                      </>
                    ) : (
                      <span className="text-[10px] text-zinc-600">Enable GlassDeck Bridge plugin</span>
                    )}
                  </div>
                </div>

                <div className="grid grid-cols-2 landscape:grid-cols-4 gap-2 flex-1 auto-rows-fr">
                  <KeyTile
                    label="Play Project"
                    hotkey={activeGodot ? 'Engine RPC' : isMacTarget ? 'Cmd + B' : 'F5'}
                    inverted={!activeGodot?.playing}
                    led={activeGodot && !activeGodot.playing ? 'bright' : 'none'}
                    span="col-span-2"
                    icon={<Play className="w-4 h-4"/>}
                    onPress={() => fire('godot.play')}
                  />
                  <KeyTile
                    label="Play Scene"
                    hotkey={activeGodot ? 'Engine RPC' : isMacTarget ? 'Cmd + R' : 'F6'}
                    icon={<Gamepad2 className="w-4 h-4"/>}
                    onPress={() => fire('godot.play_scene')}
                  />
                  <KeyTile
                    label="Stop Game"
                    hotkey={activeGodot ? 'Engine RPC' : isMacTarget ? 'Cmd + .' : 'F8'}
                    inverted={Boolean(activeGodot?.playing)}
                    led={activeGodot?.playing ? 'bright' : 'none'}
                    icon={<Square className="w-4 h-4"/>}
                    onPress={() => fire('godot.stop')}
                  />

                  <KeyTile label="2D View" hotkey="Viewport" icon={<Layers className="w-4 h-4"/>} onPress={() => fire('godot.view_2d')} />
                  <KeyTile label="3D View" hotkey="Viewport" icon={<Box className="w-4 h-4"/>} onPress={() => fire('godot.view_3d')} />
                  <KeyTile label="Script" hotkey="Editor" icon={<FileCode2 className="w-4 h-4"/>} onPress={() => fire('godot.view_script')} />
                  <KeyTile label="Pause" hotkey={isMacTarget ? 'Cmd+Ctrl+Y' : 'F7'} icon={<Pause className="w-4 h-4"/>} onPress={() => fire('godot.pause')} />

                  <KeyTile label="Save All" hotkey="Scenes" icon={<Save className="w-4 h-4"/>} onPress={() => fire('godot.save_all')} />
                  <KeyTile label="Quick Open" hotkey="Mod+Shift+O" icon={<Search className="w-4 h-4"/>} onPress={() => fire('godot.quick_open')} />
                  <KeyTile label="Focus Mode" hotkey="Clean View" icon={<Maximize2 className="w-4 h-4"/>} onPress={() => fire('godot.focus')} />
                  <KeyTile label="Undo" hotkey="Mod + Z" icon={<Undo2 className="w-4 h-4"/>} onPress={() => fire('sys.undo')} />
                </div>
              </motion.div>
            )}

            {/* 3. DAVINCI RESOLVE CREATOR DECK */}
            {page === 'davinci' && (
              <motion.div
                key="davinci"
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -6 }}
                transition={{ duration: 0.14 }}
                className="grid grid-cols-3 landscape:grid-cols-4 gap-2 h-full auto-rows-fr"
              >
                <TouchJogWheel
                  onStep={(dir) => fire(dir === 'next' ? 'davinci.frame_next' : 'davinci.frame_prev')}
                />
                <KeyTile label="Blade Cut" hotkey="Mod + B" inverted icon={<Scissors className="w-4 h-4"/>} onPress={() => fire('davinci.blade')} />
                <KeyTile label="Play / Stop" hotkey="Space" icon={<Play className="w-4 h-4"/>} onPress={() => fire('davinci.play_stop')} />

                <KeyTile label="Shuttle J" hotkey="Reverse" icon={<Rewind className="w-4 h-4"/>} onPress={() => fire('davinci.shuttle_rev')} />
                <KeyTile label="Stop K" hotkey="Hold" icon={<Square className="w-4 h-4"/>} onPress={() => fire('davinci.shuttle_stop')} />
                <KeyTile label="Shuttle L" hotkey="Forward" icon={<FastForward className="w-4 h-4"/>} onPress={() => fire('davinci.shuttle_fwd')} />
                <KeyTile label="Ripple Del" hotkey="Shift+Del" icon={<Trash2 className="w-4 h-4"/>} onPress={() => fire('davinci.ripple_del')} />

                <KeyTile label="Mark In" hotkey="I" icon={<Brackets className="w-4 h-4"/>} onPress={() => fire('davinci.mark_in')} />
                <KeyTile label="Mark Out" hotkey="O" icon={<Brackets className="w-4 h-4"/>} onPress={() => fire('davinci.mark_out')} />
                <KeyTile label="Marker" hotkey="M" icon={<Flag className="w-4 h-4"/>} onPress={() => fire('davinci.marker')} />
                <KeyTile label="Dissolve" hotkey="Mod + T" icon={<Sparkles className="w-4 h-4"/>} onPress={() => fire('davinci.dissolve')} />

                <KeyTile label="Zoom Out" hotkey="Mod + -" icon={<ZoomOut className="w-4 h-4"/>} onPress={() => fire('davinci.zoom_out')} />
                <KeyTile label="Zoom In" hotkey="Mod + +" icon={<ZoomIn className="w-4 h-4"/>} onPress={() => fire('davinci.zoom_in')} />
                <KeyTile label="Undo" hotkey="Mod + Z" icon={<Undo2 className="w-4 h-4"/>} onPress={() => fire('sys.undo')} />
                <KeyTile label="Clip Inbox" hotkey="Open Folder" icon={<FolderOpen className="w-4 h-4"/>} onPress={() => openApp('inbox')} />
              </motion.div>
            )}

            {/* 4. DISCORD LIVE 2-WAY SYNCED VOICE DECK */}
            {page === 'discord' && (
              <motion.div
                key="discord"
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -6 }}
                transition={{ duration: 0.14 }}
                className="flex flex-col gap-2 h-full"
              >
                <div className="surface-well rounded-2xl px-3.5 py-2 flex items-center justify-between gap-3 shrink-0 font-mono text-[11px] tabular">
                  <div className="flex items-center gap-2 min-w-0">
                    <span
                      className={`h-2 w-2 rounded-full shrink-0 ${
                        inVoice
                          ? 'bg-white animate-pulse shadow-[0_0_10px_#fff]'
                          : discordRunning
                            ? 'bg-white'
                            : 'bg-zinc-700'
                      }`}
                    />
                    <span className="text-white font-semibold truncate">
                      {!discordRunning
                        ? 'DISCORD · OFFLINE'
                        : inVoice
                          ? 'DISCORD · VOICE LIVE'
                          : discordSynced
                            ? 'DISCORD · SYNCED'
                            : 'DISCORD · OPEN WINDOW'}
                    </span>
                  </div>

                  <div className="flex items-center gap-1.5 shrink-0">
                    {discordSynced ? (
                      <>
                        <span
                          className={`px-1.5 py-0.5 rounded text-[9.5px] uppercase font-semibold ${
                            isMuted ? 'bg-white text-black' : 'bg-white/10 text-zinc-300'
                          }`}
                        >
                          {isMuted ? 'MIC MUTED' : 'MIC LIVE'}
                        </span>
                        <span
                          className={`px-1.5 py-0.5 rounded text-[9.5px] uppercase font-semibold ${
                            isDeafened ? 'bg-white text-black' : 'bg-white/10 text-zinc-300'
                          }`}
                        >
                          {isDeafened ? 'DEAFENED' : 'AUDIO ON'}
                        </span>
                      </>
                    ) : (
                      <span className="text-[10px] text-zinc-500">
                        {activeHostKey === 'mac' ? 'Launch Discord on Mac' : 'Windows Shortcut Mode'}
                      </span>
                    )}
                  </div>
                </div>

                <div className="grid grid-cols-2 landscape:grid-cols-4 gap-2 flex-1 auto-rows-fr">
                  <KeyTile
                    label={isMuted ? 'Unmute Mic' : 'Mute Mic'}
                    hotkey={discordSynced ? (isMuted ? 'Muted' : 'Mic Live') : 'Toggle Mic'}
                    inverted={isMuted}
                    led={discordSynced ? (isMuted ? 'bright' : 'dim') : 'none'}
                    span="col-span-2"
                    icon={isMuted ? <MicOff className="w-4 h-4"/> : <Mic className="w-4 h-4"/>}
                    onPress={() => fire('discord.mute')}
                  />
                  <KeyTile
                    label={isDeafened ? 'Undeafen' : 'Deafen'}
                    hotkey={discordSynced ? (isDeafened ? 'Deafened' : 'Audio On') : 'Toggle Audio'}
                    inverted={isDeafened}
                    led={discordSynced ? (isDeafened ? 'bright' : 'dim') : 'none'}
                    icon={isDeafened ? <HeadphoneOff className="w-4 h-4"/> : <Headphones className="w-4 h-4"/>}
                    onPress={() => fire('discord.deafen')}
                  />
                  <HoldKeyTile
                    label={inVoice ? 'Disconnect' : 'Leave Call'}
                    icon={<PhoneOff className="w-4 h-4"/>}
                    onConfirm={() => fire('discord.disconnect')}
                  />

                  <KeyTile
                    label="Answer Call"
                    hotkey={isMacTarget ? 'Cmd+Return' : 'Ctrl+Enter'}
                    icon={<PhoneIncoming className="w-4 h-4"/>}
                    onPress={() => fire('discord.answer')}
                  />
                  <KeyTile
                    label="Decline Call"
                    hotkey="Esc"
                    icon={<PhoneOff className="w-4 h-4"/>}
                    onPress={() => fire('discord.decline')}
                  />
                  <KeyTile
                    label="Toggle Cam"
                    hotkey={discordSynced ? 'Direct AX' : 'Mod+Shift+V'}
                    icon={<Video className="w-4 h-4"/>}
                    onPress={() => fire('discord.video')}
                  />
                  <KeyTile
                    label="Jump to Call"
                    hotkey="Ctrl+Shift+Alt+V"
                    icon={<Radio className="w-4 h-4"/>}
                    onPress={() => fire('discord.jump_call')}
                  />

                  <KeyTile
                    label="Quick Switch"
                    hotkey={isMacTarget ? 'Cmd + K' : 'Ctrl + K'}
                    icon={<Search className="w-4 h-4"/>}
                    onPress={() => fire('discord.quick_switch')}
                  />
                  <KeyTile
                    label="Inbox"
                    hotkey={isMacTarget ? 'Cmd + I' : 'Ctrl + I'}
                    icon={<Bell className="w-4 h-4"/>}
                    onPress={() => fire('discord.inbox')}
                  />
                  <KeyTile
                    label="Mark Read"
                    hotkey="Shift + Esc"
                    icon={<CheckCheck className="w-4 h-4"/>}
                    onPress={() => fire('discord.mark_read')}
                  />
                  <KeyTile
                    label="Open Discord"
                    hotkey={discordRunning ? 'Running' : 'Launch'}
                    led={discordRunning ? 'bright' : 'none'}
                    icon={<Headphones className="w-4 h-4"/>}
                    onPress={() => openApp('discord')}
                  />
                </div>
              </motion.div>
            )}

            {/* 5. SYSTEM TELEMETRY & PROCESS KILLER */}
            {page === 'system' && (
              <motion.div
                key="system"
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -6 }}
                transition={{ duration: 0.14 }}
                className="grid grid-cols-1 landscape:grid-cols-2 gap-2.5 h-full"
              >
                <div className="flex flex-col gap-2">
                  <div className="grid grid-cols-2 gap-2">
                    {(['mac', 'win'] as HostKey[]).map((k) => {
                      const d = telemetry[k];
                      return (
                        <div key={k} className="surface-well rounded-2xl p-3 flex flex-col gap-1.5">
                          <div className="flex items-center justify-between font-mono text-[10px] uppercase tracking-wider">
                            <span className="text-zinc-400">{k === 'mac' ? 'MacBook' : 'Windows'}</span>
                            <span className="text-white tabular font-semibold">
                              {d ? `${d.cpu_pct.toFixed(0)}%` : '--'}
                            </span>
                          </div>
                          <Sparkline data={cpuHistory[k]} accent={k === 'mac' ? '#FFFFFF' : '#A1A1AA'} />
                          <div className="flex justify-between font-mono text-[9.5px] text-zinc-500 tabular">
                            <span>RAM {d ? `${d.ram_used_gb}/${d.ram_total_gb}G` : '--'}</span>
                            <span>{d ? formatUptime(d.uptime_secs) : '--'}</span>
                          </div>
                        </div>
                      );
                    })}
                  </div>

                  <div className="grid grid-cols-2 gap-2">
                    <div className="surface-well rounded-2xl p-3 flex flex-col justify-between gap-1">
                      <div className="flex items-center gap-1.5 text-zinc-400 font-mono text-[10px] uppercase">
                        <HardDrive className="w-3.5 h-3.5"/>
                        <span>Storage ({activeHostKey})</span>
                      </div>
                      <div className="font-mono text-sm font-semibold tabular text-white">
                        {activeTele ? `${activeTele.disk_used_gb} / ${activeTele.disk_total_gb} GB` : '--'}
                      </div>
                    </div>

                    <div className="surface-well rounded-2xl p-3 flex flex-col justify-between gap-1">
                      <div className="flex items-center gap-1.5 text-zinc-400 font-mono text-[10px] uppercase">
                        <Wifi className="w-3.5 h-3.5"/>
                        <span>Net I/O ({activeHostKey})</span>
                      </div>
                      <div className="font-mono text-xs tabular text-zinc-200">
                        {activeTele
                          ? `↓ ${activeTele.net_rx_kbps}  ↑ ${activeTele.net_tx_kbps} KB/s`
                          : '--'}
                      </div>
                    </div>
                  </div>
                </div>

                <div className="surface-well rounded-2xl p-3 flex flex-col gap-2 min-h-[160px]">
                  <div className="flex items-center justify-between">
                    <span className="font-mono text-[10px] uppercase tracking-[0.14em] text-zinc-400">
                      Top Processes · {activeHostKey.toUpperCase()}
                    </span>
                    <span className="font-mono text-[9.5px] text-zinc-600">
                      {activeTele?.game_mode ? 'GAME MODE · PAUSED' : 'TAP × TO KILL'}
                    </span>
                  </div>
                  <div className="flex flex-col gap-1.5 overflow-y-auto no-scrollbar">
                    {activeTele?.game_mode ? (
                      <div className="text-xs font-mono text-zinc-400 py-6 text-center">
                        Process scanning paused for maximum Valorant FPS.
                      </div>
                    ) : activeTele?.top_procs?.length ? (
                      activeTele.top_procs.map((p) => (
                        <div
                          key={p.pid}
                          className="flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-xl bg-white/[0.03] border border-white/[0.06]"
                        >
                          <div className="min-w-0 flex-1">
                            <div className="text-xs font-medium text-zinc-100 truncate">{p.name}</div>
                            <div className="font-mono text-[9.5px] text-zinc-500 tabular">
                              PID {p.pid} · {p.mem_mb} MB
                            </div>
                          </div>
                          <span className="font-mono text-[11px] tabular text-zinc-300 shrink-0">
                            {p.cpu_pct.toFixed(1)}%
                          </span>
                          <button
                            onClick={() => {
                              playTick(680);
                              killProcess(activeHostKey, p.pid);
                            }}
                            className="p-1.5 rounded-lg bg-white/[0.06] border border-white/10 text-zinc-300 hover:bg-white hover:text-black cursor-pointer transition-colors"
                            title={`Kill ${p.name}`}
                          >
                            <X className="w-3 h-3"/>
                          </button>
                        </div>
                      ))
                    ) : (
                      <div className="text-xs text-zinc-600 py-4 text-center">Waiting for host telemetry...</div>
                    )}
                  </div>
                </div>
              </motion.div>
            )}

            {/* 6. DUAL-PC BRIDGE + CLIP DROP + FREE WEB AI PACKER */}
            {page === 'bridge' && (
              <motion.div
                key="bridge"
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -6 }}
                transition={{ duration: 0.14 }}
                className="grid grid-cols-1 landscape:grid-cols-2 gap-2.5 h-full"
              >
                <div className="surface-well rounded-2xl p-3 flex flex-col justify-between gap-2">
                  <div className="flex items-center justify-between">
                    <span className="font-mono text-[10px] uppercase tracking-[0.14em] text-zinc-400">
                      Universal Clipboard & Drop
                    </span>
                    <div className="flex gap-1">
                      <button
                        onClick={() => {
                          playTick(1100);
                          pullClipboard('mac');
                        }}
                        className="px-2 py-1 rounded-lg bg-white/[0.06] text-[10px] font-mono text-zinc-200 flex items-center gap-1 cursor-pointer"
                      >
                        <ArrowDownToLine className="w-3 h-3"/> Mac
                      </button>
                      <button
                        onClick={() => {
                          playTick(1100);
                          pullClipboard('win');
                        }}
                        className="px-2 py-1 rounded-lg bg-white/[0.06] text-[10px] font-mono text-zinc-200 flex items-center gap-1 cursor-pointer"
                      >
                        <ArrowDownToLine className="w-3 h-3"/> Win
                      </button>
                    </div>
                  </div>

                  <textarea
                    value={clipboardText}
                    onChange={(e) => setClipboardText(e.target.value)}
                    placeholder="Pull clipboard from Mac/Windows or type text/links to beam..."
                    className="flex-1 min-h-[60px] w-full rounded-xl bg-black/50 border border-white/[0.09] p-2.5 font-mono text-xs text-zinc-100 outline-none focus:border-white/40 resize-none"
                  />

                  <div className="grid grid-cols-4 gap-1.5">
                    <button
                      onClick={() => {
                        playTick(1200);
                        pushClipboard('mac', clipboardText, false);
                      }}
                      className="py-1.5 rounded-xl bg-white/[0.08] hover:bg-white/[0.15] text-[11px] font-medium text-zinc-100 flex items-center justify-center gap-1 cursor-pointer"
                    >
                      <ClipboardCopy className="w-3 h-3"/> Mac
                    </button>
                    <button
                      onClick={() => {
                        playTick(1200);
                        pushClipboard('win', clipboardText, false);
                      }}
                      className="py-1.5 rounded-xl bg-white/[0.08] hover:bg-white/[0.15] text-[11px] font-medium text-zinc-100 flex items-center justify-center gap-1 cursor-pointer"
                    >
                      <ClipboardCopy className="w-3 h-3"/> Win
                    </button>
                    <button
                      onClick={() => {
                        playTick(1350);
                        pushClipboard(target, clipboardText, true);
                      }}
                      className="py-1.5 rounded-xl bg-white text-[11px] font-semibold text-black flex items-center justify-center gap-1 cursor-pointer"
                    >
                      <Send className="w-3 h-3"/> Paste
                    </button>
                    <button
                      disabled={uploading}
                      onClick={() => {
                        playTick(1250);
                        fileInputRef.current?.click();
                      }}
                      className="py-1.5 rounded-xl bg-white/[0.12] border border-white/20 text-[11px] font-semibold text-white flex items-center justify-center gap-1 cursor-pointer disabled:opacity-50"
                      title="Beam clips/photos straight to ~/GlassDeck/Inbox"
                    >
                      <Upload className="w-3 h-3"/> {uploading ? '...' : 'Clip'}
                    </button>
                  </div>
                </div>

                <div className="grid grid-cols-2 gap-2 auto-rows-fr">
                  <KeyTile
                    label="Debug GDScript"
                    hotkey="Pack + Claude"
                    inverted
                    icon={<Gamepad2 className="w-4 h-4"/>}
                    onPress={() => packPrompt(target, 'godot_debug', 'claude')}
                  />
                  <KeyTile
                    label="Code Review"
                    hotkey="Pack + Gemini"
                    icon={<Code2 className="w-4 h-4"/>}
                    onPress={() => packPrompt(target, 'code_review', 'gemini')}
                  />
                  <KeyTile
                    label="Moto Reel Hook"
                    hotkey="Pack + Claude"
                    icon={<Film className="w-4 h-4"/>}
                    onPress={() => packPrompt(target, 'moto_hook', 'claude')}
                  />
                  <KeyTile
                    label="Startup Roast"
                    hotkey="Pack + Gemini"
                    icon={<Sparkles className="w-4 h-4"/>}
                    onPress={() => packPrompt(target, 'startup_roast', 'gemini')}
                  />
                  <KeyTile label="Claude Web" hotkey="Open Tab" icon={<Globe className="w-4 h-4"/>} onPress={() => openApp('claude')} />
                  <KeyTile label="Gemini Web" hotkey="Open Tab" icon={<Globe className="w-4 h-4"/>} onPress={() => openApp('gemini')} />
                </div>
              </motion.div>
            )}

            {/* 7. DESK UTILITIES */}
            {page === 'desk' && (
              <motion.div
                key="desk"
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -6 }}
                transition={{ duration: 0.14 }}
                className="grid grid-cols-1 landscape:grid-cols-2 gap-2.5 h-full"
              >
                <div className="flex flex-col gap-2">
                  <PomodoroWidget/>
                  <div className="grid grid-cols-2 gap-2">
                    <KeyTile label="YouTube" hotkey="Launch" icon={<Globe className="w-4 h-4"/>} onPress={() => openApp('youtube')} />
                    <HoldKeyTile label="Sleep Laptop" icon={<Moon className="w-4 h-4"/>} onConfirm={() => fire('sys.sleep')} />
                  </div>
                </div>

                <div className="surface-well rounded-2xl p-3 flex flex-col justify-between gap-2">
                  <div className="flex items-center justify-between">
                    <span className="font-mono text-[10px] uppercase tracking-[0.14em] text-zinc-400">
                      Idea Vault · ~/GlassDeck/notes.md
                    </span>
                    <div className="flex gap-1">
                      {['Startup', 'Game', 'Reel'].map((t) => (
                        <button
                          key={t}
                          onClick={() => setNoteTag(t)}
                          className={`px-2 py-0.5 rounded-md font-mono text-[10px] cursor-pointer ${
                            noteTag === t
                              ? 'bg-white text-black font-semibold'
                              : 'bg-white/[0.06] text-zinc-400'
                          }`}
                        >
                          {t}
                        </button>
                      ))}
                    </div>
                  </div>

                  <textarea
                    value={noteBody}
                    onChange={(e) => setNoteBody(e.target.value)}
                    placeholder="Capture a startup idea, Godot mechanic, or motorcycle reel concept..."
                    className="flex-1 min-h-[76px] w-full rounded-xl bg-black/50 border border-white/[0.09] p-2.5 text-xs text-zinc-100 outline-none focus:border-white/40 resize-none"
                  />

                  <button
                    onClick={() => {
                      if (!noteBody.trim()) return;
                      playTick(1300);
                      saveNote(target, noteTag, noteBody.trim());
                      setNoteBody('');
                    }}
                    className="w-full py-2 rounded-xl bg-white text-black font-semibold text-xs cursor-pointer active:scale-[0.98] transition-transform"
                  >
                    Save to {target === 'both' ? 'Both Laptops' : target.toUpperCase()} Vault
                  </button>
                </div>
              </motion.div>
            )}
          </AnimatePresence>
        </main>

        {/* PORTRAIT BOTTOM DOCK */}
        <nav className="landscape:hidden relative z-20 flex justify-center shrink-0">
          <div className="surface-rail rounded-2xl p-1 flex items-center gap-0.5 w-full justify-between">
            {navItems.map((tab) => {
              const active = page === tab.id;
              return (
                <button
                  key={tab.id}
                  onClick={() => {
                    playTick(1120);
                    setPage(tab.id);
                  }}
                  className={`flex-1 flex flex-col items-center justify-center gap-0.5 py-1.5 rounded-xl transition-colors cursor-pointer ${
                    active ? 'bg-white text-black' : 'text-zinc-500'
                  }`}
                >
                  {tab.icon}
                  <span className="text-[8.5px] font-semibold leading-none">{tab.label}</span>
                </button>
              );
            })}
          </div>
        </nav>
      </div>

      {/* TOAST FEEDBACK PILL */}
      <AnimatePresence>
        {toast && (
          <motion.div
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 12 }}
            className="fixed bottom-16 landscape:bottom-4 left-1/2 -translate-x-1/2 z-40 surface-rail rounded-full px-4 py-1.5 font-mono text-[11px] text-white border-white/25"
          >
            {toast}
          </motion.div>
        )}
      </AnimatePresence>

      {/* ALWAYS-ON DISPLAY OVERLAY */}
      <AnimatePresence>
        {aodMode && (
          <AlwaysOnDisplay
            mac={telemetry.mac}
            win={telemetry.win}
            onExit={() => setAodMode(false)}
          />
        )}
      </AnimatePresence>

      {/* HOST CONNECTION MODAL */}
      <AnimatePresence>
        {showConfig && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 backdrop-blur-md p-4"
          >
            <motion.div
              initial={{ scale: 0.95, opacity: 0 }}
              animate={{ scale: 1, opacity: 1 }}
              exit={{ scale: 0.95, opacity: 0 }}
              className="surface-rail w-full max-w-md rounded-3xl p-5 space-y-4"
            >
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <Cpu className="w-4 h-4 text-white"/>
                  <h2 className="text-sm font-semibold tracking-tight">Connected Workstations</h2>
                </div>
                <button
                  onClick={() => setShowConfig(false)}
                  className="p-1.5 rounded-full bg-white/10 text-zinc-300 cursor-pointer"
                >
                  <X className="w-4 h-4"/>
                </button>
              </div>

              <div className="space-y-3">
                <div>
                  <label className="font-mono text-[10px] uppercase tracking-wider text-zinc-400 block mb-1">
                    MacBook Agent WS
                  </label>
                  <input
                    value={macInput}
                    onChange={(e) => setMacInput(e.target.value)}
                    placeholder="ws://192.168.1.10:8765/ws"
                    className="w-full rounded-xl bg-black/60 border border-white/15 px-3.5 py-2.5 font-mono text-xs text-white outline-none focus:border-white"
                  />
                </div>
                <div>
                  <label className="font-mono text-[10px] uppercase tracking-wider text-zinc-400 block mb-1">
                    Windows Agent WS
                  </label>
                  <input
                    value={winInput}
                    onChange={(e) => setWinInput(e.target.value)}
                    placeholder="ws://192.168.1.15:8765/ws"
                    className="w-full rounded-xl bg-black/60 border border-white/15 px-3.5 py-2.5 font-mono text-xs text-white outline-none focus:border-white"
                  />
                </div>
              </div>

              <button
                onClick={() => {
                  updateUrl('mac', macInput);
                  updateUrl('win', winInput);
                  setShowConfig(false);
                }}
                className="w-full py-2.5 rounded-xl bg-white text-black font-semibold text-xs tracking-wide cursor-pointer"
              >
                Save & Reconnect
              </button>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}