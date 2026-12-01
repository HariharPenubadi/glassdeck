import { useState, useCallback, type ReactNode } from 'react';
import { motion, AnimatePresence } from 'motion/react';
import {
  Play, Pause, SkipForward, SkipBack, Volume2, Volume1, VolumeX,
  Scissors, Undo2, Save, Copy, Clipboard, Square, RefreshCw,
  Gamepad2, Film, Cpu, Settings, ChevronLeft, ChevronRight,
  Sparkles, Rewind, FastForward, Brackets, Laptop, Monitor, X
} from 'lucide-react';
import { useDualHost, type TargetMode, type Telemetry } from './hooks/useDualHost';

type DeckPage = 'core' | 'godot' | 'davinci';

// Subtle synthesized glass tap audio
let audioCtx: AudioContext | null = null;
function playGlassClick() {
  try {
    if (!audioCtx) audioCtx = new AudioContext();
    const osc = audioCtx.createOscillator();
    const gain = audioCtx.createGain();
    osc.type = 'sine';
    osc.frequency.setValueAtTime(920, audioCtx.currentTime);
    osc.frequency.exponentialRampToValueAtTime(340, audioCtx.currentTime + 0.035);
    gain.gain.setValueAtTime(0.06, audioCtx.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.001, audioCtx.currentTime + 0.04);
    osc.connect(gain);
    gain.connect(audioCtx.destination);
    osc.start();
    osc.stop(audioCtx.currentTime + 0.045);
  } catch {
    // AudioContext blocked until first gesture
  }
}

interface GlassButtonProps {
  label: string;
  sublabel?: string;
  icon: ReactNode;
  accent?: string;
  span?: string;
  onPress: () => void;
}

function GlassButton({ label, sublabel, icon, accent = 'text-white', span = '', onPress }: GlassButtonProps) {
  return (
    <motion.button
      whileTap={{ scale: 0.93 }}
      transition={{ type: 'spring', stiffness: 520, damping: 28 }}
      onClick={() => {
        playGlassClick();
        onPress();
      }}
      className={`glass-tile relative overflow-hidden rounded-3xl p-3.5 flex flex-col items-start justify-between text-left cursor-pointer active:brightness-125 ${span}`}
    >
      <div className={`p-2 rounded-2xl bg-white/8 border border-white/10 ${accent}`}>
        {icon}
      </div>
      <div className="mt-2">
        <div className="text-[13px] font-semibold tracking-tight text-white/95 leading-tight">
          {label}
        </div>
        {sublabel && (
          <div className="text-[10px] font-medium text-white/45 mt-0.5">{sublabel}</div>
        )}
      </div>
    </motion.button>
  );
}

function TelemetryCard({
  title,
  connected,
  data,
  icon,
}: {
  title: string;
  connected: boolean;
  data: Telemetry | null;
  icon: ReactNode;
}) {
  const ramPct = data && data.ram_total_gb > 0
    ? Math.min(100, Math.round((data.ram_used_gb / data.ram_total_gb) * 100))
    : 0;

  return (
    <div className="glass-well rounded-3xl p-3.5 flex flex-col justify-between gap-2">
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-2 text-xs font-semibold text-white/85">
          {icon}
          <span className="truncate">{data?.host || title}</span>
        </div>
        <span
          className={`h-2 w-2 rounded-full ${
            connected
              ? 'bg-emerald-400 shadow-[0_0_10px_rgba(52,211,153,0.9)]'
              : 'bg-rose-500/70'
          }`}
        />
      </div>

      {data ? (
        <div className="grid grid-cols-2 gap-2.5 mt-1">
          <div>
            <div className="flex justify-between text-[10px] text-white/55 mb-1">
              <span>CPU</span>
              <span className="text-cyan-300 font-semibold">{data.cpu_pct.toFixed(0)}%</span>
            </div>
            <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
              <div
                className="h-full rounded-full bg-gradient-to-r from-cyan-400 to-blue-500 transition-all duration-500"
                style={{ width: `${Math.min(100, data.cpu_pct)}%` }}
              />
            </div>
          </div>
          <div>
            <div className="flex justify-between text-[10px] text-white/55 mb-1">
              <span>RAM</span>
              <span className="text-violet-300 font-semibold">
                {data.ram_used_gb}/{data.ram_total_gb}G
              </span>
            </div>
            <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
              <div
                className="h-full rounded-full bg-gradient-to-r from-violet-400 to-fuchsia-500 transition-all duration-500"
                style={{ width: `${ramPct}%` }}
              />
            </div>
          </div>
        </div>
      ) : (
        <div className="text-[11px] text-white/35">Waiting for agent...</div>
      )}
    </div>
  );
}

