import { motion, AnimatePresence } from 'motion/react';
import { Play, Pause, SkipBack, SkipForward } from 'lucide-react';
import type { MediaInfo } from '../hooks/useDualHost';
import { playTick } from './HardwareTiles';

interface MediaPlayerCardProps {
  media: MediaInfo | null;
  hostLabel: string;
  onPrev: () => void;
  onPlayPause: () => void;
  onNext: () => void;
}

function MicroEqualizer({ playing }: { playing: boolean }) {
  const heights = [
    playing ? [3, 11, 5, 12, 3] : [3],
    playing ? [11, 4, 12, 6, 11] : [3],
    playing ? [5, 12, 4, 10, 5] : [3],
  ];

  return (
    <div className="flex items-end gap-[2.5px] h-3 shrink-0" aria-hidden>
      {heights.map((seq, i) => (
        <motion.span
          key={i}
          animate={{ height: seq }}
          transition={
            playing
              ? { duration: 0.9 + i * 0.14, repeat: Infinity, ease: 'easeInOut' }
              : { duration: 0.25 }
          }
          className={`w-[2px] rounded-full ${playing ? 'bg-white' : 'bg-zinc-600'}`}
        />
      ))}
    </div>
  );
}

export function MediaPlayerCard({
  media,
  hostLabel,
  onPrev,
  onPlayPause,
  onNext,
}: MediaPlayerCardProps) {
  const active = Boolean(media?.active && media?.title);
  const playing = Boolean(media?.playing);

  return (
    <div className="surface-key relative rounded-2xl overflow-hidden flex flex-row landscape:flex-col items-center landscape:items-stretch justify-between gap-3 landscape:gap-2.5 p-2.5 landscape:p-3 shrink-0 landscape:w-[27%] landscape:min-w-[196px] landscape:max-w-[240px] landscape:h-full">
      {/* Subtle monochrome-desaturated ambient artwork bleed strictly inside card */}
      <AnimatePresence mode="wait">
        {active && media?.artwork && (
          <motion.img
            key={media.artwork.slice(-36)}
            src={media.artwork}
            alt=""
            initial={{ opacity: 0 }}
            animate={{ opacity: 0.22 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.6 }}
            className="pointer-events-none absolute inset-0 w-full h-full object-cover blur-2xl scale-125 grayscale-[60%] contrast-125"
          />
        )}
      </AnimatePresence>

      {/* Dark scrim for razor-sharp typography legibility */}
      <div className="pointer-events-none absolute inset-0 bg-gradient-to-b from-black/25 via-black/45 to-black/80" />

      {/* Top Status Bar (Landscape only) */}
      <div className="hidden landscape:flex relative z-10 items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 min-w-0">
          <span
            className={`h-1.5 w-1.5 rounded-full shrink-0 ${
              playing
                ? 'bg-white shadow-[0_0_8px_rgba(255,255,255,0.95)]'
                : active
                  ? 'bg-zinc-400'
                  : 'bg-zinc-700'
            }`}
          />
          <span className="font-mono text-[9.5px] uppercase tracking-[0.14em] text-zinc-300 truncate">
            {active ? media?.app || hostLabel : 'Standby'}
          </span>
        </div>
        <MicroEqualizer playing={playing} />
      </div>

      {/* Cover Art / Architectural Standby Reticle */}
      <div className="relative z-10 shrink-0 w-13 h-13 landscape:w-full landscape:h-auto landscape:flex-1 landscape:min-h-0 flex items-center justify-center">
        <div className="relative w-full h-full landscape:max-h-full landscape:aspect-square rounded-xl overflow-hidden bg-black/55 border border-white/[0.13] shadow-[0_10px_28px_rgba(0,0,0,0.65)] flex items-center justify-center">
          <AnimatePresence mode="wait">
            {active && media?.artwork ? (
              <motion.img
                key={media.artwork.slice(-36)}
                src={media.artwork}
                alt={media.title}
                initial={{ opacity: 0, scale: 1.05 }}
                animate={{ opacity: 1, scale: 1 }}
                exit={{ opacity: 0, scale: 0.97 }}
                transition={{ duration: 0.3 }}
                className="w-full h-full object-cover"
              />
            ) : (
              <motion.div
                key="idle-disc"
                initial={{ opacity: 0 }}
                animate={{ opacity: 1 }}
                exit={{ opacity: 0 }}
                className="relative flex items-center justify-center w-full h-full"
              >
                {/* Minimalist concentric monochrome vinyl reticle */}
                <div
                  className={`w-9 h-9 landscape:w-20 landscape:h-20 rounded-full border border-white/[0.12] flex items-center justify-center ${
                    playing ? 'animate-[spin_8s_linear_infinite]' : ''
                  }`}
                >
                  <div className="w-6 h-6 landscape:w-12 landscape:h-12 rounded-full border border-white/[0.08] flex items-center justify-center">
                    <div className="w-1.5 h-1.5 landscape:w-2.5 landscape:h-2.5 rounded-full bg-white/75" />
                  </div>
                </div>
              </motion.div>
            )}
          </AnimatePresence>

          {/* Subtle glass top specular highlight over artwork */}
          <div className="pointer-events-none absolute inset-0 rounded-xl shadow-[inset_0_1px_0_rgba(255,255,255,0.22)]" />
        </div>
      </div>

      {/* Track Metadata */}
      <div className="relative z-10 min-w-0 flex-1 landscape:flex-none flex flex-col justify-center">
        <div className="flex landscape:hidden items-center gap-1.5 mb-0.5">
        <MicroEqualizer playing={playing} />
          <span className="font-mono text-[9px] uppercase tracking-[0.14em] text-zinc-400 truncate">
            {active ? media?.app || hostLabel : `${hostLabel} · Standby`}
          </span>
        </div>

        <AnimatePresence mode="wait">
          <motion.div
            key={active ? `${media?.title}-${media?.artist}` : 'standby'}
            initial={{ opacity: 0, y: 3 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -3 }}
            transition={{ duration: 0.18 }}
          >
            <div className="text-[12.5px] font-semibold tracking-[-0.01em] text-white truncate leading-snug">
              {active ? media?.title : 'Nothing Playing'}
            </div>
            <div className="text-[10.5px] text-zinc-400 truncate leading-tight mt-0.5">
              {active
                ? media?.artist || media?.album || media?.app || 'Active Stream'
                : 'Play audio or video on host'}
            </div>
          </motion.div>
        </AnimatePresence>
      </div>

      {/* Precision Monochrome Transport Controls */}
      <div className="relative z-10 flex items-center justify-between landscape:grid landscape:grid-cols-3 gap-1.5 shrink-0">
        <motion.button
          whileTap={{ scale: 0.9 }}
          transition={{ type: 'spring', stiffness: 650, damping: 30 }}
          onClick={() => {
            playTick(960);
            onPrev();
          }}
          aria-label="Previous"
          className="h-9 w-9 landscape:w-full rounded-xl bg-white/[0.06] hover:bg-white/[0.12] border border-white/[0.09] text-zinc-200 flex items-center justify-center cursor-pointer"
        >
          <SkipBack className="w-3.5 h-3.5"/>
        </motion.button>

        <motion.button
          whileTap={{ scale: 0.92 }}
          transition={{ type: 'spring', stiffness: 650, damping: 30 }}
          onClick={() => {
            playTick(1320);
            onPlayPause();
          }}
          aria-label={playing ? 'Pause' : 'Play'}
          className="h-9 w-10 landscape:w-full rounded-xl bg-white text-black shadow-[0_4px_16px_rgba(255,255,255,0.18)] flex items-center justify-center cursor-pointer"
        >
          {playing ? <Pause className="w-4 h-4 fill-black"/> : <Play className="w-4 h-4 fill-black ml-0.5"/>}
        </motion.button>

        <motion.button
          whileTap={{ scale: 0.9 }}
          transition={{ type: 'spring', stiffness: 650, damping: 30 }}
          onClick={() => {
            playTick(960);
            onNext();
          }}
          aria-label="Next"
          className="h-9 w-9 landscape:w-full rounded-xl bg-white/[0.06] hover:bg-white/[0.12] border border-white/[0.09] text-zinc-200 flex items-center justify-center cursor-pointer"
        >
          <SkipForward className="w-3.5 h-3.5"/>
        </motion.button>
      </div>
    </div>
  );
}