import { useState, useRef, useEffect, type ReactNode } from 'react';
import { motion } from 'motion/react';
import { Play, Pause, RotateCcw, Moon } from 'lucide-react';
import type { Telemetry } from '../hooks/useDualHost';

// Precision mechanical tick synthesizer
let audioCtx: AudioContext | null = null;
export function playTick(freq = 1100, vol = 0.045) {
  try {
    if (!audioCtx) audioCtx = new AudioContext();
    const osc = audioCtx.createOscillator();
    const gain = audioCtx.createGain();
    osc.type = 'triangle';
    osc.frequency.setValueAtTime(freq, audioCtx.currentTime);
    osc.frequency.exponentialRampToValueAtTime(freq * 0.35, audioCtx.currentTime + 0.022);
    gain.gain.setValueAtTime(vol, audioCtx.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.0008, audioCtx.currentTime + 0.026);
    osc.connect(gain);
    gain.connect(audioCtx.destination);
    osc.start();
    osc.stop(audioCtx.currentTime + 0.03);
  } catch {
    // ignored until first gesture
  }
}

export type LedColor = 'none' | 'signal' | 'green' | 'red' | 'amber';

const LED_STYLE: Record<LedColor, string> = {
  none: '',
  signal: 'bg-[#FF5A1F] shadow-[0_0_8px_rgba(255,90,31,0.85)]',
  green: 'bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.8)]',
  red: 'bg-rose-500 shadow-[0_0_8px_rgba(244,63,94,0.8)]',
  amber: 'bg-amber-400 shadow-[0_0_8px_rgba(251,191,36,0.8)]',
};

interface KeyTileProps {
  label: string;
  hotkey?: string;
  icon: ReactNode;
  led?: LedColor;
  highlight?: boolean;
  span?: string;
  onPress: () => void;
}

export function KeyTile({
  label,
  hotkey,
  icon,
  led = 'none',
  highlight = false,
  span = '',
  onPress,
}: KeyTileProps) {
  return (
    <motion.button
      whileTap={{ scale: 0.96, y: 1 }}
      transition={{ type: 'spring', stiffness: 650, damping: 32 }}
      onClick={() => {
        playTick(highlight ? 1320 : 980);
        onPress();
      }}
      className={`surface-key relative rounded-2xl px-3 py-2.5 flex flex-col landscape:flex-row landscape:items-center justify-between landscape:justify-start landscape:gap-3 text-left cursor-pointer overflow-hidden min-h-[64px] landscape:min-h-0 ${
        highlight ? 'border-[#FF5A1F]/45 bg-[#FF5A1F]/[0.11]!' : ''
      } ${span}`}
    >
      {led !== 'none' && (
        <span className={`absolute top-2.5 right-2.5 h-1.5 w-1.5 rounded-full ${LED_STYLE[led]}`} />
      )}

      <div
        className={`shrink-0 flex items-center justify-center w-8 h-8 landscape:w-7 landscape:h-7 rounded-xl border ${
          highlight
            ? 'bg-[#FF5A1F]/20 border-[#FF5A1F]/40 text-[#FF7A45]'
            : 'bg-white/[0.05] border-white/[0.08] text-zinc-200'
        }`}
      >
        {icon}
      </div>

      <div className="min-w-0 flex-1 mt-auto landscape:mt-0">
        <div className="text-[12.5px] landscape:text-[12px] font-medium tracking-[-0.01em] text-zinc-100 truncate leading-snug">
          {label}
        </div>
        {hotkey && (
          <div className="font-mono text-[9.5px] text-zinc-500 uppercase tracking-wider truncate mt-0.5">
            {hotkey}
          </div>
        )}
      </div>
    </motion.button>
  );
}

