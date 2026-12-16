import { Music, Pause, Play, SkipBack, SkipForward } from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useRef, type MouseEvent } from "react";
import { IconButton, icon } from "../island/ui";
import { commands, onPeak } from "../lib/bridge";
import { clock, cn } from "../lib/format";
import { useArtColor, useNow } from "../lib/hooks";
import { useIsland, type Media } from "../store/island";

/** Album art. The same layoutId in compact and expanded views lets the art
 *  grow from the pill into the panel instead of fading. */
function Art({ src, size, radius }: { src: string | null; size: number; radius: number }) {
  return (
    <motion.div
      layoutId="art"
      className="shrink-0 overflow-hidden bg-raised-2"
      style={{ width: size, height: size, borderRadius: radius }}
    >
      {src ? (
        <img src={src} alt="" draggable={false} className="size-full object-cover" />
      ) : (
        <div className="grid size-full place-items-center text-fg-muted">
          <Music size={size > 32 ? 20 : 12} strokeWidth={1.5} />
        </div>
      )}
    </motion.div>
  );
}

/* ---------- Compact ---------- */

export function MediaCompact() {
  const media = useIsland((s) => s.media);
  const color = useArtColor(media?.art ?? null);
  if (!media) return null;
  return (
    <div className="flex h-full items-center justify-between pr-3 pl-2">
      <Art src={media.art} size={20} radius={6} />
      <Waveform color={color ?? "var(--color-fg-2)"} />
    </div>
  );
}

/** Four bars driven by the real output level: fast rise, slower fall. */
function Waveform({ color }: { color: string }) {
  const bars = useRef<(HTMLSpanElement | null)[]>([]);

  useEffect(() => {
    const shape = [0.55, 1, 0.75, 0.45];
    let level = 0;
    return onPeak((peak) => {
      level = Math.max(peak, level * 0.75);
      const base = Math.min(1, Math.sqrt(level) * 1.4);
      bars.current.forEach((el, i) => {
        if (!el) return;
        const jitter = 0.75 + Math.random() * 0.5;
        const v = Math.max(0.18, Math.min(1, base * shape[i] * jitter));
        el.style.transform = `scaleY(${v.toFixed(3)})`;
      });
    });
  }, []);

  return (
    <span className="flex h-4 items-center gap-0.5" aria-hidden>
      {[0, 1, 2, 3].map((i) => (
        <span
          key={i}
          ref={(el) => {
            bars.current[i] = el;
          }}
          className="h-4 w-[3px] rounded-full transition-transform duration-100 ease-linear"
          style={{ background: color, transform: "scaleY(0.18)" }}
        />
      ))}
    </span>
  );
}

/** Art in the split bubble, when another activity holds the main pill. */
export function MediaBubble() {
  const art = useIsland((s) => s.media?.art ?? null);
  return (
    <div className="size-5 overflow-hidden rounded-full bg-raised-2">
      {art ? (
        <img src={art} alt="" draggable={false} className="size-full object-cover" />
      ) : (
        <div className="grid size-full place-items-center text-fg-muted">
          <Music size={12} strokeWidth={1.5} />
        </div>
      )}
    </div>
  );
}

/* ---------- Expanded ---------- */

export function MediaPanel() {
  const media = useIsland((s) => s.media);
  const color = useArtColor(media?.art ?? null);
  const now = useNow(250, !!media?.playing);
  if (!media) return null;

  const position = media.playing
    ? Math.min(media.durationMs, media.positionMs + Math.max(0, now - media.updatedAtMs))
    : media.positionMs;

  const toggle = () => {
    // Show the change at once; the next media event confirms it.
    const s = useIsland.getState();
    if (s.media) s.set({ media: { ...s.media, playing: !s.media.playing } });
    commands.media("toggle");
  };

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center gap-3">
        <Art src={media.art} size={56} radius={12} />
        <div className="min-w-0 flex-1">
          <div className="truncate text-14 font-medium text-fg">
            {media.title || "Unknown title"}
          </div>
          <div className="truncate text-13 text-fg-2">{media.artist || media.app}</div>
          {media.artist && <div className="truncate text-12 text-fg-muted">{media.app}</div>}
        </div>
        <div className="flex items-center gap-1">
          <IconButton
            label="Previous"
            disabled={!media.canPrev}
            onClick={() => commands.media("prev")}
          >
            <SkipBack {...icon} />
          </IconButton>
          <button
            type="button"
            aria-label={media.playing ? "Pause" : "Play"}
            title={media.playing ? "Pause" : "Play"}
            onClick={toggle}
            className="grid size-9 place-items-center rounded-full bg-fg text-island transition-[background-color,scale] duration-150 ease-out hover:bg-white active:scale-[0.97]"
          >
            {media.playing ? (
              <Pause {...icon} fill="currentColor" />
            ) : (
              <Play {...icon} fill="currentColor" className="translate-x-px" />
            )}
          </button>
          <IconButton label="Next" disabled={!media.canNext} onClick={() => commands.media("next")}>
            <SkipForward {...icon} />
          </IconButton>
        </div>
      </div>
      {media.durationMs > 0 && <Scrubber media={media} position={position} color={color} />}
    </div>
  );
}

function Scrubber({
  media,
  position,
  color,
}: {
  media: Media;
  position: number;
  color: string | null;
}) {
  const pct = media.durationMs ? Math.min(1, position / media.durationMs) : 0;

  const seek = (e: MouseEvent<HTMLDivElement>) => {
    if (!media.canSeek) return;
    const r = e.currentTarget.getBoundingClientRect();
    const ms = ((e.clientX - r.left) / r.width) * media.durationMs;
    const s = useIsland.getState();
    if (s.media) s.set({ media: { ...s.media, positionMs: ms, updatedAtMs: Date.now() } });
    commands.seek(ms);
  };

  return (
    <div className="flex items-center gap-3">
      <span className="w-10 font-mono text-12 text-fg-muted tabular">{clock(position)}</span>
      <div
        className={cn("group flex h-4 flex-1 items-center", !media.canSeek && "pointer-events-none")}
        onClick={seek}
      >
        <div className="h-1 w-full overflow-hidden rounded-full bg-raised-3 transition-[scale] duration-150 ease-out group-hover:scale-y-150">
          <div
            className="h-full rounded-full"
            style={{ width: `${pct * 100}%`, background: color ?? "var(--color-fg)" }}
          />
        </div>
      </div>
      <span className="w-10 text-right font-mono text-12 text-fg-muted tabular">
        {clock(media.durationMs)}
      </span>
    </div>
  );
}