export default function App() {
  const { urls, updateUrl, status, telemetry, trigger } = useDualHost();
  const [target, setTarget] = useState<TargetMode>('mac');
  const [page, setPage] = useState<DeckPage>('core');
  const [showConfig, setShowConfig] = useState(false);
  const [macInput, setMacInput] = useState(urls.mac);
  const [winInput, setWinInput] = useState(urls.win);

  const fire = useCallback((id: string) => trigger(target, id), [target, trigger]);

  const saveHosts = () => {
    updateUrl('mac', macInput);
    updateUrl('win', winInput);
    setShowConfig(false);
  };

  return (
    <div className="relative h-full w-full flex flex-col overflow-hidden bg-[#05060A] px-4 pt-[max(1rem,env(safe-area-inset-top))] pb-[max(1rem,env(safe-area-inset-bottom))]">
      {/* Ambient glass refraction orbs */}
      <div className="pointer-events-none fixed inset-0 overflow-hidden">
        <div className="ambient-orb absolute -top-24 -left-24 h-80 w-80 rounded-full bg-indigo-600/25 blur-[110px]" />
        <div className="ambient-orb absolute top-1/2 -right-24 h-80 w-80 rounded-full bg-cyan-500/20 blur-[120px]" />
        <div className="ambient-orb absolute -bottom-24 left-1/3 h-72 w-72 rounded-full bg-fuchsia-600/20 blur-[110px]" />
      </div>

      {/* Top Glass Header */}
      <header className="relative z-10 flex items-center justify-between gap-2 mb-3">
        <div className="glass-pill rounded-full p-1 flex items-center gap-1">
          {(['mac', 'win', 'both'] as TargetMode[]).map((mode) => (
            <button
              key={mode}
              onClick={() => {
                playGlassClick();
                setTarget(mode);
              }}
              className={`px-3 py-1.5 rounded-full text-xs font-semibold transition-all cursor-pointer ${
                target === mode
                  ? 'bg-white/20 text-white shadow-sm'
                  : 'text-white/50 hover:text-white/80'
              }`}
            >
              {mode === 'mac' ? 'MacBook' : mode === 'win' ? 'Windows' : 'Both'}
            </button>
          ))}
        </div>

        <button
          onClick={() => setShowConfig(true)}
          className="glass-pill p-2.5 rounded-full text-white/75 hover:text-white cursor-pointer"
          aria-label="Host Settings"
        >
          <Settings className="w-4 h-4" />
        </button>
      </header>

      {/* Dual-Host Live Telemetry Strip */}
      <section className="relative z-10 grid grid-cols-2 gap-2.5 mb-3">
        <TelemetryCard
          title="MacBook Air"
          connected={status.mac}
          data={telemetry.mac}
          icon={<Laptop className="w-3.5 h-3.5 text-cyan-300" />}
        />
        <TelemetryCard
          title="Windows PC"
          connected={status.win}
          data={telemetry.win}
          icon={<Monitor className="w-3.5 h-3.5 text-violet-300" />}
        />
      </section>

      {/* Main Deck Grid */}
      <main className="relative z-10 flex-1 overflow-y-auto">
        <AnimatePresence mode="wait">
          {page === 'core' && (
            <motion.div
              key="core"
              initial={{ opacity: 0, y: 8 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -8 }}
              transition={{ duration: 0.18 }}
              className="grid grid-cols-3 sm:grid-cols-4 gap-2.5 h-full auto-rows-fr"
            >
              <GlassButton label="Prev" icon={<SkipBack className="w-5 h-5" />} onPress={() => fire('media.prev')} />
              <GlassButton label="Play / Pause" accent="text-cyan-300" icon={<Play className="w-5 h-5" />} onPress={() => fire('media.play_pause')} />
              <GlassButton label="Next" icon={<SkipForward className="w-5 h-5" />} onPress={() => fire('media.next')} />

              <GlassButton label="Vol Down" icon={<Volume1 className="w-5 h-5" />} onPress={() => fire('media.vol_down')} />
              <GlassButton label="Mute" accent="text-rose-300" icon={<VolumeX className="w-5 h-5" />} onPress={() => fire('media.mute')} />
              <GlassButton label="Vol Up" icon={<Volume2 className="w-5 h-5" />} onPress={() => fire('media.vol_up')} />

              <GlassButton label="Save" sublabel="Cmd / Ctrl + S" accent="text-emerald-300" icon={<Save className="w-5 h-5" />} onPress={() => fire('sys.save')} />
              <GlassButton label="Copy" sublabel="Cmd / Ctrl + C" icon={<Copy className="w-5 h-5" />} onPress={() => fire('sys.copy')} />
              <GlassButton label="Paste" sublabel="Cmd / Ctrl + V" icon={<Clipboard className="w-5 h-5" />} onPress={() => fire('sys.paste')} />
            </motion.div>
          )}

          {page === 'godot' && (
            <motion.div
              key="godot"
              initial={{ opacity: 0, y: 8 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -8 }}
              transition={{ duration: 0.18 }}
              className="grid grid-cols-2 sm:grid-cols-4 gap-2.5 h-full auto-rows-fr"
            >
              <GlassButton label="Play Project" sublabel="F5" accent="text-emerald-300" span="col-span-2" icon={<Play className="w-6 h-6" />} onPress={() => fire('godot.play')} />
              <GlassButton label="Play Scene" sublabel="F6" accent="text-cyan-300" icon={<Gamepad2 className="w-5 h-5" />} onPress={() => fire('godot.play_scene')} />
              <GlassButton label="Stop Game" sublabel="F8" accent="text-rose-400" icon={<Square className="w-5 h-5" />} onPress={() => fire('godot.stop')} />
              <GlassButton label="Save Scene" sublabel="Cmd/Ctrl + S" accent="text-amber-300" icon={<Save className="w-5 h-5" />} onPress={() => fire('sys.save')} />
              <GlassButton label="Reload" sublabel="Shift+Mod+R" accent="text-violet-300" icon={<RefreshCw className="w-5 h-5" />} onPress={() => fire('godot.reload')} />
            </motion.div>
          )}

          {page === 'davinci' && (
            <motion.div
              key="davinci"
              initial={{ opacity: 0, y: 8 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -8 }}
              transition={{ duration: 0.18 }}
              className="grid grid-cols-3 sm:grid-cols-4 gap-2.5 h-full auto-rows-fr"
            >
              <GlassButton label="Blade Cut" sublabel="Mod + B" accent="text-amber-300" icon={<Scissors className="w-5 h-5" />} onPress={() => fire('davinci.blade')} />
              <GlassButton label="Play / Stop" sublabel="Space" accent="text-cyan-300" icon={<Pause className="w-5 h-5" />} onPress={() => fire('davinci.play_stop')} />
              <GlassButton label="Undo" sublabel="Mod + Z" accent="text-rose-300" icon={<Undo2 className="w-5 h-5" />} onPress={() => fire('sys.undo')} />

              <GlassButton label="Shuttle J" sublabel="Reverse" icon={<Rewind className="w-5 h-5" />} onPress={() => fire('davinci.shuttle_rev')} />
              <GlassButton label="Stop K" sublabel="Hold" icon={<Square className="w-5 h-5" />} onPress={() => fire('davinci.shuttle_stop')} />
              <GlassButton label="Shuttle L" sublabel="Forward" icon={<FastForward className="w-5 h-5" />} onPress={() => fire('davinci.shuttle_fwd')} />

              <GlassButton label="Mark In" sublabel="I" icon={<Brackets className="w-5 h-5" />} onPress={() => fire('davinci.mark_in')} />
              <GlassButton label="Dissolve" sublabel="Mod + T" accent="text-fuchsia-300" icon={<Sparkles className="w-5 h-5" />} onPress={() => fire('davinci.dissolve')} />
              <GlassButton label="Mark Out" sublabel="O" icon={<Brackets className="w-5 h-5" />} onPress={() => fire('davinci.mark_out')} />

              <GlassButton label="-1 Frame" sublabel="Left Arrow" icon={<ChevronLeft className="w-5 h-5" />} onPress={() => fire('davinci.frame_prev')} />
              <GlassButton label="Save Edit" sublabel="Mod + S" accent="text-emerald-300" icon={<Save className="w-5 h-5" />} onPress={() => fire('sys.save')} />
              <GlassButton label="+1 Frame" sublabel="Right Arrow" icon={<ChevronRight className="w-5 h-5" />} onPress={() => fire('davinci.frame_next')} />
            </motion.div>
          )}
        </AnimatePresence>
      </main>

      {/* Bottom Floating Glass Dock */}
      <nav className="relative z-10 mt-3 flex justify-center">
        <div className="glass-pill rounded-full p-1.5 flex items-center gap-1.5">
          {[
            { id: 'core' as DeckPage, label: 'Core', icon: <Cpu className="w-4 h-4" /> },
            { id: 'godot' as DeckPage, label: 'Godot 4', icon: <Gamepad2 className="w-4 h-4" /> },
            { id: 'davinci' as DeckPage, label: 'DaVinci', icon: <Film className="w-4 h-4" /> },
          ].map((tab) => (
            <button
              key={tab.id}
              onClick={() => {
                playGlassClick();
                setPage(tab.id);
              }}
              className={`flex items-center gap-2 px-4 py-2 rounded-full text-xs font-semibold transition-all cursor-pointer ${
                page === tab.id
                  ? 'bg-white/20 text-white shadow-sm'
                  : 'text-white/50 hover:text-white/80'
              }`}
            >
              {tab.icon}
              <span>{tab.label}</span>
            </button>
          ))}
        </div>
      </nav>

      {/* Host Connection Modal */}
      <AnimatePresence>
        {showConfig && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 backdrop-blur-md p-4"
          >
            <motion.div
              initial={{ scale: 0.94, opacity: 0 }}
              animate={{ scale: 1, opacity: 1 }}
              exit={{ scale: 0.94, opacity: 0 }}
              className="glass-tile w-full max-w-md rounded-3xl p-5 space-y-4"
            >
              <div className="flex items-center justify-between">
                <h2 className="text-base font-semibold">Connected Workstations</h2>
                <button
                  onClick={() => setShowConfig(false)}
                  className="p-1.5 rounded-full bg-white/10 text-white/70 cursor-pointer"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>

              <div className="space-y-3">
                <div>
                  <label className="text-xs text-white/60 block mb-1">MacBook Agent WebSocket URL</label>
                  <input
                    value={macInput}
                    onChange={(e) => setMacInput(e.target.value)}
                    placeholder="ws://192.168.1.10:8765/ws"
                    className="w-full rounded-2xl bg-black/40 border border-white/15 px-3.5 py-2.5 text-sm text-white outline-none focus:border-cyan-400"
                  />
                </div>
                <div>
                  <label className="text-xs text-white/60 block mb-1">Windows Agent WebSocket URL</label>
                  <input
                    value={winInput}
                    onChange={(e) => setWinInput(e.target.value)}
                    placeholder="ws://192.168.1.15:8765/ws"
                    className="w-full rounded-2xl bg-black/40 border border-white/15 px-3.5 py-2.5 text-sm text-white outline-none focus:border-violet-400"
                  />
                </div>
              </div>

              <button
                onClick={saveHosts}
                className="w-full py-2.5 rounded-2xl bg-white text-black font-semibold text-sm cursor-pointer active:scale-98 transition-transform"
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