/** PhoneBox-style hold-to-confirm safety key (1.1s press required) */
export function HoldKeyTile({
  label,
  icon,
  onConfirm,
}: {
  label: string;
  icon: ReactNode;
  onConfirm: () => void;
}) {
  const [progress, setProgress] = useState(0);
  const rafRef = useRef<number | null>(null);
  const startRef = useRef<number>(0);

  const stop = () => {
    if (rafRef.current) cancelAnimationFrame(rafRef.current);
    rafRef.current = null;
    setProgress(0);
  };

  const start = () => {
    startRef.current = performance.now();
    const tick = (now: number) => {
      const pct = Math.min(1, (now - startRef.current) / 1100);
      setProgress(pct);
      if (pct >= 1) {
        playTick(620, 0.08);
        onConfirm();
        stop();
      } else {
        rafRef.current = requestAnimationFrame(tick);
      }
    };
    rafRef.current = requestAnimationFrame(tick);
  };

  return (
    <button
      onPointerDown={start}
      onPointerUp={stop}
      onPointerLeave={stop}
      onPointerCancel={stop}
      className="surface-key relative rounded-2xl px-3 py-2.5 flex flex-col landscape:flex-row landscape:items-center justify-between landscape:justify-start landscape:gap-3 text-left cursor-pointer overflow-hidden min-h-[64px] landscape:min-h-0 select-none"
    >
      {/* Animated fill progress bar */}
      <div
        className="pointer-events-none absolute inset-y-0 left-0 bg-rose-500/25 transition-none"
        style={{ width: `${progress * 100}%` }}
      />
      <span className="absolute top-2.5 right-2.5 h-1.5 w-1.5 rounded-full bg-rose-500/80" />
      <div className="relative z-10 shrink-0 w-8 h-8 landscape:w-7 landscape:h-7 rounded-xl bg-rose-500/10 border border-rose-500/25 text-rose-400 flex items-center justify-center">
        {icon}
      </div>
      <div className="relative z-10 min-w-0 flex-1 mt-auto landscape:mt-0">
        <div className="text-[12.5px] landscape:text-[12px] font-medium text-zinc-100 truncate">
          {label}
        </div>
        <div className="font-mono text-[9.5px] text-rose-400/80 uppercase tracking-wider mt-0.5">
          {progress > 0 ? 'Hold...' : 'Hold 1.1s'}
        </div>
      </div>
    </button>
  );
}

/** Machined Touch Jog-Wheel for DaVinci Resolve frame scrubbing */
export function TouchJogWheel({
  onStep,
}: {
  onStep: (dir: 'prev' | 'next') => void;
}) {
  const [delta, setDelta] = useState(0);
  const [offset, setOffset] = useState(0);
  const lastXRef = useRef<number | null>(null);
  const accumRef = useRef(0);

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.currentTarget.setPointerCapture(e.pointerId);
    lastXRef.current = e.clientX;
    accumRef.current = 0;
    setDelta(0);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (lastXRef.current === null) return;
    const dx = e.clientX - lastXRef.current;
    lastXRef.current = e.clientX;
    accumRef.current += dx;
    setOffset((o) => (o + dx) % 24);

    const STEP_PX = 16;
    while (accumRef.current >= STEP_PX) {
      accumRef.current -= STEP_PX;
      setDelta((d) => d + 1);
      playTick(1400, 0.03);
      onStep('next');
    }
    while (accumRef.current <= -STEP_PX) {
      accumRef.current += STEP_PX;
      setDelta((d) => d - 1);
      playTick(1150, 0.03);
      onStep('prev');
    }
  };

  const handlePointerUp = () => {
    lastXRef.current = null;
  };

  return (
    <div
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerCancel={handlePointerUp}
      className="surface-well relative rounded-2xl px-4 py-2.5 flex flex-col justify-between overflow-hidden cursor-ew-resize touch-none select-none col-span-2 sm:col-span-2"
    >
      <div className="flex items-center justify-between">
        <span className="font-mono text-[10px] uppercase tracking-[0.14em] text-zinc-400">
          Jog Shuttle · Frame Scrub
        </span>
        <span className="font-mono text-[11px] font-semibold tabular text-[#FF5A1F]">
          {delta === 0 ? 'DRAG ◀ ▶' : delta > 0 ? `+${delta}f` : `${delta}f`}
        </span>
      </div>

      {/* Knurled precision ruler ticks */}
      <div className="relative h-7 mt-1.5 overflow-hidden flex items-center">
        <div
          className="flex items-end gap-[11px] will-change-transform"
          style={{ transform: `translateX(${offset}px)` }}
        >
          {Array.from({ length: 42 }).map((_, i) => (
            <div
              key={i}
              className={`w-[1.5px] rounded-full ${
                i % 5 === 0 ? 'h-5 bg-zinc-300/60' : 'h-3 bg-zinc-600/60'
              }`}
            />
          ))}
        </div>
        {/* Center signal reticle */}
        <div className="pointer-events-none absolute left-1/2 top-0 bottom-0 w-[2px] -translate-x-1/2 bg-[#FF5A1F] shadow-[0_0_10px_#FF5A1F]" />
      </div>
    </div>
  );
}

/** Crisp SVG live sparkline */
export function Sparkline({ data, accent = '#F4F4F6' }: { data: number[]; accent?: string }) {
  const max = Math.max(100, ...data);
  const w = 140;
  const h = 32;
  const pts = data
    .map((v, i) => {
      const x = (i / Math.max(1, data.length - 1)) * w;
      const y = h - (v / max) * (h - 4) - 2;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(' ');

  return (
    <svg viewBox={`0 0 ${w} ${h}`} className="w-full h-8 overflow-visible">
      <polyline
        fill="none"
        stroke={accent}
        strokeWidth="1.6"
        strokeLinecap="round"
        strokeLinejoin="round"
        points={pts}
      />
    </svg>
  );
}

/** Studio Pomodoro Timer Widget */
export function PomodoroWidget() {
  const [duration, setDuration] = useState(25 * 60);
  const [remaining, setRemaining] = useState(25 * 60);
  const [running, setRunning] = useState(false);

  useEffect(() => {
    if (!running) return;
    const id = window.setInterval(() => {
      setRemaining((r) => {
        if (r <= 1) {
          setRunning(false);
          playTick(880, 0.1);
          return 0;
        }
        return r - 1;
      });
    }, 1000);
    return () => clearInterval(id);
  }, [running]);

  const mins = String(Math.floor(remaining / 60)).padStart(2, '0');
  const secs = String(remaining % 60).padStart(2, '0');
  const pct = duration > 0 ? remaining / duration : 0;

  const setPreset = (m: number) => {
    playTick(1050);
    setRunning(false);
    setDuration(m * 60);
    setRemaining(m * 60);
  };

  return (
    <div className="surface-well rounded-2xl p-3.5 flex flex-col justify-between gap-2.5">
      <div className="flex items-center justify-between">
        <span className="font-mono text-[10px] uppercase tracking-[0.14em] text-zinc-400">
          Focus Timer
        </span>
        <div className="flex gap-1">
          {[5, 25, 50].map((m) => (
            <button
              key={m}
              onClick={() => setPreset(m)}
              className={`px-2 py-0.5 rounded-md font-mono text-[10px] cursor-pointer ${
                duration === m * 60
                  ? 'bg-[#FF5A1F] text-white'
                  : 'bg-white/[0.06] text-zinc-400 hover:text-zinc-200'
              }`}
            >
              {m}m
            </button>
          ))}
        </div>
      </div>

      <div className="flex items-center justify-between gap-3">
        <div className="font-mono text-3xl font-semibold tracking-tight tabular text-zinc-100">
          {mins}:{secs}
        </div>
        <div className="flex items-center gap-1.5">
          <button
            onClick={() => {
              playTick(1200);
              setRunning((r) => !r);
            }}
            className={`p-2.5 rounded-xl cursor-pointer border ${
              running
                ? 'bg-[#FF5A1F]/20 border-[#FF5A1F]/40 text-[#FF7A45]'
                : 'bg-white/[0.08] border-white/10 text-white'
            }`}
          >
            {running ? <Pause className="w-4 h-4"/> : <Play className="w-4 h-4"/>}
          </button>
          <button
            onClick={() => {
              playTick(900);
              setRunning(false);
              setRemaining(duration);
            }}
            className="p-2.5 rounded-xl bg-white/[0.05] border border-white/10 text-zinc-400 cursor-pointer"
          >
            <RotateCcw className="w-4 h-4"/>
          </button>
        </div>
      </div>

      <div className="h-1 rounded-full bg-white/[0.07] overflow-hidden">
        <div
          className="h-full bg-[#FF5A1F] transition-all duration-700"
          style={{ width: `${pct * 100}%` }}
        />
      </div>
    </div>
  );
}

/** Ultra-minimal Always-On Display (AOD) overlay */
export function AlwaysOnDisplay({
  mac,
  win,
  onExit,
}: {
  mac: Telemetry | null;
  win: Telemetry | null;
  onExit: () => void;
}) {
  const [now, setNow] = useState(new Date());
  useEffect(() => {
    const id = setInterval(() => setNow(new Date()), 1000);
    return () => clearInterval(id);
  }, []);

  const timeStr = now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
  const dateStr = now.toLocaleDateString([], { weekday: 'short', month: 'short', day: 'numeric' });

  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      onClick={onExit}
      className="fixed inset-0 z-50 bg-black flex flex-col items-center justify-center gap-4 cursor-pointer safe-shell"
    >
      <div className="flex items-center gap-2 font-mono text-[11px] uppercase tracking-[0.2em] text-zinc-600">
        <Moon className="w-3.5 h-3.5"/>
        <span>{dateStr}</span>
      </div>

      <div className="font-mono text-7xl sm:text-8xl font-light tracking-tighter tabular text-zinc-200/85">
        {timeStr}
      </div>

      <div className="flex items-center gap-6 mt-2 font-mono text-xs tabular text-zinc-500">
        {mac && (
          <span>
            MAC <strong className="text-zinc-300">{mac.cpu_pct.toFixed(0)}%</strong> · {mac.ram_used_gb}G
          </span>
        )}
        {win && (
          <span>
            WIN <strong className="text-zinc-300">{win.cpu_pct.toFixed(0)}%</strong> · {win.ram_used_gb}G
          </span>
        )}
      </div>

      <div className="absolute bottom-6 font-mono text-[10px] uppercase tracking-[0.2em] text-zinc-700">
        Tap anywhere to wake
      </div>
    </motion.div>
  );
}